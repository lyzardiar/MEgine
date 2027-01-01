use super::*;
use crate::{controls::EditorInputController, inspector_components::physics_3d::verification::{layout_at, visible_hit}, state::FocusPanel, workspace::find_rect};
use me_anim::{AnimatorStateMachine, FootGroundHit3D, FootGroundingHits3D, SkinMatrices};
use me_asset::{CookedMesh, ModelSource, gltf_skin::{CookedAnimChannel, CookedAnimClip, CookedAnimInterpolation, CookedGltfModel, CookedJoint, CookedJointPose, CookedJointTrack, CookedSkin}};
use me_base::{Quat, Vec3};
use me_ecs::LocalTransform;
use me_render::MeshRenderer;
use me_scene::{RigAvatarMask3D, RigConstraint3D, RigJointRef3D, RigLayer3D, RigRootMotion3D, RigTwoBoneIk3D, TransactionLog, skinning_3d};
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
        source_animation_index, tracks: tracks.clone(), cubic_spline_downgraded: false, morph_tracks: Vec::new() }).to_vec();
    let model = CookedGltfModel { material: Default::default(), materials: Vec::new(), sections: Vec::new(),
        mesh: CookedMesh { vertices: Vec::new(), indices: Vec::new(), aabb_min: [0.0; 3], aabb_max: [2.0, 1.0, 0.0], sphere_center: [1.0, 0.0, 0.0], sphere_radius: 1.0 },
        skin: Some(Ok(CookedSkin { vertices: Vec::new(), joints, clips })), warnings: Vec::new(),
        morph_targets: Vec::new(), morph_default_weights: Vec::new() };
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
        ..Default::default()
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

fn set_num(state: &mut EditorState, app: &mut App, id: &str, value: &str) {
    assert!(command(id, state, app), "command failed for {id}");
    assert_eq!(state.numeric_field.as_deref(), Some(id), "expected numeric field {id}");
    state.numeric_draft = value.into();
    assert!(finish_field(state, app, false), "finish_field failed for {id}");
}

#[test]
fn rig_3d_prefab_anchor_maps_constraints_and_foot_ik() {
    assert_eq!(prefab_anchor(me_scene::RIG_LAYERS_FIELD), Some(LAYERS));
    assert_eq!(prefab_anchor(me_scene::RIG_ROOT_MOTION_FIELD), Some(ROOT));
    assert_eq!(prefab_anchor(me_scene::RIG_TWO_BONE_IK_FIELD), Some(IK));
    assert_eq!(prefab_anchor(me_scene::RIG_CONSTRAINTS_FIELD), Some(CONSTRAINTS));
    assert_eq!(prefab_anchor(me_scene::RIG_FOOT_IK_FIELD), Some(FOOT_IK));
    assert_eq!(prefab_anchor("rig_3d.unknown"), None);
}

#[test]
fn rig_3d_multi_bone_constraints_crud_reorder_and_undo_redo() {
    let (_stage, mut state, mut app, owner, _) = fixture();
    assert!(commit(&mut state, &mut app, owner, SerializedRig3D::default(), "Clear fixture rig"));
    let h0 = undo_len(&app);

    for add_id in ["Rig3dConAddIk", "Rig3dConAddAim", "Rig3dConAddParent", "Rig3dConAddRot", "Rig3dConAddPos"] {
        assert!(command(add_id, &mut state, &mut app));
    }
    assert_eq!(undo_len(&app), h0 + 5);
    let rig = app.world.get::<SerializedRig3D>(owner).unwrap();
    assert_eq!(rig.constraints.len(), 5);
    assert!(matches!(rig.constraints[0], RigConstraint3D::TwoBoneIk(_)));
    assert!(matches!(rig.constraints[1], RigConstraint3D::Aim(_)));
    assert!(matches!(rig.constraints[2], RigConstraint3D::Parent(_)));
    assert!(matches!(rig.constraints[3], RigConstraint3D::Rotation(_)));
    assert!(matches!(rig.constraints[4], RigConstraint3D::Position(_)));

    // Edit Aim weight & target; verify zero axis rejected without mutating.
    set_num(&mut state, &mut app, "Rig3dConWeight_1", "0.5");
    set_num(&mut state, &mut app, "Rig3dConAimTgt_1_0", "2.5");
    set_num(&mut state, &mut app, "Rig3dConAimAxis_1_2", "0.0");
    let rig = app.world.get::<SerializedRig3D>(owner).unwrap();
    match &rig.constraints[1] {
        RigConstraint3D::Aim(a) => {
            assert_eq!(a.weight, 0.5);
            assert_eq!(a.target[0], 2.5);
            assert_eq!(a.local_axis, [0.0, 0.0, 1.0]);
        }
        _ => panic!("expected Aim constraint"),
    }

    // Toggle constraint enabled and Parent toggles.
    assert!(command("Rig3dConEn_1", &mut state, &mut app));
    assert!(command("Rig3dConParT_2", &mut state, &mut app));
    assert!(command("Rig3dConParR_2", &mut state, &mut app));
    let rig = app.world.get::<SerializedRig3D>(owner).unwrap();
    assert!(matches!(&rig.constraints[1], RigConstraint3D::Aim(a) if !a.enabled));
    assert!(matches!(&rig.constraints[2], RigConstraint3D::Parent(p) if !p.affect_translation && !p.affect_rotation));

    // Edit Parent / Rotation / Position / TwoBoneIk offsets and targets.
    set_num(&mut state, &mut app, "Rig3dConIkTgt_0_1", "1.25");
    set_num(&mut state, &mut app, "Rig3dConParOff_2_0", "0.25");
    set_num(&mut state, &mut app, "Rig3dConParRot_2_1", "30.0");
    set_num(&mut state, &mut app, "Rig3dConRotOff_3_2", "45.0");
    set_num(&mut state, &mut app, "Rig3dConPosOff_4_1", "-0.5");
    let rig = app.world.get::<SerializedRig3D>(owner).unwrap();
    assert!(matches!(&rig.constraints[0], RigConstraint3D::TwoBoneIk(c) if c.target[1] == 1.25));
    assert!(matches!(&rig.constraints[2], RigConstraint3D::Parent(c) if c.translation_offset[0] == 0.25 && c.rotation_offset_deg[1] == 30.0));
    assert!(matches!(&rig.constraints[3], RigConstraint3D::Rotation(c) if c.offset_deg[2] == 45.0));
    assert!(matches!(&rig.constraints[4], RigConstraint3D::Position(c) if c.offset[1] == -0.5));

    // Parent joint picker excludes source_joint (3 joints -> 2 options).
    assert!(command("Rig3dConJoint_2", &mut state, &mut app));
    let (_, entries) = picker_entries(&state, &app, 640.0).unwrap();
    assert_eq!(entries.len(), 2);
    assert!(command("Rig3dChoice_Rig3dConJoint_2_1", &mut state, &mut app));

    // Reorder: move Aim up (swap 0 & 1), then down (restore).
    assert!(command("Rig3dConUp_1", &mut state, &mut app));
    assert!(matches!(app.world.get::<SerializedRig3D>(owner).unwrap().constraints[0], RigConstraint3D::Aim(_)));
    assert!(command("Rig3dConDown_0", &mut state, &mut app));
    assert!(matches!(app.world.get::<SerializedRig3D>(owner).unwrap().constraints[0], RigConstraint3D::TwoBoneIk(_)));

    // Remove + Undo + Redo.
    let before_rm = app.world.get::<SerializedRig3D>(owner).unwrap().clone();
    assert!(command("Rig3dConRm_4", &mut state, &mut app));
    assert_eq!(app.world.get::<SerializedRig3D>(owner).unwrap().constraints.len(), 4);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<SerializedRig3D>(owner), Some(&before_rm));
    assert!(state.redo(&mut app).is_some());
    assert_eq!(app.world.get::<SerializedRig3D>(owner).unwrap().constraints.len(), 4);
}

#[test]
fn rig_3d_foot_grounding_ik_authoring_and_undo_redo() {
    let (_stage, mut state, mut app, owner, _) = fixture();
    assert!(commit(&mut state, &mut app, owner, SerializedRig3D::default(), "Clear fixture rig"));
    let h0 = undo_len(&app);

    assert!(command("Rig3dFootAdd", &mut state, &mut app));
    assert!(command("Rig3dFootAddChain", &mut state, &mut app));
    assert_eq!(undo_len(&app), h0 + 2);
    let foot_ik = app.world.get::<SerializedRig3D>(owner).unwrap().foot_ik.as_ref().unwrap();
    assert_eq!(foot_ik.pelvis.path, vec!["Root".to_string()]);
    assert_eq!(foot_ik.feet.len(), 1);
    assert_eq!(foot_ik.feet[0].ankle.path, vec!["Root".to_string(), "Mid".to_string(), "Tip".to_string()]);

    set_num(&mut state, &mut app, "Rig3dFootWeight", "0.75");
    set_num(&mut state, &mut app, "Rig3dFootRayOff", "0.6");
    set_num(&mut state, &mut app, "Rig3dFootRayDist", "1.5");
    set_num(&mut state, &mut app, "Rig3dFootPelvisDrop", "0.3");
    set_num(&mut state, &mut app, "Rig3dFootMaxTilt", "30.0");
    set_num(&mut state, &mut app, "Rig3dFootChainHeight_0", "0.12");
    set_num(&mut state, &mut app, "Rig3dFootChainPole_0_2", "0.8");
    set_num(&mut state, &mut app, "Rig3dFootChainWeight_0", "0.9");
    // Invalid values rejected without mutation.
    set_num(&mut state, &mut app, "Rig3dFootRayDist", "0.0");
    set_num(&mut state, &mut app, "Rig3dFootMaxTilt", "95.0");
    set_num(&mut state, &mut app, "Rig3dFootChainWeight_0", "1.5");
    assert!(command("Rig3dFootAlign", &mut state, &mut app));
    assert!(command("Rig3dFootEn", &mut state, &mut app));
    let foot_ik = app.world.get::<SerializedRig3D>(owner).unwrap().foot_ik.as_ref().unwrap();
    assert_eq!(foot_ik.weight, 0.75);
    assert_eq!(foot_ik.ray_origin_offset_y, 0.6);
    assert_eq!(foot_ik.ray_distance, 1.5);
    assert_eq!(foot_ik.max_pelvis_drop, 0.3);
    assert_eq!(foot_ik.max_foot_tilt_deg, 30.0);
    assert!(!foot_ik.align_foot_rotation);
    assert!(!foot_ik.enabled);
    assert_eq!(foot_ik.feet[0].foot_height, 0.12);
    assert_eq!(foot_ik.feet[0].pole_offset[2], 0.8);
    assert_eq!(foot_ik.feet[0].weight, 0.9);

    // Pick toe, then clear it.
    assert!(command("Rig3dFootToe_0", &mut state, &mut app));
    assert!(picker_entries(&state, &app, 640.0).is_some());
    assert!(command("Rig3dChoice_Rig3dFootToe_0_2", &mut state, &mut app));
    assert!(app.world.get::<SerializedRig3D>(owner).unwrap().foot_ik.as_ref().unwrap().feet[0].toe.is_some());
    assert!(command("Rig3dFootToeClr_0", &mut state, &mut app));
    assert!(app.world.get::<SerializedRig3D>(owner).unwrap().foot_ik.as_ref().unwrap().feet[0].toe.is_none());

    // Remove chain, remove foot_ik, then undo/redo.
    assert!(command("Rig3dFootChainRm_0", &mut state, &mut app));
    assert!(app.world.get::<SerializedRig3D>(owner).unwrap().foot_ik.as_ref().unwrap().feet.is_empty());
    let before_rm = app.world.get::<SerializedRig3D>(owner).unwrap().clone();
    assert!(command("Rig3dFootRm", &mut state, &mut app));
    assert!(app.world.get::<SerializedRig3D>(owner).and_then(|r| r.foot_ik.as_ref()).is_none());
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<SerializedRig3D>(owner), Some(&before_rm));
    assert!(state.redo(&mut app).is_some());
    assert!(app.world.get::<SerializedRig3D>(owner).and_then(|r| r.foot_ik.as_ref()).is_none());
}

#[test]
fn rig_3d_outlines_render_constraints_and_foot_ik_without_legacy_ik() {
    let (_stage, mut state, mut app, owner, _) = fixture();
    assert!(commit(&mut state, &mut app, owner, SerializedRig3D::default(), "Clear fixture rig"));
    assert!(outlines(&app, &state).is_empty());

    // Add all 5 constraint types with legacy two_bone_ik = None.
    for add_id in ["Rig3dConAddIk", "Rig3dConAddAim", "Rig3dConAddParent", "Rig3dConAddRot", "Rig3dConAddPos"] {
        assert!(command(add_id, &mut state, &mut app));
    }
    let with_constraints = outlines(&app, &state).len();
    assert!(with_constraints > 10, "expected constraint gizmo segments, got {with_constraints}");

    // Add foot grounding IK + chain and confirm downward ray adds segments.
    assert!(command("Rig3dFootAdd", &mut state, &mut app));
    assert!(command("Rig3dFootAddChain", &mut state, &mut app));
    let with_foot_ray = outlines(&app, &state).len();
    assert!(with_foot_ray > with_constraints, "expected foot ray gizmo segments");

    // Add grounded FootGroundingHits3D and confirm hit marker + normal add segments.
    app.world.entity_mut(owner).insert(FootGroundingHits3D {
        hits: vec![FootGroundHit3D { grounded: true, point_model: Vec3::new(2.0, -0.2, 0.0), normal_model: Vec3::Y }],
        state: Default::default(),
    });
    let with_hit = outlines(&app, &state).len();
    assert!(with_hit > with_foot_ray, "expected grounded hit marker segments");

    // Verify new folds and controls lay out cleanly at width 368.
    let tree = layout_at(&app, &state, false, 368.0);
    assert!(find_rect(&tree, "Rig3dConAddAim").is_some());
    assert!(find_rect(&tree, "Rig3dFootAddChain").is_some());
}

#[test]
fn rig_3d_foot_ray_is_world_vertical_and_hits_render_in_play_mode() {
    let (_stage, mut state, mut app, owner, _) = fixture();
    assert!(commit(&mut state, &mut app, owner, SerializedRig3D::default(), "Clear fixture rig"));
    assert!(command("Rig3dFootAdd", &mut state, &mut app));
    assert!(command("Rig3dFootAddChain", &mut state, &mut app));
    let ray_distance = app.world.get::<SerializedRig3D>(owner).unwrap().foot_ik.as_ref().unwrap().ray_distance;

    // Scale owner to 0.5x and rotate around Z; foot ray must remain vertical -Y in world space with exact length ray_distance.
    app.world.entity_mut(owner).insert(LocalTransform {
        translation: [1.0, 2.0, 0.0],
        rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_4).to_array(),
        scale: [0.5, 0.5, 0.5],
        ..LocalTransform::IDENTITY
    });
    app.tick_edit_only();

    let edit_lines = outlines(&app, &state);
    let ray_color = [0.96, 0.65, 0.14, 1.0];
    let ray = edit_lines.iter().find_map(|l| match l.shape {
        me_render::ColliderOutlineShape3D::Segment { to, color } if color == ray_color => Some((l.center, to)),
        _ => None,
    }).expect("expected ungrounded foot IK ray segment");
    let delta = ray.1 - ray.0;
    assert!(delta.x.abs() < 1e-4 && delta.z.abs() < 1e-4, "foot ray must be vertical in world space, got {delta:?}");
    assert!((delta.y + ray_distance).abs() < 1e-4, "foot ray must point -Y with exact ray_distance {ray_distance}, got {delta:?}");

    // During Play mode, outlines() must still render live foot grounding hit markers & normals.
    state.is_playing = true;
    let play_without_hit = outlines(&app, &state).len();
    assert!(play_without_hit > 0, "expected read-only rig outlines during Play mode");
    app.world.entity_mut(owner).insert(FootGroundingHits3D {
        hits: vec![FootGroundHit3D { grounded: true, point_model: Vec3::new(2.0, -0.2, 0.0), normal_model: Vec3::Y }],
        state: Default::default(),
    });
    let play_with_hit = outlines(&app, &state).len();
    assert!(play_with_hit > play_without_hit, "expected live foot grounding hit markers during Play mode");
}
