use super::{NavMeshSurface3D, collect_static_nav_geometry_3d, registry::{NavMeshLookup3D, active_surface, update_registry}};
use bevy_ecs::system::RunSystemOnce;
use me_asset::navmesh::{NavMeshPublishError, publish_navmesh};
use me_base::AssetGuid;
use me_ecs::{Entity, SceneRecordId, World};
use me_nav::{NavBakeError, NavMeshArchiveV1, bake_navmesh_3d};
use me_render::gizmo::PickMeshData;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum BakeSceneNavMeshError {
    #[error("navigation surface {0:?} no longer exists")]
    MissingSurface(Entity),
    #[error("navigation surface {0:?} is outside the authored scene")]
    NonAuthoredSurface(Entity),
    #[error(transparent)]
    Bake(#[from] NavBakeError),
    #[error(transparent)]
    Publish(#[from] NavMeshPublishError),
}

/// Shared baking entry for editor commands and offline tools.
pub fn bake_scene_navmesh_3d<'a>(world: &mut World, project: &Path, scene: &str, entity: Entity,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>) -> Result<(AssetGuid, String), BakeSceneNavMeshError> {
    let surface = world.get::<NavMeshSurface3D>(entity).cloned().ok_or(BakeSceneNavMeshError::MissingSurface(entity))?;
    world.init_resource::<me_ecs::HierarchyBuckets>();
    let _ = world.run_system_once(crate::hierarchy::sync_hierarchy_order);
    let _ = world.run_system_once(me_ecs::propagate_transforms_system);
    crate::record_keys::assign_document_ids(world);
    let id = world.get::<SceneRecordId>(entity).ok_or(BakeSceneNavMeshError::NonAuthoredSurface(entity))?.0;
    let name = world.get::<crate::SceneName>(entity).map_or("", |name| name.0.as_str()).to_owned();
    let geometry = super::collect_static_nav_geometry_3d(world, surface.settings, cooked);
    for warning in geometry.warnings { tracing::warn!(?warning, "navigation bake source skipped"); }
    let baked = bake_navmesh_3d(&geometry.triangles, surface.settings)?;
    let archive = NavMeshArchiveV1::from_baked(baked, geometry.source_geometry_blake3);
    let (guid, path) = publish_navmesh(project, surface.asset_guid, &surface.asset_path, scene, &name, id, &archive)?;
    if let Some(mut binding) = world.get_mut::<NavMeshSurface3D>(entity) {
        if binding.asset_guid != Some(guid) { binding.asset_guid = Some(guid); }
        if binding.asset_path != path { binding.asset_path.clone_from(&path); }
    }
    if active_surface(world).0.is_some_and(|(active, _)| active == entity) {
        update_registry(world, Some(&NavMeshLookup3D::Project(project.into())), Some(archive.source_geometry_blake3), true);
    }
    Ok((guid, path))
}
