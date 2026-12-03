use super::{Probe, Result, asset, author, message, require, shared};
use super::input::CTRL;
use shared::{LEGACY_BIN, LEGACY_RON, TILE_GROUP, TILEMAP};
use me_physics::sync_bodies_and_colliders_2d;
use serde_json::json;
use winit::keyboard::KeyCode;

pub(super) fn legacy(probe: &mut Probe) -> Result {
    let ron = asset(probe, LEGACY_RON);
    let bin = asset(probe, LEGACY_BIN);
    let documents = [me_scene::load_scene_ron(&ron).map_err(message)?, me_scene::load_scene_bin(&bin).map_err(message)?];
    require(documents[0] == documents[1], || "old RON and MSCENE41 decoded to different authored fields".into())?;
    let mut profiles = Vec::new();
    for path in [ron, bin] {
        probe.open(&path)?;
        shared::require_legacy_world(&mut probe.editor.app.world)?;
        probe.key(KeyCode::KeyP, CTRL);
        require(probe.editor.state.is_playing, || "legacy document did not start Play".into())?;
        let profile = shared::legacy_profile(&mut probe.editor.app)?;
        probe.key(KeyCode::KeyP, CTRL);
        require(!probe.editor.state.is_playing, || "legacy document did not Stop".into())?;
        probe.steps.push(json!({"checkpoint": "legacy-fixed-steps", "file": path, "observations": profile}));
        profiles.push(profile);
    }
    require(profiles[0] == profiles[1], || "old RON and MSCENE41 differ in query, event or Tilemap chunk traces".into())
}

pub(super) fn tilemap_slot(probe: &mut Probe) -> Result {
    probe.open(&asset(probe, LEGACY_RON))?;
    author::add_group(probe, TILE_GROUP)?;
    sync_bodies_and_colliders_2d(&mut probe.editor.app.world);
    let compare_slots = shared::slot_checkpoint(&mut probe.editor.app.world)?;
    probe.select(TILEMAP)?;
    probe.control(crate::physics_2d::composite::CHANGE)?;
    author::choose(probe, TILE_GROUP)?;
    author::apply(probe)?;
    author::expect_bound(probe, TILEMAP, TILE_GROUP)?;
    probe.expect_history([2, 0])?;
    sync_bodies_and_colliders_2d(&mut probe.editor.app.world);
    probe.steps.push(compare_slots(&probe.editor.app.world)?);
    probe.checkpoint("14-tilemap-independent-slot", &[TILE_GROUP], &[TILEMAP])?;

    probe.key(KeyCode::KeyP, CTRL);
    require(probe.editor.state.is_playing, || "co-entity Tilemap did not enter Play".into())?;
    probe.steps.push(shared::slot_trigger_trace(&mut probe.editor.app)?);
    probe.key(KeyCode::KeyP, CTRL);
    require(!probe.editor.state.is_playing, || "co-entity Tilemap did not Stop".into())
}
