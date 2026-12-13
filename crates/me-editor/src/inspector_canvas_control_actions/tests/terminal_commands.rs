use super::*;
use crate::menu_engine::MenuEntry;
use me_ecs::LocalTransform;
use me_scene::{
    DropdownOption, SiblingIndex, TransactionLog, UiDropdown, UiEventTrigger, UiScrollbar,
};

fn undo_count(editor: &Editor) -> usize {
    editor.app.world.resource::<TransactionLog>().undo_len()
}

fn picker_rows(editor: &Editor) -> Vec<(String, String, bool)> {
    crate::inspector_2d_actions::picker_entries(&editor.state, &editor.app)
        .into_iter()
        .filter_map(|row| match row {
            MenuEntry::Item {
                id, label, enabled, ..
            } => Some((id, label, enabled)),
            _ => None,
        })
        .collect()
}

#[test]
fn wave2_canvas_event_trigger_previous_returns_to_the_same_listener_without_an_edit() {
    let mut editor = Editor::new();
    editor.command("CreateUiImageBtn");
    let owner = editor.state.selected.unwrap();
    editor.command("Add2D_EventTrigger");
    editor.click("EventTriggerAdd_2");
    editor.click("EventTriggerAdd_2");
    let targets: Vec<_> = (0..13)
        .map(|index| {
            editor
                .app
                .world
                .spawn((
                    LocalTransform::IDENTITY,
                    SceneName(format!("ZZ Listener target {index:02}")),
                ))
                .id()
        })
        .collect();
    let target = targets[12];
    let picker = "EventTriggerRow_2_1_Target";
    let picked = format!("EventTriggerPick_{}", target.to_bits());
    let before = editor
        .app
        .world
        .get::<UiEventTrigger>(owner)
        .unwrap()
        .clone();
    let depth = undo_count(&editor);
    editor.state.insp_scroll = 0.0;
    editor.click(picker);
    let first = picker_rows(&editor);
    assert_eq!(
        first[0],
        ("EventTriggerPick_none".into(), "None".into(), true)
    );
    assert_eq!(
        first
            .iter()
            .filter(|(id, _, _)| id.starts_with("EventTriggerPick_"))
            .count(),
        10
    );
    assert!(
        first
            .iter()
            .all(|(id, _, _)| id != &picked && id != "EventTriggerPrev")
    );

    editor.click("EventTriggerNext");
    assert_eq!(editor.state.canvas_picker_page, 1);
    assert!(find_rect(&editor.tree(), &picked).is_some());
    assert!(find_rect(&editor.tree(), "EventTriggerPick_none").is_none());
    editor.click("EventTriggerPrev");
    assert_eq!(editor.state.open_menu, OpenMenu::CanvasPicker);
    assert_eq!(editor.state.canvas_picker.as_deref(), Some(picker));
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(picker));
    assert_eq!(editor.state.canvas_picker_page, 0);
    assert_eq!(picker_rows(&editor), first);
    assert_eq!(undo_count(&editor), depth);
    assert_eq!(editor.app.world.get::<UiEventTrigger>(owner), Some(&before));

    editor.click("EventTriggerNext");
    editor.click(&picked);
    let current = editor.app.world.get::<UiEventTrigger>(owner).unwrap();
    assert_eq!(current.pointer_click[0], before.pointer_click[0]);
    assert_eq!(
        current.pointer_click[1].target.resolve(&editor.app.world),
        Some(target)
    );
    assert_eq!(undo_count(&editor), depth + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiEventTrigger>(owner), Some(&before));
}

#[test]
fn wave2_canvas_scrollbar_target_menu_disables_empty_choice_and_picks_the_thirteenth_handle() {
    let mut editor = Editor::new();
    editor.command("CreateUiCanvasBtn");
    let canvas = editor.state.selected.unwrap();
    let owner = editor
        .app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            SceneName("Scrollbar track".into()),
            ParentEntity(canvas),
            RectTransform::default(),
            UiImage::default(),
            UiScrollbar::default(),
        ))
        .id();
    editor.select(owner);
    let picker = "Slot_ScrollbarHandle";
    let depth = undo_count(&editor);
    editor.click(picker);
    assert_eq!(
        picker_rows(&editor),
        [(
            "StandardCanvasNoTargets".into(),
            "No valid targets".into(),
            false
        )]
    );
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, OpenMenu::CanvasPicker);
    editor.click("ActivePopoverMenu_Disabled_0");
    assert_eq!(undo_count(&editor), depth);
    assert_eq!(
        Slot::ScrollbarHandle.resolve(&editor.app.world, owner),
        Err(CanvasBindingError::Unassigned)
    );
    editor.state.close_menus();

    let targets: Vec<_> = (0..13)
        .map(|index| {
            editor
                .app
                .world
                .spawn((
                    LocalTransform::IDENTITY,
                    SceneName(format!("Handle {index:02}")),
                    ParentEntity(owner),
                    SiblingIndex(index),
                    RectTransform::default(),
                    UiImage::default(),
                ))
                .id()
        })
        .collect();
    let row = |entity: Entity| format!("StandardCanvasPick_{picker}_{}", entity.to_bits());
    editor.click(picker);
    let first = picker_rows(&editor);
    assert_eq!(first.len(), 13);
    assert_eq!(first[0].0, row(targets[0]));
    assert_eq!(first[11].0, row(targets[11]));
    assert_eq!(first[12].0, "CanvasPickerNext");
    editor.click("CanvasPickerNext");
    let last = picker_rows(&editor);
    assert_eq!(last.len(), 2);
    assert_eq!(last[0].0, row(targets[12]));
    assert_eq!(last[1].0, "CanvasPickerPrevious");
    assert_eq!(undo_count(&editor), depth);
    assert_eq!(
        Slot::ScrollbarHandle.resolve(&editor.app.world, owner),
        Err(CanvasBindingError::Unassigned)
    );
    editor.click(&last[0].0);
    assert_eq!(
        Slot::ScrollbarHandle.resolve(&editor.app.world, owner),
        Ok(targets[12])
    );
    assert_eq!(undo_count(&editor), depth + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(
        Slot::ScrollbarHandle.resolve(&editor.app.world, owner),
        Err(CanvasBindingError::Unassigned)
    );
}

#[test]
fn wave2_canvas_dropdown_previous_preserves_option_indices_and_caption_until_choice() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiDropdown");
    let owner = editor.state.selected.unwrap();
    let caption = Slot::DropdownCaptionText
        .resolve(&editor.app.world, owner)
        .unwrap();
    {
        let mut dropdown = editor.app.world.get_mut::<UiDropdown>(owner).unwrap();
        dropdown.options = (0..13)
            .map(|index| DropdownOption {
                text: format!("Option {index:02}"),
                interactable: index != 5,
                ..Default::default()
            })
            .collect();
        dropdown.value = 0;
    }
    editor.app.world.get_mut::<UiText>(caption).unwrap().text = "Option 00".into();
    let authored = editor.app.world.get::<UiDropdown>(owner).unwrap().clone();
    let picker = "Drop_DropdownValue";
    let depth = undo_count(&editor);
    editor.click(picker);
    let first = picker_rows(&editor);
    assert_eq!(first.len(), 13);
    assert_eq!(
        first[5],
        (
            "StandardCanvasPick_Drop_DropdownValue_5".into(),
            "5  Option 05".into(),
            false
        )
    );
    assert!(find_rect(&editor.tree(), "ActivePopoverMenu_Disabled_5").is_some());
    editor.click("CanvasPickerNext");
    let last = picker_rows(&editor);
    assert_eq!(last.len(), 2);
    assert_eq!(last[0].0, "StandardCanvasPick_Drop_DropdownValue_12");
    assert_eq!(last[1].0, "CanvasPickerPrevious");
    editor.click("CanvasPickerPrevious");
    assert_eq!(editor.state.open_menu, OpenMenu::CanvasPicker);
    assert_eq!(editor.state.canvas_picker.as_deref(), Some(picker));
    assert_eq!(picker_rows(&editor), first);
    editor.click("ActivePopoverMenu_Disabled_5");
    assert_eq!(undo_count(&editor), depth);
    assert_eq!(editor.app.world.get::<UiDropdown>(owner), Some(&authored));
    assert_eq!(
        editor.app.world.get::<UiText>(caption).unwrap().text,
        "Option 00"
    );

    editor.state.close_menus();
    editor.click(picker);
    editor.click("CanvasPickerNext");
    editor.click(&last[0].0);
    assert_eq!(editor.app.world.get::<UiDropdown>(owner).unwrap().value, 12);
    assert_eq!(
        editor.app.world.get::<UiText>(caption).unwrap().text,
        "Option 12"
    );
    assert_eq!(undo_count(&editor), depth + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiDropdown>(owner), Some(&authored));
    assert_eq!(
        editor.app.world.get::<UiText>(caption).unwrap().text,
        "Option 00"
    );
}
