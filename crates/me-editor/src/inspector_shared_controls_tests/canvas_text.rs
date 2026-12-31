use super::*;

#[path = "text_gradient.rs"]
mod gradient;

#[test]
fn canvas_inspector_geometry_and_text() {
    for width in [200.0, 368.0, 424.0] {
        let mut p = Probe::new(width, "Header_TitleText", Some(CANVAS));
        let tree = p.tree();
        let x = rect(&tree, "CanvasEdit_RectLeft");
        let y = rect(&tree, "CanvasEdit_RectTop");
        near(x.y, y.y);
        near(x.x, rect(&tree, "CanvasEdit_RectRight").x);
        near(y.x, rect(&tree, "CanvasEdit_RectBottom").x);
        assert!(x.width >= 60.0 && x.x + x.width <= y.x);
        assert!(rect(&tree, "CanvasEdit_UiText").width >= width - 32.0);
        assert!(crate::workspace::find_rect(&tree, "VirtualCamera2D_Section").is_none());
        assert!(crate::workspace::find_rect(&tree, "CanvasEdit_AnchorMinX").is_none());
        p.click("Fold_RectAnchors");
        let tree = p.tree();
        for name in ["AnchorMinX", "AnchorMinY", "AnchorMaxX", "AnchorMaxY", "PivotX", "PivotY"] {
            assert!(rect(&tree, &format!("CanvasEdit_{name}")).width >= 64.0);
        }
        p.click("Fold_RectAnchors");
        let before = p.app.world.get::<me_scene::UiText>(p.entity).unwrap().clone();
        p.click("CanvasPick_UiAlignHPickBtn_2");
        p.click("CanvasPick_UiAlignVPickBtn_2");
        p.click("UiTextRichToggle");
        let text = p.app.world.get::<me_scene::UiText>(p.entity).unwrap();
        assert_eq!(text.h_align, me_scene::UiTextAlignH::Right);
        assert_eq!(text.v_align, me_scene::UiTextAlignV::Bottom);
        assert_ne!(text.rich_text, before.rich_text);
    }
}

#[test]
fn ui_text_whole_style_routes_source_draft_keyboard_spacing_and_undo() {
    use me_scene::UiText;
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    let bits = p.entity.to_bits();
    let bold = format!("UiWholeTextBold_{bits}");
    let italic = format!("UiWholeTextItalic_{bits}");
    let spacing = format!("CanvasEdit_UiCharSpacing_{bits}");
    let literal = "价格 <b> ≠ & \\ </link>";
    p.app.world.get_mut::<UiText>(p.entity).unwrap().rich_text = false;
    p.click("CanvasEdit_UiText");
    p.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(literal));
    p.click(&bold);
    let mut normal = p.app.world.get::<UiText>(p.entity).unwrap().clone();
    normal.text = literal.into();
    normal.rich_text = false;
    let source = me_ui::escape_rich_text(literal);
    let text = p.app.world.get::<UiText>(p.entity).unwrap();
    assert_eq!(text.text, format!("<b>{source}</b>"));
    let parsed = me_ui::parse_rich_text(&text.text);
    assert_eq!(parsed.text(), literal);
    assert!(text.rich_text && parsed.styles().iter().all(|run| run.style.bold));
    p.click(&italic);
    p.click(&spacing);
    p.replace_number("1.5");
    p.tap(KeyCode::Enter);
    let text = p.app.world.get::<UiText>(p.entity).unwrap();
    let parsed = me_ui::parse_rich_text(&text.text);
    assert!(parsed.diagnostics().is_empty() && !parsed.styles().is_empty());
    assert!(parsed.styles().iter().all(|r| r.style.bold && r.style.italic && r.style.spacing_px == Some(1.5)));
    p.click(&bold);
    let styled = &p.app.world.get::<UiText>(p.entity).unwrap().text;
    assert_eq!(styled, &format!("<cspace=1.5px><i>{source}</i></cspace>"));
    let depth = p.history().0;
    p.click(&spacing);
    p.replace_number("NaN");
    p.tap(KeyCode::Enter);
    assert_eq!(p.history().0, depth);
    for _ in 0..4 { p.state.undo(&mut p.app).unwrap(); }
    assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&normal));
}

#[test]
fn rich_decoration_inspector_preserves_wrappers_component_lines_and_history() {
    use me_scene::UiText;
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    let bits = p.entity.to_bits();
    let bold = format!("UiWholeTextBold_{bits}");
    let italic = format!("UiWholeTextItalic_{bits}");
    let spacing = format!("CanvasEdit_UiCharSpacing_{bits}");
    let underline = format!("UiWholeTextUnderline_{bits}");
    let strike = format!("UiWholeTextStrikethrough_{bits}");
    let original = UiText { text: "Original".into(), rich_text: true, ..Default::default() };
    p.app.world.entity_mut(p.entity).insert(original.clone());
    let history = p.history().0;
    let content = r#"价格 <link="go">乙</link>"#;
    let source = format!("<U><s><b><i><cspace=2px>{content}</cspace></i></b></s></U>");

    p.click("CanvasEdit_UiText");
    p.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(&source));
    p.tap(KeyCode::Enter);
    let tree = p.tree();
    assert_eq!(node(&tree, &bold).accessible_label.as_deref(), Some("Whole text Bold: on"));
    assert_eq!(node(&tree, &italic).accessible_label.as_deref(), Some("Whole text Italic: on"));
    let viewport = rect(&tree, "InspectorBody");
    let hint = rect(&tree, "UiRichDecorationTags");
    assert!(hint.width > 0.0 && hint.x >= viewport.x && hint.x + hint.width <= viewport.x + viewport.width);
    assert!(p.app.world.get::<UiText>(p.entity).is_some_and(|text| text.text == source && !text.underline && !text.strikethrough));

    p.click(&bold);
    p.click(&italic);
    p.click(&spacing);
    p.replace_number("4.5");
    p.tap(KeyCode::Enter);
    let styled = p.app.world.get::<UiText>(p.entity).unwrap().clone();
    assert_eq!(styled.text, format!("<cspace=4.5px><U><s>{content}</s></U></cspace>"));
    let parsed = me_ui::parse_rich_text(&styled.text);
    assert!(parsed.diagnostics().is_empty());
    assert_eq!(parsed.text(), "价格 乙");
    assert_eq!(parsed.links(), me_ui::parse_rich_text(&source).links());
    assert!(!parsed.styles().is_empty());
    assert!(parsed.styles().iter().all(|run| run.style.underline && run.style.strikethrough && !run.style.bold && !run.style.italic && run.style.spacing_px == Some(4.5)));

    p.click(&underline);
    p.click(&strike);
    let decorated = UiText { underline: true, strikethrough: true, ..styled };
    assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&decorated));
    assert_eq!(p.history().0, history + 6);
    for _ in 0..6 { p.state.undo(&mut p.app).unwrap(); }
    assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&original));
    for _ in 0..6 { p.state.redo(&mut p.app).unwrap(); }
    assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&decorated));
}

#[test]
fn text_lines_inspector_toggles_are_independent_without_rewriting_source() {
    use me_scene::UiText;
    for width in [200.0, 368.0] {
        let mut p = Probe::new(width, "Header_TitleText", Some(CANVAS));
        let underline = format!("UiWholeTextUnderline_{}", p.entity.to_bits());
        let strike = format!("UiWholeTextStrikethrough_{}", p.entity.to_bits());
        let value = if width == 200.0 { "" } else { "plain <b> & <link=go>text</link>" };
        let original = UiText { text: value.into(), ..Default::default() };
        p.app.world.entity_mut(p.entity).insert(original.clone());
        let tree = p.tree();
        for id in [&underline, &strike] {
            let rule = node(&tree, &format!("{id}::rule"));
            assert_eq!(rule.computed_rect.height, 1.0);
            assert_eq!(rule.style.corner_radius, 0.0);
            assert!(rule.style.hit_test_transparent);
        }
        let before = p.history().0;
        p.click(&underline);
        p.click(&strike);
        let both = UiText { underline: true, strikethrough: true, ..original.clone() };
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&both));
        assert!(p.state.scene_dirty);
        assert_eq!(p.history().0, before + 2);
        p.state.undo(&mut p.app).unwrap();
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&UiText { underline: true, ..original.clone() }));
        p.state.undo(&mut p.app).unwrap();
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&original));
        p.state.redo(&mut p.app).unwrap();
        p.state.redo(&mut p.app).unwrap();
        p.state.locked_entities.insert(p.entity.to_bits());
        assert!(crate::inspector_2d_actions::handle_command(&underline, &mut p.state, &mut p.app));
        let other = p.app.world.spawn(UiText::default()).id();
        p.state.select_entity(Some(other), &p.app);
        assert!(crate::inspector_2d_actions::handle_command(&strike, &mut p.state, &mut p.app));
        assert_eq!(p.app.world.get::<UiText>(other), Some(&UiText::default()));
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&both));
    }
}

#[test]
fn ui_text_styles_refuse_driven_locked_or_retargeted_sources() {
    use me_scene::{ButtonClickBinding, LocalizedTextBinding, UiButton, UiInputField, UiText};
    let mut p = Probe::new(368.0, "Header_TitleText", Some(CANVAS));
    let name = format!("UiWholeTextBold_{}", p.entity.to_bits());
    let spacing = format!("CanvasEdit_UiCharSpacing_{}", p.entity.to_bits());
    let original = p.app.world.get::<UiText>(p.entity).unwrap().clone();
    let check = |p: &mut Probe| {
        assert!(crate::workspace::find_rect(&p.tree(), &name).is_none());
        assert!(crate::inspector_2d_actions::handle_command(&name, &mut p.state, &mut p.app));
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&original));
    };
    p.state.locked_entities.insert(p.entity.to_bits());
    check(&mut p);
    p.state.locked_entities.remove(&p.entity.to_bits());
    p.app.world.entity_mut(p.entity).insert(LocalizedTextBinding { enabled: true, ..Default::default() });
    check(&mut p);
    p.app.world.entity_mut(p.entity).remove::<LocalizedTextBinding>();
    let control = p.app.world.spawn(UiButton { on_click: ButtonClickBinding::SetText {
        target_name: "Header_TitleText".into(), template: "frame {n}".into(),
    }, ..Default::default() }).id();
    check(&mut p);
    p.app.world.entity_mut(control).remove::<UiButton>();
    let input = UiInputField { on_value_changed: me_scene::InputTextBinding::SyncText { target_name: "Header_TitleText".into(), prefix: String::new() }, ..Default::default() };
    p.app.world.entity_mut(control).insert(input);
    check(&mut p);
    p.app.world.entity_mut(control).remove::<UiInputField>();
    p.click(&spacing);
    p.replace_number("12");
    let other = p.app.world.spawn(UiText::default()).id();
    p.state.select_entity(Some(other), &p.app);
    crate::inspector_2d_actions::commit_field(&mut p.state, &mut p.app);
    assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&original));
    assert_eq!(p.app.world.get::<UiText>(other), Some(&UiText::default()));
    assert_eq!(p.history().0, 0);
}

#[test]
fn canvas_text_auto_size_toggle_bounds_and_undo_use_the_real_inspector() {
    use me_scene::UiText;
    for width in [200.0, 368.0] {
        let mut p = Probe::new(width, "Header_TitleText", Some(CANVAS));
        let original = p.app.world.get::<UiText>(p.entity).unwrap().clone();
        let before = p.history().0;
        p.click("UiTextAutoSizeToggle");
        assert!(crate::workspace::find_rect(&p.tree(), "CanvasEdit_UiFontSize").is_none());
        for (field, draft) in [("UiAutoSizeMin", "9.5"), ("UiAutoSizeMax", "48"), ("UiAutoSizeMin", "50")] {
            p.click(&format!("CanvasEdit_{field}"));
            p.replace_number(draft);
            p.tap(KeyCode::Enter);
        }
        let edited = p.app.world.get::<UiText>(p.entity).unwrap().clone();
        assert!(edited.auto_size.enabled && p.state.scene_dirty);
        assert_eq!(edited.auto_size.bounds(), [9.5, 48.0]);
        assert_eq!(edited.font_size, original.font_size);
        assert_eq!(p.history().0, before + 3);
        for _ in 0..3 { p.state.undo(&mut p.app).unwrap(); }
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&original));
        for _ in 0..3 { p.state.redo(&mut p.app).unwrap(); }
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&edited));
        p.click("UiTextAutoSizeToggle");
        assert!(crate::workspace::find_rect(&p.tree(), "CanvasEdit_UiFontSize").is_some());
        p.click("UiTextAutoSizeToggle");
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&edited));
    }
}
