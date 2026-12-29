use me_audio::{AudioListener, ListenerCandidate, ListenerFrame, ListenerTelemetry, resolve_active_listener};
use me_ecs::{Entity, HierarchyOrder, ParentEntity, SceneActive, World, WorldTransform};
use me_render::Camera3D;

/// Resolve the current scene for both PostUpdate audio and Editor readouts.
pub fn resolve_scene_audio_listener(world: &World) -> ListenerTelemetry {
    let Some(component) = world.component_id::<AudioListener>() else { return ListenerTelemetry::default(); };
    resolve_active_listener(world.archetypes().iter().filter(|archetype| archetype.contains(component))
        .flat_map(|archetype| archetype.entities()).filter_map(|row| {
            let entity = row.id();
            let transform = world.get::<WorldTransform>(entity)?;
            if !world.get::<AudioListener>(entity)?.enabled || !listener_hierarchy_active(world, entity) { return None; }
            Some(ListenerCandidate {
                entity, transform, camera_active: world.get::<Camera3D>(entity).map(|camera| camera.active),
                hierarchy_order: world.get::<HierarchyOrder>(entity).map(|order| order.0),
                record_id: crate::scene_record_id(world, entity),
            })
        }))
}

pub(super) fn listener_hierarchy_active(world: &World, mut entity: Entity) -> bool {
    // The bound also excludes cyclic chains, like the runtime SceneHierarchy query.
    for _ in 0..world.entities().len() {
        if world.get::<SceneActive>(entity).is_some_and(|active| !active.0) { return false; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return true; };
        entity = parent.0;
        if !world.entities().contains(entity) { return true; }
    }
    false
}

pub(crate) fn collect_audio_listener_frame_system(world: &mut World) {
    let listener = resolve_scene_audio_listener(world);
    world.resource_mut::<ListenerFrame>().0 = listener;
}

#[cfg(all(test, feature = "native-audio", feature = "audio"))]
#[path = "audio_listener_tests.rs"]
mod tests;
