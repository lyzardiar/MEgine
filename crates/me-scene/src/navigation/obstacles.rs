use std::{collections::BTreeMap, sync::Arc};

use me_base::Vec3;
use me_ecs::World;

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
    items: BTreeMap<u64, NavObstacle3D>,
    pub snapshot: ObstacleSnapshot,
}

/// Registers or moves a world-space navigation obstacle using a caller-owned ID.
/// Returns true when valid bounds changed the current overlay.
pub fn set_nav_obstacle_3d(world: &mut World, id: u64, obstacle: NavObstacle3D) -> bool {
    if !obstacle.is_valid() { return false; }
    world.init_resource::<NavMeshRegistry3D>();
    update(world, |items| items.insert(id, obstacle) != Some(obstacle))
}

/// Removes the obstacle with this ID. Returns true if it existed.
pub fn remove_nav_obstacle_3d(world: &mut World, id: u64) -> bool {
    update(world, |items| items.remove(&id).is_some())
}

fn update(world: &mut World, change: impl FnOnce(&mut BTreeMap<u64, NavObstacle3D>) -> bool) -> bool {
    let Some(mut registry) = world.get_resource_mut::<NavMeshRegistry3D>() else { return false; };
    let obstacles = &mut registry.obstacles;
    if !change(&mut obstacles.items) { return false; }
    obstacles.snapshot.revision = obstacles.snapshot.revision.checked_add(1).expect("navigation obstacle revision exhausted");
    obstacles.snapshot.bounds = obstacles.items.values().copied().collect();
    let snapshot = obstacles.snapshot.clone();
    if let Some(mut published) = world.get_resource_mut::<PublishedNavigation3D>() { published.obstacles = snapshot; }
    true
}
