//! Core ~12 orthogonal engine primitives replacing v1's 171 hand-coded glue tools:
//! `schema.list/describe`, `world.query`, `tx.dry_run/apply/rollback`, `spatial.raycast/ground_snap`,
//! `render.capture` (deterministic offscreen + stats), `play.step`, `profile.snapshot`.

use crate::{AgentError, AgentHost, PermissionLevel, ToolProvider, ToolSpec};
#[cfg(not(target_arch = "wasm32"))]
use base64::Engine as _;
use me_app::{AppTypeRegistry, Time};
use me_base::Vec3;
use me_ecs::spatial_bvh::{Aabb3, Bvh3D, BvhItem, Ray3};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_render::{ExtractedScene, MeshRenderer};
#[cfg(not(target_arch = "wasm32"))]
use me_render::DebugViewMode;
use me_scene::{SceneName, SceneTag, TransactionBatch, TransactionLog};
use serde_json::{json, Value};
#[cfg(not(target_arch = "wasm32"))]
use std::io::Cursor;

pub struct CoreEngineToolProvider;

impl ToolProvider for CoreEngineToolProvider {
    fn namespace(&self) -> &str {
        "core"
    }

    fn specs(&self) -> Vec<ToolSpec> {
        vec![
            spec("schema.list", "List reflected component types and schema versions", PermissionLevel::ReadOnly),
            spec("schema.describe", "Inspect fields and constraints for a reflected component", PermissionLevel::ReadOnly),
            spec("world.query", "Filter entities by name/tag/AABB and project compact fields", PermissionLevel::ReadOnly),
            spec("tx.dry_run", "Validate a TransactionBatch without mutating the scene", PermissionLevel::ReadOnly),
            spec("tx.apply", "Atomically commit a TransactionBatch into the unified Undo TransactionLog", PermissionLevel::SceneMutate),
            spec("tx.rollback", "Undo the most recent committed TransactionBatch in 1 step", PermissionLevel::SceneMutate),
            spec("spatial.raycast", "Cast a 3D ray against scene entity AABBs via Bvh3D", PermissionLevel::ReadOnly),
            spec("spatial.ground_snap", "Snap an entity cleanly onto the surface directly beneath it", PermissionLevel::SceneMutate),
            #[cfg(not(target_arch = "wasm32"))]
            spec("render.capture", "Deterministic offscreen render capture (Lit/Albedo/Normal/Depth/Overdraw) + stats", PermissionLevel::ReadOnly),
            spec("play.step", "Advance simulation deterministically by N fixed frames", PermissionLevel::SceneMutate),
            spec("profile.snapshot", "Read current frame count, draw count, and transaction depth", PermissionLevel::ReadOnly),
        ]
    }

    fn invoke(
        &self,
        tool_name: &str,
        params: Value,
        host: &mut AgentHost<'_>,
    ) -> Result<Value, AgentError> {
        match tool_name {
            "schema.list" => {
                let reg = host.app.world.resource::<AppTypeRegistry>();
                let items: Vec<Value> = reg
                    .0
                    .iter()
                    .map(|m| json!({ "name": m.name, "uuid": format!("{:?}", m.uuid), "version": m.version.0, "isPod": m.is_pod }))
                    .collect();
                Ok(json!({ "types": items }))
            }
            "schema.describe" => {
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| AgentError::InvalidParams("missing `name`".into()))?;
                let reg = host.app.world.resource::<AppTypeRegistry>();
                let meta = reg
                    .0
                    .get_by_name(name)
                    .ok_or_else(|| AgentError::InvalidParams(format!("unknown type `{name}`")))?;
                let fields: Vec<Value> = meta
                    .fields
                    .iter()
                    .map(|f| json!({ "name": f.name, "kind": format!("{:?}", f.kind), "offset": f.offset, "size": f.size }))
                    .collect();
                Ok(json!({ "name": meta.name, "version": meta.version.0, "size": meta.size, "fields": fields }))
            }
            "world.query" => {
                let name_filter = params.get("nameContains").and_then(Value::as_str);
                let tag_filter = params.get("tag").and_then(Value::as_str);
                let mut q = host.app.world.query::<(
                    Entity,
                    Option<&SceneName>,
                    Option<&SceneTag>,
                    &LocalTransform,
                    Option<&MeshRenderer>,
                )>();
                let mut rows = Vec::new();
                for (e, sname, stag, local, mesh) in q.iter(&host.app.world) {
                    let n = sname.map(|s| s.0.as_str()).unwrap_or("");
                    let t = stag.map(|s| s.0.as_str()).unwrap_or("");
                    if let Some(nf) = name_filter && !n.contains(nf) {
                        continue;
                    }
                    if let Some(tf) = tag_filter && t != tf {
                        continue;
                    }
                    rows.push(json!({
                        "entity": e.to_bits(),
                        "name": n,
                        "tag": t,
                        "translation": local.translation,
                        "hasMesh": mesh.is_some(),
                    }));
                }
                Ok(json!({ "count": rows.len(), "entities": rows }))
            }
            "tx.dry_run" => {
                let batch: TransactionBatch = serde_json::from_value(params)
                    .map_err(|e| AgentError::InvalidParams(e.to_string()))?;
                let log = host.app.world.resource::<TransactionLog>();
                let report = log.dry_run(&host.app.world, &batch);
                serde_json::to_value(report).map_err(|e| AgentError::Execution(e.to_string()))
            }
            "tx.apply" => {
                let batch: TransactionBatch = serde_json::from_value(params)
                    .map_err(|e| AgentError::InvalidParams(e.to_string()))?;
                let mut log = host
                    .app
                    .world
                    .remove_resource::<TransactionLog>()
                    .unwrap_or_default();
                let res = log.apply(&mut host.app.world, batch);
                host.app.world.insert_resource(log);
                let (tx_id, spawned) = res.map_err(|e| AgentError::Execution(e.to_string()))?;
                host.app.tick(0.0);
                Ok(json!({
                    "txId": tx_id,
                    "spawned": spawned.into_iter().map(|e| e.to_bits()).collect::<Vec<_>>(),
                }))
            }
            "tx.rollback" => {
                let mut log = host
                    .app
                    .world
                    .remove_resource::<TransactionLog>()
                    .unwrap_or_default();
                let res = log.undo(&mut host.app.world);
                host.app.world.insert_resource(log);
                let label = res.map_err(|e| AgentError::Execution(e.to_string()))?;
                host.app.tick(0.0);
                Ok(json!({ "rolledBack": label }))
            }
            "spatial.raycast" => {
                let origin = parse_vec3(&params, "origin")?;
                let dir = parse_vec3(&params, "direction")?.normalize_or_zero();
                let max_dist = params.get("maxDistance").and_then(Value::as_f64).unwrap_or(500.0) as f32;
                let bvh = build_scene_bvh(&mut host.app.world, None);
                let hit = bvh.raycast_first(Ray3 { origin, direction: dir }, max_dist);
                Ok(match hit {
                    Some(h) => json!({ "hit": true, "entity": h.entity.to_bits(), "distance": h.distance, "point": h.point.to_array() }),
                    None => json!({ "hit": false }),
                })
            }
            "spatial.ground_snap" => {
                let entity_bits = params
                    .get("entity")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| AgentError::InvalidParams("missing `entity`".into()))?;
                let half_height = params.get("halfHeight").and_then(Value::as_f64).unwrap_or(0.5) as f32;
                let target = Entity::from_bits(entity_bits);
                let cur = host
                    .app
                    .world
                    .get::<LocalTransform>(target)
                    .copied()
                    .ok_or_else(|| AgentError::InvalidParams("entity missing LocalTransform".into()))?;
                let bvh = build_scene_bvh(&mut host.app.world, Some(target));
                let ray = Ray3 {
                    origin: Vec3::new(cur.translation[0], cur.translation[1] + 50.0, cur.translation[2]),
                    direction: -Vec3::Y,
                };
                if let Some(hit) = bvh.raycast_first(ray, 200.0) {
                    let snapped_y = hit.point.y + half_height;
                    let batch = TransactionBatch {
                        label: "agent_ground_snap".into(),
                        ops: vec![me_scene::SceneOp::SetTransform {
                            entity_bits,
                            translation: [cur.translation[0], snapped_y, cur.translation[2]],
                            rotation: cur.rotation,
                            scale: cur.scale,
                        }],
                    };
                    let mut log = host.app.world.remove_resource::<TransactionLog>().unwrap_or_default();
                    let result = log.apply(&mut host.app.world, batch);
                    host.app.world.insert_resource(log);
                    let (tx_id, _) = result.map_err(|e| AgentError::Execution(e.to_string()))?;
                    host.app.tick(0.0);
                    Ok(json!({ "snapped": true, "newY": snapped_y, "surfaceEntity": hit.entity.to_bits(), "txId": tx_id }))
                } else {
                    Ok(json!({ "snapped": false }))
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            "render.capture" => {
                let width = params.get("width").and_then(Value::as_u64).unwrap_or(640).clamp(64, 1920) as u32;
                let height = params.get("height").and_then(Value::as_u64).unwrap_or(360).clamp(64, 1080) as u32;
                let include_image = params.get("includeImage").and_then(Value::as_bool).unwrap_or(false);
                let mode = match params.get("mode").and_then(Value::as_str).unwrap_or("Lit") {
                    "Albedo" => DebugViewMode::Albedo,
                    "Normal" => DebugViewMode::Normal,
                    "Depth" => DebugViewMode::Depth,
                    "Wireframe" => DebugViewMode::Wireframe,
                    "Overdraw" => DebugViewMode::Overdraw,
                    _ => DebugViewMode::Lit,
                };
                let renderer = host
                    .renderer
                    .as_deref_mut()
                    .ok_or_else(|| AgentError::Execution("no SceneRenderer attached".into()))?;
                {
                    let mut extracted = host.app.world.resource_mut::<ExtractedScene>();
                    extracted.aspect = width as f32 / height as f32;
                    extracted.debug_mode = mode;
                }
                host.app.tick(0.0);
                let scene = host.app.world.resource::<ExtractedScene>();
                let (rgba, stats) = renderer
                    .render_headless_capture(scene, width, height)
                    .map_err(|e| AgentError::Execution(e.to_string()))?;

                let png_b64 = if include_image {
                    let mut cursor = Cursor::new(Vec::new());
                    image::write_buffer_with_format(
                        &mut cursor,
                        &rgba,
                        width,
                        height,
                        image::ColorType::Rgba8,
                        image::ImageFormat::Png,
                    )
                    .map_err(|e| AgentError::Execution(e.to_string()))?;
                    Some(base64::engine::general_purpose::STANDARD.encode(cursor.into_inner()))
                } else {
                    None
                };

                Ok(json!({
                    "width": stats.width,
                    "height": stats.height,
                    "mode": format!("{mode:?}"),
                    "drawCount": stats.draw_count,
                    "meanLuma": stats.mean_luma,
                    "clippedWhiteRatio": stats.clipped_white_ratio,
                    "darkPixelRatio": stats.dark_pixel_ratio,
                    "pngBase64": png_b64,
                }))
            }
            "play.step" => {
                let frames = params.get("frames").and_then(Value::as_u64).unwrap_or(1).min(120);
                let dt = params.get("dt").and_then(Value::as_f64).unwrap_or(1.0 / 60.0) as f32;
                for _ in 0..frames {
                    host.app.tick(dt);
                }
                let time = host.app.world.resource::<Time>();
                Ok(json!({ "frame": time.frame_count, "elapsed": time.elapsed_seconds }))
            }
            "profile.snapshot" => {
                let time = *host.app.world.resource::<Time>();
                let draws = host.app.world.resource::<ExtractedScene>().draws.len();
                let undo_depth = host.app.world.resource::<TransactionLog>().undo_len();
                Ok(json!({
                    "frame": time.frame_count,
                    "elapsedSeconds": time.elapsed_seconds,
                    "drawCount": draws,
                    "undoDepth": undo_depth,
                }))
            }
            other => Err(AgentError::UnknownTool(other.to_owned())),
        }
    }
}

fn spec(name: &str, description: &str, permission: PermissionLevel) -> ToolSpec {
    ToolSpec {
        name: name.to_owned(),
        description: description.to_owned(),
        permission,
    }
}

fn parse_vec3(v: &Value, key: &str) -> Result<Vec3, AgentError> {
    let arr = v
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| AgentError::InvalidParams(format!("missing vec3 `{key}`")))?;
    if arr.len() != 3 {
        return Err(AgentError::InvalidParams(format!("`{key}` must have 3 floats")));
    }
    Ok(Vec3::new(
        arr[0].as_f64().unwrap_or(0.0) as f32,
        arr[1].as_f64().unwrap_or(0.0) as f32,
        arr[2].as_f64().unwrap_or(0.0) as f32,
    ))
}

fn build_scene_bvh(world: &mut me_ecs::World, exclude: Option<Entity>) -> Bvh3D {
    let mut bvh = Bvh3D::default();
    let mut q = world.query::<(Entity, &WorldTransform, &MeshRenderer)>();
    let mut items = Vec::new();
    for (e, wt, mr) in q.iter(world) {
        if exclude == Some(e) {
            continue;
        }
        let center = wt.translation();
        let half = if mr.mesh_id == 2 {
            Vec3::new(10.0, 0.05, 10.0)
        } else {
            Vec3::splat(0.5)
        };
        items.push(BvhItem {
            entity: e,
            bounds: Aabb3::new(center - half, center + half),
        });
    }
    bvh.rebuild(items);
    bvh
}
