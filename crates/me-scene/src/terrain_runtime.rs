//! Runtime synchronization between `me_render::Terrain3D` and Rapier `ColliderGeometry3D::HeightField`.

use me_ecs::{Component, World};

/// Tracks the last `Terrain3D::revision` that was synchronized into `ColliderGeometry3D::HeightField`.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct TerrainColliderSync3D {
    pub synced_revision: u64,
}

/// Synchronizes active `Terrain3D` heightfields into `me_physics::ColliderGeometry3D::HeightField`.
///
/// Returns the number of entities whose collider geometry was updated or removed.
pub fn sync_terrain_colliders(world: &mut World) -> usize {
    #[cfg(feature = "physics-3d")]
    {
        use me_ecs::Entity;
        use me_physics::{Collider3D, ColliderGeometry3D};
        use me_render::Terrain3D;

        let mut updates: Vec<(Entity, u64, (u32, u32, Vec<f32>, [f32; 3]))> = Vec::new();
        let mut removals: Vec<Entity> = Vec::new();

        {
            let mut q_terrains = world.query::<(
                Entity,
                &Terrain3D,
                Option<&TerrainColliderSync3D>,
                Option<&ColliderGeometry3D>,
            )>();
            for (entity, terrain, sync, geom) in q_terrains.iter(world) {
                if terrain.enabled && terrain.collision_enabled {
                    let needs_sync = match (sync, geom) {
                        (Some(s), Some(ColliderGeometry3D::HeightField { .. })) => {
                            s.synced_revision != terrain.revision
                        }
                        _ => true,
                    };
                    if needs_sync {
                        updates.push((entity, terrain.revision, terrain.collider_heightfield_data()));
                    }
                } else if sync.is_some() {
                    removals.push(entity);
                }
            }
        }

        {
            let mut q_orphans = world.query_filtered::<Entity, (
                me_ecs::With<TerrainColliderSync3D>,
                me_ecs::Without<Terrain3D>,
            )>();
            for entity in q_orphans.iter(world) {
                removals.push(entity);
            }
        }

        let mut changed = 0usize;

        for (entity, revision, (nrows, ncols, heights, scale)) in updates {
            let Ok(mut em) = world.get_entity_mut(entity) else {
                continue;
            };
            if !em.contains::<Collider3D>() {
                em.insert(Collider3D::default());
            }
            em.insert(ColliderGeometry3D::HeightField {
                nrows,
                ncols,
                heights,
                scale,
            });
            em.insert(TerrainColliderSync3D {
                synced_revision: revision,
            });
            changed += 1;
        }

        for entity in removals {
            let Ok(mut em) = world.get_entity_mut(entity) else {
                continue;
            };
            let is_heightfield = matches!(
                em.get::<ColliderGeometry3D>(),
                Some(ColliderGeometry3D::HeightField { .. })
            );
            em.remove::<TerrainColliderSync3D>();
            if is_heightfield {
                em.remove::<ColliderGeometry3D>();
            }
            changed += 1;
        }

        changed
    }

    #[cfg(not(feature = "physics-3d"))]
    {
        let _ = world;
        0
    }
}

/// Guard returning true when any [`me_render::Terrain3D`] or [`TerrainColliderSync3D`] exists.
#[cfg(feature = "physics-3d")]
pub(crate) fn should_sync_terrain_colliders(
    terrains: bevy_ecs::prelude::Query<(), bevy_ecs::prelude::With<me_render::Terrain3D>>,
    synced: bevy_ecs::prelude::Query<(), bevy_ecs::prelude::With<TerrainColliderSync3D>>,
) -> bool {
    !terrains.is_empty() || !synced.is_empty()
}

/// Exclusive ECS system wrapper that keeps 3D terrain colliders synchronized before physics ticks.
pub fn sync_terrain_colliders_system(world: &mut World) {
    let _ = sync_terrain_colliders(world);
}
