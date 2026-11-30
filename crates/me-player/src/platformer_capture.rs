//! Live ECS and Canvas evidence for the platformer sample's offscreen checkpoints.

use me_app::{App, Time};
use me_ecs::{Entity, SceneActive, SceneHierarchy, WorldTransform, bevy_ecs::system::SystemState};
use me_physics::RigidBody2D;
use me_render::{ExtractedScene, Light2D, LightMode2D, SpriteRenderer};
use me_scene::{CanvasRenderMode, SceneName, UiButton, UiCanvas, UiImage, UiText, animation_2d::AnimationRuntime2D};
use me_script::{ScriptComponents, ScriptHost};
use me_ui_bridge::CanvasRuntime;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

pub const BENCHMARK_SCENE: &str = "canvas-platformer-sample/scenes/BenchmarkRun.mscene.ron";
pub const MAIN_SCENE: &str = "canvas-platformer-sample/scenes/Main.mscene.ron";

pub fn snapshot(app: &mut App) -> Result<Value, String> {
    let world = &mut app.world;
    let mut entities = world.query::<(Entity, &SceneName)>();
    let mut lights = world.query::<(Entity, &Light2D)>();
    let mut slots = world.query::<(Entity, &ScriptComponents)>();
    let mut hierarchy = SystemState::<SceneHierarchy>::new(world);
    let hierarchy = hierarchy.get(world).map_err(|err| format!("platformer report: {err}"))?;
    let world = &*world;
    let named: Vec<_> = entities.iter(world).collect();
    let entity = |name: &str| {
        let mut matching = named.iter().copied().filter(|(_, item)| item.0 == name);
        let (entity, _) = matching.next().ok_or_else(|| format!("platformer report: missing entity {name:?}"))?;
        if matching.next().is_some() { return Err(format!("platformer report: duplicate entity {name:?}")); }
        Ok(entity)
    };
    let active = |name| -> Result<_, String> {
        Ok(world.get::<SceneActive>(entity(name)?).is_none_or(|flag| flag.0))
    };
    let text = |name| -> Result<_, String> {
        Ok(&world.get::<UiText>(entity(name)?).ok_or_else(|| format!("platformer report: missing UiText on {name:?}"))?.text)
    };

    let hero = entity("Hero")?;
    let position = world.get::<WorldTransform>(hero).ok_or("platformer report: Hero has no WorldTransform")?.translation().to_array();
    let runtime = world.resource::<AnimationRuntime2D>();
    let animation = runtime.frame(hero);
    let slice = world.get::<SpriteRenderer>(hero).map(|sprite| sprite.sprite_slice_id);
    let physics = world.get::<RigidBody2D>(hero);
    let frame = world.resource::<Time>().frame_count;
    let canvas = world.resource::<CanvasRuntime>();
    let hud = entity("HUD_Canvas")?;
    let hud_canvas = world.get::<UiCanvas>(hud).ok_or("platformer report: HUD_Canvas has no UiCanvas")?;
    let focus = canvas.focused_entity().and_then(|entity| world.get::<SceneName>(entity)).map(|name| &name.0);
    let auto_replay = world.get::<ScriptComponents>(hero).and_then(|scripts| scripts.slots.iter().flat_map(|slot| &slot.fields).find_map(|field| {
        if field.name != "auto_replay" { return None; }
        match field.value { me_script::ScriptFieldValue::Bool(value) => Some(value), _ => None }
    }));
    let crystal_1_active = active("Crystal_1")?;
    let crystal_2_active = active("Crystal_2")?;
    let second_pickup = !crystal_2_active;
    let frame_115 = (frame == 115).then(|| json!({
        "design_x_min": 1.4,
        "design_x_max": 2.0,
        "x_minus_design_min": position[0] - 1.4,
        "within_design_x_range": (1.4..=2.0).contains(&position[0]),
        "crystal_2_picked_up": second_pickup,
    }));
    let lights: BTreeMap<_, _> = lights.iter(world).filter_map(|(entity, light)| {
        let name = &world.get::<SceneName>(entity)?.0;
        Some((name, json!({
            "kind": light.kind, "enabled": light.enabled,
            "active_in_hierarchy": hierarchy.is_active(entity),
            "intensity": light.intensity, "outer_radius": light.outer_radius, "shadows_enabled": light.shadows_enabled,
        })))
    }).collect();
    let mut colors = BTreeMap::new();
    for name in ["TopBar_Root", "Crystal_Text", "Lantern_Text", "Banner_Text", "Modal_Backdrop", "Inventory_Panel", "Settings_Panel"] {
        if let Ok(id) = entity(name) && let Some(color) = world.get::<UiText>(id).map(|text| text.color).or_else(|| world.get::<UiImage>(id).map(|image| image.color)) {
            colors.insert(name, color);
        }
    }
    let mut buttons = BTreeMap::new();
    for name in ["Bag_Btn", "Settings_Btn", "Pause_Btn", "Infuse_Btn", "Toggle_CaveVis_Btn", "Toggle_Shadows_Btn"] {
        if let Ok(id) = entity(name) && let Some(button) = world.get::<UiButton>(id) {
            buttons.insert(name, json!({
                "interactable": button.interactable, "visual_state": format!("{:?}", canvas.selectable_visual_state(world, id)),
                "clicks": canvas.click_count(id), "normal_color": button.normal_color, "hovered_color": button.hovered_color,
                "focused_color": button.focused_color, "pressed_color": button.pressed_color, "disabled_color": button.disabled_color,
            }));
        }
    }
    let host = world.get_non_send::<ScriptHost>().ok_or("platformer report: missing ScriptHost")?;
    let mut faulted = Vec::new();
    let mut script_slots = 0;
    let mut script_slots_started = 0;
    for (id, scripts) in slots.iter(world) {
        for slot in &scripts.slots {
            script_slots += 1;
            if let Some(status) = host.slot_status(id, slot.slot_id) {
                script_slots_started += u32::from(status.start_called);
                if let Some(fault) = &status.fault {
                    faulted.push(json!({
                        "entity": world.get::<SceneName>(id).map(|name| &name.0), "slot": slot.slot_id,
                        "kind": format!("{:?}", fault.kind), "script_path": fault.script_path, "message": fault.message,
                        "stack_trace": fault.stack_trace,
                    }));
                }
            }
        }
    }

    Ok(json!({
        "schema_version": 1, "frame": frame, "auto_replay": auto_replay,
        "hero": { "position": position, "linear_velocity": physics.map(|body| body.linear_velocity),
            "animation_state": animation.and_then(|sample| sample.state.as_deref()),
            "animation_tick": animation.and_then(|sample| sample.tick), "sprite_slice_id": slice },
        "crystal_1_active": crystal_1_active, "crystal_2_active": crystal_2_active,
        "crystals_collected": u32::from(!crystal_1_active) + u32::from(second_pickup),
        "goal_portal_active": active("Goal_Portal")?, "lights": lights,
        "hud": { "crystal_text": text("Crystal_Text")?, "lantern_text": text("Lantern_Text")?, "banner_text": text("Banner_Text")?,
            "canvas_render_mode": format!("{:?}", hud_canvas.render_mode),
            "authored_light_mode": world.get::<LightMode2D>(hud), "overlay_unlit": hud_canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay,
            "focused_entity": focus, "colors": colors,
            "inventory_active": active("Inventory_Panel")?, "settings_active": active("Settings_Panel")?,
            "backdrop_active": active("Modal_Backdrop")?, "buttons": buttons },
        "stage_cleared": text("Banner_Text")? == "STAGE CLEAR · 2/2", "stage_cleared_source": "Banner_Text",
        "script_slots": script_slots, "script_slots_started": script_slots_started,
        "faulted_script_slots": faulted.len(), "script_slot_faults": faulted, "f115_design_comparison": frame_115,
    }))
}

pub fn take_script_exceptions(app: &mut App, exceptions: &mut Vec<Value>) {
    let Some(mut host) = app.world.get_non_send_mut::<ScriptHost>() else { return; };
    for log in host.drain_logs() {
        let Some(kind) = log.fault_kind else { continue; };
        exceptions.push(json!({
            "frame": log.origin.frame, "entity": log.origin.entity_name, "slot": log.origin.slot_id,
            "script_path": log.origin.script_path, "hook": log.origin.hook, "kind": format!("{kind:?}"),
            "message": log.message, "line": log.origin.line, "col": log.origin.col, "stack_trace": log.origin.stack_trace,
        }));
    }
}

pub fn add_render_evidence(state: &mut Value, stats: me_render::Frame2dStats, width: u32, height: u32, mean_luma: f64) {
    state["render"] = json!({
        "width": width, "height": height, "format": "Rgba8UnormSrgb", "mean_luma": mean_luma, "luma_scale": "0..255 sRGB",
        "world_draws": stats.world.batches, "world_quads": stats.world.quads, "world_vertices": stats.world.quads * 4,
        "canvas_draws": stats.overlay.batches, "canvas_quads": stats.overlay.quads, "canvas_vertices": stats.overlay.quads * 4,
        "tilemap_uploaded_chunks": stats.tilemap.uploaded_chunks, "lightmap_slices": stats.lighting.lightmap_slices,
    });
}

pub fn pixel_probes(app: &App, rgba: &[u8], [width, height]: [u32; 2], max_texture_side: u32) -> Value {
    let scene = app.world.resource::<ExtractedScene>();
    let Some(camera) = scene.frame_camera([width, height], max_texture_side) else { return Value::Null; };
    let [x, y, view_width, view_height] = camera.visible_rect;
    let view_proj = camera.target_view_proj();
    let mut probes = BTreeMap::new();
    for (name, world_x, world_y) in [("altar", 7.0, 1.0), ("pillar_shadow", 3.0, 0.0), ("pillar_lit", 1.2, 0.0)] {
        let clip = view_proj * me_base::Vec4::new(world_x, world_y, 0.0, 1.0);
        if !clip.is_finite() || clip.w <= 0.0 { continue; }
        let ndc = clip / clip.w;
        let px = (ndc.x * 0.5 + 0.5) * width as f32;
        let py = (0.5 - ndc.y * 0.5) * height as f32;
        if !(x as f32..(x + view_width) as f32).contains(&px) || !(y as f32..(y + view_height) as f32).contains(&py) { continue; }
        let [px, py] = [px as u32, py as u32];
        let offset = (py as usize * width as usize + px as usize) * 4;
        let rgb = &rgba[offset..offset + 3];
        let luma = 0.2126 * f64::from(rgb[0]) + 0.7152 * f64::from(rgb[1]) + 0.0722 * f64::from(rgb[2]);
        probes.insert(name, json!({"world_xy": [world_x, world_y], "target_xy": [px, py], "rgb": rgb, "luma": luma}));
    }
    json!({"visible_world_rect": camera.visible_rect, "world_points": probes})
}

pub fn write_json(path: &Path, report: &Value) -> Result<(), String> {
    crate::create_output_parent(path)?;
    let file = std::fs::File::create(path).map_err(|err| format!("create report {}: {err}", path.display()))?;
    serde_json::to_writer_pretty(file, report).map_err(|err| format!("write report {}: {err}", path.display()))
}
