use me_app::{App, Time};
use me_ecs::LocalTransform;
use me_render::ExtractedScene;
use serde_json::{Value, json};

/// Sample the scene selected by RenderExtract and the actual renderer's pixel grid.
pub fn sample(app: &App, size: [u32; 2], texture_limit: u32) -> Result<Value, String> {
    let world = &app.world;
    let scene = world.resource::<ExtractedScene>();
    let entity = scene.active_camera.ok_or("camera follow trace has no active camera")?;
    let local = world.get::<LocalTransform>(entity).ok_or("camera follow trace has no local transform")?;
    let frame = scene.frame_camera(size, texture_limit);
    let pixel_layout = scene.pixel_perfect_layout(size, texture_limit).ok().flatten();
    let grid = pixel_layout.and_then(|_| scene.pixel_perfect_world_frame(texture_limit)).map(|[_, _, _, top_left]| {
        let ppu = scene.camera.pixel_perfect_2d.unwrap().assets_pixels_per_unit as f32;
        [(top_left.x * ppu).round() as i64, (top_left.y * ppu).round() as i64]
    });
    let transform_bits: Vec<_> = local.translation.into_iter().chain(local.rotation).chain(local.scale).map(f32::to_bits).collect();
    Ok(json!({
        "frame": world.resource::<Time>().frame_count,
        "size": size,
        "center": [scene.camera.position.x, scene.camera.position.y],
        "transform_bits": transform_bits,
        "has_follow": world.get::<me_render::CameraFollow2D>(entity).is_some(),
        "grid": grid,
        "visible_rect": frame.map(|camera| camera.visible_rect),
    }))
}

pub fn check_scripts(app: &mut App) -> Result<(), String> {
    if let Some(mut host) = app.world.get_non_send_mut::<me_script::ScriptHost>() {
        for log in host.drain_logs() {
            if log.fault_kind.is_some() {
                return Err(log.formatted_message());
            }
        }
    }
    Ok(())
}
