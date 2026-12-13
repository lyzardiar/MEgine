//! Scene-owned Physics Material 2D slots shared by collider inspectors.

pub(crate) mod picker;
mod view;
#[cfg(test)]
mod tests;

use super::form::Form;
use crate::state::EditorState;
use me_app::App;
use me_asset::physics_material_2d::{PhysicsMaterial2DAsset, is_material_path};
use me_base::{AssetGuid, PhysicsMaterial2DData, normalize_material_guid};
use me_ecs::{Entity, World};
use me_physics::{Collider2D, PhysicsMaterial2DRegistry, TilemapCollider2D};
use me_scene::{PhysicsMaterial2DPaths, SceneOp, TransactionBatch};
use me_ui::{UiNodeId, UiTree};
use std::path::{Component, Path, PathBuf};

const COLLIDER_PICK: &str = "P2ColliderMatPick";
const TILEMAP_PICK: &str = "P2TilemapMatPick";
type Resolved = (AssetGuid, String, PhysicsMaterial2DAsset);

#[derive(Clone, Copy)]
struct Slot<'a> {
    guid: Option<AssetGuid>,
    hint: &'a str,
    friction: f32,
    restitution: f32,
    sensor: bool,
    enabled: bool,
}

impl<'a> Slot<'a> {
    fn read(world: &'a World, entity: Entity, tilemap: bool) -> Option<Self> {
        let hint = hint(world, entity, tilemap);
        let (guid, friction, restitution, sensor, enabled) = if tilemap {
            let c = world.get::<TilemapCollider2D>(entity)?;
            (c.material, c.friction, c.restitution, c.is_sensor, c.enabled)
        } else {
            let c = world.get::<Collider2D>(entity)?;
            (c.material, c.friction, c.restitution, c.is_sensor, c.enabled)
        };
        Some(Self { guid: normalize_material_guid(guid), hint, friction, restitution, sensor, enabled })
    }

    fn bound(self) -> bool { self.guid.is_some() || !self.hint.is_empty() }

    fn effective(self, world: &World, tilemap: bool) -> PhysicsMaterial2DData {
        me_physics::effective_surface_material_2d(self.guid, self.friction, self.restitution,
            tilemap, world.get_resource::<PhysicsMaterial2DRegistry>())
    }
}

fn hint(world: &World, entity: Entity, tilemap: bool) -> &str {
    world.get::<PhysicsMaterial2DPaths>(entity)
        .map_or("", |paths| if tilemap { &paths.tilemap } else { &paths.collider })
}

pub(super) fn bound_surface(world: &World, entity: Entity, tilemap: bool) -> Option<PhysicsMaterial2DData> {
    let slot = Slot::read(world, entity, tilemap)?;
    slot.bound().then(|| slot.effective(world, tilemap))
}

fn prefix(tilemap: bool) -> &'static str { if tilemap { "P2Tilemap" } else { "P2Collider" } }
fn anchor(tilemap: bool) -> &'static str { if tilemap { TILEMAP_PICK } else { COLLIDER_PICK } }
fn target(id: &str) -> Option<(bool, &str)> {
    let (tilemap, suffix) = id.strip_prefix("P2TilemapMat").map(|s| (true, s))
        .or_else(|| id.strip_prefix("P2ColliderMat").map(|s| (false, s)))?;
    matches!(suffix, "Pick" | "Clear" | "Locate" | "Rebind" | "Edit").then_some((tilemap, suffix))
}

pub(super) fn is_control(id: &str) -> bool { target(id).is_some() }

fn editable(state: &EditorState, app: &App, entity: Entity, tilemap: bool) -> bool {
    state.inspected_entity() == Some(entity) && super::tile_collider::editable(state, entity)
        && Slot::read(&app.world, entity, tilemap).is_some_and(|c| c.enabled)
}

fn resolve(state: &EditorState, guid: Option<AssetGuid>, path: &str) -> Result<Resolved, String> {
    crate::physics_material_2d::index(state).as_ref().map_err(Clone::clone)?.resolve(guid, path)
}

fn relative_drop_path(state: &EditorState, path: &Path) -> Result<String, String> {
    if !is_material_path(path) || !path.starts_with(&state.assets_root) {
        return Err("Drop a Physics Material 2D (.pmat2d.ron) from Project".into());
    }
    Ok(state.rel_path(path))
}

fn safe_asset_path(state: &EditorState, path: &str) -> Option<PathBuf> {
    let rel = Path::new(path);
    if !is_material_path(rel) || !rel.components().all(|c| matches!(c, Component::Normal(_))) { return None; }
    let full = state.project_root.join(rel);
    (full.starts_with(&state.assets_root) && state.asset_index.iter().any(|e| !e.is_dir && e.path == full)).then_some(full)
}

/// Resolve the source independently of its contents. A saved path hint may have
/// been reused by another asset after the bound GUID moved.
fn inspection(state: &EditorState, slot: Slot<'_>) -> (Result<Resolved, String>, Option<String>) {
    let snapshot = crate::physics_material_2d::index(state);
    let index = match snapshot.as_ref() {
        Ok(index) => index,
        Err(error) => return (Err(error.clone()), None),
    };
    let result = index.resolve(slot.guid, slot.hint);
    let path = match &result {
        Ok((_, path, _)) => Some(path.clone()),
        Err(_) => {
            let identity = slot.guid.or_else(|| index.identity_for_path(slot.hint).ok());
            identity.and_then(|guid| index.unique_path(guid).ok()).map(str::to_owned)
        }
    };
    (result, path)
}

fn locate(state: &mut EditorState, app: &App, entity: Entity, tilemap: bool, inspect: bool) {
    let Some(slot) = Slot::read(&app.world, entity, tilemap) else { return };
    crate::physics_material_2d::invalidate_index(state);
    let (resolved, path) = inspection(state, slot);
    let Some(full) = path.as_deref().and_then(|path| safe_asset_path(state, path)) else { return; };
    // A broken asset can have an untrusted path hint. Only open a real file inside project assets.
    if !full.canonicalize().ok().zip(state.assets_root.canonicalize().ok())
        .is_some_and(|(real, root)| real.starts_with(root) && real.is_file()) { return; }
    if inspect || resolved.is_err() { crate::sprite_draft_leave::reveal_asset(state, full); }
    else { crate::tile_palette::reveal_path(state, full); }
}

fn commit(state: &mut EditorState, app: &mut App, entity: Entity, tilemap: bool, material: Option<AssetGuid>, path: String) {
    if !editable(state, app, entity, tilemap) { return; }
    let slot = Slot::read(&app.world, entity, tilemap).unwrap();
    if slot.guid == material && slot.hint == path { return; }
    let op = SceneOp::SetPhysicsMaterial2D { entity_bits: entity.to_bits(), tilemap, material, path };
    let label = if material.is_some() { "Assign Physics Material 2D" } else { "Clear Physics Material 2D" };
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] });
}

fn assign(state: &mut EditorState, app: &mut App, entity: Entity, tilemap: bool, guid: Option<AssetGuid>, hint: &str) {
    if !editable(state, app, entity, tilemap) { return; }
    // Validate a queued picker choice or drop against the current filesystem once on release.
    crate::physics_material_2d::invalidate_index(state);
    match resolve(state, guid, hint) {
        Ok((guid, path, _)) => commit(state, app, entity, tilemap, Some(guid), path),
        Err(error) => state.status_message = format!("Cannot assign Physics Material 2D · {error}"),
    }
}

pub(crate) fn has_slot(tree: &UiTree) -> bool {
    tree.iter().any(|(_, n)| matches!(n.name.as_str(), COLLIDER_PICK | TILEMAP_PICK))
}

pub(crate) fn drag_hover(state: &mut EditorState, app: &App, tree: Option<&UiTree>, at: [f32; 2], path: Option<&Path>) {
    let feedback = tree.zip(path).and_then(|(tree, path)| {
        let hit = crate::controls_ctx::hover_name(tree, at[0], at[1]);
        let (tilemap, "Pick") = target(&hit)? else { return None; };
        let entity = state.inspected_entity()?;
        if state.physics_ui.material_drag_owner != Some(entity) || !editable(state, app, entity, tilemap) { return None; }
        let checked = relative_drop_path(state, path).and_then(|path| resolve(state, None, &path));
        let valid = checked.is_ok();
        let message = match checked {
            Ok((_, path, _)) => format!("Drop to assign Physics Material 2D · {path}"),
            Err(error) => error,
        };
        Some(((entity, tilemap, valid), message))
    });
    state.physics_ui.material_hover = feedback.as_ref().map(|(target, _)| *target);
    if let Some((_, message)) = feedback { state.status_message = message; }
}

pub(crate) fn finish_drop(state: &mut EditorState, app: &mut App, hit: &str, path: &Path, owner: Option<Entity>) -> bool {
    if !matches!(target(hit), Some((_, "Pick"))) { return false; }
    if owner.is_some() && owner == state.inspected_entity() { drop_asset(state, app, hit, path); }
    true
}

pub(crate) fn drop_asset(state: &mut EditorState, app: &mut App, hit: &str, path: &Path) -> bool {
    let Some((tilemap, "Pick")) = target(hit) else { return false; };
    let Some(entity) = state.inspected_entity().filter(|&e| editable(state, app, e, tilemap)) else { return true; };
    match relative_drop_path(state, path) {
        Ok(hint) => assign(state, app, entity, tilemap, None, &hint),
        Err(error) => state.status_message = error,
    }
    true
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if picker::command(id, state, app) { return true; }
    let Some((tilemap, action)) = target(id) else { return false; };
    let Some(entity) = state.inspected_entity() else { return true; };
    match action {
        "Locate" | "Edit" => locate(state, app, entity, tilemap, action == "Edit"),
        "Clear" => commit(state, app, entity, tilemap, None, String::new()),
        _ if editable(state, app, entity, tilemap) => {
            let current = Slot::read(&app.world, entity, tilemap).and_then(|s| s.guid);
            picker::open(state, entity, tilemap, current);
        }
        _ => {}
    }
    true
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, panel: UiNodeId, entity: Entity, tilemap: bool) {
    if let Some(slot) = Slot::read(&form.app.world, entity, tilemap) {
        view::build(tree, form, panel, entity, tilemap, slot);
    }
}
