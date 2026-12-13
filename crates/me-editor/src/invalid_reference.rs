use super::*;
use me_scene::TransactionLog;

#[test]
fn virtual_list_rejects_invalid_nonzero_entity_bits_without_clearing_either_slot() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    create(&mut state, &mut app);
    let owner = state.selected.unwrap();
    let list = app.world.get::<UiVirtualList>(owner).unwrap().clone();
    let before = app.world.resource::<TransactionLog>().undo_len();
    let malformed = 1u64 << 32;
    assert!(Entity::try_from_bits(malformed).is_none());
    for picker in [SCROLL, TEMPLATE] {
        assert!(crate::control_actions::handle_unity_command(picker, &mut state, &mut app, None));
        let id = format!("VListPick_{picker}_{malformed}");
        assert!(crate::control_actions::handle_unity_command(&id, &mut state, &mut app, None));
        assert_eq!(app.world.get::<UiVirtualList>(owner), Some(&list));
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before);
    }
}
