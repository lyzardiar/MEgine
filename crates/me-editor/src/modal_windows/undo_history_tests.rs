use super::*;
use crate::{controls::EditorInputController, keyboard::EditorKeyInput};
use me_scene::TransactionLog;
use me_ui::{UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

struct Editor { app: App, state: EditorState, input: EditorInputController }

impl Editor {
    fn new_with_history(count: usize) -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        for _ in 0..count { state.spawn_gameobject("empty", None, &mut app); }
        state.active_modal = ActiveModal::UndoHistory;
        Self { app, state, input: EditorInputController::default() }
    }

    fn key(&mut self, code: KeyCode) {
        self.input.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, &mut self.state, &mut self.app, None);
    }
}

#[test]
fn history_pages_follow_native_page_keys_and_clamp_to_live_history() {
    let mut editor = Editor::new_with_history(30);
    let (_, redo) = (editor.app.world.resource::<TransactionLog>().undo_labels(), editor.app.world.resource::<TransactionLog>().redo_labels());
    assert!(redo.is_empty());
    editor.key(KeyCode::PageDown);
    assert_eq!(editor.state.undo_history_page, 1);
    editor.key(KeyCode::PageDown);
    assert_eq!(editor.state.undo_history_page, 2);
    editor.key(KeyCode::PageDown);
    assert_eq!(editor.state.undo_history_page, 2);
    editor.key(KeyCode::PageUp);
    assert_eq!(editor.state.undo_history_page, 1);
}

#[test]
fn modal_pages_render_every_transaction_and_mark_the_current_state() {
    let mut editor = Editor::new_with_history(25);
    let render = |state: &EditorState, app: &App| {
        let mut tree = UiTree::new();
        let root = tree.spawn("root", WidgetKind::Panel, UiStyle::default());
        tree.set_root(root);
        attach_active_modal(&mut tree, root, app, state, 900.0, 700.0);
        tree.compute_layout(900.0, 700.0);
        tree
    };
    let first = render(&editor.state, &editor.app);
    assert_eq!(first.iter().filter(|(_, node)| node.name.starts_with("UndoHistJump_")).count(), UNDO_HISTORY_PAGE_SIZE);
    assert!(first.iter().any(|(_, node)| node.name == "UndoHistPageStatus"));
    assert!(first.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Button { label, .. } if label.starts_with("CURRENT  #"))));

    crate::control_actions::handle_unity_command("UndoHistPageNext", &mut editor.state, &mut editor.app, None);
    let second = render(&editor.state, &editor.app);
    assert_eq!(second.iter().filter(|(_, node)| node.name.starts_with("UndoHistJump_")).count(), UNDO_HISTORY_PAGE_SIZE);
    crate::control_actions::handle_unity_command("UndoHistPageNext", &mut editor.state, &mut editor.app, None);
    let last = render(&editor.state, &editor.app);
    let expected = editor.app.world.resource::<TransactionLog>().undo_labels().len() + editor.app.world.resource::<TransactionLog>().redo_labels().len() - 2 * UNDO_HISTORY_PAGE_SIZE;
    assert_eq!(last.iter().filter(|(_, node)| node.name.starts_with("UndoHistJump_")).count(), expected);
}

#[test]
fn clicking_history_target_moves_to_requested_undo_and_redo_state() {
    let mut editor = Editor::new_with_history(8);
    let initial = editor.app.world.resource::<TransactionLog>().undo_labels();
    let target_index = initial.len() - 4;
    let target = initial[target_index].0;
    let version = history_fingerprint(&initial, &[]);
    let command = format!("UndoHistJump_undo_{target}_{version:016x}");
    assert!(crate::control_actions::handle_unity_command(&command, &mut editor.state, &mut editor.app, None));
    let (undo, redo) = { let log = editor.app.world.resource::<TransactionLog>(); (log.undo_labels(), log.redo_labels()) };
    assert_eq!(undo.last().map(|row| row.0), Some(target));
    assert_eq!(redo.len(), initial.len() - target_index - 1);

    let redo_target = redo.last().unwrap().0;
    let version = history_fingerprint(&undo, &redo);
    let command = format!("UndoHistJump_redo_{redo_target}_{version:016x}");
    crate::control_actions::handle_unity_command(&command, &mut editor.state, &mut editor.app, None);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_labels().last().map(|row| row.0), Some(redo_target));
}

#[test]
fn stale_playing_and_missing_targets_stop_without_history_changes() {
    let mut editor = Editor::new_with_history(5);
    let undo = editor.app.world.resource::<TransactionLog>().undo_labels();
    let target = undo[0].0;
    let version = history_fingerprint(&undo, &[]);
    let stale = format!("UndoHistJump_undo_{target}_{version:016x}");
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    let after_new_transaction = editor.app.world.resource::<TransactionLog>().undo_labels();
    crate::control_actions::handle_unity_command(&stale, &mut editor.state, &mut editor.app, None);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_labels(), after_new_transaction);

    editor.state.is_playing = true;
    let current = editor.app.world.resource::<TransactionLog>().undo_labels();
    let version = history_fingerprint(&current, &[]);
    let command = format!("UndoHistJump_undo_{}_{version:016x}", current[0].0);
    crate::control_actions::handle_unity_command(&command, &mut editor.state, &mut editor.app, None);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_labels(), current);
}
