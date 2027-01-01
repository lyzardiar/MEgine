//! Loopback-only unit and integration tests for `MENet` (HTTP/HTTPS + WebSocket).

use crate::net::{
    NetClient, ParsedUrl,
    http::{HttpClient, HttpRequest, MAX_HTTP_RESPONSE_BYTES},
    is_loopback_host, sha1, validate_headers,
    websocket::{WebSocketClient, WsEventKind, WsState},
    ws_frame::{
        DecodedFrame, FrameDecoder, MAX_WS_MESSAGE_BYTES, OP_BINARY, OP_CLOSE, OP_CONT, OP_PING,
        OP_PONG, OP_TEXT, encode_client_frame,
    },
};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn send_server_frame(stream: &mut TcpStream, fin: bool, opcode: u8, payload: &[u8]) {
    let mut frame = Vec::with_capacity(payload.len() + 10);
    frame.push((if fin { 0x80 } else { 0x00 }) | (opcode & 0x0f));
    let len = payload.len();
    if len <= 125 {
        frame.push(len as u8);
    } else if len <= u16::MAX as usize {
        frame.push(126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    stream.write_all(&frame).unwrap();
    stream.flush().unwrap();
}

fn read_client_frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
    let mut hdr = [0u8; 2];
    stream.read_exact(&mut hdr).unwrap();
    let opcode = hdr[0] & 0x0f;
    assert_ne!(hdr[1] & 0x80, 0, "client frame must be masked");
    let len = match hdr[1] & 0x7f {
        n @ 0..=125 => n as usize,
        126 => {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).unwrap();
            u16::from_be_bytes(ext) as usize
        }
        _ => {
            let mut ext = [0u8; 8];
            stream.read_exact(&mut ext).unwrap();
            u64::from_be_bytes(ext) as usize
        }
    };
    let mut mask = [0u8; 4];
    stream.read_exact(&mut mask).unwrap();
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).unwrap();
    for (i, b) in payload.iter_mut().enumerate() {
        *b ^= mask[i & 3];
    }
    (opcode, payload)
}

fn read_http_request(stream: &mut TcpStream) -> (String, Vec<(String, String)>, Vec<u8>) {
    let mut buf = Vec::new();
    let mut temp = [0u8; 1024];
    let header_end = loop {
        let n = stream.read(&mut temp).unwrap();
        assert!(n > 0, "unexpected EOF reading HTTP request");
        buf.extend_from_slice(&temp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let head = std::str::from_utf8(&buf[..header_end - 4]).unwrap();
    let mut lines = head.split("\r\n");
    let req_line = lines.next().unwrap().to_owned();
    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_owned();
            if key == "content-length" {
                content_length = val.parse().unwrap_or(0);
            }
            headers.push((key, val));
        }
    }
    let mut body = buf.split_off(header_end);
    while body.len() < content_length {
        let n = stream.read(&mut temp).unwrap();
        assert!(n > 0, "unexpected EOF reading HTTP body");
        body.extend_from_slice(&temp[..n]);
    }
    body.truncate(content_length);
    (req_line, headers, body)
}

fn accept_ws_handshake(stream: &mut TcpStream) -> String {
    let (_, headers, _) = read_http_request(stream);
    let key = headers
        .iter()
        .find(|(k, _)| k == "sec-websocket-key")
        .map(|(_, v)| v.as_str())
        .expect("missing Sec-WebSocket-Key");
    let accept = sha1::ws_accept_key(key);
    let resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    stream.write_all(resp.as_bytes()).unwrap();
    stream.flush().unwrap();
    key.to_owned()
}

fn wait_http(client: &mut HttpClient, id: u64, timeout: Duration) -> crate::net::http::HttpResponse {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(resp) = client.poll_one(id) {
            return resp;
        }
        assert!(Instant::now() < deadline, "timed out waiting for HTTP response {id}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn wait_ws_event<F>(client: &mut WebSocketClient, id: u64, timeout: Duration, mut pred: F) -> WsEventKind
where
    F: FnMut(&WsEventKind) -> bool,
{
    let deadline = Instant::now() + timeout;
    loop {
        for ev in client.poll(Some(id)) {
            if pred(&ev.kind) {
                return ev.kind;
            }
        }
        assert!(Instant::now() < deadline, "timed out waiting for WebSocket event {id}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn sha1_rfc_vectors_and_ws_accept() {
    assert_eq!(to_hex(&sha1::sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    assert_eq!(to_hex(&sha1::sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(
        to_hex(&sha1::sha1(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
        "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
    );
    assert_eq!(sha1::ws_accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
}

#[test]
fn ws_frame_codec_fragmentation_and_validation() {
    let encoded = encode_client_frame(OP_TEXT, b"hello", [1, 2, 3, 4]).unwrap();
    assert_eq!(encoded[0], 0x81);
    assert_eq!(encoded[1], 0x85);
    assert_eq!(&encoded[2..6], &[1, 2, 3, 4]);
    assert!(encode_client_frame(OP_BINARY, &vec![0u8; MAX_WS_MESSAGE_BYTES + 1], [0; 4]).is_err());

    let mut decoder = FrameDecoder::new();
    // Fragmented text with interleaved Ping.
    let mut buf = Vec::new();
    buf.extend_from_slice(&[OP_TEXT, 3, b'h', b'i', b' ']);
    buf.extend_from_slice(&[0x80 | OP_PING, 2, b'p', b'1']);
    buf.extend_from_slice(&[0x80 | OP_CONT, 2, b'o', b'k']);
    assert_eq!(decoder.parse_one(&mut buf).unwrap(), None);
    assert_eq!(decoder.parse_one(&mut buf).unwrap(), Some(DecodedFrame::Ping(b"p1".to_vec())));
    assert_eq!(decoder.parse_one(&mut buf).unwrap(), Some(DecodedFrame::Text("hi ok".into())));

    // Reject masked server frame.
    let mut masked = vec![0x81, 0x80, 0, 0, 0, 0];
    assert!(decoder.parse_one(&mut masked).is_err());
    // Reject RSV bits.
    let mut rsv = vec![0xC1, 0x00];
    assert!(decoder.parse_one(&mut rsv).is_err());
    // Reject fragmented control frame.
    let mut frag_ping = vec![OP_PING, 0x00];
    assert!(decoder.parse_one(&mut frag_ping).is_err());
    // Reject oversized frame (> 1 MiB).
    let mut huge = vec![0x82, 127];
    huge.extend_from_slice(&((MAX_WS_MESSAGE_BYTES as u64) + 1).to_be_bytes());
    assert!(decoder.parse_one(&mut huge).is_err());
}

#[test]
fn url_header_and_loopback_validation() {
    assert!(ParsedUrl::parse("http://127.0.0.1:8080/a?b=1", &["http", "https"], false).is_ok());
    assert!(ParsedUrl::parse("ws://[::1]:9000/sock?x=1", &["ws", "wss"], true).is_ok());
    assert!(ParsedUrl::parse("file:///etc/passwd", &["http", "https"], false).is_err());
    assert!(ParsedUrl::parse("http://127.0.0.1\r\nInjected: 1/", &["http", "https"], false).is_err());
    assert!(ParsedUrl::parse("http://user@127.0.0.1/", &["http", "https"], false).is_err());
    assert!(ParsedUrl::parse("ws://127.0.0.1/#frag", &["ws", "wss"], true).is_err());

    assert!(is_loopback_host("127.0.0.1"));
    assert!(is_loopback_host("localhost"));
    assert!(is_loopback_host("::1"));
    assert!(!is_loopback_host("0.0.0.0"));
    assert!(!is_loopback_host("example.com"));
    assert!(!is_loopback_host("192.168.1.5"));

    assert!(validate_headers(&[("X-Custom".into(), "ok".into())]).is_ok());
    assert!(validate_headers(&[("X-Bad".into(), "a\r\nb".into())]).is_err());
    assert!(validate_headers(&[("Bad Name".into(), "v".into())]).is_err());

    let mut client = HttpClient::with_loopback_only(true);
    assert!(
        client
            .request(HttpRequest {
                url: "http://example.com/".into(),
                method: "GET".into(),
                headers: vec![],
                body: None,
                timeout_ms: Some(1000),
                max_redirects: None,
            })
            .is_err()
    );
}

#[test]
fn http_loopback_get_post_headers_status_and_redirect() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        for _ in 0..4 {
            let (mut stream, _) = listener.accept().unwrap();
            let (req_line, headers, body) = read_http_request(&mut stream);
            let resp = if req_line.starts_with("POST /echo ") {
                let hdr = headers.iter().find(|(k, _)| k == "x-test").map(|(_, v)| v.as_str()).unwrap_or("");
                let out = format!("{hdr}:{}", String::from_utf8_lossy(&body));
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nX-Reply: yes\r\nConnection: close\r\n\r\n{out}", out.len())
            } else if req_line.starts_with("GET /redir ") {
                "HTTP/1.1 302 Found\r\nLocation: /final\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
            } else if req_line.starts_with("GET /final ") {
                "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\ndone".to_owned()
            } else {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 7\r\nConnection: close\r\n\r\nmissing".to_owned()
            };
            stream.write_all(resp.as_bytes()).unwrap();
        }
    });

    let mut client = HttpClient::with_loopback_only(true);
    let id_post = client.request(HttpRequest {
        url: format!("http://{addr}/echo"),
        method: "post".into(),
        headers: vec![("X-Test".into(), "alpha".into())],
        body: Some(b"payload".to_vec()),
        timeout_ms: Some(3000),
        max_redirects: None,
    }).unwrap();
    let r_post = wait_http(&mut client, id_post, Duration::from_secs(3));
    assert!(r_post.ok && r_post.status == 200);
    assert_eq!(r_post.body, "alpha:payload");
    assert!(r_post.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("x-reply") && v == "yes"));

    let id_redir = client.request(HttpRequest {
        url: format!("http://{addr}/redir"),
        method: "GET".into(),
        headers: vec![],
        body: None,
        timeout_ms: Some(3000),
        max_redirects: Some(2),
    }).unwrap();
    let r_redir = wait_http(&mut client, id_redir, Duration::from_secs(3));
    assert!(r_redir.ok && r_redir.body == "done");

    let id_404 = client.request(HttpRequest {
        url: format!("http://{addr}/nope"),
        method: "GET".into(),
        headers: vec![],
        body: None,
        timeout_ms: Some(3000),
        max_redirects: None,
    }).unwrap();
    let r_404 = wait_http(&mut client, id_404, Duration::from_secs(3));
    assert!(!r_404.ok && r_404.status == 404 && r_404.body == "missing");

    server.join().unwrap();
}

#[test]
fn http_timeout_cancel_and_oversized_response_rejected() {
    let slow_l = TcpListener::bind("127.0.0.1:0").unwrap();
    let slow_addr = slow_l.local_addr().unwrap();
    let slow_srv = thread::spawn(move || {
        let (mut s, _) = slow_l.accept().unwrap();
        let _ = read_http_request(&mut s);
        thread::sleep(Duration::from_millis(500));
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
    });

    let huge_l = TcpListener::bind("127.0.0.1:0").unwrap();
    let huge_addr = huge_l.local_addr().unwrap();
    let huge_srv = thread::spawn(move || {
        let (mut s, _) = huge_l.accept().unwrap();
        let _ = read_http_request(&mut s);
        let total = MAX_HTTP_RESPONSE_BYTES + 1024;
        let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n");
        let _ = s.write_all(hdr.as_bytes());
        let chunk = vec![b'a'; 64 * 1024];
        let mut left = total;
        while left > 0 {
            let n = left.min(chunk.len());
            if s.write_all(&chunk[..n]).is_err() {
                break;
            }
            left -= n;
        }
    });

    let mut client = HttpClient::with_loopback_only(true);
    let id_timeout = client.request(HttpRequest {
        url: format!("http://{slow_addr}/slow"), method: "GET".into(), headers: vec![],
        body: None, timeout_ms: Some(150), max_redirects: None,
    }).unwrap();
    let r_timeout = wait_http(&mut client, id_timeout, Duration::from_secs(3));
    assert!(!r_timeout.ok && r_timeout.error.is_some());

    let cancel_l = TcpListener::bind("127.0.0.1:0").unwrap();
    let cancel_addr = cancel_l.local_addr().unwrap();
    let id_cancel = client.request(HttpRequest {
        url: format!("http://{cancel_addr}/cancel"), method: "GET".into(), headers: vec![],
        body: None, timeout_ms: Some(250), max_redirects: None,
    }).unwrap();
    assert!(client.cancel(id_cancel));
    let r_cancel = wait_http(&mut client, id_cancel, Duration::from_secs(3));
    assert!(!r_cancel.ok && r_cancel.cancelled);
    drop(cancel_l);

    let id_huge = client.request(HttpRequest {
        url: format!("http://{huge_addr}/huge"), method: "GET".into(), headers: vec![],
        body: None, timeout_ms: Some(5000), max_redirects: None,
    }).unwrap();
    let r_huge = wait_http(&mut client, id_huge, Duration::from_secs(3));
    assert!(!r_huge.ok && r_huge.error.as_deref().is_some_and(|e| e.contains("exceeds")));

    slow_srv.join().unwrap();
    huge_srv.join().unwrap();
}

#[test]
fn websocket_loopback_text_binary_ping_pong_fragment_and_close() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        accept_ws_handshake(&mut stream);

        // Expect text, echo back fragmented.
        let (op, data) = read_client_frame(&mut stream);
        assert_eq!((op, data.as_slice()), (OP_TEXT, b"hello".as_slice()));
        send_server_frame(&mut stream, false, OP_TEXT, b"hel");
        send_server_frame(&mut stream, true, OP_CONT, b"lo!");

        // Send Ping and expect Pong with exact payload.
        send_server_frame(&mut stream, true, OP_PING, b"beat");
        let (op, pong) = read_client_frame(&mut stream);
        assert_eq!((op, pong.as_slice()), (OP_PONG, b"beat".as_slice()));

        // Expect binary, echo back binary.
        let (op, bin) = read_client_frame(&mut stream);
        assert_eq!((op, bin.as_slice()), (OP_BINARY, &[0u8, 1, 2, 255][..]));
        send_server_frame(&mut stream, true, OP_BINARY, &[9u8, 8, 7]);

        // Expect Close and reply Close.
        let (op, close_payload) = read_client_frame(&mut stream);
        assert_eq!(op, OP_CLOSE);
        send_server_frame(&mut stream, true, OP_CLOSE, &close_payload);
    });

    let mut client = WebSocketClient::with_loopback_only(true);
    let id = client.connect(&format!("ws://{addr}/ws"), vec![], Some(3000)).unwrap();
    wait_ws_event(&mut client, id, Duration::from_secs(3), |k| matches!(k, WsEventKind::Open));
    assert_eq!(client.state(id), WsState::Open);

    assert!(client.send_text(id, "hello".into()).unwrap());
    let text_ev = wait_ws_event(&mut client, id, Duration::from_secs(3), |k| matches!(k, WsEventKind::Message { .. }));
    match text_ev {
        WsEventKind::Message { data, is_binary } => {
            assert!(!is_binary && data == b"hello!");
        }
        other => panic!("unexpected event: {other:?}"),
    }

    assert!(client.send_binary(id, vec![0, 1, 2, 255]).unwrap());
    let bin_ev = wait_ws_event(&mut client, id, Duration::from_secs(3), |k| matches!(k, WsEventKind::Message { .. }));
    match bin_ev {
        WsEventKind::Message { data, is_binary } => {
            assert!(is_binary && data == vec![9, 8, 7]);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    assert!(client.close(id, 1000, "bye".into()).unwrap());
    let close_ev = wait_ws_event(&mut client, id, Duration::from_secs(3), |k| matches!(k, WsEventKind::Close { .. }));
    assert!(matches!(close_ev, WsEventKind::Close { code: 1000, ref reason } if reason == "bye"));

    server.join().unwrap();
}

#[test]
fn websocket_drop_cancels_active_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        accept_ws_handshake(&mut stream);
        let (op, _) = read_client_frame(&mut stream);
        assert_eq!(op, OP_CLOSE);
    });

    {
        let mut net = NetClient::with_loopback_only(true);
        let id = net.ws.connect(&format!("ws://{addr}/drop"), vec![], Some(3000)).unwrap();
        wait_ws_event(&mut net.ws, id, Duration::from_secs(3), |k| matches!(k, WsEventKind::Open));
    }
    server.join().unwrap();
}

#[test]
fn quickjs_host_bridge_runs_http_and_websocket_end_to_end() {
    let http_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let http_addr = http_listener.local_addr().unwrap();
    let http_srv = thread::spawn(move || {
        let (mut s, _) = http_listener.accept().unwrap();
        let _ = read_http_request(&mut s);
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello").unwrap();
    });

    let ws_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ws_addr = ws_listener.local_addr().unwrap();
    let ws_srv = thread::spawn(move || {
        let (mut s, _) = ws_listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        accept_ws_handshake(&mut s);
        let (op, payload) = read_client_frame(&mut s);
        assert_eq!((op, payload.as_slice()), (OP_TEXT, b"ping-js".as_slice()));
        send_server_frame(&mut s, true, OP_TEXT, b"pong-js");
        let (op, close_payload) = read_client_frame(&mut s);
        assert_eq!(op, OP_CLOSE);
        send_server_frame(&mut s, true, OP_CLOSE, &close_payload);
    });

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let bridge = crate::host_api::HostBridge::default();
    context.with(|ctx| {
        bridge.install(&ctx).unwrap();
        let script = format!(
            r#"(() => {{
                if (!Object.isFrozen(MENet) || !Object.isFrozen(MENet.http) || !Object.isFrozen(MENet.websocket)) {{
                    throw new Error("MENet must be frozen");
                }}
                globalThis.__httpId = MENet.http.request({{ url: "http://{http_addr}/hi" }});
                globalThis.__wsId = MENet.websocket.connect("ws://{ws_addr}/js");
                return true;
            }})()"#
        );
        assert!(ctx.eval::<bool, _>(script).unwrap());

        let deadline = Instant::now() + Duration::from_secs(3);
        let (mut got_http, mut ws_sent, mut got_ws_msg, mut got_ws_close) = (false, false, false, false);
        while !(got_http && got_ws_msg && got_ws_close) {
            assert!(Instant::now() < deadline, "timed out in QuickJS MENet loopback test");
            if !got_http {
                let done: bool = ctx
                    .eval(
                        r#"(() => {
                            const r = MENet.http.poll(globalThis.__httpId);
                            if (!r) return false;
                            if (!Object.isFrozen(r) || !r.ok || r.status !== 200 || r.body !== "hello") {
                                throw new Error("bad http response: " + r.body);
                            }
                            return true;
                        })()"#,
                    )
                    .unwrap();
                got_http = done;
            }
            let step: String = ctx
                .eval(
                    r#"(() => {
                        let out = "";
                        for (const ev of MENet.websocket.poll(globalThis.__wsId)) {
                            if (!Object.isFrozen(ev)) throw new Error("event not frozen");
                            if (ev.type === "open") out += "O";
                            if (ev.type === "message" && ev.data === "pong-js" && !ev.isBinary) out += "M";
                            if (ev.type === "close") out += "C";
                        }
                        return out;
                    })()"#,
                )
                .unwrap();
            if step.contains('O') && !ws_sent {
                assert!(ctx.eval::<bool, _>("MENet.websocket.send(globalThis.__wsId, 'ping-js')").unwrap());
                ws_sent = true;
            }
            if step.contains('M') {
                got_ws_msg = true;
                assert!(ctx.eval::<bool, _>("MENet.websocket.close(globalThis.__wsId, 1000, 'ok')").unwrap());
            }
            if step.contains('C') {
                got_ws_close = true;
            }
            thread::sleep(Duration::from_millis(5));
        }
    });

    http_srv.join().unwrap();
    ws_srv.join().unwrap();
}

#[cfg(feature = "editor-extensions")]
#[test]
fn editor_extension_sandbox_does_not_expose_menet_or_web_network_globals() {
    let source = r#"
        function run() {
            return [
                typeof MENet,
                typeof fetch,
                typeof WebSocket,
                typeof XMLHttpRequest,
            ].join(",");
        }
    "#;
    let out = crate::editor_extension::run(source, "{}").unwrap();
    assert_eq!(out, "undefined,undefined,undefined,undefined");
}

#[path = "net_security_tests.rs"]
mod security_tests;
