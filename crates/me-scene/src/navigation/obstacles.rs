use std::{collections::BTreeMap, sync::Arc};

use me_base::Vec3;
use me_ecs::{Entity, World};

use crate::NavMeshObstacle3D;

use super::{NavMesh3D, NavMeshRegistry3D, NavObstacle3D, registry::PublishedNavigation3D};

#[derive(Clone, Default)]
pub(super) struct ObstacleSnapshot {
    pub revision: u64,
    pub bounds: Arc<[NavObstacle3D]>,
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
    pub snapshot: ObstacleSnapshot,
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

pub(super) fn refresh_authored_obstacles(world: &mut World) {
    if !super::agent::is_navigation_play(world) { return; }
    let mut query = world.query::<(Entity, &NavMeshObstacle3D)>();
    let authored: BTreeMap<_, _> = query.iter(world)
        .filter_map(|(entity, obstacle)| world_bounds(world, entity, *obstacle).map(|bounds| (entity.to_bits(), bounds))).collect();
    if !authored.is_empty() { world.init_resource::<NavMeshRegistry3D>(); }
    update(world, |obstacles| {
        if obstacles.authored == authored { return false; }
        obstacles.authored = authored;
        true
    });
}

pub(super) fn clear_authored_obstacles(world: &mut World) {
    update(world, |obstacles| {
        if obstacles.authored.is_empty() { return false; }
        obstacles.authored.clear();
        true
    });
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
