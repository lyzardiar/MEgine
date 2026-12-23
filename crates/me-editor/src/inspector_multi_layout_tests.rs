use super::*;
use me_scene::{RectTransform, UiCanvas, UiLayoutElement as Element};

fn pair(p: &mut Probe) -> [Entity; 2] {
    let pair = [p.entity, p.object("Other")];
    for (e, w) in pair.into_iter().zip([70.0, 130.0]) {
        p.app.world.entity_mut(e).insert(RectTransform { size_delta: [w, 60.0], ..Default::default() });
    }
    select(p, &pair);
    pair
}

#[test]
fn element_fill_missing_keeps_per_object_fallback_and_undo() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let [a, b] = pair(&mut p);
        let original = Element { preferred_width: Some(84.0), min_height: Some(17.0), ..Default::default() };
        p.app.world.entity_mut(a).insert(original);
        assert!(!visible(&p.tree(), "Fold_LayoutElement"));
        assert_eq!(p.search("Layout Element").as_deref(), Some("Add2D_LayoutElement"));
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        assert!(visible(&p.tree(), "LayoutElemPrefWToggle::mixed"));
        p.click("Fold_LayoutElement");
        assert!(!visible(&p.tree(), "LayoutElemPrefWToggle"));
        p.click("Fold_LayoutElement");
        p.click("LayoutElemPrefWToggle");
        let second = Element { preferred_width: Some(130.0), ..Default::default() };
        assert_eq!(p.app.world.get::<Element>(a), Some(&original));
        assert_eq!(p.app.world.get::<Element>(b), Some(&second));
        assert_eq!(text(&p.tree(), "CanvasEdit_LayoutPrefW::value"), "—");
        p.click("CanvasEdit_LayoutPrefW");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (2, 0));
        enter(&mut p, "CanvasEdit_LayoutPrefW", "96.5");
        assert_eq!(p.app.world.get::<Element>(a), Some(&Element { preferred_width: Some(96.5), ..original }));
        assert_eq!(p.app.world.get::<Element>(b), Some(&Element { preferred_width: Some(96.5), ..second }));
        p.menu("CompMenu_LayoutElement", "CompCtx_Remove");
        assert!([a, b].into_iter().all(|e| p.app.world.get::<Element>(e).is_none()));
        assert_eq!(p.history(), (4, 0));
        p.undo();
        p.undo();
        assert_eq!(p.app.world.get::<Element>(a), Some(&original));
        assert_eq!(p.app.world.get::<Element>(b), Some(&second));
        p.redo();
        assert_eq!(p.app.world.get::<Element>(b).unwrap().preferred_width, Some(96.5));
    }
}

#[test]
fn element_overrides_require_valid_targets_and_recheck_selection_on_submit() {
    let mut p = Probe::empty(320.0);
    let [a, b] = pair(&mut p);
    let c = p.object("No Rect");
    select(&mut p, &[b, c]);
    p.command("Add2D_LayoutElement");
    p.app.world.entity_mut(c).insert((RectTransform::default(), UiCanvas::default()));
    p.command("Add2D_LayoutElement");
    assert_eq!(p.history(), (0, 0));
    select(&mut p, &[a, b]);
    p.command("Add2D_LayoutElement");
    p.click("LayoutElemPrefWToggle");
    p.click("CanvasEdit_LayoutPrefW");
    p.replace_number("120");
    select(&mut p, &[c, b]);
    p.tap(KeyCode::Enter);
    select(&mut p, &[a, b]);
    p.click("CanvasEdit_LayoutPrefW");
    p.replace_number("120");
    p.state.locked_entities.insert(a.to_bits());
    p.tap(KeyCode::Enter);
    p.command("LayoutElemIgnoreToggle");
    assert!(matches!(node(&p.tree(), "CanvasEdit_LayoutPrefW").kind, WidgetKind::Panel));
    p.state.locked_entities.clear();
    p.state.is_playing = true;
    p.command("LayoutElemMinHToggle");
    p.state.is_playing = false;
    assert_eq!(p.history(), (2, 0));
    assert_eq!([a, b].map(|e| p.app.world.get::<Element>(e).unwrap().preferred_width), [Some(70.0), Some(130.0)]);
    enter(&mut p, "CanvasEdit_LayoutPrefW", "NaN");
    assert_eq!(p.state.numeric_field.as_deref(), Some("LayoutPrefW"));
    p.replace_number("-8");
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), (3, 0));
    assert!(visible(&p.tree(), "LayoutClampHint"));
    assert!([a, b].into_iter().all(|e| p.app.world.get::<Element>(e).unwrap().preferred_width == Some(0.0)));
}

#[test]
fn element_clipboard_ignore_and_override_switches_are_atomic() {
    let mut p = Probe::empty(200.0);
    let [a, b] = pair(&mut p);
    let original = Element { ignore_layout: true, flexible_height: Some(2.0), ..Default::default() };
    p.app.world.entity_mut(a).insert(original);
    p.app.world.entity_mut(b).insert(Element::default());
    select(&mut p, &[a]);
    p.menu("CompMenu_LayoutElement", "CompCtx_Copy");
    select(&mut p, &[a, b]);
    assert!(visible(&p.tree(), "LayoutElemIgnoreToggle::mixed"));
    assert!(!visible(&p.tree(), "CanvasEdit_LayoutFlexH"));
    p.command("LayoutElemFlexHToggle");
    assert_eq!(p.history(), (0, 0));
    p.click("LayoutElemIgnoreToggle");
    p.click("LayoutElemIgnoreToggle");
    p.click("LayoutElemFlexHToggle");
    p.click("LayoutElemFlexHToggle");
    assert_eq!(p.history(), (4, 0));
    assert!([a, b].into_iter().all(|e| p.app.world.get::<Element>(e) == Some(&Element::default())));
    p.menu("CompMenu_LayoutElement", "CompCtx_Paste");
    assert!([a, b].into_iter().all(|e| p.app.world.get::<Element>(e) == Some(&original)));
    p.menu("CompMenu_LayoutElement", "CompCtx_Reset");
    assert_eq!(p.history(), (6, 0));
    p.undo();
    assert!([a, b].into_iter().all(|e| p.app.world.get::<Element>(e) == Some(&original)));
}
