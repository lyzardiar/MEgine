use crate::{animation_2d::{AnimationAssets2D, AnimationRuntime2D}, sprite_parts_2d::SpritePartRuntime2D};
use me_ecs::{Entity, World, bevy_ecs::system::RunSystemOnce};
use me_physics::{PhysicsEvent3D, PhysicsEvents2D, PhysicsEvents3D, PhysicsWorld2D, PhysicsWorld3D};
use std::{collections::HashSet, path::Path};

/// Renderer opt-in for binding assets added by a runtime Prefab between frames.
#[derive(Default, me_ecs::Resource)]
pub struct RuntimePrefabRenderChanges(pub Vec<(Vec<Entity>, std::collections::BTreeSet<me_render::sprite_assets::SpriteReference>)>);

pub(crate) fn add_scene(world: &mut World, project: &Path, animations: AnimationAssets2D, entities: &HashSet<Entity>) {
    SpritePartRuntime2D::add_scene(world, project, entities);
    crate::skinning_3d::sync_skinning_3d(world, project, None);
    if let Err(error) = crate::particle_modules_3d::sync_project(world, project, 0) { tracing::error!(%error); }
    AnimationRuntime2D::add_scene(world, animations);
}

pub(crate) fn remove_scene(world: &mut World, entities: &HashSet<Entity>) {
    SpritePartRuntime2D::remove_scene(world, entities);
    #[cfg(feature = "native-audio")]
    if let Some(mut audio) = world.get_non_send_mut::<me_audio::AudioEngine>() {
        for &entity in entities { audio.stop_entity_voice(entity); }
    }
    for &entity in entities {
        if world.get::<me_vfx::ParticleSystem2D>(entity).is_some() { me_vfx::invalidate_particle_script_emit_target_2d(world, entity); }
        world.despawn(entity);
    }
    crate::hierarchy::update_hierarchy_order(world);
    AnimationRuntime2D::remove_scene(world, entities);
    synchronize(world);
    #[cfg(feature = "physics-3d")]
    if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld3D>() { physics.forget_scene_entities(entities); }
    if world.contains_resource::<me_render::TrailRuntime2D>() { let _ = world.run_system_once(me_render::trail_2d::prune_trail_history); }
    let keep = |a, b| !entities.contains(&a) && !entities.contains(&b);
    if let Some(mut events) = world.get_resource_mut::<PhysicsEvents2D>() {
        events.collisions.retain(|event| keep(event.entity_a, event.entity_b));
        events.triggers.retain(|event| keep(event.sensor, event.other));
    }
    if let Some(mut events) = world.get_resource_mut::<PhysicsEvents3D>() {
        events.collisions.retain(|event| keep(event.entity_a, event.entity_b));
        events.triggers.retain(|event| keep(event.sensor, event.other));
        events.ordered.retain(|event| match event {
            PhysicsEvent3D::Collision(event) => keep(event.entity_a, event.entity_b),
            PhysicsEvent3D::Trigger(event) => keep(event.sensor, event.other),
        });
    }
    if let Some(mut extracted) = world.get_resource_mut::<me_render::ExtractedScene>() { *extracted = Default::default(); }
}

pub(crate) fn synchronize(world: &mut World) {
    let _ = world.run_system_once(me_ecs::propagate_transforms_system);
    if world.contains_resource::<PhysicsWorld2D>() { me_physics::sync_bodies_and_colliders_2d(world); }
    if world.contains_resource::<PhysicsWorld3D>() { me_physics::sync_bodies_and_colliders_3d(world); }
    me_vfx::sync_particle_simulation_2d(world);
    me_vfx::sync_particle_simulation_3d(world);
}
