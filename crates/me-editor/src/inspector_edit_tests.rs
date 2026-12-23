//! Exercise the actual dock, pointer, keyboard and history paths.
use super::*;

impl Probe {
    fn press(&mut self, name: &str) -> [f32; 2] {
        let tree = self.tree();
        let [x, y] = center(rect(&tree, name));
        assert_eq!(hover_name(&tree, x, y), name);
        self.input.cursor_px = [x, y];
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut self.state, &mut self.app, None);
        [x, y]
    }

    fn drag(&mut self, [x, y]: [f32; 2], dx: f32) {
        let tree = self.tree();
        self.input.handle_cursor_moved(x + dx, y, Some(&tree), &mut self.state, &mut self.app);
    }

    fn release(&mut self) {
        let tree = self.tree();
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut self.state, &mut self.app, None);
    }

    fn transform(&self, e: Entity) -> LocalTransform { *self.app.world.get::<LocalTransform>(e).unwrap() }
}

#[test]
fn locked_transform_owns_numeric_drag_reset_and_paste() {
    let mut p = Probe::new(320.0, "HeroSphere", None);
    let other = p.app.world.spawn((LocalTransform::IDENTITY, me_scene::SceneName("Other".into()))).id();
    p.app.world.get_mut::<LocalTransform>(p.entity).unwrap().scale = [2.0, 3.0, -4.0];
    let before = p.transform(p.entity);
    let history = p.history();
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    assert_eq!(p.state.inspected_entity(), Some(p.entity));
    p.click("CompMenu_Transform");
    p.click("CompCtx_Copy");
    assert_eq!(p.history(), history);
    assert!(!p.state.scene_dirty);
    p.click("InspUniformScaleBtn");
    p.click("Scrub_Scale_X");
    p.replace_number("-4");
    p.tap(KeyCode::Enter);
    assert_eq!(p.transform(p.entity).scale, [-4.0, -6.0, 8.0]);
    let start = p.press("Scrub_Scale_Y");
    p.drag(start, 50.0);
    p.drag(start, 150.0);
    p.release();
    assert_eq!(p.transform(p.entity).scale, [-2.0, -3.0, 4.0]);
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.click("CompMenu_Transform");
    p.click("CompCtx_ResetScale");
    assert_eq!(p.transform(p.entity), LocalTransform { scale: [1.0; 3], ..before });
    p.click("CompMenu_Transform");
    p.click("CompCtx_Paste");
    assert_eq!(p.transform(p.entity), before);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.transform(p.entity).scale, [1.0; 3]);
    p.state.redo(&mut p.app).unwrap();
    assert_eq!(p.transform(p.entity), before);
    assert_eq!(p.transform(other), LocalTransform::IDENTITY);
}

#[test]
fn transform_interrupted_scrub_does_not_leak_preview() {
    let mut p = Probe::new(200.0, "HeroSphere", None);
    let other = p.app.world.spawn(LocalTransform::IDENTITY).id();
    let before = p.transform(p.entity);
    let history = p.history();
    for cancel in 0..5 {
        let start = p.press("Scrub_Pos_X");
        p.drag(start, 50.0);
        assert_ne!(p.transform(p.entity), before);
        match cancel {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None),
            3 => p.drag(start, 0.0),
            _ => p.state.select_entity(Some(other), &p.app),
        }
        p.release();
        if cancel == 3 { p.tap(KeyCode::Escape); }
        assert_eq!(p.transform(p.entity), before, "cancel {cancel}");
        assert_eq!(p.transform(other), LocalTransform::IDENTITY);
        assert_eq!(p.history(), history);
        assert!(!p.state.scene_dirty);
    }
}

#[test]
fn linked_scale_handles_zero_and_extreme_ratios() {
    use crate::inspector_actions::scaled_axes;
    assert_eq!(scaled_axes([0.0, 1.0, -2.0], 0, 2.0, true), [2.0, 1.0, -2.0]);
    assert_eq!(scaled_axes([0.0; 3], 1, 2.0, true), [2.0; 3]);
    assert_eq!(scaled_axes([1.0; 3], 2, -2.0, false), [1.0, 1.0, -2.0]);
    let extreme = [f32::MIN_POSITIVE, f32::MAX, 1.0];
    assert_eq!(scaled_axes(extreme, 0, 2.0, true), extreme);
}
