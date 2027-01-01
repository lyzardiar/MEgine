use crate::inspector_actions::{handle_inspector_command, apply_inspector_slider};
use crate::inspector_humanoid::{AUTO_MAP_BTN, REMOVE_BTN};
use crate::inspector_morph_targets::{RESET_BTN, SLIDER_PREFIX};
use crate::inspector_timeline_director::{
    ADD_COMP_BTN, PLAY_ON_AWAKE_TOGGLE, SCRUB_SLIDER, SPEED_SLIDER, WRAP_MODE_BTN,
};
use crate::state::EditorState;
use me_anim::{
    AnimationClip, AnimatorStateMachine, Joint, JointPose, JointTrack, MorphTargets3D, Skeleton,
    TimelineAsset, TimelineBinding, TimelineTrack, TimelineTrackKind, TimelineTransformKey,
    TimelineWrapMode, CurveInterpMode,
};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_base::Mat4;
use me_ecs::LocalTransform;
use me_scene::{
    HumanoidAvatar3D, SceneName, SceneOp, TimelineDirector, TransactionBatch, build_avatar,
    retarget_clip_into_animator,
};
use std::fs;
use std::path::Path;
use std::sync::Arc;

const MIN_OBJ: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 0 1\nf 1//1 2//1 3//1\n";
const MIN_FBX: &str = "; FBX 7.4.0 project file\nObjects:  {\n    Geometry: 1, \"Geometry::Tri\", \"Mesh\" {\n        Vertices: *9 { a: 0,0,0,1,0,0,0,1,0 }\n        PolygonVertexIndex: *3 { a: 0,1,-3 }\n    }\n}\n";

fn temp_project() -> (me_project::StagingDir, EditorState, App) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/wave10-editor-tests");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let project = stage.path().join("Game");
    let assets = project.join("assets");
    fs::create_dir_all(&assets).unwrap();
    let mut state = EditorState::for_project(project, assets);
    let app = crate::build_editor_app(true);
    state.is_playing = false;
    state.is_paused = false;
    (stage, state, app)
}

fn spawn_entity(state: &mut EditorState, app: &mut App, name: &str) -> me_ecs::Entity {
    let entity = state
        .commit_tx(
            app,
            TransactionBatch {
                label: "Spawn".into(),
                ops: vec![SceneOp::Spawn {
                    name: name.into(),
                    tag: "Untagged".into(),
                    translation: [0.0; 3],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [1.0; 3],
                    mesh: None,
                    point_light: None,
                }],
            },
        )
        .unwrap()[0];
    state.select_entity(Some(entity), app);
    entity
}

fn humanoid_skeleton() -> Skeleton {
    let names = [
        ("Hips", None),
        ("Spine", Some(0)),
        ("Chest", Some(1)),
        ("Neck", Some(2)),
        ("Head", Some(3)),
        ("LeftUpperLeg", Some(0)),
        ("LeftLowerLeg", Some(5)),
        ("LeftFoot", Some(6)),
        ("RightUpperLeg", Some(0)),
        ("RightLowerLeg", Some(8)),
        ("RightFoot", Some(9)),
    ];
    Skeleton {
        joints: names
            .into_iter()
            .map(|(name, parent)| Joint {
                name: name.into(),
                parent,
                inverse_bind_matrix: Mat4::IDENTITY,
                rest_pose: JointPose::default(),
            })
            .collect(),
    }
}

#[test]
fn obj_and_fbx_classification_preview_and_os_drop_acceptance() {
    let (stage, state, _app) = temp_project();
    assert_eq!(crate::asset_db::creation::classify_for_test(Path::new("prop.obj")).unwrap(), Some(ImporterKind::GltfMesh));
    assert_eq!(crate::asset_db::creation::classify_for_test(Path::new("rig.fbx")).unwrap(), Some(ImporterKind::GltfMesh));
    assert!(crate::inspector_skinned_3d::is_model(Path::new("prop.OBJ")));
    assert!(crate::inspector_skinned_3d::is_model(Path::new("rig.fbx")));
    assert!(crate::project_panel::model_previews::supports(Path::new("prop.obj")));
    assert!(crate::project_panel::model_previews::supports(Path::new("rig.FBX")));

    let external = stage.path().join("incoming");
    fs::create_dir(&external).unwrap();
    let obj = external.join("prop.obj");
    let fbx = external.join("tri.fbx");
    let gltf = external.join("linked.gltf");
    fs::write(&obj, MIN_OBJ).unwrap();
    fs::write(&fbx, MIN_FBX).unwrap();
    fs::write(&gltf, "{}").unwrap();

    let (accepted, errors) = crate::asset_db::creation::os_drop::prepare_for_test(&state, vec![obj, fbx, gltf]);
    assert_eq!(accepted, 2);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("Dependency sets"));
}

#[test]
fn morph_targets_slider_reset_and_undo_redo() {
    let (_stage, mut state, mut app) = temp_project();
    let entity = spawn_entity(&mut state, &mut app, "Face");
    let initial = MorphTargets3D {
        names: vec!["Smile".into(), "Blink".into()],
        weights: vec![0.1, 0.2],
        default_weights: vec![0.05, 0.15],
    };
    assert!(crate::inspector_morph_targets::set_morph_targets(&mut state, &mut app, entity, Some(initial), "Add Morph"));

    let slider_id = format!("{SLIDER_PREFIX}0");
    assert!(apply_inspector_slider(&slider_id, 0.75, &mut state, &mut app));
    assert!((app.world.get::<MorphTargets3D>(entity).unwrap().weights[0] - 0.75).abs() < 1e-5);

    assert!(handle_inspector_command(RESET_BTN, &mut state, &mut app, None));
    assert_eq!(app.world.get::<MorphTargets3D>(entity).unwrap().weights, vec![0.05, 0.15]);

    state.undo(&mut app);
    assert!((app.world.get::<MorphTargets3D>(entity).unwrap().weights[0] - 0.75).abs() < 1e-5);
    state.redo(&mut app);
    assert_eq!(app.world.get::<MorphTargets3D>(entity).unwrap().weights, vec![0.05, 0.15]);
}

#[test]
fn humanoid_auto_map_retarget_and_undo_redo() {
    let (_stage, mut state, mut app) = temp_project();
    let entity = spawn_entity(&mut state, &mut app, "Hero");
    let skel = humanoid_skeleton();
    app.world.entity_mut(entity).insert(skel.clone());

    assert!(handle_inspector_command(AUTO_MAP_BTN, &mut state, &mut app, None));
    let mapped = app.world.get::<HumanoidAvatar3D>(entity).unwrap().clone();
    assert!(mapped.auto_mapped);
    assert!(!mapped.bone_names.is_empty());

    let src_avatar = build_avatar(&mapped, &skel);
    let dst_avatar = build_avatar(&mapped, &skel);
    let src_clip = AnimationClip {
        name: "Wave".into(),
        duration: 1.0,
        looping: true,
        tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0], vec![JointPose::default(), JointPose::default()])],
        morph_tracks: Vec::new(),
    };
    let mut animator = AnimatorStateMachine::new("Idle");
    let inserted = retarget_clip_into_animator(&src_clip, &skel, &src_avatar, &skel, &dst_avatar, Some("WaveRetarget".into()), &mut animator).unwrap();
    assert_eq!(inserted, "WaveRetarget");
    assert!(animator.clips.contains_key("WaveRetarget"));

    assert!(handle_inspector_command(REMOVE_BTN, &mut state, &mut app, None));
    assert!(app.world.get::<HumanoidAvatar3D>(entity).is_none());

    state.undo(&mut app);
    assert!(app.world.get::<HumanoidAvatar3D>(entity).is_some());
    state.redo(&mut app);
    assert!(app.world.get::<HumanoidAvatar3D>(entity).is_none());
}

#[test]
fn multi_timeline_creation_and_director_inspector_undo_redo() {
    let (_stage, mut state, mut app) = temp_project();
    state.create_asset_file("mtimeline");
    let mpath = state.selected_asset.clone().unwrap();
    assert!(mpath.to_string_lossy().ends_with(".mtimeline.ron"));
    assert_eq!(AssetMeta::read(&mpath, &state.rel_path(&mpath), ImporterKind::Timeline).unwrap().importer, ImporterKind::Timeline);

    state.create_asset_file("timeline");
    let lpath = state.selected_asset.clone().unwrap();
    assert!(lpath.to_string_lossy().ends_with(".timeline.ron"));
    assert_eq!(AssetMeta::read(&lpath, &state.rel_path(&lpath), ImporterKind::Raw).unwrap().importer, ImporterKind::Raw);

    let entity = spawn_entity(&mut state, &mut app, "Director");
    assert!(handle_inspector_command(ADD_COMP_BTN, &mut state, &mut app, None));
    assert!(app.world.get::<TimelineDirector>(entity).is_some());

    assert!(handle_inspector_command(PLAY_ON_AWAKE_TOGGLE, &mut state, &mut app, None));
    assert!(app.world.get::<TimelineDirector>(entity).unwrap().play_on_awake);

    assert!(apply_inspector_slider(SPEED_SLIDER, 0.5, &mut state, &mut app));
    assert!((app.world.get::<TimelineDirector>(entity).unwrap().speed - 2.0).abs() < 1e-4);

    assert!(handle_inspector_command(WRAP_MODE_BTN, &mut state, &mut app, None));
    assert_eq!(app.world.get::<TimelineDirector>(entity).unwrap().wrap_mode_override, Some(TimelineWrapMode::Once));

    let asset = Arc::new(TimelineAsset {
        version: me_anim::TIMELINE_ASSET_VERSION,
        name: "Move".into(),
        duration: 2.0,
        wrap_mode: TimelineWrapMode::Once,
        tracks: vec![TimelineTrack {
            id: 1,
            name: "Root".into(),
            binding: TimelineBinding::SelfRoot,
            muted: false,
            kind: TimelineTrackKind::Transform {
                mode: CurveInterpMode::Linear,
                translation: vec![
                    TimelineTransformKey { time: 0.0, value: [0.0, 0.0, 0.0] },
                    TimelineTransformKey { time: 2.0, value: [4.0, 0.0, 0.0] },
                ],
                rotation: Vec::new(),
                scale: Vec::new(),
            },
        }],
        ..TimelineAsset::default()
    });
    app.world.get_mut::<TimelineDirector>(entity).unwrap().loaded_asset = Some(asset);
    assert!(apply_inspector_slider(SCRUB_SLIDER, 0.5, &mut state, &mut app));
    let _ = app.world.get::<SceneName>(entity).unwrap();
    let x = app.world.get::<LocalTransform>(entity).unwrap().translation[0];
    assert!((x - 2.0).abs() < 1e-4, "expected scrubbed x=2.0, got {x}");

    state.undo(&mut app);
    assert_eq!(app.world.get::<TimelineDirector>(entity).unwrap().wrap_mode_override, None);
    state.redo(&mut app);
    assert_eq!(app.world.get::<TimelineDirector>(entity).unwrap().wrap_mode_override, Some(TimelineWrapMode::Once));
}
