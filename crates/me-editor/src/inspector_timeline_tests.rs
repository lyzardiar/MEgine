use super::*;
use me_anim::{CurveInterpMode, TimelinePlayer};
use me_base::{Quat, Vec3};

fn timeline() -> Probe {
    let mut p = Probe::empty(320.0);
    p.app.world.entity_mut(p.entity).insert(TimelinePlayer {
        duration: 4.0, time: 1.0, curve_mode: CurveInterpMode::Linear,
        translation_keys: vec![(0.0, Vec3::ZERO), (1.0, Vec3::splat(4.0)), (2.0, Vec3::splat(6.0)), (4.0, Vec3::splat(8.0))],
        rotation_keys: vec![(0.0, Quat::IDENTITY), (4.0, Quat::from_rotation_y(1.0))],
        scale_keys: vec![(0.0, Vec3::ONE), (4.0, Vec3::splat(3.0))],
        ..Default::default()
    });
    p.click("TlOpenWindow");
    assert_eq!(p.state.focus_panel, FocusPanel::Timeline);
    assert!(!crate::timeline_2d_actions::uses_panel(&p.state, &p.app));
    p
}

impl Probe {
    fn tl(&self) -> &TimelinePlayer { self.app.world.get(self.entity).unwrap() }

    fn timeline_click(&mut self, id: &str) {
        let tree = self.tree();
        self.click_point(&tree, center(rect(&tree, id)), id);
    }

    fn timeline_press(&mut self, id: &str) -> [f32; 2] {
        let tree = self.tree();
        let [x, y] = center(rect(&tree, id));
        assert_eq!(hover_name(&tree, x, y), id);
        self.input.cursor_px = [x, y];
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut self.state, &mut self.app, None);
        [x, y]
    }
}

#[test]
fn retime_preserves_all_keys_and_batches_crossings_in_both_views() {
    for curves in [false, true] {
        let mut p = timeline();
        if curves { p.timeline_click("TlView_Curves"); }
        let lane = rect(&p.tree(), "TlLane_0").width;
        if !curves { p.timeline_click("TlExpandPosBtn"); }
        let tree = p.tree();
        let [x, y] = center(rect(&tree, if curves { "TlKey_0_1::y" } else { "TlKey_0_1::Position.x" }));
        assert_eq!(hover_name(&tree, x, y), "TlKey_0_1");
        let initial = p.tl().clone();
        let h = p.history();
        let start = p.timeline_press("TlKey_0_1");
        p.drag(start, lane * 0.5);
        p.tap(KeyCode::Delete);
        assert_eq!(p.tl().translation_keys[2], (3.0, Vec3::splat(4.0)));
        p.drag(start, lane * 0.25);
        assert_eq!(p.tl(), &initial);
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        p.release();
        assert_eq!(p.history(), h);
        let start = p.timeline_press("TlKey_0_1");
        for fraction in [0.41, 0.12, 0.5] { p.drag(start, lane * fraction); }
        assert_eq!(p.history(), h);
        p.release();
        let moved = p.tl().clone();
        assert_eq!(moved.translation_keys, [initial.translation_keys[0], initial.translation_keys[2], (3.0, Vec3::splat(4.0)), initial.translation_keys[3]]);
        assert_eq!(p.state.tools.tl_selected_key.unwrap().index, 2);
        assert_eq!(p.transform(p.entity).translation, [4.0; 3]);
        assert_eq!(p.transform(p.entity).scale, [2.5; 3]);
        assert_eq!(p.history(), (h.0 + 1, 0));
        p.tap(KeyCode::Delete);
        assert_eq!(p.tl().translation_keys.len(), 3);
        assert_eq!(p.transform(p.entity).translation, [7.0; 3]);
        p.undo();
        assert_eq!(p.tl(), &moved);
        p.undo();
        assert_eq!(p.tl(), &initial);
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        p.redo();
        assert_eq!(p.tl(), &moved);
    }
}

#[test]
fn timeline_cancel_switch_and_lock_never_retarget_keys() {
    let mut p = timeline();
    let other = p.object("Other");
    let original = p.tl().clone();
    p.app.world.entity_mut(other).insert(original.clone());
    let h = p.history();
    for stop in 0..4 {
        let start = p.timeline_press("TlKey_0_1");
        if stop == 3 { p.state.select_entity(Some(other), &p.app); }
        p.drag(start, 150.0);
        match stop {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => p.state.select_entity(Some(other), &p.app),
            _ => {}
        }
        p.release();
        if stop >= 2 { p.tap(KeyCode::Delete); }
        assert_eq!(p.tl(), &original);
        assert_eq!(p.app.world.get::<TimelinePlayer>(other), Some(&original));
        assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
        p.state.select_entity(Some(p.entity), &p.app);
    }
    p.state.locked_entities.insert(p.entity.to_bits());
    let start = p.timeline_press("TlKey_0_1");
    p.drag(start, 180.0);
    p.release();
    p.tap(KeyCode::Backspace);
    for id in ["TlStepFwdBtn", "TlAddKeyBtn", "TlInterp_Stepped", "TlClearKeysBtn", "TlTransportLoop"] { p.command(id); }
    assert_eq!(p.tl(), &original);
    assert_eq!(p.history(), h);
}

#[test]
fn timeline_transport_interpolation_and_clear_are_reversible() {
    let mut p = timeline();
    let h = p.history().0;
    let initial = p.tl().clone();
    p.timeline_click("TlStepFwdBtn");
    assert_eq!(p.tl().time, 61.0 / 60.0);
    assert!(p.transform(p.entity).translation[0] > 4.0);
    p.timeline_click("TlInterp_Stepped");
    assert_eq!(p.transform(p.entity).translation, [4.0; 3]);
    p.timeline_click("TlAddKeyBtn");
    assert_eq!(p.tl().translation_keys.len(), 5);
    p.timeline_click("TlClearKeysBtn");
    assert!(p.tl().translation_keys.is_empty() && p.tl().rotation_keys.is_empty() && p.tl().scale_keys.is_empty());
    assert_eq!(p.history().0, h + 4);
    for _ in 0..4 { p.undo(); }
    assert_eq!(p.tl(), &initial);
    let start = p.timeline_press("Slider_TlScrub");
    p.drag(start, 130.0);
    p.drag(start, 80.0);
    p.release();
    assert!(p.tl().time > 2.0);
    assert_eq!(p.history(), (h + 1, 0));
    p.timeline_click("Slider_TlClipDur_Val");
    p.replace_number("1.75");
    p.tap(KeyCode::Enter);
    assert_eq!((p.tl().duration, p.tl().time), (1.75, 1.75));
    assert_eq!(p.history(), (h + 2, 0));
    p.undo();
    p.undo();
    assert_eq!(p.tl(), &initial);
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
}
