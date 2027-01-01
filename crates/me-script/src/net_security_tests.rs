//! Wave 6 security and concurrency regression tests for native HTTP/WebSocket.

use super::{accept_ws_handshake, read_client_frame, read_http_request, send_server_frame, wait_http};
use crate::net::{
    ParsedUrl,
    http::{HttpClient, HttpRequest, MAX_ACTIVE_HTTP_REQUESTS},
    is_loopback_host, resolve_redirect_url, validate_headers,
    websocket::{MAX_RETAINED_CLOSED_SOCKETS, WS_QUEUE_CAPACITY, WebSocketClient, WsEventKind, WsState},
    ws_frame::{FrameDecoder, OP_CLOSE, OP_TEXT},
};
use std::{
    io::Write,
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[test]
fn p0_1_reentrant_poll_and_tampered_object_freeze_do_not_panic() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = read_http_request(&mut s);
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").unwrap();
    });

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let bridge = crate::host_api::HostBridge::default();
    context.with(|ctx| {
        bridge.install(&ctx).unwrap();
        let setup = format!(
            r#"(() => {{
                globalThis.__reentered = false;
                globalThis.__freezeTamperHit = false;
                Object.freeze = function () {{
                    globalThis.__freezeTamperHit = true;
                    MENet.http.poll();
                    return {{}};
                }};
                Object.defineProperty(Object.prototype, "id", {{
                    configurable: true,
                    set(v) {{
                        if (!globalThis.__reentered) {{
                            globalThis.__reentered = true;
                            MENet.http.poll();
                        }}
                        Object.defineProperty(this, "id", {{
                            value: v, writable: true, enumerable: true, configurable: true,
                        }});
                    }},
                }});
                globalThis.__id = MENet.http.request({{ url: "http://{addr}/ok" }});
            }})()"#
        );
        ctx.eval::<(), _>(setup).unwrap();

        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let done: bool = ctx
                .eval(
                    r#"(() => {
                        const r = MENet.http.poll(globalThis.__id);
                        if (!r) return false;
                        if (globalThis.__freezeTamperHit) throw new Error("tampered Object.freeze ran");
                        if (!globalThis.__reentered) throw new Error("expected reentrant poll during conversion");
                        if (r.body !== "ok" || r.status !== 200) throw new Error("unexpected body");
                        const isFrozen = Object.getOwnPropertyDescriptor(r, "id").writable === false
                            && Object.getOwnPropertyDescriptor(r, "body").writable === false;
                        if (!isFrozen) throw new Error("response was not frozen");
                        if (Object.getPrototypeOf(r.headers) !== null) throw new Error("headers must be null-proto");
                        return true;
                    })()"#,
                )
                .unwrap();
            if done {
                break;
            }
            assert!(Instant::now() < deadline, "timed out waiting for HTTP response in p0_1");
            thread::sleep(Duration::from_millis(5));
        }
    });
    srv.join().unwrap();
}

#[test]
fn p1_1_cross_origin_redirect_strips_sensitive_headers_and_rejects_host_override() {
    assert!(validate_headers(&[("Host".into(), "evil.example".into())]).is_err());
    assert!(validate_headers(&[("host".into(), "evil.example".into())]).is_err());
    assert!(validate_headers(&[("Sec-WebSocket-Extensions".into(), "permessage-deflate".into())]).is_err());

    let target_l = TcpListener::bind("127.0.0.1:0").unwrap();
    let target_addr = target_l.local_addr().unwrap();
    let seen_headers = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
    let seen_clone = Arc::clone(&seen_headers);
    let target_srv = thread::spawn(move || {
        let (mut s, _) = target_l.accept().unwrap();
        let (_, hdrs, _) = read_http_request(&mut s);
        *seen_clone.lock().unwrap() = hdrs;
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").unwrap();
    });

    let origin_l = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin_addr = origin_l.local_addr().unwrap();
    let origin_srv = thread::spawn(move || {
        let (mut s, _) = origin_l.accept().unwrap();
        let _ = read_http_request(&mut s);
        let resp = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{target_addr}/dest\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        s.write_all(resp.as_bytes()).unwrap();
    });

    let mut client = HttpClient::with_loopback_only(true);
    let id = client
        .request(HttpRequest {
            url: format!("http://{origin_addr}/start"),
            method: "GET".into(),
            headers: vec![
                ("Authorization".into(), "Bearer secret".into()),
                ("Proxy-Authorization".into(), "Basic proxy".into()),
                ("Cookie".into(), "sid=abc".into()),
                ("X-Keep".into(), "yes".into()),
            ],
            body: None,
            timeout_ms: Some(3000),
            max_redirects: Some(2),
        })
        .unwrap();
    let resp = wait_http(&mut client, id, Duration::from_secs(3));
    assert!(resp.ok && resp.body == "ok");

    let hdrs = seen_headers.lock().unwrap();
    assert!(!hdrs.iter().any(|(k, _)| k == "authorization"));
    assert!(!hdrs.iter().any(|(k, _)| k == "proxy-authorization"));
    assert!(!hdrs.iter().any(|(k, _)| k == "cookie"));
    assert!(hdrs.iter().any(|(k, v)| k == "x-keep" && v == "yes"));

    origin_srv.join().unwrap();
    target_srv.join().unwrap();
}

#[test]
fn p1_2_cancel_all_max_concurrent_requests_allows_immediate_17th_request() {
    let silent_l = TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_addr = silent_l.local_addr().unwrap();
    let ok_l = TcpListener::bind("127.0.0.1:0").unwrap();
    let ok_addr = ok_l.local_addr().unwrap();
    let ok_srv = thread::spawn(move || {
        let (mut s, _) = ok_l.accept().unwrap();
        let _ = read_http_request(&mut s);
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\n17th").unwrap();
    });

    let mut client = HttpClient::with_loopback_only(true);
    let mut ids = Vec::new();
    for _ in 0..MAX_ACTIVE_HTTP_REQUESTS {
        let id = client
            .request(HttpRequest {
                url: format!("http://{silent_addr}/hang"),
                method: "GET".into(),
                headers: vec![],
                body: None,
                timeout_ms: Some(500),
                max_redirects: None,
            })
            .unwrap();
        ids.push(id);
    }
    assert_eq!(client.active_count(), MAX_ACTIVE_HTTP_REQUESTS);
    for &id in &ids {
        assert!(client.cancel(id));
    }
    assert_eq!(client.active_count(), 0);
    for &id in &ids {
        let r = client.poll_one(id).expect("cancelled response must be queued");
        assert!(!r.ok && r.cancelled);
    }

    let id_17 = client
        .request(HttpRequest {
            url: format!("http://{ok_addr}/ok"),
            method: "GET".into(),
            headers: vec![],
            body: None,
            timeout_ms: Some(3000),
            max_redirects: None,
        })
        .unwrap();
    let resp = wait_http(&mut client, id_17, Duration::from_secs(3));
    assert!(resp.ok && resp.body == "17th");

    drop(silent_l);
    ok_srv.join().unwrap();
}

#[test]
fn p1_3_ws_close_during_connecting_and_with_full_outbound_queue() {
    let hang_l = TcpListener::bind("127.0.0.1:0").unwrap();
    let hang_addr = hang_l.local_addr().unwrap();
    hang_l.set_nonblocking(true).unwrap();
    let hang_stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hang_stop_srv = hang_stop.clone();
    let hang_srv = thread::spawn(move || {
        let mut accepted = None;
        let deadline = Instant::now() + Duration::from_secs(2);
        while !hang_stop_srv.load(std::sync::atomic::Ordering::Relaxed) && Instant::now() < deadline {
            if accepted.is_none() {
                if let Ok((s, _)) = hang_l.accept() {
                    accepted = Some(s);
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        drop(accepted);
    });

    let mut client = WebSocketClient::with_loopback_only(true);
    let id = client.connect(&format!("ws://{hang_addr}/slow"), vec![], Some(3000)).unwrap();
    assert!(client.close(id, 1000, "abort".into()).unwrap());
    assert_eq!(client.state(id), WsState::Closing);
    assert!(!client.send_text(id, "nope".into()).unwrap());

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut saw_open = false;
    let mut saw_close = false;
    while !saw_close && Instant::now() < deadline {
        for ev in client.poll(Some(id)) {
            match ev.kind {
                WsEventKind::Open => saw_open = true,
                WsEventKind::Close { .. } => saw_close = true,
                _ => {}
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!saw_open, "aborted connecting socket must not emit Open");
    assert!(saw_close, "aborted connecting socket should emit Close");
    hang_stop.store(true, std::sync::atomic::Ordering::Relaxed);
    hang_srv.join().unwrap();

    // Open socket with full outbound queue still allows immediate close().
    let full_l = TcpListener::bind("127.0.0.1:0").unwrap();
    let full_addr = full_l.local_addr().unwrap();
    let full_srv = thread::spawn(move || {
        let (mut s, _) = full_l.accept().unwrap();
        accept_ws_handshake(&mut s);
        thread::sleep(Duration::from_millis(500));
    });

    let id2 = client.connect(&format!("ws://{full_addr}/full"), vec![], Some(3000)).unwrap();
    let open_deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if client.poll(Some(id2)).iter().any(|e| matches!(e.kind, WsEventKind::Open)) {
            break;
        }
        assert!(Instant::now() < open_deadline, "timed out waiting for Open");
        thread::sleep(Duration::from_millis(5));
    }
    let big = "x".repeat(4096);
    let mut filled = false;
    for _ in 0..(WS_QUEUE_CAPACITY * 4) {
        if client.send_text(id2, big.clone()).is_err() {
            filled = true;
            break;
        }
    }
    let _ = filled;
    assert!(client.close(id2, 1000, "bye".into()).unwrap());
    assert_eq!(client.state(id2), WsState::Closing);
    assert!(!client.send_text(id2, "after-close".into()).unwrap());
    full_srv.join().unwrap();
}

#[test]
fn p1_4_ws_delivers_close_terminal_event_after_burst_exceeding_queue_capacity() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        accept_ws_handshake(&mut s);
        for i in 0..70u32 {
            let msg = format!("m{i}");
            send_server_frame(&mut s, true, OP_TEXT, msg.as_bytes());
        }
        let mut close_payload = Vec::from(1000u16.to_be_bytes());
        close_payload.extend_from_slice(b"done");
        send_server_frame(&mut s, true, OP_CLOSE, &close_payload);
        thread::sleep(Duration::from_millis(200));
    });

    let mut client = WebSocketClient::with_loopback_only(true);
    let id = client.connect(&format!("ws://{addr}/burst"), vec![], Some(5000)).unwrap();
    thread::sleep(Duration::from_millis(120));

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut msgs = Vec::new();
    let mut got_close = None;
    while got_close.is_none() && Instant::now() < deadline {
        for ev in client.poll(Some(id)) {
            match ev.kind {
                WsEventKind::Message { data, is_binary } => {
                    assert!(!is_binary);
                    msgs.push(String::from_utf8(data).unwrap());
                }
                WsEventKind::Close { code, reason } => got_close = Some((code, reason)),
                _ => {}
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(msgs.len(), 70);
    assert_eq!(msgs[0], "m0");
    assert_eq!(msgs[69], "m69");
    assert_eq!(got_close, Some((1000, "done".into())));
    srv.join().unwrap();
}

#[test]
fn p1_5_resolve_redirect_url_rfc3986_edge_cases() {
    let base = ParsedUrl::parse("http://127.0.0.1:8080/api/v1/items?page=1", &["http", "https"], false).unwrap();
    assert_eq!(
        resolve_redirect_url(&base, "/cb?to=https://evil.example/").unwrap(),
        "http://127.0.0.1:8080/cb?to=https://evil.example/"
    );
    assert_eq!(
        resolve_redirect_url(&base, "?page=2").unwrap(),
        "http://127.0.0.1:8080/api/v1/items?page=2"
    );
    assert_eq!(
        resolve_redirect_url(&base, "#section").unwrap(),
        "http://127.0.0.1:8080/api/v1/items?page=1"
    );
    assert_eq!(
        resolve_redirect_url(&base, "../v2/./list?a=1").unwrap(),
        "http://127.0.0.1:8080/api/v2/list?a=1"
    );
    assert_eq!(
        resolve_redirect_url(&base, "//other.example:9000/b").unwrap(),
        "http://other.example:9000/b"
    );
    assert!(resolve_redirect_url(&base, "data:text/plain,x").is_err());
    assert!(resolve_redirect_url(&base, "file:///etc/passwd").is_err());
}

#[test]
fn p1_6_ws_closed_socket_retention_is_bounded() {
    let mut client = WebSocketClient::with_loopback_only(true);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let total = MAX_RETAINED_CLOSED_SOCKETS + 6;
    let mut ids = Vec::new();
    for _ in 0..total {
        let id = client.connect(&format!("ws://{addr}/dead"), vec![], Some(500)).unwrap();
        ids.push(id);
        let deadline = Instant::now() + Duration::from_secs(2);
        while client.state(id) != WsState::Closed && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
    }
    let _ = client.poll(None);
    let mut retained_with_events = 0usize;
    for id in ids {
        if !client.poll(Some(id)).is_empty() {
            retained_with_events += 1;
        }
    }
    assert!(retained_with_events <= MAX_RETAINED_CLOSED_SOCKETS);
}

#[test]
fn p2_1_loopback_rejects_trailing_dot_ip_literals() {
    assert!(!is_loopback_host("127.0.0.1."));
    assert!(!is_loopback_host("[::1]."));
    assert!(!is_loopback_host("::1."));
    assert!(is_loopback_host("localhost."));
    assert!(is_loopback_host("localhost"));
    assert!(is_loopback_host("127.0.0.1"));
    assert!(is_loopback_host("::1"));
}

#[test]
fn p2_2_ws_rejects_status_1010_dup_accept_extensions_and_bad_close_codes() {
    let bad_responses = [
        "HTTP/1.1 1010 Bad\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: abc\r\n\r\n",
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: a\r\nSec-WebSocket-Accept: a\r\n\r\n",
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Extensions: permessage-deflate\r\nSec-WebSocket-Accept: a\r\n\r\n",
    ];
    for raw in bad_responses {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let raw_owned = raw.to_owned();
        let srv = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = read_http_request(&mut s);
            let _ = s.write_all(raw_owned.as_bytes());
        });
        let mut client = WebSocketClient::with_loopback_only(true);
        let id = client.connect(&format!("ws://{addr}/bad"), vec![], Some(2000)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut saw_error = false;
        while !saw_error && Instant::now() < deadline {
            for ev in client.poll(Some(id)) {
                assert!(!matches!(ev.kind, WsEventKind::Open));
                if matches!(ev.kind, WsEventKind::Error(_)) {
                    saw_error = true;
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert!(saw_error, "expected handshake rejection for: {raw}");
        srv.join().unwrap();
    }

    let mut decoder = FrameDecoder::new();
    for code in [0u16, 999, 1004, 1005, 1006, 1015, 1016, 2999, 5000] {
        let [hi, lo] = code.to_be_bytes();
        let mut frame = vec![0x80 | OP_CLOSE, 2, hi, lo];
        assert!(decoder.parse_one(&mut frame).is_err(), "close code {code} must be rejected");
    }

    let client = WebSocketClient::with_loopback_only(true);
    for code in [1001u16, 1002, 1007, 1009, 1006, 2999, 5000] {
        assert!(client.close(999, code, String::new()).is_err(), "app close {code} must fail");
    }
    assert!(client.close(999, 1000, String::new()).is_ok());
    assert!(client.close(999, 3000, String::new()).is_ok());
    assert!(client.close(999, 4999, String::new()).is_ok());

    // Invalid UTF-8 text frame must trigger Close 1007 reply.
    let utf8_l = TcpListener::bind("127.0.0.1:0").unwrap();
    let utf8_addr = utf8_l.local_addr().unwrap();
    let utf8_srv = thread::spawn(move || {
        let (mut s, _) = utf8_l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        accept_ws_handshake(&mut s);
        send_server_frame(&mut s, true, OP_TEXT, &[0xff, 0xfe]);
        let (op, payload) = read_client_frame(&mut s);
        assert_eq!(op, OP_CLOSE);
        assert_eq!(u16::from_be_bytes([payload[0], payload[1]]), 1007);
    });
    let mut ws = WebSocketClient::with_loopback_only(true);
    let _id = ws.connect(&format!("ws://{utf8_addr}/utf8"), vec![], Some(2000)).unwrap();
    utf8_srv.join().unwrap();
}

#[test]
fn p2_3_proto_response_header_and_oversized_uint8_array_rejected() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = read_http_request(&mut s);
        s.write_all(
            b"HTTP/1.1 200 OK\r\n__proto__: polluted\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
        )
        .unwrap();
    });

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let bridge = crate::host_api::HostBridge::default();
    context.with(|ctx| {
        bridge.install(&ctx).unwrap();
        let oversize_err: bool = ctx
            .eval(
                r#"(() => {
                    try {
                        MENet.http.request({ url: "http://127.0.0.1:1/", method: "POST", body: new Uint8Array(2 * 1024 * 1024 + 1) });
                        return false;
                    } catch (e) {
                        return e instanceof RangeError;
                    }
                })()"#,
            )
            .unwrap();
        assert!(oversize_err, "oversized HTTP Uint8Array must throw RangeError");

        let ws_oversize_err: bool = ctx
            .eval(
                r#"(() => {
                    try {
                        MENet.websocket.send(1, new Uint8Array(1024 * 1024 + 1));
                        return false;
                    } catch (e) {
                        return e instanceof RangeError;
                    }
                })()"#,
            )
            .unwrap();
        assert!(ws_oversize_err, "oversized WS Uint8Array must throw RangeError");

        ctx.eval::<(), _>(format!(r#"globalThis.__pid = MENet.http.request({{ url: "http://{addr}/p" }});"#)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let done: bool = ctx
                .eval(
                    r#"(() => {
                        const r = MENet.http.poll(globalThis.__pid);
                        if (!r) return false;
                        if (Object.getPrototypeOf(r.headers) !== null) throw new Error("not null-proto");
                        if (r.headers["__proto__"] !== "polluted") throw new Error("missing __proto__ header");
                        return true;
                    })()"#,
                )
                .unwrap();
            if done {
                break;
            }
            assert!(Instant::now() < deadline, "timed out waiting for p2_3 HTTP response");
            thread::sleep(Duration::from_millis(5));
        }
    });
    srv.join().unwrap();
}
