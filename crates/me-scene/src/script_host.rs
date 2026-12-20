//! Authored scene access shared by the Editor and Player script sessions.

use crate::{DropdownOption, SceneName, UiButton, UiCanvas, UiDropdown, UiImage, UiSlider, UiText, UiToggle, animation_2d::AnimationRuntime2D, normalize_dropdown_value, normalize_slider, record_keys::record_id};
use me_base::Vec2;
#[cfg(not(target_arch = "wasm32"))]
use me_audio::{AudioEngine, AudioSource, MixerCurve, MixerGroupId, MixerGroupRef};
#[cfg(not(target_arch = "wasm32"))]
use me_base::AssetGuid;
use me_ecs::{DetectChangesMut, Entity, ParentEntity, World};
use me_physics::{OneWayPlatform2D, FixedJoint2D, HingeJoint2D, JointKind2D, PhysicsEventKind, PhysicsEvents2D, PhysicsWorld2D, RigidBody2D, RuntimeBodyBinding, effective_joint_gizmo_2d};
use me_render::{Light2D, Light2DKind, SpriteRenderer};
use me_script::localization_api::{BindingWrite, Param};
use me_script::{ScriptFixedRect, CanvasControlCommand, CanvasControlValue, CanvasValueChange, ScriptBodyMotion2D, ScriptCanvasState, ScriptFixedJoint2D, ScriptGameInput, ScriptHingeJoint2D, ScriptHostAdapter, ScriptImageFillPatch, ScriptImageFillState, ScriptOneWaySupport2D, ScriptRuntimeCommand};
#[cfg(not(target_arch = "wasm32"))]
use me_script::{ScriptAudioCommand, ScriptAudioCurve, ScriptAudioGroup, ScriptVoice, ScriptVoiceAction, ScriptVoiceState};

mod drag_drop;
mod physics_3d;
mod joints_3d;
mod snapshot_access;
mod virtual_list;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod audio_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod ignore_collision_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod point_velocity_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod image_sprite_tests;

pub struct SceneScriptHost;

/// An opt-in queue for renderers that cache the scene's initial Canvas Sprite bindings.
#[derive(Default, me_ecs::Resource)]
pub struct ScriptImageSpriteChanges(pub std::collections::BTreeSet<Entity>);

impl SceneScriptHost {
    pub fn invalidate_deactivated_particle_targets(world: &mut World, entity: Entity) {
        for emitter in crate::transaction::particle_2d_transaction::emitters_under(world, entity) {
            me_vfx::invalidate_particle_script_emit_target_2d(world, emitter);
        }
    }
    pub fn reset_canvas_drop_counts(world: &mut World) { world.remove_resource::<drag_drop::CanvasDropRuntimeCounts>(); }

    pub fn publish_canvas_drop_count(world: &mut World, zone: Entity, count: u32) {
        world.get_resource_or_insert_with(drag_drop::CanvasDropRuntimeCounts::default).0.insert(zone, count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasGroup;
    use me_ecs::{LocalTransform, SceneActive, WorldTransform};
    use me_physics::Collider2D;
    use me_script::{CanvasGroupState, CanvasGroupWrite};

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn one_shot_2d_checks_source_and_parent_again_at_commit() {
        let host = SceneScriptHost;
        let mut world = World::new();
        let parent = world.spawn(SceneActive(true)).id();
        let actor = world.spawn((AudioSource { spatial: false, ..Default::default() }, ParentEntity(parent))).id();
        world.insert_non_send(AudioEngine::new_headless());
        assert!(host.audio_clip_duration_2d(&world, actor).is_none());
        world.get_mut::<AudioSource>(actor).unwrap().clip = me_audio::AudioClipRef::BuiltIn("beep".into());
        assert!(host.audio_clip_duration_2d(&world, actor).is_some());
        world.get_mut::<SceneActive>(parent).unwrap().0 = false;
        assert!(host.audio_clip_duration_2d(&world, actor).is_none());
        let play = ScriptAudioCommand::PlayOneShot2D(actor, 0.5);
        host.apply_audio_command(&mut world, play.clone());
        let mut samples = [0.0; 1200];
        let render = |world: &mut World, samples: &mut [f32]| {
            world.get_non_send_mut::<AudioEngine>().unwrap().render_mock_into(samples);
            samples.iter().fold(0_f32, |v, sample| v.max(sample.abs()))
        };
        assert_eq!(render(&mut world, &mut samples), 0.0);
        world.get_mut::<SceneActive>(parent).unwrap().0 = true;
        host.apply_audio_command(&mut world, play);
        assert!(render(&mut world, &mut samples) > 0.05);
        world.get_mut::<AudioSource>(actor).unwrap().spatial = true;
        assert!(host.audio_clip_duration_2d(&world, actor).is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn controlled_2d_binds_source_only_at_play_and_tracks_native_completion() {
        let host = SceneScriptHost;
        let mut world = World::new();
        let parent = world.spawn(SceneActive(false)).id();
        let source = world.spawn((AudioSource {
            spatial: false, clip: me_audio::AudioClipRef::BuiltIn("beep".into()), ..Default::default()
        }, ParentEntity(parent))).id();
        world.insert_non_send(AudioEngine::new_headless());
        let vm = std::sync::Arc::new(());
        let key = ScriptVoice { owner: std::sync::Arc::downgrade(&vm), slot: 1 };
        let send = |world: &mut World, action| host.apply_audio_command(world, ScriptAudioCommand::Voice2D(key.clone(), action));
        use ScriptVoiceAction::*;
        send(&mut world, Play(source, 0.9, true));
        assert_eq!(host.audio_voice_state(&world, &key), ScriptVoiceState::Stopped);
        world.get_mut::<SceneActive>(parent).unwrap().0 = true;
        send(&mut world, Play(source, 0.9, true));
        assert_eq!(host.audio_voice_state(&world, &key), ScriptVoiceState::Playing);
        send(&mut world, Pause);
        world.get_non_send_mut::<AudioEngine>().unwrap().advance_mock(1.0);
        assert_eq!(host.audio_voice_state(&world, &key), ScriptVoiceState::Paused);
        send(&mut world, Resume);
        send(&mut world, Update(0.4, false));
        assert_eq!(host.audio_voice_state(&world, &key), ScriptVoiceState::Playing);
        world.get_non_send_mut::<AudioEngine>().unwrap().advance_mock(1.0);
        assert_eq!(host.audio_voice_state(&world, &key), ScriptVoiceState::Stopped);
        send(&mut world, Play(source, 1.0, true));
        world.get_mut::<SceneActive>(parent).unwrap().0 = false;
        send(&mut world, Stop);
        assert_eq!(host.audio_voice_state(&world, &key), ScriptVoiceState::Stopped);
    }

    #[test]
    fn scene_node_api_text_color_reads_ui_text_independently_of_ui_image() {
        let mut world = World::new();
        let host = SceneScriptHost;
        let node = world.spawn(UiImage::default()).id();
        assert_eq!(host.get_text_color(&world, node), None);
        world.entity_mut(node).insert(UiText { color: [0.25, 0.5, 0.75, 0.375], ..Default::default() });
        assert_eq!(host.get_text_color(&world, node), Some([0.25, 0.5, 0.75, 0.375]));
        let tint = [0.1, 0.2, 0.3, 0.0];
        host.apply_runtime_command(&mut world, node, ScriptRuntimeCommand::TextColor(tint));
        assert_eq!(world.get::<UiText>(node).unwrap().color, tint);
        assert_eq!(host.get_text_color(&world, node), Some(tint));
        assert_eq!(world.get::<UiImage>(node).unwrap().color, UiImage::default().color);
    }

    #[test]
    fn scene_node_api_image_color_reads_local_tint_and_preserves_zero_alpha() {
        let mut world = World::new();
        let host = SceneScriptHost;
        let node = world.spawn(LocalTransform::IDENTITY).id();
        assert_eq!(host.get_image_color(&world, node), None);
        world.entity_mut(node).insert(UiImage { color: [-0.5, 1.25, f32::NAN, 0.375], ..Default::default() });
        assert_eq!(host.get_image_color(&world, node), Some([0.0, 1.0, 1.0, 0.375]));
        let tint = [0.25, 0.5, 0.75, 0.0];
        host.apply_runtime_command(&mut world, node, ScriptRuntimeCommand::ImageColor(tint));
        assert_eq!(host.get_image_color(&world, node), Some(tint));
    }

    #[test]
    fn fixed_rect_preserves_anchored_position_and_skips_stretched_axes() {
        let mut world = World::new();
        let host = SceneScriptHost;
        let node = world.spawn(LocalTransform::IDENTITY).id();
        let value = ScriptFixedRect::new([0.0, 240.0, 1.0, 0.0]).unwrap();
        assert_eq!(host.get_fixed_rect(&world, node), None);
        assert!(!host.set_fixed_rect(&mut world, node, value));

        let rect = crate::RectTransform {
            anchor_min: [0.25, 1.0], anchor_max: [0.25, 1.0],
            anchored_position: [-12.0, 35.0], rotation_degrees: 40.0, ..Default::default()
        };
        world.entity_mut(node).insert(rect);
        assert_eq!(host.get_fixed_rect(&world, node).unwrap().components(), [100.0, 100.0, 0.5, 0.5]);
        assert!(host.set_fixed_rect(&mut world, node, value));
        assert!(!host.set_fixed_rect(&mut world, node, value));
        assert_eq!(host.get_fixed_rect(&world, node), Some(value));
        assert_eq!(*world.get::<crate::RectTransform>(node).unwrap(), crate::RectTransform {
            size_delta: [0.0, 240.0], pivot: [1.0, 0.0], ..rect
        });
        assert_eq!(*world.get::<LocalTransform>(node).unwrap(), LocalTransform::IDENTITY);

        for anchor_max in [[1.0, 1.0], [0.25, 0.5]] {
            let stretched = crate::RectTransform { anchor_max, ..rect };
            world.entity_mut(node).insert(stretched);
            assert_eq!(host.get_fixed_rect(&world, node), None);
            assert!(!host.set_fixed_rect(&mut world, node, value));
            assert_eq!(*world.get::<crate::RectTransform>(node).unwrap(), stretched);
        }
    }

    #[test]
    fn scene_node_api_rect_rotation_changes_only_canvas_angle() {
        let mut world = World::new();
        let host = SceneScriptHost;
        let node = world.spawn(LocalTransform::IDENTITY).id();
        assert_eq!(host.get_rect_rotation(&world, node), None);
        assert!(!host.set_rect_rotation(&mut world, node, 45.0));
        let rect = crate::RectTransform { anchored_position: [-12.0, 7.0], rotation_degrees: 15.0, ..Default::default() };
        world.entity_mut(node).insert(rect);
        assert_eq!(host.get_rect_rotation(&world, node), Some(15.0));
        assert!(host.set_rect_rotation(&mut world, node, -450.0));
        assert!(!host.set_rect_rotation(&mut world, node, -450.0));
        assert_eq!(*world.get::<crate::RectTransform>(node).unwrap(), crate::RectTransform { rotation_degrees: -450.0, ..rect });
        assert_eq!(*world.get::<LocalTransform>(node).unwrap(), LocalTransform::IDENTITY);
    }

    #[test]
    fn scene_node_api_anchored_position_changes_only_rect_offset() {
        let mut world = World::new();
        let host = SceneScriptHost;
        let node = world.spawn(LocalTransform::IDENTITY).id();
        let position = [-18.5, 74.0];
        assert_eq!(host.get_anchored_position(&world, node), None);
        assert!(!host.set_anchored_position(&mut world, node, position));
        let rect = crate::RectTransform { pivot: [0.25, 0.5], rotation_degrees: 15.0, ..Default::default() };
        world.entity_mut(node).insert(rect);
        assert!(host.set_anchored_position(&mut world, node, position));
        assert!(!host.set_anchored_position(&mut world, node, position));
        assert_eq!(host.get_anchored_position(&world, node), Some(position));
        assert_eq!(*world.get::<crate::RectTransform>(node).unwrap(), crate::RectTransform { anchored_position: position, ..rect });
        assert_eq!(*world.get::<LocalTransform>(node).unwrap(), LocalTransform::IDENTITY);
    }

    #[test]
    fn one_way_runtime_commands_apply_and_revalidate_live_scene() {
        use ScriptRuntimeCommand::{AllowOneWayPassThrough2D, ClearOneWayPassThrough2D};
        let mut world = World::new();
        world.insert_resource(PhysicsWorld2D::default());
        let host = SceneScriptHost;
        let actor = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, Collider2D::default())).id();
        let parent = world.spawn(SceneActive(true)).id();
        let platform = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, Collider2D::default(), OneWayPlatform2D::default(), ParentEntity(parent))).id();
        let accepts = |world: &World| world.resource::<PhysicsWorld2D>().is_one_way_pass_through_active(platform, actor);
        let request = |world: &mut World| host.apply_runtime_command(world, actor, AllowOneWayPassThrough2D { platform: Some(platform), duration_sec: 0.0 });
        assert_eq!(host.one_way_support_2d(&world, actor), ScriptOneWaySupport2D::Actor);
        assert_eq!(host.one_way_support_2d(&world, platform), ScriptOneWaySupport2D::Platform);
        request(&mut world);
        assert!(accepts(&world));
        host.apply_runtime_command(&mut world, actor, ClearOneWayPassThrough2D);
        assert!(!accepts(&world));

        world.get_mut::<Collider2D>(actor).unwrap().is_sensor = true;
        request(&mut world);
        assert!(!accepts(&world));
        world.get_mut::<Collider2D>(actor).unwrap().is_sensor = false;
        world.get_mut::<OneWayPlatform2D>(platform).unwrap().enabled = false;
        request(&mut world);
        assert!(!accepts(&world));
        world.get_mut::<OneWayPlatform2D>(platform).unwrap().enabled = true;
        world.get_mut::<SceneActive>(parent).unwrap().0 = false;
        request(&mut world);
        assert!(!accepts(&world));

        assert!(world.despawn(platform));
        let replacement = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, Collider2D::default(), OneWayPlatform2D::default())).id();
        request(&mut world);
        let physics = world.resource::<PhysicsWorld2D>();
        assert!(!physics.is_one_way_pass_through_active(platform, actor));
        assert!(!physics.is_one_way_pass_through_active(replacement, actor));
    }

    #[test]
    fn sorting_group_adapter_updates_only_attached_components_and_tracks_actual_changes() {
        use me_render::SortingGroup;
        use me_script::{SortingGroupState, SortingGroupWrite};

        let mut world = World::new();
        let group = world.spawn(SortingGroup::default()).id();
        let plain = world.spawn_empty().id();
        let stale = world.spawn(SortingGroup::default()).id();
        assert!(world.despawn(stale));
        let host = SceneScriptHost;

        assert_eq!(host.get_sorting_group(&world, group), Some(SortingGroupState { enabled: true, sorting_layer: "Default".into(), order_in_layer: 0, sort_at_root: false }));
        assert_eq!(host.apply_sorting_group(&mut world, group, SortingGroupWrite::Enabled(false)), Some(true));
        assert_eq!(host.apply_sorting_group(&mut world, group, SortingGroupWrite::Layer(" 未知层 ".into())), Some(true));
        assert_eq!(host.apply_sorting_group(&mut world, group, SortingGroupWrite::Order(i32::MIN)), Some(true));
        assert_eq!(host.apply_sorting_group(&mut world, group, SortingGroupWrite::SortAtRoot(true)), Some(true));
        assert_eq!(host.get_sorting_group(&world, group), Some(SortingGroupState { enabled: false, sorting_layer: " 未知层 ".into(), order_in_layer: i32::MIN, sort_at_root: true }));

        world.clear_trackers();
        assert_eq!(host.apply_sorting_group(&mut world, group, SortingGroupWrite::Order(i32::MIN)), Some(false));
        assert_eq!(world.query_filtered::<Entity, me_ecs::Changed<SortingGroup>>().iter(&world).count(), 0);
        for entity in [plain, stale] {
            assert_eq!(host.apply_sorting_group(&mut world, entity, SortingGroupWrite::Order(5)), None);
            assert!(host.get_sorting_group(&world, entity).is_none());
        }
    }

    #[test]
    fn canvas_group_adapter_normalizes_attached_group_and_preserves_noop_change_tick() {
        let mut world = World::new();
        let group = world.spawn(CanvasGroup { alpha: -0.0, ..CanvasGroup::default() }).id();
        let plain = world.spawn_empty().id();
        let host = SceneScriptHost;
        assert_eq!(host.get_canvas_group(&world, group).unwrap().alpha.to_bits(), (-0.0_f32).to_bits());
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(-0.0)), Some(true));
        assert_eq!(host.get_canvas_group(&world, group).unwrap().alpha.to_bits(), 0);
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(-f64::MAX as f32)), Some(false));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(f64::MAX as f32)), Some(true));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Interactable(false)), Some(true));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::BlocksRaycasts(false)), Some(true));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::IgnoreParentGroups(true)), Some(true));
        assert_eq!(host.get_canvas_group(&world, group), Some(CanvasGroupState { alpha: 1.0, interactable: false, blocks_raycasts: false, ignore_parent_groups: true }));
        world.clear_trackers();
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(2.0)), Some(false));
        assert_eq!(world.query_filtered::<Entity, me_ecs::Changed<CanvasGroup>>().iter(&world).count(), 0);
        assert_eq!(host.apply_canvas_group(&mut world, plain, CanvasGroupWrite::Alpha(0.2)), None);
        assert!(host.get_canvas_group(&world, plain).is_none());
    }

    #[test]
    fn joint_2d_adapter_validates_bindings_and_reads_live_physics() {
        use crate::record_keys::SceneRecordId;
        use me_base::{Quat, Vec3};
        use me_ecs::LocalTransform;
        use me_physics::{BodyKind, PhysicsPlugin, PhysicsSettings2D, reset_physics_2d, sync_bodies_and_colliders_2d};
        use ScriptRuntimeCommand::*;

        let mut app = me_app::App::new();
        app.add_plugin(PhysicsPlugin);
        let world = &mut app.world;
        reset_physics_2d(world, PhysicsSettings2D { gravity: [0.0; 2] });
        let host = SceneScriptHost;
        let body = world.spawn((SceneRecordId(42), RigidBody2D { kind: BodyKind::Fixed, ..Default::default() })).id();
        let fixed = world.spawn((FixedJoint2D::default(), LocalTransform::from_trs(Vec3::X, Quat::from_rotation_z(0.5), Vec3::ONE))).id();
        let binding = RuntimeBodyBinding::Entity { entity: body, stable_id: 42 };
        let hinge = world.spawn((HingeJoint2D { connected_body: binding, ..Default::default() },
            RigidBody2D { angular_velocity: 0.75, ..Default::default() }, LocalTransform::from_trs(Vec3::Y, Quat::from_rotation_z(-0.5), Vec3::ONE))).id();

        host.apply_runtime_command(world, fixed, FixedJointConnectedBody(Some((body, 43))));
        assert_eq!(world.get::<FixedJoint2D>(fixed).unwrap().connected_body, RuntimeBodyBinding::Unassigned);
        host.apply_runtime_command(world, fixed, FixedJointConnectedBody(Some((body, 42))));
        assert_eq!(world.get::<FixedJoint2D>(fixed).unwrap().connected_body, binding);
        let pending = host.get_fixed_joint_2d(world, fixed).unwrap();
        assert_eq!(pending.connected_entity, Some(body));
        assert!((pending.local_anchor_b[0] - 1.0).abs() < 1e-5);
        assert!((pending.reference_angle_deg - 0.5_f32.to_degrees()).abs() < 1e-4);
        assert!(!pending.is_active);
        assert!(host.get_hinge_joint_2d(world, hinge).unwrap().current_angle_deg.is_none());

        host.apply_runtime_command(world, hinge, HingeJointLimits { enabled: true, min_deg: -60.0, max_deg: 60.0 });
        host.apply_runtime_command(world, hinge, HingeJointMotor { enabled: true, speed_deg: 15.0, max_torque: 9.0 });
        sync_bodies_and_colliders_2d(world);
        assert!(host.get_fixed_joint_2d(world, fixed).unwrap().is_active);
        let active = host.get_hinge_joint_2d(world, hinge).unwrap();
        assert!(active.joint.is_active && active.use_limits && active.use_motor);
        assert_eq!((active.min_angle_deg, active.max_angle_deg, active.motor_speed_deg, active.max_torque), (-60.0, 60.0, 15.0, 9.0));
        assert!((active.current_angle_deg.unwrap() - (-0.5_f32).to_degrees()).abs() < 1e-4);
        assert!((active.current_speed_deg.unwrap() - 0.75_f32.to_degrees()).abs() < 1e-4);

        host.apply_runtime_command(world, fixed, FixedJointConnectedBody(None));
        host.apply_runtime_command(world, hinge, HingeJointEnabled(false));
        sync_bodies_and_colliders_2d(world);
        assert!(!host.get_fixed_joint_2d(world, fixed).unwrap().is_active);
        let inactive = host.get_hinge_joint_2d(world, hinge).unwrap();
        assert!(!inactive.joint.is_active && inactive.current_angle_deg.is_none() && inactive.current_speed_deg.is_none());
        assert!(world.despawn(body));
        host.apply_runtime_command(world, fixed, FixedJointConnectedBody(Some((body, 42))));
        assert_eq!(world.get::<FixedJoint2D>(fixed).unwrap().connected_body, RuntimeBodyBinding::Unassigned);
        assert!(host.get_hinge_joint_2d(world, hinge).unwrap().joint.connected_entity.is_none());
    }
}

impl ScriptHostAdapter for SceneScriptHost {
    fn snapshot_access(&self, world: &World, archetype: &bevy_ecs::archetype::Archetype) -> me_script::ScriptSnapshotAccess {
        snapshot_access::fields(world, archetype)
    }

    fn get_animation_run(&self, world: &World, entity: Entity) -> Option<me_script::ScriptAnimationRun> {
        let player = world.get::<crate::AnimationPlayer2D>(entity)?;
        world.get_resource::<AnimationRuntime2D>()?.tracked_run(entity, player)
    }
    fn get_collider_ref_2d(&self, world: &World, entity: Entity) -> Option<String> {
        Some(world.get_resource::<PhysicsWorld2D>()?.get_collider_ref_2d(world, entity)?.to_token())
    }

    fn ignore_collision_2d(&self, world: &World, a: &str, b: &str, ignore: bool) -> bool {
        let (Some(a), Some(b)) = (me_physics::ColliderRef2D::from_token(a), me_physics::ColliderRef2D::from_token(b)) else { return false; };
        world.get_resource::<PhysicsWorld2D>().is_some_and(|physics| physics.ignore_collision_2d(world, a, b, ignore))
    }

    fn check_particle_emit_2d(&self, world: &World, target: Entity, staged: usize) -> Result<me_vfx::ParticleScriptEmitTarget2D, me_vfx::ParticleScriptEmitResult2D> {
        me_vfx::check_particle_script_emit_2d(world, target, staged)
    }

    fn commit_particle_emit_2d(&self, world: &mut World, entity: Entity, target: me_vfx::ParticleScriptEmitTarget2D, count: u32) {
        me_vfx::commit_particle_script_emit_2d(world, entity, target, count);
    }

    fn entity_deactivated(&self, world: &mut World, entity: Entity) {
        Self::invalidate_deactivated_particle_targets(world, entity);
    }
    fn is_canvas(&self, world: &World, entity: Entity) -> bool { world.get::<UiCanvas>(entity).is_some() }

    fn navigation_mesh(&self, world: &World) -> Option<std::sync::Arc<me_nav::NavMesh3D>> {
        crate::navigation::registry::published_navigation(world).mesh
    }

    fn navigation_links(&self, world: &World) -> std::sync::Arc<[me_nav::NavLinkEdge3D]> {
        crate::navigation::registry::published_navigation(world).edges
    }

    fn navigation_agent(&self, world: &World, entity: Entity) -> Option<me_script::ScriptAgentStatus3D> {
        let agent = world.get::<crate::NavAgent3D>(entity)?;
        let runtime = world.get::<crate::NavAgentRuntime3D>(entity);
        let mut status = me_script::ScriptAgentStatus3D { enabled: agent.enabled, state: crate::AgentState::Stopped, path_status: None,
            has_path: false, velocity: [0.0; 3], speed: 0.0, remaining_distance: 0.0, destination: None, waypoint_count: 0, current_waypoint_index: 0 };
        if let Some(runtime) = runtime {
            status.state = runtime.state;
            status.path_status = runtime.last_path_status;
            status.has_path = !runtime.waypoints.is_empty();
            status.velocity = runtime.velocity.to_array();
            status.speed = runtime.current_speed;
            status.remaining_distance = runtime.remaining_distance;
            status.destination = runtime.destination.map(|goal| goal.to_array());
            status.waypoint_count = runtime.waypoints.len() as u32;
            status.current_waypoint_index = if status.has_path { (runtime.current_segment + 1).min(runtime.waypoints.len() - 1) as u32 } else { 0 };
        }
        Some(status)
    }

    fn prepare_navigation_3d(&self, world: &mut World, project: &std::path::Path, editor: bool) {
        crate::navigation::begin_navigation_play(world, project, editor);
    }

    fn teardown_navigation_3d(&self, world: &mut World) { crate::navigation::end_navigation_play(world); }

    fn virtual_list_count(&self, world: &World, list: Entity) -> Option<usize> { virtual_list::count(world, list) }
    fn virtual_list_keys(&self, world: &World, list: Entity) -> Option<std::collections::HashSet<String>> { virtual_list::keys(world, list) }
    fn virtual_row_identity(&self, world: &World, target: Entity) -> Option<me_script::virtual_list_api::ScriptVirtualRowIdentity> { virtual_list::identity(world, target) }
    fn find_virtual_row_child(&self, world: &World, row: Entity, name: &str) -> Option<Entity> { virtual_list::find_child(world, row, name) }
    fn apply_virtual_list(&self, world: &mut World, list: Entity, command: me_script::virtual_list_api::VirtualListCommand) -> bool { virtual_list::apply(world, list, command) }
    fn virtual_row_password_mask(&self, world: &World, control: Entity, text: &str) -> Option<String> { virtual_list::password_mask(world, control, text) }
    fn get_drag_source(&self, world: &World, entity: Entity) -> Option<me_script::ScriptDragSourceState> { drag_drop::source(world, entity) }
    fn get_drop_zone(&self, world: &World, entity: Entity) -> Option<me_script::ScriptDropZoneState> { drag_drop::zone(world, entity) }
    fn apply_canvas_drag(&self, world: &mut World, entity: Entity, write: me_script::ScriptCanvasDragWrite) -> bool { drag_drop::write(world, entity, write) }

    #[cfg(not(target_arch = "wasm32"))]
    fn resolve_audio_group(&self, world: &World, key: &str) -> Option<ScriptAudioGroup> {
        let group = world.get_non_send::<AudioEngine>()?.mixer_group(key)?;
        Some(ScriptAudioGroup { id: group.id.0, name: group.name_hint })
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn audio_group_state(&self, world: &World, id: AssetGuid) -> Option<(f32, bool)> {
        let engine = world.get_non_send::<AudioEngine>()?;
        let id = MixerGroupId(id);
        Some((engine.mixer_group_volume(id)?, engine.mixer_group_muted(id)?))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn resolve_audio_snapshot(&self, world: &World, key: &str) -> Option<AssetGuid> {
        let (id, _) = world.get_non_send::<AudioEngine>()?.mixer_snapshot(key)?;
        Some(id.0)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn active_audio_snapshot(&self, world: &World) -> Option<(String, AssetGuid, bool)> {
        let engine = world.get_non_send::<AudioEngine>()?;
        let (id, name) = engine.active_mixer_snapshot();
        Some((name.into(), id.0, engine.is_snapshot_transitioning()))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn audio_source_group(&self, world: &World, entity: Entity) -> Option<Option<AssetGuid>> {
        Some(world.get::<AudioSource>(entity)?.output_group.as_ref().map(|group| group.id.0))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn audio_clip_duration_2d(&self, world: &World, entity: Entity) -> Option<f64> {
        let source = world.get::<AudioSource>(entity)?;
        if source.spatial || !crate::audio_listener::listener_hierarchy_active(world, entity) { return None; }
        world.get_non_send::<AudioEngine>()?.source_clip_duration(source)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn audio_voice_state(&self, world: &World, key: &ScriptVoice) -> ScriptVoiceState {
        let state = world.get_non_send::<AudioEngine>()
            .and_then(|engine| engine.controlled_voice(&key.owner, key.slot));
        match state {
            Some((_, me_audio::PlaybackState::Playing)) => ScriptVoiceState::Playing,
            Some((_, me_audio::PlaybackState::Paused)) => ScriptVoiceState::Paused,
            _ => ScriptVoiceState::Stopped,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn apply_audio_command(&self, world: &mut World, command: ScriptAudioCommand) {
        if let ScriptAudioCommand::SetSourceGroup(entity, group) = command {
            let next = group.map(|group| MixerGroupRef { id: MixerGroupId(group.id), name_hint: group.name });
            if let Some(mut source) = world.get_mut::<AudioSource>(entity) && source.output_group != next { source.output_group = next; }
            return;
        }
        let shot = if let ScriptAudioCommand::PlayOneShot2D(entity, _)
            | ScriptAudioCommand::Voice2D(_, ScriptVoiceAction::Play(entity, ..)) = &command {
            if self.audio_clip_duration_2d(world, *entity).is_none() { return; }
            world.get::<AudioSource>(*entity).cloned()
        } else { None };
        let Some(mut engine) = world.get_non_send_mut::<AudioEngine>() else { return; };
        let result = match command {
            ScriptAudioCommand::PlayOneShot2D(_, gain) => {
                let Some(source) = shot else { return; };
                if gain == 0.0 || source.volume == 0.0 { return; }
                engine.play_one_shot_2d(&source, gain).map(|_| ())
            }
            ScriptAudioCommand::Voice2D(key, action) => {
                if let ScriptVoiceAction::Play(_, volume, looping) = action {
                    let Some(source) = shot else { return; };
                    engine.play_controlled_2d(&key.owner, key.slot, &source, volume, looping)
                } else {
                    let Some((id, _)) = engine.controlled_voice(&key.owner, key.slot) else { return; };
                    match action {
                        ScriptVoiceAction::Update(volume, looping) => engine.update_controlled_2d(id, volume, looping),
                        ScriptVoiceAction::Pause => { engine.pause_voice(id); Ok(()) }
                        ScriptVoiceAction::Resume => { engine.resume_voice(id); Ok(()) }
                        ScriptVoiceAction::Stop => { engine.stop_voice(id); Ok(()) }
                        ScriptVoiceAction::Play(..) => unreachable!(),
                    }
                }
            }
            ScriptAudioCommand::SetVolume(id, volume, fade) => engine.set_mixer_group_volume(MixerGroupId(id), volume, fade),
            ScriptAudioCommand::SetMute(id, muted, fade) => engine.set_mixer_group_muted(MixerGroupId(id), muted, fade),
            ScriptAudioCommand::Transition(id, duration, curve) => {
                let curve = match curve { ScriptAudioCurve::Linear => MixerCurve::LinearAmplitude, ScriptAudioCurve::SmoothStep => MixerCurve::SmoothStep, ScriptAudioCurve::EqualPower => MixerCurve::EqualPower };
                engine.transition_to_snapshot(&id.to_string(), duration, curve)
            }
            ScriptAudioCommand::SetSourceGroup(..) => unreachable!("source group handled before borrowing AudioEngine"),
        };
        if let Err(error) = result { tracing::warn!(%error, "validated script audio command failed to commit"); }
    }

    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        world.get::<SceneName>(entity).map(|name| name.0.as_str())
    }

    fn get_anchored_position(&self, world: &World, entity: Entity) -> Option<[f32; 2]> {
        Some(world.get::<crate::RectTransform>(entity)?.anchored_position)
    }

    fn get_fixed_rect(&self, world: &World, entity: Entity) -> Option<ScriptFixedRect> {
        let rect = world.get::<crate::RectTransform>(entity)?;
        if rect.anchor_min != rect.anchor_max { return None; }
        let [width, height] = rect.size_delta;
        let [x, y] = rect.pivot;
        ScriptFixedRect::new([width, height, x, y].map(f64::from))
    }

    fn set_fixed_rect(&self, world: &mut World, entity: Entity, value: ScriptFixedRect) -> bool {
        let Some(mut rect) = world.get_mut::<crate::RectTransform>(entity) else { return false; };
        let [width, height, x, y] = value.components();
        if rect.anchor_min != rect.anchor_max || (rect.size_delta == [width, height] && rect.pivot == [x, y]) {
            return false;
        }
        rect.size_delta = [width, height];
        rect.pivot = [x, y];
        true
    }

    fn get_rect_rotation(&self, world: &World, entity: Entity) -> Option<f32> {
        Some(world.get::<crate::RectTransform>(entity)?.rotation_degrees)
    }

    fn set_rect_rotation(&self, world: &mut World, entity: Entity, degrees: f32) -> bool {
        let Some(mut rect) = world.get_mut::<crate::RectTransform>(entity) else { return false; };
        if !degrees.is_finite() || rect.rotation_degrees == degrees { return false; }
        rect.rotation_degrees = degrees;
        true
    }

    fn set_anchored_position(&self, world: &mut World, entity: Entity, position: [f32; 2]) -> bool {
        let Some(mut rect) = world.get_mut::<crate::RectTransform>(entity) else { return false; };
        if rect.anchored_position == position { return false; }
        rect.anchored_position = position;
        true
    }

    fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> {
        world.get_entity(entity).ok().map(|_| record_id(world, entity))
    }

    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        world.get::<UiText>(entity).map(|text| text.text.as_str())
    }

    fn get_sprite_order(&self, world: &World, entity: Entity) -> Option<i32> {
        world.get::<SpriteRenderer>(entity).map(|sprite| sprite.order_in_layer)
    }

    fn get_sprite_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> {
        world.get::<SpriteRenderer>(entity).map(|sprite| sprite.color)
    }

    fn supports_localization(&self, world: &World, entity: Entity) -> bool { world.get::<UiText>(entity).is_some() }

    fn localization_enabled(&self, world: &World, entity: Entity) -> bool {
        world.get::<crate::LocalizedTextBinding>(entity).is_some_and(|binding| binding.enabled)
    }

    fn apply_localized_text(&self, world: &mut World, entity: Entity, write: BindingWrite) -> bool {
        use crate::{LocalizedParamValue, LocalizedTextBinding};
        if !self.supports_localization(world, entity) { return false; }
        let old = world.get::<LocalizedTextBinding>(entity);
        let mut binding = old.cloned().unwrap_or_default();
        match write {
            BindingWrite::Key(key) => {
                if binding.key != key || key.is_empty() { binding.entry_id = None; }
                binding.key = key;
                binding.enabled = true;
            }
            BindingWrite::Param(name, param) => {
                let value = match param {
                    Param::Text(text) => LocalizedParamValue::Text(text),
                    Param::Int(value) => LocalizedParamValue::Int(value),
                    Param::Float { value, precision } => LocalizedParamValue::Float { value, precision },
                };
                binding.params.insert(name, value);
            }
            BindingWrite::ClearParams => {
                if binding.params.is_empty() { return false; }
                binding.params.clear();
            }
        }
        if old == Some(&binding) { return false; }
        world.entity_mut(entity).insert(binding);
        true
    }

    fn set_text(&self, world: &mut World, entity: Entity, value: String) { crate::localization::set_literal_text(world, entity, value); }

    fn set_sprite_order(&self, world: &mut World, entity: Entity, order: i32) {
        if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.order_in_layer = order; }
    }

    fn set_sprite_color(&self, world: &mut World, entity: Entity, rgba: [f32; 4]) {
        if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.color = rgba; }
    }

    fn get_image_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> {
        Some(crate::normalize_state_color(world.get::<UiImage>(entity)?.color, [1.0; 4]))
    }

    fn get_text_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> {
        Some(crate::normalize_state_color(world.get::<UiText>(entity)?.color, [1.0; 4]))
    }

    fn get_image_fill(&self, world: &World, entity: Entity) -> Option<ScriptImageFillState> {
        let image = world.get::<UiImage>(entity)?;
        Some(ScriptImageFillState { draw_mode: image.draw_mode, fill: image.fill.normalized() })
    }

    fn apply_image_fill(&self, world: &mut World, entity: Entity, patch: ScriptImageFillPatch) -> Option<bool> {
        let image = world.get::<UiImage>(entity)?;
        let before = ScriptImageFillState { draw_mode: image.draw_mode, fill: image.fill };
        let next = patch.apply(before);
        if next == before && next.fill.amount.to_bits() == before.fill.amount.to_bits() { return Some(false); }
        let mut image = world.get_mut::<UiImage>(entity)?;
        image.draw_mode = next.draw_mode;
        image.fill = next.fill;
        Some(true)
    }

    fn get_canvas_group(&self, world: &World, entity: Entity) -> Option<me_script::CanvasGroupState> {
        let group = world.get::<crate::CanvasGroup>(entity)?;
        Some(me_script::CanvasGroupState { alpha: group.alpha, interactable: group.interactable, blocks_raycasts: group.blocks_raycasts, ignore_parent_groups: group.ignore_parent_groups })
    }

    fn apply_canvas_group(&self, world: &mut World, entity: Entity, write: me_script::CanvasGroupWrite) -> Option<bool> {
        let mut group = world.get_mut::<crate::CanvasGroup>(entity)?;
        let mut next = *group;
        use me_script::CanvasGroupWrite;
        match write {
            CanvasGroupWrite::Alpha(value) => next.alpha = value,
            CanvasGroupWrite::Interactable(value) => next.interactable = value,
            CanvasGroupWrite::BlocksRaycasts(value) => next.blocks_raycasts = value,
            CanvasGroupWrite::IgnoreParentGroups(value) => next.ignore_parent_groups = value,
        }
        let next = next.normalized();
        if next == *group && next.alpha.to_bits() == group.alpha.to_bits() { return Some(false); }
        *group = next;
        Some(true)
    }

    fn get_sorting_group(&self, world: &World, entity: Entity) -> Option<me_script::SortingGroupState> {
        let group = world.get::<me_render::SortingGroup>(entity)?;
        Some(me_script::SortingGroupState { enabled: group.enabled, sorting_layer: group.sorting_layer.clone(), order_in_layer: group.order_in_layer, sort_at_root: group.sort_at_root })
    }

    fn apply_sorting_group(&self, world: &mut World, entity: Entity, write: me_script::SortingGroupWrite) -> Option<bool> {
        use me_script::SortingGroupWrite;
        let mut group = world.get_mut::<me_render::SortingGroup>(entity)?;
        match write {
            SortingGroupWrite::Enabled(value) if group.enabled != value => group.enabled = value,
            SortingGroupWrite::Layer(value) if group.sorting_layer != value => group.sorting_layer = value,
            SortingGroupWrite::Order(value) if group.order_in_layer != value => group.order_in_layer = value,
            SortingGroupWrite::SortAtRoot(value) if group.sort_at_root != value => group.sort_at_root = value,
            _ => return Some(false),
        }
        Some(true)
    }

    fn get_slider_value(&self, world: &World, entity: Entity) -> Option<f32> { Some(world.get::<UiSlider>(entity)?.effective_values().effective_value) }

    fn get_toggle_on(&self, world: &World, entity: Entity) -> Option<bool> { Some(world.get::<UiToggle>(entity)?.is_on) }

    fn get_dropdown_value(&self, world: &World, entity: Entity) -> Option<i32> { Some(world.get::<UiDropdown>(entity)?.effective_value()) }

    fn get_body_motion_2d(&self, world: &World, entity: Entity) -> Option<ScriptBodyMotion2D> {
        let body = world.get::<RigidBody2D>(entity)?;
        if !body.enabled || body.kind != me_physics::BodyKind::Dynamic { return None; }
        let physics = world.get_resource::<PhysicsWorld2D>()?;
        let velocity = physics.body_velocity(entity).map_or(body.linear_velocity, |velocity| velocity.to_array());
        Some(ScriptBodyMotion2D { velocity, grounded: physics.body_grounded(entity) })
    }

    fn get_body_mass_properties_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptBodyMassProperties2D> {
        world.get_entity(entity).ok()?;
        let properties = world.get_resource::<PhysicsWorld2D>()?.body_mass_properties(entity)?;
        Some(me_script::ScriptBodyMassProperties2D { mass: properties.mass, local_center_of_mass: properties.local_center_of_mass.to_array(),
            world_center_of_mass: properties.world_center_of_mass.to_array(), inertia: properties.inertia })
    }

    fn get_body_point_velocity_2d(&self, world: &World, entity: Entity, point: [f32; 2], local: bool) -> Option<[f32; 2]> {
        world.get_entity(entity).ok()?;
        let physics = world.get_resource::<PhysicsWorld2D>()?;
        Some(physics.body_point_velocity(entity, Vec2::from_array(point), local)?.to_array())
    }

    fn get_fixed_joint_2d(&self, world: &World, entity: Entity) -> Option<ScriptFixedJoint2D> {
        let joint = world.get::<FixedJoint2D>(entity)?;
        Some(ScriptFixedJoint2D {
            enabled: joint.enabled,
            connected_entity: live_joint_body(world, joint.connected_body),
            collide_connected: joint.collide_connected,
            auto_configure: joint.auto_configure_connected_anchor,
            local_anchor_a: joint.local_anchor_a,
            local_anchor_b: joint.local_anchor_b,
            reference_angle_deg: joint.reference_angle_deg,
            is_active: world.get_resource::<PhysicsWorld2D>().is_some_and(|physics| physics.fixed_joint_handle(entity).is_some()),
        })
    }

    fn get_hinge_joint_2d(&self, world: &World, entity: Entity) -> Option<ScriptHingeJoint2D> {
        let joint = world.get::<HingeJoint2D>(entity)?;
        let physics = world.get_resource::<PhysicsWorld2D>();
        Some(ScriptHingeJoint2D {
            joint: ScriptFixedJoint2D {
                enabled: joint.enabled,
                connected_entity: live_joint_body(world, joint.connected_body),
                collide_connected: joint.collide_connected,
                auto_configure: joint.auto_configure_connected_anchor,
                local_anchor_a: joint.local_anchor_a,
                local_anchor_b: joint.local_anchor_b,
                reference_angle_deg: joint.reference_angle_deg,
                is_active: physics.is_some_and(|physics| physics.hinge_joint_handle(entity).is_some()),
            },
            use_limits: joint.use_limits,
            min_angle_deg: joint.limits.min_angle_deg,
            max_angle_deg: joint.limits.max_angle_deg,
            use_motor: joint.use_motor,
            motor_speed_deg: joint.motor.target_speed_deg,
            max_torque: joint.motor.max_torque,
            current_angle_deg: physics.and_then(|physics| physics.hinge_angle_deg(entity)),
            current_speed_deg: physics.and_then(|physics| physics.hinge_angular_speed_deg(entity)),
        })
    }

    fn get_fixed_joint_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptFixedJoint3D> { joints_3d::fixed(world, entity) }

    fn get_hinge_joint_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptHingeJoint3D> { joints_3d::hinge(world, entity) }

    fn prepare_physics_3d(&self, world: &mut World) { crate::joint_bindings::sync_runtime_3d(world); }

    fn box_cast_2d(&self, world: &World, query: me_script::ScriptBoxCastQuery2D) -> Option<me_script::ScriptBoxCastHit2D> {
        let filter = me_physics::QueryFilter2D { layer_mask: query.layer_mask, include_sensors: query.include_sensors,
            include_solids: query.include_solids, exclude_entity: query.exclude_entity };
        let hit = world.get_resource::<me_physics::PhysicsWorld2D>()?.box_cast(query.origin.into(), query.size.into(), query.angle_degrees,
            query.direction.into(), query.max_distance, filter)?;
        Some(me_script::ScriptBoxCastHit2D { entity: hit.entity, distance: hit.distance, center: hit.center.to_array(), normal: hit.normal.to_array(), is_sensor: hit.is_sensor })
    }

    fn get_contacts_2d(&self, world: &World, entity: Entity, query: me_script::ScriptContactQuery2D) -> Vec<me_script::ScriptContactPoint2D> {
        use me_physics::{ColliderSlot, ContactQuery2D, PhysicsWorld2D};
        use me_script::{ScriptColliderSlot2D, ScriptContactPoint2D};
        let Some(physics) = world.get_resource::<PhysicsWorld2D>() else { return Vec::new(); };
        let self_slot = query.self_slot.map(|slot| match slot {
            ScriptColliderSlot2D::Single => ColliderSlot::Single,
            ScriptColliderSlot2D::Chunk(chunk) => ColliderSlot::Chunk(chunk),
        });
        let script_slot = |slot| match slot {
            ColliderSlot::Single => ScriptColliderSlot2D::Single,
            ColliderSlot::Chunk(chunk) => ScriptColliderSlot2D::Chunk(chunk),
        };
        physics.get_contacts(world, entity, ContactQuery2D { self_slot, other_entity: query.other_entity, layer_mask: query.layer_mask })
            .into_iter().map(|hit| ScriptContactPoint2D { self_entity: hit.self_entity, self_slot: script_slot(hit.self_slot),
                other_entity: hit.other_entity, other_slot: script_slot(hit.other_slot), point: hit.point.to_array(),
                normal: hit.normal.to_array(), separation: hit.separation }).collect()
    }

    fn overlap_capsule_2d(&self, world: &World, query: me_script::ScriptCapsuleOverlapQuery2D) -> Vec<me_script::ScriptCapsuleOverlapHit2D> {
        let Some(physics) = world.get_resource::<me_physics::PhysicsWorld2D>() else { return Vec::new(); };
        let axis = capsule_axis(query.axis);
        let filter = me_physics::QueryFilter2D { layer_mask: query.layer_mask, include_sensors: query.include_sensors,
            include_solids: query.include_solids, exclude_entity: query.exclude_entity };
        physics.overlap_capsule(query.center.into(), query.size.into(), axis, query.angle_degrees, filter).into_iter().map(|hit| {
            let slot = match hit.slot {
                me_physics::ColliderSlot::Single => me_script::ScriptColliderSlot2D::Single,
                me_physics::ColliderSlot::Chunk(chunk) => me_script::ScriptColliderSlot2D::Chunk(chunk),
            };
            me_script::ScriptCapsuleOverlapHit2D { entity: hit.entity, slot, is_sensor: hit.is_sensor }
        }).collect()
    }

    fn capsule_cast_2d(&self, world: &World, query: me_script::ScriptCapsuleCastQuery2D) -> Option<me_script::ScriptCapsuleCastHit2D> {
        let axis = capsule_axis(query.axis);
        let query = query.sweep;
        let filter = me_physics::QueryFilter2D { layer_mask: query.layer_mask, include_sensors: query.include_sensors,
            include_solids: query.include_solids, exclude_entity: query.exclude_entity };
        let hit: me_physics::PhysicsCapsuleCastHit2D = world.get_resource::<me_physics::PhysicsWorld2D>()?.capsule_cast(query.origin.into(), query.size.into(), axis, query.angle_degrees,
            query.direction.into(), query.max_distance, filter)?;
        Some(me_script::ScriptCapsuleCastHit2D { entity: hit.entity, distance: hit.distance, center: hit.center.to_array(), normal: hit.normal.to_array(), is_sensor: hit.is_sensor })
    }

    fn collider_distance_ref_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptColliderDistanceRef2D> {
        let reference = world.get_resource::<me_physics::PhysicsWorld2D>()?.collider_distance_ref(entity)?;
        Some(me_script::ScriptColliderDistanceRef2D::new(reference))
    }

    fn collider_distance_2d(&self, world: &World, a: &me_script::ScriptColliderDistanceRef2D, b: &me_script::ScriptColliderDistanceRef2D) -> me_script::ScriptColliderDistance2D {
        let (Some(physics), Some(&a), Some(&b)) = (world.get_resource::<me_physics::PhysicsWorld2D>(), a.downcast_ref(), b.downcast_ref()) else { return Default::default(); };
        let result = physics.collider_distance(a, b);
        me_script::ScriptColliderDistance2D { is_valid: result.is_valid, is_overlapped: result.is_overlapped, point_a: result.point_a.to_array(),
            point_b: result.point_b.to_array(), normal: result.normal.to_array(), distance: result.distance }
    }

    fn overlap_point_2d(&self, world: &World, query: me_script::ScriptOverlapPointQuery2D) -> Vec<Entity> {
        let filter = me_physics::QueryFilter2D { layer_mask: query.layer_mask, include_sensors: query.include_sensors,
            include_solids: query.include_solids, exclude_entity: query.exclude_entity };
        world.get_resource::<me_physics::PhysicsWorld2D>().map(|physics| physics.intersect_point(query.point.into(), filter)).unwrap_or_default()
    }

    fn raycast_3d(&self, world: &World, query: me_script::ScriptRayQuery3D) -> Option<me_script::ScriptRayHit3D> { physics_3d::raycast(world, query) }

    fn get_collision_mask_3d(&self, world: &World, entity: Entity) -> Option<u32> { physics_3d::mask(world, entity) }

    fn physics_events_3d(&self, world: &World, cursor: &mut me_script::ScriptPhysicsEventCursor3D) -> Vec<me_script::ScriptPhysicsEvent3D> {
        physics_3d::events(world, cursor)
    }

    fn one_way_support_2d(&self, world: &World, entity: Entity) -> ScriptOneWaySupport2D {
        let collider = world.get::<me_physics::Collider2D>(entity);
        let tilemap = world.get::<me_physics::TilemapCollider2D>(entity);
        if (collider.is_none() && tilemap.is_none()) || !world.contains_resource::<PhysicsWorld2D>() || !PhysicsWorld2D::can_allow_one_way_pass_through(world, entity, None, 0.0) {
            return ScriptOneWaySupport2D::Unsupported;
        }
        if world.get::<OneWayPlatform2D>(entity).is_some_and(|platform| platform.enabled) && !collider.is_some_and(|value| value.is_sensor) && !tilemap.is_some_and(|value| value.is_sensor) {
            ScriptOneWaySupport2D::Platform
        } else {
            ScriptOneWaySupport2D::Actor
        }
    }

    fn trigger_enters_2d(&self, world: &World, cursor: &mut usize) -> Vec<(Entity, Entity)> {
        let Some(events) = world.get_resource::<PhysicsEvents2D>() else { return Vec::new(); };
        let start = (*cursor).min(events.triggers.len());
        *cursor = events.triggers.len();
        events.triggers[start..].iter().filter(|event| event.kind == PhysicsEventKind::Enter).map(|event| (event.sensor, event.other)).collect()
    }

    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        use ScriptRuntimeCommand::*;
        match command {
            SetAgentDestination3D { goal, options } => crate::set_agent_destination_3d(world, entity, me_base::Vec3::from_array(goal), options),
            StopAgent3D => crate::stop_nav_agent_3d(world, entity),
            CameraFollow(command) => crate::camera_follow_2d::apply_script_command(world, entity, command),
            SpotLight { inner, outer, color } => {
                if let Some(mut light) = world.get_mut::<me_render::SpotLight>(entity) {
                    *light = me_render::SpotLight { inner_angle_deg: inner, outer_angle_deg: outer, color, ..*light }.normalized();
                }
            }
            CollisionMask3D(mask) => physics_3d::set_mask(world, entity, mask),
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
            AnimatorFloat(name, value) => {
                if let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() && let Some(animator) = runtime.animator_mut(entity) {
                    animator.set_float(&name, value);
                }
            }
            AnimatorBool(name, value) => {
                if let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() && let Some(animator) = runtime.animator_mut(entity) {
                    animator.set_bool(&name, value);
                }
            }
            AnimatorOverrideWeight(weight) => {
                if weight.is_finite() && let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() {
                    runtime.set_override_weight(entity, weight.clamp(0.0, 1.0) as f32);
                }
            }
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

    fn apply_canvas_control(&self, world: &mut World, entity: Entity, command: CanvasControlCommand) -> Vec<CanvasValueChange> {
        let value = match command {
            CanvasControlCommand::SetSliderValue(raw) => {
                let Some(mut slider) = world.get_mut::<UiSlider>(entity) else { return Vec::new(); };
                let old = slider.effective_values().effective_value;
                let value = normalize_slider(slider.min_value, slider.max_value, slider.whole_numbers, raw, slider.step_size).effective_value;
                slider.value = value;
                if (value - old).abs() <= 1e-6 { return Vec::new(); }
                CanvasControlValue::Slider(value)
            }
            CanvasControlCommand::SetToggleOn(is_on) => return crate::toggle_group::set_toggle_on(world, entity, is_on, true).into_iter()
                .map(|change| CanvasValueChange { entity: change.entity, value: CanvasControlValue::Toggle(change.is_on) }).collect(),
            CanvasControlCommand::SetDropdownValue(raw) => {
                let Some(mut dropdown) = world.get_mut::<UiDropdown>(entity) else { return Vec::new(); };
                let old = dropdown.effective_value();
                let index = normalize_dropdown_value(raw, dropdown.options.len());
                dropdown.value = index;
                if index == old { return Vec::new(); }
                CanvasControlValue::Dropdown { index, option_text: dropdown.options.get(index as usize).map_or_else(String::new, |option| option.text.clone()) }
            }
            CanvasControlCommand::SetDropdownOptions(options) => {
                if let Some(mut dropdown) = world.get_mut::<UiDropdown>(entity) {
                    dropdown.options = options.into_iter().map(|option| DropdownOption {
                        text: option.text, interactable: option.interactable, sprite_guid: option.sprite_guid,
                        sprite_path: option.sprite_path, sprite_slice_id: option.sprite_slice_id, localization_key: String::new(),
                    }).collect();
                    dropdown.value = dropdown.effective_value();
                }
                return Vec::new();
            }
        };
        vec![CanvasValueChange { entity, value }]
    }
}

fn live_joint_body(world: &World, binding: RuntimeBodyBinding) -> Option<Entity> {
    let RuntimeBodyBinding::Entity { entity, stable_id } = binding else { return None; };
    (world.get_entity(entity).is_ok() && record_id(world, entity) == stable_id).then_some(entity)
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

fn capsule_axis(axis: me_script::ScriptCapsuleAxis2D) -> me_physics::CapsuleAxis2D {
    match axis {
        me_script::ScriptCapsuleAxis2D::Horizontal => me_physics::CapsuleAxis2D::Horizontal,
        me_script::ScriptCapsuleAxis2D::Vertical => me_physics::CapsuleAxis2D::Vertical,
    }
}
