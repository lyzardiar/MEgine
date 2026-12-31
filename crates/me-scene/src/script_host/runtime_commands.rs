//! Deferred runtime command dispatch for `SceneScriptHost`.

use crate::{UiButton, UiCanvas, UiImage, UiText, animation_2d::AnimationRuntime2D};
use me_anim::AnimatorParamValue;
use me_base::Vec2;
use me_ecs::{DetectChangesMut, Entity, ParentEntity, World};
use me_physics::{FixedJoint2D, HingeJoint2D, JointKind2D, PhysicsWorld2D, RuntimeBodyBinding, effective_joint_gizmo_2d};
use me_render::{Light2D, Light2DKind};
use me_script::{ScriptCanvasState, ScriptGameInput, ScriptRuntimeCommand};

use super::{ScriptImageSpriteChanges, joints_3d, live_joint_body, physics_3d};

pub(super) fn apply(world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
    use ScriptRuntimeCommand::*;
    match command {
        #[cfg(feature = "navigation")]
        SetAgentDestination3D { goal, options } => crate::set_agent_destination_3d(world, entity, me_base::Vec3::from_array(goal), options),
        #[cfg(feature = "navigation")]
        SetNavObstacleCarving(carve) => {
            if let Some(mut obstacle) = world.get_mut::<crate::NavMeshObstacle3D>(entity).filter(|obstacle| obstacle.carve != carve) {
                obstacle.carve = carve;
            }
        }
        StopAgent3D => crate::stop_nav_agent_3d(world, entity),
        CameraFollow(command) => crate::camera_follow_2d::apply_script_command(world, entity, command),
        SpotLight { inner, outer, color } => {
            if let Some(mut light) = world.get_mut::<me_render::SpotLight>(entity) {
                *light = me_render::SpotLight { inner_angle_deg: inner, outer_angle_deg: outer, color, ..*light }.normalized();
            }
        }
        CollisionMask3D(mask) => physics_3d::set_mask(world, entity, mask),
        MoveCharacter3D(displacement) => { me_physics::move_character_3d(world, entity, me_base::Vec3::from_array(displacement)); }
        EnableRagdoll3D => super::ragdoll_3d::enable(world, entity),
        DisableRagdoll3D { blend_duration } => super::ragdoll_3d::disable(world, entity, blend_duration),
        ApplyRagdollImpulse3D { bone, impulse, world_point } => super::ragdoll_3d::apply_impulse(world, entity, bone, impulse, world_point),
        Joint3D(command) => joints_3d::apply(world, entity, command),
        BodyVelocity2D(velocity) => {
            if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>() { physics.set_body_velocity(entity, Vec2::from_array(velocity)); }
        }
        BodyFrozen2D(frozen) => {
            if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>() { physics.set_body_frozen(entity, frozen); }
        }
        AllowOneWayPassThrough2D { platform, duration_sec } => {
            world.try_resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>| {
                if physics.bypass_change_detection().allow_one_way_pass_through(world, entity, platform, duration_sec) { physics.set_changed(); }
            });
        }
        ClearOneWayPassThrough2D => {
            if !PhysicsWorld2D::can_allow_one_way_pass_through(world, entity, None, 0.0) { return; }
            if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>()
                && physics.bypass_change_detection().clear_one_way_pass_through(entity) {
                physics.set_changed();
            }
        }
        FixedJointEnabled(enabled) => {
            if let Some(mut joint) = world.get_mut::<FixedJoint2D>(entity) { joint.enabled = enabled; }
        }
        FixedJointConnectedBody(body) => {
            let binding = match body {
                None => RuntimeBodyBinding::Unassigned,
                Some((body, stable_id)) => {
                    let binding = RuntimeBodyBinding::Entity { entity: body, stable_id };
                    if body == entity || live_joint_body(world, binding).is_none() { return; }
                    binding
                }
            };
            let Some(mut joint) = world.get_mut::<FixedJoint2D>(entity) else { return; };
            if joint.connected_body == binding { return; }
            joint.connected_body = binding;
            if joint.auto_configure_connected_anchor && matches!(binding, RuntimeBodyBinding::Entity { .. })
                && let Some(geometry) = effective_joint_gizmo_2d(world, entity, JointKind2D::Fixed)
                && geometry.world_anchor_b.is_some()
            {
                let mut joint = world.get_mut::<FixedJoint2D>(entity).unwrap();
                joint.local_anchor_b = geometry.local_anchor_b;
                joint.reference_angle_deg = geometry.reference_angle_deg;
            }
        }
        HingeJointEnabled(enabled) => {
            if let Some(mut joint) = world.get_mut::<HingeJoint2D>(entity) { joint.enabled = enabled; }
        }
        HingeJointLimits { enabled, min_deg, max_deg } => {
            if let Some(mut joint) = world.get_mut::<HingeJoint2D>(entity) {
                joint.use_limits = enabled;
                joint.limits.min_angle_deg = min_deg;
                joint.limits.max_angle_deg = max_deg;
            }
        }
        HingeJointMotor { enabled, speed_deg, max_torque } => {
            if let Some(mut joint) = world.get_mut::<HingeJoint2D>(entity) {
                joint.use_motor = enabled;
                joint.motor.target_speed_deg = speed_deg;
                joint.motor.max_torque = max_torque;
            }
        }
        AnimatorFloat(name, value) => AnimationRuntime2D::apply_animator_parameter(world, entity, name, AnimatorParamValue::Float(value)),
        AnimatorInt(name, value) => AnimationRuntime2D::apply_animator_parameter(world, entity, name, AnimatorParamValue::Int(value)),
        AnimatorBool(name, value) => AnimationRuntime2D::apply_animator_parameter(world, entity, name, AnimatorParamValue::Bool(value)),
        AnimatorTrigger(name, armed) => AnimationRuntime2D::apply_animator_parameter(world, entity, name, AnimatorParamValue::Trigger(armed)),
        AnimatorOverrideWeight(weight) => {
            if weight.is_finite() && let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() {
                runtime.set_override_weight(entity, weight.clamp(0.0, 1.0) as f32);
            }
        }
        AnimatorLayerWeight3D { layer_index, weight } => crate::skinning_3d::set_runtime_layer_weight(world, entity, layer_index, weight),
        AnimatorControllerLayerWeight { layer_index, weight } => crate::skinning_3d::set_animator_controller_layer_weight(world, entity, layer_index, weight),
        AnimationPaused(true) => {
            if let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() { runtime.pause_player(entity); }
        }
        AnimationPaused(false) => {
            if let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() { runtime.resume_player(entity); }
        }
        ReplayAnimation => AnimationRuntime2D::restart_player(world, entity),
        ReplayAnimationTracked(run) => AnimationRuntime2D::restart_tracked_once(world, entity, run),
        LightIntensity2D(intensity) => {
            if let Some(mut light) = world.get_mut::<Light2D>(entity) { light.intensity = intensity; }
        }
        LightOuterRadius2D(radius) => {
            if let Some(mut light) = world.get_mut::<Light2D>(entity) && light.kind == Light2DKind::Point {
                light.outer_radius = radius.max(light.inner_radius);
            }
        }
        LightShadows2D(enabled) => {
            if let Some(mut light) = world.get_mut::<Light2D>(entity) { light.shadows_enabled = enabled; }
        }
        ButtonInteractable(interactable) => {
            if let Some(mut button) = world.get_mut::<UiButton>(entity) { button.interactable = interactable; }
        }
        TextColor(color) => {
            if let Some(mut text) = world.get_mut::<UiText>(entity) { text.color = color; }
        }
        ImageColor(color) => {
            if let Some(mut image) = world.get_mut::<UiImage>(entity) { image.color = color; }
        }
        ImageSprite(reference) => {
            let Some(mut image) = world.get_mut::<UiImage>(entity) else { return; };
            let (guid, path, slice) = reference.map_or_else(Default::default, |(key, path)| (Some(key.guid), path, key.slice_id));
            if image.sprite_guid == guid && image.sprite_path == path && image.sprite_slice_id == slice { return; }
            image.sprite_guid = guid;
            image.sprite_path = path;
            image.sprite_slice_id = slice;
            if let Some(mut pending) = world.get_resource_mut::<ScriptImageSpriteChanges>() {
                pending.0.insert(entity);
            }
        }
        GridColumns(columns) => {
            if let Some(mut layout) = world.get_mut::<crate::UiLayoutGroup>(entity) && let crate::LayoutGroupKind::Grid(grid) = &mut layout.kind {
                grid.constraint = if columns == 0 { crate::GridConstraint::Flexible } else { crate::GridConstraint::FixedColumnCount(columns) };
            }
        }
        GridSpacing(spacing) => {
            if let Some(mut layout) = world.get_mut::<crate::UiLayoutGroup>(entity) && let crate::LayoutGroupKind::Grid(grid) = &mut layout.kind {
                grid.spacing = spacing;
            }
        }
        CanvasInputEnabled(enabled) if world.get::<UiCanvas>(entity).is_some() => {
            world.entity_mut(entity).entry::<ScriptCanvasState>().or_default().into_mut().input_enabled = enabled;
        }
        CanvasModal(panel) if world.get::<UiCanvas>(entity).is_some() && panel.is_none_or(|panel| is_canvas_descendant(world, panel, entity)) => {
            world.entity_mut(entity).entry::<ScriptCanvasState>().or_default().into_mut().modal = panel;
            if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { input.consume_edges(); }
        }
        CanvasFocus(target) if world.get::<UiCanvas>(entity).is_some() && target.is_none_or(|target| is_canvas_descendant(world, target, entity)) => {
            world.entity_mut(entity).entry::<ScriptCanvasState>().or_default().into_mut().focus_request = Some(target);
        }
        _ => {}
    }
}

fn is_canvas_descendant(world: &World, mut entity: Entity, canvas: Entity) -> bool {
    for _ in 0..world.entities().len() {
        let Some(parent) = world.get::<ParentEntity>(entity) else { return false; };
        if parent.0 == canvas { return true; }
        if world.get::<UiCanvas>(parent.0).is_some() { return false; }
        entity = parent.0;
    }
    false
}
