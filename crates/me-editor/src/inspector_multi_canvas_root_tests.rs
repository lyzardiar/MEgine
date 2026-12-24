use super::*;
use me_scene::{CanvasRenderMode as Mode, CanvasScaleMode as Scale, CanvasScaler, RectTransform, RuntimeCanvasEntityBinding as Binding, UiCanvas, UiButton};

const MENU: &str = "CompMenu_Canvas";
const SCALER: &str = "CompMenu_CanvasScaler";
fn canvas(p: &Probe, e: Entity) -> UiCanvas { *p.app.world.get::<UiCanvas>(e).unwrap() }
fn scaler(p: &Probe, e: Entity) -> CanvasScaler { *p.app.world.get::<CanvasScaler>(e).unwrap() }

const RENDER: &str = "CanvasRenderModePickBtn";
const SCALE: &str = "CanvasScaleModePickBtn";
const CAMERA: &str = "CanvasCameraPickBtn";

fn scale_row(p: &mut Probe, index: usize) -> String {
    p.click(SCALE);
    let entries = crate::inspector_2d_actions::picker_entries(&p.state, &p.app);
    let Some(crate::menu_engine::MenuEntry::Item { id, .. }) = entries.get(index) else { panic!("missing scale option {index}") };
    id.clone()
}

#[test]
fn mixed_root_fields_apply_once_keep_hidden_values_and_reload() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let [a, b, c] = [p.entity, p.object("Second"), p.object("Outside")];
        let first = UiCanvas { plane_distance: 4.25, sorting_order: 5, pixel_perfect: false, ..Default::default() };
        let last = UiCanvas { render_mode: Mode::ScreenSpaceCamera, send_navigation_events: false, ..Default::default() };
        let old = CanvasScaler { reference_resolution: [900.0, 650.0], scale_factor: 4.0, ..Default::default() };
        let other = CanvasScaler { scale_mode: Scale::ConstantPixelSize, ..Default::default() };
        p.app.world.entity_mut(a).insert((first, old));
        p.app.world.entity_mut(b).insert((last, other));
        p.app.world.entity_mut(c).insert(UiCanvas::default());
        select(&mut p, &[a, b]);
        let tree = p.tree();
        for id in ["Fold_Canvas", "Fold_CanvasScaler", "CanvasPixelPerfectToggle::mixed", "CanvasSendNavToggle::mixed"] { assert!(visible(&tree, id), "{id}"); }
        for id in [CAMERA, "CanvasEdit_PlaneDistance", "CanvasEdit_RefResX", "CanvasEdit_CanvasFactor"] { assert!(!visible(&tree, id), "{id}"); }
        assert_eq!(text(&tree, "CanvasEdit_CanvasSortOrder::value"), "—");
        p.click("CanvasEdit_CanvasSortOrder");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (0, 0));
        p.click("InspLockBtn");
        select(&mut p, &[c]);
        p.click("CanvasPixelPerfectToggle");
        p.click("CanvasSendNavToggle");
        p.menu(RENDER, "CanvasPick_CanvasRenderModePickBtn_1");
        enter(&mut p, "CanvasEdit_CanvasSortOrder", "-27");
        let row = scale_row(&mut p, 0);
        p.click(&row);
        assert_eq!(text(&p.tree(), "CanvasEdit_RefResX::value"), "—");
        enter(&mut p, "CanvasEdit_RefResX", "1280");
        enter(&mut p, "CanvasEdit_CanvasMatch", "0.75");
        let after = |v: UiCanvas| UiCanvas { pixel_perfect: true, send_navigation_events: true, render_mode: Mode::ScreenSpaceCamera, sorting_order: -27, ..v };
        let scaled = |v: CanvasScaler| CanvasScaler { reference_resolution: [1280.0, v.reference_resolution[1]], match_width_or_height: 0.75, scale_mode: Scale::ScaleWithScreenSize, ..v };
        assert_eq!([canvas(&p, a), canvas(&p, b)], [after(first), after(last)]);
        assert_eq!([scaler(&p, a), scaler(&p, b)], [scaled(old), scaled(other)]);
        assert_eq!(canvas(&p, c), UiCanvas::default());
        assert_eq!(p.history(), (7, 0));
        for _ in 0..7 { p.undo(); }
        assert_eq!([canvas(&p, a), canvas(&p, b)], [first, last]);
        assert_eq!([scaler(&p, a), scaler(&p, b)], [old, other]);
        for _ in 0..7 { p.redo(); }
        p.click("InspLockBtn");
        p.save_reload("Second");
        assert_eq!(canvas(&p, p.entity), after(last));
        assert_eq!(scaler(&p, p.entity), scaled(other));
    }
}

#[test]
fn camera_picker_and_drop_validate_all_owners_and_preserve_hidden_bindings() {
    let mut p = Probe::empty(320.0);
    let [a, b, cam] = [p.entity, p.object("Second"), p.object("Test Camera")];
    p.app.world.entity_mut(cam).insert(Camera3D::default());
    let first = UiCanvas { render_mode: Mode::ScreenSpaceCamera, camera_binding: Binding::Missing(17), ..Default::default() };
    let last = UiCanvas { camera_binding: Binding::Unassigned, ..first };
    p.app.world.entity_mut(a).insert(first);
    p.app.world.entity_mut(b).insert(last);
    select(&mut p, &[a, b]);
    let pick = format!("CanvasPick_CanvasCameraPickBtn_{}", cam.to_bits());
    p.menu(CAMERA, &pick);
    for e in [a, b] { assert_eq!(canvas(&p, e).camera_binding.target(), Some(cam)); }
    p.undo();
    assert_eq!([canvas(&p, a), canvas(&p, b)], [first, last]);
    let parent = p.object("Locked Parent");
    p.app.world.entity_mut(a).insert(me_ecs::ParentEntity(parent));
    p.state.locked_entities.insert(parent.to_bits());
    crate::canvas_binding_ui::bind_camera(&mut p.state, &mut p.app, b, Some(cam));
    assert_eq!([canvas(&p, a), canvas(&p, b)], [first, last]);
    assert_eq!(p.history(), (0, 1));
    p.state.locked_entities.remove(&parent.to_bits());
    p.app.world.entity_mut(a).remove::<me_ecs::ParentEntity>();
    crate::canvas_binding_ui::bind_camera(&mut p.state, &mut p.app, a, Some(cam));
    assert_eq!([canvas(&p, a), canvas(&p, b)], [first, last]);
    assert_eq!(p.history(), (0, 1));
    crate::canvas_binding_ui::bind_camera(&mut p.state, &mut p.app, b, Some(cam));
    enter(&mut p, "CanvasEdit_PlaneDistance", "3.5");
    let scaler_row = scale_row(&mut p, 1);
    p.state.close_menus();
    p.menu(RENDER, "CanvasPick_CanvasRenderModePickBtn_2");
    let tree = p.tree();
    assert!(!visible(&tree, "CanvasPixelPerfectToggle") && !visible(&tree, SCALE) && !visible(&tree, "CanvasEdit_PlaneDistance"));
    assert!(visible(&tree, "CanvasScalerIgnored::label"));
    enter(&mut p, "CanvasEdit_WorldPpu", "0");
    assert_eq!(p.state.numeric_field.as_deref(), Some("WorldPpu"));
    p.tap(KeyCode::Escape);
    enter(&mut p, "CanvasEdit_WorldPpu", "40");
    p.command(&scaler_row);
    p.command("CanvasPixelPerfectToggle");
    p.command("CanvasPick_CanvasRenderModePickBtn_8");
    assert_eq!(p.history(), (4, 0));
    for e in [a, b] {
        let v = canvas(&p, e);
        assert_eq!(v.camera_binding.target(), Some(cam));
        assert_eq!((v.plane_distance, v.world_pixels_per_unit, v.pixel_perfect), (3.5, 40.0, true));
    }
    p.menu(CAMERA, "CanvasPick_CanvasCameraPickBtn_none");
    assert!([a, b].iter().all(|&e| canvas(&p, e).camera_binding == Binding::Unassigned));
    p.undo();
    p.save_reload("Second");
    let target = canvas(&p, p.entity).camera_binding.target().unwrap();
    assert_eq!(p.app.world.get::<me_scene::SceneName>(target).unwrap().0, "Test Camera");
}

#[test]
fn root_changes_recheck_locks_presence_and_mode_before_commit() {
    let mut p = Probe::empty(200.0);
    let [a, b] = [p.entity, p.object("Second")];
    for e in [a, b] { p.app.world.entity_mut(e).insert(UiCanvas::default()); }
    select(&mut p, &[a, b]);
    let scaler_row = scale_row(&mut p, 1);
    p.state.close_menus();
    p.click("CanvasEdit_RefResY");
    p.replace_number("900");
    p.state.locked_entities.insert(a.to_bits());
    p.tap(KeyCode::Enter);
    p.command(&scaler_row);
    p.command("CanvasPixelPerfectToggle");
    p.command("CanvasSendNavToggle");
    p.state.locked_entities.clear();
    p.state.is_paused = true;
    p.command("CanvasPick_CanvasRenderModePickBtn_1");
    p.state.is_paused = false;
    enter(&mut p, "CanvasEdit_CanvasSortOrder", "2147483648");
    assert_eq!(p.state.numeric_field.as_deref(), Some("CanvasSortOrder"));
    p.tap(KeyCode::Escape);
    assert_eq!(p.history(), (0, 0));
    p.app.world.entity_mut(a).remove::<UiCanvas>();
    assert!(!visible(&p.tree(), "Fold_Canvas"));
    p.command("CanvasPick_CanvasRenderModePickBtn_1");
    assert_eq!(canvas(&p, b), UiCanvas::default());
    let row = scale_row(&mut p, 1);
    p.click(&row);
    enter(&mut p, "CanvasEdit_CanvasFactor", "2.5");
    p.command("CanvasEdit_RefResX");
    assert!(p.state.numeric_field.is_none());
    assert_eq!(p.history(), (2, 0));
    for e in [a, b] { assert_eq!(scaler(&p, e), CanvasScaler { scale_mode: Scale::ConstantPixelSize, scale_factor: 2.5, ..Default::default() }); }
    p.menu(SCALER, "CompCtx_Reset");
    for e in [a, b] { assert_eq!(scaler(&p, e), CanvasScaler::default()); }
}

#[test]
fn first_selected_uses_local_children_or_cancels_the_entire_change() {
    use me_ui_bridge::{CanvasRuntime, CanvasView, CanvasViewport};
    let layout = |p: &mut Probe| {
        p.app.tick_edit_only();
        let view = CanvasView::new(2, CanvasViewport::from_target(960, 540, 1.0), None);
        p.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| { runtime.layout_frame(world, view); });
    };
    let mut p = Probe::empty(200.0);
    let [a, b, left, right] = [p.entity, p.object("Second"), p.object("Left"), p.object("Right")];
    for e in [a, b] { p.app.world.entity_mut(e).insert((crate::canvas_ops::stretch_rect(), UiCanvas::default())); }
    let button = |owner| (UiButton::default(), me_scene::UiImage::default(), RectTransform { size_delta: [110.0, 36.0], ..Default::default() }, me_ecs::ParentEntity(owner));
    p.app.world.entity_mut(left).insert(button(a));
    layout(&mut p);
    select(&mut p, &[a, b]);
    assert_eq!(crate::canvas_nav_actions::first_focusable(&p.app, &[a, b]).get(&a), Some(&left));
    p.click("CanvasBindFirstFocusableBtn");
    assert_eq!(p.history(), (0, 0));
    assert_eq!(text(&p.tree(), "CanvasFirstSelected::value"), "None (Lazy Wake)");
    p.app.world.entity_mut(right).insert(button(b));
    layout(&mut p);
    for child in [left, right] {
        assert_eq!(crate::canvas_nav_actions::activity(&p.app, child), None);
        assert_eq!(crate::canvas_nav_actions::unavailable(&p.app, child), None);
    }
    p.command(&format!("CanvasPick_CanvasFirstSelectedPickBtn_{}", right.to_bits()));
    assert!(crate::canvas_nav_actions::drop_entity(&mut p.state, &mut p.app, crate::canvas_nav_actions::FIRST, right));
    assert_eq!(p.history(), (0, 0));
    p.click("CanvasBindFirstFocusableBtn");
    p.click("CanvasBindFirstFocusableBtn");
    assert_eq!(p.history(), (1, 0));
    assert_eq!([a, b].map(|e| canvas(&p, e).first_selected.target()), [Some(left), Some(right)]);
    assert_eq!(text(&p.tree(), "CanvasFirstSelected::value"), "—");
    p.click("CanvasClearFirstSelectedBtn");
    assert_eq!([a, b].map(|e| canvas(&p, e).first_selected), [Binding::Unassigned; 2]);
    assert_eq!(text(&p.tree(), "CanvasFirstSelected::value"), "None (Lazy Wake)");
    p.undo();
    assert_eq!([a, b].map(|e| canvas(&p, e).first_selected.target()), [Some(left), Some(right)]);
}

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
