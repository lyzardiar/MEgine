use super::*;
use me_render::SpriteRenderer;
use me_scene::{RectTransform as Rect, UiButton, UiCanvas, UiImage, UiImageLinearGradient, UiText, UiTextOverflow};

fn get(p: &Probe, e: Entity) -> Rect { *p.app.world.get::<Rect>(e).unwrap() }

#[test]
fn mixed_axes_use_delta_and_preserve_pinned_selection_undo_and_document() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b, c) = (p.entity, p.object("Other"), p.object("Pinned out"));
        let first = Rect { anchored_position: [-8.0, 11.0], rotation_degrees: 30.0, ..Default::default() };
        let last = Rect { anchor_min: [0.0, 0.5], anchor_max: [1.0, 0.5], pivot: [0.25, 0.5], size_delta: [-20.0, 100.0], rotation_degrees: -10.0, ..Default::default() };
        for (e, rect) in [(a, first), (b, last), (c, Rect::default())] { p.app.world.entity_mut(e).insert(rect); }
        select(&mut p, &[a, b]);
        let tree = p.tree();
        for id in ["RectPosX", "RectDeltaX", "AnchorMinX", "PivotX", "RectRotZ"] { assert_eq!(text(&tree, &format!("CanvasEdit_{id}::value")), "—"); }
        assert!(visible(&tree, "RectAnchorPresetBtn::mixed"));
        assert!(!visible(&tree, "CanvasEdit_RectLeft"));
        assert!(!visible(&tree, "CanvasEdit_RectWidth"));
        p.click("CanvasEdit_RectRotZ");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (0, 0));
        p.click("InspLockBtn");
        select(&mut p, &[c]);
        enter(&mut p, "CanvasEdit_RectDeltaX", "65.5");
        enter(&mut p, "CanvasEdit_RectPosX", "-31.25");
        enter(&mut p, "CanvasEdit_PivotY", "0.875");
        p.click("RectRotStep90Btn");
        assert_eq!(p.history(), (4, 0));
        let changed = |r: Rect| Rect { anchored_position: [-31.25, r.anchored_position[1]], size_delta: [65.5, 100.0], pivot: [r.pivot[0], 0.875], rotation_degrees: r.rotation_degrees + 90.0, ..r };
        assert_eq!(get(&p, a), changed(first));
        assert_eq!(get(&p, b), changed(last));
        assert_eq!(get(&p, c), Rect::default());
        for _ in 0..4 { p.undo(); }
        assert_eq!([get(&p, a), get(&p, b)], [first, last]);
        for _ in 0..4 { p.redo(); }
        p.click("InspLockBtn");
        p.save_reload("Other");
        assert_eq!(get(&p, p.entity), changed(last));
        p.state.select_by_name(&mut p.app, "Edit Target");
        assert_eq!(get(&p, p.state.selected.unwrap()), changed(first));
    }
}

#[test]
fn each_stretched_rect_keeps_its_opposite_inset_and_shift_alt_apply_once() {
    let mut p = Probe::empty(200.0);
    let (a, b) = (p.entity, p.object("Other"));
    let base = Rect { anchor_min: [0.0; 2], anchor_max: [1.0; 2], size_delta: [-40.0, -80.0], ..Default::default() };
    let other = Rect { anchored_position: [13.0, -5.0], pivot: [0.25, 0.75], ..base };
    for (e, r, w) in [(a, base, 32.0), (b, other, 240.0)] {
        let parent = p.object("Container");
        p.app.world.entity_mut(parent).insert((UiCanvas { render_mode: me_scene::CanvasRenderMode::WorldSpace, ..Default::default() }, Rect { size_delta: [w, 200.0], ..Default::default() }));
        p.app.world.entity_mut(e).insert((r, me_ecs::ParentEntity(parent)));
    }
    select(&mut p, &[a, b]);
    assert!(visible(&p.tree(), "RectClampedWidth"));
    enter(&mut p, "CanvasEdit_RectLeft", "-12");
    assert!(!visible(&p.tree(), "RectClampedWidth"));
    enter(&mut p, "CanvasEdit_RectTop", "8");
    for (e, initial) in [(a, base), (b, other)] {
        let r = get(&p, e);
        let low = |r: Rect, i: usize| r.anchored_position[i] - r.pivot[i] * r.size_delta[i];
        let high = |r: Rect, i: usize| -r.anchored_position[i] - (1.0 - r.pivot[i]) * r.size_delta[i];
        assert_eq!([low(r, 0), high(r, 1)], [-12.0, 8.0]);
        assert_eq!([high(r, 0), low(r, 1)], [high(initial, 0), low(initial, 1)]);
    }
    p.click("RectAnchorPresetBtn");
    p.input.modifiers = ModifiersState::SHIFT | ModifiersState::ALT;
    p.click("CanvasPick_RectAnchorPresetBtn_8");
    p.input.modifiers = ModifiersState::empty();
    for e in [a, b] { assert_eq!(get(&p, e), Rect { size_delta: [0.0; 2], ..base }); }
    assert_eq!(p.history(), (3, 0));
    for _ in 0..3 { p.undo(); }
    assert_eq!([get(&p, a), get(&p, b)], [base, other]);
}

#[test]
fn driven_and_locked_members_never_partially_mutate_on_direct_or_deferred_input() {
    let mut p = Probe::empty(320.0);
    let (a, b, parent) = (p.entity, p.object("Other"), p.object("Driver"));
    p.app.world.entity_mut(a).insert(Rect::default());
    p.app.world.entity_mut(b).insert(Rect::default());
    select(&mut p, &[a, b]);
    p.click("CanvasEdit_RectWidth");
    p.replace_number("300");
    p.state.locked_entities.insert(a.to_bits());
    p.tap(KeyCode::Enter);
    p.command("RectRotStep90Btn");
    p.command("CanvasPick_RectAnchorPresetBtn_8");
    assert_eq!(p.history(), (0, 0));
    p.state.locked_entities.clear();
    p.app.world.entity_mut(parent).insert(me_scene::UiLayoutGroup::default());
    p.app.world.entity_mut(a).insert(me_ecs::ParentEntity(parent));
    let tree = p.tree();
    for id in ["RectAnchorPresetBtn", "CanvasEdit_RectPosX", "CanvasEdit_AnchorMinY"] { assert!(matches!(node(&tree, id).kind, WidgetKind::Panel)); }
    p.command("CanvasEdit_RectPosX");
    assert_ne!(p.state.focused_input, crate::state::FocusedInput::InspectorCanvas);
    p.command("CanvasPick_RectAnchorPresetBtn_8");
    assert_eq!([get(&p, a), get(&p, b)], [Rect::default(); 2]);
    p.app.world.entity_mut(a).remove::<me_ecs::ParentEntity>().insert(me_scene::ContentSizeFitter { horizontal_fit: me_scene::ContentFitMode::PreferredSize, ..Default::default() });
    assert!(matches!(node(&p.tree(), "CanvasEdit_RectWidth").kind, WidgetKind::Panel));
    enter(&mut p, "CanvasEdit_RectHeight", "NaN");
    assert_eq!(p.state.focused_input, crate::state::FocusedInput::InspectorCanvas);
    p.tap(KeyCode::Escape);
    assert_eq!(p.history(), (0, 0));
    enter(&mut p, "CanvasEdit_RectHeight", "81.5");
    for e in [a, b] { assert_eq!(get(&p, e).size_delta, [100.0, 81.5]); }
    p.click("CanvasEdit_RectHeight");
    p.replace_number("900");
    select(&mut p, &[b]);
    p.tap(KeyCode::Enter);
    assert_eq!(get(&p, b).size_delta, [100.0, 81.5]);
    p.app.world.entity_mut(a).insert(UiCanvas::default());
    select(&mut p, &[a, b]);
    assert!(visible(&p.tree(), "RectDriven"));
    p.command("RectRotStep90Btn");
    assert_eq!(p.history(), (1, 0));
}

#[test]
fn animation_preview_protects_positions_and_keeps_independent_axes_editable() {
    use me_anim::anim2d::{AnimationClip2D, ClipRef};
    let mut p = Probe::empty(200.0);
    let (a, b) = (p.entity, p.object("Free"));
    for e in [a, b] { p.app.world.entity_mut(e).insert(Rect::default()); }
    select(&mut p, &[a, b]);
    let reference = ClipRef { guid: me_base::AssetGuid::from_hash(b"multi rect"), path: "Rect.anim2d.ron".into() };
    p.state.anim2d.documents.insert(reference.guid, crate::timeline_2d_actions::History::new(AnimationClip2D::default(), String::new()));
    p.state.anim2d.owner = Some(a);
    p.state.anim2d.active = Some(reference);
    p.state.anim2d.auto_key = true;
    p.state.anim2d.seek(0);
    assert!(matches!(node(&p.tree(), "CanvasEdit_RectPosX").kind, WidgetKind::Panel));
    assert!(!p.state.canvas_tab_order.borrow().1.iter().any(|(name, _)| name == "RectPosX"));
    p.command("CanvasPick_RectAnchorPresetBtn_8");
    assert_eq!(p.history(), (0, 0));
    enter(&mut p, "CanvasEdit_RectWidth", "128");
    for e in [a, b] { assert_eq!(get(&p, e), Rect { size_delta: [128.0, 100.0], ..Default::default() }); }
    assert_eq!(p.history(), (1, 0));
}

#[test]
fn add_button_fills_missing_dependencies_and_undo_removes_only_its_additions() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b, c) = (p.entity, p.object("Last"), p.object("Unpinned"));
        let image = UiImage { corner_radius: 18.0, ..Default::default() };
        let button = UiButton { interactable: false, ..Default::default() };
        p.app.world.entity_mut(b).insert((image.clone(), button.clone()));
        select(&mut p, &[a, b]);
        p.click("InspLockBtn");
        select(&mut p, &[c]);
        assert_eq!(p.search("button").as_deref(), Some("Add2D_Button"));
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        assert!(visible(&p.tree(), "CompMenu_UiButton"));
        assert_eq!(p.app.world.get::<UiButton>(a), Some(&UiButton::default()));
        assert_eq!(p.app.world.get::<UiButton>(b), Some(&button));
        assert_eq!(p.app.world.get::<UiImage>(b), Some(&image));
        assert!(p.app.world.get::<Rect>(c).is_none());
        p.undo();
        assert!(p.app.world.get::<Rect>(a).is_none() && p.app.world.get::<UiImage>(a).is_none() && p.app.world.get::<UiButton>(a).is_none());
        assert_eq!(p.app.world.get::<UiImage>(b), Some(&image));
        p.redo();
        p.menu("CompMenu_UiButton", "CompCtx_Remove");
        assert!([a, b].iter().all(|&e| p.app.world.get::<UiButton>(e).is_none() && p.app.world.get::<UiImage>(e).is_some()));
        p.undo();
        assert_eq!(p.app.world.get::<UiButton>(b), Some(&button));
        p.state.open_menu = OpenMenu::Component;
        p.command("Add2D_Sprite");
        assert!(p.app.world.get::<SpriteRenderer>(c).is_some());
        assert!([a, b].iter().all(|&e| p.app.world.get::<SpriteRenderer>(e).is_none()));
    }
}

#[test]
fn image_gradient_and_whole_component_share_the_menu_without_losing_each_other() {
    let mut p = Probe::empty(320.0);
    let (a, b, c) = (p.entity, p.object("Other"), p.object("Blank"));
    let image = UiImage { corner_radius: 9.0, linear_gradient: Some(UiImageLinearGradient { reverse: true, ..Default::default() }), ..Default::default() };
    p.app.world.entity_mut(a).insert(image.clone());
    p.app.world.entity_mut(b).insert(UiImage::default());
    p.click("CompMenu_UiImage");
    for id in ["UiImageGradientReset", "CompCtx_Copy", "CompCtx_Reset"] { assert!(visible(&p.tree(), id), "{id}"); }
    let items = crate::inspector_image_fill::gradient::picker_entries(&p.state, &p.app, "CompMenu_UiImage").unwrap();
    assert!(items.iter().any(|entry| matches!(entry, crate::menu_engine::MenuEntry::Item { id, enabled: false, .. } if id == "UiImageGradientRevert")));
    p.click("UiImageGradientReset");
    assert_eq!(p.app.world.get::<UiImage>(a).unwrap().corner_radius, 9.0);
    assert_eq!(p.app.world.get::<UiImage>(a).unwrap().linear_gradient, Some(Default::default()));
    p.undo();
    p.menu("CompMenu_UiImage", "CompCtx_Copy");
    select(&mut p, &[c, b]);
    assert_eq!(p.search("paste image").as_deref(), Some("CompCtx_PasteNew"));
    p.tap(KeyCode::Enter);
    assert_eq!(p.app.world.get::<UiImage>(c), Some(&image));
    assert_eq!(p.app.world.get::<UiImage>(b), Some(&UiImage::default()));
    p.menu("CompMenu_UiImage", "CompCtx_Paste");
    assert_eq!(p.app.world.get::<UiImage>(b), Some(&image));
    p.menu("CompMenu_UiImage", "CompCtx_Reset");
    for e in [b, c] { assert_eq!(p.app.world.get::<UiImage>(e), Some(&UiImage::default())); }
    p.undo();
    p.save_reload("Other");
    assert_eq!(p.app.world.get::<UiImage>(p.entity), Some(&image));
}

#[test]
fn text_clipboard_carries_overflow_and_preserves_local_bindings() {
    let mut p = Probe::empty(320.0);
    let (a, b, c) = (p.entity, p.object("Other"), p.object("Blank"));
    let source = UiText { text: "多选".into(), ..Default::default() };
    p.app.world.entity_mut(a).insert((source.clone(), UiTextOverflow::Ellipsis));
    p.app.world.entity_mut(b).insert((UiText::default(), UiTextOverflow::Clip));
    p.menu("CompMenu_UiText", "CompCtx_Copy");
    select(&mut p, &[b, c]);
    p.menu("OpenAddCompBtn", "CompCtx_PasteNew");
    p.menu("CompMenu_UiText", "CompCtx_Paste");
    for e in [b, c] {
        assert_eq!(p.app.world.get::<UiText>(e), Some(&source));
        assert_eq!(p.app.world.get::<UiTextOverflow>(e), Some(&UiTextOverflow::Ellipsis));
    }
    p.menu("CompMenu_UiText", "CompCtx_Reset");
    assert!([b, c].iter().all(|&e| p.app.world.get::<UiTextOverflow>(e).is_none()));
    p.undo();
    p.menu("CompMenu_UiText", "CompCtx_Remove");
    assert!([b, c].iter().all(|&e| p.app.world.get::<UiText>(e).is_none() && p.app.world.get::<UiTextOverflow>(e).is_none()));
    p.undo();
    p.app.world.entity_mut(b).insert(me_scene::LocalizedTextBinding::default());
    p.state.context_comp = Some(CompKind::UiText);
    p.command("CompCtx_Remove");
    assert_eq!(p.history(), (2, 1));
    p.undo();
    assert_eq!(p.app.world.get::<UiTextOverflow>(b), Some(&UiTextOverflow::Clip));
    p.undo();
    assert!(p.app.world.get::<Rect>(c).is_none() && p.app.world.get::<UiTextOverflow>(c).is_none());
}

#[test]
fn conflicting_or_locked_graphics_never_publish_a_partial_transaction() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Other"));
    select(&mut p, &[a, b]);
    p.app.world.entity_mut(b).insert(me_scene::UiRawImage::default());
    p.command("Add2D_Image");
    p.command("Add2D_Button");
    assert!(p.app.world.get::<Rect>(a).is_none());
    p.app.world.entity_mut(b).remove::<me_scene::UiRawImage>().insert(me_scene::UiScrollbar::default());
    p.command("Add2D_Button");
    p.state.locked_entities.insert(a.to_bits());
    p.command("Add2D_Text");
    p.state.locked_entities.clear();
    p.state.is_paused = true;
    p.command("Add2D_Sprite");
    p.state.is_paused = false;
    assert_eq!(p.history(), (0, 0));
    p.command("Add2D_Image");
    p.app.world.entity_mut(a).insert(me_scene::UiMask::default());
    p.state.context_comp = Some(CompKind::UiImage);
    p.command("CompCtx_Remove");
    for e in [a, b] { assert!(p.app.world.get::<UiImage>(e).is_some()); }
    assert_eq!(p.history(), (1, 0));
}
