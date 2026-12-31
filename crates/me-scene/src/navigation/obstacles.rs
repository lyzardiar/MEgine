use std::{collections::BTreeMap, sync::Arc};

use bevy_ecs::prelude::Resource;
use me_app::Time;
use me_base::Vec3;
use me_ecs::{Entity, World};
use me_nav::{NavCarveObstacle3D, NavCarveSettings3D, NavCarveShape3D, NavMeshCarver3D};

use crate::{NavMeshObstacle3D, NavObstacleShape3D};

use super::{NavMesh3D, NavMeshRegistry3D, NavObstacle3D, registry::{PublishedNavigation3D, publish_navigation}};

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

#[derive(Resource)]
pub(super) struct NavMeshCarverState {
    base: Arc<NavMesh3D>,
    carver: NavMeshCarver3D,
}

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

pub(super) fn sync_carve_mesh(world: &mut World, dt_secs: f32) {
    let Some(base) = world.get_resource::<NavMeshRegistry3D>().and_then(|r| r.loaded_mesh.clone()) else {
        drop_carver_state(world);
        clear_carved_snapshot(world);
        return;
    };
    let (has_carve, carve_list) = {
        let Some(registry) = world.get_resource::<NavMeshRegistry3D>() else { return; };
        (registry.obstacles.has_carve(), registry.obstacles.carve_list())
    };
    if !has_carve && !world.contains_resource::<NavMeshCarverState>() {
        return;
    }
    let needs_reset = world.get_resource::<NavMeshCarverState>().is_none_or(|state| !Arc::ptr_eq(&state.base, &base));
    if needs_reset {
        if !has_carve {
            drop_carver_state(world);
            clear_carved_snapshot(world);
            return;
        }
        let carver = NavMeshCarver3D::with_runtime_mesh((*base).clone(), NavCarveSettings3D::default());
        world.insert_resource(NavMeshCarverState { base: base.clone(), carver });
    }
    let (changed, next_mesh) = {
        let mut state = world.resource_mut::<NavMeshCarverState>();
        let updated = state.carver.update(&carve_list, dt_secs);
        let mesh = if !updated {
            None
        } else if state.carver.active_count() == 0 {
            Some(None)
        } else {
            Some(Some(Arc::new(state.carver.mesh().clone())))
        };
        (updated, mesh)
    };
    if !has_carve {
        drop_carver_state(world);
    }
    if changed {
        let carved = next_mesh.flatten();
        let mut registry = world.resource_mut::<NavMeshRegistry3D>();
        registry.obstacles.snapshot.revision = registry.obstacles.snapshot.revision.checked_add(1).expect("navigation obstacle revision exhausted");
        registry.obstacles.snapshot.carved_mesh = carved;
        if world.contains_resource::<PublishedNavigation3D>() { publish_navigation(world); }
    }
}

pub(super) fn update_carver_polygon_area(world: &mut World, previous: &Arc<NavMesh3D>, base: Arc<NavMesh3D>, poly: u32, area: u8) {
    let Some(mut state) = world.get_resource_mut::<NavMeshCarverState>() else { return; };
    if !Arc::ptr_eq(&state.base, previous) { return; }
    state.base = base;
    state.carver.set_base_polygon_area(poly, area);
    let carved = (state.carver.active_count() > 0).then(|| Arc::new(state.carver.mesh().clone()));
    world.resource_mut::<NavMeshRegistry3D>().obstacles.snapshot.carved_mesh = carved;
}

pub(super) fn drop_carver_state(world: &mut World) {
    world.remove_resource::<NavMeshCarverState>();
}

fn clear_carved_snapshot(world: &mut World) {
    let Some(mut registry) = world.get_resource_mut::<NavMeshRegistry3D>() else { return; };
    if registry.obstacles.snapshot.carved_mesh.take().is_none() { return; }
    registry.obstacles.snapshot.revision = registry.obstacles.snapshot.revision.checked_add(1).expect("navigation obstacle revision exhausted");
    if world.contains_resource::<PublishedNavigation3D>() { publish_navigation(world); }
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
            let yaw_radians = if sx > 1e-6 {
                (-matrix.x_axis.z).atan2(matrix.x_axis.x)
            } else {
                matrix.z_axis.x.atan2(matrix.z_axis.z)
            };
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
    let obstacles = &mut registry.obstacles;
    if !change(obstacles) { return false; }
    obstacles.snapshot.revision = obstacles.snapshot.revision.checked_add(1).expect("navigation obstacle revision exhausted");
    obstacles.snapshot.bounds = obstacles.manual.values().chain(obstacles.authored.values()).copied().collect();
    let snapshot = obstacles.snapshot.clone();
    if let Some(mut published) = world.get_resource_mut::<PublishedNavigation3D>() { published.obstacles = snapshot; }
    true
}
