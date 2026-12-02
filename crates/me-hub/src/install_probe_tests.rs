use super::*;
use me_project::Role;

fn shell(script: &str) -> Command {
    #[cfg(windows)]
    {
        let mut command = Command::new("powershell.exe");
        command.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script]);
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }
}

#[test]
fn role_probe_reports_match_role_build_and_path() {
    let expected = EngineInfo::current(Role::Editor);
    let path = Path::new("bin/editor.exe");
    for reported in [expected.clone(), EngineInfo::current(Role::Cli), EngineInfo { build_id: "wrong-build".into(), ..expected.clone() }] {
        let text = ron::to_string(&reported).unwrap();
        #[cfg(windows)]
        let text = text.replace('\'', "''");
        let mut command = shell(&format!("echo '{text}'"));
        let result = verify(&mut command, path, &expected, &AtomicBool::new(false), Duration::from_secs(3));
        if reported == expected { result.unwrap(); }
        else {
            let err = result.unwrap_err();
            assert_eq!(err.code, "EngineIdentityMismatch");
            assert!(err.message.contains("editor.exe") && err.message.contains("reported"));
        }
    }
}

#[test]
fn role_probe_timeout_and_cancellation_terminate_the_child() {
    #[cfg(windows)]
    let wait = "Start-Sleep -Seconds 30";
    #[cfg(not(windows))]
    let wait = "while :; do :; done";
    let expected = EngineInfo::current(Role::Editor);
    let path = Path::new("bin/editor.exe");

    let start = Instant::now();
    let timeout = verify(&mut shell(wait), path, &expected, &AtomicBool::new(false), Duration::from_millis(150)).unwrap_err();
    assert_eq!(timeout.code, "EngineUnavailable");
    assert!(timeout.message.contains("timed out") && timeout.message.contains("editor.exe"));
    assert!(start.elapsed() < Duration::from_secs(3));

    let cancel = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(150));
            cancel.store(true, Ordering::Release);
        });
        let start = Instant::now();
        let err = verify(&mut shell(wait), path, &expected, &cancel, Duration::from_secs(5)).unwrap_err();
        assert_eq!(err.code, "Cancelled");
        assert!(err.message.contains("editor.exe"));
        assert!(start.elapsed() < Duration::from_secs(3));
    });
}
