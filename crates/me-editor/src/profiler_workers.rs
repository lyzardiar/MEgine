//! Bounded wall-clock intervals from native editor worker threads.

use std::{collections::VecDeque, sync::{Mutex, atomic::{AtomicBool, Ordering}}, thread::{self, ThreadId}, time::Instant};

const MAX_ACTIVE: usize = 32;
const MAX_COMPLETED: usize = 256;
static COLLECTOR: Collector = Collector::new();

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Job { ProjectScan, FileImport, AudioInspect }

impl Job {
    pub(crate) fn label(self) -> &'static str {
        match self { Self::ProjectScan => "Project scan", Self::FileImport => "File import", Self::AudioInspect => "Audio inspect" }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Interval {
    pub(crate) thread: ThreadId,
    pub(crate) job: Job,
    pub(crate) start_ms: f32,
    pub(crate) end_ms: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub(crate) duration_ms: f32,
    pub(crate) intervals: Vec<Interval>,
}

pub(crate) fn set_recording(recording: bool) { COLLECTOR.set_recording(recording); }

pub(crate) fn measure<T>(job: Job, run: impl FnOnce() -> T) -> T {
    let _span = COLLECTOR.begin(job);
    run()
}

pub(crate) fn finish_frame(start: Instant, end: Instant) -> Frame { COLLECTOR.finish_frame(start, end) }

#[derive(Clone, Copy)]
struct Span {
    id: u64,
    thread: ThreadId,
    job: Job,
    start: Instant,
}

impl Span {
    fn clip(self, end: Instant, frame_start: Instant, frame_end: Instant) -> Option<Interval> {
        let start = self.start.max(frame_start);
        let end = end.min(frame_end);
        (start < end).then(|| Interval { thread: self.thread, job: self.job, start_ms: ms(frame_start, start), end_ms: ms(frame_start, end) })
    }
}

fn ms(start: Instant, end: Instant) -> f32 { end.saturating_duration_since(start).as_secs_f32() * 1000.0 }

struct State {
    next_id: u64,
    active: Vec<Span>,
    completed: VecDeque<(Span, Instant)>,
}

struct Collector {
    enabled: AtomicBool,
    state: Mutex<State>,
}

impl Collector {
    const fn new() -> Self {
        Self { enabled: AtomicBool::new(false), state: Mutex::new(State { next_id: 0, active: Vec::new(), completed: VecDeque::new() }) }
    }

    fn set_recording(&self, recording: bool) {
        if self.enabled.load(Ordering::Relaxed) == recording { return; }
        let mut state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
        if !recording {
            state.active.clear();
            state.completed.clear();
        }
        self.enabled.store(recording, Ordering::Relaxed);
    }

    fn begin(&self, job: Job) -> Option<Guard<'_>> {
        if !self.enabled.load(Ordering::Relaxed) { return None; }
        let id = self.begin_at(job, thread::current().id(), Instant::now())?;
        Some(Guard { collector: self, id })
    }

    fn begin_at(&self, job: Job, thread: ThreadId, start: Instant) -> Option<u64> {
        let mut state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
        if !self.enabled.load(Ordering::Relaxed) || state.active.len() == MAX_ACTIVE { return None; }
        let id = state.next_id;
        state.next_id += 1;
        state.active.push(Span { id, job, thread, start });
        Some(id)
    }

    fn finish_at(&self, id: u64, end: Instant) {
        let mut state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
        let Some(index) = state.active.iter().position(|span| span.id == id) else { return; };
        let span = state.active.swap_remove(index);
        if state.completed.len() == MAX_COMPLETED { state.completed.pop_front(); }
        state.completed.push_back((span, end));
    }

    fn finish_frame(&self, start: Instant, end: Instant) -> Frame {
        let mut frame = Frame { duration_ms: ms(start, end), intervals: Vec::new() };
        if !self.enabled.load(Ordering::Relaxed) { return frame; }
        let mut state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
        frame.intervals.extend(state.completed.iter().filter_map(|(span, finished)| span.clip(*finished, start, end)));
        frame.intervals.extend(state.active.iter().filter_map(|span| span.clip(end, start, end)));
        state.completed.retain(|(_, finished)| *finished > end);
        drop(state);
        frame.intervals.sort_by(|a, b| a.start_ms.total_cmp(&b.start_ms));
        frame
    }
}

struct Guard<'a> { collector: &'a Collector, id: u64 }

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if self.collector.enabled.load(Ordering::Relaxed) { self.collector.finish_at(self.id, Instant::now()); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn profiler_worker_intervals_clip_to_real_frame_boundaries() {
        let collector = Collector::new();
        collector.set_recording(true);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let worker = thread::current().id();
        let scan = collector.begin_at(Job::ProjectScan, worker, at(3)).unwrap();
        let import = collector.begin_at(Job::FileImport, worker, at(8)).unwrap();
        let before = collector.begin_at(Job::AudioInspect, worker, at(0)).unwrap();
        collector.finish_at(scan, at(11));
        collector.finish_at(import, at(17));
        collector.finish_at(before, at(5));

        let first = collector.finish_frame(at(5), at(10));
        let next = collector.finish_frame(at(10), at(17));
        let after = collector.finish_frame(at(17), at(22));
        let ranges = |frame: Frame| frame.intervals.iter().map(|span| (span.start_ms, span.end_ms)).collect::<Vec<_>>();
        assert_eq!(first.duration_ms, 5.0);
        assert_eq!(ranges(first), [(0.0, 5.0), (3.0, 5.0)]);
        assert_eq!(ranges(next), [(0.0, 1.0), (0.0, 7.0)]);
        assert!(ranges(after).is_empty());
    }

    #[test]
    fn profiler_worker_intervals_cap_active_and_completed_storage() {
        let collector = Collector::new();
        collector.set_recording(true);
        let start = Instant::now();
        let end = start + Duration::from_millis(1);
        let worker = thread::current().id();
        let active: Vec<_> = (0..MAX_ACTIVE).map(|_| collector.begin_at(Job::ProjectScan, worker, start).unwrap()).collect();
        assert!(collector.begin_at(Job::AudioInspect, worker, start).is_none());
        for id in active { collector.finish_at(id, end); }
        for _ in 0..MAX_COMPLETED {
            let id = collector.begin_at(Job::FileImport, worker, start).unwrap();
            collector.finish_at(id, end);
        }
        let frame = collector.finish_frame(start, end);
        assert_eq!(frame.intervals.len(), MAX_COMPLETED);
        assert!(frame.intervals.iter().all(|interval| interval.job == Job::FileImport));
    }

    #[test]
    fn profiler_worker_intervals_track_parallel_threads_and_stop_on_pause() {
        let collector = Collector::new();
        collector.set_recording(true);
        let start = Instant::now();
        thread::scope(|scope| {
            let (stops, receivers): (Vec<_>, Vec<_>) = (0..2).map(|_| mpsc::channel::<()>()).unzip();
            let (started, ready) = mpsc::channel();
            let workers: Vec<_> = receivers.into_iter().map(|stop| {
                let collector = &collector;
                let started = started.clone();
                scope.spawn(move || {
                    let span = collector.begin(Job::ProjectScan).unwrap();
                    started.send(thread::current().id()).unwrap();
                    let _ = stop.recv();
                    drop(span);
                })
            }).collect();
            drop(started);
            let ids = [ready.recv().unwrap(), ready.recv().unwrap()];
            let end = Instant::now() + Duration::from_nanos(1);
            let frame = collector.finish_frame(start, end);
            assert_ne!(ids[0], ids[1]);
            assert_eq!(frame.intervals.len(), 2);
            assert!(ids.into_iter().all(|id| frame.intervals.iter().any(|span| span.thread == id && span.end_ms == frame.duration_ms)));

            collector.set_recording(false);
            assert!(scope.spawn(|| collector.begin(Job::AudioInspect).is_none()).join().unwrap());
            collector.set_recording(true);
            drop(stops);
            for worker in workers { worker.join().unwrap(); }
            assert!(collector.finish_frame(start, Instant::now()).intervals.is_empty());
            assert_eq!(frame.intervals.len(), 2);
        });
    }
}
