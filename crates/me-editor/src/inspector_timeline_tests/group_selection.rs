use super::*;

fn press_blank(p: &mut Probe, tree: &UiTree, point: [f32; 2]) {
    p.input.cursor_px = point;
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, &mut p.state, &mut p.app, None);
}

fn toggle_key(p: &mut Probe, name: &str, modifier: ModifiersState) {
    p.input.modifiers = modifier;
    p.timeline_click(name);
    p.input.modifiers = ModifiersState::empty();
}

#[test]
fn timeline_group_retime_across_tracks_is_one_undoable_edit() {
    let mut p = timeline();
    {
        let mut tl = p.app.world.get_mut::<TimelinePlayer>(p.entity).unwrap();
        tl.rotation_keys.insert(1, (1.0, Quat::from_rotation_y(0.5)));
        tl.scale_keys.insert(1, (1.5, Vec3::splat(2.0)));
        assert!(tl.set_key_curve(0, 1, me_anim::TimelineKeyCurve { out_tangent: [Some(1.0), None, None], ..Default::default() }));
    }
    p.timeline_click("TlKey_0_1");
    for name in ["TlKey_0_2", "TlKey_1_1", "TlKey_2_1"] { toggle_key(&mut p, name, ModifiersState::CONTROL); }
    p.timeline_click("TlTransportPlay");
    let initial = p.tl().clone();
    let history = p.history();
    let lane = rect(&p.tree(), "TlLane_0").width;
    let start = p.timeline_press("TlKey_0_1");
    assert!(preview::current(&p.state).unwrap().running);
    p.drag(start, lane * 0.25);
    assert!(preview::current(&p.state).is_none());
    assert_eq!(p.tl(), &initial);
    assert_eq!(p.history(), history);
    crate::legacy_animation::with_preview_pose(&p.state, &mut p.app, |app| {
        assert_eq!(app.world.get::<LocalTransform>(p.entity).unwrap().translation, [4.0; 3]);
    });
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    p.state.tools.tl_auto_key = true;
    p.release();
    let moved = p.tl().clone();
    assert_eq!(moved.translation_keys, [(0.0, Vec3::ZERO), (2.0, Vec3::splat(4.0)), (3.0, Vec3::splat(6.0)), (4.0, Vec3::splat(8.0))]);
    assert_eq!(moved.rotation_keys[1].0, 2.0);
    assert_eq!(moved.scale_keys[1].0, 2.5);
    assert_eq!(moved.key_curve(0, 1), initial.key_curve(0, 1));
    assert_eq!(moved.time, initial.time);
    assert_eq!(p.history(), (history.0 + 1, 0));
    assert_eq!(p.state.tools.tl_selected_keys.len(), 4);
    p.tap(KeyCode::Backspace);
    assert_eq!(p.tl().translation_keys.len(), 2);
    assert_eq!(p.tl().rotation_keys.len(), 2);
    assert_eq!(p.tl().scale_keys.len(), 2);
    assert!(p.tl().key_curves.is_empty());
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.undo();
    assert_eq!(p.tl(), &moved);
    p.undo();
    assert_eq!(p.tl(), &initial);
    p.redo();
    assert_eq!(p.tl(), &moved);
}

#[test]
fn timeline_group_marquee_deduplicates_curves_and_clips_scrolled_tracks() {
    let mut p = timeline();
    p.timeline_click("TlView_Curves");
    let tree = p.tree();
    let lane = rect(&tree, "TlLane_0");
    let left = rect(&tree, "TlKey_0_1").x - 12.0;
    let right = rect(&tree, "TlKey_0_2::z").x + 20.0;
    press_blank(&mut p, &tree, [left, lane.y + 2.0]);
    p.input.handle_cursor_moved(right, bottom(lane) - 2.0, Some(&tree), &mut p.state, &mut p.app);
    assert!(p.tree().iter().any(|(_, node)| node.name == "TlMarquee"));
    p.release();
    assert_eq!(p.state.tools.tl_selected_keys.iter().map(|key| key.index).collect::<Vec<_>>(), [1, 2]);
    assert!(p.tangent_handles().is_empty());
    toggle_key(&mut p, "TlKey_0_1::y", ModifiersState::CONTROL);
    assert_eq!(p.state.tools.tl_selected_keys.len(), 1);
    toggle_key(&mut p, "TlKey_0_1", ModifiersState::SUPER);
    assert_eq!(p.state.tools.tl_selected_keys.len(), 2);
    let history = p.history();
    let before = p.tl().clone();
    let start = p.timeline_press("TlKey_0_1::z");
    let tree = p.tree();
    p.input.handle_cursor_moved(start[0] + lane.width * 0.25, start[1] - 13.0, Some(&tree), &mut p.state, &mut p.app);
    p.release();
    assert_eq!(p.tl().translation_keys[1], (2.0, before.translation_keys[1].1));
    assert_eq!(p.tl().translation_keys[2], (3.0, before.translation_keys[2].1));
    assert_eq!(p.history(), (history.0 + 1, 0));

    p.timeline_click("TlView_Dopesheet");
    let pane = |id| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
    p.state.dock.main = DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.78, first: pane("scene_view"), second: pane("timeline") };
    p.timeline_click("TlExpandPosBtn");
    p.state.tools.tl_scroll = f32::MAX;
    let tree = p.tree();
    let body = rect(&tree, "TlDopesheetBody");
    let lane = rect(&tree, "TlLane_0");
    let from = [lane.x + lane.width * 0.35, body.y + 2.0];
    assert!(bottom(rect(&tree, "TlKey_0_1")) < body.y);
    let to = [lane.x + lane.width, bottom(body) + 50.0];
    let mut expected = Vec::new();
    for track in 0..3 {
        let key = rect(&tree, &format!("TlKey_{track}_{}", if track == 0 { 3 } else { 1 }));
        if bottom(key) > body.y && key.y < bottom(body) { expected.push(track); }
    }
    assert!(expected.contains(&1) && expected.contains(&2));
    press_blank(&mut p, &tree, from);
    p.input.handle_cursor_moved(to[0], to[1], Some(&tree), &mut p.state, &mut p.app);
    p.release();
    let keys = &p.state.tools.tl_selected_keys;
    for track in expected { assert_eq!(keys.iter().filter(|key| key.track == track && key.time == 4.0).count(), 1); }
    assert!(keys.iter().filter(|key| key.track == 0 && key.index == 1).count() <= 1);
    assert!(!keys.iter().any(|key| key.time == 0.0));
}

#[test]
fn timeline_group_drag_rejects_collision_conflict_and_cancellations() {
    let mut p = timeline();
    p.timeline_click("TlKey_0_1");
    toggle_key(&mut p, "TlKey_0_2", ModifiersState::CONTROL);
    let initial = p.tl().clone();
    let history = p.history();
    let lane = rect(&p.tree(), "TlLane_0").width;
    for stage in 0..4 {
        let start = p.timeline_press("TlKey_0_1");
        p.drag(start, if stage == 0 { -lane * 0.25 } else { lane * 0.25 });
        match stage {
            0 => assert_eq!(crate::legacy_animation::timeline(&p.state, &p.app, p.entity), Some(&initial)),
            1 => p.tap(KeyCode::Escape),
            2 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            _ => p.app.world.get_mut::<TimelinePlayer>(p.entity).unwrap().looping = !initial.looping,
        }
        p.release();
        let mut expected = initial.clone();
        if stage == 3 { expected.looping = !expected.looping; }
        assert_eq!(p.tl(), &expected);
        assert_eq!(p.history(), history);
    }

    p.timeline_click("TlMulti");
    assert!(preview::group_active(&p.state));
    let tree = p.tree();
    let body = rect(&tree, "TlDopesheetBody");
    let point = [body.x + body.width * 0.55, body.y + 12.0];
    press_blank(&mut p, &tree, point);
    p.input.handle_cursor_moved(point[0] + 30.0, point[1] + 15.0, Some(&tree), &mut p.state, &mut p.app);
    p.release();
    p.tap(KeyCode::Delete);
    assert!(preview::group_active(&p.state));
    assert!(p.state.tools.tl_selected_keys.is_empty());
    assert_eq!(p.history(), history);
}
