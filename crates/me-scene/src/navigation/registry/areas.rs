//! The editor keeps a copy-on-write mesh until the surface is rebound by a scene transaction.
use super::{AssetGuid, Entity, NavMesh3D, NavMeshRegistry3D, Path, World};
use me_asset::navmesh::NavMeshAssetSource;
use std::sync::Arc;

pub(super) const EXTERNAL_CHANGE: &str = "The navigation asset changed on disk. Revert Areas to load the current asset.";

#[derive(Clone)]
pub(super) struct AreaEdit {
    pub(super) source: NavMeshAssetSource,
    original: Arc<NavMesh3D>,
    changed: usize,
}

impl AreaEdit {
    pub(super) fn new(source: &NavMeshAssetSource, mesh: &Arc<NavMesh3D>) -> Self {
        Self { source: source.clone(), original: mesh.clone(), changed: 0 }
    }

    pub(super) fn record(&mut self, poly: u32, old: u8, new: u8) {
        let Some(saved) = self.original.polygon_area(poly) else { return; };
        if old == saved { self.changed += 1; }
        else if new == saved { self.changed = self.changed.saturating_sub(1); }
    }

    pub(super) fn dirty(&self) -> bool { self.changed != 0 }

    pub(super) fn same_metadata(&self, source: &NavMeshAssetSource) -> bool {
        self.source.guid == source.guid && self.source.path == source.path && self.source.guid_fallback == source.guid_fallback && self.source.sidecar == source.sidecar
    }
}

pub fn navmesh_areas_dirty_3d(world: &World) -> bool {
    world.get_resource::<NavMeshRegistry3D>().and_then(|registry| registry.area_edit.as_ref()).is_some_and(AreaEdit::dirty)
}

/// Discard only the preview edits. Agent filters, costs and other scene history are independent.
pub fn revert_navmesh_areas_3d(world: &mut World) -> Result<(), String> {
    if super::super::agent::is_navigation_play(world) { return Err("Read-only while playing".into()); }
    let mut registry = world.get_resource_mut::<NavMeshRegistry3D>().ok_or("No active navigation mesh")?;
    let edit = registry.area_edit.as_mut().ok_or("Load a navigation asset first")?;
    if !edit.dirty() { return Ok(()); }
    edit.changed = 0;
    registry.loaded_mesh = Some(edit.original.clone());
    registry.bump_revision();
    registry.sync_primary_mirror();
    Ok(())
}

/// Prepare a separate immutable file pair. The editor owns the undoable binding operation.
#[cfg(feature = "ron-format")]
pub fn publish_navmesh_areas_3d(world: &World, project: &Path, scene: &str, entity: Entity) -> Result<(AssetGuid, String), String> {
    if super::super::agent::is_navigation_play(world) { return Err("Read-only while playing".into()); }
    let registry = world.get_resource::<NavMeshRegistry3D>().ok_or("No active navigation mesh")?;
    if registry.diagnostic.as_deref() == Some(EXTERNAL_CHANGE) { return Err(EXTERNAL_CHANGE.into()); }
    let binding = world.get::<super::NavMeshSurface3D>(entity).ok_or("Select a navigation surface")?;
    let edit = registry.area_edit.as_ref().ok_or("Load a navigation asset first")?;
    if !binding.enabled || !crate::format::authored_scene_entity(world, entity) || registry.active_surface != Some(entity)
        || registry.status != super::NavMeshAssetStatus3D::Ready || registry.active_guid != Some(edit.source.guid)
        || registry.active_path != edit.source.path || binding.asset_guid != registry.active_guid || edit.source.guid_fallback {
        return Err("The navigation surface changed. Reload it or bake it again before saving areas.".into());
    }
    let mesh = registry.loaded_mesh.as_ref().ok_or("No active navigation mesh")?;
    let name = world.get::<crate::SceneName>(entity).map_or("", |name| name.0.as_str());
    me_asset::navmesh::publish_navmesh_area_revision(project, &edit.source, scene, name, mesh.polygon_areas()).map_err(|error| error.to_string())
}

#[cfg(not(feature = "ron-format"))]
pub fn publish_navmesh_areas_3d(_: &World, _: &Path, _: &str, _: Entity) -> Result<(AssetGuid, String), String> {
    Err("Saving navigation areas requires RON support".into())
}
