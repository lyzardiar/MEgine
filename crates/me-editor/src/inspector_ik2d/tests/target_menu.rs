use super::*;
use crate::menu_engine::MenuEntry;
use winit::keyboard::KeyCode;

fn target_fixture() -> (App, EditorState, Entity) {
    let (mut app, mut state, host) = rig_fixture("TwoJointArm");
    invoke(&mut app, &mut state, "Btn_IkAddChain");
    (app, state, host)
}

#[test]
fn ik_target_menu_search_and_pages_preserve_binding_until_a_visible_choice() {
    let (mut app, mut state, host) = target_fixture();
    let mut targets = Vec::new();
    for i in 0..13 {
        targets.push(app.world.spawn((SceneName(format!("Test Goal {i:02}")), LocalTransform::IDENTITY, me_ecs::SceneRecordId(90500 + i))).id());
    }
    let slot = "Slot_IkTarget_1";
    let ids = |state: &EditorState, app: &App| -> Vec<String> {
        picker_entries(state, app, slot).unwrap().into_iter().filter_map(|row| match row {
            MenuEntry::Item { id, enabled: true, .. } => Some(id), _ => None,
        }).collect()
    };
    let key = |state: &mut EditorState, app: &mut App, code, text, ctrl| {
        assert!(picker_key(state, app, code, text, ctrl, false));
    };
    invoke(&mut app, &mut state, slot);
    invoke(&mut app, &mut state, "Input_IkTargetSearch");
    key(&mut state, &mut app, None, Some("Test Goal"), false);
    let first = ids(&state, &app);
    assert!(first.contains(&"CanvasPickerNext".into()));
    let before = app.world.resource::<TransactionLog>().undo_len();
    invoke(&mut app, &mut state, "CanvasPickerNext");
    let last = format!("IkChoice_{slot}_{}", targets[12].to_bits());
    assert!(ids(&state, &app).contains(&last) && !first.contains(&last));
    invoke(&mut app, &mut state, "CanvasPickerPrevious");
    assert_eq!(ids(&state, &app), first);
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].target, RuntimeIkTargetBinding::Unassigned);
    key(&mut state, &mut app, Some(KeyCode::KeyA), None, true);
    key(&mut state, &mut app, None, Some("#90512x"), false);
    assert!(!ids(&state, &app).contains(&last));
    key(&mut state, &mut app, Some(KeyCode::Backspace), None, false);
    assert!(ids(&state, &app).contains(&last));
    let hidden = format!("IkChoice_{slot}_{}", targets[0].to_bits());
    invoke(&mut app, &mut state, &hidden);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before);
    invoke(&mut app, &mut state, &last);
    assert!(matches!(app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].target,
        RuntimeIkTargetBinding::Entity { entity, .. } if entity == targets[12]));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].target, RuntimeIkTargetBinding::Unassigned);
    invoke(&mut app, &mut state, slot);
    key(&mut state, &mut app, Some(KeyCode::Escape), None, false);
    assert_eq!(state.open_menu, crate::state::OpenMenu::None);
    check_joint_pages(&mut app, &mut state, host);
}

fn test_rig(app: &mut App, state: &mut EditorState, parent: fn(u32) -> u32) -> impl Drop + use<> {
    use me_asset::{AssetMeta, sprite_rig::SpriteRig2DAsset};
    use me_render::sprite_skin::SpriteRigAssets2D;
    struct Project(std::path::PathBuf);
    impl Drop for Project {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    let original = state.project_root.join("assets/sprite-ik-2d/Rigs/TwoJointArm.spriterig.ron");
    let project = Project(state.project_root.join("tmp/docs-artifacts/editor-wave2/ik-joint-pages")
        .join(format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos())));
    let asset = project.0.join("assets/sprite-ik-2d/Rigs/TwoJointArm.spriterig.ron");
    std::fs::create_dir_all(asset.parent().unwrap()).unwrap();
    let mut rig = SpriteRig2DAsset::load(&original).unwrap();
    let child = rig.skeleton.joints[1].clone();
    for id in 3..=13 {
        rig.skeleton.joints.push(me_asset::sprite_rig::Joint2DDef {
            id, parent_id: Some(parent(id)), name: format!("Joint {id}"), ..child.clone()
        });
    }
    rig.skeleton.next_joint_id = 14;
    rig.validate().unwrap();
    std::fs::write(&asset, ron::ser::to_string(&rig).unwrap()).unwrap();
    std::fs::copy(AssetMeta::sidecar_path(&original), AssetMeta::sidecar_path(&asset)).unwrap();
    state.project_root = project.0.clone();
    state.assets_root = project.0.join("assets");
    SpriteRigAssets2D::sync(&mut app.world, &project.0);
    project
}

fn check_joint_pages(app: &mut App, state: &mut EditorState, host: Entity) {
    let _project = test_rig(app, state, |id| id - 1);
    let slot = "Pick_IkRootJoint_1";
    let first_choice = format!("IkChoice_{slot}_1");
    let last_choice = format!("IkChoice_{slot}_12");
    let visible = |state: &EditorState, app: &App| -> Vec<String> {
        picker_entries(state, app, slot).unwrap().into_iter().filter_map(|row| match row {
            MenuEntry::Item { id, enabled: true, .. } => Some(id), _ => None,
        }).collect()
    };
    let saved = author::snapshot(&app.world, app.world.get::<SpriteIk2D>(host).unwrap());
    let depth = app.world.resource::<TransactionLog>().undo_len();
    invoke(app, state, slot);
    let first = visible(state, app);
    assert!(first.contains(&first_choice) && !first.contains(&last_choice));
    invoke(app, state, "CanvasPickerNext");
    let last = visible(state, app);
    assert!(last.contains(&last_choice) && !last.contains(&first_choice));
    invoke(app, state, "CanvasPickerPrevious");
    assert_eq!(visible(state, app), first);
    invoke(app, state, &last_choice);
    assert_eq!(author::snapshot(&app.world, app.world.get::<SpriteIk2D>(host).unwrap()), saved);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth);
    invoke(app, state, "CanvasPickerNext");
    invoke(app, state, &last_choice);
    let chain = &app.world.get::<SpriteIk2D>(host).unwrap().solvers[0];
    assert_eq!((chain.root_joint_id, chain.mid_joint_id), (12, 13));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
    state.undo(app).unwrap();
    assert_eq!(author::snapshot(&app.world, app.world.get::<SpriteIk2D>(host).unwrap()), saved);

    // A wrist can have children. It must still be available as the end of a limb.
    invoke(app, state, "Btn_IkFromTip");
    let tip = "IkChoice_Btn_IkFromTip_12";
    invoke(app, state, tip);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth);
    invoke(app, state, "CanvasPickerNext");
    invoke(app, state, tip);
    let chain = &app.world.get::<SpriteIk2D>(host).unwrap().solvers[1];
    assert_eq!((chain.root_joint_id, chain.mid_joint_id, chain.effector), (10, 11, IkEffector2D::Joint { tip_joint_id: 12 }));
    assert!(chain.target.resolve_target(&app.world).is_some());
}

#[test]
fn ik_branch_picker_cancels_without_edits_and_round_trips_an_animated_tip() {
    let (mut app, mut state, host) = target_fixture();
    let _project = test_rig(&mut app, &mut state, |_| 2);
    invoke(&mut app, &mut state, "Pick_IkMidJoint_1");
    invoke(&mut app, &mut state, "IkChoice_Pick_IkMidJoint_1_2");
    let mut pose = me_render::sprite_skin::SpriteSkinPose2D::default();
    let offset = [1.25, -0.75];
    pose.overrides.insert(13, me_base::JointPose2D { translation: offset, rotation_deg: 35.0, scale: [1.0; 2] });
    app.world.entity_mut(host).insert(pose);
    let chain = |app: &App| app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].clone();
    let depth = app.world.resource::<TransactionLog>().undo_len();
    let joint = "Btn_IkEffModeJoint_1";
    let last = "IkChoice_Btn_IkEffModeJoint_1_13";
    invoke(&mut app, &mut state, joint);
    assert_eq!(state.canvas_picker.as_deref(), Some(joint));
    state.close_menus();
    invoke(&mut app, &mut state, last);
    assert_eq!(chain(&app).effector, IkEffector2D::default());
    invoke(&mut app, &mut state, joint);
    invoke(&mut app, &mut state, last);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth);
    invoke(&mut app, &mut state, "CanvasPickerNext");
    invoke(&mut app, &mut state, last);
    let selected = IkEffector2D::Joint { tip_joint_id: 13 };
    assert_eq!(chain(&app).effector, selected);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
    invoke(&mut app, &mut state, "Chk_IkConstrainRot_1");
    invoke(&mut app, &mut state, "Btn_IkEffModeOffset_1");
    assert_eq!(chain(&app).effector, IkEffector2D::LocalOffset { offset });
    assert!(!chain(&app).constrain_effector_rotation);
    state.undo(&mut app).unwrap();
    assert_eq!(chain(&app).effector, selected);
    assert!(chain(&app).constrain_effector_rotation);
    state.redo(&mut app).unwrap();
    invoke(&mut app, &mut state, joint);
    assert_eq!(chain(&app).effector, selected);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 4);
}

#[test]
fn ik_manager_reset_keeps_next_chain_id_and_never_redirects_remove() {
    let (mut app, mut state, host) = target_fixture();
    invoke(&mut app, &mut state, "Btn_IkAddChain");
    let saved = author::snapshot(&app.world, app.world.get::<SpriteIk2D>(host).unwrap());
    let other = app.world.spawn((SceneName("Other Arm".into()), LocalTransform::IDENTITY, SpriteIk2D::default())).id();
    let depth = app.world.resource::<TransactionLog>().undo_len();
    invoke(&mut app, &mut state, "CompMenu_SpriteIk2D");
    state.select_entity(Some(other), &app);
    invoke(&mut app, &mut state, "Remove_SpriteIk2D");
    assert!(app.world.get::<SpriteIk2D>(other).is_some());
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth);
    state.select_entity(Some(host), &app);
    invoke(&mut app, &mut state, "CompMenu_SpriteIk2D");
    invoke(&mut app, &mut state, "Reset_SpriteIk2D");
    let reset = app.world.get::<SpriteIk2D>(host).unwrap();
    assert!(reset.solvers.is_empty());
    assert_eq!(reset.next_solver_id, saved.next_solver_id);
    invoke(&mut app, &mut state, "Btn_IkAddChain");
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].id, saved.next_solver_id);
    state.undo(&mut app).unwrap();
    state.undo(&mut app).unwrap();
    assert_eq!(author::snapshot(&app.world, app.world.get::<SpriteIk2D>(host).unwrap()), saved);
}
