use super::*;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};

fn mock(status: &'static str, headers: &'static str, body: Vec<u8>) -> (Config, JoinHandle<(String, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = Config::new(&format!("http://{}/v1/", listener.local_addr().unwrap()), "test-model").unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        stream.set_write_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut reader = BufReader::new(&mut stream);
        let mut all_headers = String::new();
        let mut length = 0;
        loop {
            let mut line = String::new();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" { break; }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") { length = value.trim().parse().unwrap(); }
            all_headers.push_str(&line);
        }
        let mut request = vec![0; length];
        reader.read_exact(&mut request).unwrap();
        write!(stream, "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
        let _ = stream.write_all(&body);
        (all_headers, serde_json::from_slice(&request).unwrap())
    });
    (config, server)
}

fn await_reply(request: &mut Request) -> Result<String, String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(result) = request.poll() { return result; }
        assert!(Instant::now() < deadline, "the loopback model did not respond");
        thread::sleep(Duration::from_millis(5));
    }
}

fn messages() -> Vec<(String, String)> { vec![("user".into(), "场景在哪？".into())] }

#[test]
fn scene_calls_use_explicit_credentials_and_require_an_opted_in_turn() {
    let args = json!({"shape":"cube","name":"Tower","position":[1.5,2.0,0.0]}).to_string();
    let call = json!({"type":"function","function":{"name":"spawn_primitive","arguments":args}});
    let body = json!({"choices":[{"message":{"content":null,"tool_calls":[call]}}]}).to_string().into_bytes();
    let (normal, http) = mock("200 OK", "", body.clone());
    assert!(await_reply(&mut normal.start(messages()).unwrap()).is_err());
    assert!(http.join().unwrap().1.get("tools").is_none());

    let (config, http) = mock("200 OK", "", body);
    let config = config.with_api_key("local-fixture").unwrap();
    assert!(config.auth.as_ref().unwrap().is_sensitive());
    let mut request = config.start_scene("add a cube").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let proposal = loop {
        if let Some(result) = request.poll_completion() {
            let Completion::Scene(proposal) = result.unwrap() else { panic!("missing tool proposal"); };
            break proposal;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    };
    let (headers, payload) = http.join().unwrap();
    assert!(headers.to_ascii_lowercase().contains("authorization: bearer local-fixture"));
    assert_eq!(payload["messages"].as_array().unwrap().len(), 2);
    assert_eq!(payload["messages"][1]["content"], "add a cube");
    assert_eq!(payload["tools"].as_array().unwrap().len(), 5);
    let mut app = me_app::App::new();
    app.add_plugin(me_app::CorePlugin).add_plugin(me_render::RenderPlugin).add_plugin(me_scene::ScenePlugin);
    let mut agent = crate::AgentOrchestrator::new();
    let kernel = crate::AgentKernel::new(Default::default());
    agent.sessions.active_mut().push_turn(crate::TurnRole::User, "/scene add a cube", vec![], Some(0));
    agent.stage_scene_tool(proposal, 0).unwrap();
    assert_eq!(agent.pending_scene_edits(&kernel), ["Create cube Tower at [1.5, 2.0, 0.0]"]);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
    agent.run_to_completion(&kernel, &mut crate::AgentHost { app: &mut app, renderer: None }, 2);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 1);
    let record = &agent.sessions.active().turns.last().unwrap().tool_calls[0];
    assert_eq!(record.tool_name, "tx.apply");
    assert!(record.tx_id.is_some());
}

#[test]
fn permits_https_and_plain_loopback_api_bases() {
    let localhost = Config::new("http://localhost:11434/v1/", "qwen-test").unwrap();
    assert_eq!(localhost.endpoint.to_string(), "http://127.0.0.1:11434/v1/chat/completions");
    assert_eq!(localhost.label(), "qwen-test · 127.0.0.1:11434");
    assert!(Config::new("http://[::1]:11434/v1", "qwen-test").is_ok());
    assert!(Config::new("https://api.example.test/v1", "test-model").is_ok());
    for url in ["http://api.example.test/v1", "https://user:pass@api.example.test/v1", "https://api.example.test/v1?key=value", "https://api.example.test/v1#fragment", "http://localhost:invalid/v1"] {
        assert!(Config::new(url, "test-model").is_err(), "accepted {url}");
    }
}

#[test]
fn sends_chat_completions_and_returns_one_reply() {
    let (config, server) = mock("200 OK", "Content-Type: application/json\r\n", br#"{"choices":[{"message":{"content":"Here is the answer."}}]}"#.to_vec());
    let mut request = config.start_request(messages(), Some(HeaderValue::from_static("Bearer fixture-key"))).unwrap();
    assert_eq!(await_reply(&mut request).unwrap(), "Here is the answer.");
    assert!(request.poll().is_none());
    let (headers, payload) = server.join().unwrap();
    assert!(headers.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    assert!(headers.to_ascii_lowercase().contains("authorization: bearer fixture-key\r\n"));
    assert_eq!(payload, json!({"model":"test-model", "messages":[{"role":"user", "content":"场景在哪？"}], "stream":false}));
}

#[test]
fn returns_redirect_and_status_without_following_or_echoing_server_body() {
    let (config, redirect) = mock("302 Found", "Location: /secondary\r\n", Vec::new());
    let mut request = config.start_request(messages(), None).unwrap();
    assert_eq!(await_reply(&mut request).unwrap_err(), "The model API returned HTTP 302.");
    let (headers, _) = redirect.join().unwrap();
    assert!(!headers.to_ascii_lowercase().contains("authorization:"));

    let (config, error) = mock("401 Unauthorized", "", b"private upstream text".to_vec());
    let mut request = config.start_request(messages(), None).unwrap();
    assert_eq!(await_reply(&mut request).unwrap_err(), "The model API returned HTTP 401. No API key was provided.");
    error.join().unwrap();
}

#[test]
fn connection_probe_uses_config_without_sending_chat_context_or_returning_reply_text() {
    let (config, server) = mock("200 OK", "Content-Type: application/json\r\n", br#"{"choices":[{"message":{"content":"private upstream reply"}}]}"#.to_vec());
    let config = config.with_api_key("local-probe-fixture").unwrap();
    let mut request = config.test_connection().unwrap();
    assert_eq!(await_reply(&mut request).unwrap(), "Connection successful.");
    assert!(request.partial().is_empty());
    assert!(request.poll().is_none());
    let (headers, payload) = server.join().unwrap();
    assert!(headers.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    assert!(headers.to_ascii_lowercase().contains("authorization: bearer local-probe-fixture\r\n"));
    assert_eq!(payload, json!({"model":"test-model", "messages":[{"role":"user", "content":"Reply with OK."}], "stream":false}));
}

#[test]
fn connection_probe_classifies_http_failures_without_exposing_configuration_or_response_body() {
    for (status, key, expected) in [
        ("401 Unauthorized", "", "The model API returned HTTP 401. No API key was provided."),
        ("401 Unauthorized", "local-probe-fixture", "The model API returned HTTP 401. The supplied API key was rejected."),
        ("403 Forbidden", "local-probe-fixture", "The model API returned HTTP 403. Access to the API endpoint or model was denied."),
        ("404 Not Found", "", "The model API returned HTTP 404. Check the API base URL and model ID."),
        ("429 Too Many Requests", "", "The model API returned HTTP 429. The rate limit was reached. Try again later."),
        ("502 Bad Gateway", "", "The model API returned HTTP 502. The model service failed. Try again later."),
    ] {
        let details = b"private upstream detail: local-probe-fixture at 127.0.0.1/v1/chat/completions for test-model";
        let (config, server) = mock(status, "", details.to_vec());
        let config = config.with_api_key(key).unwrap();
        assert_eq!(await_reply(&mut config.test_connection().unwrap()).unwrap_err(), expected);
        let (headers, _) = server.join().unwrap();
        assert_eq!(headers.to_ascii_lowercase().contains("authorization:"), !key.is_empty());
    }
}

#[test]
fn connection_probe_rejects_non_chat_success() {
    let (config, server) = mock("200 OK", "Content-Type: text/html\r\n", b"<html>private upstream detail</html>".to_vec());
    assert_eq!(await_reply(&mut config.test_connection().unwrap()).unwrap_err(), "The model API returned an invalid JSON reply.");
    server.join().unwrap();
    let (config, server) = mock("200 OK", "", br#"{"error":"private upstream detail"}"#.to_vec());
    assert_eq!(await_reply(&mut config.test_connection().unwrap()).unwrap_err(), "The model API returned no chat message.");
    server.join().unwrap();
}

#[test]
fn connection_probe_reports_a_closed_loopback_connection_without_endpoint_details() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = Config::new(&format!("http://{}/v1", listener.local_addr().unwrap()), "test-model").unwrap();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream.shutdown(std::net::Shutdown::Both).unwrap();
    });
    assert_eq!(await_reply(&mut config.test_connection().unwrap()).unwrap_err(),
        "Could not connect to the model API. Check the API base URL and network connection.");
    server.join().unwrap();
}

#[test]
fn connection_probe_uses_request_timeout_and_cancellation() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = Config::new(&format!("http://{}/v1", listener.local_addr().unwrap()), "test-model").unwrap();
    let mut request = config.test_connection().unwrap();
    request.deadline = Instant::now();
    assert_eq!(request.poll(), Some(Err(TIMEOUT_ERROR.into())));
    assert!(request.cancelled.load(Ordering::Relaxed));
    assert!(request.poll().is_none());

    let request = config.test_connection().unwrap();
    let cancelled = request.cancelled.clone();
    drop(request);
    assert!(cancelled.load(Ordering::Relaxed));
}

#[test]
fn bounds_model_replies_and_discards_cancelled_requests() {
    let (config, server) = mock("200 OK", "", vec![b'x'; MAX_REPLY_BYTES + 1]);
    let mut request = config.start_request(messages(), None).unwrap();
    assert_eq!(await_reply(&mut request).unwrap_err(), "The model reply exceeds the size limit.");
    server.join().unwrap();

    let (_send, receive) = mpsc::channel();
    let cancelled = Arc::new(AtomicBool::new(false));
    let mut request = Request { receive: Some(receive), cancelled: cancelled.clone(), deadline: Instant::now() + TIMEOUT, deltas: None, partial: String::new() };
    assert!(request.poll().is_none());
    drop(request);
    assert!(cancelled.load(Ordering::Relaxed));
}
