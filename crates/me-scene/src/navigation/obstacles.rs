use std::{collections::BTreeMap, sync::Arc};

use bevy_ecs::prelude::Resource;
use me_app::Time;
use me_base::Vec3;
use me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID;
use me_ecs::{Entity, World};
use me_nav::{NavCarveObstacle3D, NavCarveSettings3D, NavCarveShape3D, NavMeshCarver3D};

use crate::{NavMeshObstacle3D, NavObstacleShape3D};

use super::{
    NavMesh3D, NavMeshRegistry3D, NavObstacle3D,
    registry::{PublishedNavigation3D, publish_navigation},
};

#[derive(Clone, Default)]
pub(super) struct ObstacleSnapshot {
    pub revision: u64,
    pub bounds: Arc<[NavObstacle3D]>,
    pub carved_mesh: Option<Arc<NavMesh3D>>,
}

impl ObstacleSnapshot {
    pub fn clear(&self, mesh: &NavMesh3D, from: Vec3, to: Vec3) -> bool {
        self.bounds.iter().all(|obstacle| !obstacle.blocks_segment(from, to, mesh.baked().settings))
    }
}

#[derive(Clone, Default)]
pub(super) struct RuntimeObstacles {
    manual: BTreeMap<u64, NavObstacle3D>,
    authored: BTreeMap<u64, NavObstacle3D>,
    manual_carve: BTreeMap<u64, NavCarveObstacle3D>,
    authored_carve: BTreeMap<u64, NavCarveObstacle3D>,
    pub snapshot: ObstacleSnapshot,
}

impl RuntimeObstacles {
    pub(super) fn effective_mesh<'a>(&'a self, base: Option<&'a Arc<NavMesh3D>>) -> Option<&'a Arc<NavMesh3D>> {
        self.snapshot.carved_mesh.as_ref().or(base)
    }

    fn has_carve(&self) -> bool {
        !self.manual_carve.is_empty() || !self.authored_carve.is_empty()
    }

    fn carve_list(&self) -> Vec<NavCarveObstacle3D> {
        self.manual_carve.values().chain(self.authored_carve.values()).copied().collect()
    }
}

struct NavMeshCarverEntry {
    base: Arc<NavMesh3D>,
    carver: NavMeshCarver3D,
}

#[derive(Default, Resource)]
pub(super) struct NavMeshCarverStates(BTreeMap<u32, NavMeshCarverEntry>);

/// Registers or moves a world-space navigation obstacle using a caller-owned ID.
/// Returns true when valid bounds changed the current overlay.
pub fn set_nav_obstacle_3d(world: &mut World, id: u64, obstacle: NavObstacle3D) -> bool {
    if !obstacle.is_valid() { return false; }
    world.init_resource::<NavMeshRegistry3D>();
    update(world, |obstacles| obstacles.manual.insert(id, obstacle) != Some(obstacle))
}

/// Removes the obstacle with this ID. Returns true if it existed.
pub fn remove_nav_obstacle_3d(world: &mut World, id: u64) -> bool {
    update(world, |obstacles| obstacles.manual.remove(&id).is_some())
}

/// Registers or moves a world-space carving obstacle using a caller-owned ID.
pub fn set_nav_carve_obstacle_3d(world: &mut World, id: u64, shape: NavCarveShape3D) -> bool {
    if !shape.is_valid() { return false; }
    world.init_resource::<NavMeshRegistry3D>();
    let entry = NavCarveObstacle3D { id, carve: true, shape };
    let changed = world.get_resource_mut::<NavMeshRegistry3D>()
        .is_some_and(|mut registry| registry.obstacles.manual_carve.insert(id, entry) != Some(entry));
    if changed { sync_carve_mesh(world, 0.0); }
    changed
}

/// Removes the carving obstacle with this ID. Returns true if it existed.
pub fn remove_nav_carve_obstacle_3d(world: &mut World, id: u64) -> bool {
    let removed = world.get_resource_mut::<NavMeshRegistry3D>()
        .is_some_and(|mut registry| registry.obstacles.manual_carve.remove(&id).is_some());
    if removed { sync_carve_mesh(world, 0.0); }
    removed
}

pub(super) fn refresh_authored_obstacles(world: &mut World) {
    if !super::agent::is_navigation_play(world) { return; }
    let has_authored_component = crate::hierarchy::has_live_component::<NavMeshObstacle3D>(world);
    let has_tracked_obstacles = world.get_resource::<NavMeshRegistry3D>().is_some_and(|reg| {
        !reg.obstacles.authored.is_empty()
            || !reg.obstacles.authored_carve.is_empty()
            || !reg.obstacles.manual.is_empty()
            || !reg.obstacles.manual_carve.is_empty()
    });
    if !has_authored_component && !has_tracked_obstacles && !world.contains_resource::<NavMeshCarverStates>() {
        return;
    }
    let dt = world.get_resource::<Time>().map_or(1.0 / 60.0, |time| time.fixed_dt);
    let mut query = world.query::<(Entity, &NavMeshObstacle3D)>();
    let mut authored = BTreeMap::new();
    let mut authored_carve = BTreeMap::new();
    for (entity, obstacle) in query.iter(world) {
        let obstacle = *obstacle;
        let id = entity.to_bits();
        if obstacle.carve {
            if let Some(shape) = world_carve_shape(world, entity, obstacle) {
                authored_carve.insert(id, NavCarveObstacle3D { id, carve: true, shape });
            }
        } else if let Some(bounds) = world_bounds(world, entity, obstacle) {
            authored.insert(id, bounds);
        }
    }
    if !authored.is_empty() || !authored_carve.is_empty() { world.init_resource::<NavMeshRegistry3D>(); }
    update(world, |obstacles| {
        let aabb_changed = obstacles.authored != authored;
        obstacles.authored = authored;
        obstacles.authored_carve = authored_carve;
        aabb_changed
    });
    sync_carve_mesh(world, dt);
}

fn loaded_bases(world: &World) -> Vec<(u32, Arc<NavMesh3D>)> {
    let Some(registry) = world.get_resource::<NavMeshRegistry3D>() else { return Vec::new(); };
    let mut bases = Vec::new();
    if let Some(mesh) = &registry.loaded_mesh {
        bases.push((DEFAULT_NAV_AGENT_TYPE_ID, mesh.clone()));
    }
    for (&id, slot) in &registry.slots {
        if id != DEFAULT_NAV_AGENT_TYPE_ID
            && let Some(mesh) = &slot.loaded_mesh
        {
            bases.push((id, mesh.clone()));
        }
    }
    bases
}

pub(super) fn sync_carve_mesh(world: &mut World, dt_secs: f32) {
    let bases = loaded_bases(world);
    if bases.is_empty() {
        drop_carver_state(world);
        clear_all_carved_snapshots(world);
        return;
    }
    let (has_carve, carve_list) = {
        let Some(registry) = world.get_resource::<NavMeshRegistry3D>() else { return; };
        (registry.obstacles.has_carve(), registry.obstacles.carve_list())
    };
    if !has_carve && !world.contains_resource::<NavMeshCarverStates>() {
        return;
    }
    let mut states = world.remove_resource::<NavMeshCarverStates>().unwrap_or_default();
    let live_ids: BTreeMap<u32, Arc<NavMesh3D>> = bases.into_iter().collect();
    states.0.retain(|id, _| live_ids.contains_key(id));
    let mut updates: Vec<(u32, Option<Arc<NavMesh3D>>)> = Vec::new();
    for (&agent_type_id, base) in &live_ids {
        let needs_reset = states.0.get(&agent_type_id).is_none_or(|state| !Arc::ptr_eq(&state.base, base));
        if needs_reset {
            if !has_carve {
                states.0.remove(&agent_type_id);
                updates.push((agent_type_id, None));
                continue;
            }
            let carver = NavMeshCarver3D::with_runtime_mesh((**base).clone(), NavCarveSettings3D::default());
            states.0.insert(agent_type_id, NavMeshCarverEntry { base: base.clone(), carver });
        }
        let state = states.0.get_mut(&agent_type_id).expect("carver entry present");
        if state.carver.update(&carve_list, dt_secs) {
            let carved = (state.carver.active_count() > 0).then(|| Arc::new(state.carver.mesh().clone()));
            updates.push((agent_type_id, carved));
        }
    }
    if has_carve && !states.0.is_empty() {
        world.insert_resource(states);
    }
    let mut any_changed = false;
    if let Some(mut registry) = world.get_resource_mut::<NavMeshRegistry3D>() {
        // Clear carved meshes for slots that are no longer loaded.
        if !live_ids.contains_key(&DEFAULT_NAV_AGENT_TYPE_ID) && registry.obstacles.snapshot.carved_mesh.take().is_some() {
            registry.obstacles.snapshot.revision = registry.obstacles.snapshot.revision.checked_add(1).expect("navigation obstacle revision exhausted");
            any_changed = true;
        }
        let secondary_ids: Vec<u32> = registry.slots.keys().copied().filter(|&id| id != DEFAULT_NAV_AGENT_TYPE_ID).collect();
        for id in secondary_ids {
            if !live_ids.contains_key(&id)
                && let Some(slot) = registry.slots.get_mut(&id)
                && slot.obstacles.snapshot.carved_mesh.take().is_some()
            {
                slot.obstacles.snapshot.revision = slot.obstacles.snapshot.revision.checked_add(1).expect("navigation obstacle revision exhausted");
                any_changed = true;
            }
        }
        for (agent_type_id, carved) in updates {
            let snap = if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID {
                &mut registry.obstacles.snapshot
            } else if let Some(slot) = registry.slots.get_mut(&agent_type_id) {
                &mut slot.obstacles.snapshot
            } else {
                continue;
            };
            if snap.carved_mesh.is_none() && carved.is_none() {
                continue;
            }
            snap.revision = snap.revision.checked_add(1).expect("navigation obstacle revision exhausted");
            snap.carved_mesh = carved;
            any_changed = true;
        }
        if any_changed {
            registry.sync_primary_mirror();
        }
    }
    if any_changed && world.contains_resource::<PublishedNavigation3D>() {
        publish_navigation(world);
    }
}

pub(super) fn update_carver_polygon_area(world: &mut World, previous: &Arc<NavMesh3D>, base: Arc<NavMesh3D>, poly: u32, area: u8) {
    let Some(mut states) = world.get_resource_mut::<NavMeshCarverStates>() else { return; };
    let Some(state) = states.0.get_mut(&DEFAULT_NAV_AGENT_TYPE_ID) else { return; };
    if !Arc::ptr_eq(&state.base, previous) { return; }
    state.base = base;
    state.carver.set_base_polygon_area(poly, area);
    let carved = (state.carver.active_count() > 0).then(|| Arc::new(state.carver.mesh().clone()));
    let mut registry = world.resource_mut::<NavMeshRegistry3D>();
    registry.obstacles.snapshot.carved_mesh = carved;
    registry.sync_primary_mirror();
}

pub(super) fn drop_carver_state(world: &mut World) {
    world.remove_resource::<NavMeshCarverStates>();
}

fn clear_all_carved_snapshots(world: &mut World) {
    let Some(mut registry) = world.get_resource_mut::<NavMeshRegistry3D>() else { return; };
    let mut changed = false;
    if registry.obstacles.snapshot.carved_mesh.take().is_some() {
        registry.obstacles.snapshot.revision = registry.obstacles.snapshot.revision.checked_add(1).expect("navigation obstacle revision exhausted");
        changed = true;
    }
    for (&id, slot) in registry.slots.iter_mut() {
        if id != DEFAULT_NAV_AGENT_TYPE_ID && slot.obstacles.snapshot.carved_mesh.take().is_some() {
            slot.obstacles.snapshot.revision = slot.obstacles.snapshot.revision.checked_add(1).expect("navigation obstacle revision exhausted");
            changed = true;
        }
    }
    if changed {
        registry.sync_primary_mirror();
        if world.contains_resource::<PublishedNavigation3D>() { publish_navigation(world); }
    }
}

pub(super) fn clear_authored_obstacles(world: &mut World) {
    update(world, |obstacles| {
        if obstacles.authored.is_empty() && obstacles.authored_carve.is_empty() { return false; }
        let had_aabb = !obstacles.authored.is_empty();
        obstacles.authored.clear();
        obstacles.authored_carve.clear();
        had_aabb
    });
    sync_carve_mesh(world, 0.0);
}

fn world_bounds(world: &World, entity: Entity, obstacle: NavMeshObstacle3D) -> Option<NavObstacle3D> {
    if !obstacle.enabled || !obstacle.is_valid() { return None; }
    let (affine, active) = super::links::live_hierarchy_pose(world, entity);
    let affine = affine.filter(|_| active)?;
    let determinant = affine.matrix3.determinant();
    if !determinant.is_finite() || determinant == 0.0 { return None; }
    let half = Vec3::from_array(obstacle.size) * 0.5;
    let matrix = affine.matrix3;
    let extent = Vec3::from(matrix.x_axis.abs() * half.x + matrix.y_axis.abs() * half.y + matrix.z_axis.abs() * half.z);
    let center = affine.transform_point3(Vec3::from_array(obstacle.center));
    let bounds = NavObstacle3D { min: center - extent, max: center + extent };
    bounds.is_valid().then_some(bounds)
}

fn world_carve_shape(world: &World, entity: Entity, obstacle: NavMeshObstacle3D) -> Option<NavCarveShape3D> {
    if !obstacle.enabled || !obstacle.is_valid() { return None; }
    let (affine, active) = super::links::live_hierarchy_pose(world, entity);
    let affine = affine.filter(|_| active)?;
    let determinant = affine.matrix3.determinant();
    if !determinant.is_finite() || determinant == 0.0 { return None; }
    let matrix = affine.matrix3;
    let sx = matrix.x_axis.length();
    let sy = matrix.y_axis.length();
    let sz = matrix.z_axis.length();
    let center = affine.transform_point3(Vec3::from_array(obstacle.center)).to_array();
    let shape = match obstacle.shape {
        NavObstacleShape3D::Box => {
            let yaw_radians = if sx > 1e-6 { (-matrix.x_axis.z).atan2(matrix.x_axis.x) } else { matrix.z_axis.x.atan2(matrix.z_axis.z) };
            NavCarveShape3D::Box {
                center,
                half_extents: [obstacle.size[0] * 0.5 * sx, obstacle.size[1] * 0.5 * sy, obstacle.size[2] * 0.5 * sz],
                yaw_radians,
            }
        }
        NavObstacleShape3D::Cylinder => NavCarveShape3D::Cylinder {
            center,
            radius: (obstacle.size[0] * sx).max(obstacle.size[2] * sz) * 0.5,
            half_height: obstacle.size[1] * 0.5 * sy,
            segments: 12,
        },
    };
    shape.is_valid().then_some(shape)
}

fn update(world: &mut World, change: impl FnOnce(&mut RuntimeObstacles) -> bool) -> bool {
    let Some(mut registry) = world.get_resource_mut::<NavMeshRegistry3D>() else { return false; };
    if !change(&mut registry.obstacles) { return false; }
    let max_rev = registry.slots.values()
        .map(|slot| slot.obstacles.snapshot.revision)
        .fold(registry.obstacles.snapshot.revision, u64::max);
    let next_rev = max_rev.checked_add(1).expect("navigation obstacle revision exhausted");
    registry.obstacles.snapshot.revision = next_rev;
    registry.obstacles.snapshot.bounds = registry.obstacles.manual.values().chain(registry.obstacles.authored.values()).copied().collect();
    let bounds = registry.obstacles.snapshot.bounds.clone();
    let primary_snap = registry.obstacles.snapshot.clone();
    for (&id, slot) in registry.slots.iter_mut() {
        if id == DEFAULT_NAV_AGENT_TYPE_ID { continue; }
        slot.obstacles.snapshot.revision = next_rev;
        slot.obstacles.snapshot.bounds = bounds.clone();
    }
    registry.sync_primary_mirror();
    if let Some(mut published) = world.get_resource_mut::<PublishedNavigation3D>() {
        let primary_carved = primary_snap.carved_mesh.clone();
        published.obstacles = primary_snap;
        for (&id, slot) in published.slots.iter_mut() {
            slot.obstacles.revision = next_rev;
            slot.obstacles.bounds = bounds.clone();
            if id == DEFAULT_NAV_AGENT_TYPE_ID {
                slot.obstacles.carved_mesh = primary_carved.clone();
            }
        }
    }
    true
}
