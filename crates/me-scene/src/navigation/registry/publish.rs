//! Publication, multi-slot refresh, and Play-session lifecycle for `NavMeshRegistry3D`.

use super::{
    NavMesh3D, NavMeshLinkDiagnostic3D, NavMeshLookup3D,
    NavMeshRegistry3D, NavMeshSurface3D, PublishedNavSlot3D, geometry, slots,
};
use crate::navigation::links::SurfaceIdentity;
use crate::navigation::obstacles::ObstacleSnapshot;
use crate::navigation::NavLinkEdge3D;
use bevy_ecs::{prelude::Resource, system::SystemState};
use me_asset::navmesh::NavMeshAssetIndex;
use me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID;
use me_ecs::{Entity, HierarchyOrder, Query, SceneHierarchy, World};
use me_platform::Vfs;
use me_render::gizmo::PickMeshData;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
    sync::Arc,
};

#[derive(Clone, Default, Resource)]
pub(crate) struct PublishedNavigation3D {
    pub mesh: Option<Arc<NavMesh3D>>,
    pub edges: Arc<[NavLinkEdge3D]>,
    pub diagnostics: Arc<HashMap<Entity, NavMeshLinkDiagnostic3D>>,
    pub(in crate::navigation) surface: Option<SurfaceIdentity>,
    pub revision: u64,
    pub(in crate::navigation) obstacles: ObstacleSnapshot,
    pub slots: BTreeMap<u32, PublishedNavSlot3D>,
}

impl PublishedNavigation3D {
    /// Returns the published navigation snapshot for the given `agent_type_id`.
    /// Never falls back to another agent type's mesh.
    pub fn for_agent_type(&self, agent_type_id: u32) -> Option<&PublishedNavSlot3D> {
        self.slots.get(&agent_type_id)
    }
}

impl From<&NavMeshRegistry3D> for PublishedNavigation3D {
    fn from(registry: &NavMeshRegistry3D) -> Self {
        let primary = PublishedNavSlot3D {
            mesh: registry.obstacles.effective_mesh(registry.loaded_mesh.as_ref()).cloned(),
            edges: registry.effective_edges(),
            diagnostics: registry.links.diagnostics.clone(),
            surface: registry.links.surface,
            revision: registry.revision,
            obstacles: registry.obstacles.snapshot.clone(),
        };
        let mut slots = BTreeMap::new();
        if primary.mesh.is_some() || registry.active_surface.is_some() || !primary.edges.is_empty() {
            slots.insert(DEFAULT_NAV_AGENT_TYPE_ID, primary.clone());
        }
        for (&agent_type_id, slot) in &registry.slots {
            if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID {
                continue;
            }
            if slot.loaded_mesh.is_some() || slot.active_surface.is_some() || !slot.links.edges.is_empty() {
                slots.insert(agent_type_id, PublishedNavSlot3D::from_slot(slot));
            }
        }
        Self {
            mesh: primary.mesh,
            edges: primary.edges,
            diagnostics: primary.diagnostics,
            surface: primary.surface,
            revision: primary.revision,
            obstacles: primary.obstacles,
            slots,
        }
    }
}

pub(in crate::navigation) fn publish_navigation(world: &mut World) {
    let published = world.get_resource::<NavMeshRegistry3D>().map(PublishedNavigation3D::from).unwrap_or_default();
    world.insert_resource(published);
}

pub(crate) fn published_navigation(world: &World) -> PublishedNavigation3D {
    world
        .get_resource::<PublishedNavigation3D>()
        .cloned()
        .or_else(|| world.get_resource::<NavMeshRegistry3D>().map(PublishedNavigation3D::from))
        .unwrap_or_default()
}

/// Sets the common Player input before starting scripts, including packaged memory mounts.
pub fn set_navmesh_runtime_vfs(world: &mut World, vfs: Arc<Vfs>) {
    world.insert_resource(NavMeshLookup3D::Mounted(vfs));
}

pub(in crate::navigation) fn active_surfaces(world: &mut World) -> BTreeMap<u32, (Option<(Entity, NavMeshSurface3D)>, bool)> {
    type Surfaces = Query<'static, 'static, (Entity, &'static NavMeshSurface3D, Option<&'static HierarchyOrder>)>;
    let mut state: SystemState<(Surfaces, SceneHierarchy)> = SystemState::new(world);
    let (query, hierarchy) = state.get(world).expect("navigation surface queries");
    let mut grouped: BTreeMap<u32, (Entity, NavMeshSurface3D, (u32, u64), bool)> = BTreeMap::new();
    for (entity, surface, order) in query.iter() {
        if !surface.enabled || !hierarchy.is_active(entity) {
            continue;
        }
        let key = (order.map_or(u32::MAX, |order| order.0), entity.to_bits());
        grouped
            .entry(surface.agent_type_id)
            .and_modify(|entry| {
                entry.3 = true;
                if key < entry.2 {
                    entry.0 = entity;
                    entry.1 = surface.clone();
                    entry.2 = key;
                }
            })
            .or_insert_with(|| (entity, surface.clone(), key, false));
    }
    grouped
        .into_iter()
        .map(|(agent_type_id, (entity, surface, _, multiple))| (agent_type_id, (Some((entity, surface)), multiple)))
        .collect()
}

#[allow(dead_code)]
pub(in crate::navigation) fn active_surface(world: &mut World) -> (Option<(Entity, NavMeshSurface3D)>, bool) {
    active_surfaces(world).remove(&DEFAULT_NAV_AGENT_TYPE_ID).unwrap_or((None, false))
}

#[allow(dead_code)]
pub(in crate::navigation) fn update_registry(
    world: &mut World,
    lookup: Option<&NavMeshLookup3D>,
    live_hash: Option<[u8; 32]>,
    force_revision: bool,
) {
    let mut hashes = BTreeMap::new();
    if let Some(hash) = live_hash {
        hashes.insert(DEFAULT_NAV_AGENT_TYPE_ID, hash);
    }
    update_registry_slots(world, lookup, &hashes, force_revision, None);
}

pub(in crate::navigation) fn update_registry_slot(
    world: &mut World,
    agent_type_id: u32,
    lookup: Option<&NavMeshLookup3D>,
    live_hash: Option<[u8; 32]>,
    force_revision: bool,
) {
    let mut hashes = BTreeMap::new();
    if let Some(hash) = live_hash {
        hashes.insert(agent_type_id, hash);
    }
    update_registry_slots(world, lookup, &hashes, force_revision, Some(agent_type_id));
}

fn update_registry_slots(
    world: &mut World,
    lookup: Option<&NavMeshLookup3D>,
    live_hashes: &BTreeMap<u32, [u8; 32]>,
    force_revision: bool,
    only_agent_type: Option<u32>,
) {
    let mut active_map = active_surfaces(world);
    let mut registry = world.remove_resource::<NavMeshRegistry3D>().unwrap_or_default();
    let needs_index = active_map.iter().any(|(id, (active, _))| {
        only_agent_type.is_none_or(|target| target == *id)
            && active
                .as_ref()
                .is_some_and(|(_, s)| s.asset_guid.is_some_and(|g| !g.is_zero()) || !s.asset_path.is_empty())
    });
    if needs_index && lookup.is_none() {
        world.insert_resource(registry);
        return;
    }
    let index_result = if needs_index { slots::scan_lookup(lookup) } else { None };
    let mut ids: BTreeSet<u32> = BTreeSet::new();
    if let Some(target) = only_agent_type {
        ids.insert(target);
    } else {
        ids.insert(DEFAULT_NAV_AGENT_TYPE_ID);
        ids.extend(active_map.keys().copied());
        ids.extend(registry.slots.keys().copied());
    }
    let shared_bounds = registry.obstacles.snapshot.bounds.clone();
    let shared_bounds_rev = registry.obstacles.snapshot.revision;
    for agent_type_id in ids {
        let (active, multiple) = active_map.remove(&agent_type_id).unwrap_or((None, false));
        let live_hash = live_hashes.get(&agent_type_id).copied();
        if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID {
            let mut primary = registry.take_primary_slot();
            primary.refresh_from_surface(world, DEFAULT_NAV_AGENT_TYPE_ID, active, multiple, index_result.as_ref(), live_hash, force_revision);
            registry.apply_primary_slot(primary);
            registry.sync_primary_mirror();
        } else {
            let mut slot = registry.slots.remove(&agent_type_id).unwrap_or_default();
            slot.obstacles.snapshot.bounds = shared_bounds.clone();
            if slot.obstacles.snapshot.revision == 0 {
                slot.obstacles.snapshot.revision = shared_bounds_rev;
            }
            slot.refresh_from_surface(world, agent_type_id, active, multiple, index_result.as_ref(), live_hash, force_revision);
            if !slot.is_empty() {
                registry.slots.insert(agent_type_id, slot);
            }
        }
    }
    world.insert_resource(registry);
}

/// Refresh editor diagnostics after hierarchy propagation.
pub fn refresh_navmesh_editor_3d<'a>(world: &mut World, project: &Path, cooked: impl Fn(u32) -> Option<&'a PickMeshData>) {
    #[cfg(feature = "ron-format")]
    let project_nav = super::super::bake::load_project_nav_settings(project);
    let mut hashes = BTreeMap::new();
    for (agent_type_id, (active, _)) in active_surfaces(world) {
        if let Some((_, surface)) = active.filter(|(_, s)| s.asset_guid.is_some() || !s.asset_path.is_empty()) {
            #[cfg(feature = "ron-format")]
            let settings = project_nav
                .as_ref()
                .and_then(|cfg| cfg.agent_type(surface.agent_type_id))
                .map_or(surface.settings, |entry| entry.settings);
            #[cfg(not(feature = "ron-format"))]
            let settings = surface.settings;
            hashes.insert(agent_type_id, geometry::collect(world, settings, &cooked, false).source_geometry_blake3);
        }
    }
    update_registry_slots(world, Some(&NavMeshLookup3D::Project(project.into())), &hashes, false, None);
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
    if !crate::navigation::agent::is_navigation_play(world) {
        return;
    }
    let lookup = world.get_resource::<NavMeshLookup3D>().cloned();
    let hashes: BTreeMap<u32, [u8; 32]> = world
        .get_resource::<NavMeshEditBackup>()
        .and_then(|backup| backup.registry.as_ref())
        .map(|registry| {
            let mut map = BTreeMap::new();
            if let Some(hash) = registry.live_hash {
                map.insert(DEFAULT_NAV_AGENT_TYPE_ID, hash);
            }
            for (&id, slot) in &registry.slots {
                if id != DEFAULT_NAV_AGENT_TYPE_ID && let Some(hash) = slot.live_hash {
                    map.insert(id, hash);
                }
            }
            map
        })
        .unwrap_or_default();
    if let Some(lookup) = lookup.as_ref() {
        update_registry_slots(world, Some(lookup), &hashes, false, None);
    } else if let Some(mut registry) = world.remove_resource::<NavMeshRegistry3D>() {
        if registry.links.refresh(world, registry.loaded_mesh.as_ref(), registry.active_surface) {
            registry.bump_revision();
        }
        registry.sync_primary_mirror();
        for (&agent_type_id, slot) in registry.slots.iter_mut() {
            if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID { continue; }
            if slot.links.refresh(world, slot.loaded_mesh.as_ref(), slot.active_surface) {
                slot.bump_revision();
            }
        }
        world.insert_resource(registry);
    }
    publish_navigation(world);
    crate::navigation::obstacles::sync_carve_mesh(world, 0.0);
}

/// Repair the cached surface entity handle when the editor restores its authored world.
pub fn rebind_navmesh_editor_surface_3d(world: &mut World) {
    if !world.contains_resource::<NavMeshRegistry3D>() {
        return;
    }
    let active_map = active_surfaces(world);
    let mut registry = world.remove_resource::<NavMeshRegistry3D>().expect("navigation registry");
    registry.active_surface = active_map.get(&DEFAULT_NAV_AGENT_TYPE_ID).and_then(|(s, _)| s.as_ref().map(|(e, _)| *e));
    if registry.links.refresh(world, registry.loaded_mesh.as_ref(), registry.active_surface) {
        registry.bump_revision();
    }
    registry.sync_primary_mirror();
    for (&agent_type_id, slot) in registry.slots.iter_mut() {
        if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID { continue; }
        slot.active_surface = active_map.get(&agent_type_id).and_then(|(s, _)| s.as_ref().map(|(e, _)| *e));
        if slot.links.refresh(world, slot.loaded_mesh.as_ref(), slot.active_surface) {
            slot.bump_revision();
        }
    }
    world.insert_resource(registry);
}

#[derive(Resource)]
struct NavMeshEditBackup {
    registry: Option<NavMeshRegistry3D>,
    lookup: Option<NavMeshLookup3D>,
}

pub fn begin_navigation_play(world: &mut World, project: &Path, editor: bool) {
    if editor {
        world.insert_resource(NavMeshEditBackup {
            registry: world.get_resource::<NavMeshRegistry3D>().cloned(),
            lookup: world.get_resource::<NavMeshLookup3D>().cloned(),
        });
    }
    if !matches!(world.get_resource::<NavMeshLookup3D>(), Some(NavMeshLookup3D::Mounted(_)))
        && !project.as_os_str().is_empty()
    {
        world.insert_resource(NavMeshLookup3D::Project(project.into()));
    }
    crate::navigation::agent::begin_nav_agents(world);
    crate::navigation::obstacles::refresh_authored_obstacles(world);
    refresh_play_navmesh(world);
}

pub fn end_navigation_play(world: &mut World) {
    crate::navigation::agent::end_nav_agents(world);
    world.remove_resource::<PublishedNavigation3D>();
    if let Some(backup) = world.remove_resource::<NavMeshEditBackup>() {
        if let Some(lookup) = backup.lookup {
            world.insert_resource(lookup);
        } else {
            world.remove_resource::<NavMeshLookup3D>();
        }
        if let Some(mut backup) = backup.registry {
            if let Some(play) = world.get_resource::<NavMeshRegistry3D>() {
                backup.revision = backup.revision.max(play.revision);
                let mesh_restored = match (&backup.loaded_mesh, &play.loaded_mesh) {
                    (Some(edit), Some(play)) => !Arc::ptr_eq(edit, play),
                    (edit, play) => edit.is_some() != play.is_some(),
                };
                if mesh_restored
                    || backup.links.edges.as_ref() != play.links.edges.as_ref()
                    || backup.links.surface != play.links.surface
                {
                    backup.bump_revision();
                }
                for (&agent_type_id, slot) in backup.slots.iter_mut() {
                    if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID { continue; }
                    if let Some(play_slot) = play.slots.get(&agent_type_id) {
                        slot.revision = slot.revision.max(play_slot.revision);
                        let restored = match (&slot.loaded_mesh, &play_slot.loaded_mesh) {
                            (Some(edit), Some(play)) => !Arc::ptr_eq(edit, play),
                            (edit, play) => edit.is_some() != play.is_some(),
                        };
                        if restored
                            || slot.links.edges.as_ref() != play_slot.links.edges.as_ref()
                            || slot.links.surface != play_slot.links.surface
                        {
                            slot.bump_revision();
                        }
                    }
                }
            }
            backup.sync_primary_mirror();
            world.insert_resource(backup);
        } else {
            world.remove_resource::<NavMeshRegistry3D>();
        }
    } else {
        crate::navigation::obstacles::clear_authored_obstacles(world);
    }
    crate::navigation::obstacles::drop_carver_state(world);
}

pub(crate) fn refresh_scene_navmesh_for_save(path: &Path, scene: &mut std::borrow::Cow<'_, crate::SceneAsset>) {
    if !scene.entities.iter().any(|row| {
        row.navmesh_surface_3d
            .as_ref()
            .is_some_and(|surface| surface.asset_guid.is_some() || !surface.asset_path.is_empty())
    }) {
        return;
    }
    let Some(root) = crate::render_texture_binding::project_root(path) else {
        return;
    };
    let Ok(index) = NavMeshAssetIndex::scan(root) else {
        return;
    };
    refresh_navmesh_scene_references_3d(scene.to_mut(), &index);
}
