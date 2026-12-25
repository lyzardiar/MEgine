use super::*;
use crate::format::{capture_scene_document, capture_scene_snapshot, decode_scene_bin, decode_scene_ron, encode_scene_bin, try_restore_scene_snapshot};
use crate::{AnimationDriver2D, AnimationPlayer2D, SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::LocalTransform;

fn timeline() -> TimelinePlayer {
    TimelinePlayer {
        duration: 2.0,
        looping: true,
        time: 1.5,
        playing: true,
        curve_mode: CurveInterpMode::Linear,
        translation_keys: vec![(0.0, Vec3::ZERO), (2.0, Vec3::X * 4.0)],
        rotation_keys: vec![(1.0, Quat::from_rotation_z(0.5))],
        scale_keys: vec![(0.0, Vec3::splat(2.0))],
    }
}

#[test]
fn scene_start_keeps_an_inactive_timeline_at_its_initial_pose_until_enabled() {
    use me_ecs::{ParentEntity, SceneActive};
    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin);
    let parent = app.world.spawn((LocalTransform::IDENTITY, SceneActive(false))).id();
    let pose = LocalTransform::from_translation(Vec3::Y * 4.0);
    let child = app.world.spawn((ParentEntity(parent), pose, SerializedTimelinePlayer::from(&timeline()).resolve())).id();
    start_scene_timelines(&mut app.world);
    app.tick(0.1);
    assert_eq!(app.world.get::<LocalTransform>(child), Some(&pose));
    assert_eq!(app.world.get::<TimelinePlayer>(child).unwrap().time, 0.0);
    app.world.entity_mut(parent).insert(SceneActive(true));
    app.tick(0.1);
    assert!((app.world.get::<LocalTransform>(child).unwrap().translation[0] - 0.2).abs() < 1e-6);
}

#[test]
fn entity_timeline_roundtrips_without_a_live_cursor_and_starts_in_player() {
    let mut world = World::new();
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(me_anim::ClipRef {
        guid: AssetGuid::from_hash(b"independent"),
        path: "assets/independent.anim2d.ron".into(),
    });
    world.spawn((LocalTransform::IDENTITY, timeline(), player.clone()));
    let scene = capture_scene_document(&mut world, "Authored tracks");
    let text = ron::to_string(&scene).unwrap();
    let binary = encode_scene_bin(&scene).unwrap();
    for loaded in [decode_scene_ron(&text).unwrap(), decode_scene_bin(&binary).unwrap()] {
        assert_eq!(loaded, scene);
        let mut app = App::new();
        app.add_plugin(me_anim::AnimPlugin);
        let ids = try_restore_scene_snapshot(&mut app.world, &loaded).unwrap();
        let entity = ids[&loaded.entities[0].stable_id];
        let restored = app.world.get::<TimelinePlayer>(entity).unwrap();
        assert_eq!(restored.time, 0.0);
        assert!(!restored.playing);
        assert_eq!(SerializedTimelinePlayer::from(restored), SerializedTimelinePlayer::from(&timeline()));
        assert_eq!(app.world.get::<AnimationPlayer2D>(entity), Some(&player));
        start_scene_timelines(&mut app.world);
        app.tick(0.1);
        let elapsed = app.world.get::<TimelinePlayer>(entity).unwrap().time;
        assert!(elapsed > 0.0 && elapsed < 1.0);
        assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation[0], 2.0 * elapsed);
        app.world.get_mut::<TimelinePlayer>(entity).unwrap().scale_keys.clear();
        let edit = try_restore_scene_snapshot(&mut app.world, &loaded).unwrap()[&loaded.entities[0].stable_id];
        assert_eq!(app.world.get::<TimelinePlayer>(edit).unwrap().scale_keys, timeline().scale_keys);
    }
}

#[test]
fn graph_and_keys_survive_copy_redo_and_delete_undo() {
    let mut world = World::new();
    let mut graph = AnimatorController::default();
    graph.default_state = "Walk".into();
    graph.current_state = "Run".into();
    graph.state_time = 1.0;
    graph.active_transition = Some((2, 0.4));
    graph.base_y = Some(9.0);
    graph.fire_trigger("Jump");
    let source = world.spawn((LocalTransform::IDENTITY, timeline(), graph)).id();
    let subtree = capture_scene_subtree(&mut world, source).unwrap();
    let mut log = TransactionLog::default();
    let (_, created) = log.apply(&mut world, TransactionBatch {
        label: "Duplicate".into(),
        ops: vec![SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] }],
    }).unwrap();
    let graph = world.get::<AnimatorController>(created[0]).unwrap();
    assert_eq!(graph.current_state, "Walk");
    assert_eq!(graph.state_time, 0.0);
    assert!(graph.active_transition.is_none() && graph.base_y.is_none());
    assert!(graph.parameters.iter().any(|p| p.value == AnimatorParamValue::Trigger(false)));
    log.undo(&mut world).unwrap();
    assert!(world.get_entity(created[0]).is_err());
    log.redo(&mut world).unwrap();
    let scene = capture_scene_snapshot(&mut world, "Copy");
    assert_eq!(scene.entities.len(), 2);
    assert_eq!(scene.entities[0].timeline_player, scene.entities[1].timeline_player);
    assert_eq!(scene.entities[0].animator_controller, scene.entities[1].animator_controller);
    log.apply(&mut world, TransactionBatch {
        label: "Delete".into(),
        ops: vec![SceneOp::Despawn { entity_bits: source.to_bits() }],
    }).unwrap();
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    assert_eq!(world.get::<AnimatorController>(restored[0]).unwrap().default_state, "Walk");
    assert_eq!(world.get::<TimelinePlayer>(restored[0]).unwrap().translation_keys, timeline().translation_keys);
}

#[test]
fn previous_ron_omits_absent_animation_components() {
    let old = r#"(schema_version:80,name:"Old",entities:[(stable_id:1,name:"Root",tag:"",parent_id:None,
        translation:(0.,0.,0.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.))])"#;
    let scene = decode_scene_ron(old).unwrap();
    let text = ron::to_string(&scene).unwrap();
    assert!(!text.contains("timeline_player") && !text.contains("animator_controller") && !text.contains("collider_material_3d"));
}
