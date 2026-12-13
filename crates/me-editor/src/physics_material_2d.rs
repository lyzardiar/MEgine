//! Material identity and physics updates follow the same project revision as Project rows.

pub(crate) mod asset;

use crate::state::EditorState;
use me_app::App;
use me_asset::physics_material_2d::MaterialIndex;
use me_base::{AssetGuid, PhysicsMaterial2DData};
use me_ecs::{Entity, Or, With};
use me_physics::{Collider2D, PhysicsMaterial2DRegistry, TilemapCollider2D, effective_surface_material_2d};
use me_scene::physics_material_2d as resolver;
use std::cell::{Cell, Ref, RefCell};
use std::path::PathBuf;

struct Cached {
    project: PathBuf,
    assets: PathBuf,
    revision: u64,
    index: Result<MaterialIndex, String>,
}

#[derive(Default)]
pub(crate) struct Index {
    snapshot: RefCell<Option<Cached>>,
    pending: Cell<bool>,
    surfaces: Vec<(Entity, bool, AssetGuid, PhysicsMaterial2DData)>,
}

fn cache(state: &EditorState, index: Result<MaterialIndex, String>) -> Cached {
    Cached {
        project: state.project_root.clone(),
        assets: state.assets_root.clone(),
        revision: state.asset_index_revision,
        index,
    }
}

/// The worker has already read matching entries. Publish only *after* installing
/// the new revision, so a cancelled or stale job cannot change live contacts.
pub(crate) fn install(state: &EditorState, materials: Result<MaterialIndex, String>) {
    state.pmat_drafts.invalidate();
    state.pmat_index.snapshot.replace(Some(cache(state, materials)));
    state.pmat_index.pending.set(true);
}

pub(crate) fn invalidate_index(state: &EditorState) {
    state.pmat_drafts.invalidate();
    state.pmat_index.snapshot.replace(None);
    state.pmat_index.pending.set(true);
}

pub(crate) fn index(state: &EditorState) -> Ref<'_, Result<MaterialIndex, String>> {
    let slot = &state.pmat_index.snapshot;
    let stale = slot.borrow().as_ref().is_none_or(|v| {
        v.project != state.project_root || v.assets != state.assets_root
            || v.revision != state.asset_index_revision
    });
    if stale {
        // A scene may open before the first Project snapshot. A synchronous
        // asset write can also invalidate a single published revision.
        slot.replace(Some(cache(state, MaterialIndex::scan(&state.project_root))));
    }
    Ref::map(slot.borrow(), |slot| &slot.as_ref().expect("material index installed").index)
}

pub(crate) fn refresh_pending(state: &mut EditorState, app: &mut App) {
    if state.pmat_index.pending.get() && !state.is_playing {
        refresh(state, app);
    }
}

pub(crate) fn refresh(state: &mut EditorState, app: &mut App) {
    if state.is_playing || resolver::editor_play_active(&app.world) { return; }
    state.pmat_index.pending.set(false);
    if !resolver::has_bindings(&mut app.world) {
        resolver::clear(&mut app.world);
        if !state.pmat_index.surfaces.is_empty() {
            sync_surfaces(state, app);
        }
        return;
    }
    let messages = match &*index(state) {
        Ok(materials) => resolver::refresh_from_index(&mut app.world, materials),
        Err(error) => resolver::refresh_failed(&mut app.world, error),
    };
    for message in messages {
        state.log("WARN", message);
    }
    sync_surfaces(state, app);
}

/// Edit ticks propagate transforms without a fixed step. Only synchronize the
/// physics world if a binding or its resolved surface actually changed.
fn sync_surfaces(state: &mut EditorState, app: &mut App) {
    let world = &mut app.world;
    if !world.contains_resource::<me_physics::PhysicsWorld2D>() { return; }
    let mut query = world.query_filtered::<(Entity, Option<&Collider2D>, Option<&TilemapCollider2D>),
        Or<(With<Collider2D>, With<TilemapCollider2D>)>>();
    let registry = world.get_resource::<PhysicsMaterial2DRegistry>();
    let mut surfaces = Vec::with_capacity(state.pmat_index.surfaces.len());
    for (entity, collider, tilemap) in query.iter(world) {
        if let Some(c) = collider && let Some(guid) = c.material {
            surfaces.push((entity, false, guid, effective_surface_material_2d(c.material, c.friction, c.restitution, false, registry)));
        }
        if let Some(c) = tilemap && let Some(guid) = c.material {
            surfaces.push((entity, true, guid, effective_surface_material_2d(c.material, c.friction, c.restitution, true, registry)));
        }
    }
    if state.pmat_index.surfaces != surfaces {
        state.pmat_index.surfaces = surfaces;
        me_physics::sync_bodies_and_colliders_2d(world);
    }
}
