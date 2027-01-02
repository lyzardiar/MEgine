use super::*;
use crate::format::{capture_scene_document, capture_scene_snapshot, decode_scene_bin, decode_scene_ron, encode_scene_bin, try_restore_scene_snapshot};
use crate::{AnimationDriver2D, AnimationPlayer2D, SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::LocalTransform;

fn motion_graph() -> AnimatorController {
    use me_anim::{AnimationEvent3D, BlendTree3D, anim2d::AnimationEventParam2D, controller::{BlendTree1D, BlendTreeChild1D}};
    let mut graph = AnimatorController::idle();
    graph.parameters.push(AnimatorParam { name: "Speed".into(), value: AnimatorParamValue::Float(0.4) });
    let state = &mut graph.states[0];
    state.motion = "Default".into();
    state.blend_tree_3d = Some(Box::new(BlendTree3D::Linear(BlendTree1D { parameter: "Speed".into(), children: vec![
        BlendTreeChild1D { threshold: 0.0, clip: "Walk".into() }, BlendTreeChild1D { threshold: 1.0, clip: "Run".into() },
    ] })));
    state.events_3d = vec![
        AnimationEvent3D { tick: 150, slot: 0, function: "footstep".into(), param: AnimationEventParam2D::String("left".into()) },
        AnimationEvent3D { tick: 150, slot: 0, function: "impact".into(), param: AnimationEventParam2D::Float(0.125) },
    ];
    graph
}

#[test]
fn animator_motion_survives_scene_roundtrip_and_transaction_undo_redo() {
    let mut world = World::new();
    let baseline = AnimatorController::idle();
    let old_ron = ron::to_string(&baseline.states[0]).unwrap();
    assert!(!old_ron.contains("blend_tree_3d") && !old_ron.contains("events_3d"));
    assert_eq!(ron::from_str::<AnimatorStateNode>(&old_ron).unwrap(), baseline.states[0]);
    let entity = world.spawn((LocalTransform::IDENTITY, baseline.clone())).id();
    let graph = motion_graph();
    let op = SceneOp::SetAnimatorController { entity_bits: entity.to_bits(), controller: Some(Box::new(SerializedAnimatorController::from(&graph))) };
    let batch = TransactionBatch { label: "Add tree and markers".into(), ops: vec![op] };
    let mut log = TransactionLog::default();
    assert!(log.dry_run(&world, &batch).valid);
    log.apply(&mut world, batch).unwrap();
    let scene = capture_scene_document(&mut world, "Motion");
    let bin = encode_scene_bin(&scene).unwrap();
    assert!(bin.starts_with(crate::format::SCENE_BIN_MAGIC));
    for loaded in [decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), decode_scene_bin(&bin).unwrap()] {
        assert_eq!(loaded, scene);
        let mut fresh = World::new();
        let ids = try_restore_scene_snapshot(&mut fresh, &loaded).unwrap();
        assert_eq!(fresh.get::<AnimatorController>(ids[&loaded.entities[0].stable_id]), Some(&graph));
    }
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<AnimatorController>(entity), Some(&baseline));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<AnimatorController>(entity), Some(&graph));
}

#[test]
fn invalid_3d_markers_and_tree_are_rejected_before_mutation_or_io() {
    let mut world = World::new();
    let graph = motion_graph();
    let entity = world.spawn((LocalTransform::IDENTITY, graph.clone())).id();
    let mut log = TransactionLog::default();
    let mut scene = capture_scene_document(&mut world, "Motion");
    for case in 0..8 {
        let mut invalid = SerializedAnimatorController::from(&graph);
        let state = &mut invalid.states[0];
        match case {
            0 => state.events_3d[1].tick = 149,
            1 => state.events_3d[0].slot = 1,
            2 => state.events_3d[0].function = "onUpdate".into(),
            3 => state.events_3d[1].tick = 1001,
            4 => state.duration = 0.0,
            5 => invalid.parameters[0].value = AnimatorParamValue::Int(1),
            6 => state.events_3d[1].param = me_anim::anim2d::AnimationEventParam2D::Float(f32::INFINITY),
            _ => state.events_3d.resize(me_anim::anim2d::MAX_CLIP_EVENTS_2D + 1, state.events_3d[0].clone()),
        }
        let op = SceneOp::SetAnimatorController { entity_bits: entity.to_bits(), controller: Some(Box::new(invalid.clone())) };
        let batch = TransactionBatch { label: "Invalid motion".into(), ops: vec![op] };
        assert!(!log.dry_run(&world, &batch).valid, "case {case}");
        assert!(log.apply(&mut world, batch).is_err(), "case {case}");
        assert_eq!(world.get::<AnimatorController>(entity), Some(&graph));
        scene.entities[0].animator_controller = Some(invalid);
        assert!(encode_scene_bin(&scene).is_err(), "case {case}");
        assert!(decode_scene_ron(&ron::to_string(&scene).unwrap()).is_err(), "case {case}");
    }
}

#[test]
fn canvas_animator_edits_reject_invalid_graphs_before_spawning_or_replacing() {
    let mut world = World::new();
    let graph = motion_graph();
    let entity = world.spawn((LocalTransform::IDENTITY, graph.clone())).id();
    let mut invalid = graph.clone();
    invalid.states[0].events_3d[0].tick = 1001;
    let component = crate::CanvasEdit::Animator(Some(Box::new(invalid)));
    let initial_count = world.entities().len();
    let mut log = TransactionLog::default();
    for op in [
        SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component.clone()) },
        SceneOp::SpawnCanvas(vec![crate::transaction::CanvasSpawn { components: vec![component], ..Default::default() }]),
    ] {
        let batch = TransactionBatch { label: "Invalid Canvas Animator".into(), ops: vec![op] };
        assert!(!log.dry_run(&world, &batch).valid);
        assert!(matches!(log.apply(&mut world, batch), Err(crate::TxError::InvalidCanvasAnimatorMotion(_))));
        assert_eq!(world.entities().len(), initial_count);
        assert_eq!(world.get::<AnimatorController>(entity), Some(&graph));
    }
}

#[test]
fn prefab_animator_validates_combined_fields_and_rolls_back_invalid_reverts() {
    use crate::prefab_diff::{PrefabFieldValue, write_prefab_field};
    let graph = motion_graph();
    let mut author = World::new();
    author.spawn((LocalTransform::IDENTITY, graph.clone()));
    let scene = capture_scene_document(&mut author, "Motion");
    let prefab = crate::PrefabAsset { schema_version: crate::format::SCENE_SCHEMA_VERSION, name: scene.name, entities: scene.entities };
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Motion.prefab.ron".into() };
    let mut world = World::new();
    let entity = crate::instantiate_linked_prefab(&mut world, &prefab, source, me_base::Vec3::ZERO).unwrap()[0];
    let entity_bits = entity.to_bits();
    let mut log = TransactionLog::default();
    let parameters = "animator_controller.parameters";
    let empty = PrefabFieldValue::new(&Vec::<AnimatorParam>::new()).unwrap();
    let mut record = prefab.entities[0].clone();
    assert!(write_prefab_field(&mut record, &parameters.parse().unwrap(), Some(&empty)).is_err());
    assert_eq!(record, prefab.entities[0]);
    let clear = SceneOp::SetPrefabField { entity_bits, field_key: parameters.into(), value: Some(empty) };
    let invalid = TransactionBatch { label: "Remove active parameter".into(), ops: vec![clear.clone()] };
    assert!(!log.dry_run(&world, &invalid).valid);
    assert!(log.apply(&mut world, invalid).is_err());
    assert_eq!(world.get::<AnimatorController>(entity), Some(&graph));

    let edit = SceneOp::SetCanvasComponent { entity_bits, component: Box::new(crate::CanvasEdit::Animator(Some(Box::new(AnimatorController::idle())))) };
    let restore = SceneOp::SetAnimatorController { entity_bits, controller: Some(Box::new(SerializedAnimatorController::from(&graph))) };
    let mixed = TransactionBatch { label: "Replace and restore tree before clearing parameter".into(), ops: vec![edit, restore, clear.clone()] };
    assert!(!log.dry_run(&world, &mixed).valid);
    assert!(log.apply(&mut world, mixed).is_err());
    assert_eq!(world.get::<AnimatorController>(entity), Some(&graph));

    let mut single = graph.clone();
    single.states[0].blend_tree_3d = None;
    let detach = SceneOp::SetPrefabField { entity_bits, field_key: "animator_controller.states".into(), value: Some(PrefabFieldValue::new(&single.states).unwrap()) };
    let valid = TransactionBatch { label: "Remove tree and parameter".into(), ops: vec![detach, clear] };
    assert!(log.dry_run(&world, &valid).valid);
    log.apply(&mut world, valid).unwrap();
    single.parameters.clear();
    assert_eq!(world.get::<AnimatorController>(entity), Some(&single));
    let revert = SceneOp::RevertPrefabField { entity_bits, field_key: "animator_controller.states".into() };
    let invalid = TransactionBatch { label: "Revert without parameter".into(), ops: vec![revert] };
    assert!(!log.dry_run(&world, &invalid).valid);
    assert!(log.apply(&mut world, invalid).is_err());
    assert_eq!(world.get::<AnimatorController>(entity), Some(&single));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<AnimatorController>(entity), Some(&graph));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<AnimatorController>(entity), Some(&single));
}

fn cartesian_graph() -> AnimatorController {
    use me_anim::{anim2d::ClipRef, controller::{BlendTree2DFreeformCartesian, BlendTreeDirection2D}};
    let mut graph = AnimatorController::idle();
    graph.parameters = ["X", "Y"].map(|name| AnimatorParam { name: name.into(), value: AnimatorParamValue::Float(0.0) }).to_vec();
    let points = [[-1.0, 1.0], [1.0, -1.0], [-1.0, -1.0], [1.0, 1.0]].into_iter().enumerate().map(|(i, [x, y])| {
        let path = format!("assets/Walk{i}.anim2d.ron");
        BlendTreeDirection2D { x, y, clip: ClipRef { guid: AssetGuid::from_hash(path.as_bytes()), path } }
    }).collect();
    graph.states[0].blend_tree_2d_cartesian = Some(BlendTree2DFreeformCartesian { parameter_x: "X".into(), parameter_y: "Y".into(), points });
    graph
}

#[test]
fn cartesian_scene_and_history_preserve_points_and_reject_bad_edits() {
    let mut world = World::new();
    let initial = AnimatorController::idle();
    let entity = world.spawn((LocalTransform::IDENTITY, initial.clone())).id();
    let graph = cartesian_graph();
    let change = |value: &AnimatorController| TransactionBatch { label: "Change motion".into(), ops: vec![SceneOp::SetAnimatorController {
        entity_bits: entity.to_bits(), controller: Some(Box::new(SerializedAnimatorController::from(value))),
    }] };
    let mut log = TransactionLog::default();
    log.apply(&mut world, change(&graph)).unwrap();
    let mut scene = capture_scene_document(&mut world, "Cartesian");
    let bytes = encode_scene_bin(&scene).unwrap();
    assert!(bytes.starts_with(crate::format::SCENE_BIN_MAGIC));
    for loaded in [decode_scene_bin(&bytes).unwrap(), decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap()] {
        assert_eq!(loaded, scene);
        let mut restored = World::new();
        let ids = try_restore_scene_snapshot(&mut restored, &loaded).unwrap();
        assert_eq!(restored.get::<AnimatorController>(ids[&scene.entities[0].stable_id]), Some(&graph));
    }
    for case in 0..3 {
        let mut bad = graph.clone();
        let tree = bad.states[0].blend_tree_2d_cartesian.as_mut().unwrap();
        match case {
            0 => tree.points[1] = tree.points[0].clone(),
            1 => tree.parameter_y = "Missing".into(),
            _ => bad.parameters[1].value = AnimatorParamValue::Int(0),
        }
        assert!(!log.dry_run(&world, &change(&bad)).valid);
        assert!(log.apply(&mut world, change(&bad)).is_err());
        assert_eq!(world.get::<AnimatorController>(entity), Some(&graph));
        scene.entities[0].animator_controller = Some(SerializedAnimatorController::from(&bad));
        assert!(encode_scene_bin(&scene).is_err());
        assert!(decode_scene_ron(&ron::to_string(&scene).unwrap()).is_err());
    }
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<AnimatorController>(entity), Some(&initial));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<AnimatorController>(entity), Some(&graph));
}

#[test]
fn cartesian_and_timeline_variants_use_current_schema_version() {
    use crate::{PrefabSourceRef, prefab_diff::PrefabFieldValue, prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantDocument, PrefabVariantError, PrefabVariantOp}};
    fn version(key: &str, value: &impl serde::Serialize) -> u32 {
        let base = PrefabSourceRef { guid: None, path: "assets/Motion.prefab.ron".into() };
        let mut doc = PrefabVariantDocument { schema_version: PREFAB_VARIANT_SCHEMA_VERSION, name: "Walk".into(), base, patches: vec![] };
        let op = PrefabVariantOp::set(&PrefabFieldValue::new(value).unwrap()).unwrap();
        doc.set_patch(1, &key.parse().unwrap(), Some(op)).unwrap();
        PrefabVariantDocument::from_ron(&doc.to_ron().unwrap()).unwrap().schema_version
    }
    let old_doc = format!(r#"(schema_version: 103, name: "Walk", base: (path: "assets/Motion.prefab.ron"), patches: [])"#);
    assert!(matches!(PrefabVariantDocument::from_ron(&old_doc), Err(PrefabVariantError::UnsupportedVersion(103))));
    let mut old = SerializedAnimatorController::from(&AnimatorController::idle());
    old.states[0].name = "blend_tree_2d_cartesian".into();
    let new = SerializedAnimatorController::from(&cartesian_graph());
    for graph in [&old, &new] {
        assert_eq!(version("animator_controller", graph), PREFAB_VARIANT_SCHEMA_VERSION);
        assert_eq!(version("animator_controller.states", &graph.states), PREFAB_VARIANT_SCHEMA_VERSION);
    }
    assert_eq!(version("timeline_player", &SerializedTimelinePlayer::from(&timeline())), PREFAB_VARIANT_SCHEMA_VERSION);
    assert_eq!(version("timeline_player", &SerializedTimelinePlayer::from(&curved_timeline())), PREFAB_VARIANT_SCHEMA_VERSION);
    assert_eq!(version("timeline_player.key_curves", &me_anim::TimelineKeyCurves::default()), PREFAB_VARIANT_SCHEMA_VERSION);
}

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
        key_curves: Default::default(),
    }
}

fn curved_timeline() -> TimelinePlayer {
    use me_anim::TimelineKeyCurve;
    let mut player = timeline();
    player.scale_keys.push((2.0, Vec3::splat(4.0)));
    assert!(player.set_key_curve(0, 0, TimelineKeyCurve { mode: Some(CurveInterpMode::Smooth), out_tangent: [Some(4.0), None, None], ..Default::default() }));
    assert!(player.set_key_curve(0, 1, TimelineKeyCurve { in_tangent: [None, Some(-2.0), None], ..Default::default() }));
    assert!(player.set_key_curve(2, 0, TimelineKeyCurve { mode: Some(CurveInterpMode::Smooth), out_tangent: [None, None, Some(2.0)], ..Default::default() }));
    assert!(player.set_key_curve(2, 1, TimelineKeyCurve { in_tangent: [Some(2.0), None, None], ..Default::default() }));
    player
}

#[test]
fn timeline_curve_scene_ron_and_binary_roundtrip_preserves_samples() {
    let player = curved_timeline();
    let mut world = World::new();
    world.spawn((LocalTransform::IDENTITY, player.clone()));
    let scene = capture_scene_document(&mut world, "Curved motion");
    let ron = ron::to_string(&scene).unwrap();
    let binary = encode_scene_bin(&scene).unwrap();
    for loaded in [decode_scene_ron(&ron).unwrap(), decode_scene_bin(&binary).unwrap()] {
        assert_eq!(loaded, scene);
        let mut restored = World::new();
        let entity = try_restore_scene_snapshot(&mut restored, &loaded).unwrap()[&loaded.entities[0].stable_id];
        let timeline = restored.get::<TimelinePlayer>(entity).unwrap();
        assert_eq!(timeline.key_curves, player.key_curves);
        assert_eq!(timeline.evaluate_translation_at(1.0), Some(Vec3::new(3.0, 0.5, 0.0)));
        assert_eq!(timeline.evaluate_scale_at(1.0), Some(Vec3::new(2.5, 3.0, 3.5)));
        assert_eq!(timeline.evaluate_rotation_at(1.0), player.evaluate_rotation_at(1.0));
        assert_eq!(timeline.time, 0.0);
        assert!(!timeline.playing);
    }
}

#[test]
fn timeline_curve_invalid_metadata_is_rejected_before_io_or_mutation() {
    let player = curved_timeline();
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, player.clone())).id();
    let mut scene = capture_scene_document(&mut world, "Curved motion");
    let original = scene.clone();
    let mut log = TransactionLog::default();
    for case in 0..3 {
        let mut invalid = SerializedTimelinePlayer::from(&player);
        match case {
            0 => invalid.key_curves.position[1].time = 1.0,
            1 => invalid.key_curves.position[1].time = 0.0,
            _ => invalid.key_curves.scale[1].curve.in_tangent[0] = Some(f32::INFINITY),
        }
        let op = SceneOp::SetTimelinePlayer { entity_bits: entity.to_bits(), player: Some(Box::new(invalid.clone())) };
        let batch = TransactionBatch { label: "Invalid Timeline".into(), ops: vec![op] };
        assert!(!log.dry_run(&world, &batch).valid, "case {case}");
        assert!(log.apply(&mut world, batch).is_err(), "case {case}");
        scene.entities[0].timeline_player = Some(invalid);
        assert!(encode_scene_bin(&scene).is_err(), "case {case}");
        assert!(decode_scene_ron(&ron::to_string(&scene).unwrap()).is_err(), "case {case}");
        assert!(try_restore_scene_snapshot(&mut world, &scene).is_err(), "case {case}");
        assert_eq!(capture_scene_document(&mut world, "Curved motion"), original);
        assert_eq!(world.get::<TimelinePlayer>(entity), Some(&player));
    }
}

#[test]
fn timeline_curve_prefab_field_diff_tracks_undo_redo_and_rejects_orphans() {
    use crate::PrefabSourceRegistry;
    use crate::prefab_diff::{PrefabFieldValue, diff_prefab_instance, reconcile_scene_prefabs, write_prefab_field};
    let player = curved_timeline();
    let mut author = World::new();
    author.spawn((LocalTransform::IDENTITY, player.clone()));
    let scene = capture_scene_document(&mut author, "Curved motion");
    let mut prefab = crate::PrefabAsset { schema_version: scene.schema_version, name: scene.name, entities: scene.entities };
    let source = crate::PrefabSourceRef { guid: None, path: "assets/CurvedMotion.prefab.ron".into() };
    let mut world = World::new();
    let entity = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
    let mut expected = SerializedTimelinePlayer::from(&player);
    assert_eq!(SerializedTimelinePlayer::from(world.get::<TimelinePlayer>(entity).unwrap()), expected);
    expected.key_curves.position[0].curve.out_tangent[0] = Some(8.0);
    let field = "timeline_player.key_curves";
    let op = SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: field.into(), value: Some(PrefabFieldValue::new(&expected.key_curves).unwrap()) };
    let batch = TransactionBatch { label: "Adjust curve tangent".into(), ops: vec![op] };
    let mut log = TransactionLog::default();
    assert!(log.dry_run(&world, &batch).valid);
    log.apply(&mut world, batch).unwrap();
    let edited = capture_scene_document(&mut world, "Adjusted motion");
    let diff = diff_prefab_instance(&edited.entities[0], Some(&prefab.entities[0]), &Default::default()).unwrap();
    assert_eq!(diff.iter().map(|diff| diff.field.as_str()).collect::<Vec<_>>(), [field]);
    assert_eq!(edited.entities[0].timeline_player.as_ref(), Some(&expected));
    assert_eq!(world.get::<TimelinePlayer>(entity).unwrap().evaluate_translation_at(1.0), Some(Vec3::new(4.0, 0.5, 0.0)));

    let mut record = edited.entities[0].clone();
    let mut orphan = expected.key_curves.clone();
    orphan.position[1].time = 1.0;
    let invalid = PrefabFieldValue::new(&orphan).unwrap();
    assert!(write_prefab_field(&mut record, &field.parse().unwrap(), Some(&invalid)).is_err());
    assert_eq!(record, edited.entities[0]);
    let batch = TransactionBatch { label: "Detach curve key".into(), ops: vec![SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: field.into(), value: Some(invalid) }] };
    assert!(!log.dry_run(&world, &batch).valid);
    assert!(log.apply(&mut world, batch).is_err());
    assert_eq!(SerializedTimelinePlayer::from(world.get::<TimelinePlayer>(entity).unwrap()), expected);

    log.undo(&mut world).unwrap();
    assert_eq!(SerializedTimelinePlayer::from(world.get::<TimelinePlayer>(entity).unwrap()), SerializedTimelinePlayer::from(&player));
    log.redo(&mut world).unwrap();
    assert_eq!(SerializedTimelinePlayer::from(world.get::<TimelinePlayer>(entity).unwrap()), expected);

    let mut document = capture_scene_document(&mut world, "Adjusted motion");
    let mut registry = world.resource_mut::<PrefabSourceRegistry>();
    let state = registry.get(&source).unwrap().state.clone();
    prefab.entities[0].timeline_player.as_mut().unwrap().duration = 4.0;
    registry.remember(source.clone(), state.clone(), prefab.clone());
    reconcile_scene_prefabs(&mut document, &mut registry).unwrap();
    expected.duration = 4.0;
    assert_eq!(document.entities[0].timeline_player.as_ref(), Some(&expected));

    let upstream = prefab.entities[0].timeline_player.as_mut().unwrap();
    upstream.translation_keys.pop();
    upstream.key_curves.position.pop();
    registry.remember(source, state, prefab);
    let before = document.clone();
    assert!(reconcile_scene_prefabs(&mut document, &mut registry).is_err());
    assert_eq!(document, before);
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
