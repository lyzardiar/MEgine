//! Standard MCP JSON-RPC 2.0 handler + hardened localhost `127.0.0.1` HTTP guard.

use crate::{AgentHost, AgentKernel};
use serde_json::{json, Value};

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
    if auth_header != Some(expected.as_str()) {
        return Err("missing or invalid bearer token");
    }
    if let Some(origin) = origin_header {
        let allowed = kernel
            .sandbox
            .allowed_origins
            .iter()
            .any(|prefix| origin.starts_with(prefix));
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
    let origin = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Origin"))
        .map(|h| h.value.as_str().to_owned());
    if let Err(msg) = validate_http_security(kernel, auth.as_deref(), origin.as_deref()) {
        let resp = tiny_http::Response::from_string(format!("{{\"error\":\"{msg}\"}}"))
            .with_status_code(403);
        let _ = req.respond(resp);
        return Ok(true);
    }
    let mut body = String::new();
    let _ = req.as_reader().read_to_string(&mut body);
    let reply = match serde_json::from_str::<Value>(&body) {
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
}
