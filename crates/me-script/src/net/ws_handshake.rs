//! TCP/TLS transport and RFC 6455 HTTP/1.1 Upgrade handshake helpers.

use super::{
    ParsedUrl, fill_random, resolve_checked_addrs, sha1,
    ws_frame::{OP_CLOSE, encode_client_frame, encode_close_payload},
};
use base64::Engine as _;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use rustls_pki_types::ServerName;
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{Shutdown, TcpStream},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const WS_IO_TICK: Duration = Duration::from_millis(20);
const WS_WRITE_TICK: Duration = Duration::from_millis(200);
pub(super) const CLOSE_WRITE_TIMEOUT: Duration = Duration::from_millis(200);
const MAX_HANDSHAKE_BYTES: usize = 16 * 1024;
const INITIAL_CONNECT_SLICE_MS: u64 = 50;
const MAX_CONNECT_SLICE_MS: u64 = 250;

pub(super) enum WsStream {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl WsStream {
    pub(super) fn shutdown(&mut self) {
        let sock = match self {
            Self::Plain(s) => s,
            Self::Tls(s) => &mut s.sock,
        };
        let _ = sock.shutdown(Shutdown::Both);
    }

    pub(super) fn set_write_timeout(&mut self, dur: Option<Duration>) {
        let sock = match self {
            Self::Plain(s) => s,
            Self::Tls(s) => &mut s.sock,
        };
        let _ = sock.set_write_timeout(dur);
    }

    pub(super) fn write_all_checked(
        &mut self,
        mut data: &[u8],
        deadline: Instant,
        cancel: &AtomicBool,
        global: &AtomicBool,
    ) -> io::Result<()> {
        while !data.is_empty() {
            if is_cancelled(cancel, global) {
                return Err(io::Error::new(ErrorKind::Interrupted, "WebSocket cancelled"));
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(ErrorKind::TimedOut, "WebSocket write timed out"));
            }
            match self.write(data) {
                Ok(0) => {
                    return Err(io::Error::new(
                        ErrorKind::WriteZero,
                        "WebSocket write returned 0 bytes",
                    ));
                }
                Ok(n) => data = &data[n..],
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) =>
                {
                    thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    pub(super) fn flush_checked(
        &mut self,
        deadline: Instant,
        cancel: &AtomicBool,
        global: &AtomicBool,
    ) -> io::Result<()> {
        loop {
            if is_cancelled(cancel, global) {
                return Err(io::Error::new(ErrorKind::Interrupted, "WebSocket cancelled"));
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(ErrorKind::TimedOut, "WebSocket flush timed out"));
            }
            match self.flush() {
                Ok(()) => return Ok(()),
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) =>
                {
                    thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(e),
            }
        }
    }
}

impl Read for WsStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf),
            Self::Tls(s) => s.read(buf),
        }
    }
}

impl Write for WsStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.write(buf),
            Self::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(s) => s.flush(),
            Self::Tls(s) => s.flush(),
        }
    }
}

pub(super) fn is_cancelled(cancel: &AtomicBool, global: &AtomicBool) -> bool {
    cancel.load(Ordering::Acquire) || global.load(Ordering::Acquire)
}

fn shared_tls_config() -> Result<Arc<ClientConfig>, String> {
    static TLS_CONFIG: OnceLock<Result<Arc<ClientConfig>, String>> = OnceLock::new();
    TLS_CONFIG
        .get_or_init(|| {
            let mut roots = RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::aws_lc_rs::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .map_err(|err| format!("TLS init failed: {err}"))
            .map(|builder| Arc::new(builder.with_root_certificates(roots).with_no_client_auth()))
        })
        .clone()
}

pub(super) fn open_stream(
    parsed: &ParsedUrl,
    loopback_only: bool,
    deadline: Instant,
    cancel: &AtomicBool,
    global: &AtomicBool,
    active_tcp: &Mutex<Option<TcpStream>>,
) -> Result<WsStream, String> {
    let mut tcp = connect_tcp(parsed, loopback_only, deadline, cancel, global)?;
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_read_timeout(Some(WS_IO_TICK));
    let _ = tcp.set_write_timeout(Some(WS_WRITE_TICK));

    if let Ok(cloned) = tcp.try_clone() {
        *active_tcp.lock().unwrap_or_else(|e| e.into_inner()) = Some(cloned);
    }
    if is_cancelled(cancel, global) {
        let _ = tcp.shutdown(Shutdown::Both);
        return Err("WebSocket connection cancelled".into());
    }

    if !parsed.is_tls {
        return Ok(WsStream::Plain(tcp));
    }

    let config = shared_tls_config()?;
    let server_name = ServerName::try_from(parsed.host.clone())
        .map_err(|_| "Invalid TLS server name".to_owned())?;
    let mut conn = ClientConnection::new(config, server_name)
        .map_err(|err| format!("TLS handshake init failed: {err}"))?;
    while conn.is_handshaking() {
        if is_cancelled(cancel, global) {
            let _ = tcp.shutdown(Shutdown::Both);
            return Err("WebSocket TLS handshake cancelled".into());
        }
        if Instant::now() >= deadline {
            let _ = tcp.shutdown(Shutdown::Both);
            return Err("WebSocket TLS handshake timed out".into());
        }
        match conn.complete_io(&mut tcp) {
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => {
                let _ = tcp.shutdown(Shutdown::Both);
                return Err(format!("TLS handshake failed: {e}"));
            }
        }
    }
    Ok(WsStream::Tls(Box::new(StreamOwned::new(conn, tcp))))
}

fn connect_tcp(
    parsed: &ParsedUrl,
    loopback_only: bool,
    deadline: Instant,
    cancel: &AtomicBool,
    global: &AtomicBool,
) -> Result<TcpStream, String> {
    let addrs = resolve_checked_addrs(parsed, loopback_only)?;
    let mut last_err = "WebSocket connection timed out".to_owned();
    for addr in addrs {
        let mut slice_ms = INITIAL_CONNECT_SLICE_MS;
        loop {
            if is_cancelled(cancel, global) {
                return Err("WebSocket connection cancelled".into());
            }
            let Some(remaining) = deadline
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
            else {
                return Err("WebSocket connection timed out".into());
            };
            let slice = remaining.min(Duration::from_millis(slice_ms));
            match TcpStream::connect_timeout(&addr, slice) {
                Ok(stream) => return Ok(stream),
                Err(err) if matches!(err.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                    slice_ms = (slice_ms * 2).min(MAX_CONNECT_SLICE_MS);
                }
                Err(err) => {
                    last_err = format!("WebSocket TCP connect failed: {err}");
                    break;
                }
            }
        }
    }
    Err(last_err)
}

pub(super) fn perform_handshake(
    stream: &mut WsStream,
    parsed: &ParsedUrl,
    headers: &[(String, String)],
    deadline: Instant,
    cancel: &AtomicBool,
    global: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let mut nonce = [0u8; 16];
    super::fill_random(&mut nonce)?;
    let client_key = base64::engine::general_purpose::STANDARD.encode(nonce);

    let mut req = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n",
        parsed.path_and_query,
        parsed.host_header(),
        client_key
    );
    for (name, value) in headers {
        req.push_str(name);
        req.push_str(": ");
        req.push_str(value);
        req.push_str("\r\n");
    }
    req.push_str("\r\n");
    stream
        .write_all_checked(req.as_bytes(), deadline, cancel, global)
        .map_err(|e| format!("WebSocket handshake write failed: {e}"))?;
    stream
        .flush_checked(deadline, cancel, global)
        .map_err(|e| format!("WebSocket handshake flush failed: {e}"))?;

    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        if is_cancelled(cancel, global) {
            return Err("WebSocket handshake cancelled".into());
        }
        if Instant::now() >= deadline {
            return Err("WebSocket handshake timed out".into());
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Err("Server closed connection during WebSocket handshake".into()),
            Ok(n) => {
                let scan_start = buf.len().saturating_sub(3);
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf[scan_start..].windows(4).position(|w| w == b"\r\n\r\n") {
                    break scan_start + pos + 4;
                }
                if buf.len() > MAX_HANDSHAKE_BYTES {
                    return Err("WebSocket handshake response exceeds 16 KiB limit".into());
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(format!("WebSocket handshake read failed: {e}")),
        }
    };

    let head = std::str::from_utf8(&buf[..header_end - 4])
        .map_err(|_| "WebSocket handshake response is not valid UTF-8".to_owned())?;
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    if !(status_line == "HTTP/1.1 101" || status_line.starts_with("HTTP/1.1 101 ")) {
        return Err(format!("Unexpected WebSocket handshake status: {status_line}"));
    }

    let (mut has_upgrade, mut has_conn, mut accept_count, mut accept_ok) = (false, false, 0u8, false);
    let expected_accept = sha1::ws_accept_key(&client_key);
    for line in lines {
        let Some((name, val)) = line.split_once(':') else {
            continue;
        };
        let key = name.trim().to_ascii_lowercase();
        let val = val.trim();
        match key.as_str() {
            "upgrade" if val.eq_ignore_ascii_case("websocket") => has_upgrade = true,
            "connection"
                if val
                    .split(',')
                    .any(|t| t.trim().eq_ignore_ascii_case("upgrade")) =>
            {
                has_conn = true;
            }
            "sec-websocket-accept" => {
                accept_count = accept_count.saturating_add(1);
                if accept_count > 1 {
                    return Err("Duplicate Sec-WebSocket-Accept header in handshake".into());
                }
                accept_ok = val == expected_accept;
            }
            "sec-websocket-extensions" => {
                return Err("Server returned unsolicited Sec-WebSocket-Extensions header".into());
            }
            _ => {}
        }
    }
    if !(has_upgrade && has_conn && accept_count == 1 && accept_ok) {
        return Err("Invalid WebSocket handshake headers or Sec-WebSocket-Accept".into());
    }
    Ok(buf.split_off(header_end))
}

pub(super) fn send_masked(
    stream: &mut WsStream,
    opcode: u8,
    payload: &[u8],
    timeout: Duration,
    cancel: &AtomicBool,
    global: &AtomicBool,
) -> Result<(), String> {
    let mut mask = [0u8; 4];
    fill_random(&mut mask)?;
    let frame = encode_client_frame(opcode, payload, mask)?;
    let deadline = Instant::now() + timeout;
    stream
        .write_all_checked(&frame, deadline, cancel, global)
        .map_err(|e| format!("WebSocket write failed: {e}"))?;
    stream
        .flush_checked(deadline, cancel, global)
        .map_err(|e| format!("WebSocket flush failed: {e}"))
}

pub(super) fn try_send_close(
    stream: &mut WsStream,
    code: u16,
    reason: &str,
    cancel: &AtomicBool,
    global: &AtomicBool,
) {
    stream.set_write_timeout(Some(CLOSE_WRITE_TIMEOUT));
    if let Ok(payload) = encode_close_payload(code, reason) {
        let _ = send_masked(stream, OP_CLOSE, &payload, CLOSE_WRITE_TIMEOUT, cancel, global);
    }
}
