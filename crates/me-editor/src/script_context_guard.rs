use super::*;
use me_ecs::LocalTransform;
use me_scene::{SceneName, TransactionLog};
use me_script::{ScriptComponents, ScriptSlot};

#[test]
fn script_context_actions_reject_closed_menu_changed_owner_and_gameobject_lock() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let components = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, ..Default::default() }], 2);
    let owner = app.world.spawn((LocalTransform::default(), SceneName("A".into()), components.clone())).id();
    let other = app.world.spawn((LocalTransform::default(), SceneName("B".into()), components.clone())).id();
    state.select_entity(Some(owner), &app);
    let before = app.world.resource::<TransactionLog>().undo_len();
    let open = |state: &mut EditorState| {
        state.script_ui.context = Some((owner, 1));
        state.open_menu = OpenMenu::ScriptSlotMenu;
    };
    open(&mut state);
    close(&mut state);
    assert!(press(&mut state, &mut app, "ScriptCtx_Remove", [0.0; 2], false));

    open(&mut state);
    state.select_entity(Some(other), &app);
    assert!(press(&mut state, &mut app, "ScriptCtx_Remove", [0.0; 2], false));

    state.select_entity(Some(owner), &app);
    open(&mut state);
    state.locked_entities.insert(owner.to_bits());
    assert!(press(&mut state, &mut app, "ScriptCtx_Remove", [0.0; 2], false));
    open(&mut state);
    assert!(press(&mut state, &mut app, "ScriptCtx_Copy", [0.0; 2], false));
    assert_eq!(state.script_ui.copied.as_ref(), Some(&components.slots[0]));
    assert_eq!(app.world.get::<ScriptComponents>(owner), Some(&components));
    assert_eq!(app.world.get::<ScriptComponents>(other), Some(&components));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before);
}
