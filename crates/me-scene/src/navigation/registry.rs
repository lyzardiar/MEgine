use super::{NavLinkEdge3D, NavMesh3D, NavMeshLinkDiagnostic3D, NavMeshSurface3D, NavPathResult3D, NavPathStatus3D, NavQueryOptions3D, geometry, links::{LinkRegistry, SurfaceIdentity}};
use super::obstacles::{ObstacleSnapshot, RuntimeObstacles};
use bevy_ecs::{prelude::Resource, system::SystemState};
use me_asset::navmesh::{NavMeshAssetError, NavMeshAssetIndex};
use me_base::{AssetGuid, Vec3};
use me_ecs::{Entity, HierarchyOrder, Query, SceneHierarchy, World};
use me_platform::Vfs;
use me_render::gizmo::PickMeshData;
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::Arc};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum NavMeshAssetStatus3D {
    #[default]
    Unassigned,
    Ready,
    StaleGeometry,
    MissingAsset,
    CorruptNavMesh,
    UnsupportedVersion,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum NavMeshWarnKind {
    MissingAsset,
    CorruptNavMesh,
    UnsupportedVersion,
    GuidFallback,
    MultipleActiveSurfaces,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct NavMeshWarnKey {
    pub kind: NavMeshWarnKind,
    pub guid: Option<AssetGuid>,
    pub path: String,
}

#[derive(Clone, Default, Resource)]
pub struct NavMeshRegistry3D {
    pub status: NavMeshAssetStatus3D,
    pub active_surface: Option<Entity>,
    pub active_guid: Option<AssetGuid>,
    pub active_path: String,
    pub loaded_mesh: Option<Arc<NavMesh3D>>,
    pub revision: u64,
    pub diagnostic: Option<String>,
    pub warned_keys: HashSet<NavMeshWarnKey>,
    baked_hash: Option<[u8; 32]>,
    live_hash: Option<[u8; 32]>,
    binary: Option<Arc<[u8]>>,
    invalid: Option<NavMeshAssetError>,
    pub(super) links: LinkRegistry,
    pub(super) obstacles: RuntimeObstacles,
}

pub type NavMeshRuntime3D = NavMeshRegistry3D;

impl NavMeshRegistry3D {
    pub fn find_path(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D) -> NavPathResult3D {
        self.obstacles.effective_mesh(self.loaded_mesh.as_ref()).map_or_else(unavailable_path, |mesh| mesh.find_path_with_obstacles(start, goal, options, &self.links.edges, &self.obstacles.snapshot.bounds))
    }

    fn warn_once(&mut self, key: NavMeshWarnKey, message: &str) {
        if self.warned_keys.insert(key.clone()) { tracing::warn!(?key, "{message}"); }
    }

    fn bump_revision(&mut self) { self.revision = self.revision.checked_add(1).expect("navigation revision exhausted"); }

    fn clear_faults(&mut self) {
        self.warned_keys.retain(|key| matches!(key.kind, NavMeshWarnKind::GuidFallback | NavMeshWarnKind::MultipleActiveSurfaces));
    }

    fn unassign(&mut self) {
        if self.status != NavMeshAssetStatus3D::Unassigned && (self.loaded_mesh.is_some() || self.active_guid.is_some() || !self.active_path.is_empty()) {
            self.bump_revision();
        }
        self.status = NavMeshAssetStatus3D::Unassigned;
        self.active_guid = None;
        self.active_path.clear();
        self.diagnostic = None;
        self.loaded_mesh = None;
        self.binary = None;
        self.invalid = None;
        self.baked_hash = None;
        self.warned_keys.retain(|key| key.kind == NavMeshWarnKind::MultipleActiveSurfaces);
    }
}

pub fn unavailable_path() -> NavPathResult3D {
    NavPathResult3D { status: NavPathStatus3D::NavMeshUnavailable, waypoints: Vec::new(), start_poly: None, end_poly: None, link_spans: Vec::new() }
}

#[derive(Clone, Default, Resource)]
pub(crate) struct PublishedNavigation3D {
    pub mesh: Option<Arc<NavMesh3D>>,
    pub edges: Arc<[NavLinkEdge3D]>,
    pub diagnostics: Arc<HashMap<Entity, NavMeshLinkDiagnostic3D>>,
    pub(in crate::navigation) surface: Option<SurfaceIdentity>,
    pub revision: u64,
    pub(super) obstacles: ObstacleSnapshot,
}

impl From<&NavMeshRegistry3D> for PublishedNavigation3D {
    fn from(registry: &NavMeshRegistry3D) -> Self {
        Self { mesh: registry.obstacles.effective_mesh(registry.loaded_mesh.as_ref()).cloned(), edges: registry.links.edges.clone(), diagnostics: registry.links.diagnostics.clone(),
            surface: registry.links.surface, revision: registry.revision, obstacles: registry.obstacles.snapshot.clone() }
    }
}

pub(crate) fn published_navigation(world: &World) -> PublishedNavigation3D {
    world.get_resource::<PublishedNavigation3D>().cloned()
        .or_else(|| world.get_resource::<NavMeshRegistry3D>().map(PublishedNavigation3D::from)).unwrap_or_default()
}

#[derive(Clone, Resource)]
pub(crate) enum NavMeshLookup3D {
    Project(PathBuf),
    Mounted(Arc<Vfs>),
}

/// Sets the common Player input before starting scripts, including packaged memory mounts.
pub fn set_navmesh_runtime_vfs(world: &mut World, vfs: Arc<Vfs>) {
    world.insert_resource(NavMeshLookup3D::Mounted(vfs));
}

pub(super) fn active_surface(world: &mut World) -> (Option<(Entity, NavMeshSurface3D)>, bool) {
    type Surfaces = Query<'static, 'static, (Entity, &'static NavMeshSurface3D, Option<&'static HierarchyOrder>)>;
    let mut state: SystemState<(Surfaces, SceneHierarchy)> = SystemState::new(world);
    let (query, hierarchy) = state.get(world).expect("navigation surface queries");
    let mut surfaces = query.iter().filter(|(entity, surface, _)| surface.enabled && hierarchy.is_active(*entity));
    let first = surfaces.next();
    let second = surfaces.next();
    let multiple = second.is_some();
    let active = first.into_iter().chain(second).chain(surfaces).min_by_key(|(entity, _, order)| (order.map_or(u32::MAX, |order| order.0), entity.to_bits()));
    (active.map(|(entity, surface, _)| (entity, surface.clone())), multiple)
}

pub(super) fn update_registry(world: &mut World, lookup: Option<&NavMeshLookup3D>, live_hash: Option<[u8; 32]>, force_revision: bool) {
    let (active, multiple) = active_surface(world);
    let mut registry = world.remove_resource::<NavMeshRegistry3D>().unwrap_or_default();
    let previous_revision = registry.revision;
    registry.live_hash = live_hash;
    registry.active_surface = active.as_ref().map(|(entity, _)| *entity);
    if let Some((entity, binding)) = active.filter(|(_, s)| s.asset_guid.is_some_and(|guid| !guid.is_zero()) || !s.asset_path.is_empty()) {
        let result = match lookup {
            Some(NavMeshLookup3D::Project(root)) => NavMeshAssetIndex::scan(root).map_err(|err| err.to_string()),
            Some(NavMeshLookup3D::Mounted(vfs)) => NavMeshAssetIndex::from_mounted_vfs(vfs).map_err(|err| err.to_string()),
            None => {
                world.insert_resource(registry);
                return;
            }
        }.map_err(NavMeshAssetError::CorruptNavMesh).and_then(|index| index.resolve(binding.asset_guid, &binding.asset_path));
        let result = result.and_then(|source| {
            let Some(source) = source else { return Ok(None); };
            if source.guid_fallback {
                registry.warn_once(NavMeshWarnKey { kind: NavMeshWarnKind::GuidFallback, guid: binding.asset_guid, path: source.path.clone() },
                    "navigation AssetGuid unavailable, using the saved path");
            }
            let same_mesh = registry.binary.as_ref().is_some_and(|bytes| bytes.as_ref() == source.binary.as_ref());
            if !force_revision && registry.active_guid == Some(source.guid) && same_mesh {
                if let Some(error) = &registry.invalid { return Err(error.clone()); }
                return Ok(Some((source, None)));
            }
            registry.binary = Some(source.binary.clone());
            match source.decode() {
                Ok(archive) => Ok(Some((source, Some(archive)))),
                Err(error) => {
                    registry.invalid = Some(error.clone());
                    Err(error)
                }
            }
        });
        match result {
            Ok(Some((source, archive))) => {
                let mesh_loaded = archive.is_some();
                if let Some(archive) = archive {
                    registry.baked_hash = Some(archive.source_geometry_blake3);
                    registry.loaded_mesh = Some(Arc::new(NavMesh3D::from_archive(archive)));
                }
                let status = if live_hash.is_some() && live_hash != registry.baked_hash { NavMeshAssetStatus3D::StaleGeometry } else { NavMeshAssetStatus3D::Ready };
                if mesh_loaded || registry.status == NavMeshAssetStatus3D::StaleGeometry && status == NavMeshAssetStatus3D::Ready {
                    registry.bump_revision();
                }
                registry.status = status;
                registry.invalid = None;
                registry.diagnostic = None;
                registry.active_guid = Some(source.guid);
                registry.active_path = source.path;
                registry.clear_faults();
                if binding.asset_guid.is_none() || binding.asset_guid.is_some_and(|guid| guid.is_zero()) {
                    // Asset identity backfill is load-time state. The path hint is updated on explicit save.
                    if let Some(mut surface) = world.get_mut::<NavMeshSurface3D>(entity) { surface.asset_guid = Some(source.guid); }
                }
            }
            Ok(None) => registry.unassign(),
            Err(error) => {
                if registry.loaded_mesh.take().is_some() { registry.bump_revision(); }
                if registry.invalid.is_none() || !matches!(error, NavMeshAssetError::CorruptNavMesh(_) | NavMeshAssetError::UnsupportedVersion(_)) || registry.invalid.as_ref() != Some(&error) {
                    registry.binary = None;
                    registry.invalid = None;
                }
                registry.baked_hash = None;
                let (status, kind) = match error {
                    NavMeshAssetError::MissingAsset(_) => (NavMeshAssetStatus3D::MissingAsset, NavMeshWarnKind::MissingAsset),
                    NavMeshAssetError::CorruptNavMesh(_) => (NavMeshAssetStatus3D::CorruptNavMesh, NavMeshWarnKind::CorruptNavMesh),
                    NavMeshAssetError::UnsupportedVersion(_) => (NavMeshAssetStatus3D::UnsupportedVersion, NavMeshWarnKind::UnsupportedVersion),
                };
                registry.status = status;
                registry.active_guid = binding.asset_guid;
                registry.active_path = binding.asset_path;
                let message = error.to_string();
                registry.warn_once(NavMeshWarnKey { kind, guid: registry.active_guid, path: registry.active_path.clone() }, &message);
                registry.diagnostic = Some(message);
            }
        }
    } else { registry.unassign(); }
    if multiple {
        registry.warn_once(NavMeshWarnKey { kind: NavMeshWarnKind::MultipleActiveSurfaces, guid: None, path: String::new() }, "MultipleActiveSurfaces: using the first active navigation surface");
    } else {
        registry.warned_keys.retain(|key| key.kind != NavMeshWarnKind::MultipleActiveSurfaces);
    }
    let changed = registry.links.refresh(world, registry.loaded_mesh.as_ref(), registry.active_surface);
    if changed && registry.revision == previous_revision { registry.bump_revision(); }
    world.insert_resource(registry);
}

/// Refresh editor diagnostics after hierarchy propagation. The renderer's CPU mesh
/// lookup supplies the same geometry and digests used by the bake entry point.
pub fn refresh_navmesh_editor_3d<'a>(world: &mut World, project: &Path, cooked: impl Fn(u32) -> Option<&'a PickMeshData>) {
    let hash = active_surface(world).0.filter(|(_, surface)| surface.asset_guid.is_some() || !surface.asset_path.is_empty())
        .map(|(_, surface)| geometry::collect(world, surface.settings, cooked, false).source_geometry_blake3);
    update_registry(world, Some(&NavMeshLookup3D::Project(project.into())), hash, false);
}

/// Resolve authored references before save without changing missing or invalid bindings.
pub fn refresh_navmesh_scene_references_3d(scene: &mut crate::SceneAsset, index: &NavMeshAssetIndex) {
    for surface in scene.entities.iter_mut().filter_map(|row| row.navmesh_surface_3d.as_mut()) {
        if let Ok(Some(source)) = index.resolve(surface.asset_guid, &surface.asset_path) {
            if source.decode().is_ok() {
                surface.asset_guid = Some(source.guid);
                surface.asset_path = source.path;
            }
        }
    }
}

pub(crate) fn refresh_play_navmesh(world: &mut World) {
    if !super::agent::is_navigation_play(world) { return; }
    let lookup = world.get_resource::<NavMeshLookup3D>().cloned();
    let live_hash = world.get_resource::<NavMeshEditBackup>().and_then(|backup| backup.registry.as_ref()?.live_hash);
    if let Some(lookup) = lookup.as_ref() {
        update_registry(world, Some(lookup), live_hash, false);
    } else if let Some(mut registry) = world.remove_resource::<NavMeshRegistry3D>() {
        if registry.links.refresh(world, registry.loaded_mesh.as_ref(), registry.active_surface) { registry.bump_revision(); }
        world.insert_resource(registry);
    }
    let published = world.get_resource::<NavMeshRegistry3D>().map(PublishedNavigation3D::from).unwrap_or_default();
    world.insert_resource(published);
    super::obstacles::sync_carve_mesh(world, 0.0);
}

/// Repair the cached surface entity handle when the editor restores its authored world.
pub fn rebind_navmesh_editor_surface_3d(world: &mut World) {
    if !world.contains_resource::<NavMeshRegistry3D>() { return; }
    let active = active_surface(world).0.map(|(entity, _)| entity);
    let mut registry = world.remove_resource::<NavMeshRegistry3D>().expect("navigation registry");
    registry.active_surface = active;
    if registry.links.refresh(world, registry.loaded_mesh.as_ref(), registry.active_surface) { registry.bump_revision(); }
    world.insert_resource(registry);
}

#[derive(Resource)]
pub(super) struct NavMeshEditBackup {
    registry: Option<NavMeshRegistry3D>,
    lookup: Option<NavMeshLookup3D>,
}

pub(crate) fn begin_navigation_play(world: &mut World, project: &Path, editor: bool) {
    if editor {
        world.insert_resource(NavMeshEditBackup {
            registry: world.get_resource::<NavMeshRegistry3D>().cloned(),
            lookup: world.get_resource::<NavMeshLookup3D>().cloned(),
        });
    }
    if !matches!(world.get_resource::<NavMeshLookup3D>(), Some(NavMeshLookup3D::Mounted(_))) && !project.as_os_str().is_empty() {
        world.insert_resource(NavMeshLookup3D::Project(project.into()));
    }
    super::agent::begin_nav_agents(world);
    super::obstacles::refresh_authored_obstacles(world);
    refresh_play_navmesh(world);
}

pub(crate) fn end_navigation_play(world: &mut World) {
    super::agent::end_nav_agents(world);
    world.remove_resource::<PublishedNavigation3D>();
    if let Some(backup) = world.remove_resource::<NavMeshEditBackup>() {
        if let Some(lookup) = backup.lookup { world.insert_resource(lookup); } else { world.remove_resource::<NavMeshLookup3D>(); }
        if let Some(mut backup) = backup.registry {
            if let Some(play) = world.get_resource::<NavMeshRegistry3D>() {
                backup.revision = backup.revision.max(play.revision);
                let mesh_restored = match (&backup.loaded_mesh, &play.loaded_mesh) {
                    (Some(edit), Some(play)) => !Arc::ptr_eq(edit, play),
                    (edit, play) => edit.is_some() != play.is_some(),
                };
                if mesh_restored || backup.links.edges.as_ref() != play.links.edges.as_ref() || backup.links.surface != play.links.surface { backup.bump_revision(); }
            }
            world.insert_resource(backup);
        } else { world.remove_resource::<NavMeshRegistry3D>(); }
    } else { super::obstacles::clear_authored_obstacles(world); }
    super::obstacles::drop_carver_state(world);
}

pub(crate) fn refresh_scene_navmesh_for_save(path: &Path, scene: &mut std::borrow::Cow<'_, crate::SceneAsset>) {
    if !scene.entities.iter().any(|row| row.navmesh_surface_3d.as_ref().is_some_and(|surface| surface.asset_guid.is_some() || !surface.asset_path.is_empty())) { return; }
    let Some(root) = crate::render_texture_binding::project_root(path) else { return; };
    let Ok(index) = NavMeshAssetIndex::scan(root) else { return; };
    refresh_navmesh_scene_references_3d(scene.to_mut(), &index);
}
