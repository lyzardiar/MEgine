use super::*;
use crate::{compositor::EditorCompositor, font_watcher::FontSnapshot};
use me_app::App;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(2);

struct Snapshot;

impl FontSnapshot for Snapshot {
    fn publish(self: Box<Self>, _: &mut App, _: &mut EditorCompositor, _: u64) {}
}

fn ready(marker: u8) -> Observation {
    Observation::Ready { fingerprint: [marker; 32], snapshot: Box::new(Snapshot) }
}

#[test]
fn only_ready_observations_wake_the_window() {
    let (wake, woke) = mpsc::channel();
    let mut background = Background::new(move || { let _ = wake.send(()); });
    assert!(background.schedule(Instant::now(), 0, |_, _| Observation::Unchanged));
    let job = background.job.take().unwrap();
    assert!(matches!(job.result.recv_timeout(TIMEOUT), Ok(Observation::Unchanged)));
    assert!(matches!(woke.try_recv(), Err(TryRecvError::Empty)));
    assert!(background.schedule(Instant::now(), 0, |_, _| ready(4)));
    woke.recv_timeout(TIMEOUT).unwrap();
    assert!(matches!(background.poll(), Ok(Some(Observation::Ready { fingerprint, .. })) if fingerprint == [4; 32]));
}

#[test]
fn a_cancelled_observation_cannot_publish_after_another_project_is_scheduled() {
    let (wake, woke) = mpsc::channel();
    let (start, started) = mpsc::channel();
    let (finish, release) = mpsc::channel();
    let mut background = Background::new(move || { let _ = wake.send(()); });
    assert!(background.schedule(Instant::now(), 0, move |_, cancelled| {
        start.send(()).unwrap();
        release.recv_timeout(TIMEOUT).unwrap();
        assert!(cancelled.load(Ordering::Acquire));
        ready(1)
    }));
    started.recv_timeout(TIMEOUT).unwrap();
    background.cancel();
    assert!(background.schedule(Instant::now(), 0, |_, _| ready(2)));
    finish.send(()).unwrap();
    woke.recv_timeout(TIMEOUT).unwrap();
    assert!(matches!(background.poll(), Ok(Some(Observation::Ready { fingerprint, .. })) if fingerprint == [2; 32]));
    assert!(matches!(woke.try_recv(), Err(TryRecvError::Empty)));
}

#[test]
fn a_disconnected_job_releases_the_slot_and_allows_a_new_worker() {
    let (wake, woke) = mpsc::channel();
    let mut background = Background::new(move || { let _ = wake.send(()); });
    let (send, result) = mpsc::sync_channel(1);
    background.job = Some(Job { cancelled: Arc::new(AtomicBool::new(false)), result, thread: thread::current() });
    drop(send);
    assert!(background.poll().is_err());
    assert!(background.job.is_none());
    assert!(background.schedule(Instant::now(), 0, |_, _| ready(3)));
    woke.recv_timeout(TIMEOUT).unwrap();
    assert!(matches!(background.poll(), Ok(Some(Observation::Ready { fingerprint, .. })) if fingerprint == [3; 32]));
}

#[test]
fn pending_write_retries_on_the_same_job() {
    let (wake, woke) = mpsc::channel();
    let mut background = Background::new(move || { let _ = wake.send(()); });
    assert!(background.schedule(Instant::now(), MAX_RETRIES - 1, |last, _| {
        if last { ready(5) } else { Observation::PendingWrite }
    }));
    woke.recv_timeout(TIMEOUT).unwrap();
    assert!(matches!(background.poll(), Ok(Some(Observation::Ready { fingerprint, .. })) if fingerprint == [5; 32]));
}
