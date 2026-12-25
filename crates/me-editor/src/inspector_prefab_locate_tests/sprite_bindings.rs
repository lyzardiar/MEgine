use super::*;
use me_base::AssetGuid;
use me_render::{SharedSpriteSkeleton2D, SpriteIk2D, SpriteSkin2D, TwoBoneIkChain2D, sprite_skin::SpritePartMember2D};
use me_scene::{SceneOp, SerializedSpriteSkin2D, SerializedTwoBoneIkChain2D, TransactionBatch};

const IK_ENABLED: &str = "sprite_ik_2d.enabled";
const IK_WEIGHT: &str = "sprite_ik_2d.weight";
const IK_SOLVERS: &str = "sprite_ik_2d.solvers";
const SKIN_ENABLED: &str = "sprite_skin_2d.enabled";
const SKIN_BINDING: &str = "sprite_skin_2d.binding";
const SKELETON_LIBRARY: &str = "shared_sprite_skeleton_2d.library";

fn fixture() -> Editor {
    let mut app = crate::build_editor_app(true);
    let template = app.world.spawn((LocalTransform::IDENTITY, SceneName("Rig Template".into()))).id();
    app.world.spawn((LocalTransform::IDENTITY, ParentEntity(template), SceneName("Rig Member".into()),
        SpriteIk2D { next_solver_id: 9, solvers: vec![TwoBoneIkChain2D { id: 2, name: "Template Chain".into(), ..Default::default() }], ..Default::default() },
        SpriteSkin2D { rig_guid: Some(AssetGuid([1; 16])), rig_path: "assets/Template.spriterig.ron".into(), ..Default::default() },
        SharedSpriteSkeleton2D { library_guid: AssetGuid([2; 16]), library_path: "assets/Template.spriteparts.ron".into() }));
    Editor::with_template(app, template)
}

fn revert(e: &mut Editor, key: &str, control: &str, tree: &UiTree) {
    e.click_control(tree, control, MouseButton::Right);
    assert_eq!(e.state.open_menu, OpenMenu::PrefabFieldContext);
    assert_eq!(e.state.prefab_ui.target.as_deref(), Some(key));
    let history = e.history();
    e.press(KeyCode::Enter, false);
    assert_eq!(e.history(), history + 1);
    assert!(!linked(&e.app, e.member).unwrap().overridden_fields.contains(key), "{key}");
}

#[test]
fn prefab_ik_locates_dynamic_controls_and_reverts_chains_without_reusing_ids() {
    let mut e = fixture();
    assert!(crate::inspector_ik2d::command("Chk_Ik2dEnabled", &mut e.state, &mut e.app));
    e.edit(IK_WEIGHT, &0.25_f32);
    e.edit(IK_SOLVERS, &vec![SerializedTwoBoneIkChain2D { id: 19, name: "Instance Chain".into(), ..Default::default() }]);
    assert!(linked(&e.app, e.member).unwrap().overridden_fields.contains(IK_ENABLED));

    e.state.canvas_fields_folded.insert("Fold_SpriteIk2D");
    e.jump(IK_WEIGHT, "Input_IkGlobalWeight");
    assert!(!e.state.canvas_fields_folded.contains("Fold_SpriteIk2D"));
    assert_eq!(linked(&e.app, e.member).unwrap().overridden_fields.len(), 3);
    assert_eq!(e.app.world.get::<SpriteIk2D>(e.member).unwrap().next_solver_id, 20);

    let tree = e.jump(IK_SOLVERS, "Btn_IkAddChain");
    assert!(e.state.prefab_ui.field_hits.borrow().iter().any(|(id, key)| id == "Btn_IkChainDelete_19" && key == IK_SOLVERS));
    assert!(!e.state.prefab_ui.field_hits.borrow().iter().any(|(id, _)| id == "Chk_Ik2dShowGizmos"));
    revert(&mut e, IK_SOLVERS, "Btn_IkAddChain", &tree);
    assert_eq!(e.app.world.get::<SpriteIk2D>(e.member).unwrap().solvers[0].name, "Template Chain");
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.app.world.get::<SpriteIk2D>(e.member).unwrap().solvers[0].name, "Instance Chain");
    e.state.redo(&mut e.app).unwrap();
    let mut ik = e.app.world.get::<SpriteIk2D>(e.member).unwrap().clone();
    assert_eq!((ik.enabled, ik.weight, ik.solvers[0].name.as_str()), (false, 0.25, "Template Chain"));
    assert_eq!(ik.add_chain(), Some(20));
    assert!(e.app.world.get::<SpriteIk2D>(e.peer).unwrap().enabled);
}

#[test]
fn prefab_ik_component_menu_restores_all_chains_without_touching_skin_overrides() {
    let mut e = fixture();
    e.edit(IK_WEIGHT, &0.5_f32);
    e.edit(IK_SOLVERS, &vec![SerializedTwoBoneIkChain2D { id: 25, ..Default::default() }]);
    e.edit(SKIN_ENABLED, &false);
    let menu = "CompMenu_SpriteIk2D";
    focus(&mut e.state, menu.into());
    let tree = e.tree(360.0);
    e.click_control(&tree, menu, MouseButton::Left);
    assert_eq!(component_context_key(&e.state).as_deref(), Some("sprite_ik_2d"));
    let tree = e.tree(360.0);
    assert!(find_rect(&tree, "Remove_SpriteIk2D").is_some());
    let before = e.history();
    e.click_control(&tree, "CompCtx_RevertComp", MouseButton::Left);
    assert_eq!(e.history(), before + 1);
    let ik = e.app.world.get::<SpriteIk2D>(e.member).unwrap();
    assert_eq!((ik.solvers[0].id, ik.weight), (2, 1.0));
    assert_eq!(linked(&e.app, e.member).unwrap().overridden_fields.iter().map(String::as_str).collect::<Vec<_>>(), [SKIN_ENABLED]);
    e.state.undo(&mut e.app).unwrap();
    let ik = e.app.world.get::<SpriteIk2D>(e.member).unwrap();
    assert_eq!((ik.solvers[0].id, ik.weight, ik.next_solver_id), (25, 0.5, 26));
}

#[test]
fn prefab_skin_and_skeleton_locate_and_revert_atomic_bindings() {
    let mut e = fixture();
    assert!(crate::inspector_skin2d::command("Chk_Skin2dEnabled", &mut e.state, &mut e.app));
    let skin = SerializedSpriteSkin2D {
        enabled: false, rig_guid: None, rig_path: String::new(),
        shared_member: Some(SpritePartMember2D { group_root_id: me_scene::scene_record_id(&e.app.world, e.root).unwrap(), category_id: 2, part_id: 4 }),
    };
    let library = SharedSpriteSkeleton2D { library_guid: AssetGuid([4; 16]), library_path: "assets/Instance.spriteparts.ron".into() };
    let entity_bits = e.member.to_bits();
    e.state.commit_tx(&mut e.app, TransactionBatch { label: "Bind Instance Rig and Library".into(), ops: vec![
        SceneOp::SetSpriteSkin2D { entity_bits, value: Some(skin.clone()) },
        SceneOp::SetSharedSpriteSkeleton2D { entity_bits, value: Some(library.clone()) },
    ] }).unwrap();
    let keys = &linked(&e.app, e.member).unwrap().overridden_fields;
    assert_eq!(keys.iter().map(String::as_str).collect::<Vec<_>>(), [SKELETON_LIBRARY, SKIN_BINDING, SKIN_ENABLED]);

    e.state.canvas_fields_folded.insert("Fold_SpriteSkin2D");
    e.state.canvas_fields_folded.insert("Fold_SkinSwapRoot");
    let tree = e.jump(SKIN_BINDING, "SkinSwapMode");
    assert!(!e.state.canvas_fields_folded.contains("Fold_SpriteSkin2D"));
    assert!(find_rect(&tree, "Slot_Skin2dRig").is_none());
    revert(&mut e, SKIN_BINDING, "SkinSwapMode", &tree);
    let restored = e.app.world.get::<SpriteSkin2D>(e.member).unwrap();
    let peer = e.app.world.get::<SpriteSkin2D>(e.peer).unwrap();
    assert_eq!((restored.rig_guid, &restored.rig_path, restored.shared_member), (peer.rig_guid, &peer.rig_path, peer.shared_member));
    assert!(!restored.enabled && peer.enabled);
    assert_eq!(e.app.world.get::<SharedSpriteSkeleton2D>(e.member), Some(&library));

    let tree = e.jump(SKELETON_LIBRARY, "SkinSwapLibrary");
    assert!(!e.state.canvas_fields_folded.contains("Fold_SkinSwapRoot"));
    revert(&mut e, SKELETON_LIBRARY, "SkinSwapLibrary", &tree);
    assert_eq!(e.app.world.get::<SharedSpriteSkeleton2D>(e.member), e.app.world.get::<SharedSpriteSkeleton2D>(e.peer));
    let tree = e.jump(SKIN_ENABLED, "Chk_Skin2dEnabled");
    revert(&mut e, SKIN_ENABLED, "Chk_Skin2dEnabled", &tree);
    assert!(e.app.world.get::<SpriteSkin2D>(e.member).unwrap().enabled);
}
