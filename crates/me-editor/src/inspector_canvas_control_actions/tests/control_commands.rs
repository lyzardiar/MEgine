use super::*;
use crate::menu_engine::MenuEntry;
use me_ecs::LocalTransform;
use me_scene::{SiblingIndex, TransactionLog, UiButton, UiTextAlignH};

fn undo_depth(editor: &Editor) -> usize {
    editor.app.world.resource::<TransactionLog>().undo_len()
}

fn control_action(editor: &mut Editor, control: Control, action: menu::Action) {
    editor.click(control.menu_id());
    editor.click(&menu::action_id(&editor.state, control, action));
}

#[test]
fn wave2_canvas_button_template_is_pickable_and_undoes_as_one_hierarchy() {
    let mut editor = Editor::new();
    let initial_depth = undo_depth(&editor);
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-ui");
    editor.click("CreateUiButtonBtn");
    let button = editor.state.selected.unwrap();
    let canvas = editor.entity("Canvas");
    let label = editor.entity("Label");
    let world = &editor.app.world;
    assert_eq!(world.get::<ParentEntity>(button).unwrap().0, canvas);
    assert_eq!(world.get::<ParentEntity>(label).unwrap().0, button);
    assert_eq!(
        world.get::<RectTransform>(button).unwrap().size_delta,
        [200.0, 52.0]
    );
    assert_eq!(world.get::<UiImage>(button).unwrap().corner_radius, 8.0);
    assert!(world.get::<UiButton>(button).unwrap().interactable);
    let label_text = world.get::<UiText>(label).unwrap();
    assert_eq!(
        (label_text.text.as_str(), label_text.h_align),
        ("Button", UiTextAlignH::Center)
    );
    assert!(!label_text.raycast_target);
    assert_eq!(undo_depth(&editor), initial_depth + 1);

    let frame = frame(&mut editor.app);
    let rect = frame.node(button).unwrap().target_rect;
    let window = frame
        .view()
        .unwrap()
        .viewport
        .target_to_window(center(rect))
        .unwrap();
    let hit = frame.hit_test(window).unwrap();
    assert_eq!((hit.entity, hit.button), (button, Some(button)));

    editor.click("Menu_Edit");
    editor.click("UndoButton");
    for entity in [button, canvas, label] {
        assert!(editor.app.world.get_entity(entity).is_err());
    }
    editor.click("Menu_Edit");
    editor.click("RedoButton");
    let button = editor.entity("Button");
    let canvas = editor.entity("Canvas");
    let label = editor.entity("Label");
    assert_eq!(
        editor.app.world.get::<ParentEntity>(button).unwrap().0,
        canvas
    );
    assert_eq!(
        editor.app.world.get::<ParentEntity>(label).unwrap().0,
        button
    );
}

#[test]
fn wave2_canvas_control_menus_move_one_visible_section_and_disable_at_edges() {
    let mut editor = Editor::new();
    let owner = editor
        .app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            SceneName("All controls".into()),
            RectTransform::default(),
            RectMask2D::default(),
            ScrollRect::default(),
            UiInputField::default(),
        ))
        .id();
    editor.select(owner);
    for control in Control::ALL {
        editor.state.canvas_fields_folded.insert(control.fold_id());
    }
    let initial_depth = undo_depth(&editor);

    for (initial, moving) in [
        (
            [Control::Scroll, Control::Mask, Control::Input],
            Control::Mask,
        ),
        (
            [Control::Mask, Control::Scroll, Control::Input],
            Control::Scroll,
        ),
        (
            [Control::Mask, Control::Input, Control::Scroll],
            Control::Input,
        ),
    ] {
        for (action, boundary) in [(menu::Action::MoveUp, 0), (menu::Action::MoveDown, 2)] {
            editor.state.canvas_controls.orders.insert(owner, initial);
            control_action(&mut editor, moving, action);
            let mut expected = initial;
            expected.swap(1, boundary);
            assert!(editor.state.canvas_controls.order(owner) == expected);
            let tree = editor.tree();
            let header_y = expected.map(|kind| find_rect(&tree, kind.menu_id()).unwrap().y);
            assert!(header_y[0] < header_y[1] && header_y[1] < header_y[2]);
            editor.click(moving.menu_id());
            assert_eq!(editor.state.open_menu, OpenMenu::CompContext);
            let row = menu::action_id(&editor.state, moving, action);
            assert!(
                crate::context_menus::build_component_context_menu(&editor.state, &editor.app)
                    .iter()
                    .any(|entry| {
                        matches!(entry, MenuEntry::Item { id, enabled: false, .. } if id == &row)
                    })
            );
            assert!(find_rect(&editor.tree(), &row).is_none());
            editor.key(KeyCode::Escape, ModifiersState::empty());
            assert_eq!(editor.state.open_menu, OpenMenu::None);
        }
    }
    assert_eq!(undo_depth(&editor), initial_depth);
}

#[test]
fn wave2_canvas_scroll_reset_preserves_bindings_and_undoes_content_motion() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiScrollView");
    let owner = editor.state.selected.unwrap();
    let view = Slot::ScrollViewport
        .resolve(&editor.app.world, owner)
        .unwrap();
    let content = Slot::ScrollContent
        .resolve(&editor.app.world, owner)
        .unwrap();
    let authored_rect = *editor.app.world.get::<RectTransform>(content).unwrap();
    editor.click("Drop_ScrollMovementType");
    editor.click("CanvasControlPick_Drop_ScrollMovementType_1");
    editor.click("Btn_ScrollJumpBottom");
    let moved_rect = *editor.app.world.get::<RectTransform>(content).unwrap();
    let moved = *editor.app.world.get::<ScrollRect>(owner).unwrap();
    assert_eq!(moved.movement_type, ScrollMovementType::Unrestricted);
    assert_eq!(moved.normalized_position[1], 0.0);
    assert_ne!(
        moved_rect.anchored_position,
        authored_rect.anchored_position
    );

    let depth = undo_depth(&editor);
    control_action(&mut editor, Control::Scroll, menu::Action::Reset);
    assert_eq!(
        editor.app.world.get::<ScrollRect>(owner),
        Some(&ScrollRect {
            viewport: moved.viewport,
            content: moved.content,
            ..Default::default()
        })
    );
    assert_eq!(
        Slot::ScrollViewport.resolve(&editor.app.world, owner),
        Ok(view)
    );
    assert_eq!(
        Slot::ScrollContent.resolve(&editor.app.world, owner),
        Ok(content)
    );
    assert_eq!(
        editor.app.world.get::<RectTransform>(content),
        Some(&authored_rect)
    );
    assert_eq!(undo_depth(&editor), depth + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<ScrollRect>(owner), Some(&moved));
    assert_eq!(
        editor.app.world.get::<RectTransform>(content),
        Some(&moved_rect)
    );

    let mask = RectMask2D {
        padding: [5.0; 4],
        softness: [1, 2],
        ..Default::default()
    };
    editor.app.world.entity_mut(owner).insert(mask);
    editor
        .state
        .canvas_fields_folded
        .insert(Control::Mask.fold_id());
    control_action(&mut editor, Control::Mask, menu::Action::Remove);
    assert!(editor.app.world.get::<RectMask2D>(owner).is_none());
    assert_eq!(editor.app.world.get::<ScrollRect>(owner), Some(&moved));
    assert_eq!(
        editor.app.world.get::<ParentEntity>(content).unwrap().0,
        view
    );
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<RectMask2D>(owner), Some(&mask));

    control_action(&mut editor, Control::Scroll, menu::Action::Remove);
    assert!(editor.app.world.get::<ScrollRect>(owner).is_none());
    assert_eq!(editor.app.world.get::<RectMask2D>(owner), Some(&mask));
    assert_eq!(
        editor.app.world.get::<ParentEntity>(content).unwrap().0,
        view
    );
    assert_eq!(
        editor.app.world.get::<RectTransform>(content),
        Some(&moved_rect)
    );
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<ScrollRect>(owner), Some(&moved));
    assert_eq!(
        Slot::ScrollContent.resolve(&editor.app.world, owner),
        Ok(content)
    );
}

#[test]
fn wave2_canvas_input_reset_restores_defaults_and_preserves_the_two_text_slots() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiInputField");
    let owner = editor.state.selected.unwrap();
    let body = Slot::InputText.resolve(&editor.app.world, owner).unwrap();
    let placeholder = Slot::InputPlaceholder
        .resolve(&editor.app.world, owner)
        .unwrap();
    let defaults = editor.app.world.get::<UiInputField>(owner).unwrap().clone();
    editor.field("Input_FieldInitialText", "ready");
    editor.click("Drop_FieldContentType");
    editor.click("CanvasControlPick_Drop_FieldContentType_3");
    editor.click("List_InputOnSubmit");
    editor.click("CanvasControlPick_List_InputOnSubmit_2");
    editor.field("Input_InputEventSubmit_Function", "submit_secret");
    let authored = editor.app.world.get::<UiInputField>(owner).unwrap().clone();
    assert_eq!(authored.text, "ready");
    assert_eq!(authored.content_type, InputContentType::Password);
    assert_eq!(
        authored.on_submit,
        InputTextBinding::ScriptCallback {
            fn_name: "submit_secret".into()
        }
    );
    assert!(
        editor
            .app
            .world
            .get::<UiText>(body)
            .unwrap()
            .text
            .is_empty()
    );

    editor.state.insp_scroll = 0.0;
    let before = undo_depth(&editor);
    control_action(&mut editor, Control::Input, menu::Action::Reset);
    assert_eq!(editor.app.world.get::<UiInputField>(owner), Some(&defaults));
    assert_eq!(Slot::InputText.resolve(&editor.app.world, owner), Ok(body));
    assert_eq!(
        Slot::InputPlaceholder.resolve(&editor.app.world, owner),
        Ok(placeholder)
    );
    assert_eq!(
        editor.app.world.get::<UiText>(placeholder).unwrap().text,
        "Enter text..."
    );
    assert_eq!(undo_depth(&editor), before + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiInputField>(owner), Some(&authored));
    assert!(
        editor
            .app
            .world
            .get::<UiText>(body)
            .unwrap()
            .text
            .is_empty()
    );
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiInputField>(owner), Some(&defaults));
}

#[test]
fn wave2_canvas_scroll_target_picker_pages_and_blocks_the_empty_row() {
    let mut editor = Editor::new();
    editor.command("CreateUiCanvasBtn");
    let canvas = editor.state.selected.unwrap();
    let owner = editor
        .app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            SceneName("Scroll host".into()),
            ParentEntity(canvas),
            RectTransform::default(),
            ScrollRect::default(),
        ))
        .id();
    editor.select(owner);
    let picker = "Btn_ScrollPickContent";
    let initial_depth = undo_depth(&editor);
    editor.click(picker);
    let empty = crate::inspector_2d_actions::picker_entries(&editor.state, &editor.app);
    assert!(
        matches!(&empty[..], [MenuEntry::Item { id, label, enabled: false, .. }]
        if id == "CanvasControlNoTargets" && label == "No valid targets")
    );
    editor.click("ActivePopoverMenu_Disabled_0");
    assert_eq!(
        Slot::ScrollContent.resolve(&editor.app.world, owner),
        Err(CanvasBindingError::Unassigned)
    );
    assert_eq!(undo_depth(&editor), initial_depth);
    editor.state.close_menus();

    let children: Vec<_> = (0..13)
        .map(|index| {
            editor
                .app
                .world
                .spawn((
                    LocalTransform::IDENTITY,
                    ParentEntity(owner),
                    SiblingIndex(index),
                    SceneName(format!("Content {index:02}")),
                    RectTransform::default(),
                ))
                .id()
        })
        .collect();
    let row = |entity: Entity| format!("CanvasControlPick_{picker}_{}", entity.to_bits());
    editor.click(picker);
    let first = editor.tree();
    assert!(find_rect(&first, &row(children[0])).is_some());
    assert!(find_rect(&first, &row(children[11])).is_some());
    assert!(find_rect(&first, &row(children[12])).is_none());
    assert!(find_rect(&first, "CanvasPickerPrevious").is_none());
    editor.click("CanvasPickerNext");
    let last = editor.tree();
    assert!(find_rect(&last, &row(children[12])).is_some());
    assert!(find_rect(&last, &row(children[11])).is_none());
    assert!(find_rect(&last, "CanvasPickerNext").is_none());
    editor.click("CanvasPickerPrevious");
    assert!(find_rect(&editor.tree(), &row(children[0])).is_some());
    assert_eq!(
        Slot::ScrollContent.resolve(&editor.app.world, owner),
        Err(CanvasBindingError::Unassigned)
    );
    assert_eq!(undo_depth(&editor), initial_depth);
    editor.click("CanvasPickerNext");
    editor.click(&row(children[12]));
    assert_eq!(
        Slot::ScrollContent.resolve(&editor.app.world, owner),
        Ok(children[12])
    );
    assert_eq!(undo_depth(&editor), initial_depth + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(
        Slot::ScrollContent.resolve(&editor.app.world, owner),
        Err(CanvasBindingError::Unassigned)
    );
}
