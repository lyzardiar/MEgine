//! Verify Sprite Editor and Importer through the production UI tree, input and compositor.

use super::{Verification, find_named_rect};
use crate::game_input::GameViewportMetrics;
use crate::keyboard::EditorKeyInput;
use crate::sprite_importer::{physical_image_rect, preview_image_rect};
use crate::state::{ActiveModal, EditorLayout, FocusPanel};
use me_asset::{AssetMeta, ImporterKind, SpriteMode};
use me_ui::{DockNode, UiRect, UiTree, WidgetKind};
use std::fs;
use std::path::Path;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode, ModifiersState};

type VerifyResult = Result<(), Box<dyn std::error::Error>>;

pub(super) fn verify(output: &Path) -> VerifyResult {
    let root = output.join("project");
    let assets = root.join("assets");
    fs::create_dir_all(&assets)?;
    let a = assets.join("A.png");
    let b = assets.join("B.png");
    fixture(&a, "A")?;
    fixture(&b, "B")?;
    let meta = AssetMeta::sidecar_path(&a);
    let before = fs::read(&meta)?;
    let mut editor = Verification::with_dimensions(&root, [1600, 900])?;
    editor.state.show_activity_bar = false;
    editor.state.dock.set_split_ratio("r", 1.0 - 300.0 / (1600.0 - 4.0));
    set_dpi(&mut editor, 1.5);
    select(&mut editor, &a);
    verify_importer(&mut editor, output, &a)?;
    editor.click("SpriteEditorOpenBtn");
    let DockNode::Tabs { tabs, .. } = editor.state.dock.node_ref("r010").unwrap() else { panic!("central tabs missing") };
    assert!(["scene_view", "game_view", "sprite_editor"].into_iter().all(|id| tabs.iter().any(|tab| tab.id == id)));
    editor.click("SpriteSliceOneToOneBtn");
    let tree = editor.tree();
    verify_physical_preview(&mut editor, &tree, output, &a, true)?;
    assert_eq!(fs::read(&meta)?, before);
    verify_sizes_and_keys(&mut editor, output)?;
    verify_draft_navigation(&mut editor, &a, &b, &meta, &before)?;
    println!("Sprite slice UE: all layout, DPI, input and draft checks passed");
    Ok(())
}

fn fixture(path: &Path, name: &str) -> VerifyResult {
    let mut image = image::RgbaImage::new(48, 32);
    for y in 4..12 { for x in 32..40 { image.put_pixel(x, y, image::Rgba([255, 0, 0, 255])); } }
    image.save(path)?;
    let mut meta = AssetMeta::for_path(name, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.add_slice("Panel".into(), [3, 4, 16, 12])?;
    meta.sprite.slices[0].border = Some([2.0, 3.0, 4.0, 1.0]);
    meta.sprite.add_slice("Badge".into(), [8, 19, 12, 10])?;
    meta.write(path)?;
    Ok(())
}

fn set_dpi(editor: &mut Verification, dpi_scale: f32) {
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit: 4096, dpi_scale });
}

fn select(editor: &mut Verification, path: &Path) {
    editor.state.open_folder(path.parent().unwrap().to_owned());
    let index = editor.state.project_items().iter().position(|item| item.path == path).unwrap();
    editor.click(&format!("ProjItem_{index}"));
}

fn key(editor: &mut Verification, code: KeyCode, modifiers: ModifiersState) {
    editor.controls.modifiers = modifiers;
    for pressed in [true, false] {
        editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    }
    editor.controls.modifiers = ModifiersState::empty();
}

fn edit(editor: &mut Verification, id: &str, value: &str) {
    editor.click(id);
    editor.controls.handle_ime_commit(value, &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }

fn accessible(tree: &UiTree, id: &str, clip: &str) {
    let (r, c) = (rect(tree, id), rect(tree, clip));
    assert!(r.width > 6.0 && r.height > 8.0 && r.x >= c.x - 1.0 && r.y >= c.y - 1.0 && r.x + r.width <= c.x + c.width + 1.0 && r.y + r.height <= c.y + c.height + 1.0,
        "{id} {r:?} is outside {clip} {c:?}");
}

fn focus_through(editor: &mut Verification, name: &str) {
    for _ in 0..40 {
        let _ = editor.tree();
        if editor.state.sprite_focus.as_deref() == Some(name) { return; }
        key(editor, KeyCode::Tab, ModifiersState::empty());
    }
    panic!("Tab cannot reach {name}, last focus: {:?}", editor.state.sprite_focus);
}

fn verify_importer(editor: &mut Verification, output: &Path, source: &Path) -> VerifyResult {
    let tree = editor.tree();
    let inspector = rect(&tree, "SpriteImporter");
    assert!((inspector.width / 1.5 - 200.0).abs() < 1.0, "{inspector:?}");
    for id in ["SpriteImportApplyBtn", "SpriteImportRevertBtn", "SpriteEditorOpenBtn", "SpriteImportOneToOneBtn"] { accessible(&tree, id, "SpriteImporter"); }
    editor.click("SpriteImportOneToOneBtn");
    assert_eq!(editor.state.focus_panel, FocusPanel::SpriteImporter);
    let tree = editor.tree();
    verify_physical_preview(editor, &tree, output, source, false)?;
    focus_through(editor, "CanvasEdit_ImportPivotX");
    let tree = editor.tree();
    let (x, y) = (rect(&tree, "CanvasEdit_ImportPivotX"), rect(&tree, "CanvasEdit_ImportPivotY"));
    assert!((x.x - y.x).abs() < 1.0 && y.y > x.y + 40.0);
    assert!(rect(&tree, "ImportPivotXRow::lbl").y < x.y);
    assert!(x.width >= inspector.width * 0.85 && y.width >= inspector.width * 0.85, "{x:?}, {y:?}");
    key(editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.sprite_focus.as_deref(), Some("CanvasEdit_ImportPivotY"));
    accessible(&editor.tree(), "CanvasEdit_ImportPivotY", "SpriteImporterBody");
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.sprite_focus.as_deref(), Some("CanvasEdit_ImportPivotX"));
    accessible(&editor.tree(), "CanvasEdit_ImportPivotX", "SpriteImporterBody");
    editor.capture(&output.join("importer-200-focus.png"))?;
    let meta = AssetMeta::sidecar_path(source);
    let unchanged = fs::read(&meta)?;
    focus_through(editor, "CanvasEdit_ImportPpu");
    edit(editor, "CanvasEdit_ImportPpu", "0");
    let tree = editor.tree();
    assert!(tree.iter().any(|(_, node)| node.name == "SpriteImportApplyBtn" && matches!(node.kind, WidgetKind::Panel)));
    assert!(find_named_rect(&tree, "SpriteImportValidation").is_some());
    editor.click("SpriteImportApplyBtn");
    assert_eq!(fs::read(meta)?, unchanged);
    editor.click("SpriteImportRevertBtn");
    println!("Importer: {:.1} logical px at 150% DPI, stacked Pivot X/Y and Tab both directions passed", inspector.width / 1.5);
    Ok(())
}

fn verify_physical_preview(editor: &mut Verification, tree: &UiTree, output: &Path, source: &Path, slice: bool) -> VerifyResult {
    let id = if slice { "SpriteSliceCanvas" } else { "SpritePreviewBox" };
    let view = rect(tree, id);
    let [x, y, w, h] = physical_image_rect(&editor.state, source, [48, 32], [view.width, view.height], slice);
    let local = preview_image_rect(&editor.state, source, [48, 32], [view.width / 1.5, view.height / 1.5], slice);
    assert_eq!([w, h], [48.0, 32.0]);
    assert!((local[2] - 32.0).abs() < 1e-4 && (local[3] - 32.0 / 1.5).abs() < 1e-4);
    let shot = editor.capture(&output.join(if slice { "slice-dpi150.png" } else { "importer-dpi150.png" }))?;
    let ox = (view.x.round() + x) as u32;
    let oy = (view.y.round() + y) as u32;
    let y = oy + 8;
    let red = |x, y| shot.get_pixel(x, y).0 == [255, 0, 0, 255];
    let count = (ox + 25..ox + 46).filter(|&x| red(x, y)).count();
    assert_eq!(count, 8, "{id}: red strip must occupy eight physical pixels at {ox},{oy}");
    assert!(red(ox + 32, y) && red(ox + 39, y) && !red(ox + 31, y) && !red(ox + 40, y));
    let left = shot.get_pixel(ox + 20, oy + 28);
    let next = shot.get_pixel(ox + 20, oy + 16);
    assert_ne!(left, next, "{id} alpha must expose checkerboard");
    if slice {
        let target = tree.iter().map(|(_, node)| node).find(|node| node.name == "SpriteSliceCanvas::Rect").unwrap();
        assert!((target.computed_rect.x - (ox + 3) as f32).abs() <= 1.0);
        assert!((target.computed_rect.y - (oy + 4) as f32).abs() <= 1.0);
        let guides = tree.iter().filter(|(_, node)| node.name == "SpriteSliceCanvas::BorderV" || node.name == "SpriteSliceCanvas::BorderH").count();
        assert!(guides > 4);
    }
    let cursor = [ox as f32 + 24.0, oy as f32 + 17.0];
    editor.move_cursor(cursor);
    let tree = editor.tree();
    editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, 1.0), Some(&tree), &mut editor.state, &mut editor.app);
    let zoomed = physical_image_rect(&editor.state, source, [48, 32], [view.width, view.height], slice);
    let anchor = [(cursor[0] - view.x - zoomed[0]) * 48.0 / zoomed[2], (cursor[1] - view.y - zoomed[1]) * 32.0 / zoomed[3]];
    assert!((anchor[0] - 24.0).abs() < 0.01 && (anchor[1] - 17.0).abs() < 0.01);
    editor.controls.handle_mouse_button(MouseButton::Middle, ElementState::Pressed, &tree, &mut editor.state, &mut editor.app, None);
    editor.move_cursor([cursor[0] + 15.0, cursor[1] + 8.0]);
    let panned = physical_image_rect(&editor.state, source, [48, 32], [view.width, view.height], slice);
    assert!((panned[0] - zoomed[0] - 15.0).abs() < 0.01 && (panned[1] - zoomed[1] - 8.0).abs() < 0.01);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(physical_image_rect(&editor.state, source, [48, 32], [view.width, view.height], slice), zoomed);
    println!("{id}: 48 × 32 physical px, red 8 px, checkerboard, anchored zoom and live pan passed");
    Ok(())
}

fn verify_sizes_and_keys(editor: &mut Verification, output: &Path) -> VerifyResult {
    set_dpi(editor, 1.0);
    let tree = editor.tree();
    assert!(rect(&tree, "SpriteEditorPane").width >= 760.0);
    assert_eq!(rect(&tree, "SpriteSliceList").width, 160.0);
    assert_eq!(rect(&tree, "SpriteSliceProperties").width, 240.0);
    editor.click("SpriteSliceSearchInput");
    editor.controls.handle_ime_commit("badge", &mut editor.state);
    assert!(find_named_rect(&editor.tree(), "SpriteSliceSelect_1").is_none());
    editor.state.sprite_import.as_mut().unwrap().search.clear();
    key(editor, KeyCode::Escape, ModifiersState::empty());

    for (ratio, two) in [(0.57, true), (0.38, false)] {
        editor.state.dock.set_split_ratio("r", ratio);
        let tree = editor.tree();
        let panel = rect(&tree, "SpriteEditorPane");
        assert!(if two { (520.0..760.0).contains(&panel.width) } else { panel.width < 520.0 }, "{panel:?}");
        let canvas = rect(&tree, "SpriteSliceCanvas");
        let props = rect(&tree, "SpriteSliceProperties");
        assert!(props.y >= canvas.y + canvas.height - 1.0);
        let a = rect(&tree, "SpriteSlicePropertyColumn0");
        let b = rect(&tree, "SpriteSlicePropertyColumn1");
        assert_eq!(b.x > a.x, two);
        for id in ["SpriteSliceListPickBtn", "SpriteEditorApplyBtn", "SpriteEditorCancelBtn", "SpriteSourceSize", "SpriteSelectedSize"] {
            accessible(&tree, id, "SpriteEditorPane");
        }
        editor.click("SpriteSliceListPickBtn");
        key(editor, KeyCode::Tab, ModifiersState::empty());
        assert_eq!(editor.state.sprite_focus.as_deref(), Some("SpriteSliceCanvas"));
        key(editor, KeyCode::Tab, ModifiersState::SHIFT);
        assert_eq!(editor.state.sprite_focus.as_deref(), Some("SpriteSliceListPickBtn"));
        focus_through(editor, "CanvasEdit_SliceTop");
        accessible(&editor.tree(), "CanvasEdit_SliceTop", "SpriteSliceProperties");
        let grid = if two { "SpriteSliceGridBtn" } else { editor.click("SpriteSliceMoreBtn"); "SpriteSliceGridBtn" };
        editor.click(grid);
        focus_through(editor, "CanvasEdit_SliceCellW");
        key(editor, KeyCode::Tab, ModifiersState::empty());
        assert_eq!(editor.state.sprite_focus.as_deref(), Some("CanvasEdit_SliceCellH"));
        key(editor, KeyCode::Tab, ModifiersState::SHIFT);
        assert_eq!(editor.state.sprite_focus.as_deref(), Some("CanvasEdit_SliceCellW"));
        editor.capture(&output.join(if two { "slice-two-columns.png" } else { "slice-single-column.png" }))?;
        key(editor, KeyCode::Escape, ModifiersState::empty());
        assert!(editor.state.sprite_import.as_ref().unwrap().grid.is_none());
        println!("Slice {:.0} logical px: {} property columns, scroll-to-Top, grid Tab and Esc passed", panel.width, if two { 2 } else { 1 });
    }
    let before = editor.state.sprite_import.as_ref().unwrap().settings.clone();
    editor.click("SpriteSliceFitBtn");
    let view = rect(&editor.tree(), "SpriteSliceCanvas");
    let from = [view.x + view.width / 2.0, view.y + view.height / 2.0 - 6.0];
    editor.click("SpriteSliceCreateBtn");
    editor.pointer(from, ElementState::Pressed);
    let end = [from[0] + 18.0, from[1] + 18.0];
    editor.move_cursor(end);
    assert!(matches!(editor.controls.active_drag, Some(crate::controls::ActiveDrag::SpriteSlice(_))));
    key(editor, KeyCode::Escape, ModifiersState::empty());
    editor.pointer(end, ElementState::Released);
    assert_eq!(editor.state.sprite_import.as_ref().unwrap().settings, before);
    assert!(!editor.state.sprite_import.as_ref().unwrap().create_rect);
    editor.click("SpriteSliceCreateBtn");
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert!(!editor.state.sprite_import.as_ref().unwrap().create_rect);
    let tree = editor.tree();
    let guide = rect(&tree, "SpriteSliceCanvas::Rect");
    let origin = [guide.x + 0.5, guide.y + 0.5];
    editor.pointer(origin, ElementState::Pressed);
    editor.move_cursor([origin[0] + 16.0, origin[1] + 12.0]);
    assert!(editor.controls.active_drag.is_some());
    key(editor, KeyCode::Escape, ModifiersState::empty());
    editor.pointer([origin[0] + 16.0, origin[1] + 12.0], ElementState::Released);
    assert_eq!(editor.state.sprite_import.as_ref().unwrap().settings, before);
    println!("Esc: resized and created gestures canceled before commit; idle Create Rect and Grid also canceled");
    Ok(())
}

fn verify_draft_navigation(editor: &mut Verification, a: &Path, b: &Path, meta: &Path, before: &[u8]) -> VerifyResult {
    editor.state.apply_layout(EditorLayout::Default);
    editor.state.dock.set_split_ratio("r", 0.82);
    select(editor, a);
    editor.click("SpriteEditorOpenBtn");
    edit(editor, "CanvasEdit_SliceName", "Draft Panel");
    assert_eq!(fs::read(meta)?, before);
    select(editor, b);
    assert_eq!(editor.state.active_modal, ActiveModal::SpriteDraft);
    assert_eq!(editor.state.selected_asset.as_deref(), Some(a));
    editor.click("SpriteDraftStay");
    assert_eq!(editor.state.focus_panel, FocusPanel::SpriteEditor);
    assert_eq!(editor.state.sprite_focus.as_deref(), Some("CanvasEdit_SliceName"));
    assert_eq!(editor.state.sprite_import.as_ref().unwrap().settings.slices[0].name, "Draft Panel");
    select(editor, b);
    editor.click("SpriteDraftDiscard");
    assert_eq!(editor.state.selected_asset.as_deref(), Some(b));
    assert_eq!(fs::read(meta)?, before);

    select(editor, a);
    editor.click("SpriteEditorOpenBtn");
    edit(editor, "CanvasEdit_SliceName", "Committed Panel");
    editor.click("DockMenu_r010_2");
    editor.click("DockCtx_Close");
    assert_eq!(editor.state.active_modal, ActiveModal::SpriteDraft);
    editor.click("SpriteDraftApply");
    assert!(!editor.state.dock.is_tab_present("sprite_editor"));
    let committed = fs::read(meta)?;
    let saved = AssetMeta::read(a, "A", ImporterKind::Sprite)?;
    assert_eq!(saved.guid, AssetMeta::for_path("A", ImporterKind::Sprite).guid);
    assert_eq!(saved.sprite.slices[0].name, "Committed Panel");
    assert_eq!(saved.sprite.slices[0].id, 1);
    assert_eq!(saved.sprite.next_slice_id, 3);

    select(editor, a);
    editor.click("SpriteEditorOpenBtn");
    edit(editor, "CanvasEdit_SliceName", "Keep this draft");
    let mut external = committed.clone();
    external.extend_from_slice(b"\n");
    fs::write(meta, &external)?;
    editor.click("DockClose_r010_2");
    editor.click("SpriteDraftApply");
    assert_eq!(editor.state.active_modal, ActiveModal::SpriteDraft);
    assert!(editor.state.dock.is_tab_present("sprite_editor"));
    assert_eq!(editor.state.sprite_import.as_ref().unwrap().settings.slices[0].name, "Keep this draft");
    assert!(editor.state.sprite_import.as_ref().unwrap().error.as_deref().unwrap().contains("sidecar changed"));
    assert_eq!(fs::read(meta)?, external);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    edit(editor, "CanvasEdit_SliceRectW", "0");
    let tree = editor.tree();
    assert!(tree.iter().any(|(_, node)| node.name == "SpriteEditorApplyBtn" && matches!(node.kind, WidgetKind::Panel)));
    assert!(find_named_rect(&tree, "SpriteSliceValidation").is_some());
    editor.click("SpriteEditorApplyBtn");
    assert_eq!(fs::read(meta)?, external);
    println!("Draft actions: asset switch Stay/Discard, menu close Apply, click close conflict and invalid disabled checked; stable ID 1, next 3");
    Ok(())
}
