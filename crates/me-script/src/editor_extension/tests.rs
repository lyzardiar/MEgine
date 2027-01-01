use super::{
    EditorExtensionHost, INPUT_LIMIT, MAX_PROJECT_IO_CALLS, MAX_PROJECT_WRITE_BYTES,
    NoopExtensionHost, RESULT_LIMIT, V2_RESULT_LIMIT, call_entry_with_host, run,
};
use std::collections::HashMap;

const HELLO: &str = "function run(context) { return context.name; }";

#[derive(Default)]
struct MemoryExtensionHost {
    files: HashMap<String, String>,
    allow_read: bool,
    allow_write: bool,
    write_calls: usize,
}

impl EditorExtensionHost for MemoryExtensionHost {
    fn read_project_file(&mut self, rel_path: &str) -> Result<String, String> {
        if !self.allow_read {
            return Err("project.read permission not granted".into());
        }
        self.files
            .get(rel_path)
            .cloned()
            .ok_or_else(|| format!("missing file: {rel_path}"))
    }

    fn write_project_file(&mut self, rel_path: &str, content: &str) -> Result<(), String> {
        self.write_calls += 1;
        if !self.allow_write {
            return Err("project.write permission not granted".into());
        }
        self.files.insert(rel_path.to_owned(), content.to_owned());
        Ok(())
    }
}

#[test]
fn runs_with_a_json_snapshot() {
    let source = "function run(context) { return context.selection.map(item => item.name).join(', '); }";
    assert_eq!(run(source, r#"{"selection":[{"name":"Alpha"},{"name":"玩家"}]}"#).unwrap(), "Alpha, 玩家");
    assert!(run(HELLO, "{").unwrap_err().contains("context JSON"));
    assert!(run("function broken(", "{}").unwrap_err().contains("source failed"));
    assert!(run("var run = 42", "{}").unwrap_err().contains("define function run(context)"));
    assert!(run("function run() { return new String('wrapped'); }", "{}").unwrap_err().contains("must return a string"));
    assert!(run(r"function run() { return '\ud800'; }", "{}").unwrap_err().contains("valid UTF-8"));
}

#[test]
fn enforces_limits_in_bytes() {
    let source = format!("{HELLO}{}", " ".repeat(INPUT_LIMIT - HELLO.len()));
    let snapshot = format!(r#"{{"name":"ok"}}{}"#, " ".repeat(INPUT_LIMIT - r#"{"name":"ok"}"#.len()));
    assert_eq!(run(&source, &snapshot).unwrap(), "ok");
    assert!(run(&(source + " "), "{}").unwrap_err().contains("source exceeds 64 KiB"));
    assert!(run(HELLO, &(snapshot + " ")).unwrap_err().contains("context exceeds 64 KiB"));
    assert_eq!(run("function run() { return 'é'.repeat(1024); }", "{}").unwrap().len(), RESULT_LIMIT);
    assert!(run("function run() { return 'é'.repeat(1025); }", "{}").unwrap_err().contains("2048 UTF-8 bytes"));
    let error = run("function run() { throw new Error('玩家'.repeat(400)); }", "{}").unwrap_err();
    assert!(error.contains("玩家") && error.len() < RESULT_LIMIT);
}

#[test]
fn rejects_async_work_without_running_jobs() {
    for source in [
        "async function run() { return 'async'; }",
        "function run() { return Promise.resolve('async'); }",
        "function run() { Promise.resolve().then(() => { while (true) {} }); return 'sync'; }",
        "function run() { new Promise(() => {}); return 'sync'; }",
        "function run() { queueMicrotask(() => { while (true) {} }); return 'sync'; }",
        "Promise.resolve(); function run() { throw 'must not run'; }",
    ] {
        assert!(run(source, "{}").unwrap_err().contains("complete synchronously"), "{source}");
    }
}

#[test]
fn isolates_globals_and_has_no_host_capabilities() {
    let source = "function run() { globalThis.previous = 'stale'; return ['ME', 'fetch', 'WebSocket', 'XMLHttpRequest', 'setTimeout', 'std', 'os', 'Worker', 'Atomics', 'SharedArrayBuffer'].filter(name => typeof globalThis[name] !== 'undefined').join(','); }";
    assert_eq!(run(source, "{}").unwrap(), "");
    assert_eq!(run("function run() { return typeof previous; }", "{}").unwrap(), "undefined");
    assert!(run("function run() { return import('./project-script.js'); }", "{}").is_err());
}

#[test]
fn reports_errors_and_timeouts_then_recovers() {
    assert!(run("function run() { throw new Error('broken extension'); }", "{}").unwrap_err().contains("broken extension"));
    assert!(run("function run() { throw 'plain error'; }", "{}").unwrap_err().contains("plain error"));
    for source in [
        "while (true) {} function run() { return ''; }",
        "function run() { while (true) {} }",
        "function run() { const error = new Error(); Object.defineProperty(error, 'message', { get() { while (true) {} } }); throw error; }",
    ] {
        assert!(run(source, "{}").unwrap_err().contains("execution exceeded 50 ms"), "{source}");
        assert_eq!(run(HELLO, r#"{"name":"recovered"}"#).unwrap(), "recovered");
    }
}

#[test]
fn v1_does_not_expose_me_ext_global() {
    assert_eq!(run("function run() { return typeof MEExt; }", "{}").unwrap(), "undefined");
}

#[test]
fn v2_calls_named_entry_with_host_io_and_returns_json() {
    let mut host = MemoryExtensionHost {
        files: HashMap::from([("Assets/config.txt".into(), "alpha".into())]),
        allow_read: true,
        allow_write: true,
        write_calls: 0,
    };
    let source = r#"
        function renderPanel(ctx) {
            const current = MEExt.readProjectFile("Assets/config.txt");
            MEExt.writeProjectFile("Assets/out.txt", current + ":" + ctx.tag);
            return { ok: true, value: current + ":" + ctx.tag, frozen: Object.isFrozen(MEExt) };
        }
    "#;
    let out = call_entry_with_host(source, "renderPanel", r#"{"tag":"v2"}"#, V2_RESULT_LIMIT, &mut host).unwrap();
    assert_eq!(out, r#"{"ok":true,"value":"alpha:v2","frozen":true}"#);
    assert_eq!(host.files.get("Assets/out.txt").map(String::as_str), Some("alpha:v2"));

    let arr_out = call_entry_with_host("function onAssetImported(ctx) { return [1, ctx.id]; }", "onAssetImported", r#"{"id":"x"}"#, 64, &mut host).unwrap();
    assert_eq!(arr_out, "[1,\"x\"]");
    assert!(call_entry_with_host("function big() { return 'a'.repeat(50); }", "big", "{}", 16, &mut host).unwrap_err().contains("16 UTF-8 bytes"));
    assert!(call_entry_with_host("function big() { return { s: 'x'.repeat(20000) }; }", "big", "{}", 64 * 1024, &mut host).unwrap_err().contains("16384 UTF-8 bytes"));
}

#[test]
fn v2_enforces_host_permissions_and_call_limit() {
    let mut noop = NoopExtensionHost;
    assert!(call_entry_with_host(
        r#"function run() { return MEExt.readProjectFile("a.txt"); }"#,
        "run",
        "{}",
        V2_RESULT_LIMIT,
        &mut noop,
    ).unwrap_err().contains("project.read permission not granted"));
    assert!(call_entry_with_host(
        r#"function run() { MEExt.writeProjectFile("a.txt", "x"); return "ok"; }"#,
        "run",
        "{}",
        V2_RESULT_LIMIT,
        &mut noop,
    ).unwrap_err().contains("project.write permission not granted"));

    let mut host = MemoryExtensionHost {
        files: HashMap::from([("f".into(), "ok".into())]),
        allow_read: true,
        allow_write: true,
        write_calls: 0,
    };
    let exact_cap = format!(
        "function run() {{ let out = ''; for (let i = 0; i < {MAX_PROJECT_IO_CALLS}; i++) out = MEExt.readProjectFile('f'); return out; }}"
    );
    assert_eq!(call_entry_with_host(&exact_cap, "run", "{}", V2_RESULT_LIMIT, &mut host).unwrap(), "ok");

    let over_cap = format!(
        "function run() {{ for (let i = 0; i < {}; i++) MEExt.readProjectFile('f'); return 'nope'; }}",
        MAX_PROJECT_IO_CALLS + 1
    );
    assert!(call_entry_with_host(&over_cap, "run", "{}", V2_RESULT_LIMIT, &mut host).unwrap_err().contains("project I/O call limit"));
}

#[test]
fn v2_rejects_async_and_enforces_timeout() {
    let mut host = NoopExtensionHost;
    for source in [
        "async function renderInspector() { return { ok: true }; }",
        "function renderInspector() { return Promise.resolve('nope'); }",
        "function renderInspector() { Promise.resolve().then(() => {}); return {}; }",
    ] {
        assert!(call_entry_with_host(source, "renderInspector", "{}", V2_RESULT_LIMIT, &mut host).unwrap_err().contains("complete synchronously"), "{source}");
    }
    assert!(call_entry_with_host(
        "function onPanelAction() { while (true) {} }",
        "onPanelAction",
        "{}",
        V2_RESULT_LIMIT,
        &mut host,
    ).unwrap_err().contains("execution exceeded 50 ms"));
    assert_eq!(
        call_entry_with_host("function onPanelAction(c) { return c.ok; }", "onPanelAction", r#"{"ok":"back"}"#, V2_RESULT_LIMIT, &mut host).unwrap(),
        "back"
    );
}

#[test]
fn v2_rejects_oversized_project_write_before_invoking_host() {
    let mut host = MemoryExtensionHost {
        allow_write: true,
        ..Default::default()
    };
    let over = format!(
        "function run() {{ MEExt.writeProjectFile('big.txt', 'x'.repeat({})); return 'nope'; }}",
        MAX_PROJECT_WRITE_BYTES + 1
    );
    let err = call_entry_with_host(&over, "run", "{}", V2_RESULT_LIMIT, &mut host).unwrap_err();
    assert!(err.contains(&MAX_PROJECT_WRITE_BYTES.to_string()), "{err}");
    assert_eq!(host.write_calls, 0);
    assert!(!host.files.contains_key("big.txt"));

    let exact = format!(
        "function run() {{ MEExt.writeProjectFile('ok.txt', 'x'.repeat({MAX_PROJECT_WRITE_BYTES})); return 'ok'; }}"
    );
    assert_eq!(call_entry_with_host(&exact, "run", "{}", V2_RESULT_LIMIT, &mut host).unwrap(), "ok");
    assert_eq!(host.write_calls, 1);
    assert_eq!(host.files.get("ok.txt").map(String::len), Some(MAX_PROJECT_WRITE_BYTES));
}
