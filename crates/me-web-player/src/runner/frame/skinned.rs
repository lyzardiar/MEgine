//! Assemble Web scene skins from verified GLB payloads.
use std::sync::Arc;

use me_ecs::World;
use me_platform::Vfs;
use me_render::SceneRenderer;
use me_scene::skinning_3d::{install_mounted_skinning_3d, preflight_mounted_skinning_3d, sync_mounted_skinning_3d};

use super::super::BootFailure;

pub(super) fn install(world: &mut World, vfs: Arc<Vfs>, mounted_paths: &[String]) -> Result<(), String> {
    install_mounted_skinning_3d(world, vfs, mounted_paths)
}

pub(super) fn preflight(world: &mut World, renderer: &mut SceneRenderer, scene_path: &str) -> Result<bool, BootFailure> {
    preflight_mounted_skinning_3d(world, Some(renderer)).map_err(|issue| {
        let mut failure = BootFailure::new("SkinningPreflightFailed", "scene_restore", issue.to_string())
            .asset(if issue.path.is_empty() { scene_path } else { &issue.path });
        failure.detail["scene_path"] = serde_json::json!(scene_path);
        failure.detail["entity_stable_id"] = serde_json::json!(issue.stable_id);
        failure.detail["model_guid"] = serde_json::json!(issue.model_guid);
        failure.detail["fault_code"] = serde_json::json!(issue.code);
        failure
    })
}

pub(super) fn sync(world: &mut World, renderer: &mut SceneRenderer) -> bool {
    sync_mounted_skinning_3d(world, Some(renderer))
}
