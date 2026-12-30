use super::*;
use std::sync::mpsc::{self, Sender};

fn draft(prefs: &mut Preferences, endpoint: &str, model: &str, key: &str) {
    prefs.field("PrefEndpoint").unwrap().0.push_str(endpoint);
    prefs.field("PrefModel").unwrap().0.push_str(model);
    prefs.field("PrefApiKey").unwrap().0.push_str(key);
}

fn pending(prefs: &mut Preferences) -> Sender<Result<String, String>> {
    let (send, receive) = mpsc::channel();
    prefs.start_probe(|_| Ok(Box::new(move || receive.try_recv().ok()))).unwrap();
    send
}

#[test]
fn legacy_profile_migrates_and_serializes_without_legacy_field() {
    let mut saved: Saved = ron::from_str(r#"(slate:true,autosave:120,shortcuts:(Some('M'),None,None),copilot:Some((endpoint:"https://api.example/v1",model:"legacy")))"#).unwrap();
    migrate(&mut saved);
    assert_eq!(saved.copilot_active, Some(1));
    assert_eq!(saved.copilot_profiles[0].model, "legacy");
    assert!(saved.slate && saved.autosave == 120 && saved.shortcuts[0] == Some('M'));
    let text = ron::to_string(&saved).unwrap();
    assert!(!text.contains("copilot:"));
    let mut loaded: Saved = ron::from_str(&text).unwrap();
    migrate(&mut loaded);
    assert_eq!(loaded.copilot_profiles.len(), 1);
    assert_eq!(loaded.copilot_active, Some(1));
}

#[test]
fn connection_test_waits_for_completion_and_discards_response_body() {
    let mut prefs = Preferences::default();
    draft(&mut prefs, "https://api.example/v1", "model", "ephemeral");
    let send = pending(&mut prefs);
    assert!(prefs.copilot_probe_status().1);
    assert!(!prefs.tick_probe());
    send.send(Ok("untrusted response".into())).unwrap();
    assert!(prefs.tick_probe());
    assert_eq!(prefs.copilot_probe_status(), ("Connection succeeded.", false));
    assert!(!prefs.tick_probe());

    let send = pending(&mut prefs);
    send.send(Err("private response data".into())).unwrap();
    assert!(prefs.tick_probe());
    assert_eq!(prefs.copilot_probe_status(), ("Connection failed. Check API settings.", false));
    assert!(prefs.saved.copilot_profiles.is_empty());
    assert_eq!(prefs.key_draft, "ephemeral");
}

#[test]
fn connection_test_shows_fixed_http_and_timeout_hints() {
    let mut prefs = Preferences::default();
    draft(&mut prefs, "https://api.example/v1", "model", "");
    for (code, expected) in [
        (401, "Enter an API key and test again."), (403, "Access denied. Check model permissions."),
        (404, "Check the API endpoint and model ID."), (429, "Rate limited. Try again later."),
        (503, "Model service failed. Try again later."), (418, "Connection failed. Check API settings."),
    ] {
        let send = pending(&mut prefs);
        send.send(Err(format!("The model API returned HTTP {code}. Upstream private body."))).unwrap();
        assert!(prefs.tick_probe());
        assert_eq!(prefs.copilot_probe_status(), (expected, false));
    }
    prefs.field("PrefApiKey").unwrap().0.push_str("session-fixture");
    let send = pending(&mut prefs);
    send.send(Err("The model API returned HTTP 401. Upstream private body.".into())).unwrap();
    assert!(prefs.tick_probe());
    assert_eq!(prefs.copilot_probe_status(), ("API key rejected. Replace it and retry.", false));
    let send = pending(&mut prefs);
    send.send(Err("The model request timed out.".into())).unwrap();
    assert!(prefs.tick_probe());
    assert_eq!(prefs.copilot_probe_status(), ("Connection test timed out.", false));
}

#[test]
fn connection_test_discards_cancelled_and_edited_draft_replies() {
    let mut prefs = Preferences::default();
    draft(&mut prefs, "https://api.example/v1", "model", "ephemeral");
    let old = pending(&mut prefs);
    prefs.field("PrefModel").unwrap().0.push('2');
    assert!(old.send(Ok("stale".into())).is_err());
    assert!(!prefs.tick_probe());
    assert_eq!(prefs.copilot_probe_status(), ("", false));

    let cancelled = pending(&mut prefs);
    prefs.cancel_copilot_probe();
    assert!(cancelled.send(Ok("cancelled".into())).is_err());
    let closed = pending(&mut prefs);
    prefs.end();
    assert!(closed.send(Err("closed".into())).is_err());
    assert!(!prefs.tick_probe());
    assert!(prefs.key_draft.is_empty());
}

fn assert_profile_exchange(server: &std::net::TcpListener, state: &mut EditorState, app: &mut me_app::App, model: &str, expected: &[(&str, &str)]) {
    use std::{io::{BufRead, BufReader, Read, Write}, time::{Duration, Instant}};

    let prompt = expected.last().unwrap().1;
    assert!(state.submit_agent_prompt(prompt.into(), app, None), "{}", state.agent.ui.status);
    assert!(state.agent_busy(), "{}", state.agent.ui.status);
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut stream = loop {
        match server.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "No request for {model}");
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => panic!("Could not accept the loopback request: {error}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    stream.set_write_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut reader = BufReader::new(&mut stream);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).unwrap();
    assert_eq!(request_line.trim_end(), format!("POST /v1/{model}/chat/completions HTTP/1.1"));
    let mut length = None;
    let mut authorization = Vec::new();
    for line in reader.by_ref().lines() {
        let line = line.unwrap();
        if line.is_empty() { break; }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") { length = Some(value.trim().parse().unwrap()); }
            if name.eq_ignore_ascii_case("authorization") { authorization.push(value.trim().to_owned()); }
        }
    }
    assert_eq!(authorization, [format!("Bearer fixture-{model}")]);
    let mut body = vec![0; length.expect("Missing request body length")];
    reader.read_exact(&mut body).unwrap();
    let request: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(request["model"], model);
    let messages = request["messages"].as_array().unwrap();
    assert_eq!(messages[0]["role"], "system");
    let expected: Vec<_> = expected.iter().map(|(role, content)| serde_json::json!({"role":role,"content":content})).collect();
    assert_eq!(&messages[1..], expected.as_slice());

    let reply = format!("Reply to {prompt}");
    let body = serde_json::json!({"choices":[{"message":{"content":reply}}]}).to_string();
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    drop(stream);
    while state.agent_busy() {
        assert!(Instant::now() < deadline, "No reply for {model}");
        state.step_agent_if_running(app, None);
        std::thread::sleep(Duration::from_millis(5));
    }
    let last = state.agent.orchestrator.sessions.active().turns.last().unwrap();
    assert_eq!(last.role, me_agent::TurnRole::Assistant);
    assert_eq!(last.content, reply);
}

#[test]
fn configured_profile_switch_isolates_outbound_history_and_credentials() {
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-tests/model-profiles");
    std::fs::create_dir_all(&scratch).unwrap();
    let stage = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    let mut state = EditorState::for_project(stage.path().to_path_buf(), assets);
    let mut app = me_app::App::new();
    state.agent.orchestrator.sessions.active_mut().push_turn(me_agent::TurnRole::User, "Existing local turn", Vec::new(), None);

    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let addr = server.local_addr().unwrap();
    state.external_projects.preferences.tab = Tab::Copilot;
    for model in ["profile-a", "profile-b"] {
        assert!(command("PrefCopilotNew", &mut state));
        draft(&mut state.external_projects.preferences, &format!("http://{addr}/v1/{model}"), model, &format!("fixture-{model}"));
        assert!(command("PrefCopilotSave", &mut state));
    }
    assert_eq!(state.copilot_profile_labels().len(), 2);

    let switch = |index, state: &mut EditorState, app: &mut me_app::App| {
        crate::control_actions::route_dynamic_click(&format!("AgentSelectProfile_{index}"), false, state, app, None);
        assert_eq!(state.copilot_profile_index(), Some(index));
    };
    switch(0, &mut state, &mut app);
    assert_profile_exchange(&server, &mut state, &mut app, "profile-a", &[("user", "A first")]);
    assert_profile_exchange(&server, &mut state, &mut app, "profile-a", &[("user", "A first"), ("assistant", "Reply to A first"), ("user", "A follow-up")]);

    switch(1, &mut state, &mut app);
    assert_profile_exchange(&server, &mut state, &mut app, "profile-b", &[("user", "B first")]);
    switch(0, &mut state, &mut app);
    assert_profile_exchange(&server, &mut state, &mut app, "profile-a", &[("user", "A after switching back")]);
}
