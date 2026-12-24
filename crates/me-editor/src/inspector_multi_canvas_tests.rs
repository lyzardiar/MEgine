use super::*;
use crate::canvas_color::CanvasColor as C;
use me_scene::ButtonClickBinding as Binding;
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
        assert!(!visible(&p.tree(), "CanvasEdit_AnchorMinX"));
        p.click("Fold_RectAnchors");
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
    p.click("Fold_RectAnchors");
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

#[test]
fn mixed_text_preserves_untouched_drafts_and_commits_ime_and_overflow_once() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b) = (p.entity, p.object("Other"));
        let first = UiText { text: "早".into(), font_size: 12.0, wrap: true, raycast_target: false, ..Default::default() };
        let last = UiText { text: "晚".into(), font_size: 24.0, wrap: false, raycast_target: true, ..Default::default() };
        p.app.world.entity_mut(a).insert((first.clone(), UiTextOverflow::Clip));
        p.app.world.entity_mut(b).insert(last.clone());
        select(&mut p, &[a, b]);
        assert_eq!(text(&p.tree(), "CanvasEdit_UiText::value"), "—");
        p.click("CanvasEdit_UiText");
        p.tap(KeyCode::Enter);
        p.click("CanvasEdit_UiText");
        p.click("CanvasEdit_UiFontSize");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (0, 0));
        p.click("CanvasEdit_UiText");
        p.input.handle_ime_commit("共享", &mut p.state);
        p.input.handle_ime_commit("标题", &mut p.state);
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        for e in [a, b] { assert_eq!(p.app.world.get::<UiText>(e).unwrap().text, "共享标题"); }
        p.undo();
        assert_eq!(p.app.world.get::<UiText>(a), Some(&first));
        assert_eq!(p.app.world.get::<UiText>(b), Some(&last));
        p.redo();
        enter(&mut p, "CanvasEdit_UiFontSize", "32");
        enter(&mut p, "CanvasEdit_UiLineHeight", "1.75");
        p.click("UiTextWrapToggle");
        p.click("UiTextRaycastToggle");
        p.menu("UiAlignHPickBtn", "CanvasPick_UiAlignHPickBtn_2");
        p.menu("UiTextOverflowPickBtn", "UiTextOverflowOption_2");
        assert_eq!(p.history(), (7, 0));
        for e in [a, b] {
            let t = p.app.world.get::<UiText>(e).unwrap();
            assert_eq!((t.font_size, t.line_height_scale, t.h_align), (32.0, 1.75, me_scene::UiTextAlignH::Right));
            assert!(t.wrap && t.raycast_target);
            assert_eq!(p.app.world.get::<UiTextOverflow>(e), Some(&UiTextOverflow::Ellipsis));
        }
        p.undo();
        assert_eq!(p.app.world.get::<UiTextOverflow>(a), Some(&UiTextOverflow::Clip));
        assert!(p.app.world.get::<UiTextOverflow>(b).is_none());
        p.redo();
        p.save_reload("Other");
        assert_eq!(p.app.world.get::<UiText>(p.entity).unwrap().text, "共享标题");
        assert_eq!(p.app.world.get::<UiTextOverflow>(p.entity), Some(&UiTextOverflow::Ellipsis));
    }
}

#[test]
fn localized_and_locked_text_protect_the_group_at_commit() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Other"));
    for e in [a, b] { p.app.world.entity_mut(e).insert(UiText { text: "Before".into(), ..Default::default() }); }
    select(&mut p, &[a, b]);
    p.click("CanvasEdit_UiText");
    p.input.handle_ime_commit("改写", &mut p.state);
    p.app.world.entity_mut(a).insert(me_scene::LocalizedTextBinding { enabled: true, ..Default::default() });
    p.tap(KeyCode::Enter);
    assert!(!visible(&p.tree(), "CanvasEdit_UiText"));
    p.click("CanvasEdit_UiFontSize");
    p.replace_number("90");
    p.state.locked_entities.insert(a.to_bits());
    p.tap(KeyCode::Enter);
    p.command("UiTextWrapToggle");
    assert_eq!(p.history(), (0, 0));
    for e in [a, b] { assert_eq!(p.app.world.get::<UiText>(e).unwrap().text, "Before"); }
}

#[test]
fn shared_sprite_sorting_validates_integers_and_preserves_the_other_axis() {
    use me_base::{SpriteDrawMode, sprite_geometry::SpriteTileMode};
    let mut p = Probe::empty(200.0);
    let (a, b) = (p.entity, p.object("Other"));
    for (e, i) in [(a, 1), (b, 2)] {
        p.app.world.entity_mut(e).insert(SpriteRenderer { order_in_layer: i, size: Some([1.0, i as f32]), flip_x: i == 2, ..Default::default() });
    }
    select(&mut p, &[a, b]);
    p.click("CanvasEdit_OrderInLayer");
    p.tap(KeyCode::Enter);
    enter(&mut p, "CanvasEdit_OrderInLayer", "2147483648");
    assert!(visible(&p.tree(), "OrderInLayerError"));
    p.tap(KeyCode::Escape);
    assert_eq!(p.history(), (0, 0));
    enter(&mut p, "CanvasEdit_OrderInLayer", "-2147483648");
    p.menu("SortingLayerPickBtn", "CanvasPick_SortingLayerPickBtn_3");
    p.menu("SpriteDrawModePickBtn", "CanvasPick_SpriteDrawModePickBtn_2");
    p.menu("SpriteTileModePickBtn", "CanvasPick_SpriteTileModePickBtn_1");
    enter(&mut p, "CanvasEdit_SpriteSizeX", "3.125");
    p.click("SpriteFlipXToggle");
    assert_eq!(p.history(), (6, 0));
    for (e, height) in [(a, 1.0), (b, 2.0)] {
        let v = p.app.world.get::<SpriteRenderer>(e).unwrap();
        assert_eq!((v.order_in_layer, v.sorting_layer.as_str()), (i32::MIN, "Foreground"));
        assert_eq!((v.draw_mode, v.tile_mode), (SpriteDrawMode::Tiled, SpriteTileMode::Adaptive));
        assert_eq!(v.size, Some([3.125, height]));
        assert!(v.flip_x);
    }
    p.click("SpriteSizeNaturalBtn");
    assert!([a, b].iter().all(|&e| p.app.world.get::<SpriteRenderer>(e).unwrap().size.is_none()));
    p.undo();
    p.undo();
    assert!(!p.sprite().flip_x);
    assert_eq!(p.sprite().size, Some([3.125, 1.0]));
}

#[test]
fn project_sprite_drops_and_state_slots_keep_each_objects_other_values() {
    use me_scene::{ButtonClickBinding, SelectableTransition};
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let path = project.0.join("assets/Test.png");
    image::RgbaImage::new(1, 1).save(&path).unwrap();
    let meta = me_asset::AssetMeta::for_path("assets/Test.png", me_asset::ImporterKind::Sprite);
    meta.write(&path).unwrap();
    p.state.refresh_assets();
    p.state.apply_layout(crate::state::EditorLayout::Default);
    let (a, b, c) = (p.entity, p.object("Other"), p.object("New"));
    for (e, n) in [(a, 1), (b, 2), (c, 3)] {
        let button = UiButton { on_click: ButtonClickBinding::ScriptCallback { fn_name: format!("fn{n}") }, ..Default::default() };
        p.app.world.entity_mut(e).insert((button, UiImage { corner_radius: n as f32, ..Default::default() }, SpriteRenderer { order_in_layer: n, ..Default::default() }));
    }
    select(&mut p, &[a, b]);
    let drag = |p: &mut Probe, field: &str| project_maps::drag_to_field(p, &path, field);
    drag(&mut p, "UiImgSpritePickBtn");
    select(&mut p, &[c, b]);
    p.release();
    select(&mut p, &[a, b]);
    drag(&mut p, "UiImgSpritePickBtn");
    p.state.refresh_assets();
    p.release();
    drag(&mut p, "UiImgSpritePickBtn");
    p.tap(KeyCode::Escape);
    p.release();
    assert_eq!(p.history(), (0, 0));
    for field in ["UiImgSpritePickBtn", "SpriteAssetPickBtn"] { drag(&mut p, field); p.release(); }
    assert_eq!(p.history(), (2, 0));
    for (e, n) in [(a, 1), (b, 2)] {
        let image = p.app.world.get::<UiImage>(e).unwrap();
        assert_eq!((image.sprite_guid, image.corner_radius), (Some(meta.guid), n as f32));
        let sprite = p.app.world.get::<SpriteRenderer>(e).unwrap();
        assert_eq!((sprite.sprite_guid, sprite.order_in_layer), (Some(meta.guid), n));
    }
    p.menu("UiImgSpritePickBtn", "CanvasPick_UiImgSpritePickBtn_none");
    assert!([a, b].iter().all(|&e| p.app.world.get::<UiImage>(e).unwrap().sprite_guid.is_none()));
    p.undo();
    p.menu("SwapButtonMode", "CanvasPick_SwapButtonMode_1");
    for i in 0..5 {
        drag(&mut p, &format!("SwapButtonSlot{i}"));
        p.release();
    }
    assert_eq!(p.history(), (8, 0));
    p.menu("SwapButtonSlot0", "CanvasPick_SwapButtonSlot0_none");
    for (e, n) in [(a, 1), (b, 2)] {
        let button = p.app.world.get::<UiButton>(e).unwrap();
        assert_eq!(button.transition, SelectableTransition::SpriteSwap);
        assert_eq!(button.on_click, ButtonClickBinding::ScriptCallback { fn_name: format!("fn{n}") });
        let slots = crate::inspector_canvas_sprite_swap::slots(&button.sprites);
        assert!(slots[0].is_none() && slots[1..].iter().all(|s| s.as_ref().unwrap().guid == Some(meta.guid)));
    }
    p.undo();
    p.menu("SwapButtonMode", "CanvasPick_SwapButtonMode_0");
    p.undo();
    p.save_reload("Other");
    let button = p.app.world.get::<UiButton>(p.entity).unwrap();
    assert_eq!(button.transition, SelectableTransition::SpriteSwap);
    assert_eq!(button.sprites.normal.as_ref().unwrap().guid, Some(meta.guid));
}

#[test]
fn shared_image_changes_keep_render_texture_and_per_object_gradient() {
    let mut p = Probe::empty(200.0);
    let (a, b) = (p.entity, p.object("Other"));
    let first = UiImage { linear_gradient: Some(UiImageLinearGradient::default()), ..Default::default() };
    let last = UiImage { render_texture_path: "assets/RT.rendertexture".into(), raycast_target: false, ..Default::default() };
    p.app.world.entity_mut(a).insert(first.clone());
    p.app.world.entity_mut(b).insert(last.clone());
    select(&mut p, &[a, b]);
    assert!(!visible(&p.tree(), "UiImgSpritePickBtn"));
    crate::inspector_2d_actions::edit_asset_reference(&mut p.state, &mut p.app, b, "UiImgSpritePickBtn", (None, "bad.png".into(), 0));
    p.menu("UiImgDrawModePickBtn", "CanvasPick_UiImgDrawModePickBtn_2");
    p.click("UiImgRaycastToggle");
    enter(&mut p, "CanvasEdit_UiImageRadius", "12");
    assert_eq!(p.history(), (3, 0));
    for (e, mut image) in [(a, first), (b, last)] {
        image.draw_mode = me_base::SpriteDrawMode::Tiled;
        image.corner_radius = 12.0;
        image.raycast_target = true;
        assert_eq!(p.app.world.get::<UiImage>(e), Some(&image));
    }
}

#[test]
fn focused_button_color_isolated_preview_cancels_and_commits_per_channel() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Other"));
    let first = [0.13, 0.27, 0.82, 0.5];
    let last = [0.66, 0.27, 0.23, 1.0];
    for (e, focused_color) in [(a, first), (b, last)] { p.app.world.entity_mut(e).insert((UiButton { focused_color, ..Default::default() }, UiImage::default())); }
    select(&mut p, &[a, b]);
    let colors = |p: &Probe| [a, b].map(|e| p.app.world.get::<UiButton>(e).unwrap().focused_color);
    p.click("OpenColor_BtnFocus");
    let tree = p.tree();
    let value = |id| {
        let WidgetKind::TextInput { value, .. } = &node(&tree, id).kind else { panic!("{id}"); };
        value.as_str()
    };
    assert_eq!(value("ColorValueR"), "—");
    assert_ne!(value("ColorValueG"), "—");
    assert_eq!(value("ColorHex"), "Mixed");
    let start = p.press("Slider_ColorR");
    p.drag(start, 20.0);
    p.tap(KeyCode::Escape);
    p.release();
    assert_eq!(colors(&p), [first, last]);
    assert_eq!(p.history(), (0, 0));
    if !visible(&p.tree(), "Slider_ColorR") { p.click("OpenColor_BtnFocus"); }
    let start = p.press("Slider_ColorR");
    p.drag(start, 20.0);
    p.release();
    let [x, y] = colors(&p);
    assert_eq!(x[0], y[0]);
    assert_eq!(x[1..], first[1..]);
    assert_eq!(y[1..], last[1..]);
    p.click("ColorSwatch_2");
    assert_eq!(colors(&p), [crate::color_picker::SWATCHES[2]; 2]);
    assert_eq!(p.history(), (2, 0));
    p.undo();
    assert_eq!(colors(&p), [x, y]);
    p.undo();
    assert_eq!(colors(&p), [first, last]);
}

fn color_probe(target: C) -> Probe {
    let mut p = Probe::empty(320.0);
    let e = p.entity;
    match target {
        C::Sprite => { p.app.world.entity_mut(e).insert(SpriteRenderer::default()); }
        C::Image => { p.app.world.entity_mut(e).insert((Rect::default(), UiImage::default())); }
        C::Text => { p.app.world.entity_mut(e).insert((Rect::default(), UiText::default())); }
        C::Tilemap => {
            let grid = p.object("Grid");
            p.app.world.entity_mut(grid).insert(me_ecs::tilemap::Grid2D::default());
            p.app.world.entity_mut(e).insert((me_ecs::ParentEntity(grid), me_ecs::tilemap::Tilemap::default()));
        }
        _ => { p.app.world.entity_mut(e).insert((Rect::default(), UiImage::default(), UiButton::default())); }
    }
    p
}

#[test]
fn single_colors_drag_once_and_swatches_restore_each_original_value() {
    for target in [C::Image, C::Text, C::Sprite, C::Normal, C::Hover, C::Press, C::Disabled, C::Focus, C::Tilemap] {
        let mut p = color_probe(target);
        let color = |p: &Probe| target.get(&p.app.world, p.entity);
        let before = color(&p);
        p.click(target.trigger());
        let start = p.press("Slider_ColorR");
        p.drag(start, -20.0);
        p.drag(start, 10.0);
        let preview = crate::color_picker::current_color(&p.app, &p.state);
        assert_ne!(preview[0], before[0], "{target:?}");
        assert_eq!(preview[1..], before[1..]);
        assert_eq!(p.history(), (0, 0));
        assert!(!p.state.scene_dirty);
        p.release();
        assert_eq!(color(&p), preview, "{target:?}");
        assert_eq!(p.history(), (1, 0), "{target:?}");
        p.click("ColorSwatch_2");
        assert_eq!(color(&p), crate::color_picker::SWATCHES[2]);
        assert_eq!(p.history(), (2, 0));
        p.undo();
        assert_eq!(color(&p), preview);
        p.undo();
        assert_eq!(color(&p), before);
        p.redo();
        assert_eq!(color(&p), preview);
    }
}

#[test]
fn canvas_drag_reverts_on_escape_focus_history_lock_or_changed_target() {
    for target in [C::Image, C::Focus, C::Tilemap] {
        let mut p = color_probe(target);
        let (a, b) = (p.entity, p.object("Untouched"));
        p.app.world.entity_mut(b).insert((Rect::default(), UiImage::default(), UiButton::default(), me_ecs::tilemap::Tilemap::default()));
        let colors = |p: &Probe| [a, b].map(|e| target.get(&p.app.world, e));
        let before = colors(&p);
        for reason in 0..7 {
            p.state.locked_entities.clear();
            p.state.select_entity(Some(a), &p.app);
            p.state.close_menus();
            p.click(target.trigger());
            let start = p.press("Slider_ColorR");
            p.drag(start, -22.0);
            assert_ne!(crate::color_picker::current_color(&p.app, &p.state), before[0], "{target:?} {reason}");
            match reason {
                0 => p.tap(KeyCode::Escape),
                1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
                2 => p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None),
                3 => { p.state.locked_entities.insert(a.to_bits()); }
                4 => { p.state.select_entity(Some(b), &p.app); p.drag(start, 21.0); }
                5 => assert!(p.state.undo(&mut p.app).is_none()),
                _ => { p.state.color_target = Some(crate::state::ColorTarget::Canvas(C::Press)); p.drag(start, 10.0); }
            }
            p.release();
            assert_eq!(colors(&p), before, "{target:?} {reason}");
            assert_eq!(p.history(), (0, 0));
            assert!(!p.state.scene_dirty);
            assert!(p.state.canvas_nav.focus_color.is_none() && p.state.canvas_controls.color_drag.is_none());
        }
    }
}

#[test]
fn canvas_auto_key_drag_cancels_or_adds_two_tracks_without_scene_edits() {
    use me_anim::anim2d::{AnimationClip2D, ClipRef};
    let mut p = color_probe(C::Image);
    let e = p.entity;
    p.app.world.entity_mut(e).insert(me_scene::animation_2d::AnimationPlayer2D::default());
    let before = C::Image.get(&p.app.world, e);
    let guid = me_base::AssetGuid::from_hash(b"single color");
    p.state.anim2d.documents.insert(guid, crate::timeline_2d_actions::History::new(AnimationClip2D::default(), String::new()));
    p.state.anim2d.owner = Some(e);
    p.state.anim2d.active = Some(ClipRef { guid, path: "Tint.anim2d.ron".into() });
    p.state.anim2d.auto_key = true;
    p.state.anim2d.seek(0);
    for cancel in [true, false] {
        p.click(C::Image.trigger());
        let start = p.press("Slider_ColorR");
        p.drag(start, 24.0);
        assert_eq!(p.state.anim2d.documents[&guid].value.tracks.len(), 2);
        if cancel { p.tap(KeyCode::Escape); }
        p.release();
        assert_eq!(p.state.anim2d.documents[&guid].value.tracks.len(), if cancel { 0 } else { 2 });
        assert_eq!(C::Image.get(&p.app.world, e), before);
        assert_eq!(p.history(), (0, 0));
        assert!(!p.state.scene_dirty);
    }
    p.state.anim2d.auto_key = false;
    p.click("ColorSwatch_2");
    assert_eq!(C::Image.get(&p.app.world, e), before);
    assert_eq!(p.history(), (0, 0));
}

fn buttons(width: f32, bindings: [Binding; 2]) -> (Probe, [Entity; 2]) {
    let mut p = Probe::empty(width);
    let targets = [p.entity, p.object("Other")];
    for (e, on_click) in targets.into_iter().zip(bindings) {
        p.app.world.entity_mut(e).insert((Rect::default(), UiImage::default(), UiButton { on_click, ..Default::default() }));
    }
    select(&mut p, &targets);
    (p, targets)
}

fn actions(p: &Probe, targets: [Entity; 2]) -> [Binding; 2] { targets.map(|e| p.app.world.get::<UiButton>(e).unwrap().on_click.clone()) }

#[test]
fn multi_button_event_type_preserves_matching_arguments_and_edits_each_field_once() {
    let set = |target: &str, value: &str| Binding::SetText { target_name: target.into(), template: value.into() };
    for width in [200.0, 320.0, 440.0] {
        let original = [set("Score", "初始"), Binding::None];
        let (mut p, targets) = buttons(width, original.clone());
        assert!(!visible(&p.tree(), "CanvasEdit_ActionTarget"));
        p.menu("UiBtnActionPickBtn", "CanvasPick_UiBtnActionPickBtn_1");
        let initial = [original[0].clone(), set("", "{clicks}")];
        assert_eq!(actions(&p, targets), initial);
        assert_eq!(text(&p.tree(), "CanvasEdit_ActionTarget::value"), "—");
        p.click("CanvasEdit_ActionTarget");
        p.tap(KeyCode::Enter);
        p.menu("UiBtnActionPickBtn", "CanvasPick_UiBtnActionPickBtn_1");
        assert_eq!(p.history(), (1, 0));
        p.click("CanvasEdit_ActionTemplate");
        p.input.handle_ime_commit("得分 {clicks}", &mut p.state);
        p.tap(KeyCode::Enter);
        let templates = [set("Score", "得分 {clicks}"), set("", "得分 {clicks}")];
        assert_eq!(actions(&p, targets), templates);
        enter(&mut p, "CanvasEdit_ActionTarget", "Points");
        let changed = set("Points", "得分 {clicks}");
        assert_eq!(actions(&p, targets), [changed.clone(), changed.clone()]);
        assert_eq!(p.history(), (3, 0));
        p.undo();
        assert_eq!(actions(&p, targets), templates);
        p.undo();
        assert_eq!(actions(&p, targets), initial);
        p.undo();
        assert_eq!(actions(&p, targets), original);
        for _ in 0..3 { p.redo(); }
        p.save_reload("Other");
        assert_eq!(p.app.world.get::<UiButton>(p.entity).unwrap().on_click, changed);
    }
}

#[test]
fn button_event_fields_reject_partial_edits_invalid_orders_and_stale_actions() {
    let initial = [true, false].map(|interactable| Binding::SetButtonInteractable { target_name: format!("Target {interactable}"), interactable });
    let (mut p, targets) = buttons(320.0, initial.clone());
    assert!(visible(&p.tree(), "UiBtnActionInteractableToggle::mixed"));
    p.click("UiBtnActionInteractableToggle");
    assert_eq!(actions(&p, targets), [true, false].map(|v| Binding::SetButtonInteractable { target_name: format!("Target {v}"), interactable: true }));
    p.undo();
    p.click("CanvasEdit_ActionTarget");
    p.replace_number("Locked");
    p.state.locked_entities.insert(targets[0].to_bits());
    p.tap(KeyCode::Enter);
    p.command("UiBtnActionInteractableToggle");
    p.command("CanvasPick_UiBtnActionPickBtn_4");
    assert_eq!(actions(&p, targets), initial);
    p.state.locked_entities.clear();
    p.command("CanvasPick_UiBtnActionPickBtn_999");
    assert_eq!(p.history(), (0, 1));
    p.menu("UiBtnActionPickBtn", "CanvasPick_UiBtnActionPickBtn_3");
    enter(&mut p, "CanvasEdit_ActionCounter", "Count");
    enter(&mut p, "CanvasEdit_ActionSprite", "Star");
    enter(&mut p, "CanvasEdit_ActionOrder", "3.5");
    assert_eq!(p.state.numeric_field.as_deref(), Some("ActionOrder"));
    assert_eq!(p.history(), (3, 0));
    p.replace_number("-8");
    p.tap(KeyCode::Enter);
    assert!(actions(&p, targets).iter().all(|v| *v == Binding::DemoCounterAndSwapSpriteOrder { counter_text_name: "Count".into(), sprite_entity_name: "Star".into(), alt_order: -8 }));
    p.menu("UiBtnActionPickBtn", "CanvasPick_UiBtnActionPickBtn_4");
    enter(&mut p, "CanvasEdit_ActionScript", "handleClick");
    assert!(actions(&p, targets).iter().all(|v| *v == Binding::ScriptCallback { fn_name: "handleClick".into() }));
    p.menu("UiBtnActionPickBtn", "CanvasPick_UiBtnActionPickBtn_2");
    enter(&mut p, "CanvasEdit_ActionTarget", "Popup");
    p.command("UiBtnActionInteractableToggle");
    assert!(actions(&p, targets).iter().all(|v| *v == Binding::ToggleEntityActive { target_name: "Popup".into() }));
    p.menu("UiBtnActionPickBtn", "CanvasPick_UiBtnActionPickBtn_0");
    assert_eq!(actions(&p, targets), [Binding::None, Binding::None]);
    assert_eq!(p.history(), (9, 0));
}

#[test]
fn button_canvas_group_mixed_overrides_keep_existing_values_and_require_every_member() {
    use crate::inspector_canvas_group_actions as group;
    let binding = |alpha, interactable, blocks_raycasts| Binding::SetCanvasGroupState { target_name: "Panel".into(), alpha, interactable, blocks_raycasts, ignore_parent_groups: None };
    let initial = [binding(Some(0.25), Some(true), Some(false)), binding(None, None, Some(true))];
    let (mut p, targets) = buttons(200.0, initial.clone());
    assert!(visible(&p.tree(), "UiBtnCgOverrideAlphaToggle::mixed"));
    assert!(!visible(&p.tree(), "CanvasEdit_ActionCgAlpha"));
    p.command(group::BOOLS[0].1);
    assert_eq!(p.history(), (0, 0));
    p.click(group::OVERRIDE_ALPHA);
    p.click(group::BOOLS[0].0);
    assert_eq!(actions(&p, targets), [initial[0].clone(), binding(Some(1.0), Some(false), Some(true))]);
    assert!(visible(&p.tree(), "UiBtnCgInteractableToggle::mixed"));
    p.click(group::BOOLS[0].1);
    enter(&mut p, "CanvasEdit_ActionCgAlpha", "0.75");
    p.click(group::BOOLS[1].0);
    assert!(actions(&p, targets).iter().all(|v| *v == binding(Some(0.75), Some(true), None)));
    assert_eq!(p.history(), (5, 0));
    for _ in 0..5 { p.undo(); }
    assert_eq!(actions(&p, targets), initial);
    for _ in 0..5 { p.redo(); }
    assert!(actions(&p, targets).iter().all(|v| *v == binding(Some(0.75), Some(true), None)));
}

#[test]
fn button_event_picker_follows_inspector_lock_and_disappears_on_selection_change() {
    let (mut p, targets) = buttons(320.0, [Binding::None, Binding::None]);
    let other = p.object("Outside");
    p.app.world.entity_mut(other).insert(UiButton::default());
    p.click("UiBtnActionPickBtn");
    assert_eq!(p.state.open_menu, OpenMenu::CanvasPicker);
    select(&mut p, &[other]);
    assert_eq!(p.state.open_menu, OpenMenu::None);
    select(&mut p, &targets);
    p.click("InspLockBtn");
    p.click("UiBtnActionPickBtn");
    select(&mut p, &[other]);
    p.click("CanvasPick_UiBtnActionPickBtn_6");
    assert!(actions(&p, targets).iter().all(|v| *v == crate::inspector_canvas_group_actions::new_binding()));
    assert_eq!(p.app.world.get::<UiButton>(other).unwrap().on_click, Binding::None);
    p.click("CanvasEdit_ActionTarget");
    p.replace_number("Panel");
    p.tap(KeyCode::Escape);
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert_eq!(actions(&p, targets), [Binding::None, Binding::None]);
}
