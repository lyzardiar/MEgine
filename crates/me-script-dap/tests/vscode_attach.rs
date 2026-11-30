use me_script_dap::*;
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::RecvTimeoutError,
    time::{Duration, Instant},
};

/// Set MENGINE_VSCODE_EXE to Code.exe. Set MENGINE_DAP_EDITOR_EXE for the real Editor fixture.
#[test]
#[ignore = "opens an isolated VS Code extension test host"]
fn installed_vscode_debug_server_attach() {
    let executable = env::var_os("MENGINE_VSCODE_EXE").expect("set MENGINE_VSCODE_EXE to the installed VS Code executable");
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = crate_dir.parent().unwrap().parent().unwrap();
    let output = root.join("tmp/docs-artifacts").join(format!("vscode-dap-{}", std::process::id()));
    fs::create_dir_all(&output).unwrap();
    let manifest = root.join("scripts/vscode/mengine-js");
    if let Some(editor) = env::var_os("MENGINE_DAP_EDITOR_EXE") {
        run_editor_fixture(&executable, &editor, crate_dir, root, &output, &manifest);
        return;
    }
    let unregistered = output.join("unregistered-extension");
    fs::create_dir(&unregistered).unwrap();
    let mut declaration: Value = serde_json::from_slice(&fs::read(manifest.join("package.json")).unwrap()).unwrap();
    declaration.as_object_mut().unwrap().remove("contributes");
    write_json(&unregistered.join("package.json"), &declaration);
    for (name, extension) in [("baseline", unregistered.as_path()), ("registered", manifest.as_path())] {
        let registered = name == "registered";
        let probe = output.join(name);
        fs::create_dir(&probe).unwrap();
        run_probe(&executable, crate_dir, &probe, extension, registered);
    }
}

fn write_json(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec_pretty(value).unwrap()).unwrap();
}

struct TestHost(Child);

impl Drop for TestHost {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn wait_until(child: &mut TestHost, deadline: Instant, message: &str) -> std::process::ExitStatus {
    loop {
        if let Some(status) = child.0.try_wait().unwrap() { return status; }
        assert!(Instant::now() < deadline, "{message}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn run_editor_fixture(code: &std::ffi::OsStr, editor: &std::ffi::OsStr, crate_dir: &Path, root: &Path, output: &Path, extension: &Path) {
    let fixture = output.join("editor");
    let workspace = fixture.join("project");
    let editor_log = output.join("editor.log");
    let log = fs::File::create(&editor_log).unwrap();
    let mut host = TestHost(Command::new(fs::canonicalize(editor).unwrap()).current_dir(root)
        .args(["--nographics", "--verify-script-debugger"]).arg(&fixture).arg("--vscode-dap-probe")
        .stdin(Stdio::null()).stdout(log.try_clone().unwrap()).stderr(log).spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(15);
    while !fs::read_to_string(&editor_log).unwrap_or_default().contains("MEngine VS Code probe ready") {
        assert!(host.0.try_wait().unwrap().is_none() && Instant::now() < deadline, "Editor fixture did not start. Inspect {editor_log:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let receipt_path = output.join("receipt.json");
    let log = fs::File::create(output.join("host.log")).unwrap();
    let mut probe = TestHost(Command::new(code)
        .arg("--user-data-dir").arg(output.join("user"))
        .arg("--extensions-dir").arg(output.join("extensions"))
        .arg("--extensionDevelopmentPath").arg(extension)
        .arg("--extensionTestsPath").arg(crate_dir.join("tests/vscode-attach.cjs"))
        .args(["--disable-extensions", "--disable-workspace-trust", "--skip-welcome", "--skip-release-notes"])
        .arg(&workspace).env_remove("ELECTRON_RUN_AS_NODE")
        .env("MENGINE_DAP_VSCODE_RECEIPT", &receipt_path).env("MENGINE_DAP_REGISTERED", "1")
        .env("MENGINE_DAP_EDITOR_FIXTURE", "assets/script-debugger-mvp/Scripts/DebugMover.ts")
        .stdin(Stdio::null()).stdout(log.try_clone().unwrap()).stderr(log).spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(55);
    let status = wait_until(&mut probe, deadline, "VS Code fixture did not exit");
    let receipt: Value = serde_json::from_slice(&fs::read(&receipt_path)
        .unwrap_or_else(|error| panic!("VS Code exit {status}, missing {receipt_path:?}: {error}"))).unwrap();
    assert!(status.success(), "VS Code {status}: {receipt}");
    assert_eq!(receipt["quickJs"], json!({"location": "DebugMover.ts:21", "step": "MathHelper.js:2", "rawDelta": "0.5"}));
    assert!(wait_until(&mut host, deadline, "Editor did not finish its real DAP fixture").success());
    assert!(fs::read_to_string(editor_log).unwrap().contains("restored the Editor snapshot"));
    println!("VS Code {} hit DebugMover.ts:21, stepped into MathHelper.js:2, inspected locals and terminated Play", receipt["version"]);
}

fn run_probe(executable: &std::ffi::OsStr, crate_dir: &Path, probe: &Path, extension: &Path, registered: bool) {
    let (server, engine) = DapServer::start(0).unwrap();
    let workspace = probe.join("workspace");
    fs::create_dir_all(workspace.join(".vscode")).unwrap();
    let fixture = workspace.join("fixture.ts");
    fs::write(&fixture, "const rawDelta: number = 0.5;\n").unwrap();
    write_json(&workspace.join(".vscode/launch.json"), &json!({
        "version": "0.2.0",
        "configurations": [{
            "type": "mengine-js", "request": "attach", "name": "Attach to MEngine Editor",
            "debugServer": server.port(), "localRoot": "${workspaceFolder}"
        }]
    }));
    let receipt_path = probe.join("receipt.json");
    let log = fs::File::create(probe.join("host.log")).unwrap();
    let mut child = TestHost(Command::new(executable)
        .arg("--user-data-dir").arg(probe.join("user"))
        .arg("--extensions-dir").arg(probe.join("extensions"))
        .arg("--extensionDevelopmentPath").arg(extension)
        .arg("--extensionTestsPath").arg(crate_dir.join("tests/vscode-attach.cjs"))
        .args(["--disable-extensions", "--disable-workspace-trust", "--skip-welcome", "--skip-release-notes"])
        .arg(&workspace)
        .env_remove("ELECTRON_RUN_AS_NODE")
        .env("MENGINE_DAP_VSCODE_RECEIPT", &receipt_path)
        .env("MENGINE_DAP_REGISTERED", if registered { "1" } else { "0" })
        .stdin(Stdio::null()).stdout(log.try_clone().unwrap()).stderr(log)
        .spawn().unwrap());

    let mut observed = Observed::default();
    let deadline = Instant::now() + Duration::from_secs(40);
    let status = loop {
        match engine.recv_timeout(Duration::from_millis(25)) {
            Ok(message) => observed.handle(&engine, &fixture, message),
            Err(RecvTimeoutError::Timeout) => {}
            Err(error) => panic!("DAP engine closed during VS Code attach: {error}"),
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "VS Code test host timed out. Inspect {probe:?}");
    };
    while let Ok(message) = engine.try_recv() {
        observed.handle(&engine, &fixture, message);
    }
    let receipt = fs::read(&receipt_path).unwrap_or_else(|error| panic!("VS Code exit {status}, missing {receipt_path:?}: {error}"));
    let receipt: Value = serde_json::from_slice(&receipt).unwrap();
    assert!(status.success(), "VS Code {status}, receipt: {receipt}");
    assert_eq!(receipt["startResult"], registered);
    assert_eq!(observed.attached.is_some(), registered);
    assert_eq!(observed.configured, registered);
    assert_eq!(observed.terminated, registered);
    assert_eq!(observed.detached, registered);
    if registered {
        assert_eq!(receipt["sessionType"], "mengine-js");
        assert_eq!(receipt["debugServer"], server.port());
        assert!(observed.breakpoint);
        let messages = receipt["messages"].as_array().unwrap();
        for expected in [
            "request:initialize", "response:initialize:true", "request:attach", "response:attach:true",
            "event:initialized:", "response:setBreakpoints:true", "response:configurationDone:true",
            "response:threads:true", "response:evaluate:true", "response:terminate:true",
            "event:thread:exited", "response:disconnect:true",
        ] {
            assert!(messages.contains(&json!(expected)), "missing {expected} in {receipt}");
        }
        assert_eq!(messages.iter().filter(|message| **message == "request:initialize").count(), 1);
    }
    println!("VS Code {} registered={registered} start={} TCP attach={} configured={} breakpoint={} terminate={} disconnect={}",
        receipt["version"], receipt["startResult"], observed.attached.is_some(), observed.configured,
        observed.breakpoint, observed.terminated, observed.detached);
}

#[derive(Default)]
struct Observed {
    attached: Option<SessionId>,
    configured: bool,
    breakpoint: bool,
    terminated: bool,
    detached: bool,
}

impl Observed {
    fn handle(&mut self, engine: &EngineEndpoint, fixture: &Path, message: EngineMessage) {
        match message {
            EngineMessage::ClientAttached { session, client_name, local_root } => {
                assert!(self.attached.replace(session).is_none());
                assert!(client_name.as_deref().unwrap_or_default().contains("Visual Studio Code"), "{client_name:?}");
                assert_eq!(fs::canonicalize(PathBuf::from(local_root.unwrap())).unwrap(), fs::canonicalize(fixture.parent().unwrap()).unwrap());
            }
            EngineMessage::ClientConfigured { session } => {
                assert_eq!(Some(session), self.attached);
                self.configured = true;
            }
            EngineMessage::ClientDisconnected { session, reason } => {
                assert_eq!(Some(session), self.attached);
                assert_eq!(reason, DisconnectReason::Requested);
                self.detached = true;
            }
            EngineMessage::Request { id, command } => {
                assert_eq!(Some(id.session()), self.attached);
                let result = match command {
                    Request::SetExceptionBreakpoints { .. } => Ok(Response::Ack),
                    Request::SetBreakpoints { source, breakpoints } => {
                        assert_eq!(fs::canonicalize(&source.path).unwrap(), fs::canonicalize(fixture).unwrap());
                        self.breakpoint |= breakpoints.iter().any(|point| point.line == 1);
                        Ok(Response::Breakpoints(breakpoints.into_iter().map(|point| Breakpoint {
                            id: Some(7), verified: true, source: Some(source.clone()), line: Some(point.line), ..Default::default()
                        }).collect()))
                    }
                    Request::Evaluate { expression, .. } if expression == "rawDelta" => {
                        Ok(Response::Evaluate(Evaluation { result: "0.5".into(), ..Default::default() }))
                    }
                    Request::Terminate => {
                        self.terminated = true;
                        engine.respond(id, Ok(Response::Ack)).unwrap();
                        engine.emit(id.session(), DebugEvent::PlayStopped).unwrap();
                        return;
                    }
                    other => Err(format!("unexpected VS Code request: {other:?}")),
                };
                engine.respond(id, result).unwrap();
            }
        }
    }
}
