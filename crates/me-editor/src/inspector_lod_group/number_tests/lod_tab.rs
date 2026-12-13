use super::*;

#[test]
fn audit_route_lod_tab_commits_threshold_center_and_diameter_once_per_edit() {
    let mut e = Editor::new();
    let tab = |e: &mut Editor, mods, expected: &str| {
        e.key(KeyCode::Tab, mods);
        assert_eq!(e.state.lod_inspector.focus.as_deref(), Some(expected));
        e.tree(); // A frame rebuild must keep the next field's updated baseline.
    };
    let forward = ModifiersState::empty();
    let z = "LodGroup_Center_2";
    e.click(THRESHOLD);
    e.type_text("65");
    tab(&mut e, forward, "LodGroup_PickMember_0");
    assert_eq!(e.group().levels[0].min_screen_height, 0.65);
    assert!(e.state.lod_inspector.draft.is_none());
    assert_eq!(e.undo_count(), 1);

    e.click(Y);
    e.type_text("-2.5");
    tab(&mut e, forward, z);
    e.type_text("4");
    tab(&mut e, forward, DIAMETER);
    assert_eq!(e.group().local_center, [0.0, -2.5, 4.0]);
    assert_eq!(e.undo_count(), 3);
    e.type_text("0");
    tab(&mut e, ModifiersState::SHIFT, z);
    assert_eq!(e.state.lod_inspector.error.as_ref().unwrap().0, DIAMETER);
    assert_eq!(e.group().local_diameter, 1.0);
    assert_eq!(e.undo_count(), 3);
    tab(&mut e, forward, DIAMETER);
    e.type_text("7.5");
    tab(&mut e, forward, RECALCULATE);
    assert!(e.state.lod_inspector.error.is_none());
    assert_eq!(e.group().local_diameter, 7.5);
    assert_eq!(e.undo_count(), 4);
    let edited = e.group().clone();
    for depth in (0..4).rev() {
        e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        assert_eq!(e.undo_count(), depth);
    }
    assert_eq!(e.group(), &LodGroup::default());
    for _ in 0..4 {
        e.key(KeyCode::KeyY, ModifiersState::CONTROL);
    }
    assert_eq!(e.group(), &edited);
}
