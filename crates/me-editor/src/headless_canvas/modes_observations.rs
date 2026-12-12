//! Offscreen checks for the Canvas editor review fixes.

use super::{Verification, VerifyResult, canvas, center, edit_components, field, find_named_rect, game, hover_name, inspector_click, key, rect, select, show};
use crate::state::EditorLayout;
use crate::theme_ext::pk;
use me_ecs::{Entity, LocalTransform};
use me_render::{Camera3D, PixelPerfectCamera2D};
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{RuntimeCanvasCameraBinding as Binding, SceneOp, TransactionBatch, UiImage};
use me_ui::{FontKind, UiRect, UiTree, WidgetKind};
use std::path::Path;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn labels(editor: &mut Verification, output: &Path) -> VerifyResult {
    let near = editor.entity("WorldNear");
    let back = editor.entity("WorldBack");
    let center_root = editor.entity("WorldCenter");
    let overlay = editor.entity("OverlayCanvas");
    let camera_canvas = editor.entity("CameraCanvas");
    let roots = [near, back, center_root, overlay, camera_canvas];
    let original = *editor.app.world.get::<LocalTransform>(center_root).unwrap();
    let aligned = *editor.app.world.get::<LocalTransform>(near).unwrap();
    editor.state.commit_tx(&mut editor.app, TransactionBatch {
        label: "Align Canvas Roots".into(),
        ops: vec![SceneOp::SetTransform { entity_bits: center_root.to_bits(), translation: [-3.0, 0.0, 1.0], rotation: aligned.rotation, scale: original.scale }],
    }).expect("move WorldCenter");
    select(editor, "OuterClip");
    let tree = editor.tree();
    assert_labels(&tree, &roots);
    for entity in roots {
        let node = tree.iter().find(|(_, n)| n.name == label_id(entity)).unwrap().1;
        assert_eq!(node.style.text_color, if entity == near { pk::RECT_OUTLINE } else { pk::IC_CANVAS });
        assert_eq!(node.style.font, if entity == near { FontKind::SansSemibold } else { FontKind::Sans });
    }
    let world_labels = [near, back, center_root].map(|entity| find_named_rect(&tree, &label_id(entity)).unwrap());
    assert!(world_labels.iter().all(|r| (r.x - world_labels[0].x).abs() < 0.5), "{world_labels:?}");
    editor.capture(&output.join("scene-root-labels.png"))?;

    let mut camera = canvas(editor, "CameraCanvas");
    camera.camera_binding = Binding::Unassigned;
    edit_components(&mut editor.state, &mut editor.app, camera_canvas, "Unbind Camera Canvas", [Edit::Canvas(Some(camera))]);
    select(editor, "CameraCanvas");
    let tree = editor.tree();
    assert_labels(&tree, &roots);
    assert!(label_text(&tree, &label_id(camera_canvas)).contains("CameraRequired"));
    editor.capture(&output.join("scene-root-labels-invalid.png"))?;
    for _ in 0..2 { key(editor, KeyCode::KeyZ, ModifiersState::CONTROL); }
    assert_eq!(editor.app.world.get::<LocalTransform>(center_root).unwrap().translation, original.translation);
    assert!(canvas(editor, "CameraCanvas").camera_binding.target().is_some());
    println!("M13 five labels within Scene safe bounds, three co-located World roots, selection and invalid root");
    Ok(())
}

fn label_id(entity: Entity) -> String { format!("scene_view::canvas::{}", entity.to_bits()) }

fn assert_labels(tree: &UiTree, roots: &[Entity]) {
    let scene = find_named_rect(tree, "scene_view").unwrap();
    let rects: Vec<_> = tree.iter().filter(|(_, node)| node.name.starts_with("scene_view::canvas::")).map(|(_, node)| node.computed_rect).collect();
    assert_eq!(rects.len(), roots.len());
    assert!(roots.iter().all(|&entity| show(tree, &label_id(entity))));
    for (i, r) in rects.iter().enumerate() {
        assert!(r.x >= scene.x + 3.99 && r.y >= scene.y + 3.99);
        assert!(right(*r) <= right(scene) - 3.99 && r.y + r.height <= scene.y + scene.height - 3.99);
        for s in &rects[..i] {
            assert!(right(*r) <= s.x + 0.01 || right(*s) <= r.x + 0.01 || (r.y - s.y).abs() >= 13.99, "overlapping {r:?} and {s:?}");
        }
    }
}

pub(super) fn toolbar(editor: &mut Verification, output: &Path) -> VerifyResult {
    let main = editor.entity("MainCamera");
    let missing = editor.entity("CameraCanvas");
    let original = *editor.app.world.get::<Camera3D>(main).unwrap();
    for pixel in [false, true] {
        editor.app.world.get_mut::<Camera3D>(main).unwrap().pixel_perfect_2d = pixel.then_some(PixelPerfectCamera2D::default());
        editor.state.sync_game_slot(&mut editor.app, game::slot([1280, 720]));
        for ([w, h], layout, name) in [
            ([1024, 720], EditorLayout::Default, "default"), ([1024, 720], EditorLayout::TwoByThree, "2by3"),
            ([880, 640], EditorLayout::Default, "default"), ([880, 640], EditorLayout::TwoByThree, "2by3"),
        ] {
            editor.dimensions = [w, h];
            editor.state.apply_layout(layout);
            editor.state.open_dock_panel("game_view", "Game", &["scene_view"]);
            let tree = editor.tree();
            let toolbar = check_toolbar(&tree, true);
            let diag = find_named_rect(&tree, "GameCanvasDiagBtn").unwrap();
            let gizmos = find_named_rect(&tree, "GameGizmosBtn").unwrap();
            let old_gizmos = editor.state.game_show_gizmos;
            editor.click_position(center(gizmos));
            assert_ne!(editor.state.game_show_gizmos, old_gizmos);
            editor.click("GameGizmosBtn");
            editor.click_position(center(diag));
            assert_eq!(editor.state.selected, Some(missing));
            assert!(show(&editor.tree(), "CanvasStatusBanner"));
            capture(editor, output, &format!("toolbar-{w}x{h}-{name}-{}", if pixel { "pixel" } else { "hidden" }))?;
            println!("M14 {w}x{h} {name}, Pixel Perfect={pixel}, toolbar {:.1}px, Gizmos right margin {:.1}px", toolbar.width, right(toolbar) - right(gizmos));
        }
        for width in [249.0, 250.0, 359.0, 360.0, 379.0, 380.0, 439.0, 440.0, 442.0, 479.0, 480.0, 559.0, 560.0, 639.0, 640.0, 719.0, 720.0] {
            let mut tree = UiTree::new();
            let pane = crate::viewport_tabs::build_game_pane(&mut tree, &mut editor.app, &editor.state, width, 420.0);
            tree.set_root(pane);
            tree.compute_layout(width, 420.0);
            let toolbar = check_toolbar(&tree, true);
            let compact = !show(&tree, "GameDisplayLbl");
            let gap = if width < 250.0 && pixel { 3.0 } else if width < 360.0 { 4.0 } else if width < 440.0 { 5.0 } else { 6.0 };
            let padding = if width < 250.0 && pixel { 12.0 } else { 16.0 };
            let locale = find_named_rect(&tree, if width >= 560.0 { "GameLocalePreview" } else { "GameLocalePreviewBtn" }).unwrap().width;
            let full_width = padding + 8.0 * gap + crate::kit::text_btn_width("Camera", false, true)
                + find_named_rect(&tree, "GameAspectBtn").unwrap().width + locale
                + ["Maximize On Play", "Mute Audio", "Stats", "Gizmos"].into_iter().map(|s| crate::kit::text_btn_width(s, false, false)).sum::<f32>()
                + crate::kit::text_btn_width("⚠ 1 Canvas Hidden", false, false);
            assert_eq!(compact, width < 720.0 || width < full_width, "display at {width}px, Pixel Perfect={pixel}");
            let expected_diag = if width < 440.0 { "⚠ 1" } else if compact { "⚠ 1 Hidden" } else { "⚠ 1 Canvas Hidden" };
            assert_eq!(label_text(&tree, "GameCanvasDiagBtn::lbl"), expected_diag, "diagnostic at {width}px, Pixel Perfect={pixel}");
            assert_eq!(show(&tree, "GamePixelPerfectStatus"), pixel && width >= 380.0, "pixel status at {width}px");
            let gizmos = find_named_rect(&tree, "GameGizmosBtn").unwrap();
            println!("M14 exact width {width:.0}px, Pixel Perfect={pixel}, Gizmos right margin {:.1}px", right(toolbar) - right(gizmos));
        }
        check_narrow_mute(editor, main, missing, pixel);
    }
    *editor.app.world.get_mut::<Camera3D>(main).unwrap() = original;
    editor.state.sync_game_slot(&mut editor.app, game::slot([1280, 720]));
    println!("M14 layout, width thresholds and center hits passed");
    Ok(())
}

fn check_narrow_mute(editor: &mut Verification, camera: Entity, canvas: Entity, pixel: bool) {
    let missing = editor.app.world.get::<me_scene::UiCanvas>(canvas).unwrap().camera_binding;
    let live = Binding::Entity { entity: camera, stable_id: me_scene::scene_record_id(&editor.app.world, camera).unwrap() };
    let engine_muted = |editor: &Verification| editor.app.world.get_non_send::<me_audio::AudioEngine>().unwrap().editor_mute();
    for width in [200, 220, 359] {
        for has_diagnostic in [false, true] {
            editor.app.world.get_mut::<me_scene::UiCanvas>(canvas).unwrap().camera_binding = if has_diagnostic { missing } else { live };
            editor.state.sync_game_slot(&mut editor.app, game::slot([width, 391]));
            let width = width as f32;
            let mut tree = UiTree::new();
            let pane = crate::viewport_tabs::build_game_pane(&mut tree, &mut editor.app, &editor.state, width, 420.0);
            tree.set_root(pane);
            tree.compute_layout(width, 420.0);
            let toolbar = check_toolbar(&tree, has_diagnostic);
            let mute = find_named_rect(&tree, "GameMuteBtn").unwrap();
            assert_eq!([mute.width, mute.height], [22.0, 22.0]);
            let (_, bell) = tree.iter().find(|(_, node)| node.name == "GameMuteBtn::ic").unwrap();
            assert!(matches!(bell.kind, WidgetKind::Icon { glyph, .. } if glyph == me_ui::icons::lucide::BELL));
            assert_eq!(bell.style.text_color, if has_diagnostic { pk::PINK } else { pk::TEXT });
            assert_eq!(editor.state.game_mute_audio, has_diagnostic);
            assert_eq!(engine_muted(editor), has_diagnostic);
            let [x, y] = center(mute);
            editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
            for action in [ElementState::Pressed, ElementState::Released] {
                editor.controls.handle_mouse_button(MouseButton::Left, action, &tree, &mut editor.state, &mut editor.app, None);
            }
            assert_eq!(editor.state.game_mute_audio, !has_diagnostic);
            assert_eq!(engine_muted(editor), !has_diagnostic);
            let gizmos = find_named_rect(&tree, "GameGizmosBtn").unwrap();
            println!("M14 AUD-12 {width:.0}px, Pixel Perfect={pixel}, Canvas diagnostic={has_diagnostic}, Gizmos right margin {:.1}px, Mute 22x22 center click {}", right(toolbar) - right(gizmos), if has_diagnostic { "unmuted" } else { "muted" });
        }
    }
}

fn check_toolbar(tree: &UiTree, has_diagnostic: bool) -> UiRect {
    let (_, bar) = tree.iter().find(|(_, node)| node.name == "GameToolbar").unwrap();
    let mut edge = bar.computed_rect.x;
    for item in &bar.children {
        let rect = tree.get(*item).unwrap().computed_rect;
        assert!(rect.x + 0.01 >= edge, "toolbar overlap at {rect:?}");
        edge = right(rect);
    }
    let di = find_named_rect(tree, "GameCanvasDiagBtn");
    assert_eq!(di.is_some(), has_diagnostic);
    if let Some(di) = di { assert!(di.y + di.height <= find_named_rect(tree, "game_view").unwrap().y); }
    let gizmos = find_named_rect(tree, "GameGizmosBtn").unwrap();
    assert!(right(gizmos) <= right(bar.computed_rect) - 5.99, "toolbar {:?}, Gizmos {gizmos:?}", bar.computed_rect);
    let mute = find_named_rect(tree, "GameMuteBtn").unwrap();
    for (id, rect) in [("GameGizmosBtn", gizmos), ("GameMuteBtn", mute)].into_iter().chain(di.map(|rect| ("GameCanvasDiagBtn", rect))) {
        let [x, y] = center(rect);
        assert_eq!(hover_name(tree, x, y), id, "toolbar {:?}, {id} center ({x}, {y})", bar.computed_rect);
    }
    bar.computed_rect
}

pub(super) fn clip_hints(editor: &mut Verification, output: &Path) -> VerifyResult {
    editor.dimensions = [880, 640];
    editor.state.apply_layout(EditorLayout::Default);
    let root = select(editor, "WorldCenter");
    let initial = rect(editor, root);
    assert!(editor.app.world.get::<UiImage>(root).is_none());
    edit_components(&mut editor.state, &mut editor.app, root, "Add UiImage Fixture", [Edit::Image(Some(UiImage::default()))]);
    check_clip_hints(&editor.tree(), false, false);
    inspector_click(editor, "UiImgClipToggle");
    check_clip_hints(&editor.tree(), true, false);
    field(editor, "RectWidth", "0");
    check_clip_hints(&editor.tree(), true, true);
    inspector_click(editor, "UiImgClipToggle");
    check_clip_hints(&editor.tree(), false, false);
    inspector_click(editor, "UiImgClipToggle");
    let tree = editor.tree();
    let pane = find_named_rect(&tree, "InspectorBody").unwrap();
    assert!((200.0..=225.0).contains(&pane.width), "Inspector {:.1}px", pane.width);
    editor.move_cursor(center(pane));
    editor.controls.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, -10.0), Some(&tree), &mut editor.state, &mut editor.app);
    let tree = editor.tree();
    let zero = find_named_rect(&tree, "UiImageZeroClipWarn").unwrap();
    assert!(zero.y >= pane.y && zero.y + zero.height <= pane.y + pane.height);
    capture(editor, output, "inspector-880x640-clip-hints")?;
    field(editor, "RectWidth", "200");
    check_clip_hints(&editor.tree(), true, false);
    let child = select(editor, "OuterClip");
    let child_initial = rect(editor, child);
    field(editor, "RectHeight", "0");
    check_clip_hints(&editor.tree(), false, true);
    inspector_click(editor, "UiImgClipToggle");
    check_clip_hints(&editor.tree(), false, false);
    for _ in 0..8 { key(editor, KeyCode::KeyZ, ModifiersState::CONTROL); }
    assert_eq!(rect(editor, child), child_initial);
    assert_eq!(rect(editor, root), initial);
    assert!(editor.app.world.get::<UiImage>(root).is_none());
    println!("M15 Inspector {:.1}px, World and child clip truth table, wrapped rows, scroll and Undo", pane.width);
    Ok(())
}

fn check_clip_hints(tree: &UiTree, world: bool, zero: bool) {
    let world_id = "UiImageWorldRootClipHint";
    let zero_id = "UiImageZeroClipWarn";
    assert_eq!(show(tree, world_id), world);
    assert_eq!(show(tree, zero_id), zero);
    let body = find_named_rect(tree, "Fold_UiImageBody").unwrap();
    for (id, expected, visible) in [(world_id, "World root boundary clipping enabled", world), (zero_id, "⚠ Zero-size clip hides all descendants", zero)] {
        if !visible { continue; }
        let mut lines: Vec<_> = tree.iter().filter(|(_, n)| n.name.starts_with(id)).map(|(_, node)| node).collect();
        lines.sort_by(|a, b| a.computed_rect.y.total_cmp(&b.computed_rect.y));
        let text: Vec<_> = lines.into_iter().map(|node| {
            assert!(right(node.computed_rect) <= right(body) + 0.5);
            let WidgetKind::Label { text, .. } = &node.kind else { unreachable!() };
            text.as_str()
        }).collect();
        assert_eq!(text.join(" "), expected);
    }
    if world && zero { assert!(find_named_rect(tree, world_id).unwrap().y < find_named_rect(tree, zero_id).unwrap().y); }
}

fn label_text<'a>(tree: &'a UiTree, id: &str) -> &'a str {
    let node = tree.iter().find(|(_, node)| node.name == id).unwrap_or_else(|| panic!("missing {id}")).1;
    let WidgetKind::Label { text, .. } = &node.kind else { panic!("{id} is not a label") };
    text
}

fn right(rect: UiRect) -> f32 { rect.x + rect.width }

fn capture(editor: &mut Verification, output: &Path, name: &str) -> VerifyResult {
    let [w, h] = editor.dimensions;
    let target = me_gpu::OffscreenCaptureTarget::new(&editor.gpu, w, h);
    let tree = editor.tree();
    editor.capture_tree(&tree, Some((&target, [w, h])), &output.join(format!("{name}.png")))?;
    Ok(())
}
