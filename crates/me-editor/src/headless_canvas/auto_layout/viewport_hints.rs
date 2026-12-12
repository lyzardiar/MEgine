//! Acceptance of Scene driven-position hints and Game camera recovery.

use super::scene_preview::{WINDOWS, bounds, fresh, near, project};
use super::*;
use crate::theme_ext::pk;
use me_base::{Vec2, Vec3};
use me_ecs::LocalTransform;
use me_render::{Camera3D, CameraProjection, ExtractedScene};
use me_ui::FontKind;

const BAR: &str = "scene_view::layout::position_hint_bar";
const TEXT: &str = "scene_view::layout::position_hint";
const LINE: &str = "scene_view::layout::position_hint::line_1";
const ANIMATION: &str = "Anim2dPreviewBanner_scene_view";
const SCENE_TOOLBARS: [&str; 2] = ["SceneToolsOverlay", "SceneViewOverlay"];
const TOOL_RAIL: &str = "SceneToolRail";
const FULL: &str = "Position driven by 'HeaderRow' — Reorder in Hierarchy or enable Ignore Layout";
const COMPACT: &str = "Position driven by 'HeaderRow' (Hierarchy / Ignore Layout)";
const WARNING: &str = "GameNoCameraWarning";
const CREATE: &str = "GameCreateCam2DBtn";

fn right(r: UiRect) -> f32 { r.x + r.width }
fn bottom(r: UiRect) -> f32 { r.y + r.height }

fn encloses(outer: UiRect, inner: UiRect) -> bool {
    inner.width > 0.0 && inner.height > 0.0 && inner.x >= outer.x - 0.5 && inner.y >= outer.y - 0.5
        && right(inner) <= right(outer) + 0.5 && bottom(inner) <= bottom(outer) + 0.5
}

fn overlap(a: UiRect, b: UiRect) -> bool {
    right(a).min(right(b)) > a.x.max(b.x) + 0.05 && bottom(a).min(bottom(b)) > a.y.max(b.y) + 0.05
}

fn text_fits(tree: &UiTree, id: &str) {
    let n = node(tree, id);
    let WidgetKind::Label { text, font_size } = &n.kind else { panic!("{id} must be text") };
    let width = crate::kit::measure(text, *font_size, n.style.font);
    assert!(width <= n.computed_rect.width + 1.0, "{id} text {text:?} needs {width:.1}px, has {:.1}px", n.computed_rect.width);
}

fn check_hint(tree: &UiTree, height: f32, expected: &str, context: &str) -> UiRect {
    let scene = bounds(tree, "scene_view");
    let bar = node(tree, BAR);
    let r = bar.computed_rect;
    assert!(matches!(bar.kind, WidgetKind::Panel) && bar.style.overlay, "{context} hint must be an overlay panel");
    assert_eq!(bar.style.fill_color, [0.09, 0.10, 0.13, 0.88], "{context} hint fill");
    assert_eq!(bar.style.border_color, [0.96, 0.65, 0.14, 0.45], "{context} hint border");
    assert_eq!((bar.style.border_width, bar.style.corner_radius, bar.style.pad), (1.0, 4.0, Some([8.0, 3.0, 8.0, 3.0])), "{context} hint chrome");
    let bar_id = tree.iter().find(|(_, n)| n.name == BAR).unwrap().0;
    assert_eq!(bar.parent.and_then(|id| tree.get(id)).map(|n| n.name.as_str()), Some("scene_view"), "{context} hint must route through Scene");
    near(r.height, height, context);
    near(r.x, scene.x + 8.0, context);
    near(bottom(r), bottom(scene) - 6.0, context);
    assert!(encloses(scene, r) && right(r) <= right(scene) - 7.5, "{context} hint escapes its Scene insets");
    if height == 34.0 { near(r.width, scene.width - 16.0, context); }
    assert_eq!(label(tree, TEXT), expected, "{context} hint copy");
    assert_eq!(find_named_rect(tree, LINE).is_some(), height == 34.0, "{context} hint wrap");
    for id in if height == 34.0 { &[TEXT, LINE][..] } else { &[TEXT][..] } {
        let n = node(tree, id);
        assert_eq!(n.parent, Some(bar_id), "{context} {id} outside hint bar");
        assert_eq!((n.style.text_color, n.style.font), (pk::WARN, FontKind::Sans), "{context} {id} WARN token/font");
        assert!(matches!(n.kind, WidgetKind::Label { font_size: 11.0, .. }), "{context} {id} hint font size");
        assert!(encloses(r, n.computed_rect), "{context} {id} escapes the bar");
        text_fits(tree, id);
    }
    let top_safe = if scene.width >= 580.0 { 44.0_f32 } else { 6.0 };
    let top_safe = if find_named_rect(tree, ANIMATION).is_some() { top_safe.max(38.0) } else { top_safe };
    assert!(r.y >= scene.y + top_safe + 29.5, "{context} hint encroaches on the tool safe area");
    for (_, other) in tree.iter() {
        let id = other.name.as_str();
        let guide = id.starts_with("scene_view::canvas::")
            || id.strip_prefix("scene_view::layout::").is_some_and(|suffix| suffix.parse::<u64>().is_ok());
        if guide || ["SceneToolsOverlay", "SceneViewOverlay", "SceneToolRail", ANIMATION].contains(&id) {
            assert!(!overlap(r, other.computed_rect), "{context} overlap with {id}");
            if guide { assert!(encloses(scene, other.computed_rect), "{context} guide {id} outside Scene"); }
        }
    }
    let [x, y] = center(r);
    assert_eq!(hover_name(tree, x, y), "scene_view", "{context} hint-center hover");
    r
}

fn check_preview_guides(tree: &UiTree, guide: &str, context: &str) {
    let banner = bounds(tree, ANIMATION);
    let scene = bounds(tree, "scene_view");
    assert!(encloses(scene, banner), "{context}: preview banner escaped Scene");
    assert!(encloses(scene, bounds(tree, guide)), "{context}: missing or clipped {guide}");
    for id in [guide, BAR, "SceneToolsOverlay", "SceneViewOverlay", "SceneToolRail"] {
        if let Some(rect) = find_named_rect(tree, id) {
            assert!(!overlap(banner, rect), "{context}: preview banner covers {id}");
        }
    }
    let exit = bounds(tree, "Btn_Tl2dExitPreview");
    assert!(encloses(banner, exit), "{context}: Exit Preview escaped its banner");
    let [x, y] = center(exit);
    assert_eq!(hover_name(tree, x, y), "Btn_Tl2dExitPreview", "{context}: Exit Preview hit");
}

fn check_scene_tools(tree: &UiTree, embedded: bool, context: &str) {
    let scene = bounds(tree, "scene_view");
    let host = if embedded { "scene_view" } else { TOOL_RAIL };
    let container = bounds(tree, host);
    if embedded {
        assert!(find_named_rect(tree, TOOL_RAIL).is_none(), "{context}: embedded Scene has an external tool rail");
    } else {
        assert!(bottom(container) <= scene.y + 0.5, "{context}: docked tools must sit above Scene");
    }
    let bars = SCENE_TOOLBARS.map(|id| {
        let bar = node(tree, id);
        assert_eq!(bar.parent.and_then(|parent| tree.get(parent)).map(|parent| parent.name.as_str()), Some(host), "{context}: {id} host");
        assert!(encloses(container, bar.computed_rect), "{context}: {id} escaped {host}: {:?} outside {container:?}", bar.computed_rect);
        bar.computed_rect
    });
    assert!(!overlap(bars[0], bars[1]), "{context}: Scene toolbars overlap: {bars:?}");
    println!("L15 {context}: Scene {:.0}x{:.0}, both toolbars in {host}", scene.width, scene.height);
}

fn widen_scene(editor: &mut Verification) {
    const EMBEDDED_SCENE_WIDTH: f32 = 900.0;
    editor.tree();
    let parent = editor.state.dock_split_rects.borrow().iter().find(|(path, _, _)| path == "r0").expect("TwoByThree horizontal split").2;
    let span = parent.width - crate::dock_host::DOCK_SPLIT_PX;
    editor.state.dock.set_split_ratio("r0", (EMBEDDED_SCENE_WIDTH + 0.25) / span);
    near(bounds(&editor.tree(), "scene_view").width, EMBEDDED_SCENE_WIDTH, "wide Scene splitter width");
}

fn shrink_scene(editor: &mut Verification, height: f32) {
    let tree = editor.tree();
    let vp = bounds(&tree, "scene_view");
    let [x, y] = center(bounds(&tree, "DockSplit_r00"));
    assert_eq!(hover_name(&tree, x, y), "DockSplit_r00", "Scene splitter must receive the drag");
    let parent = editor.state.dock_split_rects.borrow().iter().find(|(path, _, _)| path == "r00").unwrap().2;
    let ratio = editor.state.dock.get_split_ratio("r00").unwrap();
    let span = parent.height - crate::dock_host::DOCK_SPLIT_PX;
    let first = (span * ratio).floor().max(64.0);
    let drop_y = parent.y + (first + height - vp.height + 0.25) * parent.height / span;
    drag(editor, [x, y], [x, drop_y]);
    near(bounds(&editor.tree(), "scene_view").height, height, "Scene splitter height");
}

pub(super) fn position(editor: &mut Verification, _: &Path) -> VerifyResult {
    editor.dimensions = WINDOWS[0];
    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.state.scene_is_2d = true;
    editor.state.show_gizmos = true;
    editor.state.cam_distance = 5.0;
    editor.state.cam_target = Vec3::ZERO;
    sync(editor, WIDE);
    let spacer = select(editor, "SpacerFlex");
    key(editor, KeyCode::KeyT, ModifiersState::empty());
    assert!(editor.state.rect_tool, "T must enable RectTool");

    let default_ratio = editor.state.dock.get_split_ratio("r0").expect("TwoByThree horizontal split ratio");
    check_scene_tools(&editor.tree(), false, "default 1600x900 2D dock");
    widen_scene(editor);
    let tree = editor.tree();
    let scene = bounds(&tree, "scene_view");
    check_scene_tools(&tree, true, "wide Scene");
    let wide = check_hint(&tree, 20.0, FULL, "wide Scene");
    editor.state.sprite_drop_hint = true;
    let drop = bounds(&editor.tree(), BAR);
    near(wide.y - drop.y, 24.0, "hint must leave room for the sprite drop affordance");
    editor.state.sprite_drop_hint = false;
    let root = editor.entity("Canvas");
    let runtime = frame(editor);
    let size = runtime.layout(root).unwrap().logical_size.map(|axis| axis.round() as u32);
    let spacer_node = runtime.node(spacer).unwrap();
    let local = spacer_node.plane_from_local.transform_point2(Vec2::ZERO);
    let canvas = runtime.root(root).unwrap().local_rect;
    let pivot = project(editor, scene, size, [local.x - canvas.min[0], canvas.max[1] - local.y]);
    let [x, y] = center(wide);
    let scale = scene.height / 4.5;
    editor.state.cam_target += Vec3::new((pivot[0] - x) / scale, (y - 3.0 - pivot[1]) / scale, 0.0);
    let tree = editor.tree();
    let hint = check_hint(&tree, 20.0, FULL, "wide Scene with pivot behind the hint");
    let [x, y] = center(hint);
    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.click_position([x + 7.0, y + 3.0]);
    assert!(matches!(editor.state.focus_panel, FocusPanel::Scene), "the hint must route the click into Scene");
    assert_eq!(editor.state.selected, Some(spacer), "the hint must allow point selection of SpacerFlex");
    let old_pivot = rect(editor, spacer).pivot;
    let steps = history(editor).undo_len();
    drag(editor, [x, y - 3.0], [x + 4.0, y - 3.0]);
    assert_ne!(rect(editor, spacer).pivot, old_pivot, "the hint must allow a pivot drag");
    assert_eq!(history(editor).undo_len(), steps + 1, "hint-through pivot drag must be one transaction");
    undo(editor);

    // Position the canvas label where its unoccupied anchor falls inside the hint.
    let origin = project(editor, scene, size, [0.0, 0.0]);
    editor.state.cam_target += Vec3::new((origin[0] - hint.x - 4.0) / scale, (hint.y + 15.0 - origin[1]) / scale, 0.0);
    let canvas_label = format!("scene_view::canvas::{}", root.to_bits());
    editor.state.rect_tool = false;
    assert!(overlap(hint, bounds(&editor.tree(), &canvas_label)), "occupied test must collide with the canvas label before the hint appears");
    editor.state.rect_tool = true;
    let tree = editor.tree();
    check_hint(&tree, 20.0, FULL, "wide Scene occupied guide placement");
    assert!(bottom(bounds(&tree, &canvas_label)) <= hint.y + 0.05, "occupied hint should move the canvas label above it");

    editor.state.cam_target = Vec3::ZERO;
    assert!(crate::timeline_2d_actions::command("Btn_Tl2dCreateClip", &mut editor.state, &mut editor.app));
    assert!(crate::timeline_2d_actions::command("Btn_Tl2dTogglePreview", &mut editor.state, &mut editor.app));
    for (window, height) in [(WINDOWS[0], 20.0), (WINDOWS[2], 34.0)] {
        editor.dimensions = window;
        if window == WINDOWS[2] { editor.state.dock.set_split_ratio("r0", default_ratio); }
        let tree = editor.tree();
        let context = format!("{}x{} with Timeline", window[0], window[1]);
        check_scene_tools(&tree, window == WINDOWS[0], &context);
        check_hint(&tree, height, FULL, &context);
        check_preview_guides(&tree, &canvas_label, &context);
        let row = select(editor, "HeaderRow");
        check_preview_guides(&editor.tree(), &format!("scene_view::layout::{}", row.to_bits()), &context);
        select(editor, "SpacerFlex");
        println!("L15 {context}: guides, Scene tools and Exit Preview have separate bounds");
    }
    click(editor, "Btn_Tl2dExitPreview");
    assert!(editor.state.anim2d.preview.is_none());
    let tree = editor.tree();
    let scene = bounds(&tree, "scene_view");
    assert!(scene.width < 420.0 && scene.height >= 132.0, "narrow Scene did not enter the two-line range: {scene:?}");
    check_scene_tools(&tree, false, "narrow Scene");
    check_hint(&tree, 34.0, FULL, "narrow Scene");

    shrink_scene(editor, 110.0);
    check_hint(&editor.tree(), 20.0, COMPACT, "110px Scene without Timeline");
    assert!(crate::timeline_2d_actions::command("Btn_Tl2dTogglePreview", &mut editor.state, &mut editor.app));
    assert!(editor.state.anim2d.preview.is_some(), "Timeline 2D preview failed to start");
    let tree = editor.tree();
    assert!(encloses(bounds(&tree, "scene_view"), bounds(&tree, ANIMATION)), "Timeline banner escaped Scene");
    check_hint(&tree, 20.0, COMPACT, "110px Scene with Timeline");
    shrink_scene(editor, 72.0);
    let tree = editor.tree();
    assert!(find_named_rect(&tree, ANIMATION).is_some(), "72px degradation must exercise the Timeline safe area");
    for id in [BAR, TEXT, LINE] { assert!(find_named_rect(&tree, id).is_none(), "72px Scene with Timeline still displays {id}"); }
    assert!(label(&tree, "RectDrivenBanner").contains("Driven by 'HeaderRow'"), "Inspector lost its driven state during hint degradation");
    assert_eq!(label(&tree, "StatusMsg"), FULL, "StatusBar lost the driven operation during hint degradation");
    assert_eq!(node(&tree, "StatusMsg").style.text_color, pk::WARN);
    editor.state.anim2d.exit_preview();
    editor.dimensions = WINDOWS[0];
    editor.state.apply_layout(EditorLayout::TwoByThree);
    widen_scene(editor);
    shrink_scene(editor, 72.0);
    let tree = editor.tree();
    check_scene_tools(&tree, true, "72px wide Scene");
    assert!(find_named_rect(&tree, BAR).is_none(), "72px wide Scene with embedded tools still shows the hint");
    editor.state.set_rect_tool(false);
    assert_ne!(label(&editor.tree(), "StatusMsg"), FULL, "The driven hint must clear when Rect Tool is disabled");
    Ok(())
}

fn check_warning(tree: &UiTree, context: &str) -> UiRect {
    let pane = bounds(tree, "GamePane");
    let game = bounds(tree, "game_view");
    let warning = node(tree, WARNING);
    let r = warning.computed_rect;
    let button = bounds(tree, CREATE);
    near(r.height, 26.0, context);
    assert_eq!(warning.style.fill_color, [0.16, 0.13, 0.09, 1.0], "{context} warning fill");
    assert!(encloses(pane, r) && encloses(pane, game) && bottom(r) <= game.y + 0.5, "{context} compact warning or viewport escapes GamePane");
    assert_eq!(warning.parent.and_then(|id| tree.get(id)).map(|n| n.name.as_str()), Some("GamePane"), "{context} compact warning hierarchy");
    near(r.y, bottom(bounds(tree, "GameBar::line")), context);
    assert!(encloses(r, button), "{context} create camera button clipped by warning");
    near(button.height, 20.0, context);
    let (title, action) = if pane.width >= 460.0 { ("Overlay UI active · No scene camera for world layers", "+ Create 2D Camera") }
        else { ("Overlay active · No camera", "+ Create 2D Camera") };
    assert_eq!(label(tree, "GameNoCameraTitle"), title, "{context} compact title");
    assert_eq!(label(tree, "GameCreateCam2DBtn::lbl"), action, "{context} compact action");
    assert_eq!(node(tree, "GameNoCameraIcon").style.text_color, pk::WARN, "{context} icon token");
    assert_eq!(node(tree, "GameCreateCam2DBtn::lbl").style.text_color, pk::WARN, "{context} action token");
    text_fits(tree, "GameNoCameraTitle");
    text_fits(tree, "GameCreateCam2DBtn::lbl");
    let [x, y] = center(button);
    assert_eq!(hover_name(tree, x, y), CREATE, "{context} create button hover");
    game
}

fn active_camera(editor: &mut Verification, camera_entity: Entity, before: UiRect, context: &str) {
    let camera = editor.app.world.get::<Camera3D>(camera_entity).expect("Main Camera 2D component");
    assert!(camera.active && camera.projection == CameraProjection::Orthographic && camera.orthographic_size == 5.0, "{context} Camera2D settings");
    assert!(crate::state::EditorState::is_entity_active(&editor.app, camera_entity), "{context} inactive Camera2D entity");
    assert_eq!(editor.app.world.get::<LocalTransform>(camera_entity).unwrap().translation, [0.0, 0.0, 10.0], "{context} Camera2D pose");
    assert!(editor.app.world.resource::<ExtractedScene>().active_camera.is_some(), "{context} camera was not extracted that frame");
    let tree = editor.tree();
    assert!(find_named_rect(&tree, WARNING).is_none(), "{context} warning survived Camera2D");
    let after = bounds(&tree, "game_view");
    near(after.height - before.height, 26.0, context);
    near(before.y - after.y, 26.0, context);
    near(bottom(before), bottom(after), context);
}

pub(super) fn camera(editor: &mut Verification, output: &Path) -> VerifyResult {
    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.state.game_aspect = GameAspect::Free;
    for dimensions in WINDOWS {
        editor.dimensions = dimensions;
        let context = format!("{dimensions:?} pure Overlay");
        assert!(editor.app.world.resource::<ExtractedScene>().active_camera.is_none(), "{context} fixture already has a camera");
        check_warning(&editor.tree(), &context);
    }
    let context = "880×640 after Create 2D Camera";
    let tree = editor.tree();
    let game_before = bounds(&tree, "game_view");
    let steps = history(editor).undo_len();
    click_presented(editor, &tree, CREATE);
    assert_eq!(history(editor).undo_len(), steps + 1, "camera creation must be a single undo transaction");
    let camera = editor.entity("Main Camera 2D");
    assert_eq!(editor.state.selected, Some(camera), "new Camera2D must be selected");
    active_camera(editor, camera, game_before, context);
    undo(editor);
    assert_eq!(editor.app.world.query::<&Camera3D>().iter(&editor.app.world).count(), 0, "Ctrl+Z must remove the camera");
    assert_eq!(history(editor).undo_len(), steps, "Ctrl+Z camera transaction");
    let restored = check_warning(&editor.tree(), "880×640 Ctrl+Z");
    near(restored.y, game_before.y, "Ctrl+Z Game top");
    near(restored.height, game_before.height, "Ctrl+Z Game height");
    redo(editor);
    assert_eq!(history(editor).undo_len(), steps + 1, "Ctrl+Y camera transaction");
    assert_eq!(editor.app.world.query::<&Camera3D>().iter(&editor.app.world).count(), 1, "Ctrl+Y must restore exactly one camera");
    let camera = editor.entity("Main Camera 2D");
    active_camera(editor, camera, game_before, "880×640 Ctrl+Y");

    let mut empty = fresh(editor, output)?;
    empty.state.apply_layout(EditorLayout::TwoByThree);
    empty.state.game_aspect = GameAspect::Free;
    let mut scene = empty.snapshot();
    scene.entities.clear();
    me_scene::restore_scene_snapshot(&mut empty.app.world, &scene);
    empty.app.tick_edit_only();
    for dimensions in WINDOWS {
        empty.dimensions = dimensions;
        let tree = empty.tree();
        let warning = node(&tree, WARNING);
        let r = warning.computed_rect;
        let stage = bounds(&tree, "GameViewportStage");
        let [x, y] = center(stage);
        near(r.height, 76.0, "empty Game warning height");
        let [warning_x, warning_y] = center(r);
        assert!((warning_x - x).abs() <= 0.5 && (warning_y - y).abs() <= 0.5, "{dimensions:?} empty warning must be centered: {r:?} in {stage:?}");
        assert!(warning.style.overlay && encloses(stage, r), "{dimensions:?} empty warning must float inside its stage");
        assert_eq!(label(&tree, "GameNoCameraTitle"), "Display 1 — No cameras rendering", "{dimensions:?} empty title");
        assert_eq!(label(&tree, "GameNoCameraHelp"), "Add or activate a Camera to render this view", "{dimensions:?} empty help");
        let button = bounds(&tree, CREATE);
        assert!(encloses(r, button), "{dimensions:?} empty dialog create button clipped");
        let [x, y] = center(button);
        assert_eq!(hover_name(&tree, x, y), CREATE, "{dimensions:?} empty create button hover");
    }
    Ok(())
}
