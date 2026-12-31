use super::{
    NavBakeSettings3D, NavMeshAssetStatus3D, NavMeshRegistry3D, NavMeshSurface3D,
    collect_static_nav_geometry_3d,
    registry::{NavMeshLookup3D, active_surfaces, update_registry_slot},
};
use bevy_ecs::system::RunSystemOnce;
#[cfg(feature = "ron-format")]
use me_asset::navmesh::{NavMeshPublishError, publish_navmesh, publish_navmesh_revision, repair_navmesh};
use me_base::AssetGuid;
use me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID;
use me_ecs::{Entity, World};
#[cfg(feature = "ron-format")]
use me_ecs::SceneRecordId;
use me_nav::{NavBakeError, NavMeshArchiveV1, bake_navmesh_3d};
use me_project::nav_settings::ProjectNavigationSettings;
use me_render::gizmo::PickMeshData;
use std::borrow::Cow;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum BakeSceneNavMeshError {
    #[error("navigation surface {0:?} no longer exists")]
    MissingSurface(Entity),
    #[error("navigation surface {0:?} is outside the authored scene")]
    NonAuthoredSurface(Entity),
    #[error(transparent)]
    Bake(#[from] NavBakeError),
    #[cfg(feature = "ron-format")]
    #[error(transparent)]
    Publish(#[from] NavMeshPublishError),
    #[cfg(not(feature = "ron-format"))]
    #[error("RON format disabled in this build")]
    RonDisabled,
}

/// Resolves bake settings for a surface using optional project navigation settings.
pub fn resolve_surface_bake_settings_3d(
    surface: &NavMeshSurface3D,
    project_settings: Option<&ProjectNavigationSettings>,
) -> NavBakeSettings3D {
    project_settings.map_or(surface.settings, |settings| settings.resolve_settings(surface.agent_type_id))
}

#[cfg(feature = "ron-format")]
fn surface_asset_label<'a>(name: &'a str, agent_type_id: u32) -> Cow<'a, str> {
    if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID {
        Cow::Borrowed(name)
    } else {
        let base = if name.trim().is_empty() { "Surface" } else { name.trim() };
        Cow::Owned(format!("{base}-agent-{agent_type_id}"))
    }
}

#[cfg(feature = "ron-format")]
pub(super) fn load_project_nav_settings(project: &Path) -> Option<ProjectNavigationSettings> {
    if !project.join(me_project::nav_settings::NAVIGATION_SETTINGS_PATH).is_file() {
        return None;
    }
    me_project::nav_settings::load_navigation_settings(project).ok()
}

#[cfg(feature = "ron-format")]
pub(super) fn resolve_bake_settings(
    project: &Path,
    surface: &NavMeshSurface3D,
    project_settings: Option<&ProjectNavigationSettings>,
) -> NavBakeSettings3D {
    if let Some(settings) = project_settings {
        return settings.resolve_settings(surface.agent_type_id);
    }
    if let Some(settings) = load_project_nav_settings(project)
        && let Some(entry) = settings.agent_type(surface.agent_type_id)
    {
        return entry.settings;
    }
    surface.settings
}

/// Bake to the existing identity for offline tooling and fixture regeneration.
#[cfg(feature = "ron-format")]
pub fn bake_scene_navmesh_3d<'a>(
    world: &mut World,
    project: &Path,
    scene: &str,
    entity: Entity,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<(AssetGuid, String), BakeSceneNavMeshError> {
    bake_scene_navmesh_with_settings_3d(world, project, scene, entity, None, cooked)
}

/// Bake using an explicit project navigation settings table when supplied.
#[cfg(feature = "ron-format")]
pub fn bake_scene_navmesh_with_settings_3d<'a>(
    world: &mut World,
    project: &Path,
    scene: &str,
    entity: Entity,
    project_settings: Option<&ProjectNavigationSettings>,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<(AssetGuid, String), BakeSceneNavMeshError> {
    let surface = world
        .get::<NavMeshSurface3D>(entity)
        .cloned()
        .ok_or(BakeSceneNavMeshError::MissingSurface(entity))?;
    let settings = resolve_bake_settings(project, &surface, project_settings);
    let archive = build_archive(world, settings, cooked)?;
    crate::record_keys::assign_document_ids(world);
    let id = world
        .get::<SceneRecordId>(entity)
        .ok_or(BakeSceneNavMeshError::NonAuthoredSurface(entity))?
        .0;
    let name = world.get::<crate::SceneName>(entity).map_or("", |name| name.0.as_str()).to_owned();
    let label = surface_asset_label(&name, surface.agent_type_id);
    let (guid, path) = publish_navmesh(project, surface.asset_guid, &surface.asset_path, scene, &label, id, &archive)?;
    if let Some(mut binding) = world.get_mut::<NavMeshSurface3D>(entity) {
        if binding.asset_guid != Some(guid) {
            binding.asset_guid = Some(guid);
        }
        if binding.asset_path != path {
            binding.asset_path.clone_from(&path);
        }
    }
    if active_surfaces(world)
        .get(&surface.agent_type_id)
        .and_then(|(active, _)| active.as_ref())
        .is_some_and(|(active, _)| *active == entity)
    {
        update_registry_slot(
            world,
            surface.agent_type_id,
            Some(&NavMeshLookup3D::Project(project.into())),
            Some(archive.source_geometry_blake3),
            true,
        );
    }
    Ok((guid, path))
}

#[cfg(not(feature = "ron-format"))]
pub fn bake_scene_navmesh_3d<'a>(
    _world: &mut World,
    _project: &Path,
    _scene: &str,
    _entity: Entity,
    _cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<(AssetGuid, String), BakeSceneNavMeshError> {
    Err(BakeSceneNavMeshError::RonDisabled)
}

#[cfg(not(feature = "ron-format"))]
pub fn bake_scene_navmesh_with_settings_3d<'a>(
    _world: &mut World,
    _project: &Path,
    _scene: &str,
    _entity: Entity,
    _project_settings: Option<&ProjectNavigationSettings>,
    _cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<(AssetGuid, String), BakeSceneNavMeshError> {
    Err(BakeSceneNavMeshError::RonDisabled)
}

/// Prepare an editor bake without changing the scene binding or navigation registry.
#[cfg(feature = "ron-format")]
pub fn bake_scene_navmesh_revision_3d<'a>(
    world: &mut World,
    project: &Path,
    scene: &str,
    entity: Entity,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<(AssetGuid, String), BakeSceneNavMeshError> {
    bake_scene_navmesh_revision_with_settings_3d(world, project, scene, entity, None, cooked)
}

/// Prepare an editor bake using an explicit project navigation settings table when supplied.
#[cfg(feature = "ron-format")]
pub fn bake_scene_navmesh_revision_with_settings_3d<'a>(
    world: &mut World,
    project: &Path,
    scene: &str,
    entity: Entity,
    project_settings: Option<&ProjectNavigationSettings>,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<(AssetGuid, String), BakeSceneNavMeshError> {
    let surface = world
        .get::<NavMeshSurface3D>(entity)
        .cloned()
        .ok_or(BakeSceneNavMeshError::MissingSurface(entity))?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(BakeSceneNavMeshError::NonAuthoredSurface(entity));
    }
    let settings = resolve_bake_settings(project, &surface, project_settings);
    let archive = build_archive(world, settings, cooked)?;
    let name = world.get::<crate::SceneName>(entity).map_or("", |name| name.0.as_str());
    let label = surface_asset_label(name, surface.agent_type_id);
    Ok(publish_navmesh_revision(project, surface.asset_guid, &surface.asset_path, scene, &label, &archive)?)
}

#[cfg(not(feature = "ron-format"))]
pub fn bake_scene_navmesh_revision_3d<'a>(
    _world: &mut World,
    _project: &Path,
    _scene: &str,
    _entity: Entity,
    _cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<(AssetGuid, String), BakeSceneNavMeshError> {
    Err(BakeSceneNavMeshError::RonDisabled)
}

#[cfg(not(feature = "ron-format"))]
pub fn bake_scene_navmesh_revision_with_settings_3d<'a>(
    _world: &mut World,
    _project: &Path,
    _scene: &str,
    _entity: Entity,
    _project_settings: Option<&ProjectNavigationSettings>,
    _cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<(AssetGuid, String), BakeSceneNavMeshError> {
    Err(BakeSceneNavMeshError::RonDisabled)
}

#[cfg(feature = "ron-format")]
pub fn repair_scene_navmesh_3d<'a>(
    runtime: &mut World,
    project: &Path,
    snapshot: &crate::SceneAsset,
    id: u64,
    surface: &NavMeshSurface3D,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<(), String> {
    let guid = surface.asset_guid.ok_or("Play repair requires a bound navigation GUID")?;
    let authored = snapshot
        .entities
        .iter()
        .find(|row| row.stable_id == id)
        .and_then(|row| row.navmesh_surface_3d.as_ref())
        .ok_or("Play repair requires an authored navigation surface")?;
    if authored.asset_guid != Some(guid) || authored.asset_path != surface.asset_path {
        return Err("Play repair requires the authored navigation binding".into());
    }
    let mut world = World::new();
    crate::format::try_restore_scene_snapshot(&mut world, snapshot).map_err(|error| error.to_string())?;
    let settings = resolve_bake_settings(project, authored, None);
    let archive = build_archive(&mut world, settings, cooked).map_err(|error| error.to_string())?;
    repair_navmesh(project, guid, &authored.asset_path, &archive).map_err(|error| error.to_string())?;
    update_registry_slot(
        runtime,
        authored.agent_type_id,
        Some(&NavMeshLookup3D::Project(project.into())),
        Some(archive.source_geometry_blake3),
        true,
    );
    let registry = runtime.resource::<NavMeshRegistry3D>();
    let status = registry.slot_status(authored.agent_type_id);
    if status != NavMeshAssetStatus3D::Ready {
        return Err(registry
            .slot_diagnostic(authored.agent_type_id)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Navigation repair reached {status:?}")));
    }
    Ok(())
}

#[cfg(not(feature = "ron-format"))]
pub fn repair_scene_navmesh_3d<'a>(
    _runtime: &mut World,
    _project: &Path,
    _snapshot: &crate::SceneAsset,
    _id: u64,
    _surface: &NavMeshSurface3D,
    _cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<(), String> {
    Err("RON format disabled in this build".into())
}

fn build_archive<'a>(
    world: &mut World,
    settings: NavBakeSettings3D,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>,
) -> Result<NavMeshArchiveV1, NavBakeError> {
    world.init_resource::<me_ecs::HierarchyBuckets>();
    let _ = world.run_system_once(crate::hierarchy::sync_hierarchy_order);
    let _ = world.run_system_once(me_ecs::propagate_transforms_system);
    let geometry = collect_static_nav_geometry_3d(world, settings, cooked);
    for warning in geometry.warnings {
        tracing::warn!(?warning, "navigation bake source skipped");
    }
    let baked = bake_navmesh_3d(&geometry.triangles, settings)?;
    Ok(NavMeshArchiveV1::from_baked(baked, geometry.source_geometry_blake3))
}
