//! Runtime XPBD simulation and Edit-mode rest-mesh preview sync for `Cloth3D` and `SoftBody3D`.

use bevy_ecs::prelude::Component;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::any_with_component;
use me_app::{App, PhysicsFixedUpdate, Plugin, Stage, Time};
use me_base::{Mat4, Vec3};
use me_ecs::{Entity, Query, With, Without, World, WorldTransform};
use me_physics::{
    Cloth3D, ClothRuntime3D, ColliderPrimitive3D, PhysicsSettings3D, SoftBody3D, SoftBodyRuntime3D,
    Vehicle3D, VehicleRuntime3D, XpbdStepParams, step_xpbd,
};
use me_render::{DynamicMesh3D, Terrain3D};
use std::hash::{Hash, Hasher};

/// Tracks the last authored hashes synchronized into an Edit-mode [`DynamicMesh3D`] preview.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClothSoftBodyPreviewSync3D {
    pub config_hash: u64,
    pub visual_hash: u64,
}

fn hash_visual(base_color: [f32; 4], metallic: f32, roughness: f32, double_sided: bool, cast_shadows: bool) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for c in base_color {
        c.to_bits().hash(&mut h);
    }
    metallic.to_bits().hash(&mut h);
    roughness.to_bits().hash(&mut h);
    double_sided.hash(&mut h);
    cast_shadows.hash(&mut h);
    h.finish()
}

/// Plugin registering `Vehicle3D`, `Cloth3D`, `SoftBody3D`, `DynamicMesh3D`, and XPBD systems.
pub struct ClothSoftBodyPlugin3D;

impl Plugin for ClothSoftBodyPlugin3D {
    fn name(&self) -> &'static str {
        "me.cloth_softbody_3d"
    }

    fn build(&self, app: &mut App) {
        app.world.register_component::<Vehicle3D>();
        app.world.register_component::<VehicleRuntime3D>();
        app.world.register_component::<Cloth3D>();
        app.world.register_component::<ClothRuntime3D>();
        app.world.register_component::<SoftBody3D>();
        app.world.register_component::<SoftBodyRuntime3D>();
        app.world.register_component::<DynamicMesh3D>();
        app.world.register_component::<ClothSoftBodyPreviewSync3D>();

        app.add_systems(
            Stage::FixedUpdate,
            (
                me_ecs::propagate_transforms_system.run_if(any_cloth_or_softbody),
                step_cloth_softbody_3d_system,
            )
                .chain()
                .after(PhysicsFixedUpdate)
                .run_if(any_cloth_softbody_or_runtime),
        );
        app.add_systems(
            Stage::FixedUpdate,
            sync_vehicle_visual_wheels_scene_system
                .after(PhysicsFixedUpdate)
                .run_if(any_with_component::<Vehicle3D>),
        );
        app.add_systems(
            Stage::PostUpdate,
            sync_cloth_softbody_preview_system.run_if(any_cloth_softbody_or_preview),
        );
    }
}

/// Condition returning true when any entity carries [`Cloth3D`] or [`SoftBody3D`].
fn any_cloth_or_softbody(
    clothes: Query<(), With<Cloth3D>>,
    softs: Query<(), With<SoftBody3D>>,
) -> bool {
    !clothes.is_empty() || !softs.is_empty()
}

/// Condition returning true when any cloth/soft-body component or live runtime exists.
fn any_cloth_softbody_or_runtime(
    clothes: Query<(), With<Cloth3D>>,
    softs: Query<(), With<SoftBody3D>>,
    cloth_rt: Query<(), With<ClothRuntime3D>>,
    soft_rt: Query<(), With<SoftBodyRuntime3D>>,
) -> bool {
    !clothes.is_empty() || !softs.is_empty() || !cloth_rt.is_empty() || !soft_rt.is_empty()
}

/// Condition returning true when any cloth/soft-body component or preview sync handle exists.
fn any_cloth_softbody_or_preview(
    clothes: Query<(), With<Cloth3D>>,
    softs: Query<(), With<SoftBody3D>>,
    previews: Query<(), With<ClothSoftBodyPreviewSync3D>>,
) -> bool {
    !clothes.is_empty() || !softs.is_empty() || !previews.is_empty()
}

/// Synchronize direct child wheel visual entities matching `wheel.visual_child_name` using `SceneName` or `Name`.
pub fn sync_vehicle_visual_wheels_scene_system(world: &mut World) {
    me_physics::sync_vehicle_visual_wheels_by_name(world, |w, e| {
        w.get::<crate::SceneName>(e)
            .map(|n| n.0.clone())
            .or_else(|| w.get::<me_ecs::Name>(e).map(|n| n.as_str().to_string()))
    });
}

/// Step all active [`Cloth3D`] and [`SoftBody3D`] bodies via XPBD and publish world-space [`DynamicMesh3D`].
pub fn step_cloth_softbody_3d_system(world: &mut World) {
    let dt = world.get_resource::<Time>().map_or(1.0 / 60.0, |t| t.fixed_dt);
    let dt = if dt.is_finite() && dt > 0.0 { dt } else { 1.0 / 60.0 };
    let gravity = world
        .get_resource::<PhysicsSettings3D>()
        .map_or(Vec3::new(0.0, -9.81, 0.0), |s| s.effective_gravity());

    // Phase 1: classify cloth/soft-body entities without cloning component payloads.
    let mut active_clothes: Vec<(Entity, Mat4, bool)> = Vec::new();
    let mut inactive_clothes: Vec<Entity> = Vec::new();
    let mut any_collides = false;
    {
        let mut q = world.query::<(Entity, &Cloth3D, Option<&WorldTransform>)>();
        for (e, c, wt) in q.iter(world) {
            if c.enabled && crate::hierarchy::is_hierarchy_active(world, e) {
                any_collides |= c.collide_with_scene;
                active_clothes.push((e, wt.map_or(Mat4::IDENTITY, WorldTransform::to_mat4), c.collide_with_scene));
            } else {
                inactive_clothes.push(e);
            }
        }
    }
    active_clothes.sort_by_key(|(e, _, _)| e.to_bits());

    let mut active_softs: Vec<(Entity, Mat4, bool)> = Vec::new();
    let mut inactive_softs: Vec<Entity> = Vec::new();
    {
        let mut q = world.query::<(Entity, &SoftBody3D, Option<&WorldTransform>)>();
        for (e, s, wt) in q.iter(world) {
            if s.enabled && crate::hierarchy::is_hierarchy_active(world, e) {
                any_collides |= s.collide_with_scene;
                active_softs.push((e, wt.map_or(Mat4::IDENTITY, WorldTransform::to_mat4), s.collide_with_scene));
            } else {
                inactive_softs.push(e);
            }
        }
    }
    active_softs.sort_by_key(|(e, _, _)| e.to_bits());

    for entity in inactive_clothes {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<ClothRuntime3D>();
            if !em.contains::<SoftBody3D>() {
                em.remove::<(DynamicMesh3D, ClothSoftBodyPreviewSync3D)>();
            }
        }
    }
    for entity in inactive_softs {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<SoftBodyRuntime3D>();
            if !em.contains::<Cloth3D>() {
                em.remove::<(DynamicMesh3D, ClothSoftBodyPreviewSync3D)>();
            }
        }
    }

    if active_clothes.is_empty() && active_softs.is_empty() {
        cleanup_orphans(world);
        return;
    }

    #[cfg(feature = "physics-3d")]
    let colliders: Vec<ColliderPrimitive3D> = if any_collides {
        world
            .get_resource::<me_physics::PhysicsWorld3D>()
            .map(|pw| pw.collider_primitives_snapshot(None))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    #[cfg(not(feature = "physics-3d"))]
    let colliders: Vec<ColliderPrimitive3D> = {
        let _ = any_collides;
        Vec::new()
    };

    // Phase 2: move existing runtime states out (zero clone of vertex/position buffers).
    let mut cloth_work: Vec<(Entity, Mat4, bool, ClothRuntime3D)> = Vec::with_capacity(active_clothes.len());
    for (entity, world_mat, collide) in active_clothes {
        let rt = world
            .get_mut::<ClothRuntime3D>(entity)
            .map(|mut rt| std::mem::take(&mut *rt))
            .unwrap_or_default();
        cloth_work.push((entity, world_mat, collide, rt));
    }
    let mut soft_work: Vec<(Entity, Mat4, bool, SoftBodyRuntime3D)> = Vec::with_capacity(active_softs.len());
    for (entity, world_mat, collide) in active_softs {
        let rt = world
            .get_mut::<SoftBodyRuntime3D>(entity)
            .map(|mut rt| std::mem::take(&mut *rt))
            .unwrap_or_default();
        soft_work.push((entity, world_mat, collide, rt));
    }

    // Phase 3: step XPBD while borrowing Terrain3D, Cloth3D, and SoftBody3D directly (zero multi-MB clones).
    let mut cloth_meshes: Vec<DynamicMesh3D> = Vec::with_capacity(cloth_work.len());
    let mut soft_meshes: Vec<DynamicMesh3D> = Vec::with_capacity(soft_work.len());
    {
        let terrains: Vec<(Mat4, &Terrain3D)> = if any_collides {
            let mut q = world.query::<(Entity, &Terrain3D, Option<&WorldTransform>)>();
            q.iter(world)
                .filter(|(e, t, _)| t.enabled && crate::hierarchy::is_hierarchy_active(world, *e))
                .map(|(_, t, wt)| (wt.map_or(Mat4::IDENTITY, WorldTransform::to_mat4), t))
                .collect()
        } else {
            Vec::new()
        };
        let sample_terrain = |wx: f32, wz: f32| -> Option<f32> {
            let mut best: Option<f32> = None;
            for (mat, terrain) in &terrains {
                if let Some(h) = terrain.sample_height_world(*mat, wx, wz) {
                    best = Some(best.map_or(h, |cur| cur.max(h)));
                }
            }
            best
        };

        for (entity, world_mat, collide, rt) in &mut cloth_work {
            let cloth = world.get::<Cloth3D>(*entity).expect("active Cloth3D present");
            let config_hash = cloth.config_hash();
            if rt.state.config_hash != config_hash || rt.state.positions.is_empty() {
                rt.state = cloth.build_xpbd_state(*world_mat);
            }
            let impulse = std::mem::take(&mut rt.pending_impulse);
            if impulse != Vec3::ZERO {
                rt.state.add_impulse(impulse);
            }
            let params = XpbdStepParams {
                substeps: cloth.substeps,
                damping: cloth.damping,
                gravity_scale: cloth.gravity_scale,
                wind_velocity: Vec3::from_array(cloth.wind_velocity),
                wind_turbulence: cloth.wind_turbulence,
                friction: 0.2,
                restitution: 0.0,
                collision_margin: cloth.collision_margin,
                ground_plane_y: cloth.ground_plane_y,
                is_cloth: true,
            };
            let active_colliders: &[ColliderPrimitive3D] = if *collide { &colliders } else { &[] };
            step_xpbd(
                &mut rt.state,
                &params,
                *world_mat,
                gravity,
                active_colliders,
                |x, z| if *collide { sample_terrain(x, z) } else { None },
                dt,
            );
            rt.revision = rt.revision.wrapping_add(1);
            cloth_meshes.push(DynamicMesh3D {
                revision: rt.revision,
                vertices: rt.state.build_cooked_vertices(),
                indices: rt.state.surface_indices.clone(),
                base_color: cloth.base_color,
                metallic: cloth.metallic,
                roughness: cloth.roughness,
                double_sided: cloth.double_sided,
                cast_shadows: cloth.cast_shadows,
                receive_shadows: true,
                use_world_space: true,
                visible: true,
            });
        }

        for (entity, world_mat, collide, rt) in &mut soft_work {
            let soft = world.get::<SoftBody3D>(*entity).expect("active SoftBody3D present");
            let config_hash = soft.config_hash();
            if rt.state.config_hash != config_hash || rt.state.positions.is_empty() {
                rt.state = soft.build_xpbd_state(*world_mat);
            }
            let impulse = std::mem::take(&mut rt.pending_impulse);
            if impulse != Vec3::ZERO {
                rt.state.add_impulse(impulse);
            }
            let params = XpbdStepParams {
                substeps: soft.substeps,
                damping: soft.damping,
                gravity_scale: soft.gravity_scale,
                wind_velocity: Vec3::ZERO,
                wind_turbulence: 0.0,
                friction: soft.friction,
                restitution: soft.restitution,
                collision_margin: soft.collision_margin,
                ground_plane_y: soft.ground_plane_y,
                is_cloth: false,
            };
            let active_colliders: &[ColliderPrimitive3D] = if *collide { &colliders } else { &[] };
            step_xpbd(
                &mut rt.state,
                &params,
                *world_mat,
                gravity,
                active_colliders,
                |x, z| if *collide { sample_terrain(x, z) } else { None },
                dt,
            );
            rt.revision = rt.revision.wrapping_add(1);
            soft_meshes.push(DynamicMesh3D {
                revision: rt.revision,
                vertices: rt.state.build_cooked_vertices(),
                indices: rt.state.surface_indices.clone(),
                base_color: soft.base_color,
                metallic: soft.metallic,
                roughness: soft.roughness,
                double_sided: false,
                cast_shadows: soft.cast_shadows,
                receive_shadows: true,
                use_world_space: true,
                visible: true,
            });
        }
    }

    // Phase 4: commit updated runtimes and dynamic meshes.
    for ((entity, _, _, rt), dm) in cloth_work.into_iter().zip(cloth_meshes) {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<ClothSoftBodyPreviewSync3D>();
            em.insert((rt, dm));
        }
    }
    for ((entity, _, _, rt), dm) in soft_work.into_iter().zip(soft_meshes) {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<ClothSoftBodyPreviewSync3D>();
            em.insert((rt, dm));
        }
    }

    cleanup_orphans(world);
}

fn cleanup_orphans(world: &mut World) {
    let cloth_orphans: Vec<Entity> = world
        .try_query_filtered::<Entity, (With<ClothRuntime3D>, Without<Cloth3D>)>()
        .map(|mut q| q.iter(world).collect())
        .unwrap_or_default();
    for entity in cloth_orphans {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<ClothRuntime3D>();
            if !em.contains::<SoftBody3D>() {
                em.remove::<(DynamicMesh3D, ClothSoftBodyPreviewSync3D)>();
            }
        }
    }

    let soft_orphans: Vec<Entity> = world
        .try_query_filtered::<Entity, (With<SoftBodyRuntime3D>, Without<SoftBody3D>)>()
        .map(|mut q| q.iter(world).collect())
        .unwrap_or_default();
    for entity in soft_orphans {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<SoftBodyRuntime3D>();
            if !em.contains::<Cloth3D>() {
                em.remove::<(DynamicMesh3D, ClothSoftBodyPreviewSync3D)>();
            }
        }
    }
}

/// Synchronize local-space Edit-mode preview [`DynamicMesh3D`] meshes for `Cloth3D` and `SoftBody3D`
/// entities that do not currently have active runtime simulation state.
pub fn sync_cloth_softbody_preview(world: &mut World) {
    let mut cloth_disable: Vec<Entity> = Vec::new();
    let mut cloth_rebuild: Vec<(Entity, u64, u64, u64)> = Vec::new();
    {
        let mut q = world.query_filtered::<(
            Entity,
            &Cloth3D,
            Option<&ClothSoftBodyPreviewSync3D>,
            Option<&DynamicMesh3D>,
        ), Without<ClothRuntime3D>>();
        for (entity, cloth, sync, dm) in q.iter(world) {
            if !cloth.enabled || !crate::hierarchy::is_hierarchy_active(world, entity) {
                cloth_disable.push(entity);
                continue;
            }
            let config_hash = cloth.config_hash();
            let visual_hash = hash_visual(
                cloth.base_color,
                cloth.metallic,
                cloth.roughness,
                cloth.double_sided,
                cloth.cast_shadows,
            );
            let prev_rev = dm.map(|m| m.revision);
            if sync.copied() == Some(ClothSoftBodyPreviewSync3D { config_hash, visual_hash }) && prev_rev.is_some() {
                continue;
            }
            cloth_rebuild.push((entity, config_hash, visual_hash, prev_rev.unwrap_or(0).wrapping_add(1)));
        }
    }

    for entity in cloth_disable {
        if let Ok(mut em) = world.get_entity_mut(entity)
            && !em.contains::<SoftBody3D>()
        {
            em.remove::<(DynamicMesh3D, ClothSoftBodyPreviewSync3D)>();
        }
    }
    for (entity, config_hash, visual_hash, next_rev) in cloth_rebuild {
        let Some(dm) = world.get::<Cloth3D>(entity).map(|cloth| {
            let (vertices, indices) = cloth.build_rest_mesh();
            DynamicMesh3D {
                revision: next_rev,
                vertices,
                indices,
                base_color: cloth.base_color,
                metallic: cloth.metallic,
                roughness: cloth.roughness,
                double_sided: cloth.double_sided,
                cast_shadows: cloth.cast_shadows,
                receive_shadows: true,
                use_world_space: false,
                visible: true,
            }
        }) else { continue };
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.insert((dm, ClothSoftBodyPreviewSync3D { config_hash, visual_hash }));
        }
    }

    let mut soft_disable: Vec<Entity> = Vec::new();
    let mut soft_rebuild: Vec<(Entity, u64, u64, u64)> = Vec::new();
    {
        let mut q = world.query_filtered::<(
            Entity,
            &SoftBody3D,
            Option<&ClothSoftBodyPreviewSync3D>,
            Option<&DynamicMesh3D>,
        ), (Without<SoftBodyRuntime3D>, Without<Cloth3D>)>();
        for (entity, soft, sync, dm) in q.iter(world) {
            if !soft.enabled || !crate::hierarchy::is_hierarchy_active(world, entity) {
                soft_disable.push(entity);
                continue;
            }
            let config_hash = soft.config_hash();
            let visual_hash = hash_visual(
                soft.base_color,
                soft.metallic,
                soft.roughness,
                false,
                soft.cast_shadows,
            );
            let prev_rev = dm.map(|m| m.revision);
            if sync.copied() == Some(ClothSoftBodyPreviewSync3D { config_hash, visual_hash }) && prev_rev.is_some() {
                continue;
            }
            soft_rebuild.push((entity, config_hash, visual_hash, prev_rev.unwrap_or(0).wrapping_add(1)));
        }
    }

    for entity in soft_disable {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<(DynamicMesh3D, ClothSoftBodyPreviewSync3D)>();
        }
    }
    for (entity, config_hash, visual_hash, next_rev) in soft_rebuild {
        let Some(dm) = world.get::<SoftBody3D>(entity).map(|soft| {
            let (vertices, indices) = soft.build_rest_mesh();
            DynamicMesh3D {
                revision: next_rev,
                vertices,
                indices,
                base_color: soft.base_color,
                metallic: soft.metallic,
                roughness: soft.roughness,
                double_sided: false,
                cast_shadows: soft.cast_shadows,
                receive_shadows: true,
                use_world_space: false,
                visible: true,
            }
        }) else { continue };
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.insert((dm, ClothSoftBodyPreviewSync3D { config_hash, visual_hash }));
        }
    }

    let orphans: Vec<Entity> = world
        .try_query_filtered::<Entity, (With<ClothSoftBodyPreviewSync3D>, Without<Cloth3D>, Without<SoftBody3D>)>()
        .map(|mut q| q.iter(world).collect())
        .unwrap_or_default();
    for entity in orphans {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<(DynamicMesh3D, ClothSoftBodyPreviewSync3D)>();
        }
    }
}

/// Exclusive ECS system wrapper for Edit-mode preview mesh synchronization.
pub fn sync_cloth_softbody_preview_system(world: &mut World) {
    sync_cloth_softbody_preview(world);
}

/// Remove transient vehicle/cloth/soft-body runtime and preview components (used on Play restore).
pub(crate) fn clear_cloth_softbody_runtime(world: &mut World) {
    macro_rules! remove_all {
        ($ty:ty) => {
            let entities: Vec<Entity> = world
                .try_query_filtered::<Entity, With<$ty>>()
                .map(|mut q| q.iter(world).collect())
                .unwrap_or_default();
            for entity in entities {
                if let Ok(mut em) = world.get_entity_mut(entity) {
                    em.remove::<$ty>();
                }
            }
        };
    }
    remove_all!(VehicleRuntime3D);
    remove_all!(ClothRuntime3D);
    remove_all!(SoftBodyRuntime3D);
    remove_all!(DynamicMesh3D);
    remove_all!(ClothSoftBodyPreviewSync3D);
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::{LocalTransform, ParentEntity, SceneActive};

    #[test]
    fn step_cloth_softbody_skips_inactive_entities() {
        let mut world = World::new();
        let inactive_root = world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                SceneActive(false),
                Cloth3D { collide_with_scene: false, ..Default::default() },
            ))
            .id();
        let inactive_child = world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                ParentEntity(inactive_root),
                SoftBody3D { collide_with_scene: false, ..Default::default() },
            ))
            .id();
        let active_cloth = world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                SceneActive(true),
                Cloth3D { collide_with_scene: false, ..Default::default() },
            ))
            .id();

        step_cloth_softbody_3d_system(&mut world);

        assert!(world.get::<ClothRuntime3D>(inactive_root).is_none());
        assert!(world.get::<DynamicMesh3D>(inactive_root).is_none());
        assert!(world.get::<SoftBodyRuntime3D>(inactive_child).is_none());
        assert!(world.get::<DynamicMesh3D>(inactive_child).is_none());
        assert!(world.get::<ClothRuntime3D>(active_cloth).is_some());
        assert!(world.get::<DynamicMesh3D>(active_cloth).is_some());

        // Deactivating a previously simulating cloth cleans up its runtime & dynamic mesh.
        world.entity_mut(active_cloth).insert(SceneActive(false));
        step_cloth_softbody_3d_system(&mut world);
        assert!(world.get::<ClothRuntime3D>(active_cloth).is_none());
        assert!(world.get::<DynamicMesh3D>(active_cloth).is_none());
    }

    #[test]
    fn sync_cloth_softbody_preview_skips_inactive_hierarchy_entities() {
        let mut world = World::new();
        let inactive_root = world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                SceneActive(false),
            ))
            .id();
        let inactive_cloth = world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                ParentEntity(inactive_root),
                Cloth3D::default(),
            ))
            .id();
        let inactive_soft = world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                ParentEntity(inactive_root),
                SoftBody3D::default(),
            ))
            .id();
        let active_cloth = world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                SceneActive(true),
                Cloth3D::default(),
            ))
            .id();

        sync_cloth_softbody_preview(&mut world);

        assert!(world.get::<DynamicMesh3D>(inactive_cloth).is_none());
        assert!(world.get::<ClothSoftBodyPreviewSync3D>(inactive_cloth).is_none());
        assert!(world.get::<DynamicMesh3D>(inactive_soft).is_none());
        assert!(world.get::<ClothSoftBodyPreviewSync3D>(inactive_soft).is_none());
        assert!(world.get::<DynamicMesh3D>(active_cloth).is_some());

        // Deactivating an existing preview removes it instead of rebuilding.
        world.entity_mut(active_cloth).insert(SceneActive(false));
        sync_cloth_softbody_preview(&mut world);
        assert!(world.get::<DynamicMesh3D>(active_cloth).is_none());
        assert!(world.get::<ClothSoftBodyPreviewSync3D>(active_cloth).is_none());
    }
}
