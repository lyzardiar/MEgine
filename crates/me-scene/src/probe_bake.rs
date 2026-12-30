//! Bake from a saved scene on a private renderer. No live Editor world is shared with the worker.

use me_app::{App, CorePlugin};
use me_project::ProjectEnvironmentSettings;
use me_render::{ExtractedScene, RenderPlugin, SceneRenderer, reflection_probe::{MAX_REFLECTION_PROBES, ReflectionProbe}};
use std::{path::Path, sync::atomic::{AtomicBool, Ordering}};

mod publish;
#[cfg(test)]
mod tests;

pub const CANCELLED: &str = "Reflection probe bake cancelled";

fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) { return Err(CANCELLED.into()); }
    Ok(())
}

fn apply_settings(scene: &mut ExtractedScene, settings: &ProjectEnvironmentSettings) {
    scene.env = crate::project_scene_environment(settings);
    if let Some(shadows) = settings.main_light_shadows { crate::apply_main_light_shadows(&mut scene.pipeline, shadows); }
}

pub fn bake(root: &Path, relative: &Path, expected: Option<blake3::Hash>, probe: ReflectionProbe, resolution: u32, cancel: &AtomicBool) -> Result<(), String> {
    bake_slot(root, relative, expected, 0, probe, resolution, cancel)
}

pub fn bake_slot(root: &Path, relative: &Path, expected: Option<blake3::Hash>, slot: usize, probe: ReflectionProbe, resolution: u32, cancel: &AtomicBool) -> Result<(), String> {
    check_cancel(cancel)?;
    if slot >= MAX_REFLECTION_PROBES { return Err("invalid reflection probe slot".into()); }
    let probe = probe.validate()?;
    if !matches!(resolution, 32 | 64 | 128) { return Err("reflection probe resolution must be 32, 64 or 128".into()); }
    let job = publish::Bake::open(root, relative, expected)?;
    let snapshot = job.snapshot()?;
    check_cancel(cancel)?;
    let hdr = job.hdr_blob()?;
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    crate::format::try_restore_scene_snapshot(&mut app.world, &snapshot).map_err(|error| error.to_string())?;

    check_cancel(cancel)?;
    let mut renderer = SceneRenderer::new_probe_baker()?;
    crate::skinning_3d::preflight_skinning_3d(&mut app.world, &job.root, Some(&mut renderer)).map_err(|error| error.to_string())?;
    crate::mesh_textures::runtime::Bindings::default().sync_startup(&mut app.world, &mut renderer, &job.root)?;
    app.tick_edit_only();
    let mut scene = app.world.resource_mut::<ExtractedScene>();
    if let Some(blob) = hdr { renderer.upload_environment_hdr_f16(&blob); }
    if let Some(settings) = job.environment.settings() { apply_settings(&mut scene, settings); }
    check_cancel(cancel)?;
    let pixels = renderer.capture_reflection_probe(&scene, probe, resolution)?;
    check_cancel(cancel)?;
    job.publish(job.probes.encode_slot(slot, probe, resolution, &pixels)?, || cancel.load(Ordering::Relaxed))
}
