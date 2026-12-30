use super::*;

fn frame(value: Value) -> String { format!("{value}\n") }

fn read(text: &str, listing: bool) -> Result<Completion> {
    decode(text.as_bytes(), listing, &Mutex::default())
}

#[test]
fn accepts_a_catalog_only_during_model_discovery() {
    let first = json!({"id":"example-1", "name":"Example 1"});
    let models = |list: Value| frame(json!({"type":"models","models":list}));
    let good = models(json!([first]));
    let Ok(Completion::Models(entries)) = read(&good, true) else { panic!("catalog missing") };
    assert_eq!(entries[0].id, "example-1");
    assert!(read(&good, false).is_err());
    for invalid in [json!([]), json!([first,first]), json!([{"id":"", "name":"Test"}]), json!([{"id":"x", "name":"A\nB"}])] {
        assert!(read(&models(invalid), true).is_err());
    }
}

#[test]
fn only_text_is_streamed_and_the_authoritative_reply_is_not_appended_twice() {
    let text = frame(json!({"type":"delta", "text":"片段"})) + &frame(json!({"type":"delta", "text":"2"}))
        + &frame(json!({"type":"text","text":"完整回复"}));
    let pending = Mutex::default();
    let Ok(Completion::Text(answer)) = decode(text.as_bytes(), false, &pending) else { panic!("no answer") };
    assert_eq!(answer, "完整回复");
    assert_eq!(pending.into_inner().unwrap(), "片段2");
    assert!(read(&text, true).is_err());
    for bad in [json!({"type":"text", "text":" "}), json!({"type":"tool","text":"body"}),
                json!({"type":"text", "text":"ok", "tool_calls":[]}), json!({"type":"delta", "text":"incomplete"})] {
        assert!(read(&frame(bad), false).is_err());
    }
    assert!(read(text.trim_end(), false).is_err());
}

#[test]
fn errors_are_sanitized_and_both_reply_paths_are_bounded() {
    for (code, error) in [("auth", AUTH), ("setup", SETUP), ("timeout", TIMEOUT_ERROR), ("private detail", FAILED)] {
        assert_eq!(read(&frame(json!({"type":"error", "code":code})), true).err().as_deref(), Some(error));
    }
    assert_eq!(read("private detail\n", false).err().as_deref(), Some(INVALID));
    for kind in ["delta", "text"] {
        let oversized = frame(json!({"type":kind,"text":"a".repeat(MAX_REPLY_BYTES+1)}));
        assert_eq!(read(&oversized, false).err().as_deref(), Some(LARGE));
    }
    assert!(chat("", vec![]).is_err());
    let ask = ("user".to_owned(), "question".to_owned());
    assert!(chat("test", vec![ask.clone(); 129]).is_err());
    for first in [("system", "  "), ("assistant", "orphan reply"), ("user", "")] {
        assert!(chat("test", vec![(first.0.into(), first.1.into()), ask.clone()]).is_err());
    }
    assert!(chat("test", vec![("tool".into(),"example".into()), ("user".into(),"question".into())]).is_err());
    assert!(chat("test", vec![("user".into(),"z".repeat(MAX_REQUEST_BYTES))]).is_err());
}

#[test]
fn poll_drains_delta_once_and_drop_requests_cancellation() {
    let (_send, receive) = mpsc::channel();
    let cancelled = Arc::new(AtomicBool::new(false));
    let deltas = Arc::new(Mutex::new("a".to_owned()));
    let mut request = Request { cancelled: cancelled.clone(), receive: Some(receive), deadline: Instant::now()+TIMEOUT,
        deltas: Some(deltas.clone()), partial: String::new() };
    assert!(request.poll_completion().is_none());
    assert!(request.poll_completion().is_none());
    deltas.lock().unwrap().push_str("文");
    assert!(request.poll_completion().is_none());
    assert_eq!(request.partial(), "a文");
    drop(request);
    assert!(cancelled.load(Ordering::Relaxed));
}

// The process fixture uses only Node's built-in streams. It loads no SDK and has no network access.
#[test]
#[ignore = "requires Node.js"]
fn sdk_process_round_trip_error_timeout_and_stop() {
    let run = |program: &str, stop: &AtomicBool, limit: Duration| {
        let mut cmd = Command::new(node().expect("Node.js"));
        cmd.env_clear().arg("-e").arg(program);
        for key in ["SystemRoot", "WINDIR"] {
            if let Some(value) = std::env::var_os(key) { cmd.env(key, value); }
        }
        let payload = frame(json!({"op":"chat","messages":[{"role":"user","content":"explicit"}]}));
        exchange(cmd, payload.into_bytes(), false, Arc::default(), stop, Instant::now()+limit)
    };
    let stop = AtomicBool::new(false);
    let answer = run(r#"process.stdin.once('data', b => {
        const text = JSON.parse(b).messages[0].content;
        console.log(JSON.stringify({type:'delta',text}));
        console.log(JSON.stringify({type:'text',text}));
    });"#, &stop, Duration::from_secs(8));
    assert!(matches!(answer, Ok(Completion::Text(text)) if text == "explicit"));
    assert_eq!(run("console.log('not a frame')", &stop, Duration::from_secs(8)).err().as_deref(), Some(INVALID));
    let stall = "process.stdin.resume(); process.stdin.on('end', () => process.exit(0))";
    assert_eq!(run(stall, &stop, Duration::from_millis(150)).err().as_deref(), Some(TIMEOUT_ERROR));
    std::thread::scope(|scope| {
        scope.spawn(|| { std::thread::sleep(Duration::from_millis(150)); stop.store(true, Ordering::Relaxed); });
        assert_eq!(run(stall, &stop, Duration::from_secs(8)).err().as_deref(), Some(CANCELLED));
    });
}
