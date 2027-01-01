//! Deferred runtime command dispatch for `SceneScriptHost`.

use crate::{UiButton, UiCanvas, UiImage, UiText, animation_2d::AnimationRuntime2D};
use me_anim::AnimatorParamValue;
use me_base::{Vec2, Vec3};
use me_ecs::{DetectChangesMut, Entity, ParentEntity, World};
use me_physics::{FixedJoint2D, HingeJoint2D, JointKind2D, PhysicsWorld2D, RuntimeBodyBinding, effective_joint_gizmo_2d};
use me_render::{Light2D, Light2DKind};
use me_script::{ScriptCanvasState, ScriptGameInput, ScriptRuntimeCommand};

use super::{ScriptImageSpriteChanges, joints_3d, live_joint_body, physics_3d};

#[cfg(all(feature = "navigation", not(target_arch = "wasm32")))]
fn update_agent_area_filter(world: &mut World, entity: Entity, update: impl FnOnce(&mut crate::NavAreaFilter3D)) {
    if let Some(mut filter) = crate::nav_agent_area_filter_3d(world, entity) {
        update(&mut filter);
        crate::set_nav_agent_area_filter_3d(world, entity, filter);
    }
}

fn joint_binding(world: &World, entity: Entity, body: Option<(Entity, u64)>) -> Option<RuntimeBodyBinding> {
    let Some((body, stable_id)) = body else { return Some(RuntimeBodyBinding::Unassigned); };
    let binding = RuntimeBodyBinding::Entity { entity: body, stable_id };
    (body != entity && live_joint_body(world, binding).is_some()).then_some(binding)
}

fn set_fixed_joint_body(world: &mut World, entity: Entity, binding: RuntimeBodyBinding) {
    let Some(mut joint) = world.get_mut::<FixedJoint2D>(entity).filter(|joint| joint.connected_body != binding) else { return; };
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

#[cfg(not(target_arch = "wasm32"))]
fn set_hinge_joint_body(world: &mut World, entity: Entity, binding: RuntimeBodyBinding) {
    let Some(mut joint) = world.get_mut::<HingeJoint2D>(entity).filter(|joint| joint.connected_body != binding) else { return; };
    joint.connected_body = binding;
    if joint.auto_configure_connected_anchor && matches!(binding, RuntimeBodyBinding::Entity { .. })
        && let Some(geometry) = effective_joint_gizmo_2d(world, entity, JointKind2D::Hinge)
        && geometry.world_anchor_b.is_some()
    {
        world.get_mut::<HingeJoint2D>(entity).unwrap().local_anchor_b = geometry.local_anchor_b;
    }
}

pub(super) fn get_material_base_color(world: &World, entity: Entity) -> Option<[f32; 4]> {
    let mr = world.get::<me_render::MeshRenderer>(entity)?;
    let Some(mpb) = world.get::<me_render::MaterialPropertyBlock>(entity) else { return Some(mr.base_color); };
    let mut draw = probe_draw(entity, mr.base_color);
    mpb.apply_to_draw(&mut draw);
    Some(draw.base_color)
}

fn probe_draw(entity: Entity, base_color: [f32; 4]) -> me_render::ExtractedMeshDraw {
    me_render::ExtractedMeshDraw {
        entity, stable_id: None, dynamic_occlusion: false, static_occlusion: false,
        mesh_id: 0, model: me_base::Mat4::IDENTITY, base_color,
        metallic_roughness_model: [0.0; 4], emissive: [0.0; 4], uv_scale_offset: [0.0; 4],
        render_flags: [0.0; 4], tex_extra: [0.0; 4], wind_sway: [0.0; 4],
        clearcoat_aniso: [0.0; 4], subsurface_color: [0.0; 4], subsurface_params: [0.0; 4],
        skin: None, morph_weights: Vec::new(), custom_params: [[0.0; 4]; 4],
    }
}

fn mpb_override_pair(entity: Entity, mpb: &me_render::MaterialPropertyBlock) -> (me_render::ExtractedMeshDraw, me_render::ExtractedMeshDraw) {
    let mut a = probe_draw(entity, [0.0; 4]);
    a.metallic_roughness_model = [0.0, 0.25, 0.0, 0.0];
    a.emissive = [0.0; 4];
    a.tex_extra = [0.0; 4];
    a.uv_scale_offset = [0.0; 4];
    let mut b = probe_draw(entity, [1.0; 4]);
    b.metallic_roughness_model = [1.0, 0.75, 0.0, 0.0];
    b.emissive = [1.0, 1.0, 1.0, 0.0];
    b.tex_extra = [0.0, 0.0, 1.0, 0.0];
    b.uv_scale_offset = [1.0; 4];
    mpb.apply_to_draw(&mut a);
    mpb.apply_to_draw(&mut b);
    (a, b)
}

fn apply_material(world: &mut World, entity: Entity, command: me_script::ScriptMaterialCommand) {
    use me_render::{MaterialPropertyBlock, MeshRenderer};
    use me_script::ScriptMaterialCommand::*;
    match command {
        BaseColor(color) => {
            if let Some(mut mr) = world.get_mut::<MeshRenderer>(entity) && mr.base_color != color { mr.base_color = color; }
            if let Some(mut mpb) = world.get_mut::<MaterialPropertyBlock>(entity) {
                let (a, b) = mpb_override_pair(entity, &mpb);
                if a.base_color == b.base_color && a.base_color != color { mpb.set_base_color(color); }
            }
        }
        Metallic(value) => {
            let value = value.clamp(0.0, 1.0);
            if let Some(mut mr) = world.get_mut::<MeshRenderer>(entity) && mr.metallic != value { mr.metallic = value; }
            if let Some(mut mpb) = world.get_mut::<MaterialPropertyBlock>(entity) {
                let (a, b) = mpb_override_pair(entity, &mpb);
                if a.metallic_roughness_model[0] == b.metallic_roughness_model[0] && a.metallic_roughness_model[0] != value { mpb.set_metallic(value); }
            }
        }
        Roughness(value) => {
            let value = value.clamp(0.04, 1.0);
            if let Some(mut mr) = world.get_mut::<MeshRenderer>(entity) && mr.roughness != value { mr.roughness = value; }
            if let Some(mut mpb) = world.get_mut::<MaterialPropertyBlock>(entity) {
                let (a, b) = mpb_override_pair(entity, &mpb);
                if a.metallic_roughness_model[1] == b.metallic_roughness_model[1] && a.metallic_roughness_model[1] != value { mpb.set_roughness(value); }
            }
        }
        Emissive { color, intensity } => {
            let emissive = [color[0] * intensity, color[1] * intensity, color[2] * intensity];
            if let Some(mut mr) = world.get_mut::<MeshRenderer>(entity) && mr.emissive != emissive { mr.emissive = emissive; }
            if let Some(mut mpb) = world.get_mut::<MaterialPropertyBlock>(entity) {
                let (a, b) = mpb_override_pair(entity, &mpb);
                if a.emissive[..3] == b.emissive[..3] && a.emissive[..3] != emissive { mpb.set_emissive(emissive); }
            }
        }
        AlphaCutoff(value) => {
            let value = value.clamp(0.0, 1.0);
            if let Some(mut mr) = world.get_mut::<MeshRenderer>(entity) && mr.alpha_cutoff != value { mr.alpha_cutoff = value; }
            if let Some(mut mpb) = world.get_mut::<MaterialPropertyBlock>(entity) {
                let (a, b) = mpb_override_pair(entity, &mpb);
                if a.tex_extra[2] == b.tex_extra[2] && a.tex_extra[2] != value { mpb.set_alpha_cutoff(value); }
            }
        }
        UvTransform { tiling, offset } => {
            if let Some(mut mr) = world.get_mut::<MeshRenderer>(entity) && (mr.uv_tiling != tiling || mr.uv_offset != offset) {
                mr.uv_tiling = tiling;
                mr.uv_offset = offset;
            }
            if let Some(mut mpb) = world.get_mut::<MaterialPropertyBlock>(entity) {
                let (a, b) = mpb_override_pair(entity, &mpb);
                let target = [tiling[0], tiling[1], offset[0], offset[1]];
                if a.uv_scale_offset == b.uv_scale_offset && a.uv_scale_offset != target { mpb.set_uv_transform(tiling, offset); }
            }
        }
        PropertyFloat { id, value } => {
            if let Ok(mut e) = world.get_entity_mut(entity) {
                e.entry::<MaterialPropertyBlock>().or_default().into_mut().set_float(id.raw(), value);
            }
        }
        PropertyColor { id, value } => {
            if let Ok(mut e) = world.get_entity_mut(entity) {
                e.entry::<MaterialPropertyBlock>().or_default().into_mut().set_color(id.raw(), value);
            }
        }
        PropertyVec4 { id, value } => {
            if let Ok(mut e) = world.get_entity_mut(entity) {
                e.entry::<MaterialPropertyBlock>().or_default().into_mut().set_vec4(id.raw(), value);
            }
        }
        ClearPropertyBlock => {
            if let Ok(mut e) = world.get_entity_mut(entity) && e.contains::<MaterialPropertyBlock>() {
                e.remove::<MaterialPropertyBlock>();
            }
        }
    }
}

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
        #[cfg(feature = "navigation")]
        SetAgentAvoidance3D(settings) => { crate::set_nav_agent_avoidance_3d(world, entity, settings); }
        #[cfg(all(feature = "navigation", not(target_arch = "wasm32")))]
        SetAgentAreaMask3D(mask) => update_agent_area_filter(world, entity, |filter| filter.set_area_mask(mask)),
        #[cfg(all(feature = "navigation", not(target_arch = "wasm32")))]
        SetAgentAreaCost3D { area, cost } => update_agent_area_filter(world, entity, |filter| { filter.set_area_cost(area, cost); }),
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
        Joint2DExtended(command) => super::joints_extended::apply_2d(world, entity, command),
        BodyVelocity2D(velocity) => {
            if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>() { physics.set_body_velocity(entity, Vec2::from_array(velocity)); }
        }
        BodyVelocity3D(velocity) => {
            if let Some(mut physics) = world.get_resource_mut::<me_physics::PhysicsWorld3D>() { physics.set_body_velocity(entity, velocity.into()); }
        }
        AddForce2D(force) => {
            if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>() { physics.apply_force(entity, force.into()); }
        }
        AddForce3D(force) => {
            if let Some(mut physics) = world.get_resource_mut::<me_physics::PhysicsWorld3D>() { physics.apply_force(entity, force.into()); }
        }
        AddImpulse2D(impulse) => {
            if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>() { physics.apply_impulse(entity, impulse.into()); }
        }
        AddImpulse3D(impulse) => {
            if let Some(mut physics) = world.get_resource_mut::<me_physics::PhysicsWorld3D>() { physics.apply_impulse(entity, impulse.into()); }
        }
        Gravity2D(gravity) => me_physics::set_physics_settings_2d(world, me_physics::PhysicsSettings2D { gravity }),
        Gravity3D(gravity) => me_physics::set_physics_settings_3d(world, me_physics::PhysicsSettings3D { gravity }),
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
            if let Some(binding) = joint_binding(world, entity, body) { set_fixed_joint_body(world, entity, binding); }
        }
        #[cfg(not(target_arch = "wasm32"))]
        JointBody2D { fixed, body } => {
            use super::entity_edits::owner;
            if let Some((body, _)) = body
                && (!crate::format::authored_scene_entity(world, body) || owner(world, Some(entity)) != owner(world, Some(body)))
            { return; }
            if let Some(binding) = joint_binding(world, entity, body) {
                if fixed { set_fixed_joint_body(world, entity, binding); } else { set_hinge_joint_body(world, entity, binding); }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        JointCollision2D { fixed: true, collide } => {
            if let Some(mut joint) = world.get_mut::<FixedJoint2D>(entity).filter(|joint| joint.collide_connected != collide) { joint.collide_connected = collide; }
        }
        #[cfg(not(target_arch = "wasm32"))]
        JointCollision2D { fixed: false, collide } => {
            if let Some(mut joint) = world.get_mut::<HingeJoint2D>(entity).filter(|joint| joint.collide_connected != collide) { joint.collide_connected = collide; }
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
        SetAimConstraint3D { joint_path, local_axis, model_target, weight } => {
            let aim = crate::skinning_3d::RigAim3D { joint: crate::RigJointRef3D { path: joint_path }, local_axis: Vec3::from_array(local_axis), target: Vec3::from_array(model_target), weight };
            if let Err(error) = crate::skinning_3d::set_runtime_aim_3d(world, entity, Some(&aim)) { tracing::warn!(?entity, %error, "3D Aim command ignored"); }
        }
        ClearAimConstraint3D => { let _ = crate::skinning_3d::set_runtime_aim_3d(world, entity, None); }
        SetFootIkWeight3D(weight) => crate::skinning_3d::set_runtime_foot_ik_weight_3d(world, entity, weight),
        SetRigConstraintWeight3D { index, weight } => crate::skinning_3d::set_runtime_rig_constraint_weight_3d(world, entity, index, weight),
        AnimationPaused(true) => {
            if let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() { runtime.pause_player(entity); }
        }
        AnimationPaused(false) => {
            if let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() { runtime.resume_player(entity); }
        }
        ReplayAnimation => AnimationRuntime2D::restart_player(world, entity),
        ReplayAnimationTracked(run) => AnimationRuntime2D::restart_tracked_once(world, entity, run),
        PlayTimeline => {
            if let Some(mut director) = world.get_mut::<crate::TimelineDirector>(entity) {
                director.play();
            }
        }
        StopTimeline => {
            if let Some(mut director) = world.get_mut::<crate::TimelineDirector>(entity) {
                director.stop();
            }
        }
        SetTimelineTime(seconds) => {
            if let Some(mut director) = world.get_mut::<crate::TimelineDirector>(entity) {
                director.set_time(seconds);
            }
        }
        LightIntensity2D(intensity) => {
            if let Some(mut light) = world.get_mut::<Light2D>(entity) { light.intensity = intensity; }
        }
        LightOuterRadius2D(radius) => {
            if let Some(mut light) = world.get_mut::<Light2D>(entity)
                && matches!(light.kind, Light2DKind::Point | Light2DKind::Spot)
            {
                light.outer_radius = radius.max(light.inner_radius);
            }
        }
        LightSpotAngles2D { inner_angle_deg, outer_angle_deg } => {
            if let Some(mut light) = world.get_mut::<Light2D>(entity)
                && light.kind == Light2DKind::Spot
                && inner_angle_deg.is_finite()
                && outer_angle_deg.is_finite()
            {
                let outer = outer_angle_deg.clamp(1.0, 360.0);
                light.outer_angle_deg = outer;
                light.inner_angle_deg = inner_angle_deg.clamp(0.0, outer);
            }
        }
        LightShadowSoftness2D(softness) => {
            if let Some(mut light) = world.get_mut::<Light2D>(entity) && softness.is_finite() {
                light.shadow_softness = softness.clamp(0.0, 2.0);
            }
        }
        LightHeight2D(height) => {
            if let Some(mut light) = world.get_mut::<Light2D>(entity) && height.is_finite() {
                light.height = height.clamp(0.05, 256.0);
            }
        }
        RequestReflectionProbeRender => {
            if world.get::<me_render::ReflectionProbe3D>(entity).is_some() {
                world.get_resource_or_insert_with::<super::PendingReflectionProbeRenders>(Default::default).0.push(entity);
            }
        }
        LightShadows2D(enabled) => {
            if let Some(mut light) = world.get_mut::<Light2D>(entity) { light.shadows_enabled = enabled; }
        }
        ButtonInteractable(interactable) => {
            if let Some(mut button) = world.get_mut::<UiButton>(entity) { button.interactable = interactable; }
        }
        MeshRendererEnabled(enabled) => {
            if let Some(mut renderer) = world.get_mut::<me_render::MeshRenderer>(entity) && renderer.enabled != enabled { renderer.enabled = enabled; }
        }
        Material(command) => apply_material(world, entity, command),
        Ui(command) => super::ui_components::apply(world, entity, command),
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

#[cfg(test)]
mod material_tests {
    use super::super::SceneScriptHost;
    use me_ecs::{Changed, Entity, World};
    use me_render::{MaterialPropertyBlock, MeshRenderer};
    use me_script::{ScriptHostAdapter, ScriptMaterialCommand, ScriptRuntimeCommand, property_id_from_name};

    #[test]
    fn material_commands_and_base_color_cover_all_11_apis() {
        let host = SceneScriptHost;
        let mut world = World::new();
        let plain = world.spawn_empty().id();
        let entity = world.spawn(MeshRenderer { base_color: [0.1, 0.2, 0.3, 1.0], ..Default::default() }).id();
        let ghost = world.spawn_empty().id();
        world.despawn(ghost);

        assert_eq!(host.get_material_base_color(&world, plain), None);
        assert_eq!(host.get_material_base_color(&world, entity), Some([0.1, 0.2, 0.3, 1.0]));

        // All 10 commands execute safely against a despawned entity.
        let hit_id = property_id_from_name("HitFlash");
        let tint_id = property_id_from_name("Tint");
        let extra_id = property_id_from_name("Extra");
        for cmd in [
            ScriptMaterialCommand::BaseColor([1.0, 0.0, 0.5, 0.75]),
            ScriptMaterialCommand::Metallic(0.8),
            ScriptMaterialCommand::Roughness(0.35),
            ScriptMaterialCommand::Emissive { color: [1.0, 0.5, 0.25], intensity: 4.0 },
            ScriptMaterialCommand::AlphaCutoff(0.45),
            ScriptMaterialCommand::UvTransform { tiling: [2.0, -3.0], offset: [0.1, 0.2] },
            ScriptMaterialCommand::PropertyFloat { id: hit_id, value: 0.9 },
            ScriptMaterialCommand::PropertyColor { id: tint_id, value: [2.0, 1.5, 0.5, 1.0] },
            ScriptMaterialCommand::PropertyVec4 { id: extra_id, value: [1.0, 2.0, 3.0, 4.0] },
            ScriptMaterialCommand::ClearPropertyBlock,
        ] {
            host.apply_runtime_command(&mut world, ghost, ScriptRuntimeCommand::Material(cmd));
        }

        // Standard MeshRenderer updates.
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::BaseColor([1.0, 0.0, 0.5, 0.75])));
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::Metallic(0.8)));
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::Roughness(0.35)));
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::Emissive { color: [1.0, 0.5, 0.25], intensity: 4.0 }));
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::AlphaCutoff(0.45)));
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::UvTransform { tiling: [2.0, -3.0], offset: [0.1, 0.2] }));

        let mr = *world.get::<MeshRenderer>(entity).unwrap();
        assert_eq!(mr.base_color, [1.0, 0.0, 0.5, 0.75]);
        assert_eq!(mr.metallic, 0.8);
        assert_eq!(mr.roughness, 0.35);
        assert_eq!(mr.emissive, [4.0, 2.0, 1.0]);
        assert_eq!(mr.alpha_cutoff, 0.45);
        assert_eq!(mr.uv_tiling, [2.0, -3.0]);
        assert_eq!(mr.uv_offset, [0.1, 0.2]);
        assert_eq!(host.get_material_base_color(&world, entity), Some([1.0, 0.0, 0.5, 0.75]));

        // No-op write preserves change tick.
        world.clear_trackers();
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::BaseColor([1.0, 0.0, 0.5, 0.75])));
        assert_eq!(world.query_filtered::<Entity, Changed<MeshRenderer>>().iter(&world).count(), 0);

        // MPB overrides take precedence in get_material_base_color and sync when overwritten.
        let mut seeded = MaterialPropertyBlock::new();
        seeded.set_base_color([0.2, 0.3, 0.4, 1.0]);
        world.entity_mut(entity).insert(seeded);
        assert_eq!(host.get_material_base_color(&world, entity), Some([0.2, 0.3, 0.4, 1.0]));

        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::BaseColor([0.9, 0.8, 0.7, 0.6])));
        assert_eq!(world.get::<MeshRenderer>(entity).unwrap().base_color, [0.9, 0.8, 0.7, 0.6]);
        assert_eq!(host.get_material_base_color(&world, entity), Some([0.9, 0.8, 0.7, 0.6]));

        // PropertyFloat / PropertyColor / PropertyVec4 write into MaterialPropertyBlock.
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::PropertyFloat { id: hit_id, value: 0.9 }));
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::PropertyColor { id: tint_id, value: [2.0, 1.5, 0.5, 1.0] }));
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::PropertyVec4 { id: extra_id, value: [1.0, 2.0, 3.0, 4.0] }));

        let mpb = world.get::<MaterialPropertyBlock>(entity).expect("mpb inserted");
        assert!(mpb.has_id_overrides());

        #[cfg(not(target_arch = "wasm32"))]
        {
            use me_asset::surface_shader::{GraphProperty, GraphPropertyKind, PropertyLayout};
            let prop = |name: &str, kind| GraphProperty { name: name.into(), display_name: name.into(), group: String::new(), tooltip: String::new(), exposed: true, kind };
            let layout = PropertyLayout::build(&[
                prop("Tint", GraphPropertyKind::Color([0.0; 4])),
                prop("Extra", GraphPropertyKind::Vec4([0.0; 4])),
                prop("HitFlash", GraphPropertyKind::Float(0.0)),
            ]).unwrap();
            let packed = mpb.pack_custom_params(layout.pack_defaults(), Some(&layout));
            let tint = layout.slot_by_name("Tint").unwrap();
            let extra = layout.slot_by_name("Extra").unwrap();
            let hit = layout.slot_by_name("HitFlash").unwrap();
            assert_eq!(packed[usize::from(tint.vec4_index)], [2.0, 1.5, 0.5, 1.0]);
            assert_eq!(packed[usize::from(extra.vec4_index)], [1.0, 2.0, 3.0, 4.0]);
            assert_eq!(packed[usize::from(hit.vec4_index)][usize::from(hit.component)], 0.9);
        }

        // ClearPropertyBlock removes MPB and restores MeshRenderer base color.
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::ClearPropertyBlock));
        assert!(world.get::<MaterialPropertyBlock>(entity).is_none());
        assert_eq!(host.get_material_base_color(&world, entity), Some([0.9, 0.8, 0.7, 0.6]));

        // Roughness clamps to 0.04..=1.0 to match MaterialPropertyBlock::apply_to_draw.
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::Roughness(0.0)));
        assert_eq!(world.get::<MeshRenderer>(entity).unwrap().roughness, 0.04);
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::Material(ScriptMaterialCommand::Roughness(2.0)));
        assert_eq!(world.get::<MeshRenderer>(entity).unwrap().roughness, 1.0);
    }
}
