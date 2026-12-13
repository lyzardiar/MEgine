use super::*;

#[test]
fn canvas_inspector_color_wheel_transactions() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let color = |p: &Probe| p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().color;
    let before = color(&p);
    let history = p.history();
    p.click("OpenColor_UiImage");
    let tree = p.tree();
    let wheel = rect(&tree, "ColorWheel");
    let [x, y] = center(wheel);
    p.click_point(&tree, [x, y - 0.44 * wheel.height], "ColorWheel");
    assert_eq!(color(&p), before);
    p.input.cursor_px = [x, y];
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
    p.input.handle_cursor_moved(x + 0.2 * wheel.width, y, Some(&tree), &mut p.state, &mut p.app);
    assert_eq!(p.history(), history);
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut p.state, &mut p.app, None);
    let [r,g,b,_] = color(&p);
    assert!(g > r && r > b && (g - 0.5).abs() < 0.01, "{r} {g} {b}");
    assert_eq!(p.history().0, history.0 + 1);
    p.click("ColorHex");
    p.key(KeyCode::Digit1, ModifiersState::empty(), Some("#11223380"));
    p.tap(KeyCode::Enter);
    let expected = [17.,34.,51.,128.].map(|v| v / 255.);
    assert_eq!(color(&p), expected);
    p.click("ColorValueG");
    p.key(KeyCode::Digit9, ModifiersState::empty(), Some("999"));
    p.tap(KeyCode::Enter);
    assert_eq!(color(&p), expected);
    p.tap(KeyCode::Escape);
    p.click("ColorHex");
    p.key(KeyCode::KeyA, ModifiersState::empty(), Some("AABBCC"));
    p.tap(KeyCode::Enter);
    assert_eq!(color(&p), [170.,187.,204.,128.].map(|v| v / 255.));
    let checkpoint = p.history();
    let tree = p.tree();
    p.input.cursor_px = center(rect(&tree, "Slider_ColorR"));
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
    assert!((color(&p)[0] - 0.5).abs() < 0.01);
    p.tap(KeyCode::Escape);
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut p.state, &mut p.app, None);
    assert_eq!(color(&p), [170.,187.,204.,128.].map(|v| v / 255.));
    assert_eq!(p.history(), checkpoint);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), expected);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), [r,g,b,1.0]);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), before);
}

#[test]
fn canvas_inspector_color_numeric_edit_uses_the_caret_and_commits_once() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let color = |p: &Probe| p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().color;
    let before = color(&p);
    let history = p.history();
    let draft = |p: &mut Probe, expected: &str| {
        assert!(matches!(&node(&p.tree(), "ColorValueR").kind,
            WidgetKind::TextInput { value, focused: true, .. } if value == expected));
    };
    p.click("OpenColor_UiImage");
    p.click("ColorValueR");
    p.key(KeyCode::Digit1, ModifiersState::empty(), Some("123"));
    p.tap(KeyCode::Home);
    p.tap(KeyCode::Delete);
    draft(&mut p, "23");
    let tree = p.tree();
    near(rect(&tree, "ColorValueR::caret").x, rect(&tree, "ColorValueR::editor").x);
    assert_eq!((color(&p), p.history()), (before, history));
    p.tap(KeyCode::Enter);
    let mut committed = before;
    committed[0] = 23.0 / 255.0;
    assert_eq!(color(&p), committed);
    assert_eq!(p.history().0, history.0 + 1);

    p.click("ColorValueR");
    p.key(KeyCode::Digit1, ModifiersState::empty(), Some("123"));
    p.tap(KeyCode::Home);
    p.key(KeyCode::ArrowRight, ModifiersState::SHIFT, None);
    let tree = p.tree();
    let selection = rect(&tree, "ColorValueR::selection");
    let editor = rect(&tree, "ColorValueR::editor");
    near(selection.x, editor.x);
    assert!(selection.width > 0.0);
    near(selection.x + selection.width, rect(&tree, "ColorValueR::caret").x);
    p.key(KeyCode::Digit2, ModifiersState::empty(), Some("2"));
    draft(&mut p, "223");
    let tree = p.tree();
    let caret = rect(&tree, "ColorValueR::caret");
    p.tap(KeyCode::End);
    let tree = p.tree();
    p.click_point(&tree, [caret.x, center(caret)[1]], "ColorValueR");
    p.tap(KeyCode::Backspace);
    draft(&mut p, "23");
    p.tap(KeyCode::End);
    p.tap(KeyCode::Backspace);
    draft(&mut p, "2");
    p.tap(KeyCode::Escape);
    assert_eq!(color(&p), committed);
    assert_eq!(p.history().0, history.0 + 1);

    p.click("ColorValueR");
    p.key(KeyCode::Digit1, ModifiersState::empty(), Some("123"));
    let tree = p.tree();
    p.click_point(&tree, [10.0, 72.0], "");
    assert!(p.state.open_menu == crate::state::OpenMenu::None);
    assert_eq!(color(&p)[0], 123.0 / 255.0);
    assert_eq!(p.history().0, history.0 + 2);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), committed);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), before);
}

#[test]
fn color_discard_closes_invalid_fields_without_reverting_the_last_commit() {
    let mut p = Probe::new(200.0, "TopRight_BadgeIcon", Some(CANVAS));
    let color = |p: &Probe| p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().color;
    let before = color(&p);
    let history = p.history();
    p.click("OpenColor_UiImage");
    p.click("ColorHex");
    p.replace_number("12345678");
    p.tap(KeyCode::Enter);
    let saved = color(&p);
    assert_eq!(saved, [18., 52., 86., 120.].map(|v| v / 255.0));
    assert_eq!(p.history().0, history.0 + 1);
    for (field, bad) in [("ColorHex", "ZZ"), ("ColorValueR", "999")] {
        p.click(field);
        p.replace_number(bad);
        p.tap(KeyCode::Enter);
        p.click("ColorClose");
        let tree = p.tree();
        let discard = rect(&tree, "ColorDiscardClose");
        let close = rect(&tree, "ColorClose");
        assert!(discard.x + discard.width <= close.x);
        p.click("ColorDiscardClose");
        assert!(crate::workspace::find_rect(&p.tree(), "ColorPickerPopover").is_none());
        assert_eq!(color(&p), saved);
        assert_eq!(p.history().0, history.0 + 1);
        p.click("OpenColor_UiImage");
        assert!(crate::workspace::find_rect(&p.tree(), "ColorDiscardClose").is_none());
    }
    #[cfg(windows)]
    p.click("ColorSample");
    p.click("ColorClose");
    assert!(crate::workspace::find_rect(&p.tree(), "ColorPickerPopover").is_none());
    assert_eq!(p.history().0, history.0 + 1);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p), before);
}

#[test]
fn canvas_inspector_color_wheel_modes_retain_invalid_input_and_undo() {
    let mut p = Probe::new(200.0, "TopRight_BadgeIcon", Some(CANVAS));
    let color = |p: &Probe| p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().color;
    let edit = |p: &mut Probe, field: &str, text: &str| {
        p.click(field);
        p.replace_number(text);
        p.tap(KeyCode::Enter);
    };
    p.click("OpenColor_UiImage");
    edit(&mut p, "ColorHex", "00000080");
    p.click("ColorModeFloat");
    edit(&mut p, "ColorValueR", "0.125");
    let rgba = [0.125, 0.0, 0.0, 128.0 / 255.0];
    assert_eq!(color(&p), rgba);

    let checkpoint = p.history();
    for (id, invalid, error) in [
        ("ColorValueR", "-0.1", "0 to 1"),
        ("ColorValueG", "1.01", "0 to 1"),
        ("ColorValueB", "NaN", "0 to 1"),
        ("ColorValueA", "inf", "0 to 1"),
        ("ColorHex", "F0ZXAAT", "6 or 8"),
    ] {
        edit(&mut p, id, invalid);
        p.tap(KeyCode::Tab);
        p.click("ColorClose");
        let tree = p.tree();
        p.click_point(&tree, [10.0, 72.0], "");
        let tree = p.tree();
        let input = node(&tree, id);
        assert!(matches!(&input.kind, WidgetKind::TextInput { value, focused: true, .. } if value == invalid));
        assert_eq!(input.style.border_color, pk::ERR);
        assert!(matches!(&node(&tree, "ColorPicker::notice").kind, WidgetKind::Label { text, .. } if text.contains(error)));
        assert_eq!((color(&p), p.history()), (rgba, checkpoint));
        p.tap(KeyCode::Escape);
    }
    edit(&mut p, "ColorHex", "000000");
    p.click("ColorModeHsv");
    let before_hsv = p.history();
    edit(&mut p, "ColorValueR", "120");
    edit(&mut p, "ColorValueG", "100");
    assert_eq!(p.history(), before_hsv, "editing the stored hue and saturation of black keeps its RGBA unchanged");
    edit(&mut p, "ColorValueB", "75");
    let green = [0.0, 0.75, 0.0, rgba[3]];
    assert_eq!(color(&p), green);
    edit(&mut p, "ColorValueA", "25");
    assert_eq!(color(&p), [0.0, 0.75, 0.0, 0.25]);
    assert_eq!(p.history().0, before_hsv.0 + 2);
    p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None);
    assert_eq!(color(&p), green);
    p.key(KeyCode::KeyY, ModifiersState::CONTROL, None);
    assert_eq!(color(&p), [0.0, 0.75, 0.0, 0.25]);
}

#[test]
fn canvas_inspector_color_swatches_apply_and_multi_delete() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let color = |p: &Probe| p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().color;
    p.click("OpenColor_UiImage");
    for hex in ["33669940", "BB884480"] {
        p.click("ColorHex");
        p.replace_number(hex);
        p.tap(KeyCode::Enter);
        let previous = p.history();
        p.click("ColorSwatchAdd");
        assert_eq!(p.history(), previous);
    }
    p.click("ColorClose");
    p.click("OpenColor_UiImage");
    assert!(crate::workspace::find_rect(&p.tree(), "ColorUserSwatch_1").is_some());
    let before_recall = p.history();
    p.click("ColorUserSwatch_0");
    let recalled = [51., 102., 153., 64.].map(|value| value / 255.);
    assert_eq!(color(&p), recalled);
    assert_eq!(p.history().0, before_recall.0 + 1);
    p.input.modifiers = ModifiersState::CONTROL;
    p.click("ColorUserSwatch_1");
    p.input.modifiers = ModifiersState::empty();
    p.click("ColorSwatchRemove");
    let tree = p.tree();
    assert!(crate::workspace::find_rect(&tree, "ColorUserSwatch_0").is_none());
    assert!(crate::workspace::find_rect(&tree, "ColorUserSwatch_1").is_none());
    assert_eq!(color(&p), recalled);
    assert_eq!(p.history().0, before_recall.0 + 1);
}

#[test]
fn canvas_inspector_color_numeric_controls_fit_short_window() {
    let mut p = Probe::new(200.0, "TopRight_BadgeIcon", Some(CANVAS));
    p.click("OpenColor_UiImage");
    p.size[1] = 310.0;
    let tree = p.tree();
    let pop = rect(&tree, "ColorPickerPopover");
    assert!(pop.y >= 0.0 && bottom(pop) <= p.size[1]);
    assert!(crate::workspace::find_rect(&tree, "ColorWheel").is_none());
    for id in ["ColorModeByte", "ColorModeFloat", "ColorModeHsv", "ColorHex", "Slider_ColorA", "ColorSwatchAdd"] {
        let target = rect(&tree, id);
        let [x, y] = center(target);
        assert_eq!(hover_name(&tree, x, y), id);
        assert!(target.x >= pop.x && target.x + target.width <= pop.x + pop.width);
        assert!(target.y >= pop.y && bottom(target) <= bottom(pop));
    }
}

#[test]
fn canvas_color_owner_rejects_old_image_drag_and_tree_after_selection() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let a = p.entity;
    let image = p.app.world.get::<me_scene::UiImage>(a).unwrap().clone();
    let b = p.app.world.spawn((me_scene::SceneName("Other Image".into()), LocalTransform::default(), image.clone())).id();
    let color = |p: &Probe, entity| p.app.world.get::<me_scene::UiImage>(entity).unwrap().color;
    let history = p.history();

    p.click("OpenColor_UiImage");
    let stale = p.tree();
    let [x, y] = center(rect(&stale, "Slider_ColorA"));
    p.input.cursor_px = [x, y];
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &stale, &mut p.state, &mut p.app, None);
    p.input.handle_cursor_moved(x + 11.0, y, Some(&stale), &mut p.state, &mut p.app);
    assert_ne!(color(&p, a), image.color);

    p.state.select_entity(Some(b), &p.app);
    p.input.handle_cursor_moved(x + 20.0, y, Some(&stale), &mut p.state, &mut p.app);
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &stale, &mut p.state, &mut p.app, None);
    assert_eq!(color(&p, a), image.color);
    assert_eq!(color(&p, b), image.color);
    assert_eq!(p.history(), history);
    assert!(!p.state.scene_dirty);

    assert!(crate::inspector_actions::handle_inspector_command("OpenColor_UiImage", &mut p.state, &mut p.app, None));
    p.click_point(&stale, center(rect(&stale, "ColorSwatch_3")), "ColorSwatch_3");
    assert_eq!(color(&p, b), image.color);
    assert_eq!(p.history(), history);

    let fresh = p.tree();
    p.click_point(&fresh, center(rect(&fresh, "ColorSwatch_3")), "ColorSwatch_3");
    assert_eq!(color(&p, a), image.color);
    assert_eq!(color(&p, b), crate::color_picker::SWATCHES[3]);
    assert_eq!(p.history().0, history.0 + 1);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(color(&p, b), image.color);
}

#[test]
fn canvas_color_owner_pins_input_to_locked_inspector_and_rolls_back_on_unlock() {
    use crate::canvas_color::CanvasColor::InputCaret;
    use crate::inspector_actions::handle_inspector_command;
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let a = p.entity;
    p.app.world.entity_mut(a).insert(me_scene::UiInputField::default());
    let b = p.app.world.spawn((LocalTransform::default(), me_scene::UiInputField::default())).id();
    let before = InputCaret.get(&p.app.world, a);
    let applied = [0.44, 0.25, 0.65, 1.0];
    let history = p.history();

    assert!(handle_inspector_command("InspLockBtn", &mut p.state, &mut p.app, None));
    assert!(handle_inspector_command(InputCaret.trigger(), &mut p.state, &mut p.app, None));
    p.state.select_entity(Some(b), &p.app);
    crate::color_picker::apply_color(&mut p.app, &mut p.state, applied);
    assert_eq!(InputCaret.get(&p.app.world, a), applied);
    assert_eq!(InputCaret.get(&p.app.world, b), before);
    assert_eq!(p.history().0, history.0 + 1);

    crate::color_picker::begin_input_color_drag(&p.app, &mut p.state);
    crate::color_picker::apply_color(&mut p.app, &mut p.state, [0.2, 0.3, 0.4, 1.0]);
    assert!(handle_inspector_command("InspLockBtn", &mut p.state, &mut p.app, None));
    assert!(handle_inspector_command("ColorSwatch_0", &mut p.state, &mut p.app, None));
    assert_eq!(InputCaret.get(&p.app.world, a), applied);
    assert_eq!(InputCaret.get(&p.app.world, b), before);
    assert_eq!(p.history().0, history.0 + 1);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(InputCaret.get(&p.app.world, a), before);
    assert_eq!(p.app.world.get::<me_scene::UiInputField>(a).unwrap().edit_style, None);
}

#[test]
fn canvas_color_owner_does_not_write_through_deleted_or_replaced_text_host() {
    use crate::canvas_color::CanvasColor::Text;
    use crate::inspector_actions::handle_inspector_command;
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let a = p.entity;
    p.app.world.entity_mut(a).insert(me_scene::UiText::default());
    let b = p.app.world.spawn((LocalTransform::default(), me_scene::UiText::default())).id();
    let before = Text.get(&p.app.world, b);
    assert!(handle_inspector_command(Text.trigger(), &mut p.state, &mut p.app, None));
    crate::color_picker::begin_input_color_drag(&p.app, &mut p.state);
    crate::color_picker::apply_color(&mut p.app, &mut p.state, [0.2, 0.3, 0.4, 1.0]);
    assert_ne!(Text.get(&p.app.world, a), before);
    assert!(p.app.world.despawn(a));
    p.state.selected = Some(b);
    assert!(crate::color_picker::finish_input_color_drag(&mut p.app, &mut p.state, true));
    assert_eq!(Text.get(&p.app.world, b), before);
    assert_eq!(p.history(), (0, 0));

    assert!(handle_inspector_command(Text.trigger(), &mut p.state, &mut p.app, None));
    crate::color_picker::begin_input_color_drag(&p.app, &mut p.state);
    crate::color_picker::apply_color(&mut p.app, &mut p.state, [0.3, 0.4, 0.5, 1.0]);
    let scene = p.state.project_root.join(CANVAS);
    p.state.open_scene_document(&scene, &mut p.app).unwrap();
    p.state.select_by_name(&mut p.app, "TopRight_BadgeIcon");
    assert!(handle_inspector_command("ColorSwatch_4", &mut p.state, &mut p.app, None));
    assert!(p.state.canvas_color_owner.is_none());
    assert_eq!(p.history(), (0, 0));
    assert!(!p.state.scene_dirty);
}
