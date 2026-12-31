use super::*;
use crate::{controls::EditorInputController, inspector_components::physics_3d::verification::{layout_at, visible_hit}, state::FocusPanel, workspace::find_rect};
use me_anim::{AnimatorStateMachine, SkinMatrices};
use me_asset::{CookedMesh, ModelSource, gltf_skin::{CookedAnimChannel, CookedAnimClip, CookedAnimInterpolation, CookedGltfModel, CookedJoint, CookedJointPose, CookedJointTrack, CookedSkin}};
use me_base::{Quat, Vec3};
use me_ecs::LocalTransform;
use me_render::MeshRenderer;
use me_scene::{RigAvatarMask3D, RigJointRef3D, RigLayer3D, RigRootMotion3D, RigTwoBoneIk3D, TransactionLog, skinning_3d};
use me_ui::{UiStyle, UiTree, WidgetKind};
use std::{path::Path, sync::Arc};
use winit::event::{ElementState, MouseButton};

fn fixture() -> (me_project::StagingDir, EditorState, App, Entity, SerializedRig3D) {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    std::fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let project = stage.path();
    let assets = project.join("assets");
    std::fs::create_dir(&assets).unwrap();
    let path = assets.join("ThreeJointRig.gltf");
    std::fs::write(&path, "{}").unwrap();
    let source = ModelSource::from_file(project, &path).unwrap();
    let joints = ["Root", "Mid", "Tip"].into_iter().enumerate().map(|(i, name)| {
        let offset = Vec3::X * i as f32;
        CookedJoint { name: name.into(), parent: i.checked_sub(1), inverse_bind_matrix: Mat4::from_translation(-offset).to_cols_array_2d(),
            rest_pose: CookedJointPose { translation: if i == 0 { [0.0; 3] } else { Vec3::X.to_array() }, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] } }
    }).collect();
    let tracks = vec![CookedJointTrack { translation: Some(CookedAnimChannel { times: vec![0.0, 1.0], values: vec![[0.0; 3], [0.6, 0.0, 0.0]],
        interpolation: CookedAnimInterpolation::Linear }), ..Default::default() }, CookedJointTrack::default(), CookedJointTrack::default()];
    let clips = [4, 6].map(|source_animation_index| CookedAnimClip { name: if source_animation_index == 4 { "Move" } else { "Layer" }.into(), duration: 1.0,
        source_animation_index, tracks: tracks.clone(), cubic_spline_downgraded: false }).to_vec();
    let model = CookedGltfModel { material: Default::default(), materials: Vec::new(), sections: Vec::new(),
        mesh: CookedMesh { vertices: Vec::new(), indices: Vec::new(), aabb_min: [0.0; 3], aabb_max: [2.0, 1.0, 0.0], sphere_center: [1.0, 0.0, 0.0], sphere_radius: 1.0 },
        skin: Some(Ok(CookedSkin { vertices: Vec::new(), joints, clips })), warnings: Vec::new() };
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.project_root = project.to_owned();
    state.assets_root = assets.clone();
    state.current_dir = assets;
    let mut skin = skinning_3d::imported_skin_binding(&source, 0, &model).unwrap();
    skin.clip_name = "Move".into();
    skin.playing = true;
    skinning_3d::stage_gltf_import(&mut app.world, project, &source, 0, Arc::new(model));
    let owner = state.commit_tx(&mut app, TransactionBatch { label: "Import 3D Rig fixture".into(), ops: vec![
        SceneOp::SpawnGltfModel { name: "Three Joint Rig".into(), mesh: MeshRenderer::default(), skin: Some(Box::new(skin)), parent: None, triangle_count: 0, translation: [0.0; 3] },
    ] }).unwrap()[0];
    let reference = |path: &[&str]| RigJointRef3D { path: path.iter().map(|name| (*name).into()).collect() };
    let [root, mid, tip] = [reference(&["Root"]), reference(&["Root", "Mid"]), reference(&["Root", "Mid", "Tip"])];
    let config = SerializedRig3D {
        layers: vec![RigLayer3D { clip_key: "animation#6".into(), mask: RigAvatarMask3D { roots: vec![mid.clone()], inverted: false }, ..Default::default() }],
        root_motion: Some(RigRootMotion3D { enabled: true, joint: root.clone(), apply_to_transform: true }),
        two_bone_ik: Some(RigTwoBoneIk3D { enabled: true, root, mid, tip, target: [1.5, 0.4, 0.0], pole: [0.5, 1.2, 0.0], weight: 1.0 }),
    };
    state.select_entity(Some(owner), &app);
    assert!(commit(&mut state, &mut app, owner, config.clone(), "Configure 3D Rig fixture"));
    state.scene_is_2d = false;
    state.scene_is_iso = false;
    state.cam_yaw = 0.0;
    state.cam_pitch = 0.0;
    state.cam_distance = 5.0;
    state.cam_target = Vec3::X;
    state.show_gizmos = true;
    (stage, state, app, owner, config)
}

fn undo_len(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

#[test]
fn aim_3d_inspector_preview_writes_only_the_extracted_palette() {
    let (_stage, mut state, mut app, owner, _) = fixture();
    assert!(commit(&mut state, &mut app, owner, SerializedRig3D::default(), "Clear fixture rig"));
    app.tick_edit_only();
    app.world.get_mut::<MeshRenderer>(owner).unwrap().mesh_id = 1;
    let mut extract = me_ecs::Schedule::default();
    extract.add_systems(me_render::extract::extract_scene_system);
    extract.run(&mut app.world);
    let history = undo_len(&app);
    let pose = app.world.get::<SkinMatrices>(owner).unwrap().palette[0].cols;
    assert!(sample(&state, &app, owner).is_none());

    assert!(command("Rig3dAimJoint", &mut state, &mut app));
    assert!(picker_entries(&state, &app, 640.0).is_some());
    assert!(command("Rig3dChoice_Rig3dAimJoint_0", &mut state, &mut app));
    for (id, value) in [("Rig3dAimTarget_0", "1"), ("Rig3dAimTarget_2", "0")] {
        assert!(command(id, &mut state, &mut app));
        state.numeric_draft = value.into();
        assert!(finish_field(&mut state, &mut app, false));
    }
    let preview = sample(&state, &app, owner).unwrap().unwrap();
    assert_ne!(preview.matrices.palette[0].cols, pose);
    let scene = crate::viewport_scene::build_mesh_pick_scene(&app, &state, 1.0);
    let draw = scene.draws.iter().find(|draw| draw.entity == owner).unwrap();
    let [offset, count, ..] = draw.skin.unwrap().skin_info();
    assert_eq!(count, 3);
    assert_eq!(scene.skin_matrices[offset as usize].cols, preview.matrices.palette[0].cols);
    assert_eq!(app.world.get::<SkinMatrices>(owner).unwrap().palette[0].cols, pose);
    assert_eq!(undo_len(&app), history);
    assert!(command("Rig3dRemoveAim", &mut state, &mut app));
    assert!(sample(&state, &app, owner).is_none());
}

#[test]
fn rig_3d_inspector_layout_and_field_interaction() {
    let (_stage, mut state, mut app, owner, config) = fixture();
    state.focus_panel = FocusPanel::Inspector;
    let mut input = EditorInputController::default();
    for width in [200.0, 368.0] {
        for id in ["Rig3dTime", "Rig3dClip_0", "Rig3dMask_0", "Rig3dRoot", "Rig3dChain", "Rig3dTarget_0", "Rig3dPole_2"] {
            state.insp_scroll = 0.0;
            let tree = layout_at(&app, &state, false, width);
            let bounds = find_rect(&tree, "InspectorBody").unwrap();
            let target = find_rect(&tree, id).unwrap();
            state.insp_scroll = (target.y - bounds.y - bounds.height * 0.5).max(0.0);
            let tree = layout_at(&app, &state, false, width);
            let target = visible_hit(&tree, bounds, id, 64.0).unwrap();
            if id != "Rig3dTarget_0" { continue; }
            input.cursor_px = [target.x + target.width * 0.5, target.y + target.height * 0.5];
            input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
            input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
            assert_eq!(state.numeric_field.as_deref(), Some(id));
            let history = undo_len(&app);
            state.numeric_draft = "0.75".into();
            crate::inspector_2d_actions::commit_field(&mut state, &mut app);
            assert_eq!(app.world.get::<SerializedRig3D>(owner).unwrap().two_bone_ik.as_ref().unwrap().target[0], 0.75);
            assert_eq!(undo_len(&app), history + 1);
            assert!(state.undo(&mut app).is_some());
            assert_eq!(app.world.get::<SerializedRig3D>(owner), Some(&config));
        }
    }
    let history = undo_len(&app);
    assert!(command("Rig3dClip_0", &mut state, &mut app));
    assert!(picker_entries(&state, &app, 640.0).is_some());
    assert!(command("Rig3dChoice_Rig3dClip_0_0", &mut state, &mut app));
    assert_eq!(app.world.get::<SerializedRig3D>(owner).unwrap().layers[0].clip_key, "animation#4");
    assert_eq!(undo_len(&app), history + 1);
}

#[test]
fn rig_3d_scene_preview_drag_cancel_undo_and_play_restore() {
    let (_stage, mut state, mut app, owner, config) = fixture();
    let parent = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let local = LocalTransform { translation: [0.1, -0.1, 0.0], rotation: Quat::from_rotation_z(0.25).to_array(), scale: [1.3, 0.8, 1.0], ..LocalTransform::IDENTITY };
    app.world.entity_mut(parent).insert(local);
    app.world.entity_mut(owner).insert(ParentEntity(parent));
    app.tick_edit_only();
    let author_local = *app.world.get::<LocalTransform>(owner).unwrap();
    let author_palette = app.world.get::<SkinMatrices>(owner).unwrap().palette.iter().map(|m| m.cols).collect::<Vec<_>>();
    let author_time = app.world.get::<AnimatorStateMachine>(owner).unwrap().current_time;
    let history = undo_len(&app);
    assert!(validate_capture_preview(&state, &app, owner, 0.0).is_err());
    let initial = sample(&state, &app, owner).unwrap().unwrap();
    let shared = sample_config(&state, &app, owner, &config).unwrap();
    assert!(Arc::ptr_eq(&initial, &shared));
    assert!(command("Rig3dTime", &mut state, &mut app));
    state.numeric_draft = "0.5".into();
    assert!(finish_field(&mut state, &mut app, false));
    let preview = sample(&state, &app, owner).unwrap().unwrap();
    assert!(!Arc::ptr_eq(&initial, &preview));
    assert!(validate_capture_preview(&state, &app, owner, 0.5).is_ok());
    assert!(validate_capture_preview(&state, &app, owner, 0.25).is_err());
    let preview_model = model(&app, owner, &preview).unwrap();
    let parent_model = app.world.get::<WorldTransform>(parent).unwrap().to_mat4();
    let preview_local = WorldTransform::from_affine(preview.owner_local.unwrap().to_affine()).to_mat4();
    assert_eq!(preview_model, parent_model * preview_local);
    assert_ne!(preview_model, app.world.get::<WorldTransform>(owner).unwrap().to_mat4());
    assert_eq!(app.world.get::<AnimatorStateMachine>(owner).unwrap().current_time, author_time);
    assert_eq!(app.world.get::<SkinMatrices>(owner).unwrap().palette.iter().map(|m| m.cols).collect::<Vec<_>>(), author_palette);
    assert_eq!(undo_len(&app), history);

    let mut tree = UiTree::new();
    let root = tree.spawn("scene_view", WidgetKind::Panel, UiStyle { width: Some(640.0), height: Some(480.0), ..Default::default() });
    tree.set_root(root);
    tree.compute_layout(640.0, 480.0);
    let viewport = find_rect(&tree, "scene_view").unwrap();
    let ik = config.two_bone_ik.as_ref().unwrap();
    let mut input = EditorInputController::default();
    for (i, point) in [ik.target, ik.pole, ik.target].into_iter().enumerate() {
        let start = scene::screen(&state, viewport, preview_model.transform_point3(Vec3::from_array(point))).unwrap();
        input.cursor_px = start.to_array();
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert!(state.rig_3d.drag.is_some());
        let before_move = sample(&state, &app, owner).unwrap().unwrap();
        input.handle_cursor_moved(start.x + 20.0, start.y + 8.0, Some(&tree), &mut state, &mut app);
        let after_move = sample(&state, &app, owner).unwrap().unwrap();
        assert!(!Arc::ptr_eq(&before_move, &after_move));
        assert!(Arc::ptr_eq(&after_move, &sample(&state, &app, owner).unwrap().unwrap()));
        assert_eq!(app.world.get::<SerializedRig3D>(owner), Some(&config));
        assert_eq!(undo_len(&app), history);
        match i {
            0 => {
                assert!(input.dismiss_editor_escape(&mut state, &mut app));
                assert!(state.rig_3d.drag.is_none());
            }
            1 => {
                input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
                let changed = app.world.get::<SerializedRig3D>(owner).unwrap().two_bone_ik.as_ref().unwrap();
                assert_eq!(changed.target, ik.target);
                assert_ne!(changed.pole, ik.pole);
                assert_eq!(undo_len(&app), history + 1);
                assert_eq!(state.undo(&mut app).as_deref(), Some("Move 3D IK Handle"));
                assert_eq!(app.world.get::<SerializedRig3D>(owner), Some(&config));
            }
            _ => {
                state.enter_play_mode(&mut app);
                assert!(state.is_playing);
                assert!(state.rig_3d.drag.is_none() && state.rig_3d.time.is_none());
                assert!(sample(&state, &app, owner).is_none());
                state.toggle_pause();
                assert!(sample(&state, &app, owner).is_none());
                state.step_play_frame(&mut app);
                state.exit_play_mode(&mut app);
                let restored = state.selected.unwrap();
                assert_eq!(app.world.get::<SerializedRig3D>(restored), Some(&config));
                assert_eq!(app.world.get::<LocalTransform>(restored).unwrap().translation, author_local.translation);
            }
        }
    }
}
