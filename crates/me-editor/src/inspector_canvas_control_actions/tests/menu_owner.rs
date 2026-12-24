use super::*;
use crate::inspector_actions::components;
use me_ecs::LocalTransform;
use me_scene::TransactionLog;

fn spawn(editor: &mut Editor, name: &str) -> Entity {
    editor
        .app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            RectTransform::default(),
            SceneName(name.into()),
            RectMask2D {
                padding: [7.0; 4],
                ..Default::default()
            },
            ScrollRect::default(),
            UiInputField::default(),
        ))
        .id()
}

fn inspect(editor: &mut Editor, owner: Entity) {
    editor.select(owner);
    editor.state.insp_scroll = 0.0;
    for kind in Control::ALL {
        editor
            .state
            .canvas_fields_folded
            .insert(kind.fold_id().into());
    }
}

fn press(editor: &mut Editor, tree: &UiTree, id: &str) {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    let [x, y] = center(rect);
    assert_eq!(hover_name(tree, x, y), id);
    editor.ctrl.cursor_px = [x, y];
    for phase in [ElementState::Pressed, ElementState::Released] {
        editor.ctrl.handle_mouse_button(
            MouseButton::Left,
            phase,
            tree,
            &mut editor.state,
            &mut editor.app,
            None,
        );
    }
}

fn history(editor: &Editor) -> usize {
    editor.app.world.resource::<TransactionLog>().undo_len()
}

fn padding(editor: &Editor, owner: Entity) -> [f32; 4] {
    editor.app.world.get::<RectMask2D>(owner).unwrap().padding
}

#[test]
fn canvas_control_owner_stale_header_and_popup_cannot_reset_other_selection() {
    let mut editor = Editor::new();
    let a = spawn(&mut editor, "A");
    let b = spawn(&mut editor, "B");
    let mask = Control::Mask;
    inspect(&mut editor, a);
    let old_header = editor.tree();
    editor.click(mask.menu_id());
    assert_eq!(
        components::current_owner(&editor.state, &editor.app),
        Some(a)
    );
    let old_popup = editor.tree();
    let old_reset = menu::action_id(&editor.state, mask, menu::Action::Reset);

    inspect(&mut editor, b);
    press(&mut editor, &old_header, mask.menu_id());
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    editor.click(mask.menu_id());
    assert_eq!(
        components::current_owner(&editor.state, &editor.app),
        Some(b)
    );

    let before = history(&editor);
    press(&mut editor, &old_popup, &old_reset);
    assert_eq!(editor.state.open_menu, OpenMenu::CompContext);
    editor.command(&old_reset);
    editor.command("CanvasControl_Reset_RectMask2D");
    assert_eq!(padding(&editor, a), [7.0; 4]);
    assert_eq!(padding(&editor, b), [7.0; 4]);
    assert_eq!(history(&editor), before);

    let reset = menu::action_id(&editor.state, mask, menu::Action::Reset);
    assert_ne!(reset, old_reset);
    editor.click(&reset);
    assert_eq!(padding(&editor, b), RectMask2D::default().padding);
    assert_eq!(padding(&editor, a), [7.0; 4]);
    assert_eq!(history(&editor), before + 1);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(padding(&editor, b), [7.0; 4]);
}

#[test]
fn canvas_control_owner_reopening_same_popup_rejects_old_move_and_keyboard_moves_current() {
    let mut editor = Editor::new();
    let target = spawn(&mut editor, "Target");
    inspect(&mut editor, target);
    let mask = Control::Mask;
    editor.click(mask.menu_id());
    let old_move = menu::action_id(&editor.state, mask, menu::Action::MoveDown);
    let old_popup = editor.tree();
    editor.state.close_menus();
    editor.click(mask.menu_id());
    let new_move = menu::action_id(&editor.state, mask, menu::Action::MoveDown);
    assert_ne!(old_move, new_move);

    press(&mut editor, &old_popup, &old_move);
    editor.command(&old_move);
    assert!(editor.state.canvas_controls.order(target) == Control::ALL);
    assert_eq!(editor.state.open_menu, OpenMenu::CompContext);
    let tree = editor.tree();
    assert!(find_rect(&tree, &new_move).is_some());
    editor.key(KeyCode::Home, ModifiersState::empty());
    editor.key(KeyCode::ArrowDown, ModifiersState::empty());
    assert_eq!(editor.state.menu_navigation.focus.as_deref(), Some(new_move.as_str()));
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert!(editor.state.canvas_controls.order(target) == [Control::Scroll, mask, Control::Input]);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
}

#[test]
fn canvas_control_owner_disabled_move_never_becomes_keyboard_reset() {
    let mut editor = Editor::new();
    let target = spawn(&mut editor, "Target");
    inspect(&mut editor, target);
    let mask = Control::Mask;
    editor.click(mask.menu_id());
    let _ = editor.tree();
    editor.key(KeyCode::Home, ModifiersState::empty());
    editor.key(KeyCode::ArrowDown, ModifiersState::empty());
    assert_eq!(editor.state.menu_navigation.focus, Some(menu::action_id(&editor.state, mask, menu::Action::MoveDown)));
    editor.app.world.entity_mut(target).remove::<(ScrollRect, UiInputField)>();
    let _ = editor.tree();
    let before = history(&editor);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(padding(&editor, target), [7.0; 4]);
    assert_eq!(history(&editor), before);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
}

#[test]
fn canvas_control_owner_scene_replacement_rejects_remove_and_locked_actions() {
    let mut editor = Editor::new();
    let old = spawn(&mut editor, "Old");
    inspect(&mut editor, old);
    let input = Control::Input;
    editor.click(input.menu_id());
    let popup = editor.tree();
    let stale_remove = menu::action_id(&editor.state, input, menu::Action::Remove);

    editor.state.new_2d_scene(&mut editor.app);
    assert!(editor.app.world.get_entity(old).is_err());
    let target = spawn(&mut editor, "Replacement");
    inspect(&mut editor, target);
    editor.click(input.menu_id());
    let remove = menu::action_id(&editor.state, input, menu::Action::Remove);
    assert_ne!(remove, stale_remove);
    let before = history(&editor);
    press(&mut editor, &popup, &stale_remove);
    editor.command(&stale_remove);
    assert!(editor.app.world.get::<UiInputField>(target).is_some());

    editor.state.locked_entities.insert(target.to_bits());
    editor.command(&remove);
    assert!(editor.app.world.get::<UiInputField>(target).is_some());
    assert_eq!(history(&editor), before);
    editor.state.locked_entities.remove(&target.to_bits());

    editor.click(&remove);
    assert!(editor.app.world.get::<UiInputField>(target).is_none());
    assert_eq!(history(&editor), before + 1);
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.app.world.get::<UiInputField>(target).is_some());
}
