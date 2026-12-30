use super::*;

fn plan(input: &str) -> Plan { serde_json::from_str(input).unwrap() }

#[test]
fn validates_gate_identity_order_and_timeout() {
    let gate = r#"{"schema":1,"timeout_ms":100,"gates":[{"id":"join","frame":2},{"id":"score","frame":3,"capture":true}]}"#;
    assert!(plan(gate).validate(3).is_ok());
    assert!(plan(gate).validate(2).unwrap_err().contains("ordered"));
    assert!(plan(&gate.replace("score", "JOIN")).validate(3).unwrap_err().contains("duplicate"));
    assert!(plan(&gate.replace("score", "../score")).validate(3).unwrap_err().contains("invalid"));
    assert!(plan(&gate.replace("\"frame\":3", "\"frame\":2")).validate(3).unwrap_err().contains("ordered"));
    assert!(plan(&gate.replace("\"frame\":2", "\"frame\":0")).validate(3).unwrap_err().contains("ordered"));
    assert!(plan(&gate.replace("100", "0")).validate(3).unwrap_err().contains("timeout_ms"));
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let id = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("me-player-replay-control-{}-{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn gate_receipts_match_and_reused_directories_fail() {
    let scratch = Scratch::new();
    let path = scratch.0.join("test.json");
    fs::write(&path, r#"{"schema":1,"timeout_ms":2000,"gates":[{"id":"score","frame":1}]}"#).unwrap();
    let mut control = ReplayControl::load(&path, 1).unwrap();
    let directory = path.with_extension("gates");
    assert!(ReplayControl::load(&path, 1).err().unwrap().contains("fresh"));
    let release_capture = |_: &mut App, _: &Path| panic!("gate does not request a screenshot");
    let arrival = directory.join("gate-score.arrived.json");
    let released = directory.join("gate-score.released.json");
    let release = directory.join("gate-score.release.json");

    thread::scope(|scope| {
        scope.spawn(|| {
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                match fs::read(&arrival) {
                    Ok(data) => {
                        let receipt: Receipt<'_> = serde_json::from_slice(&data).unwrap();
                        assert_eq!((receipt.id, receipt.frame, receipt.fixed_step), ("score", 1, 1));
                        assert!(!released.exists());
                        publish(&release, &receipt).unwrap();
                        break;
                    }
                    Err(err) if err.kind() == io::ErrorKind::NotFound && Instant::now() < deadline => thread::yield_now(),
                    Err(err) => panic!("wait for arrival: {err}"),
                }
            }
        });
        let mut app = App::new();
        control.after_step(&mut app, 1, 1, None, release_capture).unwrap();
        control.finish().unwrap();
    });
    assert_eq!(fs::read(arrival).unwrap(), fs::read(released).unwrap());
}

#[test]
fn gate_rejects_another_process_release_and_times_out() {
    let scratch = Scratch::new();
    let path = scratch.0.join("release.json");
    let receipt = Receipt { id: "held", pid: 1, frame: 2, fixed_step: 2, capture: None };
    let stale = Receipt { pid: 2, ..receipt };
    let error = wait_for_release(&path, &receipt, Duration::from_millis(2)).unwrap_err();
    assert!(error.contains("timed out at frame 2"), "{error}");
    publish(&path, &stale).unwrap();
    let error = wait_for_release(&path, &receipt, Duration::from_secs(1)).unwrap_err();
    assert!(error.contains("does not match"), "{error}");
}
