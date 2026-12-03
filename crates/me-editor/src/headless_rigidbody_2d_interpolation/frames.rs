//! RI-06 paired raw viewport captures and pixel checks.

use super::*;
use image::RgbaImage;
use me_base::{Vec2, Vec3};
use me_ecs::Entity;
use me_gpu::OffscreenCaptureTarget;
use me_render::ExtractedCamera;
use me_ui::{UiStyle, UiTree, WidgetKind};
use serde_json::{Value, json};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const INHERITED_MARKER_ID: u64 = 6;

#[derive(Default)]
pub(super) struct Evidence {
    pairs: Vec<Value>,
    failures: Vec<String>,
}

impl Evidence {
    pub(super) fn record(host: &mut EditorHost, frame: CaptureCheckpoint, game: &ExtractedScene) {
        let stem = format!("{:?}-{}", host.mode, frame.label);
        match capture(host, frame, game, &stem) {
            Ok(pair) => host.frames.pairs.push(pair),
            Err(error) => host.frames.failures.push(format!("{stem}: {error}")),
        }
    }

    pub(super) fn finish(&self, output: &Path) -> std::result::Result<(), String> {
        let path = output.join("ri-06-frames.json");
        let report = json!({"schema_version": 1, "trace": probe::REPORT_FILE, "frames": self.pairs, "failures": self.failures});
        fs::write(&path, serde_json::to_vec_pretty(&report).map_err(|err| err.to_string())?).map_err(|err| err.to_string())?;
        println!("RI-06: {} / 12 verified Scene/Game pairs; {}", self.pairs.len(), path.display());
        if !self.failures.is_empty() { return Err(self.failures.join(" | ")); }
        if self.pairs.len() != 12 { return Err("RI-06 did not verify all Scene/Game pairs".into()); }
        Ok(())
    }
}

fn capture(host: &mut EditorHost, frame: CaptureCheckpoint, game: &ExtractedScene, stem: &str) -> Result<Value> {
    let time = *host.app.world.resource::<Time>();
    let [w, h] = OUTPUT_SIZE;
    let actor = entity(host, ACTOR_ID)?;
    let game_png = host.compositor.capture_prepared_game(game, w, h)?;
    let game_file = save(&host.output, format!("editor-game-{stem}.png"), &game_png)?;
    let game_checks = game_evidence(host, &frame, game, &game_png);

    // Keep a stable Scene camera for the original track and reframe after the teleport.
    host.state.scene_is_2d = true;
    host.state.cam_target = if frame.actor_authority[0] > 30.0 { Vec3::new(41.0, 20.0, 0.0) } else { Vec3::new(2.0, 1.0, 0.0) };
    host.state.cam_distance = 16.0;
    host.state.selected = Some(actor);
    host.state.show_grid = false;
    host.state.show_gizmos = false;
    let mut tree = UiTree::new();
    let viewport = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() },
        UiStyle { width: Some(SLOT.width), height: Some(SLOT.height), clip_children: true, ..Default::default() });
    tree.set_root(viewport);
    crate::physics_2d::draw(&mut tree, viewport, &mut host.app, &host.state, [SLOT.width, SLOT.height], &Default::default());
    tree.compute_layout(SLOT.width, SLOT.height);
    let mut paint = host.compositor.collect_ui_paint(&tree);
    let (scene, _, _) = host.compositor.prepare_views(&mut host.app, &mut host.state, &paint);
    let (scene, sw, sh) = scene.ok_or("Scene viewport unavailable")?;
    require([sw, sh] == OUTPUT_SIZE, "Scene target size differs from Game")?;
    let target = OffscreenCaptureTarget::new(&host.gpu, w, h);
    let overlay = crate::overlay_cfg(&host.app, &host.state);
    host.compositor.render_frame(&[(0, &scene, w, h)], overlay.clone(), false, &paint, &target.view, OUTPUT_SIZE);
    let scene_png = RgbaImage::from_raw(w, h, target.readback_rgba8(&host.gpu)?).ok_or("Invalid Scene readback")?;
    let scene_file = save(&host.output, format!("editor-scene-{stem}.png"), &scene_png)?;

    // The only UI overlay in this viewport is the selected Actor's production collider stroke.
    paint.overlay_sdf_rects.clear();
    host.compositor.render_frame(&[(0, &scene, w, h)], overlay, false, &paint, &target.view, OUTPUT_SIZE);
    let baseline = RgbaImage::from_raw(w, h, target.readback_rgba8(&host.gpu)?).ok_or("Invalid Scene baseline readback")?;
    let [x, y, _] = frame.actor_authority;
    let center = project(&scene.camera, Vec3::new(x, y, 0.0), OUTPUT_SIZE);
    let radius = center.distance(project(&scene.camera, Vec3::new(x + 0.25, y, 0.0), OUTPUT_SIZE));
    let mut quadrants = [0; 4];
    // The viewport can round Sprite colors differently between passes. Isolate the solid green collider stroke.
    for ((x, y, actual), previous) in scene_png.enumerate_pixels().zip(baseline.pixels()) {
        if actual[1].saturating_sub(previous[1]) < 16 || actual[1].saturating_sub(actual[0]) < 48 || actual[1].saturating_sub(actual[2]) < 32 { continue; }
        let pixel = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
        let delta = pixel - center;
        require((delta.length() - radius).abs() <= 2.0, format!("Scene collider pixel {pixel} is outside the authoritative ring at {center}"))?;
        quadrants[usize::from(delta.x >= 0.0) + 2 * usize::from(delta.y >= 0.0)] += 1;
    }
    require(quadrants.iter().all(|&count| count > 0), format!("Scene collider readback lacks a complete ring: {quadrants:?}"))?;

    let after = host.app.world.resource::<Time>();
    require((after.frame_count, after.elapsed_seconds, after.fixed_accumulator, after.fixed_steps_this_frame)
        == (time.frame_count, time.elapsed_seconds, time.fixed_accumulator, time.fixed_steps_this_frame), "Capture changed the shared frame clock")?;
    Ok(json!({
        "frame_id": stem, "mode": host.mode, "case": frame.case, "display_frame": frame.display_frame, "fixed_step": frame.fixed_step,
        "substeps": time.fixed_steps_this_frame, "elapsed_in_steps": frame.elapsed_in_steps, "alpha": frame.alpha, "actor_authority": frame.actor_authority,
        "scene": {"image": scene_file, "collider_center_px": center.to_array(), "collider_radius_px": radius, "stroke_pixels_by_quadrant": quadrants},
        "game": {"image": game_file, "presentation": game_checks?},
    }))
}

fn game_evidence(host: &mut EditorHost, frame: &CaptureCheckpoint, game: &ExtractedScene, original: &RgbaImage) -> Result<Value> {
    let [w, h] = OUTPUT_SIZE;
    let shown = match (frame.label, host.mode) {
        ("1.5H", Mode::Interpolate) => [1.0, 0.5, -180.0],
        ("2.5H" | "teleport-pending", Mode::Interpolate) => [3.0, 1.5, -160.0],
        ("teleport-resumed", Mode::Interpolate) => [41.0, 20.5, 100.0],
        _ => frame.actor_authority,
    };
    let camera = game.camera.position.truncate();
    let expected_camera = Vec2::new(shown[0] + 3.0, shown[1] - 2.0);
    require(camera.distance(expected_camera) <= 1e-4, format!("Game camera center {camera}, expected {expected_camera}"))?;
    let rotation = shown[2].to_radians();
    let inherited = [shown[0] + rotation.cos(), shown[1] + rotation.sin(), 3.0];
    let child_step = if host.mode == Mode::Interpolate && frame.fixed_step > 0 { frame.fixed_step as f32 - 1.0 + frame.alpha as f32 } else { frame.fixed_step as f32 };
    let mut sprites = Vec::new();
    for (id, expected, angle) in [(ACTOR_ID, [shown[0], shown[1], 0.0], shown[2]), (INHERITED_MARKER_ID, inherited, shown[2]), (INDEPENDENT_CHILD_ID, [4.0 * child_step, 5.0, 1.0], 0.0)] {
        let entity = entity(host, id)?;
        let sprite = game.sprites.iter().find(|sprite| sprite.entity == entity && !sprite.missing_texture).ok_or_else(|| format!("Missing Game Sprite {id}"))?;
        let pos = sprite.model.w_axis.truncate();
        let degrees = sprite.model.x_axis.y.atan2(sprite.model.x_axis.x).to_degrees();
        let angle_error = (degrees - angle + 180.0).rem_euclid(360.0) - 180.0;
        require((pos - Vec3::from_array(expected)).abs().max_element() <= 1e-4 && angle_error.abs() <= 0.01,
            format!("Game Sprite {id}: got {pos} at {degrees}°, expected {expected:?} at {angle}°"))?;
        let center = project(&game.camera, Vec3::from_array(expected), OUTPUT_SIZE);
        // Re-render the same extraction with one Sprite omitted to isolate its raw pixel footprint.
        let mut without = game.clone();
        without.sprites.retain(|sprite| sprite.entity != entity);
        let baseline = host.compositor.capture_prepared_game(&without, w, h)?;
        let mut count = 0;
        for pixel in changed_pixels(original, &baseline) {
            require(pixel.distance(center) <= 13.0, format!("Game Sprite {id} pixel {pixel} is outside its projected footprint at {center}"))?;
            count += 1;
        }
        require(count > 0 || !SLOT.contains(center.x, center.y), format!("Game Sprite {id} missing at in-view center {center}"))?;
        sprites.push(json!({"stable_id": id, "position": pos.to_array(), "angle_degrees": degrees, "center_px": center.to_array(),
            "center_in_view": SLOT.contains(center.x, center.y), "changed_pixels": count}));
    }
    Ok(json!({"camera_center": camera.to_array(), "sprites": sprites}))
}

fn entity(host: &mut EditorHost, stable: u64) -> Result<Entity> {
    host.app.world.query::<(Entity, &SceneRecordId)>().iter(&host.app.world).find_map(|(entity, id)| (id.0 == stable).then_some(entity))
        .ok_or_else(|| format!("Missing fixture stable ID {stable}").into())
}

fn project(camera: &ExtractedCamera, world: Vec3, [w, h]: [u32; 2]) -> Vec2 {
    let clip = camera.proj * camera.view * world.extend(1.0);
    Vec2::new(1.0 + clip.x / clip.w, 1.0 - clip.y / clip.w) * Vec2::new(w as f32, h as f32) * 0.5
}

fn changed_pixels<'a>(image: &'a RgbaImage, baseline: &'a RgbaImage) -> impl Iterator<Item = Vec2> + 'a {
    image.enumerate_pixels().zip(baseline.pixels()).filter(|((_, _, actual), previous)| actual != previous)
        .map(|((x, y, _), _)| Vec2::new(x as f32 + 0.5, y as f32 + 0.5))
}

fn save(output: &Path, name: String, image: &RgbaImage) -> Result<Value> {
    let path = output.join(&name);
    image.save(&path)?;
    Ok(json!({"file": name, "size": [image.width(), image.height()], "png_blake3": blake3::hash(&fs::read(path)?).to_hex().as_str()}))
}

fn require(condition: bool, error: impl Into<String>) -> Result<()> {
    if condition { Ok(()) } else { Err(error.into().into()) }
}
