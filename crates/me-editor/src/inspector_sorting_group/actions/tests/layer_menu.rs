use super::*;

#[test]
fn sorting_layer_menu_changes_child_scope_undoes_and_discards_play_edit_on_stop() {
    let mut ed = Editor::new();
    let group = ed.node("Layer test group", None);
    let child = ed.node("Layer test child", Some(group));
    let other = ed.node("Second layer group", None);
    ed.app.world.entity_mut(group).insert(SortingGroup { sorting_layer: "Legacy".into(), ..Default::default() });
    ed.app.world.entity_mut(other).insert(SortingGroup::default());
    ed.app.world.entity_mut(child).insert(SpriteRenderer::default());
    let (index, &(name, rank)) = SORTING_LAYERS_2D.iter().enumerate().find(|(_, (name, _))| *name == "Foreground").unwrap();
    let id = format!("SortingGroupLayer_{index}");
    let check = |ed: &Editor, checked: bool| {
        let rows = picker_entries(&ed.state, &ed.app, LAYER).unwrap();
        assert!(rows.into_iter().any(|row| matches!(row, MenuEntry::Item {
            id: row_id, label, shortcut, checked: current, enabled: true, ..
        } if row_id == id && label == name && shortcut == format!("{rank:+}") && current == checked)));
    };
    ed.select(group);
    ed.command(LAYER);
    check(&ed, false);
    let depth = ed.tx().undo_len();
    ed.select(other);
    ed.command(&id);
    assert_eq!(ed.group(other).sorting_layer, "Default");
    assert_eq!(ed.tx().undo_len(), depth);
    ed.select(group);
    ed.command(LAYER);
    ed.state.locked_entities.insert(group.to_bits());
    ed.command(&id);
    assert_eq!(ed.group(group).sorting_layer, "Legacy");
    assert_eq!(ed.tx().undo_len(), depth);
    ed.state.locked_entities.remove(&group.to_bits());
    ed.command(LAYER);
    ed.command(&id);
    assert_eq!(ed.group(group).sorting_layer, name);
    assert_eq!(ui::light_root(&ed.app.world, child).unwrap().1, name);
    assert_eq!(ed.tx().undo_len(), depth + 1);
    ed.command(LAYER);
    check(&ed, true);
    ed.state.close_menus();
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Change Sorting Group Layer"));
    assert_eq!(ed.group(group).sorting_layer, "Legacy");
    assert_eq!(ui::light_root(&ed.app.world, child).unwrap().1, "Default");
    ed.state.enter_play_mode_with(&mut ed.app, |_, _, _| Ok(()));
    assert!(ed.state.is_playing);
    ed.state.select_by_name(&mut ed.app, "Layer test group");
    let runtime = ed.state.selected.unwrap();
    let play_history = (ed.tx().undo_len(), ed.tx().redo_len());
    ed.command(LAYER);
    ed.command(&id);
    assert_eq!(ed.group(runtime).sorting_layer, name);
    assert_eq!((ed.tx().undo_len(), ed.tx().redo_len()), play_history);
    ed.state.exit_play_mode(&mut ed.app);
    ed.state.select_by_name(&mut ed.app, "Layer test group");
    assert_eq!(ed.group(ed.state.selected.unwrap()).sorting_layer, "Legacy");
}
