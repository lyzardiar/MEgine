//! Round-trip, snapshot, transaction, prefab diff, timeline, retarget, and script host tests for Wave 10 (v111).

use crate::animation_2d::RuntimeAnimationTarget2D;
use crate::format::{
    SCENE_SCHEMA_VERSION, capture_scene_document, decode_scene_bin, encode_scene_bin,
    restore_scene_snapshot, start_scene_timelines,
};
use crate::prefab_diff::{
    PrefabFieldId, copy_prefab_field, diff_prefab_instance, track_prefab_edits,
};
use crate::{
    HumanoidAvatar3D, PlayWorldSnapshot, SceneActive, SceneName, SceneOp, ScenePlugin,
    SceneScriptHost, SerializedTimelineDirector, TimelineDirector, TransactionBatch,
    TransactionLog, build_avatar, evaluate_timeline_director_at, retarget_clip_into_animator,
};
use me_anim::anim2d::GenericProperty;
use me_anim::{
    AnimationClip, AnimatorStateMachine, CurveInterpMode, HumanoidBone, Joint, JointPose,
    JointTrack, MorphTargets3D, Skeleton, TimelineActivationClip, TimelineAsset, TimelineBinding,
    TimelineCameraClip, TimelineEventMarker, TimelinePropertyKey, TimelineTrack,
    TimelineTrackKind, TimelineTransformKey, TimelineWrapMode,
};
use me_app::App;
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, World, WorldTransform};
use me_render::{Camera3D, MeshRenderer};
use me_script::{ScriptHostAdapter, ScriptRuntimeCommand};
use std::collections::HashMap;
use std::sync::Arc;

fn sample_morph() -> MorphTargets3D {
    MorphTargets3D {
        names: vec!["Smile".into(), "Blink".into()],
        weights: vec![0.4, 0.2],
        default_weights: vec![0.0, 0.1],
    }
}

fn sample_avatar() -> HumanoidAvatar3D {
    HumanoidAvatar3D {
        auto_mapped: false,
        bone_names: vec![
            (HumanoidBone::Hips, "RootHips".into()),
            (HumanoidBone::Spine, "RootSpine".into()),
        ],
        source_model_guid: None,
        source_model_path: "assets/hero.glb".into(),
    }
}

fn sample_director_cfg(target_id: u64) -> SerializedTimelineDirector {
    SerializedTimelineDirector {
        asset_guid: None,
        asset_path: "assets/cutscene.mtimeline.ron".into(),
        play_on_awake: true,
        speed: 1.5,
        wrap_mode_override: Some(TimelineWrapMode::Loop),
        bindings: vec![(1, target_id)],
    }
}

#[test]
fn v111_binary_and_ron_round_trip_wave10_components() {
    let mut world = World::new();
    let morph = sample_morph();
    let avatar = sample_avatar();
    let target = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneName("Target".into()))).id();
    let target_id = crate::record_id(&world, target);
    let mut director = sample_director_cfg(target_id).resolve(|id| (id == target_id).then_some(target));
    director.set_binding(1, Some(RuntimeAnimationTarget2D::Entity { entity: target, stable_id: target_id }));
    world.spawn((
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        morph.clone(),
        avatar.clone(),
        director,
    ));

    let doc = capture_scene_document(&mut world, "v111-roundtrip");
    assert_eq!(doc.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(doc.schema_version, 111);
    let rec = doc.entities.iter().find(|r| r.morph_targets_3d.is_some()).expect("director record");
    assert_eq!(rec.morph_targets_3d, Some(morph.clone()));
    assert_eq!(rec.humanoid_avatar_3d, Some(avatar.clone()));
    assert_eq!(rec.timeline_director.as_ref().unwrap().asset_path, "assets/cutscene.mtimeline.ron");
    assert_eq!(rec.timeline_director.as_ref().unwrap().bindings.len(), 1);

    let bin = encode_scene_bin(&doc).expect("encode v111 bin");
    assert!(bin.starts_with(b"MSCEN111"));
    let decoded_bin = decode_scene_bin(&bin).expect("decode v111 bin");
    let rec_bin = decoded_bin.entities.iter().find(|r| r.morph_targets_3d.is_some()).unwrap();
    assert_eq!(rec_bin.morph_targets_3d, Some(morph.clone()));
    assert_eq!(rec_bin.humanoid_avatar_3d, Some(avatar.clone()));
    assert_eq!(rec_bin.timeline_director, rec.timeline_director);

    #[cfg(feature = "ron-format")]
    {
        let ron_text = ron::ser::to_string_pretty(&doc, ron::ser::PrettyConfig::default()).expect("encode ron");
        assert!(ron_text.contains("morph_targets_3d"));
        assert!(ron_text.contains("humanoid_avatar_3d"));
        assert!(ron_text.contains("timeline_director"));
        let decoded_ron = crate::format::decode_scene_ron(&ron_text).expect("decode ron");
        let rec_ron = decoded_ron.entities.iter().find(|r| r.morph_targets_3d.is_some()).unwrap();
        assert_eq!(rec_ron.morph_targets_3d, Some(morph.clone()));
        assert_eq!(rec_ron.humanoid_avatar_3d, Some(avatar.clone()));
        assert_eq!(rec_ron.timeline_director, rec.timeline_director);
    }

    let mut restored = World::new();
    restore_scene_snapshot(&mut restored, &decoded_bin);
    assert_eq!(restored.query::<&MorphTargets3D>().iter(&restored).next(), Some(&morph));
    assert_eq!(restored.query::<&HumanoidAvatar3D>().iter(&restored).next(), Some(&avatar));
    let restored_dir = restored.query::<&TimelineDirector>().iter(&restored).next().expect("restored director");
    assert!(restored_dir.play_on_awake);
    assert!(!restored_dir.playing);
    start_scene_timelines(&mut restored);
    assert!(restored.query::<&TimelineDirector>().iter(&restored).next().unwrap().playing);
}

#[test]
fn v111_play_snapshot_captures_and_restores_wave10_components() {
    let mut world = World::new();
    let morph = sample_morph();
    let avatar = sample_avatar();
    let e = world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            morph.clone(),
            avatar.clone(),
            sample_director_cfg(0).resolve(|_| None),
        ))
        .id();
    let snap = PlayWorldSnapshot::capture(&mut world, "play-v111");
    world.entity_mut(e).remove::<(MorphTargets3D, HumanoidAvatar3D, TimelineDirector)>();
    snap.restore(&mut world);
    assert_eq!(world.query::<&MorphTargets3D>().iter(&world).next(), Some(&morph));
    assert_eq!(world.query::<&HumanoidAvatar3D>().iter(&world).next(), Some(&avatar));
    assert!(world.query::<&TimelineDirector>().iter(&world).next().is_some());
}

#[test]
fn v111_transactions_apply_undo_redo_and_reject_invalid_values() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let e = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let morph = sample_morph();
    let avatar = sample_avatar();
    let director = SerializedTimelineDirector {
        asset_path: "assets/intro.mtimeline.ron".into(),
        speed: 1.0,
        ..Default::default()
    };

    log.apply(
        &mut world,
        TransactionBatch {
            label: "Set Wave 10 components".into(),
            ops: vec![
                SceneOp::SetMorphTargets3D { entity_bits: e.to_bits(), morph: Some(Box::new(morph.clone())) },
                SceneOp::SetHumanoidAvatar3D { entity_bits: e.to_bits(), avatar: Some(Box::new(avatar.clone())) },
                SceneOp::SetTimelineDirector { entity_bits: e.to_bits(), director: Some(Box::new(director)) },
            ],
        },
    )
    .expect("apply valid");
    assert_eq!(world.get::<MorphTargets3D>(e), Some(&morph));
    assert_eq!(world.get::<HumanoidAvatar3D>(e), Some(&avatar));
    assert!(world.get::<TimelineDirector>(e).is_some());

    log.undo(&mut world).expect("undo");
    assert!(world.get::<MorphTargets3D>(e).is_none());
    assert!(world.get::<HumanoidAvatar3D>(e).is_none());
    assert!(world.get::<TimelineDirector>(e).is_none());

    log.redo(&mut world).expect("redo");
    assert_eq!(world.get::<MorphTargets3D>(e), Some(&morph));

    for bad in [
        MorphTargets3D { names: vec!["A".into()], weights: vec![1.5], default_weights: vec![0.0] },
        MorphTargets3D { names: vec!["A".into()], weights: vec![f32::NAN], default_weights: vec![0.0] },
        MorphTargets3D { names: vec!["A".into()], weights: vec![0.0, 0.5], default_weights: vec![] },
        MorphTargets3D { names: vec![" ".into()], weights: vec![0.0], default_weights: vec![] },
    ] {
        let err = log.apply(
            &mut world,
            TransactionBatch {
                label: "Bad morph".into(),
                ops: vec![SceneOp::SetMorphTargets3D { entity_bits: e.to_bits(), morph: Some(Box::new(bad)) }],
            },
        );
        assert!(err.is_err());
        assert_eq!(world.get::<MorphTargets3D>(e), Some(&morph));
    }
}

#[test]
fn v111_prefab_diff_override_and_revert() {
    let mut world = World::new();
    let morph = sample_morph();
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, morph.clone()));
    let source = capture_scene_document(&mut world, "src").entities.pop().unwrap();
    let mut before = source.clone();
    before.prefab_link = Some(crate::SerializedPrefabLink {
        source: crate::PrefabSourceRef { guid: None, path: "assets/p.mprefab.ron".into() },
        instance_root_id: before.stable_id,
        source_entity_id: source.stable_id,
        overridden_fields: Default::default(),
    });
    let mut instance = before.clone();
    let map = HashMap::from([(source.stable_id, instance.stable_id)]);
    let mut overridden = morph.clone();
    overridden.weights[0] = 0.9;
    instance.morph_targets_3d = Some(overridden);

    let tracked = track_prefab_edits(&before, &instance, Some(&source), &map).expect("track");
    assert!(tracked.has_effective_change);
    assert!(tracked.overridden_fields.contains("morph_targets_3d.weights"));

    let field: PrefabFieldId = "morph_targets_3d.weights".parse().expect("parse field");
    copy_prefab_field(&mut instance, &source, &map, &field).expect("revert");
    assert_eq!(instance.morph_targets_3d, Some(morph));
    assert!(diff_prefab_instance(&instance, Some(&source), &map).expect("clean").is_empty());
}

#[test]
fn timeline_director_evaluates_multitrack_bindings_and_events() {
    let mut app = App::new();
    app.add_plugin(me_anim::AnimPlugin).add_plugin(ScenePlugin);

    let root = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneName("Root".into()))).id();
    let child = app.world.spawn((
        ParentEntity(root),
        SceneName("Child".into()),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        MeshRenderer::default(),
        SceneActive(false),
    )).id();
    let cam = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, Camera3D { active: false, fov_y_degrees: 60.0, ..Default::default() })).id();

    let asset = Arc::new(TimelineAsset {
        duration: 2.0,
        wrap_mode: TimelineWrapMode::Once,
        tracks: vec![
            TimelineTrack {
                id: 1, name: "Move".into(), binding: TimelineBinding::SelfRoot, muted: false,
                kind: TimelineTrackKind::Transform {
                    mode: CurveInterpMode::Linear,
                    translation: vec![TimelineTransformKey { time: 0.0, value: [0.0, 0.0, 0.0] }, TimelineTransformKey { time: 1.0, value: [10.0, 0.0, 0.0] }],
                    rotation: vec![], scale: vec![],
                },
            },
            TimelineTrack {
                id: 2, name: "Opacity".into(), binding: TimelineBinding::RelativePath("Child".into()), muted: false,
                kind: TimelineTrackKind::Property {
                    property: GenericProperty::MeshOpacity, mode: CurveInterpMode::Linear,
                    keys: vec![TimelinePropertyKey { time: 0.0, values: [1.0, 0.0, 0.0] }, TimelinePropertyKey { time: 1.0, values: [0.2, 0.0, 0.0] }],
                },
            },
            TimelineTrack {
                id: 3, name: "Act".into(), binding: TimelineBinding::RelativePath("Child".into()), muted: false,
                kind: TimelineTrackKind::Activation { clips: vec![TimelineActivationClip { start: 0.2, end: 0.8 }] },
            },
            TimelineTrack {
                id: 4, name: "Cam".into(), binding: TimelineBinding::Slot(1), muted: false,
                kind: TimelineTrackKind::Camera { clips: vec![TimelineCameraClip { start: 0.1, end: 1.5, fov_degrees: Some(45.0) }] },
            },
            TimelineTrack {
                id: 5, name: "Evt".into(), binding: TimelineBinding::SelfRoot, muted: false,
                kind: TimelineTrackKind::Event { markers: vec![TimelineEventMarker { time: 0.4, name: "Cue".into(), payload: "boom".into() }] },
            },
        ],
        ..Default::default()
    });

    let mut director = TimelineDirector { playing: true, speed: 1.0, loaded_asset: Some(asset.clone()), ..Default::default() };
    director.set_binding(1, Some(RuntimeAnimationTarget2D::bind(cam)));
    app.world.entity_mut(root).insert(director);

    // `Time::advance` clamps per-frame dt to 0.25s, so two ticks advance 0.5s.
    app.tick(0.25);
    app.tick(0.25);
    assert!((app.world.get::<LocalTransform>(root).unwrap().translation[0] - 5.0).abs() < 1e-3);
    assert!((app.world.get::<MeshRenderer>(child).unwrap().base_color[3] - 0.6).abs() < 1e-3);
    assert!(app.world.get::<SceneActive>(child).unwrap().0);
    assert!(app.world.get::<Camera3D>(cam).unwrap().active);
    assert!((app.world.get::<Camera3D>(cam).unwrap().fov_y_degrees - 45.0).abs() < 1e-3);
    assert_eq!(app.world.get::<TimelineDirector>(root).unwrap().last_fired_events, vec![(5, "Cue".into(), "boom".into())]);

    // Scrubbing helper works directly at any time.
    evaluate_timeline_director_at(&mut app.world, root, &asset, 1.0);
    assert!((app.world.get::<LocalTransform>(root).unwrap().translation[0] - 10.0).abs() < 1e-3);
    assert!(!app.world.get::<SceneActive>(child).unwrap().0);

    // Script host commands drive TimelineDirector directly.
    let host = SceneScriptHost;
    host.apply_runtime_command(&mut app.world, root, ScriptRuntimeCommand::StopTimeline);
    assert!(!app.world.get::<TimelineDirector>(root).unwrap().playing);
    host.apply_runtime_command(&mut app.world, root, ScriptRuntimeCommand::SetTimelineTime(0.25));
    assert!((app.world.get::<TimelineDirector>(root).unwrap().time - 0.25).abs() < 1e-6);
    host.apply_runtime_command(&mut app.world, root, ScriptRuntimeCommand::PlayTimeline);
    assert!(app.world.get::<TimelineDirector>(root).unwrap().playing);
}

#[test]
fn humanoid_retarget_builds_avatar_and_adds_retargeted_clip() {
    let joint = |name: &str, parent: Option<usize>, y: f32| Joint {
        name: name.into(), parent, inverse_bind_matrix: Mat4::IDENTITY,
        rest_pose: JointPose { translation: Vec3::new(0.0, y, 0.0), rotation: Quat::IDENTITY, scale: Vec3::ONE },
    };
    let src_skel = Skeleton { joints: vec![joint("Hips", None, 1.0), joint("Spine", Some(0), 0.2)] };
    let dst_skel = Skeleton { joints: vec![joint("RootHips", None, 2.0), joint("RootSpine", Some(0), 0.4)] };
    let src_av = build_avatar(&HumanoidAvatar3D { auto_mapped: true, ..Default::default() }, &src_skel);
    let dst_av = build_avatar(&sample_avatar(), &dst_skel);
    let src_clip = AnimationClip {
        name: "Walk".into(), duration: 1.0, looping: true,
        tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0], vec![
            JointPose { translation: Vec3::new(0.0, 1.0, 0.0), ..Default::default() },
            JointPose { translation: Vec3::new(0.0, 1.2, 0.0), ..Default::default() },
        ])],
        morph_tracks: Vec::new(),
    };
    let mut animator = AnimatorStateMachine::new("Idle");
    let inserted = retarget_clip_into_animator(&src_clip, &src_skel, &src_av, &dst_skel, &dst_av, Some("WalkRetarget".into()), &mut animator).expect("retarget");
    assert_eq!(inserted, "WalkRetarget");
    assert!(animator.clips.contains_key("WalkRetarget"));
}
