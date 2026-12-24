use super::*;
use me_scene::{CanvasScaler, RectTransform, RuntimeCanvasEntityBinding as Binding, UiCanvas};

const MENU: &str = "CompMenu_Canvas";
const SCALER: &str = "CompMenu_CanvasScaler";
fn canvas(p: &Probe, e: Entity) -> UiCanvas { *p.app.world.get::<UiCanvas>(e).unwrap() }
fn scaler(p: &Probe, e: Entity) -> CanvasScaler { *p.app.world.get::<CanvasScaler>(e).unwrap() }

#[test]
fn adding_roots_or_scalers_tracks_only_missing_dependencies() {
    for (term, id) in [("canvas", "Add2D_Canvas"), ("canvas scaler", "Add2D_CanvasScaler")] {
        let mut p = Probe::empty(200.0);
        let [a, b, c] = [p.entity, p.object("Custom"), p.object("Existing")];
        let rect = RectTransform { size_delta: [310.0, 123.0], ..Default::default() };
        let old = CanvasScaler { reference_resolution: [800.0, 640.0], ..Default::default() };
        p.app.world.entity_mut(b).insert(rect);
        p.app.world.entity_mut(c).insert((UiCanvas { sorting_order: -2, ..Default::default() }, old));
        select(&mut p, &[a, b, c]);
        assert_eq!(p.search(term).as_deref(), Some(id));
        p.tap(KeyCode::Enter);
        p.command(id);
        assert_eq!(p.history(), (1, 0));
        assert_eq!(p.app.world.get::<RectTransform>(a), Some(&crate::canvas_ops::stretch_rect()));
        assert_eq!(p.app.world.get::<RectTransform>(b), Some(&rect));
        assert_eq!([a, b].map(|e| canvas(&p, e)), [UiCanvas::default(); 2]);
        assert_eq!(canvas(&p, c).sorting_order, -2);
        assert_eq!(scaler(&p, c), old);
        p.undo();
        assert!(p.app.world.get::<RectTransform>(a).is_none());
        assert_eq!(p.app.world.get::<RectTransform>(b), Some(&rect));
        assert!([a, b].iter().all(|&e| p.app.world.get::<UiCanvas>(e).is_none() && p.app.world.get::<CanvasScaler>(e).is_none()));
        p.redo();
        assert_eq!(scaler(&p, a), CanvasScaler::default());
        assert_eq!(scaler(&p, c), old);
    }
}

#[test]
fn canvas_and_scaler_menus_preserve_references_and_do_not_cross_sections() {
    let mut p = Probe::empty(320.0);
    let [a, b, c] = [p.entity, p.object("Target"), p.object("Empty")];
    let source = UiCanvas { sorting_order: 40, camera_binding: Binding::Missing(123), first_selected: Binding::Missing(456), ..Default::default() };
    let target = UiCanvas { sorting_order: -11, camera_binding: Binding::Missing(12), first_selected: Binding::Missing(34), ..Default::default() };
    let custom = CanvasScaler { reference_resolution: [800.0, 600.0], ..Default::default() };
    p.app.world.entity_mut(a).insert((source, custom));
    p.app.world.entity_mut(b).insert(target);
    p.menu(MENU, "CompCtx_Copy");
    select(&mut p, &[c]);
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    assert_eq!(canvas(&p, c), UiCanvas { sorting_order: 40, ..Default::default() });
    select(&mut p, &[b]);
    p.menu(MENU, "CompCtx_Paste");
    let pasted = UiCanvas { sorting_order: 40, ..target };
    assert_eq!(canvas(&p, b), pasted);
    assert_eq!(scaler(&p, b), CanvasScaler::default());
    select(&mut p, &[a]);
    p.menu(SCALER, "CompCtx_Copy");
    select(&mut p, &[b]);
    p.menu(SCALER, "CompCtx_Paste");
    assert_eq!(scaler(&p, b), custom);
    assert_eq!(canvas(&p, b), pasted);
    p.state.context_comp = Some(CompKind::CanvasScaler);
    p.command("CompCtx_Remove");
    assert_eq!(scaler(&p, b), custom);
    assert_eq!(p.history(), (3, 0));
    p.menu(MENU, "CompCtx_Remove");
    assert!(p.app.world.get::<UiCanvas>(b).is_none());
    assert_eq!(scaler(&p, b), custom);
    p.menu(SCALER, "CompCtx_Remove");
    assert!(p.app.world.get::<CanvasScaler>(b).is_none());
    p.undo();
    p.undo();
    assert_eq!(canvas(&p, b), pasted);
    assert_eq!(scaler(&p, b), custom);
    p.menu(SCALER, "CompCtx_Reset");
    assert_eq!(scaler(&p, b), CanvasScaler::default());
    assert_eq!(canvas(&p, a), source);
}

#[test]
fn adding_canvas_to_a_standalone_scaler_respects_pinning_and_locks() {
    let mut p = Probe::empty(320.0);
    let [a, b, c] = [p.entity, p.object("Second"), p.object("Hierarchy")];
    let old = CanvasScaler { scale_factor: 3.0, ..Default::default() };
    p.app.world.entity_mut(a).insert(old);
    select(&mut p, &[a, b]);
    p.click("InspLockBtn");
    select(&mut p, &[c]);
    p.state.locked_entities.insert(a.to_bits());
    p.command("Add2D_Canvas");
    assert_eq!(p.history(), (0, 0));
    p.state.locked_entities.clear();
    p.state.open_menu = OpenMenu::Component;
    p.command("Add2D_Canvas");
    assert_eq!(canvas(&p, c), UiCanvas::default());
    assert!(p.app.world.get::<UiCanvas>(a).is_none());
    p.command("Add2D_Canvas");
    assert_eq!(scaler(&p, a), old);
    assert_eq!(canvas(&p, b), UiCanvas::default());
    p.undo();
    assert_eq!(scaler(&p, a), old);
    assert!(p.app.world.get::<CanvasScaler>(b).is_none());
}
