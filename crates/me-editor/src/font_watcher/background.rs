//! A single native font observation worker. Only the editor thread publishes snapshots.

use super::{MAX_RETRIES, Observation, RETRY_DELAY};
use std::{io, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError}},
    thread::{self, Thread}, time::Instant};

type Wake = dyn Fn() + Send + Sync;
type Observe = dyn Fn(bool, &AtomicBool) -> Observation + Send;

pub(super) struct Background {
    wake: Arc<Wake>,
    worker: Option<Worker>,
    job: Option<Job>,
}

impl Background {
    pub(super) fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self { wake: Arc::new(wake), worker: None, job: None }
    }

    pub(super) fn cancel(&mut self) { self.job = None; }

    pub(super) fn poll(&mut self) -> Result<Option<Observation>, ()> {
        let Some(job) = &self.job else { return Ok(None); };
        match job.result.try_recv() {
            Ok(observation) => { self.job = None; Ok(Some(observation)) }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => { self.cancel(); self.worker = None; Err(()) }
        }
    }

    pub(super) fn schedule(&mut self, start: Instant, retries: u8, observe: impl Fn(bool, &AtomicBool) -> Observation + Send + 'static) -> bool {
        if self.job.is_some() { return true; }
        if self.worker.is_none() {
            match Worker::start(self.wake.clone()) {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => { tracing::warn!("Cannot start font observer: {error}"); return false; }
            }
        }
        let worker = self.worker.as_ref().expect("font worker started");
        let (send, result) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let work = Work { start, retries, cancelled: cancelled.clone(), observe: Box::new(observe), send };
        match worker.requests.try_send(work) {
            Ok(()) => { self.job = Some(Job { cancelled, result, thread: worker.thread.clone() }); true }
            Err(TrySendError::Full(_)) => true,
            Err(TrySendError::Disconnected(_)) => { self.worker = None; false }
        }
    }
}

impl Drop for Background {
    fn drop(&mut self) { self.cancel(); }
}

struct Job {
    cancelled: Arc<AtomicBool>,
    result: Receiver<Observation>,
    thread: Thread,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.thread.unpark();
    }
}

struct Worker {
    requests: SyncSender<Work>,
    thread: Thread,
}

impl Worker {
    fn start(wake: Arc<Wake>) -> io::Result<Self> {
        let (requests, incoming) = mpsc::sync_channel::<Work>(1);
        let worker = thread::Builder::new().name("font-asset-observer".into()).spawn(move || {
            while let Ok(work) = incoming.recv() { work.run(wake.as_ref()); }
        })?;
        Ok(Self { requests, thread: worker.thread().clone() })
    }
}

struct Work {
    start: Instant,
    retries: u8,
    cancelled: Arc<AtomicBool>,
    observe: Box<Observe>,
    send: SyncSender<Observation>,
}

impl Work {
    fn run(mut self, wake: &Wake) {
        loop {
            while !self.cancelled.load(Ordering::Acquire) {
                let wait = self.start.saturating_duration_since(Instant::now());
                if wait.is_zero() { break; }
                thread::park_timeout(wait);
            }
            if self.cancelled.load(Ordering::Acquire) { return; }
            let final_read = self.retries >= MAX_RETRIES;
            let observation = (self.observe)(final_read, &self.cancelled);
            if self.cancelled.load(Ordering::Acquire) { return; }
            if !final_read && matches!(&observation, Observation::PendingWrite) {
                self.retries += 1;
                self.start = Instant::now() + RETRY_DELAY;
                continue;
            }
            let needs_redraw = matches!(&observation, Observation::NeedsImport | Observation::Ready { .. });
            if self.send.send(observation).is_ok() && needs_redraw && !self.cancelled.load(Ordering::Acquire) { wake(); }
            return;
        }
    }
}

#[cfg(test)]
mod tests;
