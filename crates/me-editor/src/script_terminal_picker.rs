use super::*;
use crate::inspector_panel::script_input;
use crate::state::OpenMenu;
use me_scene::TransactionLog;

fn popup(state: &mut EditorState, app: &mut App, entity: Entity, slot: u32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(480.0), height: Some(900.0), ..Default::default() });
    tree.set_root(root);
    state.script_ui.focus_order.borrow_mut().clear();
    script::build(&mut tree, app, state, root, entity, 450.0);
    tree.compute_layout(480.0, 900.0);
    assert!(script_input::press(state, app, &format!("ScriptMenu_{slot}"), [100.0, 80.0], false));
    assert_eq!(state.open_menu, OpenMenu::ScriptSlotMenu);
    script_input::attach_popup(&mut tree, root, state, app, [480.0, 900.0]);
    tree
}

fn choose(state: &mut EditorState, app: &mut App, entity: Entity, slot: u32, id: &str) {
    let tree = popup(state, app, entity, slot);
    assert!(tree.iter().any(|(_, node)| node.name == id), "{id} is disabled or absent");
    assert!(script_input::press(state, app, id, [100.0, 80.0], false));
}

#[test]
fn script_slot_menu_copy_paste_reset_move_remove_and_play_permissions() {
    let fixture = Fixture::new();
    let mut app = crate::build_editor_shell_app(true);
    let (mut state, owner) = scene(&fixture, &mut app);
    let initial = app.world.get::<ScriptComponents>(owner).unwrap().clone();
    let history = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    let before = history(&app);
    choose(&mut state, &mut app, owner, 1, "ScriptCtx_Copy");
    assert_eq!(state.script_ui.copied.as_ref(), Some(&initial.slots[0]));
    assert_eq!(history(&app), before);
    choose(&mut state, &mut app, owner, 2, "ScriptCtx_PasteValues");
    let result = actions::slot(&app, owner, 2).unwrap();
    assert_eq!(result.script_path, initial.slots[1].script_path);
    assert_eq!(result.fields, initial.slots[0].fields);
    assert_eq!(history(&app), before + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<ScriptComponents>(owner), Some(&initial));

    choose(&mut state, &mut app, owner, 2, "ScriptCtx_PasteNew");
    let new = actions::slot(&app, owner, 3).unwrap();
    assert_eq!(new.script_path, initial.slots[0].script_path);
    assert_eq!(new.fields, initial.slots[0].fields);
    state.undo(&mut app).unwrap();
    choose(&mut state, &mut app, owner, 1, "ScriptCtx_Reset");
    let fields = &actions::slot(&app, owner, 1).unwrap().fields;
    assert!(!fields.iter().any(|field| field.name == "speed"));
    assert!(fields.iter().any(|field| field.name == "label" && field.value == ScriptFieldValue::I32(12)));
    assert!(fields.iter().any(|field| field.name == "formerName"));
    state.undo(&mut app).unwrap();

    let order = |app: &App| app.world.get::<ScriptComponents>(owner).unwrap().slots.iter().map(|slot| slot.slot_id).collect::<Vec<_>>();
    choose(&mut state, &mut app, owner, 1, "ScriptCtx_MoveDown");
    assert_eq!(order(&app), [2, 1]);
    choose(&mut state, &mut app, owner, 1, "ScriptCtx_MoveUp");
    assert_eq!(order(&app), [1, 2]);
    choose(&mut state, &mut app, owner, 2, "ScriptCtx_Remove");
    assert_eq!(order(&app), [1]);
    state.undo(&mut app).unwrap();
    assert_eq!(order(&app), [1, 2]);

    let before_play = app.world.get::<ScriptComponents>(owner).unwrap().clone();
    state.is_playing = true;
    let tree = popup(&mut state, &mut app, owner, 1);
    for id in ["ScriptCtx_Copy", "ScriptCtx_Locate", "ScriptCtx_OpenExt"] {
        assert!(tree.iter().any(|(_, node)| node.name == id), "{id}");
    }
    for id in ["ScriptCtx_Remove", "ScriptCtx_PasteNew", "ScriptCtx_PasteValues", "ScriptCtx_MoveDown", "ScriptCtx_Reset"] {
        assert!(tree.iter().all(|(_, node)| node.name != id), "{id}");
        assert!(script_input::press(&mut state, &mut app, id, [0.0; 2], false));
    }
    assert_eq!(app.world.get::<ScriptComponents>(owner), Some(&before_play));
    state.is_playing = false;
    choose(&mut state, &mut app, owner, 1, "ScriptCtx_Locate");
    assert_eq!(state.focus_panel, FocusPanel::Project);
    assert_eq!(state.selected_asset, Some(fixture.0.join("assets/Behaviour.mjs")));
}
