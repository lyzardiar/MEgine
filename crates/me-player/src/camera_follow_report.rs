use me_app::{App, Time};
use me_ecs::{Entity, LocalTransform};
use me_render::{CameraFollow2D, ExtractedScene, RuntimeEntityBinding};
use me_scene::{SceneOp, TransactionBatch, TransactionLog};
use serde_json::{Value, json};
use std::path::Path;

/// Report-only replay of the same delete and undo used by the Editor fixture.
#[derive(Default)]
pub struct LifecycleCheck {
    log: TransactionLog,
    deleted: Option<(Entity, u64)>,
}

impl LifecycleCheck {
    pub fn before_step(&mut self, app: &mut App, step: u32) -> Result<(), String> {
        if !matches!(step, 21 | 31) { return Ok(()); }
        let world = &mut app.world;
        let camera = world.resource::<ExtractedScene>().active_camera.ok_or("lifecycle check has no active camera")?;
        let binding = |world: &me_ecs::World| world.get::<CameraFollow2D>(camera).map(|follow| follow.target);
        if step == 21 {
            let Some(RuntimeEntityBinding::Entity { entity, stable_id }) = binding(world) else {
                return Err("lifecycle check needs a live follow target at F20".into());
            };
            self.log.apply(world, TransactionBatch {
                label: "Delete followed target".into(), ops: vec![SceneOp::Despawn { entity_bits: entity.to_bits() }],
            }).map_err(|error| error.to_string())?;
            if binding(world) != Some(RuntimeEntityBinding::Missing(stable_id)) {
                return Err("lifecycle check did not retain the deleted target ID".into());
            }
            self.deleted = Some((entity, stable_id));
        } else {
            let (previous, id) = self.deleted.ok_or("lifecycle check did not delete a target")?;
            self.log.undo(world).map_err(|error| error.to_string())?;
            if !matches!(binding(world), Some(RuntimeEntityBinding::Entity { entity, stable_id }) if entity != previous && stable_id == id) {
                return Err("lifecycle check Undo failed to reconnect the same stable ID".into());
            }
        }
        Ok(())
    }
}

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

pub fn validate_polygon_replay(options: &crate::args::Options, plan: &Path, frames: Option<u32>) -> Result<(), String> {
    let report = options.camera_follow_report.as_ref().ok_or("--camera-polygon-replay requires --camera-follow-report")?;
    let scene = options.scene.as_ref().ok_or("--camera-polygon-replay requires --scene")?;
    if [plan, scene.as_path()].into_iter().any(|path| me_project::same_absolute_path(path, report)) {
        return Err("--camera-polygon-replay needs distinct input and output paths".into());
    }
    if frames.is_some_and(|frames| frames != 0) || options.benchmark.is_some() || options.capture.is_some()
        || options.event_script.is_some() || !options.clicks.is_empty() || options.camera_follow_lifecycle_check
    {
        return Err("--camera-polygon-replay supplies its own frame schedule and capture checkpoints".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::args::Options;
    use std::ffi::OsString;

    #[test]
    fn polygon_replay_uses_its_own_capture_checkpoints_with_nographics_out() {
        let args = ["--nographics", "--out", "proof", "--scene", "scene.mscene.ron", "--camera-follow-report", "proof/camera.json", "--camera-polygon-replay", "steps.ron"];
        let options = Options::parse(args.map(OsString::from)).unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.frames, 0);
        assert!(options.capture.is_none());
        assert!(Options::parse(args.into_iter().chain(["--headless-capture", "extra.png"]).map(OsString::from)).is_err());
    }
}

pub fn replay_polygon(app: &mut App, canvas: &mut crate::canvas::PlayerCanvas, presentation: &mut crate::presentation::Presentation,
    gpu: &me_gpu::GpuDevice, input: &Path, report: &Path) -> Result<(), String> {
    use me_scene::camera_polygon_replay::{Plan, Tick, sample};
    let plan = Plan::load(input)?;
    if plan.initial_size != canvas.target_size() { return Err("polygon replay initial dimensions differ from Player dimensions".into()); }
    let camera = app.world.resource::<ExtractedScene>().active_camera.ok_or("polygon replay lacks a Player camera")?;
    let limit = gpu.device.limits().max_texture_dimension_2d;
    let record = |app: &App, size| {
        let member = app.world.get_resource::<crate::canvas::PlayerScreenPlan>().and_then(|plan| plan.0.as_ref())
            .and_then(|screen| screen.plan.members().first());
        let fallback = app.world.resource::<ExtractedScene>().frame_camera(size, limit);
        sample(&app.world, camera, size, member, fallback)
    };
    let mut samples = vec![record(app, plan.initial_size)?];
    samples[0]["stage"] = json!("initial");
    for (index, stage) in plan.stages.into_iter().enumerate() {
        stage.apply(&mut app.world, camera)?;
        canvas.set_replay_viewport(app, stage.size, 1.0, [0.0; 2])?;
        match stage.tick {
            Tick::Fixed => { canvas.tick_fixed_preparing_canvas(app, |app| { presentation.sync_canvas_mask_assets(app); }); }
            Tick::Update => { app.tick(0.0); canvas.refresh(app); }
            Tick::Paused | Tick::DisplayOnly => {}
        }
        check_scripts(app)?;
        let mut current = record(app, stage.size)?;
        current["stage"] = json!(stage.label);
        if stage.capture {
            let [width, height] = stage.size;
            let path = report.with_extension(format!("{}.png", index + 1));
            let (rgba, stats) = presentation.capture(app, gpu, width, height)?;
            crate::write_png(&path, &rgba, width, height)?;
            current["capture"] = json!(path.file_name().unwrap().to_string_lossy());
            current["draws"] = json!(stats.draw_count);
        }
        samples.push(current);
    }
    crate::platformer_capture::write_json(report, &json!({"samples": samples}))
}
