use super::{INPUT_LIMIT, RESULT_LIMIT, run};

const HELLO: &str = "function run(context) { return context.name; }";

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
