use super::*;
use std::time::Duration;

const DEADLINE: Duration = Duration::from_secs(5);

#[test]
fn debugger_bridge_retains_and_coalesces_wakes_before_wait() {
    let (wake, notified) = bridge_wake();
    assert_eq!(notified.try_recv(), Err(mpsc::TryRecvError::Empty));
    wake();
    wake();
    notified.recv_timeout(DEADLINE).unwrap();
    assert_eq!(notified.try_recv(), Err(mpsc::TryRecvError::Empty));
}

#[test]
fn debugger_bridge_wakes_for_idle_play_and_service_shutdown() {
    let (started, run) = mpsc::sync_channel(0);
    let (progress, done) = mpsc::channel();
    let worker = thread::spawn(move || {
        let service = bind(Path::new("."), 0).unwrap();
        started.send(()).unwrap();
        run.recv().unwrap();
        let options = service.configure(ScriptSessionOptions::editor(".", None), Rc::default());
        assert!(options.debug_hook.is_some());
        service.on_play(true);
        service.on_play(false);
        progress.send(()).unwrap();
        run.recv().unwrap();
        drop(service);
        progress.send(()).unwrap();
    });
    started.recv_timeout(DEADLINE).unwrap();
    thread::sleep(Duration::from_millis(20));
    // Send separate commands after the Bridge has had a chance to return to its wait.
    run.send(()).unwrap();
    done.recv_timeout(DEADLINE).expect("Play Prepare woke the Bridge");
    thread::sleep(Duration::from_millis(20));
    run.send(()).unwrap();
    done.recv_timeout(DEADLINE).expect("Shutdown woke and joined the Bridge");
    worker.join().unwrap();
}

#[test]
fn debugger_bridge_wakes_when_idle_engine_sender_closes() {
    let (wake, notified) = bridge_wake();
    let (mut server, endpoint) = dap::DapServer::start_with_wake(0, wake).unwrap();
    let (_play, changes) = mpsc::channel();
    let (done, finished) = mpsc::channel();
    let worker = thread::spawn(move || {
        let mut bridge = Bridge::new(PathBuf::from("."), endpoint, Arc::default());
        bridge.run(changes, notified);
        done.send(()).unwrap();
    });
    thread::sleep(Duration::from_millis(20));
    server.stop();
    finished.recv_timeout(DEADLINE).expect("Engine closure woke the Bridge");
    worker.join().unwrap();
}
