use super::*;
use crate::menu_engine::MenuEntry;
use me_ecs::LocalTransform;
use me_scene::{TransactionLog, resolve_virtual_list};

fn command(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(crate::control_actions::handle_unity_command(id, state, app, None), "{id}");
}

fn depth(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

fn preset() -> (EditorState, App, Entity) {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    command(&mut state, &mut app, CREATE);
    let owner = state.selected.unwrap();
    (state, app, owner)
}

fn choose(state: &mut EditorState, app: &mut App, picker: &str, id: &str) {
    command(state, app, picker);
    assert!(crate::inspector_2d_actions::picker_entries(state, app).iter().any(|entry|
        matches!(entry, MenuEntry::Item { id: key, enabled: true, .. } if key == id)), "{id}");
    command(state, app, id);
}

#[test]
fn virtual_list_add_targets_component_menu_selection_and_undo_removes_required_rect() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let selected = app.world.spawn((LocalTransform::default(), SceneName("Top Menu".into()))).id();
    let pinned = app.world.spawn((LocalTransform::default(), SceneName("Pinned Inspector".into()))).id();
    state.select_entity(Some(selected), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(pinned);
    state.open_menu = OpenMenu::Component;
    let before = depth(&app);
    command(&mut state, &mut app, ADD);
    assert_eq!(app.world.get::<UiVirtualList>(selected), Some(&UiVirtualList::default()));
    assert!(app.world.get::<RectTransform>(selected).is_some());
    assert!(app.world.get::<ScrollRect>(selected).is_none());
    assert!(app.world.get::<UiVirtualList>(pinned).is_none());
    assert_eq!(depth(&app), before + 1);
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<UiVirtualList>(selected).is_none());
    assert!(app.world.get::<RectTransform>(selected).is_none());

    app.world.entity_mut(pinned).insert(ScrollRect::default());
    state.open_menu = OpenMenu::None;
    command(&mut state, &mut app, ADD);
    assert_eq!(app.world.get::<UiVirtualList>(pinned).unwrap().scroll_rect.resolve(&app.world), Some(pinned));
    command(&mut state, &mut app, ADD);
    assert_eq!(depth(&app), before + 1);
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<ScrollRect>(pinned).is_some());
}

#[test]
fn virtual_list_menu_reset_remove_and_binding_modes_round_trip_through_undo() {
    let (mut state, mut app, owner) = preset();
    let topology = resolve_virtual_list(&app.world, owner).unwrap();
    let custom = VirtualListRowBinding::FormatChildText { child_name: "Caption".into(), template: "Row {index}".into() };
    app.world.get_mut::<UiVirtualList>(owner).unwrap().on_bind_row = custom.clone();
    let source = app.world.get::<UiVirtualList>(owner).unwrap().clone();
    let before = depth(&app);
    choose(&mut state, &mut app, BIND_MODE, "VList_BindText");
    assert_eq!(app.world.get::<UiVirtualList>(owner).unwrap().on_bind_row, custom);
    assert_eq!(depth(&app), before);
    choose(&mut state, &mut app, BIND_MODE, "VList_BindNone");
    assert_eq!(app.world.get::<UiVirtualList>(owner).unwrap().on_bind_row, VirtualListRowBinding::None);
    choose(&mut state, &mut app, BIND_MODE, "VList_BindText");
    assert_eq!(app.world.get::<UiVirtualList>(owner).unwrap().on_bind_row,
        VirtualListRowBinding::FormatChildText { child_name: "Label".into(), template: "Item #{number} ({key})".into() });
    assert_eq!(depth(&app), before + 2);
    state.undo(&mut app).unwrap();
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<UiVirtualList>(owner), Some(&source));

    choose(&mut state, &mut app, MENU, "VList_Reset");
    assert_eq!(app.world.get::<UiVirtualList>(owner), Some(&UiVirtualList { scroll_rect: source.scroll_rect, ..Default::default() }));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<UiVirtualList>(owner), Some(&source));
    choose(&mut state, &mut app, MENU, "VList_Remove");
    assert!(app.world.get::<UiVirtualList>(owner).is_none());
    assert!(app.world.get::<ScrollRect>(owner).is_some());
    for entity in [topology.viewport, topology.content, topology.row_template] { assert!(app.world.get_entity(entity).is_ok()); }
    state.undo(&mut app).unwrap();
    assert_eq!(resolve_virtual_list(&app.world, owner).unwrap(), topology);
    assert_eq!(app.world.get::<UiVirtualList>(owner), Some(&source));

    app.world.get_mut::<UiVirtualList>(owner).unwrap().scroll_rect = Binding::Missing(17);
    choose(&mut state, &mut app, MENU, "VList_Reset");
    assert_eq!(app.world.get::<UiVirtualList>(owner).unwrap().scroll_rect, Binding::Unassigned);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<UiVirtualList>(owner).unwrap().scroll_rect, Binding::Missing(17));
}

#[test]
fn virtual_list_reference_choices_clear_rebind_and_reject_changed_topology() {
    let (mut state, mut app, owner) = preset();
    let topology = resolve_virtual_list(&app.world, owner).unwrap();
    for (picker, slot, target) in [(SCROLL, Slot::VirtualListScrollRect, owner), (TEMPLATE, Slot::VirtualListRowTemplate, topology.row_template)] {
        let old = slot.binding(&app.world, owner).unwrap();
        let before = depth(&app);
        choose(&mut state, &mut app, picker, &format!("VListPick_{picker}_0"));
        assert_eq!(slot.binding(&app.world, owner), Some(Binding::Unassigned));
        if picker == SCROLL { assert_eq!(resolve_virtual_list(&app.world, owner).unwrap().scroll_rect, owner); }
        assert!(app.world.get_entity(target).is_ok());
        let id = format!("VListPick_{picker}_{}", target.to_bits());
        choose(&mut state, &mut app, picker, &id);
        assert_eq!(slot.binding(&app.world, owner), Some(old));
        assert_eq!(depth(&app), before + 2);
        state.undo(&mut app).unwrap();
        assert_eq!(slot.binding(&app.world, owner), Some(Binding::Unassigned));
        state.undo(&mut app).unwrap();
        assert_eq!(slot.binding(&app.world, owner), Some(old));
    }
    let stale = app.world.spawn((LocalTransform::default(), RectTransform::default(), ParentEntity(owner), SceneName("Candidate".into()))).id();
    let id = format!("VListPick_{TEMPLATE}_{}", stale.to_bits());
    command(&mut state, &mut app, TEMPLATE);
    assert!(picker_entries(&state, &app, TEMPLATE).unwrap().iter().any(|entry| matches!(entry, MenuEntry::Item { id: key, enabled: true, .. } if key == &id)));
    app.world.entity_mut(stale).insert(ParentEntity(topology.content));
    let before = depth(&app);
    command(&mut state, &mut app, &id);
    assert_eq!(app.world.get::<UiVirtualList>(owner).unwrap().row_template.resolve(&app.world), Some(topology.row_template));
    assert_eq!(depth(&app), before);
}
