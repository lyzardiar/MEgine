use super::*;
use crate::inspector_canvas_control_actions::{CHECKS, Control, PADDING, SOFTNESS};
use me_scene::{CanvasBindingSlot as Slot, RectMask2D, RectTransform, ScrollRect, UiInputField, UiText};

fn create(p: &mut Probe, kind: Control) -> Entity {
    p.state.select_entity(None, &p.app);
    p.command(match kind { Control::Input => "Menu_CreateUiInputField", Control::Scroll => "Menu_CreateUiScrollView", Control::Mask => unreachable!() });
    p.state.selected.unwrap()
}

fn input(p: &mut Probe, id: &str, text: &str) {
    p.click(id);
    p.input.handle_ime_commit(text, &mut p.state);
    p.tap(KeyCode::Enter);
}

#[test]
fn shared_controls_add_only_missing_toggle_fold_and_remove_in_one_step() {
    for (kind, id) in Control::ALL.into_iter().zip([CHECKS[0], CHECKS[1], CHECKS[4]]) {
        let mut p = Probe::empty(200.0);
        let pair = [p.entity, p.object("Other")];
        p.command(kind.add_id());
        p.command(id);
        select(&mut p, &pair);
        assert!(!visible(&p.tree(), kind.fold_id()));
        assert_eq!(p.search(kind.title()).as_deref(), Some(kind.add_id()), "{kind:?}");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (3, 0));
        assert!(visible(&p.tree(), &format!("{id}::mixed")), "{kind:?}");
        p.click(kind.fold_id());
        assert!(!visible(&p.tree(), id));
        p.click(kind.fold_id());
        p.click(id);
        assert!(!visible(&p.tree(), &format!("{id}::mixed")));
        p.menu(kind.menu_id(), "CompCtx_Remove");
        assert!(pair.iter().all(|&e| !kind.present(&p.app.world, e)));
        assert_eq!(p.history(), (5, 0));
        for _ in 0..3 { p.undo(); }
        assert!(kind.present(&p.app.world, pair[0]));
        assert!(!kind.present(&p.app.world, pair[1]) && p.app.world.get::<RectTransform>(pair[1]).is_none());
        p.redo();
        assert!(visible(&p.tree(), &format!("{id}::mixed")));
    }
}

#[test]
fn paste_keeps_local_text_and_placeholder_and_fails_atomically_for_locked_children() {
    let mut p = Probe::empty(320.0);
    let src = create(&mut p, Control::Input);
    let pair = [create(&mut p, Control::Input), create(&mut p, Control::Input)];
    let bindings = |p: &Probe| pair.map(|e| [Slot::InputText, Slot::InputPlaceholder].map(|s| s.resolve(&p.app.world, e).unwrap()));
    let original = bindings(&p);
    let text = |p: &Probe| original.map(|[e, _]| p.app.world.get::<UiText>(e).unwrap().text.clone());
    let initial = text(&p);
    p.app.world.get_mut::<UiInputField>(src).unwrap().text = "示例".into();
    p.state.select_entity(Some(src), &p.app);
    p.menu(Control::Input.menu_id(), "CompCtx_Copy");
    select(&mut p, &pair);
    let start = p.history();
    p.state.locked_entities.insert(original[1][0].to_bits());
    p.menu(Control::Input.menu_id(), "CompCtx_Paste");
    assert_eq!(p.history(), start);
    assert_eq!(text(&p), initial);
    p.state.locked_entities.clear();
    p.menu(Control::Input.menu_id(), "CompCtx_Paste");
    assert_eq!(bindings(&p), original);
    assert_eq!(text(&p), ["示例", "示例"]);
    p.menu(Control::Input.menu_id(), "CompCtx_Reset");
    assert_eq!(text(&p), ["", ""]);
    assert_eq!(bindings(&p), original);
    p.undo();
    assert_eq!(text(&p), ["示例", "示例"]);
    p.undo();
    assert_eq!(text(&p), initial);
    let plain = [p.entity, p.object("Unbound")];
    select(&mut p, &plain);
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    for e in plain {
        let input = p.app.world.get::<UiInputField>(e).unwrap();
        assert_eq!(input.text, "示例");
        assert!(input.text_entity.resolve(&p.app.world).is_none() && input.placeholder_entity.resolve(&p.app.world).is_none());
    }
    p.undo();
    assert!(plain.iter().all(|&e| !Control::Input.present(&p.app.world, e)));
}

#[test]
fn scroll_paste_keeps_each_viewport_and_content_and_forbids_partial_add() {
    let mut p = Probe::empty(320.0);
    let src = create(&mut p, Control::Scroll);
    let pair = [create(&mut p, Control::Scroll), create(&mut p, Control::Scroll)];
    let refs = |p: &Probe| pair.map(|e| [Slot::ScrollViewport, Slot::ScrollContent].map(|s| s.resolve(&p.app.world, e).unwrap()));
    let before = refs(&p);
    p.app.world.get_mut::<ScrollRect>(src).unwrap().scroll_sensitivity = 81.0;
    p.state.select_entity(Some(src), &p.app);
    p.menu(Control::Scroll.menu_id(), "CompCtx_Copy");
    select(&mut p, &pair);
    p.menu(Control::Scroll.menu_id(), "CompCtx_Paste");
    assert_eq!(refs(&p), before);
    assert!(pair.iter().all(|&e| p.app.world.get::<ScrollRect>(e).unwrap().scroll_sensitivity == 81.0));
    p.undo();
    assert_eq!(refs(&p), before);
    let empty = p.entity;
    p.state.select_entity(Some(empty), &p.app);
    p.command("AddComp_UiScrollbar");
    select(&mut p, &[empty, src]);
    let start = p.history();
    p.command(Control::Input.add_id());
    assert!([empty, src].iter().all(|&e| !Control::Input.present(&p.app.world, e)));
    assert_eq!(p.history(), start);
}

fn masks() -> (Probe, [Entity; 2]) {
    let mut p = Probe::empty(200.0);
    let pair = [p.entity, p.object("Other")];
    select(&mut p, &pair);
    p.command(Control::Mask.add_id());
    let mut mask = p.app.world.get_mut::<RectMask2D>(pair[0]).unwrap();
    mask.padding = [4.0, 5.0, 6.0, 7.0];
    mask.softness = [8, 12];
    (p, pair)
}

#[test]
fn mask_mixed_numeric_input_reset_drag_and_history() {
    let (mut p, pair) = masks();
    let read = |p: &Probe| pair.map(|e| *p.app.world.get::<RectMask2D>(e).unwrap());
    let initial = read(&p);
    p.click(PADDING[0]);
    assert_eq!(p.state.numeric_draft, "—");
    p.tap(KeyCode::Enter);
    input(&mut p, SOFTNESS[0], "2.5");
    assert_eq!(p.state.numeric_field.as_deref(), Some(SOFTNESS[0]));
    p.tap(KeyCode::Escape);
    assert_eq!(read(&p), initial);
    input(&mut p, PADDING[2], "-12.34");
    assert_eq!(read(&p).map(|m| m.padding[2]), [-12.3; 2]);
    input(&mut p, SOFTNESS[0], "65536");
    assert_eq!(read(&p).map(|m| m.softness), [[1024, 12], [1024, 0]]);
    let at = p.press(PADDING[0]);
    p.drag(at, 15.0);
    assert_eq!(read(&p).map(|m| m.padding[0]), [9.0, 5.0]);
    p.release();
    p.click("Btn_MaskPadReset");
    assert_eq!(read(&p).map(|m| m.padding), [[0.0; 4]; 2]);
    assert_eq!(p.history(), (5, 0));
    for _ in 0..4 { p.undo(); }
    assert_eq!(read(&p), initial);
}

#[test]
fn mask_preview_cancels_on_escape_focus_lock_selection_and_pause() {
    for reason in 0..5 {
        let (mut p, pair) = masks();
        let read = |p: &Probe| pair.map(|e| p.app.world.get::<RectMask2D>(e).unwrap().softness[0]);
        let other = p.object("Replacement");
        let start = p.history();
        let at = p.press(SOFTNESS[0]);
        p.drag(at, 12.0);
        assert_eq!(read(&p), [12, 4]);
        match reason {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => { p.state.locked_entities.insert(pair[0].to_bits()); }
            3 => select(&mut p, &[other, pair[1]]),
            _ => p.state.is_paused = true,
        }
        p.release();
        assert_eq!(read(&p), [8, 0], "{reason}");
        assert_eq!(p.history(), start);
    }
}

#[test]
fn order_copy_locked_legacy_commands_and_pinned_component_menu() {
    let mut p = Probe::empty(320.0);
    let e = p.entity;
    p.command(Control::Scroll.add_id());
    p.command(Control::Mask.add_id());
    p.menu(Control::Scroll.menu_id(), "CanvasControl_MoveUp_ScrollRect");
    assert_eq!(p.state.canvas_controls.order(e)[0], Control::Scroll);
    p.menu(Control::Scroll.menu_id(), "CanvasControl_MoveDown_ScrollRect");
    assert_eq!(p.state.canvas_controls.order(e)[0], Control::Mask);
    p.menu(Control::Mask.menu_id(), "CompCtx_Copy");
    let other = p.object("Missing");
    select(&mut p, &[e, other]);
    p.command("CompCtx_PasteNew");
    assert!(Control::Mask.present(&p.app.world, other));
    let start = p.history();
    p.state.locked_entities.insert(e.to_bits());
    p.command("CanvasControl_Remove_RectMask2D");
    p.command(CHECKS[0]);
    assert_eq!(p.history(), start);
    p.state.locked_entities.clear();
    p.command("CanvasControl_Remove_RectMask2D");
    assert!(!Control::Mask.present(&p.app.world, other) && !Control::Mask.present(&p.app.world, e));
    p.undo();
    assert!(Control::Mask.present(&p.app.world, other) && Control::Mask.present(&p.app.world, e));
    p.click("InspLockBtn");
    let pair = [p.object("A"), p.object("B")];
    select(&mut p, &pair);
    for id in ["Menu_Component", "MenuSub_comp-ui", Control::Scroll.add_id()] {
        let tree = p.tree();
        p.click_point(&tree, center(rect(&tree, id)), id);
    }
    assert!(pair.iter().all(|&e| Control::Scroll.present(&p.app.world, e)));
    assert!(!Control::Scroll.present(&p.app.world, other));
}
