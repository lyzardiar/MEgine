//! Standard MCP JSON-RPC 2.0 handler + hardened localhost `127.0.0.1` HTTP guard.

use crate::{AgentHost, AgentKernel};
use serde_json::{json, Value};
use std::io::Read;

/// Maximum permitted HTTP request body size for MCP JSON-RPC requests (4 MiB).
pub const MAX_MCP_BODY_BYTES: usize = 4 * 1024 * 1024;

enum BodyReadError {
    TooLarge,
    Io(std::io::Error),
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff = a.len() ^ b.len();
    for i in 0..max_len {
        let ab = a.get(i).copied().unwrap_or(0);
        let bb = b.get(i).copied().unwrap_or(0);
        diff |= usize::from(ab ^ bb);
    }
    diff == 0
}

fn origin_matches(origin: &str, allowed: &str) -> bool {
    if origin == allowed {
        return true;
    }
    let Some((_, authority)) = allowed.split_once("://") else {
        return false;
    };
    if authority.is_empty() || authority.contains(['/', '?', '#', '@']) {
        return false;
    }
    let has_port = if let Some(after_bracket) = authority.strip_prefix('[') {
        let Some((_, tail)) = after_bracket.split_once(']') else {
            return false;
        };
        tail.starts_with(':')
    } else {
        authority.contains(':')
    };
    if has_port {
        return false;
    }
    let Some(port_str) = origin.strip_prefix(allowed).and_then(|rest| rest.strip_prefix(':')) else {
        return false;
    };
    !port_str.is_empty()
        && !port_str.starts_with('0')
        && port_str.bytes().all(|b| b.is_ascii_digit())
        && port_str.parse::<u16>().is_ok()
}

fn read_bounded_body(reader: impl Read, max_bytes: usize) -> Result<Vec<u8>, BodyReadError> {
    let mut buf = Vec::new();
    reader
        .take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(BodyReadError::Io)?;
    if buf.len() > max_bytes {
        return Err(BodyReadError::TooLarge);
    }
    Ok(buf)
}

/// Handle one JSON-RPC 2.0 MCP message (`initialize`, `tools/list`, `tools/call`).
pub fn handle_mcp_jsonrpc(kernel: &AgentKernel, host: &mut AgentHost<'_>, request: &Value) -> Value {
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or(Value::Null);

    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2025-03-26",
                "serverInfo": { "name": "mengine-v2-agent", "version": "2.0.0-alpha.0" },
                "capabilities": { "tools": {} }
            }
        }),
        "tools/list" => {
            let tools: Vec<Value> = kernel
                .list_tools()
                .into_iter()
                .map(|t| json!({ "name": t.name, "description": t.description, "permission": format!("{:?}", t.permission) }))
                .collect();
            json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": tools } })
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match kernel.dispatch(name, args, host) {
                Ok(out) => json!({ "jsonrpc": "2.0", "id": id, "result": out }),
                Err(err) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32000, "message": err.to_string() }
                }),
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("method not found: `{method}`") }
        }),
    }
}

/// Validate strict localhost-only HTTP MCP request headers (`Authorization` + `Origin`).
pub fn validate_http_security(
    kernel: &AgentKernel,
    auth_header: Option<&str>,
    origin_header: Option<&str>,
) -> Result<(), &'static str> {
    let expected = format!("Bearer {}", kernel.sandbox.bearer_token);
    let valid_auth = auth_header.is_some_and(|hdr| ct_eq(hdr.as_bytes(), expected.as_bytes()));
    if !valid_auth {
        return Err("missing or invalid bearer token");
    }
    if let Some(origin) = origin_header {
        let allowed = kernel
            .sandbox
            .allowed_origins
            .iter()
            .any(|entry| origin_matches(origin, entry));
        if !allowed {
            return Err("disallowed Origin header");
        }
    }
    Ok(())
}

/// Serve MCP JSON-RPC 2.0 over strictly localhost-bound HTTP (`127.0.0.1:<port>`) with
/// mandatory Bearer token + Origin validation.
pub fn serve_http_once(
    server: &tiny_http::Server,
    kernel: &AgentKernel,
    host: &mut AgentHost<'_>,
) -> Result<bool, std::io::Error> {
    let Some(mut req) = server.try_recv()? else {
        return Ok(false);
    };
    let auth = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .map(|h| h.value.as_str().to_owned());
    let mut origins = req
        .headers()
        .iter()
        .filter(|h| h.field.equiv("Origin"))
        .map(|h| h.value.as_str().to_owned());
    let origin = origins.next();
    if origins.next().is_some() {
        let resp = tiny_http::Response::from_string(r#"{"error":"disallowed Origin header"}"#)
            .with_status_code(403);
        let _ = req.respond(resp);
        return Ok(true);
    }
    if let Err(msg) = validate_http_security(kernel, auth.as_deref(), origin.as_deref()) {
        let resp = tiny_http::Response::from_string(format!("{{\"error\":\"{msg}\"}}"))
            .with_status_code(403);
        let _ = req.respond(resp);
        return Ok(true);
    }
    let reject_too_large = || {
        let mut resp = tiny_http::Response::from_string(r#"{"error":"request body too large"}"#)
            .with_status_code(413);
        if let Ok(hdr) = tiny_http::Header::from_bytes(&b"Connection"[..], &b"close"[..]) {
            resp = resp.with_header(hdr);
        }
        resp
    };
    if req.body_length().is_some_and(|len| len > MAX_MCP_BODY_BYTES) {
        let _ = req.respond(reject_too_large());
        return Ok(true);
    }
    let body = match read_bounded_body(req.as_reader(), MAX_MCP_BODY_BYTES) {
        Ok(bytes) => bytes,
        Err(BodyReadError::TooLarge) => {
            let _ = req.respond(reject_too_large());
            return Ok(true);
        }
        Err(BodyReadError::Io(err)) => {
            let resp = tiny_http::Response::from_string(
                json!({ "error": format!("failed to read request body: {err}") }).to_string(),
            )
            .with_status_code(400);
            let _ = req.respond(resp);
            return Ok(true);
        }
    };
    let reply = match serde_json::from_slice::<Value>(&body) {
        Ok(json_req) => handle_mcp_jsonrpc(kernel, host, &json_req),
        Err(err) => json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": err.to_string() } }),
    };
    let resp = tiny_http::Response::from_string(reply.to_string());
    let _ = req.respond(resp);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AgentSandboxConfig, PermissionLevel};
    use me_app::{App, CorePlugin};
    use me_base::Vec3;
    use me_ecs::{LocalTransform, WorldTransform};
    use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};
    use me_render::{Camera3D, DirectionalLight, MeshRenderer, RenderPlugin, SceneRenderer};
    use me_scene::ScenePlugin;

    #[test]
    fn headless_mcp_e2e_build_snap_capture_and_rollback() {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
        let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut app = App::new();
        app.add_plugin(CorePlugin)
            .add_plugin(RenderPlugin)
            .add_plugin(ScenePlugin);

        app.world.spawn((
            Camera3D::default(),
            LocalTransform::from_translation(Vec3::new(0.0, 2.0, 6.0)),
            WorldTransform::IDENTITY,
        ));
        app.world.spawn((
            DirectionalLight::default(),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));
        // Floor at y=0
        app.world.spawn((
            MeshRenderer { mesh_id: 2, base_color: [0.5, 0.5, 0.5, 1.0], ..Default::default() },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));
        app.tick(0.0);

        let kernel = AgentKernel::new(AgentSandboxConfig::default());
        assert!(validate_http_security(&kernel, Some("Bearer me-dev-token"), Some("http://127.0.0.1:8080")).is_ok());
        assert!(validate_http_security(&kernel, Some("Bearer wrong"), None).is_err());
        assert!(validate_http_security(&kernel, Some("Bearer me-dev-token"), Some("https://evil.example")).is_err());

        let mut host = AgentHost {
            app: &mut app,
            renderer: Some(&mut renderer),
        };

        // 1. Spawn a floating sphere at y=5 via MCP tx.apply
        let resp = handle_mcp_jsonrpc(
            &kernel,
            &mut host,
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "tx.apply",
                    "arguments": {
                        "label": "spawn_floating_sphere",
                        "ops": [{
                            "Spawn": {
                                "name": "TestSphere",
                                "tag": "AI",
                                "translation": [0.0, 5.0, 0.0],
                                "rotation": [0.0, 0.0, 0.0, 1.0],
                                "scale": [1.0, 1.0, 1.0],
                                "mesh": [1, [0.9, 0.3, 0.2, 1.0], 0.2, 0.3, 0],
                                "point_light": null
                            }
                        }]
                    }
                }
            }),
        );
        let sphere_id = resp["result"]["spawned"][0].as_u64().expect("spawned entity");

        // 2. Ground snap onto y=0 plane -> newY should be ~0.55 (surface y=0.05 + halfHeight 0.5)
        let snap = handle_mcp_jsonrpc(
            &kernel,
            &mut host,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "spatial.ground_snap",
                    "arguments": { "entity": sphere_id, "halfHeight": 0.5 }
                }
            }),
        );
        assert_eq!(snap["result"]["snapped"], json!(true));
        let new_y = snap["result"]["newY"].as_f64().unwrap();
        assert!((new_y - 0.55).abs() < 0.1, "expected snapped y near 0.55, got {new_y}");

        // 3. Deterministic offscreen Lit + Depth captures
        for mode in ["Lit", "Depth"] {
            let cap = handle_mcp_jsonrpc(
                &kernel,
                &mut host,
                &json!({
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "tools/call",
                    "params": {
                        "name": "render.capture",
                        "arguments": { "width": 320, "height": 180, "mode": mode, "includeImage": false }
                    }
                }),
            );
            assert_eq!(cap["result"]["drawCount"], json!(2));
        }

        // 4. ReadOnly sandbox blocks tx.apply
        let ro_kernel = AgentKernel::new(AgentSandboxConfig {
            max_permission: PermissionLevel::ReadOnly,
            ..Default::default()
        });
        let denied = handle_mcp_jsonrpc(
            &ro_kernel,
            &mut host,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": { "name": "tx.rollback", "arguments": {} }
            }),
        );
        assert!(denied["error"]["message"].as_str().unwrap().contains("permission denied"));

        // 5. Rollback ground_snap + spawn -> returns cleanly to 0 AI entities
        let _ = handle_mcp_jsonrpc(&kernel, &mut host, &json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "tx.rollback", "arguments": {} } }));
        let _ = handle_mcp_jsonrpc(&kernel, &mut host, &json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "tx.rollback", "arguments": {} } }));
        let q = handle_mcp_jsonrpc(&kernel, &mut host, &json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "world.query", "arguments": { "tag": "AI" } } }));
        assert_eq!(q["result"]["count"], json!(0));
    }

    #[test]
    fn http_security_rejects_origin_bypasses_and_allows_valid_localhost_ports() {
        let kernel = AgentKernel::new(AgentSandboxConfig::default());
        let auth = Some("Bearer me-dev-token");

        assert!(validate_http_security(&kernel, auth, Some("http://127.0.0.1")).is_ok());
        assert!(validate_http_security(&kernel, auth, Some("http://127.0.0.1:3000")).is_ok());
        assert!(validate_http_security(&kernel, auth, Some("http://localhost:5173")).is_ok());

        for bad in [
            "http://127.0.0.1.evil.example",
            "http://127.0.0.1@evil",
            "http://127.0.0.1:99999",
            "http://127.0.0.1:0",
            "http://127.0.0.1:08080",
            "http://127.0.0.1:",
            "http://127.0.0.1/foo",
            "http://127.0.0.1:3000/foo",
            "http://localhost.evil.example",
            "https://127.0.0.1:3000",
        ] {
            assert!(
                validate_http_security(&kernel, auth, Some(bad)).is_err(),
                "expected origin `{bad}` to be rejected"
            );
        }

        let pinned = AgentKernel::new(AgentSandboxConfig {
            allowed_origins: vec!["http://127.0.0.1:3000".to_owned()],
            ..Default::default()
        });
        assert!(validate_http_security(&pinned, auth, Some("http://127.0.0.1:3000")).is_ok());
        assert!(validate_http_security(&pinned, auth, Some("http://127.0.0.1:3001")).is_err());
        assert!(validate_http_security(&pinned, auth, Some("http://127.0.0.1")).is_err());
    }

    #[test]
    fn http_security_uses_constant_time_token_comparison() {
        assert!(ct_eq(b"Bearer me-dev-token", b"Bearer me-dev-token"));
        assert!(!ct_eq(b"Bearer me-dev-tokeN", b"Bearer me-dev-token"));
        assert!(!ct_eq(b"Bearer me-dev-token2", b"Bearer me-dev-token"));
        assert!(!ct_eq(b"Bearer short", b"Bearer me-dev-token"));

        let kernel = AgentKernel::new(AgentSandboxConfig::default());
        assert!(validate_http_security(&kernel, None, None).is_err());
        assert!(validate_http_security(&kernel, Some("Bearer me-dev-tokeN"), None).is_err());
        assert!(validate_http_security(&kernel, Some("Bearer me-dev-token-extra"), None).is_err());
        assert!(validate_http_security(&kernel, Some("Bearer me-dev-token"), None).is_ok());
    }

    #[test]
    fn serve_http_once_returns_413_for_oversized_body() {
        use std::io::Write;
        use std::net::TcpStream;

        let kernel = AgentKernel::new(AgentSandboxConfig::default());
        let mut app = App::new();
        app.add_plugin(CorePlugin);
        let server = tiny_http::Server::http("127.0.0.1:0").expect("bind loopback");
        let addr = server.server_addr().to_ip().expect("ip addr");

        let client = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(addr).expect("connect");
            let payload_len = MAX_MCP_BODY_BYTES + 1;
            let header = format!(
                "POST / HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer me-dev-token\r\nContent-Length: {payload_len}\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(header.as_bytes()).expect("write header");
            let chunk = vec![b'a'; 64 * 1024];
            let mut remaining = payload_len;
            while remaining > 0 {
                let n = remaining.min(chunk.len());
                if stream.write_all(&chunk[..n]).is_err() {
                    break;
                }
                remaining -= n;
            }
            let mut resp = String::new();
            let _ = stream.read_to_string(&mut resp);
            resp
        });

        let mut host = AgentHost {
            app: &mut app,
            renderer: None,
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut served = false;
        while std::time::Instant::now() < deadline {
            if serve_http_once(&server, &kernel, &mut host).expect("serve") {
                served = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(served, "server did not receive request before timeout");

        let response = client.join().expect("client join");
        assert!(response.starts_with("HTTP/1.1 413"), "unexpected response: {response}");
        assert!(response.contains(r#"{"error":"request body too large"}"#), "unexpected body: {response}");
    }
}
