use super::*;
use crate::CanvasGroup;
use me_ecs::{LocalTransform, ParentEntity, SceneActive, WorldTransform};
use me_physics::{Collider2D, OneWayPlatform2D};
use me_script::{CanvasGroupState, CanvasGroupWrite};

#[cfg(not(target_arch = "wasm32"))]
#[path = "animator_tests.rs"]
mod animator_tests;

#[test]
fn captured_identity_tracks_scene_components_and_generation() {
    let host = SceneScriptHost;
    let mut world = World::new();
    let entity = world.spawn((SceneName("authored".into()), SceneRecordId(77))).id();
    let check = |world: &World, entity: Entity, name: Option<&str>, stable_id: u64| {
        let row = world.get_entity(entity).unwrap();
        assert_eq!(host.snapshot_entity_name(world, row), name);
        assert_eq!(host.snapshot_entity_stable_id(world, row), Some(stable_id));
    };

    check(&world, entity, Some("authored"), 77);
    world.entity_mut(entity).insert(SceneName("renamed".into())).remove::<SceneRecordId>();
    check(&world, entity, Some("renamed"), entity.to_bits());
    world.entity_mut(entity).insert(SceneRecordId(88)).remove::<SceneName>();
    check(&world, entity, None, 88);

    let replacement = world.try_despawn_no_free(entity).unwrap();
    world.spawn_at(replacement, SceneName("replacement".into())).unwrap();
    assert_eq!(entity.index(), replacement.index());
    assert_ne!(entity.to_bits(), replacement.to_bits());
    assert_eq!(host.entity_stable_id(&world, entity), None);
    check(&world, replacement, Some("replacement"), replacement.to_bits());
}

#[test]
fn snapshot_mass_properties_tracks_the_last_publication() {
    let mut app = me_app::App::new();
    let host = SceneScriptHost;
    assert!(!host.snapshot_may_have_body_mass_properties_2d(&app.world));
    app.add_plugin(me_physics::PhysicsPlugin);
    let body = app.world.spawn((LocalTransform::IDENTITY, RigidBody2D::default(), Collider2D::default())).id();
    assert!(!host.snapshot_may_have_body_mass_properties_2d(&app.world));
    me_physics::sync_bodies_and_colliders_2d(&mut app.world);
    assert!(host.snapshot_may_have_body_mass_properties_2d(&app.world));
    let published = host.get_body_mass_properties_2d(&app.world, body).unwrap();
    app.world.entity_mut(body).remove::<RigidBody2D>();
    assert!(host.snapshot_may_have_body_mass_properties_2d(&app.world));
    assert!(host.get_body_mass_properties_2d(&app.world, body) == Some(published));
    me_physics::sync_bodies_and_colliders_2d(&mut app.world);
    assert!(!host.snapshot_may_have_body_mass_properties_2d(&app.world));
    assert!(host.get_body_mass_properties_2d(&app.world, body).is_none());
}

#[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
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

#[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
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
    use me_script::ScriptVoiceAction::*;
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
