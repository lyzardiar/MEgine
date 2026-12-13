use super::*;
use crate::menu_engine::MenuEntry;
use me_ecs::ParentEntity;
use me_scene::UiText;

fn choices(state: &EditorState, app: &App) -> Vec<(String, bool)> {
    crate::inspector_2d_actions::picker_entries(state, app).into_iter().filter_map(|entry| {
        if let MenuEntry::Item { id, enabled, .. } = entry { Some((id, enabled)) } else { None }
    }).collect()
}

#[test]
fn drag_drop_component_menu_edits_only_its_component_and_respects_owner_lock() {
    let (mut app, mut state) = fixture();
    command(&mut state, &mut app, "Menu_CreateUiDragItem");
    let owner = state.selected.unwrap();
    command(&mut state, &mut app, "Add2D_DropZone");
    command(&mut state, &mut app, "Chk_DragCustomThreshold");
    command(&mut state, &mut app, "Chk_DropAllowSelf");
    let source = app.world.get::<UiDragSource>(owner).unwrap().clone();
    let zone = app.world.get::<UiDropZone>(owner).unwrap().clone();
    assert_ne!(source, UiDragSource::default());
    assert_ne!(zone, UiDropZone::default());
    let before = history(&app);
    for (menu, choice) in [("Menu_DragSource", 0), ("Menu_DropZone", 0), ("Menu_DragSource", 1), ("Menu_DropZone", 1)] {
        command(&mut state, &mut app, menu);
        let id = format!("DragDropPick_{menu}_{choice}");
        assert!(choices(&state, &app).contains(&(id.clone(), true)));
        command(&mut state, &mut app, &id);
        assert_eq!(history(&app), before + 1);
        if menu == "Menu_DragSource" {
            assert_eq!(app.world.get::<UiDropZone>(owner), Some(&zone));
            assert_eq!(app.world.get::<UiDragSource>(owner).cloned(), (choice == 0).then(UiDragSource::default));
        } else {
            assert_eq!(app.world.get::<UiDragSource>(owner), Some(&source));
            assert_eq!(app.world.get::<UiDropZone>(owner).cloned(), (choice == 0).then(UiDropZone::default));
        }
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<UiDragSource>(owner), Some(&source));
        assert_eq!(app.world.get::<UiDropZone>(owner), Some(&zone));
    }
    state.locked_entities.insert(owner.to_bits());
    let _ = crate::control_actions::handle_unity_command("DragDropPick_Menu_DropZone_1", &mut state, &mut app, None);
    assert_eq!(history(&app), before);
    assert_eq!(app.world.get::<UiDropZone>(owner), Some(&zone));
}

#[test]
fn drag_event_target_pages_sort_filter_and_revalidate_entity_choices() {
    let (mut app, mut state) = fixture();
    command(&mut state, &mut app, "Menu_CreateUiDragItem");
    let owner = state.selected.unwrap();
    command(&mut state, &mut app, "DragDropPick_Pick_DragEventKind_1");
    let slot = Slot::DragEvent;
    command(&mut state, &mut app, slot.id());
    let before = history(&app);
    assert_eq!(choices(&state, &app), [("DragDropNoCandidates".to_string(), false)]);
    let _ = crate::control_actions::handle_unity_command("DragDropNoCandidates", &mut state, &mut app, None);
    assert_eq!(history(&app), before);
    assert_eq!(slot.binding(&app.world, owner), Some(Binding::Unassigned));

    let canvas = crate::canvas_ops::canvas_ancestor(&app.world, owner).unwrap();
    let mut targets: Vec<_> = (0..15).rev().map(|i| {
        app.world.spawn((ParentEntity(canvas), SceneName(format!("Target {i:02}")), UiText::default())).id()
    }).collect();
    targets.reverse();
    let target_id = |e: Entity| format!("DragDropPick_Slot_DragEventTarget_{}", e.to_bits());
    let mut expected: Vec<_> = targets[..14].iter().map(|&e| (target_id(e), true)).collect();
    expected.push(("CanvasPickerNext".into(), true));
    assert_eq!(choices(&state, &app), expected);
    command(&mut state, &mut app, "CanvasPickerNext");
    assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
    assert_eq!(choices(&state, &app), [(target_id(targets[14]), true), ("CanvasPickerPrevious".into(), true)]);
    command(&mut state, &mut app, "CanvasPickerPrevious");
    assert_eq!(choices(&state, &app), expected);
    assert_eq!(history(&app), before);
    command(&mut state, &mut app, &target_id(targets[1]));
    assert_eq!(slot.binding(&app.world, owner).unwrap().resolve(&app.world), Some(targets[1]));
    assert_eq!(history(&app), before + 1);

    // A cached hit row can outlive the target's text component or entity.
    app.world.entity_mut(targets[0]).remove::<UiText>();
    command(&mut state, &mut app, &target_id(targets[0]));
    app.world.despawn(targets[2]);
    command(&mut state, &mut app, &target_id(targets[2]));
    assert_eq!(history(&app), before + 1);
    assert_eq!(slot.binding(&app.world, owner).unwrap().resolve(&app.world), Some(targets[1]));
    state.undo(&mut app).unwrap();
    assert_eq!(slot.binding(&app.world, owner), Some(Binding::Unassigned));
}
