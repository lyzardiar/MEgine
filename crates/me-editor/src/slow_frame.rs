//! Rate-limited native slow-frame evidence and opt-in detailed redraw timing.

use std::{fmt, time::{Duration, Instant}};

use me_gpu::wgpu;
use winit::window::WindowId;

use me_ui::{UiTree, WidgetKind};

use crate::state::EditorState;

const SLOW_FRAME: Duration = Duration::from_millis(100);
const SLOW_LOG_WINDOW: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Default)]
pub(super) struct FrameTarget {
    pub(super) window_id: Option<WindowId>,
    pub(super) backend: Option<wgpu::Backend>,
    pub(super) surface_size: Option<[u32; 2]>,
}

#[derive(Clone, Copy)]
pub(super) struct AcquireSample {
    pub(super) window_id: WindowId,
    pub(super) dock_window_id: Option<u64>,
    pub(super) result: &'static str,
    pub(super) recovery: Option<&'static str>,
    pub(super) acquire: Duration,
    pub(super) recovery_time: Option<Duration>,
}

impl AcquireSample {
    fn duration(&self) -> Duration { self.acquire + self.recovery_time.unwrap_or_default() }
}

impl fmt::Debug for AcquireSample {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Acquire").field("window_id", &self.window_id).field("dock_window_id", &self.dock_window_id)
            .field("result", &self.result).field("acquire_ms", &ms(self.acquire)).field("recovery", &self.recovery)
            .field("recovery_ms", &self.recovery_time.map(ms)).finish()
    }
}

#[derive(Clone, Copy)]
pub(super) struct PresentSample {
    pub(super) window_id: Option<WindowId>,
    pub(super) dock_window_id: Option<u64>,
    pub(super) duration: Duration,
}

impl fmt::Debug for PresentSample {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Present").field("window_id", &self.window_id).field("dock_window_id", &self.dock_window_id)
            .field("present_ms", &ms(self.duration)).finish()
    }
}

fn ms(duration: Duration) -> f64 { duration.as_secs_f64() * 1000.0 }

#[derive(Clone, Copy)]
struct SlowRecord {
    timing: Timing,
    target: FrameTarget,
    ended: Instant,
    profiler_recording: bool,
    profiler_gpu_tab: bool,
    profiler_cpu_view: crate::tool_state::ProfilerViewMode,
    profiler_selected_frame_no: Option<u64>,
    profiler_latest_cpu_frame_no: Option<u64>,
    profiler_gpu_mode: crate::gpu_profiler_ui::Mode,
    profiler_gpu_sample: Option<(u64, &'static str, Option<&'static str>)>,
}

impl SlowRecord {
    fn score(&self) -> Duration {
        self.timing.redraw_cycle(self.ended)
            .max(self.timing.tail.present_interval.unwrap_or_default())
    }

    fn emit(&self, now: Instant, sample_kind: &'static str, slow_frames: u32) {
        let timing = &self.timing;
        let between = |start: Option<Instant>, end: Option<Instant>| start.zip(end).map(|(a, b)| ms(b.duration_since(a)));
        tracing::info!(target: "me_editor::slow_frame",
            sample_kind, slow_frames, sample_age_ms = ms(now.duration_since(self.ended)),
            frame_no = ?timing.tail.frame_no, primary_window_id = ?self.target.window_id,
            backend = ?self.target.backend, surface_size = ?self.target.surface_size,
            primary_presented = timing.tail.primary_presented, floating_present_count = timing.tail.floating_present_count,
            redraw_ms = ms(self.ended.duration_since(timing.redraw_started)), redraw_gap_ms = ?timing.idle.map(ms),
            update_ms = ?between(Some(timing.redraw_started), timing.ui_started),
            input_poll_ms = ?timing.input_poll.map(ms), font_watch_ms = ?timing.font_watch.map(ms),
            pre_redraw_reconcile_ms = ?timing.pre_redraw_reconcile.map(ms),
            pre_redraw_os_drop_publish_ms = ?timing.pre_redraw_os_drop_publish.map(ms),
            uia_gate_refresh_ms = ?timing.uia_gate_refresh.map(ms), uia_publish_ms = ?timing.uia_publish.map(ms),
            ui_ms = ?between(timing.ui_started, timing.views_started),
            prepare_views_ms = ?between(timing.views_started, timing.acquire_started),
            acquire_ms = ?between(timing.acquire_started, timing.acquire_finished),
            render_submit_ms = ?between(timing.acquire_finished, timing.present_started),
            present_ms = ?between(timing.present_started, timing.present_finished),
            frame_tail_ms = ?between(timing.present_finished, Some(self.ended)),
            present_interval_ms = ?timing.tail.present_interval.map(ms),
            primary_acquire = ?timing.acquires[0], slowest_floating_acquire = ?timing.acquires[1],
            primary_present = ?timing.presents[0], slowest_floating_present = ?timing.presents[1],
            profiler_recording = self.profiler_recording, profiler_gpu_tab = self.profiler_gpu_tab,
            profiler_cpu_view = ?self.profiler_cpu_view, profiler_selected_frame_no = ?self.profiler_selected_frame_no,
            profiler_latest_cpu_frame_no = ?self.profiler_latest_cpu_frame_no,
            profiler_gpu_mode = ?self.profiler_gpu_mode, profiler_gpu_sample = ?self.profiler_gpu_sample, "native slow frame");
    }
}

#[derive(Default)]
pub(super) struct SlowLog {
    pub(super) pre_redraw_reconcile: Option<Duration>,
    pub(super) pre_redraw_os_drop_publish: Option<Duration>,
    uia_gate_refresh: Option<Duration>,
    deadline: Option<Instant>,
    worst: Option<SlowRecord>,
    slow_frames: u32,
    emitted_first: bool,
}

impl SlowLog {
    #[cfg(windows)]
    pub(super) fn record_uia_gate_refresh(&mut self, elapsed: Duration) {
        self.uia_gate_refresh = Some(self.uia_gate_refresh.unwrap_or_default().saturating_add(elapsed));
    }

    fn record(&mut self, record: SlowRecord) {
        self.flush_at(record.ended, false);
        if self.deadline.is_none() {
            record.emit(record.ended, "first", 1);
            self.emitted_first = true;
            self.deadline = Some(record.ended + SLOW_LOG_WINDOW);
        }
        self.slow_frames = self.slow_frames.saturating_add(1);
        if self.worst.as_ref().is_none_or(|worst| record.score() > worst.score()) { self.worst = Some(record); }
    }

    fn expire(&mut self, now: Instant, closing: bool) -> Option<(SlowRecord, u32)> {
        if !self.deadline.is_some_and(|deadline| closing || now >= deadline) { return None; }
        let frames = std::mem::take(&mut self.slow_frames);
        let emitted_first = std::mem::take(&mut self.emitted_first);
        let peak = self.worst.take().filter(|_| !emitted_first || frames > 1);
        self.deadline = (peak.is_some() && !closing).then_some(now + SLOW_LOG_WINDOW);
        peak.map(|record| (record, frames))
    }

    fn flush_at(&mut self, now: Instant, closing: bool) {
        if let Some((record, frames)) = self.expire(now, closing) { record.emit(now, "peak", frames); }
    }

    pub(super) fn flush(&mut self, closing: bool) {
        if self.deadline.is_some() { self.flush_at(Instant::now(), closing); }
    }
}

impl crate::NativeEditorRunner {
    pub(super) fn suspend_window_timing(&mut self) {
        self.editor_state.suspend_present_timing(&mut self.last_present);
        self.last_traced_redraw_end = None;
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct TailTiming {
    frame_no: Option<u64>,
    present_interval: Option<Duration>,
    primary_presented: bool,
    floating_present_count: usize,
    pub(super) startup_finished: Option<Instant>,
    record_started: Option<Instant>,
    pub(super) record_finished: Option<Instant>,
    pub(super) counters_finished: Option<Instant>,
    pub(super) trace_finished: Option<Instant>,
    pub(super) profile_finished: Option<Instant>,
    pub(super) paint_recycled: Option<Instant>,
    pub(super) tree_replaced: Option<Instant>,
    pub(super) prefab_finished: Option<Instant>,
    pub(super) redraw_scheduled: Option<Instant>,
}

#[derive(Default)]
struct Hud<'a> {
    main_fps: &'a str,
    game_fps: &'a str,
    cpu_frame: &'a str,
    profiler_status: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct Timing {
    redraw_started: Instant,
    pub(super) debug_detail: bool,
    idle: Option<Duration>,
    pre_redraw_reconcile: Option<Duration>,
    pre_redraw_os_drop_publish: Option<Duration>,
    uia_gate_refresh: Option<Duration>,
    pub(super) uia_publish: Option<Duration>,
    pub(super) input_poll: Option<Duration>,
    pub(super) font_watch: Option<Duration>,
    pub(super) ui_started: Option<Instant>,
    pub(super) views_started: Option<Instant>,
    pub(super) acquire_started: Option<Instant>,
    pub(super) acquire_finished: Option<Instant>,
    pub(super) present_started: Option<Instant>,
    pub(super) present_finished: Option<Instant>,
    pub(super) view_sizes: [Option<[u32; 2]>; 3],
    pub(super) tail: TailTiming,
    acquires: [Option<AcquireSample>; 2],
    presents: [Option<PresentSample>; 2],
}

impl Timing {
    pub(super) fn start(previous_redraw_end: Option<Instant>, pre_redraw: Option<&mut SlowLog>) -> Option<Self> {
        tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::INFO).then(|| {
            let mut timing = Self::start_at(Instant::now(), previous_redraw_end);
            if let Some(log) = pre_redraw {
                timing.pre_redraw_reconcile = log.pre_redraw_reconcile.take();
                timing.pre_redraw_os_drop_publish = log.pre_redraw_os_drop_publish.take();
                timing.uia_gate_refresh = log.uia_gate_refresh.take();
            }
            timing.debug_detail = tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::DEBUG);
            timing
        })
    }

    fn start_at(redraw_started: Instant, previous_redraw_end: Option<Instant>) -> Self {
        Self {
            redraw_started,
            debug_detail: false,
            idle: previous_redraw_end.map(|end| redraw_started.duration_since(end)),
            pre_redraw_reconcile: None,
            pre_redraw_os_drop_publish: None,
            uia_gate_refresh: None,
            uia_publish: None,
            input_poll: None,
            font_watch: None,
            ui_started: None,
            views_started: None,
            acquire_started: None,
            acquire_finished: None,
            present_started: None,
            present_finished: None,
            view_sizes: [None; 3],
            tail: TailTiming::default(),
            acquires: [None; 2],
            presents: [None; 2],
        }
    }

    pub(super) fn record_acquire(&mut self, sample: AcquireSample) {
        let slot = &mut self.acquires[usize::from(sample.dock_window_id.is_some())];
        if slot.as_ref().is_none_or(|old| sample.duration() > old.duration()) { *slot = Some(sample); }
    }

    pub(super) fn record_present_call(&mut self, sample: PresentSample) {
        let slot = &mut self.presents[usize::from(sample.dock_window_id.is_some())];
        if slot.as_ref().is_none_or(|old| sample.duration > old.duration) { *slot = Some(sample); }
    }

    pub(super) fn begin_present_record(&mut self, frame_no: u64, previous: Option<Instant>, primary_time: Option<Instant>, floating_present_count: usize) {
        self.tail.record_started = self.debug_detail.then(Instant::now);
        self.tail.frame_no = Some(frame_no);
        self.tail.present_interval = primary_time.zip(previous).map(|(presented, previous)| presented.duration_since(previous));
        self.tail.primary_presented = primary_time.is_some();
        self.tail.floating_present_count = floating_present_count;
    }

    fn redraw_cycle(&self, redraw_end: Instant) -> Duration {
        // The gap already includes pre-redraw work when a previous redraw was tracked.
        redraw_end.duration_since(self.redraw_started) + self.idle.unwrap_or_else(|| {
            self.pre_redraw_reconcile.unwrap_or_default() + self.pre_redraw_os_drop_publish.unwrap_or_default()
        })
    }

    fn slow_reasons(&self, redraw_end: Instant) -> (bool, bool) {
        (self.redraw_cycle(redraw_end) >= SLOW_FRAME, self.tail.present_interval.is_some_and(|interval| interval >= SLOW_FRAME))
    }

    fn hud<'a>(&self, tree: Option<&'a UiTree>) -> Hud<'a> {
        let mut hud = Hud::default();
        let Some(tree) = tree.filter(|_| self.tail.tree_replaced.is_some() && self.present_finished.is_some()) else { return hud };
        for (_, node) in tree.iter() {
            let WidgetKind::Label { text, .. } = &node.kind else { continue };
            match node.name.as_str() {
                "StatusPerf" if self.tail.primary_presented => hud.main_fps = text,
                "GameStats::editor::value" => hud.game_fps = text,
                "ProfDetailBar::cpu_frame" => hud.cpu_frame = text,
                "ProfilerBar::status" => hud.profiler_status = text,
                _ => {}
            }
        }
        hud
    }

    pub(super) fn finish(&self, state: &EditorState, tree: Option<&UiTree>, target: FrameTarget, redraw_requested: bool, slow_log: &mut SlowLog) -> Option<Instant> {
        // Track synchronous diagnostics in the next gap only if another frame was requested.
        let redraw_end = Instant::now();
        let next_redraw_seed = redraw_requested.then_some(redraw_end);
        let (slow_redraw_cycle, slow_present_interval) = self.slow_reasons(redraw_end);
        if !slow_redraw_cycle && !slow_present_interval { return next_redraw_seed; }
        use crate::gpu_profiler_ui::Frame;
        let gpu = &state.tools.gpu_profiler;
        let gpu_sample = gpu.selected(state.tools.prof_selected_frame_no).map(|(no, sample)| {
            let (status, reason) = match sample {
                Frame::Pending => ("Pending", None),
                Frame::Ready(_) => ("Ready", None),
                Frame::Dropped(reason) => ("Dropped", Some(*reason)),
                Frame::NotSampled(reason) => ("NotSampled", Some(*reason)),
            };
            (no, status, reason)
        });
        slow_log.record(SlowRecord {
            timing: *self, target, ended: redraw_end,
            profiler_recording: state.frame_timing.profiler_recording, profiler_gpu_tab: gpu.gpu_tab,
            profiler_cpu_view: state.tools.prof_view, profiler_selected_frame_no: state.tools.prof_selected_frame_no,
            profiler_latest_cpu_frame_no: state.tools.prof_frames.back().map(|frame| frame.frame_no),
            profiler_gpu_mode: gpu.mode, profiler_gpu_sample: gpu_sample,
        });
        if !self.debug_detail { return next_redraw_seed; }
        // UI text was built before this redraw recorded its samples.
        let hud = self.hud(tree);
        let redraw = redraw_end.duration_since(self.redraw_started);
        let tail = &self.tail;
        let surface_size = target.surface_size;
        let between = |start: Option<Instant>, end: Option<Instant>| {
            start.zip(end).map(|(start, end)| ms(end.duration_since(start)))
        };
        tracing::debug!(target: "me_editor::slow_frame",
            viewport = ?state.viewport_tab, playing = state.is_playing, scene = ?state.active_scene_path,
            ?surface_size, view_sizes = ?self.view_sizes, presented = self.present_finished.is_some(),
            primary_presented = tail.primary_presented, floating_present_count = tail.floating_present_count,
            slow_redraw_cycle, slow_present_interval, redraw_ms = ms(redraw), redraw_gap_ms = ?self.idle.map(ms),
            update_ms = ?between(Some(self.redraw_started), self.ui_started),
            input_poll_ms = ?self.input_poll.map(ms), font_watch_ms = ?self.font_watch.map(ms),
            pre_redraw_reconcile_ms = ?self.pre_redraw_reconcile.map(ms),
            pre_redraw_os_drop_publish_ms = ?self.pre_redraw_os_drop_publish.map(ms),
            uia_gate_refresh_ms = ?self.uia_gate_refresh.map(ms), uia_publish_ms = ?self.uia_publish.map(ms),
            ui_ms = ?between(self.ui_started, self.views_started),
            prepare_views_ms = ?between(self.views_started, self.acquire_started),
            acquire_ms = ?between(self.acquire_started, self.acquire_finished),
            render_submit_ms = ?between(self.acquire_finished, self.present_started),
            present_ms = ?between(self.present_started, self.present_finished),
            frame_tail_ms = ?between(self.present_finished, Some(redraw_end)),
            frame_no = ?tail.frame_no, present_interval_ms = ?tail.present_interval.map(ms),
            post_present_startup_and_puffin_ms = ?between(self.present_finished, tail.record_started),
            startup_ready_ms = ?between(self.present_finished, tail.startup_finished),
            puffin_new_frame_ms = ?between(tail.startup_finished, tail.record_started),
            record_present_ms = ?between(tail.record_started, tail.record_finished),
            profiler_counters_and_history_ms = ?between(tail.record_finished, tail.profile_finished),
            profiler_counters_ms = ?between(tail.record_finished, tail.counters_finished),
            profiler_trace_ms = ?between(tail.counters_finished, tail.trace_finished),
            profiler_history_ms = ?between(tail.trace_finished, tail.profile_finished),
            recycle_paint_ms = ?between(tail.profile_finished.or(tail.record_finished), tail.paint_recycled),
            replace_tree_ms = ?between(tail.paint_recycled, tail.tree_replaced),
            prefab_finish_ms = ?between(tail.tree_replaced, tail.prefab_finished),
            redraw_request_ms = ?between(tail.prefab_finished, tail.redraw_scheduled),
            ime_sync_ms = ?between(tail.redraw_scheduled, Some(redraw_end)),
            hud_main_fps = ?hud.main_fps, hud_game_fps = ?hud.game_fps,
            hud_cpu_frame = ?hud.cpu_frame, hud_profiler_status = ?hud.profiler_status,
            profiler_recording = state.frame_timing.profiler_recording, profiler_selected_frame_no = ?state.tools.prof_selected_frame_no,
            profiler_latest_cpu_frame_no = ?state.tools.prof_frames.back().map(|frame| frame.frame_no),
            "slow editor frame");
        next_redraw_seed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_present_has_no_interval_and_can_be_floating_only() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        let mut first = Timing::start_at(start, None);
        first.present_finished = Some(start + ms(5));
        first.begin_present_record(0, Some(start), None, 2);
        assert_eq!(first.tail.present_interval, None);
        assert_eq!((first.tail.primary_presented, first.tail.floating_present_count), (false, 2));
        assert_eq!(first.slow_reasons(start + ms(99)), (false, false));
        assert_eq!(first.slow_reasons(start + ms(100)), (true, false));
    }

    #[test]
    fn debug_tail_sampling_does_not_change_the_present_threshold() {
        let start = Instant::now();
        let threshold = Duration::from_millis(100);
        for debug_detail in [false, true] {
            for (interval, slow) in [(threshold - Duration::from_nanos(1), false), (threshold, true)] {
                let mut timing = Timing::start_at(start + Duration::from_millis(1), None);
                timing.debug_detail = debug_detail;
                timing.begin_present_record(42, Some(start), Some(start + interval), 2);
                assert_eq!(timing.tail.record_started.is_some(), debug_detail);
                assert_eq!(timing.tail.present_interval, Some(interval));
                assert_eq!(timing.slow_reasons(start + interval), (false, slow));
            }
        }
    }

    #[test]
    fn idle_redraw_does_not_seed_the_next_redraw_gap() {
        let state = EditorState::default();
        let start = Instant::now();
        let timing = Timing::start_at(start, None);
        for (scheduled, expected) in [(false, (false, false)), (true, (true, false))] {
            let previous = timing.finish(&state, None, FrameTarget::default(), scheduled, &mut SlowLog::default());
            let resumed = Instant::now() + Duration::from_millis(500);
            let timing = Timing::start_at(resumed, previous);
            assert_eq!(timing.slow_reasons(resumed + Duration::from_millis(10)), expected);
        }
    }

    #[test]
    fn hud_reads_only_labels_built_for_this_completed_redraw() {
        let start = Instant::now();
        let mut timing = Timing::start_at(start, None);
        let mut tree = UiTree::new();
        for (name, text) in [
            ("StatusPerf", "32 FPS  8.00 ms CPU"),
            ("GameStats::editor::value", "32.0 FPS · 8.00 ms CPU"),
            ("ProfDetailBar::cpu_frame", "Selected #4 · 500.00 ms · Editor 32 FPS"),
            ("ProfilerBar::status", "FROZEN CPU #4 (500.00 ms) · GPU N/A"),
        ] {
            tree.spawn(name, WidgetKind::Label { text: text.into(), font_size: 11.0 }, Default::default());
        }
        timing.present_finished = Some(start);
        assert_eq!(timing.hud(Some(&tree)).cpu_frame, "");
        timing.present_finished = None;
        timing.tail.tree_replaced = Some(start);
        assert_eq!(timing.hud(Some(&tree)).cpu_frame, "");

        timing.present_finished = Some(start);
        let hud = timing.hud(Some(&tree));
        assert_eq!(hud.main_fps, "");
        assert_eq!(hud.game_fps, "32.0 FPS · 8.00 ms CPU");
        assert_eq!(hud.cpu_frame, "Selected #4 · 500.00 ms · Editor 32 FPS");
        assert_eq!(hud.profiler_status, "FROZEN CPU #4 (500.00 ms) · GPU N/A");

        timing.tail.primary_presented = true;
        assert_eq!(timing.hud(Some(&tree)).main_fps, "32 FPS  8.00 ms CPU");
        assert_eq!(timing.hud(Some(&UiTree::new())).cpu_frame, "");
    }

    #[test]
    fn slow_log_preserves_peak_and_count_until_the_window_ends() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        let record = |end, duration| SlowRecord {
            timing: Timing::start_at(start + ms(end - duration), None), target: FrameTarget::default(), ended: start + ms(end),
            profiler_recording: false, profiler_gpu_tab: true, profiler_cpu_view: crate::tool_state::ProfilerViewMode::Timeline,
            profiler_selected_frame_no: Some(12), profiler_latest_cpu_frame_no: Some(20),
            profiler_gpu_mode: crate::gpu_profiler_ui::Mode::Hardware, profiler_gpu_sample: Some((12, "Ready", None)),
        };
        let mut log = SlowLog::default();
        log.record(record(120, 120));
        log.record(record(820, 700));
        log.record(record(1330, 510));
        assert!(log.expire(start + ms(5119), false).is_none());
        let (peak, frames) = log.expire(start + ms(5120), false).unwrap();
        assert_eq!((peak.score(), frames), (ms(700), 3));
        assert_eq!((peak.profiler_selected_frame_no, peak.profiler_gpu_sample), (Some(12), Some((12, "Ready", None))));
        log.record(record(5250, 130));
        assert_eq!(log.expire(start + ms(5300), true).unwrap().1, 1);
        log.record(record(5500, 140));
        assert!(log.expire(start + ms(10500), false).is_none());
        assert!(log.deadline.is_none());
    }

    #[test]
    fn pre_redraw_reconcile_counts_once_with_or_without_a_previous_redraw() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        for (previous, expected) in [(None, ms(100)), (Some(start), ms(110))] {
            let mut timing = Timing::start_at(start + ms(100), previous);
            timing.pre_redraw_reconcile = Some(ms(65));
            timing.pre_redraw_os_drop_publish = Some(ms(25));
            timing.uia_gate_refresh = Some(ms(12));
            timing.uia_publish = Some(ms(4));
            let end = start + ms(110);
            assert_eq!(timing.redraw_cycle(end), expected);
            assert_eq!(timing.slow_reasons(end), (true, false));
        }
    }

    #[test]
    fn consecutive_frames_distinguish_previous_tail_from_current_redraw_cycle() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        let mut first = Timing::start_at(start, None);
        first.present_finished = Some(start + ms(5));
        first.begin_present_record(0, None, first.present_finished, 0);
        let first_end = start + ms(120);
        assert_eq!(first.slow_reasons(first_end), (true, false));

        let mut next = Timing::start_at(start + ms(150), Some(first_end));
        next.present_finished = Some(start + ms(160));
        next.begin_present_record(1, first.present_finished, Some(start + ms(158)), 1);
        assert_eq!(next.idle, Some(ms(30)));
        assert_eq!(next.tail.present_interval, Some(ms(153)));
        assert_eq!(next.slow_reasons(start + ms(160)), (false, true));
        assert_eq!(next.slow_reasons(start + ms(220)), (true, true));
    }
}
