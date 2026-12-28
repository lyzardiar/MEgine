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
    assert_eq!(await_reply(&mut request).unwrap_err(), "The model API returned HTTP 401.");
    error.join().unwrap();
}

#[test]
fn bounds_model_replies_and_discards_cancelled_requests() {
    let (config, server) = mock("200 OK", "", vec![b'x'; MAX_REPLY_BYTES + 1]);
    let mut request = config.start_request(messages(), None).unwrap();
    assert_eq!(await_reply(&mut request).unwrap_err(), "The model reply exceeds the size limit.");
    server.join().unwrap();

    let (_send, receive) = mpsc::channel();
    let cancelled = Arc::new(AtomicBool::new(false));
    let mut request = Request { receive: Some(receive), cancelled: cancelled.clone(), deadline: Instant::now() + TIMEOUT };
    assert!(request.poll().is_none());
    drop(request);
    assert!(cancelled.load(Ordering::Relaxed));
}
