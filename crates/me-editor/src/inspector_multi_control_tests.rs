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
    let action = |p: &mut Probe, prefix: &str| p.tree().iter().find_map(|(_, node)| node.name.starts_with(prefix).then(|| node.name.clone())).unwrap();
    p.click(Control::Scroll.menu_id());
    p.command("CanvasControl_MoveUp_ScrollRect");
    assert_eq!(p.state.canvas_controls.order(e)[0], Control::Mask);
    let up = action(&mut p, "CanvasControl_MoveUp_ScrollRect_");
    p.click(&up);
    assert_eq!(p.state.canvas_controls.order(e)[0], Control::Scroll);
    p.click(Control::Scroll.menu_id());
    let stale_down = action(&mut p, "CanvasControl_MoveDown_ScrollRect_");
    p.state.close_menus();
    p.click(Control::Scroll.menu_id());
    p.command(&stale_down);
    assert_eq!(p.state.canvas_controls.order(e)[0], Control::Scroll);
    let down = action(&mut p, "CanvasControl_MoveDown_ScrollRect_");
    p.click(&down);
    assert_eq!(p.state.canvas_controls.order(e)[0], Control::Mask);
    p.menu(Control::Mask.menu_id(), "CompCtx_Copy");
    let other = p.object("Missing");
    select(&mut p, &[e, other]);
    p.command("CompCtx_PasteNew");
    assert!(!Control::Mask.present(&p.app.world, other));
    // Only one member has a Rect Transform, so the group has no common Transform header.
    p.menu("OpenAddCompBtn", "CompCtx_PasteNew");
    assert!(Control::Mask.present(&p.app.world, other));
    let start = p.history();
    p.state.locked_entities.insert(e.to_bits());
    p.command("CanvasControl_Remove_RectMask2D");
    p.command(CHECKS[0]);
    assert_eq!(p.history(), start);
    p.state.locked_entities.clear();
    p.command("CanvasControl_Remove_RectMask2D");
    assert_eq!(p.history(), start);
    p.menu(Control::Mask.menu_id(), "CompCtx_Remove");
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

#[test]
fn canvas_component_headers_reject_stale_left_and_right_clicks_with_same_primary() {
    use crate::inspector_standard_control_actions::Kind;
    for (menu, fold, kind) in [
        (Control::Mask.menu_id(), Control::Mask.fold_id(), CompKind::CanvasControl(Control::Mask)),
        (Kind::Slider.header().3, Kind::Slider.header().0, CompKind::Standard(Kind::Slider)),
    ] {
        let mut p = Probe::empty(320.0);
        let [a, b, c] = [p.entity, p.object("B"), p.object("C")];
        for e in [a, b, c] {
            let mut object = p.app.world.entity_mut(e);
            match kind {
                CompKind::CanvasControl(_) => { object.insert(RectMask2D::default()); }
                _ => { object.insert(me_scene::UiSlider::default()); }
            }
        }
        p.state.canvas_fields_folded.insert(fold);
        select(&mut p, &[a, b]);
        let stale = p.tree();
        select(&mut p, &[c, b]);
        assert_eq!(p.state.active_inspected_entity(), Some(b));
        let start = p.history();
        for (name, button) in [(menu, MouseButton::Left), (fold, MouseButton::Right)] {
            let click = |p: &mut Probe, tree: &UiTree| {
                let [x, y] = center(rect(tree, name));
                assert_eq!(hover_name(tree, x, y), name);
                p.input.cursor_px = [x, y];
                for edge in [ElementState::Pressed, ElementState::Released] {
                    p.input.handle_mouse_button(button, edge, tree, &mut p.state, &mut p.app, None);
                }
            };
            click(&mut p, &stale);
            assert_eq!(p.state.open_menu, OpenMenu::None);
            let current = p.tree();
            click(&mut p, &current);
            assert_eq!(p.state.open_menu, OpenMenu::CompContext);
            assert_eq!(p.state.context_comp, Some(kind));
            p.state.close_menus();
        }
        assert_eq!(p.history(), start);
    }
}

fn scrolls(width: f32) -> (Probe, [Entity; 2], [Entity; 2]) {
    let mut p = Probe::empty(width);
    let owners = [create(&mut p, Control::Scroll), create(&mut p, Control::Scroll)];
    let contents = owners.map(|e| Slot::ScrollContent.resolve(&p.app.world, e).unwrap());
    p.app.world.get_mut::<RectTransform>(contents[1]).unwrap().size_delta[1] = 420.0;
    select(&mut p, &owners);
    (p, owners, contents)
}

fn positions(p: &Probe, contents: [Entity; 2]) -> [[f32; 2]; 2] {
    contents.map(|e| p.app.world.get::<RectTransform>(e).unwrap().anchored_position)
}

#[test]
fn shared_scroll_positions_preserve_other_axis_and_move_each_content_once() {
    let (mut p, owners, contents) = scrolls(320.0);
    for e in owners { p.app.world.get_mut::<ScrollRect>(e).unwrap().horizontal = true; }
    for e in contents {
        let mut rect = p.app.world.get_mut::<RectTransform>(e).unwrap();
        rect.size_delta[0] = 100.0;
        rect.anchored_position[0] = 12.0;
    }
    let start = p.history();
    p.click("Btn_ScrollJumpCenter");
    assert_eq!(positions(&p, contents), [[12.0, 60.0], [12.0, 120.0]]);
    assert_eq!(p.history(), (start.0 + 1, 0));
    input(&mut p, "Input_ScrollNormY", "-1");
    assert_eq!(positions(&p, contents), [[12.0, 120.0], [12.0, 240.0]]);
    let at = p.press("Slider_CanvasScrollNorm1");
    p.drag(at, 20.0);
    p.tap(KeyCode::Escape);
    p.release();
    assert_eq!(positions(&p, contents), [[12.0, 120.0], [12.0, 240.0]]);
    p.undo();
    assert_eq!(positions(&p, contents), [[12.0, 60.0], [12.0, 120.0]]);
    p.undo();
    assert_eq!(positions(&p, contents), [[12.0, 0.0]; 2]);
    assert_eq!(owners.map(|e| p.app.world.get::<ScrollRect>(e).unwrap().normalized_position), [[0.0, 1.0]; 2]);
}

#[test]
fn shared_scroll_clamps_on_mode_change_and_rejects_invalid_commands() {
    let (mut p, owners, contents) = scrolls(200.0);
    let picker = "Drop_ScrollMovementType";
    p.menu(picker, "CanvasControlPick_Drop_ScrollMovementType_1");
    input(&mut p, "Input_ScrollNormY", "-0.5");
    let old = positions(&p, contents);
    assert_eq!(old, [[0.0, 180.0], [0.0, 360.0]]);
    let start = p.history();
    input(&mut p, "Input_ScrollNormY", "3e38");
    p.command("CanvasControlPick_Drop_ScrollMovementType_2");
    p.state.locked_entities.insert(contents[1].to_bits());
    p.menu(picker, "CanvasControlPick_Drop_ScrollMovementType_0");
    assert_eq!(p.history(), start);
    assert_eq!(positions(&p, contents), old);
    p.state.locked_entities.clear();
    p.menu(picker, "CanvasControlPick_Drop_ScrollMovementType_0");
    assert_eq!(positions(&p, contents), [[0.0, 120.0], [0.0, 240.0]]);
    assert_eq!(p.history(), (start.0 + 1, 0));
    p.undo();
    assert_eq!(positions(&p, contents), old);
    assert!(owners.iter().all(|&e| p.app.world.get::<ScrollRect>(e).unwrap().movement_type == me_scene::ScrollMovementType::Unrestricted));
}

#[test]
fn shared_scroll_requires_all_axes_and_links_and_edits_settings_independently() {
    let (mut p, owners, contents) = scrolls(320.0);
    p.app.world.get_mut::<ScrollRect>(owners[0]).unwrap().vertical = false;
    let start = p.history();
    assert!(visible(&p.tree(), "Chk_ScrollVertical::mixed"));
    assert!(!visible(&p.tree(), "Btn_ScrollJumpBottom"));
    p.command("Btn_ScrollJumpBottom");
    assert_eq!(p.history(), start);
    p.click(CHECKS[3]);
    assert!(visible(&p.tree(), "Btn_ScrollJumpBottom"));
    p.app.world.get_mut::<RectTransform>(contents[0]).unwrap().size_delta[1] = 150.0;
    assert!(!visible(&p.tree(), "Slider_CanvasScrollNorm1"));
    p.command("Btn_ScrollJumpBottom");
    p.app.world.get_mut::<ScrollRect>(owners[0]).unwrap().content = Default::default();
    p.command("Btn_ScrollJumpBottom");
    assert_eq!(p.history(), (start.0 + 1, 0));
    assert_eq!(positions(&p, contents), [[0.0; 2]; 2]);
    input(&mut p, "Input_ScrollSensitivity", "999");
    input(&mut p, "Input_ScrollDragThreshold", "0");
    for e in owners {
        let scroll = p.app.world.get::<ScrollRect>(e).unwrap();
        assert_eq!([scroll.scroll_sensitivity, scroll.drag_threshold_px], [500.0, 1.0]);
    }
}

#[test]
fn play_positioning_is_single_owner_only_and_honors_locked_content() {
    let (mut p, owners, contents) = scrolls(320.0);
    p.state.is_playing = true;
    p.command("Btn_ScrollJumpCenter");
    assert_eq!(positions(&p, contents), [[0.0; 2]; 2]);
    p.state.select_entity(Some(owners[0]), &p.app);
    p.click("Btn_ScrollJumpCenter");
    assert_eq!(positions(&p, contents)[0][1], 60.0);
    input(&mut p, "Input_ScrollNormY", "0.25");
    assert_eq!(positions(&p, contents)[0][1], 90.0);
    p.command("Chk_ScrollVertical");
    assert!(p.app.world.get::<ScrollRect>(owners[0]).unwrap().vertical);
    p.state.locked_entities.insert(contents[0].to_bits());
    p.command("Btn_ScrollJumpTop");
    assert_eq!(positions(&p, contents)[0][1], 90.0);
}

#[test]
fn scroll_mixed_drag_uses_precise_origins_and_slider_uses_absolute_position() {
    let (mut p, owners, contents) = scrolls(440.0);
    let id = "Input_ScrollNormY";
    let read = |p: &Probe| owners.map(|e| p.app.world.get::<ScrollRect>(e).unwrap().normalized_position[1]);
    for (e, y) in owners.into_iter().zip(["0.211", "0.212"]) {
        p.state.select_entity(Some(e), &p.app);
        input(&mut p, id, y);
    }
    select(&mut p, &owners);
    let initial = positions(&p, contents);
    p.click(id);
    assert_eq!(p.state.numeric_draft, "—");
    p.tap(KeyCode::Enter);
    let start = p.history();
    let at = p.press(id);
    p.drag(at, 9.0);
    p.drag(at, 12.0);
    p.release();
    for (y, expected) in read(&p).into_iter().zip([0.251, 0.252]) { assert!((y - expected).abs() < 1e-6); }
    assert_eq!(p.history(), (start.0 + 1, 0));
    p.click("Slider_CanvasScrollNorm1");
    assert_eq!(read(&p), [0.5; 2]);
    for ([x, y], target) in positions(&p, contents).into_iter().zip([60.0, 120.0]) {
        assert_eq!(x, 0.0);
        assert!((y - target).abs() < 0.0001);
    }
    let after = p.history();
    p.click("Btn_ScrollJumpCenter");
    assert_eq!(p.history(), after);
    p.undo();
    p.undo();
    assert_eq!(positions(&p, contents), initial);
}

fn inputs(width: f32) -> (Probe, [Entity; 2], [Entity; 2]) {
    let mut p = Probe::empty(width);
    let owners = [create(&mut p, Control::Input), create(&mut p, Control::Input)];
    let texts = owners.map(|e| Slot::InputText.resolve(&p.app.world, e).unwrap());
    select(&mut p, &owners);
    (p, owners, texts)
}

fn input_texts(p: &Probe, owners: [Entity; 2]) -> [String; 2] {
    owners.map(|e| p.app.world.get::<UiInputField>(e).unwrap().text.clone())
}

fn linked_texts(p: &Probe, texts: [Entity; 2]) -> [String; 2] {
    texts.map(|e| p.app.world.get::<UiText>(e).unwrap().text.clone())
}

#[test]
fn input_field_limits_ime_and_text_sync_are_atomic_per_owner() {
    let (mut p, owners, texts) = inputs(200.0);
    let id = "Input_FieldInitialText";
    let limit = "Input_FieldCharLimit";
    p.app.world.get_mut::<UiInputField>(owners[0]).unwrap().character_limit = 2;
    let start = p.history();
    p.state.locked_entities.insert(texts[1].to_bits());
    input(&mut p, id, "测试123");
    assert_eq!(p.history(), start);
    assert_eq!(input_texts(&p, owners), ["", ""]);
    assert_eq!(linked_texts(&p, texts), ["", ""]);
    p.state.locked_entities.clear();
    input(&mut p, id, "测试123");
    assert_eq!(input_texts(&p, owners), ["测试", "测试123"]);
    assert_eq!(linked_texts(&p, texts), input_texts(&p, owners));
    p.command("Btn_InputApplyLimit");
    assert_eq!(p.history(), (start.0 + 1, 0));
    input(&mut p, limit, "1.5");
    assert_eq!(p.state.numeric_field.as_deref(), Some(limit));
    p.tap(KeyCode::Escape);
    input(&mut p, limit, "1");
    assert_eq!(input_texts(&p, owners), ["测试", "测试123"]);
    p.click("Btn_InputApplyLimit");
    assert_eq!(input_texts(&p, owners), ["测", "测"]);
    assert_eq!(linked_texts(&p, texts), ["测", "测"]);
    assert_eq!(p.history(), (start.0 + 3, 0));
    p.undo();
    assert_eq!(linked_texts(&p, texts), ["测试", "测试123"]);
    p.undo();
    p.undo();
    assert_eq!(input_texts(&p, owners), ["", ""]);
}

#[test]
fn input_field_mixed_password_masks_value_composition_and_readonly_summary() {
    use me_scene::InputContentType;
    let (mut p, owners, _) = inputs(320.0);
    for e in owners { p.app.world.get_mut::<UiInputField>(e).unwrap().text = "隐私示例".into(); }
    p.app.world.get_mut::<UiInputField>(owners[0]).unwrap().content_type = InputContentType::Password;
    let id = "Input_FieldInitialText";
    let tree = p.tree();
    assert_eq!(text(&tree, "Input_FieldInitialText::Value"), "••••");
    assert!(!visible(&tree, "Btn_InputShowPassword"));
    p.click(id);
    p.input.handle_ime_commit("临时", &mut p.state);
    p.state.ime_preedit = "拼音".into();
    let tree = p.tree();
    let WidgetKind::TextInput { value, ime_preedit, .. } = &node(&tree, "Input_FieldInitialText::Draft").kind else { panic!("missing input draft"); };
    assert_eq!(value, "••");
    assert!(ime_preedit.is_empty());
    p.state.select_entity(Some(owners[0]), &p.app);
    assert!(p.state.ime_preedit.is_empty() && p.state.numeric_draft.is_empty() && p.state.numeric_field.is_none());
    p.click("Btn_InputShowPassword");
    assert_eq!(text(&p.tree(), "Input_FieldInitialText::Value"), "隐私示例");
    select(&mut p, &owners);
    assert_eq!(p.state.canvas_controls.show_password, None);
    p.state.locked_entities.insert(owners[1].to_bits());
    assert_eq!(text(&p.tree(), "ReadonlyInput_FieldInitialText"), "••••");
    assert_eq!(input_texts(&p, owners), ["隐私示例", "隐私示例"]);
}

#[test]
fn input_field_multiline_and_numeric_modes_follow_local_rules() {
    use me_scene::{InputContentType, InputLineType};
    let (mut p, owners, texts) = inputs(320.0);
    let id = "Input_FieldInitialText";
    let line = "Drop_FieldLineType";
    let content = "Drop_FieldContentType";
    p.menu(line, "CanvasControlPick_Drop_FieldLineType_2");
    p.click(id);
    p.input.handle_ime_commit("甲-1", &mut p.state);
    p.key(KeyCode::Enter, ModifiersState::SHIFT, None);
    p.input.handle_ime_commit("乙2.3.4", &mut p.state);
    p.tap(KeyCode::Enter);
    assert_eq!(input_texts(&p, owners), ["甲-1\n乙2.3.4"; 2]);
    assert_eq!(linked_texts(&p, texts), input_texts(&p, owners));
    p.app.world.get_mut::<UiInputField>(owners[0]).unwrap().line_type = InputLineType::SingleLine;
    p.click("Btn_InputReplaceNewlines");
    assert_eq!(linked_texts(&p, texts), ["甲-1 乙2.3.4", "甲-1\n乙2.3.4"]);
    p.undo();
    p.menu(content, "CanvasControlPick_Drop_FieldContentType_2");
    assert_eq!(linked_texts(&p, texts), ["-12.34"; 2]);
    assert!(owners.iter().all(|&e| p.app.world.get::<UiInputField>(e).unwrap().content_type == InputContentType::DecimalNumber));
    p.undo();
    assert_eq!(linked_texts(&p, texts), ["甲-1\n乙2.3.4"; 2]);
    p.menu(content, "CanvasControlPick_Drop_FieldContentType_1");
    assert_eq!(linked_texts(&p, texts), ["-1234"; 2]);
    let start = p.history();
    p.command("CanvasControlPick_Drop_FieldLineType_99");
    p.command("CanvasControlPick_Drop_FieldContentType_99");
    assert_eq!(p.history(), start);
    p.click(content);
    p.state.select_entity(Some(owners[0]), &p.app);
    assert_eq!(p.state.open_menu, OpenMenu::None);
}

#[test]
fn mixed_input_event_kinds_guard_stale_parameters_and_keep_matching_bindings() {
    use me_scene::InputTextBinding as Binding;
    for (id, key) in [("List_InputOnValueChanged", "Changed"), ("List_InputOnSubmit", "Submit"), ("List_InputOnEndEdit", "EndEdit")] {
        let (mut p, owners, _) = inputs(200.0);
        let read = |p: &Probe| owners.map(|e| {
            let input = p.app.world.get::<UiInputField>(e).unwrap();
            match key { "Changed" => &input.on_value_changed, "Submit" => &input.on_submit, _ => &input.on_end_edit }.clone()
        });
        let initial = Binding::SyncText { target_name: "原对象".into(), prefix: "原前缀".into() };
        let mut first = p.app.world.get_mut::<UiInputField>(owners[0]).unwrap();
        *match key { "Changed" => &mut first.on_value_changed, "Submit" => &mut first.on_submit, _ => &mut first.on_end_edit } = initial.clone();
        let target = format!("Input_InputEvent{key}_Target");
        let prefix = format!("Input_InputEvent{key}_Prefix");
        let func = format!("Input_InputEvent{key}_Function");
        let action = |i| format!("CanvasControlPick_{id}_{i}");
        assert!(!visible(&p.tree(), &target));
        let start = p.history();
        for field in [&target, &prefix, &func] {
            p.command(field);
            assert!(p.state.numeric_field.is_none());
        }
        p.menu(id, &action(1));
        assert_eq!(read(&p)[0], initial);
        input(&mut p, &target, "标题");
        input(&mut p, &prefix, "内容 ");
        let sync = Binding::SyncText { target_name: "标题".into(), prefix: "内容 ".into() };
        assert_eq!(read(&p), [sync.clone(), sync.clone()]);
        p.click(&target);
        p.input.handle_ime_commit("stale", &mut p.state);
        p.state.locked_entities.insert(owners[1].to_bits());
        p.tap(KeyCode::Enter);
        p.command(&action(2));
        assert_eq!(read(&p), [sync.clone(), sync.clone()]);
        assert_eq!(p.history(), (start.0 + 3, 0));
        p.state.locked_entities.remove(&owners[1].to_bits());
        p.menu(id, &action(2));
        p.command(&target);
        p.command(&format!("Input_InputEvent{key}_Invalid"));
        assert!(p.state.numeric_field.is_none());
        input(&mut p, &func, "changeText");
        let script = Binding::ScriptCallback { fn_name: "changeText".into() };
        p.command(&action(3));
        assert_eq!(read(&p), [script.clone(), script.clone()]);
        p.menu(id, &action(0));
        assert_eq!(read(&p), [Binding::None, Binding::None]);
        assert_eq!(p.history(), (start.0 + 6, 0));
        p.undo();
        assert_eq!(read(&p), [script.clone(), script]);
        p.undo();
        p.undo();
        assert_eq!(read(&p), [sync.clone(), sync]);
        for _ in 0..3 { p.undo(); }
        assert_eq!(read(&p), [initial, Binding::None]);
    }
}

#[test]
fn shared_input_colors_and_read_only_keep_custom_child_text() {
    use crate::canvas_color::CanvasColor as Color;
    let (mut p, owners, texts) = inputs(320.0);
    for (e, child) in owners.into_iter().zip(texts) {
        p.app.world.get_mut::<UiText>(child).unwrap().text = "独立标签".into();
        p.state.locked_entities.insert(child.to_bits());
        let mut i = p.app.world.get_mut::<UiInputField>(e).unwrap();
        i.read_only = e == owners[0];
        i.focused_color = if i.read_only { [0.25, 0.0, 0.5, 1.0] } else { [0.75, 1.0, 0.0, 0.5] };
    }
    assert!(visible(&p.tree(), "Chk_InputReadOnly::mixed"));
    p.click("Chk_InputReadOnly");
    assert!(owners.iter().all(|&e| p.app.world.get::<UiInputField>(e).unwrap().read_only));
    let start = p.history();
    for target in [Color::InputNormal, Color::InputFocused, Color::InputDisabled] {
        let colors = |p: &Probe| owners.map(|e| target.get(&p.app.world, e));
        let initial = colors(&p);
        p.click(target.trigger());
        let at = p.press("Slider_ColorR");
        p.drag(at, 25.0);
        p.tap(KeyCode::Escape);
        p.release();
        assert_eq!(colors(&p), initial);
        if !visible(&p.tree(), "Slider_ColorR") { p.click(target.trigger()); }
        let at = p.press("Slider_ColorR");
        p.drag(at, 25.0);
        p.release();
        let edited = colors(&p);
        assert_eq!(edited[0][0], edited[1][0]);
        for i in 0..2 { assert_eq!(edited[i][1..], initial[i][1..]); }
        p.click("ColorSwatch_2");
        assert_eq!(colors(&p), [crate::color_picker::SWATCHES[2]; 2]);
        p.state.close_menus();
        assert_eq!(p.history(), (start.0 + 2, 0));
        p.undo();
        p.undo();
        assert_eq!(colors(&p), initial);
    }
    assert_eq!(linked_texts(&p, texts), ["独立标签"; 2]);
}
