use super::{
    NavAreaFilter3D, NavLinkEdge3D, NavMesh3D, NavMeshLinkDiagnostic3D, NavMeshSurface3D,
    NavPathResult3D, NavPathStatus3D, NavProjection3D, NavQueryOptions3D, geometry,
    links::{LINK_POSITION_EPSILON, LinkRegistry},
};
use super::obstacles::RuntimeObstacles;
use bevy_ecs::prelude::Resource;
use me_asset::navmesh::NavMeshAssetError;
use me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID;
use me_base::{AssetGuid, Vec3};
use me_ecs::{Entity, World};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

mod areas;
mod publish;
mod slots;
pub use areas::{navmesh_areas_dirty_3d, publish_navmesh_areas_3d, revert_navmesh_areas_3d};
pub use publish::{
    begin_navigation_play, end_navigation_play, rebind_navmesh_editor_surface_3d,
    refresh_navmesh_editor_3d, refresh_navmesh_scene_references_3d, set_navmesh_runtime_vfs,
};
pub(crate) use publish::{PublishedNavigation3D, published_navigation, refresh_play_navmesh, refresh_scene_navmesh_for_save};
pub(super) use publish::{active_surfaces, publish_navigation, update_registry_slot};
pub use slots::NavMeshSlot3D;
pub(crate) use slots::PublishedNavSlot3D;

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

#[derive(Clone, Resource)]
pub(crate) enum NavMeshLookup3D {
    Project(PathBuf),
    Mounted(Arc<me_platform::Vfs>),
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
    area_edit: Option<areas::AreaEdit>,
    invalid: Option<NavMeshAssetError>,
    pub(super) links: LinkRegistry,
    pub(super) obstacles: RuntimeObstacles,
    /// Per-`agent_type_id` slots. Slot `0` mirrors the top-level fields above for
    /// backward compatibility with existing single-surface callers.
    pub slots: BTreeMap<u32, NavMeshSlot3D>,
}

pub type NavMeshRuntime3D = NavMeshRegistry3D;

impl NavMeshRegistry3D {
    pub fn find_path(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D) -> NavPathResult3D {
        self.find_path_filtered(start, goal, options, &NavAreaFilter3D::DEFAULT)
    }

    pub fn find_path_filtered(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D, filter: &NavAreaFilter3D) -> NavPathResult3D {
        self.obstacles
            .effective_mesh(self.loaded_mesh.as_ref())
            .map_or_else(unavailable_path, |mesh| {
                mesh.find_path_with_obstacles_filtered(start, goal, options, &self.effective_edges(), &self.obstacles.snapshot.bounds, filter)
            })
    }

    pub fn find_path_for_agent_type(&self, agent_type_id: u32, start: Vec3, goal: Vec3, options: NavQueryOptions3D) -> NavPathResult3D {
        self.find_path_filtered_for_agent_type(agent_type_id, start, goal, options, &NavAreaFilter3D::DEFAULT)
    }

    pub fn find_path_filtered_for_agent_type(
        &self,
        agent_type_id: u32,
        start: Vec3,
        goal: Vec3,
        options: NavQueryOptions3D,
        filter: &NavAreaFilter3D,
    ) -> NavPathResult3D {
        if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID {
            return self.find_path_filtered(start, goal, options, filter);
        }
        self.slots
            .get(&agent_type_id)
            .map_or_else(unavailable_path, |slot| slot.find_path_filtered(start, goal, options, filter))
    }

    pub fn project_point_filtered(&self, point: Vec3, extents: [f32; 3], filter: &NavAreaFilter3D) -> Option<NavProjection3D> {
        self.effective_mesh()?.project_point_filtered(point, extents, filter)
    }

    pub fn effective_mesh(&self) -> Option<&NavMesh3D> {
        self.obstacles.effective_mesh(self.loaded_mesh.as_ref()).map(Arc::as_ref)
    }

    pub fn effective_mesh_for(&self, agent_type_id: u32) -> Option<&NavMesh3D> {
        if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID { self.effective_mesh() } else { self.slots.get(&agent_type_id)?.effective_mesh() }
    }

    pub fn slot(&self, agent_type_id: u32) -> Option<&NavMeshSlot3D> { self.slots.get(&agent_type_id) }

    pub fn slot_status(&self, agent_type_id: u32) -> NavMeshAssetStatus3D {
        if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID {
            self.status
        } else {
            self.slots.get(&agent_type_id).map_or(NavMeshAssetStatus3D::Unassigned, |slot| slot.status)
        }
    }

    pub fn slot_diagnostic(&self, agent_type_id: u32) -> Option<&str> {
        if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID { self.diagnostic.as_deref() } else { self.slots.get(&agent_type_id)?.diagnostic.as_deref() }
    }

    pub fn slot_warned_keys(&self, agent_type_id: u32) -> Option<&HashSet<NavMeshWarnKey>> {
        if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID { Some(&self.warned_keys) } else { self.slots.get(&agent_type_id).map(|slot| &slot.warned_keys) }
    }

    pub fn slot_active_surface(&self, agent_type_id: u32) -> Option<Entity> {
        if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID { self.active_surface } else { self.slots.get(&agent_type_id)?.active_surface }
    }

    pub fn slot_revision(&self, agent_type_id: u32) -> u64 {
        if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID { self.revision } else { self.slots.get(&agent_type_id).map_or(0, |slot| slot.revision) }
    }

    pub fn has_multiple_surfaces(&self, agent_type_id: u32) -> bool {
        self.slot_warned_keys(agent_type_id)
            .is_some_and(|keys| keys.iter().any(|k| k.kind == NavMeshWarnKind::MultipleActiveSurfaces))
    }

    fn effective_edges(&self) -> Arc<[NavLinkEdge3D]> {
        let Some(mesh) = &self.obstacles.snapshot.carved_mesh else { return self.links.edges.clone(); };
        let project = |point| mesh.project_point(point, [LINK_POSITION_EPSILON; 3]);
        self.links.edges.iter().filter_map(|edge| {
            let entry = project(edge.entry.position)?;
            let exit = project(edge.exit.position)?;
            Some(NavLinkEdge3D { entry, exit, ..*edge })
        }).collect()
    }

    fn take_primary_slot(&mut self) -> NavMeshSlot3D {
        NavMeshSlot3D {
            status: std::mem::take(&mut self.status),
            active_surface: self.active_surface.take(),
            active_guid: self.active_guid.take(),
            active_path: std::mem::take(&mut self.active_path),
            loaded_mesh: self.loaded_mesh.take(),
            revision: self.revision,
            diagnostic: self.diagnostic.take(),
            warned_keys: std::mem::take(&mut self.warned_keys),
            baked_hash: self.baked_hash.take(),
            live_hash: self.live_hash.take(),
            binary: self.binary.take(),
            area_edit: self.area_edit.take(),
            invalid: self.invalid.take(),
            links: std::mem::take(&mut self.links),
            obstacles: std::mem::take(&mut self.obstacles),
        }
    }

    fn apply_primary_slot(&mut self, slot: NavMeshSlot3D) {
        self.status = slot.status;
        self.active_surface = slot.active_surface;
        self.active_guid = slot.active_guid;
        self.active_path = slot.active_path;
        self.loaded_mesh = slot.loaded_mesh;
        self.revision = slot.revision;
        self.diagnostic = slot.diagnostic;
        self.warned_keys = slot.warned_keys;
        self.baked_hash = slot.baked_hash;
        self.live_hash = slot.live_hash;
        self.binary = slot.binary;
        self.area_edit = slot.area_edit;
        self.invalid = slot.invalid;
        self.links = slot.links;
        self.obstacles = slot.obstacles;
    }

    pub(super) fn bump_revision(&mut self) {
        self.revision = self.revision.checked_add(1).expect("navigation revision exhausted");
    }

    pub(super) fn sync_primary_mirror(&mut self) {
        let primary = NavMeshSlot3D {
            status: self.status,
            active_surface: self.active_surface,
            active_guid: self.active_guid,
            active_path: self.active_path.clone(),
            loaded_mesh: self.loaded_mesh.clone(),
            revision: self.revision,
            diagnostic: self.diagnostic.clone(),
            warned_keys: self.warned_keys.clone(),
            baked_hash: self.baked_hash,
            live_hash: self.live_hash,
            binary: self.binary.clone(),
            area_edit: self.area_edit.clone(),
            invalid: self.invalid.clone(),
            links: self.links.clone(),
            obstacles: self.obstacles.clone(),
        };
        if primary.is_empty() {
            self.slots.remove(&DEFAULT_NAV_AGENT_TYPE_ID);
        } else {
            self.slots.insert(DEFAULT_NAV_AGENT_TYPE_ID, primary);
        }
    }
}

pub fn unavailable_path() -> NavPathResult3D {
    NavPathResult3D {
        status: NavPathStatus3D::NavMeshUnavailable,
        waypoints: Vec::new(),
        start_poly: None,
        end_poly: None,
        link_spans: Vec::new(),
    }
}

/// Assigns an area to a polygon in the loaded base mesh, including its carved fragments.
/// The assignment lasts until this loaded mesh is replaced and does not modify its asset.
pub fn set_navmesh_polygon_area_3d(world: &mut World, base_poly: u32, area: u8) -> bool {
    let has_carver = world.contains_resource::<super::obstacles::NavMeshCarverStates>();
    let Some(mut registry) = world.get_resource_mut::<NavMeshRegistry3D>() else { return false; };
    let Some(old_area) = registry.loaded_mesh.as_ref().and_then(|mesh| mesh.polygon_area(base_poly)) else { return false; };
    if old_area == area { return true; }
    if usize::from(area) >= super::NAV_AREA_COUNT_3D { return false; }
    if let Some(mirror) = registry.slots.get_mut(&DEFAULT_NAV_AGENT_TYPE_ID) {
        mirror.loaded_mesh = None;
    }
    let mesh = registry.loaded_mesh.as_mut().expect("checked loaded_mesh");
    let previous = has_carver.then(|| mesh.clone());
    Arc::make_mut(mesh).set_polygon_area(base_poly, area);
    let update = previous.map(|previous| (previous, mesh.clone()));
    if let Some(edit) = &mut registry.area_edit { edit.record(base_poly, old_area, area); }
    registry.bump_revision();
    registry.sync_primary_mirror();
    if let Some((previous, mesh)) = update {
        super::obstacles::update_carver_polygon_area(world, &previous, mesh, base_poly, area);
    }
    if world.contains_resource::<PublishedNavigation3D>() { publish_navigation(world); }
    true
}
