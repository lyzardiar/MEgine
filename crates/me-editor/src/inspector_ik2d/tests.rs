//! Headless authoring and geometry regression checks for the IK Inspector.
use super::*;
use crate::control_actions::handle_unity_command;
use me_base::Vec3;
use me_ecs::LocalTransform;
use me_render::SpriteRenderer;
use me_scene::{SceneName, TransactionLog};

#[cfg(test)]
#[path = "tests/target_menu.rs"]
mod target_menu;
mod alignment;
mod from_tip;
mod prerequisites;

fn rig_fixture(name: &str) -> (App, EditorState, Entity) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    state.project_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().to_owned();
    state.assets_root = state.project_root.join("assets");
    let host = app.world.spawn((SceneName("Arm".into()), LocalTransform::IDENTITY, SpriteRenderer::default(), SpriteIk2D::default())).id();
    state.select_entity(Some(host), &app);
    let rig = state.assets_root.join(format!("sprite-ik-2d/Rigs/{name}.spriterig.ron"));
    assert!(crate::inspector_skin2d::drop_rig(&mut state, &mut app, host, &rig));
    (app, state, host)
}

fn invoke(app: &mut App, state: &mut EditorState, id: &str) {
    assert!(handle_unity_command(id, state, app, None), "{id}");
}

fn layout(app: &App, state: &EditorState, host: Entity, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(2000.0), ..Default::default() });
    tree.set_root(root);
    component(&mut tree, app, state, root, host, width);
    tree.compute_layout(width, 2000.0);
    tree
}

#[test]
fn sprite_ik_inspector_authoring_and_compact_geometry() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    state.project_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().to_owned();
    state.assets_root = state.project_root.join("assets");
    let host = app.world.spawn((SceneName("Arm".into()), LocalTransform::IDENTITY, SpriteRenderer::default())).id();
    state.select_entity(Some(host), &app);
    invoke(&mut app, &mut state, "AddComp_SpriteIk2D");
    let count = app.world.resource::<TransactionLog>().undo_len();
    invoke(&mut app, &mut state, "AddComp_SpriteIk2D");
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count);
    assert!(crate::workspace::find_rect(&layout(&app, &state, host, 200.0), "Banner_IkMissingSkin2D").is_some());
    invoke(&mut app, &mut state, "Btn_IkAddSpriteSkin2D");
    assert!(crate::workspace::find_rect(&layout(&app, &state, host, 200.0), "Banner_IkUnassignedRig").is_some());
    let rig = state.assets_root.join("sprite-ik-2d/Rigs/TwoJointArm.spriterig.ron");
    assert!(crate::inspector_skin2d::drop_rig(&mut state, &mut app, host, &rig));
    invoke(&mut app, &mut state, "Btn_IkAddChain");
    let count = app.world.resource::<TransactionLog>().undo_len();
    invoke(&mut app, &mut state, "Pick_IkMidJoint_1");
    invoke(&mut app, &mut state, "IkChoice_Pick_IkMidJoint_1_2");
    let chain = &app.world.get::<SpriteIk2D>(host).unwrap().solvers[0];
    assert_eq!((chain.root_joint_id, chain.mid_joint_id, chain.effector), (1, 2, IkEffector2D::default()));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count + 1);
    let me_scene::SceneOp::CreateSpriteIkTarget2D { host_bits, solver_id, name, local } = goals::target_request(&app, &state, host, chain).unwrap() else { panic!("wrong target operation") };
    assert_eq!((host_bits, solver_id), (host.to_bits(), 1));
    assert_eq!(name, "Arm_IK Chain 1_Target");
    assert!(local.translation_vec().abs_diff_eq(Vec3::new(2.0, 0.0, 0.0), 1e-5));
    let count = app.world.resource::<TransactionLog>().undo_len();
    assert!(super::input::press_slider(&mut state, &mut app, "Slider_IkChainWeight_1", Some(0.25)));
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].weight, 0.25);
    assert!(cancel(&mut state, &mut app));
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].weight, 1.0);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count);
    invoke(&mut app, &mut state, "Input_IkOffsetX_1");
    state.numeric_draft = "-12.345".into();
    assert!(preview_field(&state, &mut app));
    crate::inspector_2d_actions::commit_field(&mut state, &mut app);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count + 1);
    let target = app.world.spawn((SceneName("Goal".into()), LocalTransform::IDENTITY)).id();
    drop_target(&mut state, &mut app, "Slot_IkTarget_1", host);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count + 1);
    drop_target(&mut state, &mut app, "Slot_IkTarget_1", target);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count + 2);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].target, RuntimeIkTargetBinding::Unassigned);

    app.world.get_mut::<SpriteIk2D>(host).unwrap().solvers[0].target = RuntimeIkTargetBinding::Missing(u64::MAX);
    for width in [200.0, 240.0, 320.0] {
        let tree = layout(&app, &state, host, width);
        let rect = |name| crate::workspace::find_rect(&tree, name).unwrap_or_else(|| panic!("{width}: missing {name}"));
        let body = rect("Panel_IkChain_1");
        let slot = rect("Slot_IkTarget_1");
        let missing = rect("Slot_IkTarget_1::lbl");
        assert!(missing.x + missing.width <= slot.x + slot.width + 0.1);
        assert!(target_text(&app.world, RuntimeIkTargetBinding::Missing(u64::MAX), slot.width).0.ends_with("(#18446744073709551615)"));
        for key in ["Slot_IkTarget_1", "Btn_IkClearTarget_1", "Input_IkOffsetX_1", "Slider_IkChainWeight_1", "Btn_IkFlipBend_1"] {
            let r = rect(key);
            assert!(r.width >= 20.0 && r.x >= body.x && r.x + r.width <= body.x + body.width + 0.1, "{width}: {key} {r:?}");
            let hit = tree.hit_test(r.x + r.width / 2.0, r.y + r.height / 2.0).unwrap();
            assert_eq!(crate::controls_ctx::resolve_hit(&tree, hit).unwrap().0, key);
        }
        let create = rect("Btn_IkCreateTarget_1");
        if width < 320.0 { assert!(create.y >= slot.y + slot.height); }
        else { assert!((create.y - slot.y).abs() < 0.1 && create.x >= slot.x + slot.width); }
        let input = rect("Input_IkGlobalWeight");
        let slider = rect("Slider_IkGlobalWeight");
        if width == 200.0 { assert!(slider.y >= input.y + input.height); }
        else { assert!((slider.y - input.y).abs() < 3.0); }
        let thumb = rect("Slider_IkChainWeight_1::Thumb");
        let mut pointer = crate::controls::EditorInputController::default();
        pointer.cursor_px = [thumb.x + thumb.width * 0.5, thumb.y + thumb.height * 0.5];
        let before = app.world.resource::<TransactionLog>().undo_len();
        for phase in [winit::event::ElementState::Pressed, winit::event::ElementState::Released] {
            assert!(pointer.ik_inspector_pointer(winit::event::MouseButton::Left, phase, &tree, &mut state, &mut app));
            assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].weight, 1.0);
            assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before);
        }
    }
    invoke(&mut app, &mut state, "Btn_IkAddChain");
    let count = app.world.resource::<TransactionLog>().undo_len();
    invoke(&mut app, &mut state, "Btn_IkChainUp_2");
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers.iter().map(|chain| chain.id).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count + 1);
    assert!(state.undo(&mut app).is_some());
    invoke(&mut app, &mut state, "Btn_IkChainDelete_2");
    invoke(&mut app, &mut state, "Btn_IkAddChain");
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers.iter().map(|chain| chain.id).collect::<Vec<_>>(), [1, 3]);

    let mut manager = app.world.get_mut::<SpriteIk2D>(host).unwrap();
    let prototype = manager.solvers[0].clone();
    manager.solvers = (1..=16).map(|id| TwoBoneIkChain2D { id, ..prototype.clone() }).collect();
    manager.next_solver_id = 17;
    app.world.init_resource::<UiState>();
    app.world.resource_mut::<UiState>().folded.extend((1..=16).map(|id| (host, id)));
    for width in [200.0, 239.0, 240.0, 319.0, 320.0] {
        let tree = layout(&app, &state, host, width);
        for (id, caption) in [(1, "#0"), (16, "#15")] {
            let rect = |name: &str| crate::workspace::find_rect(&tree, name).unwrap();
            let label = rect(&format!("Lbl_IkOrder_{id}::lbl"));
            let name = rect(&format!("Input_IkChainName_{id}"));
            let row = rect(&format!("Row_IkHead_{id}"));
            assert!(label.width + 0.5 >= kit::measure(caption, 11.0, FontKind::Sans), "{width}: clipped {caption}");
            assert!(label.x + label.width <= name.x && name.width >= 20.0 && name.x + name.width <= row.x + row.width + 0.5);
        }
    }
}

#[test]
fn sprite_ik_locked_host_rolls_back_preview_and_rejects_stale_menu_and_target() {
    use crate::menu_engine::MenuEntry;
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    let mut ik = SpriteIk2D::default();
    assert!(ik.add_chain().is_some());
    let cid = ik.solvers[0].id;
    let host = app.world.spawn((SceneName("Arm".into()), LocalTransform::IDENTITY, ik)).id();
    let target = app.world.spawn((SceneName("Goal".into()), LocalTransform::IDENTITY)).id();
    state.select_entity(Some(host), &app);
    let before = author::snapshot(&app.world, app.world.get::<SpriteIk2D>(host).unwrap());
    let history = app.world.resource::<TransactionLog>().undo_len();
    invoke(&mut app, &mut state, "Input_IkGlobalWeight");
    state.numeric_draft = "0.25".into();
    assert!(preview_field(&state, &mut app));
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().weight, 0.25);
    state.locked_entities.insert(host.to_bits());
    state.numeric_draft = "0.15".into();
    assert!(super::input::commit_field(&mut state, &mut app, "Input_IkGlobalWeight"));
    let rows = picker_entries(&state, &app, "CompMenu_SpriteIk2D").unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| matches!(row, MenuEntry::Item { enabled: false, .. })));
    for id in ["Reset_SpriteIk2D", "Remove_SpriteIk2D", "Btn_IkAddSpriteSkin2D"] {
        invoke(&mut app, &mut state, id);
    }
    assert!(app.world.get::<SpriteSkin2D>(host).is_none());
    invoke(&mut app, &mut state, &format!("IkChoice_Slot_IkTarget_{cid}_{}", target.to_bits()));
    assert!(!author::bind(&mut state, &mut app, host, cid, Some(target)));
    assert_eq!(author::snapshot(&app.world, app.world.get::<SpriteIk2D>(host).unwrap()), before);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    state.locked_entities.remove(&host.to_bits());
    invoke(&mut app, &mut state, "CompMenu_SpriteIk2D");
    invoke(&mut app, &mut state, "Remove_SpriteIk2D");
    assert!(app.world.get::<SpriteIk2D>(host).is_none());
    assert!(state.undo(&mut app).is_some());
    assert_eq!(author::snapshot(&app.world, app.world.get::<SpriteIk2D>(host).unwrap()), before);
}
