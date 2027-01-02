use bevy_ecs::{prelude::*, system::SystemState};
use me_anim::{SkinAnimationEvents3D, SkinPlaybackSet3D, anim2d::AnimationEventParam2D};
use me_app::{App, PhysicsFixedUpdate, Stage};
use me_ecs::SceneHierarchy;
use me_script::{ScriptAnimationEventContext, ScriptAnimationEventParam, ScriptFixedUpdate, ScriptHost, ScriptPhysicsEvents, call_animation_event};
use std::collections::HashMap;

pub(crate) fn install(app: &mut App) {
    app.configure_sets(Stage::FixedUpdate, SkinPlaybackSet3D.after(ScriptFixedUpdate).after(ScriptPhysicsEvents).after(PhysicsFixedUpdate));
    #[cfg(feature = "physics-3d")]
    app.add_systems(
        Stage::FixedUpdate,
        super::foot_ik::update_foot_grounding_3d_system
            .after(PhysicsFixedUpdate)
            .before(SkinPlaybackSet3D)
            .run_if(super::foot_ik::should_update_foot_grounding),
    );
    app.add_systems(Stage::FixedUpdate, dispatch.after(SkinPlaybackSet3D)
        .run_if(|events: Option<Res<SkinAnimationEvents3D>>| events.is_some_and(|events| !events.0.is_empty())));
}

fn dispatch(world: &mut World, hierarchy: &mut SystemState<SceneHierarchy>) {
    if world.get_non_send::<ScriptHost>().is_none_or(|host| !host.enabled || host.debugger_stopped()) {
        world.resource_mut::<SkinAnimationEvents3D>().0.clear();
        return;
    }
    let mut events = std::mem::take(&mut world.resource_mut::<SkinAnimationEvents3D>().0);

    if events.iter().any(|event| event.player != events[0].player) {
        let order: HashMap<_, _> = crate::hierarchy::scene_preorder(world).into_iter().enumerate().map(|(rank, entity)| (entity, rank)).collect();
        events.sort_by_key(|event| (order.get(&event.player).copied().unwrap_or(usize::MAX), event.player.to_bits()));
    }

    for event in events.drain(..) {
        if world.get_non_send::<ScriptHost>().is_none_or(|host| !host.enabled || host.debugger_stopped()) { break; }
        let marker = event.marker;
        if marker.slot != 0 || !hierarchy.get(world).is_ok_and(|scene| scene.is_active(event.player)) { continue; }
        let param = match marker.param {
            AnimationEventParam2D::None => ScriptAnimationEventParam::None,
            AnimationEventParam2D::Int(value) => ScriptAnimationEventParam::Int(value),
            AnimationEventParam2D::Float(value) => ScriptAnimationEventParam::Float(value),
            AnimationEventParam2D::Bool(value) => ScriptAnimationEventParam::Bool(value),
            AnimationEventParam2D::String(value) => ScriptAnimationEventParam::String(value),
        };
        let context = ScriptAnimationEventContext { player: event.player, clip_name: &event.clip_name,
            state_name: (!event.state_name.is_empty()).then_some(event.state_name.as_str()), tick: marker.tick, slot: marker.slot };
        call_animation_event(world, event.player, &marker.function, &param, context);
    }
    if let Some(mut queue) = world.get_resource_mut::<SkinAnimationEvents3D>() && queue.0.is_empty() { queue.0 = events; }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
