use super::{ATLAS, MAIN, PACK, PANEL, Verification, VerifyResult, open_scene, select_entity};
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, FocusPanel, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree, WidgetKind};
use std::path::Path;
use winit::event::{ElementState, MouseScrollDelta};
use winit::keyboard::{KeyCode, ModifiersState};

fn verify(editor: &mut Verification, project: &Path) {
    for (layout, label) in [(EditorLayout::Default, "Default"), (EditorLayout::TwoByThree, "2 by 3")] {
        for size in [[1600, 900], [1024, 720], [880, 640]] {
            editor.dimensions = size;
            editor.state.apply_layout(layout);
            editor.state.focus_panel = FocusPanel::Project;
            crate::control_actions::inspect_asset(&mut editor.state, project.join(ATLAS));
            let tree = editor.tree();
            let inspector = rect(&tree, "SpriteAtlasInspector");
            let atlas = ["SpriteAtlasAddBtn", "SpriteAtlasApplyBtn", "SpriteAtlasPackBtn"];
            check_width(&tree, inspector, &atlas);
            check_hit(&tree, inspector, atlas[0]);
            editor.state.focus_panel = FocusPanel::Project;
            crate::control_actions::inspect_asset(&mut editor.state, project.join(PANEL));
            editor.click("SpriteEditorOpenBtn");
            let tree = editor.tree();
            let pane = rect(&tree, "SpriteEditorPane");
            let canvas = rect(&tree, "SpriteSliceCanvas");
            let props = rect(&tree, "SpriteSliceProperties");
            for id in ["SpriteEditorApplyBtn", "SpriteEditorCancelBtn"] { check_hit(&tree, pane, id); }
            if pane.width >= 760.0 {
                assert_eq!(rect(&tree, "SpriteSliceList").width, 160.0);
                assert_eq!(props.width, 240.0);
                assert!(find_named_rect(&tree, "SpriteSliceListPickBtn").is_none());
                assert!(props.x >= canvas.x + canvas.width - 0.5);
            } else {
                check_hit(&tree, pane, "SpriteSliceListPickBtn");
                assert!(find_named_rect(&tree, "SpriteSliceList").is_none());
                assert!(props.y >= canvas.y + canvas.height - 0.5);
                assert_eq!(find_named_rect(&tree, "SpriteSliceMoreBtn").is_some(), pane.width < 520.0);
                let x = rect(&tree, "CanvasEdit_SliceRectX");
                let y = rect(&tree, "CanvasEdit_SliceRectY");
                assert_eq!((x.y - y.y).abs() < 0.5, pane.width >= 520.0);
            }
            println!("L1 {label} {}x{} Inspector={:.0}x{:.0} SpriteEditor={:.0}x{:.0} Canvas={:.0}x{:.0} Props={:.0}x{:.0}",
                size[0], size[1], inspector.width, inspector.height, pane.width, pane.height, canvas.width, canvas.height, props.width, props.height);
            editor.click("SpriteEditorCancelBtn");
        }
    }
    extreme(editor, project);
}

fn extreme(editor: &mut Verification, project: &Path) {
    editor.dimensions = [880, 640];
    editor.state.show_activity_bar = false;
    let tab = |name: &str| DockTab::new(name, name, true);
    let tabs = |names: &[&str]| Box::new(DockNode::Tabs { tabs: names.iter().map(|name| tab(name)).collect(), active: 0 });
    editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: 479.1 / 877.0, first: tabs(&["scene_view", "game_view"]),
        second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: 195.1 / 395.0, first: tabs(&["hierarchy", "project"]), second: tabs(&["inspector"]) }) };

    let atlas = project.join(ATLAS);
    editor.state.selected_asset = Some(atlas.clone());
    editor.state.focus_panel = FocusPanel::Project;
    crate::sprite_atlas_ui::inspect(&mut editor.state, &atlas);
    for i in 0..8 {
        let path = format!("assets/long/folder-{i}-with-a-long-readable-name");
        std::fs::create_dir_all(project.join(&path)).unwrap();
        assert!(crate::sprite_atlas_ui::add_entry(&mut editor.state, me_asset::SpriteAtlasEntry::Folder { path }));
    }
    let tree = editor.tree();
    let inspector = rect(&tree, "SpriteAtlasInspector");
    assert_eq!(inspector.width, 200.0);
    let settings = ["SpriteAtlasSizePickBtn", "CanvasEdit_AtlasPadding", "SpriteAtlasAddBtn", "SpriteAtlasMemberMenu_0", "SpriteAtlasFold_0"];
    let actions = ["SpriteAtlasRevertBtn", "SpriteAtlasApplyBtn", "SpriteAtlasPackBtn"];
    check_width(&tree, inspector, &settings);
    check_width(&tree, inspector, &actions);
    let [x, y] = center(check_hit(&tree, inspector, "SpriteAtlasMemberMenu_1"));
    editor.move_cursor([x, y]);
    editor.state.hovered = hover_name(&tree, x, y);
    let hint = editor.tree().iter().filter_map(|(_, node)| {
        if let WidgetKind::Label { text, .. } = &node.kind && (node.name.starts_with("SpriteAuthoringHint::text") || node.name.starts_with("AtlasMemberTooltip::")) { Some(text.clone()) } else { None }
    }).collect::<Vec<_>>().join(" ");
    assert!(hint.contains("Folder · folder-0-with-a-long-readable-name") && hint.contains("assets/long/folder-0-with-a-long-readable-name"), "{hint}");
    editor.state.hovered.clear();
    let mut visited = std::collections::BTreeSet::new();
    let mut forward = 0;
    let mut last = String::new();
    for _ in 0..70 {
        key(editor, KeyCode::Tab, ModifiersState::empty(), None);
        let target = editor.state.sprite_ui.target.clone().unwrap();
        if !visited.insert(target.clone()) { break; }
        focused(editor, inspector, &target);
        forward += 1;
        last = target;
    }
    for id in settings.into_iter().chain(actions) { assert!(visited.contains(id), "unreachable {id}"); }
    key(editor, KeyCode::Tab, ModifiersState::SHIFT, None);
    assert_eq!(editor.state.sprite_ui.target.as_deref(), Some(last.as_str()));
    let reverse = editor.state.sprite_ui.target.clone().unwrap();
    focused(editor, inspector, &reverse);
    let mut external = std::fs::read_to_string(&atlas).unwrap();
    external.push_str("\n// External edit for L1 replay\n");
    std::fs::write(&atlas, external).unwrap();
    wheel(editor, inspector, -40.0);
    check_hit(&editor.tree(), inspector, "SpriteAtlasApplyBtn");
    editor.click("SpriteAtlasApplyBtn");
    wheel(editor, inspector, -40.0);
    let reason = editor.state.sprite_atlas.as_ref().unwrap().leave_error().unwrap();
    assert!(reason.contains("changed on disk"), "{reason}");
    let lines = check_error(&editor.tree(), inspector, "AtlasError", &format!("\u{26a0} {reason}"));

    editor.state.selected_asset = Some(project.join(PANEL));
    editor.state.insp_scroll = 0.0;
    editor.state.focus_panel = FocusPanel::Project;
    let tree = editor.tree();
    let importer = rect(&tree, "SpriteImporter");
    assert_eq!(importer.width, 200.0);
    let ppu = rect(&tree, "CanvasEdit_ImportPpu");
    assert!(rect(&tree, "ImportPpuRow::lbl").y < ppu.y);
    assert!(rect(&tree, "CanvasEdit_ImportPivotX").y < rect(&tree, "CanvasEdit_ImportPivotY").y);
    check_hit(&tree, importer, "SpriteEditorOpenBtn");
    editor.click("SpriteEditorOpenBtn");
    let tree = editor.tree();
    let pane = rect(&tree, "SpriteEditorPane");
    assert_eq!(pane.width, 479.0);
    boundaries(editor);
    let props = rect(&tree, "SpriteSliceProperties");
    let [apply, cancel] = ["SpriteEditorApplyBtn", "SpriteEditorCancelBtn"].map(|id| check_hit(&tree, pane, id));
    for expected in ["SpriteEditorApplyBtn", "SpriteEditorCancelBtn", "SpriteSliceListPickBtn", "SpriteSliceFitBtn", "SpriteSliceOneToOneBtn", "SpriteSliceMoreBtn"] {
        key(editor, KeyCode::Tab, ModifiersState::empty(), None);
        focused(editor, pane, expected);
    }
    key(editor, KeyCode::Enter, ModifiersState::empty(), None);
    assert_eq!(editor.state.canvas_picker.as_deref(), Some("SpriteSliceMoreBtn"));
    for expected in ["SpriteSliceCreateBtn", "SpriteSliceGridBtn", "SpriteSliceAutoBtn", "SpriteSliceBorderToggle", "SpriteSliceCreateBtn"] {
        key(editor, KeyCode::Tab, ModifiersState::empty(), None);
        let popup = rect(&editor.tree(), "ActivePopoverMenu");
        focused(editor, popup, expected);
    }
    key(editor, KeyCode::Tab, ModifiersState::SHIFT, None);
    let popup = rect(&editor.tree(), "ActivePopoverMenu");
    focused(editor, popup, "SpriteSliceBorderToggle");
    key(editor, KeyCode::Escape, ModifiersState::empty(), None);
    assert_eq!(editor.state.sprite_ui.target.as_deref(), Some("SpriteSliceMoreBtn"));
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    editor.click("SpriteSliceMoreBtn");
    editor.click("SpriteSliceGridBtn");
    key(editor, KeyCode::Tab, ModifiersState::empty(), None);
    let grid = rect(&editor.tree(), "SpriteGridOptions");
    focused(editor, grid, "CanvasEdit_SliceCellW");
    for id in ["CanvasEdit_SliceCellOffsetX", "CanvasEdit_SliceCellOffsetY", "CanvasEdit_SliceCellGapX", "CanvasEdit_SliceCellGapY"] {
        check_hit(&editor.tree(), grid, id);
    }
    key(editor, KeyCode::Digit8, ModifiersState::CONTROL, Some("8"));
    key(editor, KeyCode::KeyP, ModifiersState::CONTROL, None);
    assert!(!editor.state.is_playing && !editor.state.dock.is_tab_present("frame_debugger"));
    use crate::sprite_slice_editor::generation::Preview;
    assert!(matches!(&editor.state.sprite_import.as_ref().unwrap().slice_preview, Some(Preview::Grid(grid)) if grid.values == [16, 12, 0, 0, 0, 0]));
    key(editor, KeyCode::Escape, ModifiersState::empty(), None);
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    assert!(editor.state.sprite_import.as_ref().unwrap().slice_preview.is_none());

    editor.click("SpriteSliceMoreBtn");
    editor.click("SpriteSliceAutoBtn");
    key(editor, KeyCode::Tab, ModifiersState::empty(), None);
    let auto = rect(&editor.tree(), "SpriteAlphaOptions");
    focused(editor, auto, "CanvasEdit_SliceCellMinAlpha");
    key(editor, KeyCode::Escape, ModifiersState::empty(), None);
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    assert!(editor.state.sprite_import.as_ref().unwrap().slice_preview.is_none());

    let mut properties = 0;
    for _ in 0..40 {
        key(editor, KeyCode::Tab, ModifiersState::empty(), None);
        let target = editor.state.sprite_ui.target.clone().unwrap();
        if target.starts_with("CanvasEdit_Slice") {
            focused(editor, props, &target);
            properties += 1;
        }
        if target == "CanvasEdit_SliceTop" { break; }
    }
    assert_eq!(properties, 11);
    assert!(editor.state.sprite_ui.properties_scroll > 0.0);
    assert_eq!(rect(&editor.tree(), "SpriteEditorApplyBtn"), apply);
    assert_eq!(rect(&editor.tree(), "SpriteEditorCancelBtn"), cancel);
    key(editor, KeyCode::Digit2, ModifiersState::empty(), Some("2"));
    key(editor, KeyCode::Enter, ModifiersState::empty(), None);

    let canvas = rect(&editor.tree(), "SpriteSliceCanvas");
    let pos = center(canvas);
    editor.move_cursor(pos);
    let tree = editor.tree();
    editor.controls.handle_mouse_button(winit::event::MouseButton::Middle, ElementState::Pressed, &tree, &mut editor.state, &mut editor.app, None);
    assert!(matches!(editor.controls.active_drag, Some(crate::controls::ActiveDrag::SpritePreviewPan(_))));
    editor.move_cursor([pos[0] + 20.0, pos[1] + 10.0]);
    key(editor, KeyCode::Escape, ModifiersState::empty(), None);
    assert!(editor.controls.active_drag.is_none() && editor.state.sprite_ui.leave.is_none());
    assert_eq!(editor.state.sprite_import.as_ref().unwrap().preview.pan_px, [0.0; 2]);
    key(editor, KeyCode::Escape, ModifiersState::empty(), None);
    assert!(editor.state.sprite_ui.leave.is_some());
    key(editor, KeyCode::Tab, ModifiersState::SHIFT, None);
    let leave = rect(&editor.tree(), "SpriteEditorLeave");
    focused(editor, leave, "SpriteLeaveStay");
    key(editor, KeyCode::Enter, ModifiersState::empty(), None);
    assert!(editor.state.sprite_ui.leave.is_none() && editor.state.sprite_import.as_ref().unwrap().dirty());
    key(editor, KeyCode::Space, ModifiersState::SHIFT, None);
    assert!(editor.state.dock.maximized.as_ref().is_some_and(|tab| tab.id == "sprite_editor"));
    key(editor, KeyCode::Digit1, ModifiersState::CONTROL, None);
    assert!(editor.state.sprite_ui.leave.is_some() && editor.state.dock.maximized.is_some());
    editor.click("SpriteLeaveApply");
    assert!(editor.state.dock.maximized.is_none() && editor.state.dock.is_tab_active("scene_view"));
    assert_eq!(crate::canvas_preview::asset_meta(&project.join(PANEL)).unwrap().sprite.slices[0].border.unwrap()[3], 2.0);
    editor.state.focus_panel = FocusPanel::Project;
    editor.click("SpriteEditorOpenBtn");
    editor.click("CanvasEdit_SliceName");
    key(editor, KeyCode::KeyN, ModifiersState::empty(), Some("Discarded name"));
    key(editor, KeyCode::Enter, ModifiersState::empty(), None);
    let close = editor.tree().iter().find(|(_, node)| node.name.starts_with("DockClose_r0_") && node.name.ends_with("_2")).unwrap().1.name.clone();
    editor.click(&close);
    assert!(editor.state.pending_sprite_leave.is_some());
    editor.click("SpriteDraftDiscard");
    assert!(!editor.state.dock.is_tab_present("sprite_editor"));
    assert_eq!(crate::canvas_preview::asset_meta(&project.join(PANEL)).unwrap().sprite.slices[0].name, "Panel");

    open_scene(editor, &project.join(MAIN));
    select_entity(editor, "Camera");
    editor.state.focus_panel = FocusPanel::Inspector;
    let mut camera = 0;
    for expected in ["CamProjPickBtn", "CamClearFlagsPickBtn", "CanvasEdit_CamOrthoSize", "Fold_PixelPerfect2D", "CamPixelPerfectToggle", "CanvasEdit_CamPixelRefX", "CanvasEdit_CamPixelRefY", "CanvasEdit_CamPixelPpu"] {
        key(editor, KeyCode::Tab, ModifiersState::empty(), None);
        let tree = editor.tree();
        let camera_body = rect(&tree, "InspectorBody");
        assert_eq!(camera_body.width, 200.0);
        focused(editor, camera_body, expected);
        camera += 1;
    }
    println!("L1 extreme: Inspector 200 px, Sprite Editor {} px, Atlas forward={forward} reverse=1 error_lines={lines}, Sprite property fields={properties}, Camera stops={camera}, popup Tab/Shift+Tab, Esc drag→leave, Apply/Discard/Stay verified; Apply={apply:?}, Cancel={cancel:?}", pane.width);
}

fn boundaries(editor: &mut Verification) {
    for width in [519.0, 520.0, 759.0, 760.0] {
        let mut tree = UiTree::new();
        let pane = crate::sprite_slice_editor::build(&mut tree, &editor.app, &editor.state, width, 360.0);
        tree.set_root(pane);
        tree.compute_layout(width, 360.0);
        let bounds = rect(&tree, "SpriteEditorPane");
        assert_eq!(find_named_rect(&tree, "SpriteSliceMoreBtn").is_some(), width < 520.0);
        assert_eq!(find_named_rect(&tree, "SpriteSliceListPickBtn").is_some(), width < 760.0);
        assert_eq!(find_named_rect(&tree, "SpriteSliceList").is_some(), width >= 760.0);
        for id in ["SpriteEditorApplyBtn", "SpriteEditorCancelBtn", "SpriteSliceFitBtn"] { check_hit(&tree, bounds, id); }
    }
    let height = 350.0;
    let build_importer = |state: &crate::state::EditorState| {
        let mut tree = UiTree::new();
        let panel = crate::sprite_importer::build(&mut tree, state, state.sprite_import.as_ref().unwrap().path(), 200.0, height);
        tree.set_root(panel);
        tree.compute_layout(200.0, height);
        tree
    };
    let scroll = editor.state.insp_scroll;
    let preview = rect(&build_importer(&editor.state), "SpritePreviewBox");
    // Put the lower half of the preview beyond the viewport at the current content height.
    editor.state.insp_scroll = (scroll + preview.y + preview.height * 0.5 - height).max(0.0);
    let tree = build_importer(&editor.state);
    editor.state.insp_scroll = scroll;
    let full = rect(&tree, "SpritePreviewBox");
    let paint = me_ui::paint::UiPainter::collect(&tree);
    let clip = paint.viewport_clips.iter().find(|(id, _)| *id == crate::sprite_importer::VIEW_ID).unwrap_or_else(|| panic!("expected bottom clip for Sprite Preview {full:?} in {height}px Importer")).1;
    assert_eq!(clip.y, full.y);
    assert!(clip.height < full.height && clip.y + clip.height == height);
    println!("L1 Importer 200×{height} px: Sprite Preview clipped from {} px to {} px", full.height, clip.height);
}

fn key(editor: &mut Verification, code: KeyCode, modifiers: ModifiersState, text: Option<&str>) {
    editor.tree();
    editor.controls.modifiers = modifiers;
    for pressed in [true, false] {
        editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: pressed.then_some(text).flatten() }, &mut editor.state, &mut editor.app, None);
    }
}

fn wheel(editor: &mut Verification, view: UiRect, amount: f32) {
    editor.move_cursor(center(view));
    let tree = editor.tree();
    editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, amount), Some(&tree), &mut editor.state, &mut editor.app);
}

fn focused(editor: &mut Verification, viewport: UiRect, id: &str) {
    assert_eq!(editor.state.sprite_ui.target.as_deref(), Some(id));
    let tree = editor.tree();
    check_hit(&tree, viewport, id);
    let node = tree.iter().find(|(_, node)| node.name == id).unwrap().1;
    assert_eq!(node.style.border_color, pk::PINK, "{id} has no pink focus outline");
    assert_eq!(node.style.border_width, 1.0, "{id} has no 1 px focus outline");
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn check_width(tree: &UiTree, viewport: UiRect, ids: &[&str]) {
    for id in ids {
        let rect = rect(tree, id);
        assert!(rect.width > 0.0 && rect.x >= viewport.x - 0.5 && rect.x + rect.width <= viewport.x + viewport.width + 0.5, "{id} {rect:?} outside {viewport:?}");
    }
}

fn check_hit(tree: &UiTree, viewport: UiRect, id: &str) -> UiRect {
    check_width(tree, viewport, &[id]);
    let rect = rect(tree, id);
    assert!(rect.y >= viewport.y - 0.5 && rect.y + rect.height <= viewport.y + viewport.height + 0.5, "{id} {rect:?} outside {viewport:?}");
    let [x, y] = center(rect);
    assert_eq!(hover_name(tree, x, y), id, "{id} isn't hittable at [{x}, {y}]");
    rect
}

fn check_error(tree: &UiTree, viewport: UiRect, id: &str, expected: &str) -> usize {
    let lines: Vec<_> = tree.iter().filter_map(|(_, node)| {
        if node.name != id && !node.name.starts_with(&format!("{id}::line_")) { return None; }
        let WidgetKind::Label { text, .. } = &node.kind else { return None; };
        let rect = node.computed_rect;
        assert!(viewport.contains(rect.x + 0.01, rect.y + 0.01) && viewport.contains(rect.x + rect.width - 0.01, rect.y + rect.height - 0.01), "error line clipped: {text}");
        Some(text.as_str())
    }).collect();
    let rendered: String = lines.iter().flat_map(|line| line.chars()).filter(|ch| !ch.is_whitespace()).collect();
    let expected: String = expected.chars().filter(|ch| !ch.is_whitespace()).collect();
    assert_eq!(rendered, expected);
    assert!(lines.len() > 1);
    lines.len()
}

pub(super) fn run(repo: &Path, project: &Path) -> VerifyResult {
    super::copy_fixture(&repo.join(PACK), &project.join(PACK))?;
    let mut editor = Verification::new(project)?;
    verify(&mut editor, project);
    editor.capture(&project.join("camera-focus-880x640.png"))?;
    Ok(())
}

#[test]
fn ua08_layout_focus() -> VerifyResult {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    let output = repo.join("tmp/docs-artifacts").join(format!("ua08-layout-focus-{}", std::process::id()));
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    std::fs::create_dir_all(&output)?;
    let output = Cleanup(output.canonicalize()?);
    run(&repo, &output.0)
}
