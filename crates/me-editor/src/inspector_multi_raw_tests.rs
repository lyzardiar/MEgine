use super::*;
use me_scene::{RectTransform, UiImage, UiRawImage};

const MENU: &str = "CompMenu_UiRawImage";
const ADD: &str = "Add2D_RawImage";
const X: &str = "CanvasEdit_RawUvX";
const W: &str = "CanvasEdit_RawUvW";

fn raw(p: &Probe, e: Entity) -> &UiRawImage { p.app.world.get::<UiRawImage>(e).unwrap() }

fn setup(width: f32) -> (Probe, [Entity; 2]) {
    let mut p = Probe::empty(width);
    let pair = [p.entity, p.object("Second")];
    for (e, uv_rect) in pair.into_iter().zip([[0.0, 0.0, 0.25, 0.5], [0.5, 0.25, 0.5, 0.75]]) {
        p.app.world.entity_mut(e).insert((RectTransform::default(), UiRawImage { uv_rect, raycast_target: e == pair[0], ..Default::default() }));
    }
    select(&mut p, &pair);
    (p, pair)
}

#[test]
fn raw_add_missing_copy_paste_remove_and_graphic_conflicts_are_atomic() {
    let mut p = Probe::empty(320.0);
    let (a, b, c) = (p.entity, p.object("Other"), p.object("Source"));
    let source = UiRawImage { uv_rect: [0.25; 4], tint: [0.5; 4], raycast_target: false, ..Default::default() };
    p.app.world.entity_mut(c).insert((RectTransform::default(), source.clone()));
    select(&mut p, &[c]);
    p.menu(MENU, "CompCtx_Copy");
    select(&mut p, &[a, b]);
    p.app.world.entity_mut(b).insert(UiImage::default());
    p.command(ADD);
    p.command("CompCtx_PasteNew");
    assert!(p.app.world.get::<RectTransform>(a).is_none());
    assert_eq!(p.history(), (0, 0));
    p.app.world.entity_mut(b).remove::<UiImage>().insert((RectTransform::default(), source.clone()));
    assert_eq!(p.search("raw image").as_deref(), Some(ADD));
    p.tap(KeyCode::Enter);
    assert_eq!(raw(&p, b), &source);
    assert_eq!(raw(&p, a), &UiRawImage::default());
    assert!(p.app.world.get::<RectTransform>(a).is_some());
    assert!(visible(&p.tree(), "RawImageRaycast::mixed"));
    p.click("RawImageRaycast");
    assert!([a, b].into_iter().all(|e| raw(&p, e).raycast_target));
    p.menu(MENU, "CompCtx_Paste");
    assert!([a, b].into_iter().all(|e| raw(&p, e) == &source));
    p.menu(MENU, "CompCtx_Reset");
    assert!([a, b].into_iter().all(|e| raw(&p, e) == &UiRawImage::default()));
    p.menu(MENU, "CompCtx_Remove");
    assert_eq!(p.history(), (5, 0));
    assert!([a, b].into_iter().all(|e| p.app.world.get::<UiRawImage>(e).is_none()));
    for _ in 0..5 { p.undo(); }
    assert!(p.app.world.get::<RectTransform>(a).is_none());
    assert_eq!(raw(&p, b), &source);
    assert_eq!(p.search("paste raw image").as_deref(), Some("CompCtx_PasteNew"));
    p.tap(KeyCode::Enter);
    assert!([a, b].into_iter().all(|e| raw(&p, e) == &source));
    assert_eq!(p.history(), (1, 0));
}

#[test]
fn main_menu_adds_raw_image_to_hierarchy_while_the_inspector_stays_pinned() {
    let mut p = Probe::empty(320.0);
    let pinned = [p.entity, p.object("Pinned")];
    let selected = [p.object("A"), p.object("B")];
    select(&mut p, &pinned);
    p.click("InspLockBtn");
    select(&mut p, &selected);
    for id in ["Menu_Component", "MenuSub_comp-ui", ADD] {
        let tree = p.tree();
        p.click_point(&tree, center(rect(&tree, id)), id);
    }
    assert_eq!(p.state.inspected_entities(), pinned);
    assert!(pinned.into_iter().all(|e| p.app.world.get::<UiRawImage>(e).is_none()));
    assert!(selected.into_iter().all(|e| p.app.world.get::<UiRawImage>(e).is_some()));
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert!(selected.into_iter().all(|e| p.app.world.get::<RectTransform>(e).is_none()));
    assert_eq!(p.search("raw image").as_deref(), Some(ADD));
    p.tap(KeyCode::Enter);
    assert!(pinned.into_iter().all(|e| p.app.world.get::<UiRawImage>(e).is_some()));
    assert!(selected.into_iter().all(|e| p.app.world.get::<UiRawImage>(e).is_none()));
    for id in ["Menu_Component", "MenuSub_comp-physics-2d", "P2AddCircle"] {
        let tree = p.tree();
        p.click_point(&tree, center(rect(&tree, id)), id);
    }
    assert!(pinned.into_iter().all(|e| p.app.world.get::<Collider2D>(e).is_none()));
    assert!(selected.into_iter().all(|e| matches!(p.app.world.get::<Collider2D>(e).unwrap().shape, ColliderShape2D::Ball { .. })));
    assert_eq!(p.history(), (2, 0));
}

#[test]
fn mixed_uv_draft_preserves_other_axes_and_validates_every_rectangle() {
    for width in [200.0, 320.0, 440.0] {
        let (mut p, pair) = setup(width);
        let values = |p: &Probe| pair.map(|e| raw(p, e).uv_rect);
        let before = values(&p);
        assert_eq!(text(&p.tree(), "CanvasEdit_RawUvX::value"), "—");
        p.click(X);
        p.tap(KeyCode::Enter);
        enter(&mut p, W, "0.75");
        assert!(visible(&p.tree(), "RawImageInvalidUv"));
        assert_eq!(values(&p), before);
        assert_eq!(p.history(), (0, 0));
        enter(&mut p, W, "0.375");
        let adjusted = [[0.0, 0.0, 0.375, 0.5], [0.5, 0.25, 0.375, 0.75]];
        assert_eq!(values(&p), adjusted);
        assert!(!visible(&p.tree(), "RawImageInvalidUv"));
        p.click(X);
        p.replace_number("0.75");
        p.tap(KeyCode::Tab);
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some("RawUvW"));
        p.replace_number("0.25");
        assert_eq!(values(&p), adjusted);
        p.tap(KeyCode::Enter);
        let edited = [[0.75, 0.0, 0.25, 0.5], [0.75, 0.25, 0.25, 0.75]];
        assert_eq!(values(&p), edited);
        p.click("RawImageResetUv");
        assert_eq!(values(&p), [UiRawImage::FULL_UV; 2]);
        assert_eq!(p.history(), (3, 0));
        p.undo();
        assert_eq!(values(&p), edited);
        p.undo();
        assert_eq!(values(&p), adjusted);
        p.undo();
        assert_eq!(values(&p), before);
        p.redo();
        p.save_reload("Second");
        for (name, expected) in ["Edit Target", "Second"].into_iter().zip(adjusted) {
            p.state.select_by_name(&mut p.app, name);
            assert_eq!(raw(&p, p.state.selected.unwrap()).uv_rect, expected);
        }
    }
}

#[test]
fn raw_drafts_cannot_write_through_changed_selections_or_locks() {
    let (mut p, [a, b]) = setup(320.0);
    let c = p.object("Third");
    p.app.world.entity_mut(c).insert((RectTransform::default(), UiRawImage::default()));
    let values = |p: &Probe| [a, b, c].map(|e| raw(p, e).clone());
    let before = values(&p);
    for mode in 0..5 {
        select(&mut p, &[a, b]);
        p.click(W);
        p.replace_number("0.125");
        match mode {
            0 => p.tap(KeyCode::Escape),
            1 => select(&mut p, &[c, b]),
            2 => { p.state.locked_entities.insert(a.to_bits()); }
            3 => p.state.is_paused = true,
            _ => p.state.is_playing = true,
        }
        crate::inspector_raw_image::finish(&mut p.state, &mut p.app);
        if mode >= 2 { p.command("RawImageResetUv"); p.command("RawImageRaycast"); }
        p.state.is_playing = false;
        p.state.is_paused = false;
        p.state.locked_entities.clear();
        assert_eq!(values(&p), before);
        assert_eq!(p.history(), (0, 0));
    }
}
