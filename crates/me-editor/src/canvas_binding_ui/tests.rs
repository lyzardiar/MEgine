use super::{MODE_PICKER, MODES, PIXEL_TOGGLE};
use crate::controls::EditorInputController;
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, EditorState, FocusPanel, OpenMenu};
use crate::workspace::{build_editor_ui_tree, find_rect, layout_inspector_focus};
use me_app::App;
use me_scene::{CanvasRenderMode as Mode, SceneName, TransactionLog, UiCanvas};
use me_ui::{FontKind, UiRect, UiTree, WidgetKind};
use std::{fs, path::Path};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState as Mods};

const WORLD_HINT: &str = "CanvasPixelPerfectWorldHint";
const WIDE: f32 = 360.0;
const NARROW: f32 = 200.0;
const NO_MODS: Mods = Mods::empty();

struct Editor {
    app: App,
    state: EditorState,
    controls: EditorInputController,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(EditorLayout::Default);
        state.new_2d_scene(&mut app);
        Self { app, state, controls: EditorInputController::default() }
    }

    fn width(&mut self, width: f32) {
        let body = rect(&self.tree(), "InspectorBody");
        let (path, host) = self.state.dock_split_rects.borrow().iter()
            .filter(|(_, axis, r)| *axis == me_ui::dock::SplitAxis::Horizontal && r.x < body.x && r.x + r.width >= body.x + body.width - 1.0)
            .min_by(|a, b| a.2.width.total_cmp(&b.2.width)).map(|(path, _, r)| (path.clone(), *r)).unwrap();
        let available = host.width - crate::dock_host::DOCK_SPLIT_PX;
        self.state.dock.set_split_ratio(&path, (available - width) / available);
        assert!((rect(&self.tree(), "InspectorBody").width - width).abs() <= 1.0);
    }

    fn tree(&mut self) -> UiTree {
        let theme = crate::theme_ext::build_ide_theme();
        layout_inspector_focus(&mut self.app, &mut self.state, |app, state| build_editor_ui_tree(&theme, app, state, 1280.0, 620.0))
    }

    fn select_canvas(&mut self) {
        self.state.select_by_name(&mut self.app, "Canvas");
        self.state.focus_panel = FocusPanel::Inspector;
    }

    fn click(&mut self, id: &str) {
        let mut tree = self.tree();
        let mut target = rect(&tree, id);
        let view = rect(&tree, "InspectorBody");
        if !id.starts_with("CanvasPick_") && (target.y < view.y || target.y + target.height > view.y + view.height) {
            self.state.insp_scroll = (self.state.insp_scroll + target.y - view.y).max(0.0);
            tree = self.tree();
            target = rect(&tree, id);
        }
        let [x, y] = [target.x + target.width * 0.5, target.y + target.height * 0.5];
        self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for action in [ElementState::Pressed, ElementState::Released] {
            self.controls.handle_mouse_button(MouseButton::Left, action, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn key_event(&mut self, code: KeyCode, modifiers: Mods, pressed: bool, repeat: bool) {
        self.controls.modifiers = modifiers;
        self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat, text: None }, &mut self.state, &mut self.app, None);
    }

    fn key(&mut self, code: KeyCode, modifiers: Mods) {
        self.tree();
        self.key_event(code, modifiers, true, false);
        self.key_event(code, modifiers, false, false);
    }

    fn mode(&mut self, index: usize) {
        if self.state.open_menu != OpenMenu::CanvasPicker { self.click(MODE_PICKER); }
        self.click(&format!("CanvasPick_{MODE_PICKER}_{index}"));
        assert_eq!(self.focus(), Some(MODE_PICKER));
        assert_eq!(self.state.open_menu, OpenMenu::None);
    }

    fn focus(&self) -> Option<&str> { self.state.numeric_field.as_deref().or(self.state.canvas_controls.focus.as_deref()) }
    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn canvas(&self) -> UiCanvas { *self.app.world.get::<UiCanvas>(self.state.inspected_entity().unwrap()).unwrap() }
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }

fn scaler_menu_row(editor: &Editor, index: usize) -> String {
    let entries = crate::inspector_2d_actions::picker_entries(&editor.state, &editor.app);
    let Some(crate::menu_engine::MenuEntry::Item { id, .. }) = entries.get(index) else { panic!("missing scaler option {index}") };
    id.clone()
}

fn label_fits(tree: &UiTree, id: &str) -> String {
    let (_, node) = tree.iter().find(|(_, node)| node.name == id).unwrap_or_else(|| panic!("missing {id}"));
    let WidgetKind::Label { text, font_size } = &node.kind else { panic!("{id} is not a label"); };
    let width = crate::kit::measure(text, *font_size, FontKind::Sans);
    assert!(width <= node.computed_rect.width + 0.5, "{id} clips {text:?}: {width} > {}", node.computed_rect.width);
    text.clone()
}

fn caption(tree: &UiTree, id: &str) -> String {
    let mut lines = vec![label_fits(tree, id)];
    for i in 1.. {
        let line = format!("{id}::line_{i}");
        if find_rect(tree, &line).is_none() { break; }
        lines.push(label_fits(tree, &line));
    }
    lines.join(" ")
}

fn tab(editor: &mut Editor, reverse: bool, expected: &str) {
    editor.key(KeyCode::Tab, if reverse { Mods::SHIFT } else { NO_MODS });
    let tree = editor.tree();
    assert_eq!(editor.focus(), Some(expected));
    let order = editor.state.canvas_tab_order.borrow();
    let target = order.1.iter().find(|(id, _)| id == expected).unwrap().1;
    let view = rect(&tree, "InspectorBody");
    assert!(target.y + 0.5 >= view.y && target.y + target.height <= view.y + view.height + 0.5
        && target.x + 0.5 >= view.x && target.x + target.width <= view.x + view.width + 0.5, "{expected} outside viewport");
    if super::tab_control(expected) {
        let (_, node) = tree.iter().find(|(_, node)| node.name == expected).unwrap();
        assert_eq!(node.style.border_width, 2.0, "{expected} focus ring");
    }
}

#[test]
fn narrow_canvas_camera_keeps_wrapped_reference_inside_the_picker() {
    let mut editor = Editor::new();
    editor.state.create_canvas_object(&mut editor.app, "Canvas", None, None, None);
    editor.select_canvas();
    editor.width(NARROW);
    editor.mode(1);
    let owner = editor.state.inspected_entity().unwrap();
    editor.app.world.get_mut::<UiCanvas>(owner).unwrap().camera_binding = super::Binding::Missing(123456789);
    let tree = editor.tree();
    let picker = rect(&tree, "CanvasCameraPickBtn");
    let line = rect(&tree, "CanvasCameraPickBtn::lbl::line_1");
    assert_eq!(caption(&tree, "CanvasCameraPickBtn::lbl"), "Missing Camera (ID #123456789)");
    assert!(line.y + line.height <= picker.y + picker.height && picker.y + picker.height <= rect(&tree, "CanvasClearCameraBtn").y);
    assert_eq!(label_fits(&tree, "CanvasSendNavToggleRow::lbl"), "Send Navigation Events");
}

#[test]
fn canvas_pixel_snap_inspector_layout_and_keyboard() {
    for width in [WIDE, NARROW] {
        let mut editor = Editor::new();
        editor.state.create_canvas_object(&mut editor.app, "Canvas", None, None, None);
        editor.select_canvas();
        editor.width(width);
        assert!(editor.canvas().pixel_perfect);
        editor.click("Fold_Canvas");
        assert!(find_rect(&editor.tree(), MODE_PICKER).is_none());
        let folded = editor.history();
        editor.click("Fold_Canvas");
        assert_eq!(editor.history(), folded);
        for (index, (mode, name)) in MODES.into_iter().enumerate() {
            let previous = editor.canvas();
            editor.click(MODE_PICKER);
            let tree = editor.tree();
            for i in 0..MODES.len() {
                let id = format!("CanvasPick_{MODE_PICKER}_{i}");
                let entry = rect(&tree, &id);
                assert!(entry.x >= 0.0 && entry.x + entry.width <= 1280.0);
                assert_eq!(label_fits(&tree, &format!("ActivePopoverMenu_{i}::lbl")), MODES[i].1);
            }
            let depth = editor.history();
            editor.key(KeyCode::ArrowDown, NO_MODS);
            editor.key(KeyCode::Escape, NO_MODS);
            assert_eq!(editor.state.open_menu, OpenMenu::None);
            assert_eq!(editor.focus(), Some(MODE_PICKER));
            assert_eq!((editor.canvas(), editor.history()), (previous, depth));
            editor.key(KeyCode::Enter, NO_MODS);
            if index != 0 { editor.key(KeyCode::ArrowDown, NO_MODS); }
            editor.key(KeyCode::Enter, NO_MODS);
            assert_eq!((editor.canvas().render_mode, editor.canvas().pixel_perfect), (mode, previous.pixel_perfect));
            assert_eq!(editor.history().0, depth.0 + usize::from(index != 0));
            assert_eq!(editor.focus(), Some(MODE_PICKER));
            let tree = editor.tree();
            assert_eq!(caption(&tree, "CanvasRenderModePickBtn::lbl"), name);
            let picker = rect(&tree, MODE_PICKER);
            let label = rect(&tree, "CanvasRenderModePickBtnRow::lbl");
            assert_eq!(picker.y >= label.y + label.height - 0.5, width == NARROW);
            let view = rect(&tree, "InspectorBody");
            assert!(picker.x >= view.x && picker.x + picker.width <= view.x + view.width + 0.5);
            if width == NARROW {
                assert!((rect(&tree, "CanvasRenderModePickBtnRow").width - picker.width).abs() <= 0.5);
            }
            if mode != Mode::ScreenSpaceOverlay {
                assert_eq!(label_fits(&tree, "CanvasCameraPickBtnRow::lbl"), if index == 1 { "Render Camera" } else { "Event Camera" });
                tab(&mut editor, false, "CanvasCameraPickBtn");
                tab(&mut editor, true, MODE_PICKER);
            }
            if mode == Mode::WorldSpace {
                assert!(find_rect(&tree, PIXEL_TOGGLE).is_none());
                assert_eq!(caption(&tree, WORLD_HINT), "Pixel Perfect is not applied in World Space.");
                assert_eq!(find_rect(&tree, &format!("{WORLD_HINT}::line_1")).is_some(), width == NARROW);
            } else {
                assert!(find_rect(&tree, WORLD_HINT).is_none());
                assert_eq!(label_fits(&tree, "CanvasPixelPerfectToggle_Row::lbl"), "Pixel Perfect");
            }
            let fields = editor.state.canvas_tab_order.borrow().1.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
            let first = fields.iter().position(|id| id == MODE_PICKER).unwrap();
            let last = fields.iter().position(|id| id == "CanvasSortOrder").unwrap();
            let between = &fields[first + 1..last];
            match mode {
                Mode::ScreenSpaceOverlay => assert_eq!(between, [PIXEL_TOGGLE]),
                Mode::ScreenSpaceCamera => assert_eq!(between, ["CanvasCameraPickBtn", "PlaneDistance", "CanvasBindActiveCamBtn", PIXEL_TOGGLE]),
                Mode::WorldSpace => {
                    assert!(between.starts_with(&["CanvasCameraPickBtn".into(), "WorldPpu".into()]));
                    assert!(between[2..].iter().all(|id| matches!(id.as_str(), "CanvasFixWorldSizeBtn" | "CanvasCreateCam2DBtn")));
                }
            }
            for id in &fields[first + 1..=last] { tab(&mut editor, false, id); }
            tab(&mut editor, false, "CanvasSendNavToggle");
            tab(&mut editor, false, "CanvasFirstSelectedPickBtn");
            if mode != Mode::WorldSpace {
                tab(&mut editor, false, "CanvasScaleModePickBtn");
                tab(&mut editor, true, "CanvasFirstSelectedPickBtn");
            }
            tab(&mut editor, true, "CanvasSendNavToggle");
            tab(&mut editor, true, "CanvasSortOrder");
            if mode != Mode::WorldSpace {
                tab(&mut editor, true, PIXEL_TOGGLE);
                let before = (editor.canvas().pixel_perfect, editor.history().0);
                editor.key(KeyCode::Space, NO_MODS);
                assert_eq!((editor.canvas().pixel_perfect, editor.history().0), (!before.0, before.1 + 1));
                assert_eq!(editor.focus(), Some(PIXEL_TOGGLE));
                editor.key(KeyCode::KeyZ, Mods::CONTROL);
                tab(&mut editor, false, "CanvasSortOrder");
            }
            for id in fields[first..last].iter().rev() { tab(&mut editor, true, id); }
            if mode == Mode::ScreenSpaceCamera {
                assert!(find_rect(&tree, "CanvasStatusBanner::reason").is_some());
                editor.click("CanvasBindActiveCamBtn");
                let bound = editor.tree();
                assert!(find_rect(&bound, "CanvasStatusBanner::reason").is_none());
                assert!(find_rect(&bound, "CanvasPlaneRange").is_some());
                assert!(find_rect(&bound, "CanvasClearCameraBtn").is_some());
                editor.click("CanvasClearCameraBtn");
                assert!(find_rect(&editor.tree(), "CanvasStatusBanner::reason").is_some());
            }
        }
        for kind in ["Image", "RawImage"] {
            editor.select_canvas();
            editor.state.create_canvas_object(&mut editor.app, kind, None, None, None);
            let tree = editor.tree();
            assert!(find_rect(&tree, PIXEL_TOGGLE).is_none() && find_rect(&tree, WORLD_HINT).is_none());
        }
    }
}

#[test]
fn canvas_pixel_snap_inspector_authoring_and_archives() {
    let fixture_parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/canvas-pixel-snap");
    fs::create_dir_all(&fixture_parent).unwrap();
    let fixture = me_project::StagingDir::new(&fixture_parent.canonicalize().unwrap()).unwrap();
    let root = fixture.path().to_path_buf();
    fs::create_dir(root.join("assets")).unwrap();
    let mut editor = Editor::new();
    editor.state.project_root = root.clone();
    editor.state.open_project_assets_dir(root.join("assets"));
    editor.state.create_canvas_object(&mut editor.app, "Canvas", None, None, None);
    editor.select_canvas();
    editor.width(NARROW);
    editor.click("CanvasPixelPerfectToggle_Row::lbl");
    assert!(!editor.canvas().pixel_perfect);
    assert_eq!(editor.focus(), Some(PIXEL_TOGGLE));
    editor.click(PIXEL_TOGGLE);
    assert!(editor.canvas().pixel_perfect);
    let depth = editor.history().0;
    editor.key_event(KeyCode::Space, NO_MODS, true, false);
    editor.key_event(KeyCode::Space, NO_MODS, true, true);
    editor.key_event(KeyCode::Space, NO_MODS, false, false);
    assert_eq!(editor.history().0, depth + 1);
    assert!(!editor.canvas().pixel_perfect);
    editor.key(KeyCode::KeyZ, Mods::CONTROL);
    assert_eq!(editor.history(), (depth, 1));
    assert!(editor.canvas().pixel_perfect);
    editor.key(KeyCode::KeyY, Mods::CONTROL);
    assert_eq!(editor.history(), (depth + 1, 0));
    assert!(!editor.canvas().pixel_perfect);
    assert_eq!(editor.focus(), Some(PIXEL_TOGGLE));

    for value in [false, true] {
        if editor.canvas().pixel_perfect != value { editor.click(PIXEL_TOGGLE); }
        editor.mode(1);
        assert_eq!(editor.canvas().pixel_perfect, value);
        editor.mode(2);
        assert_eq!(editor.canvas().pixel_perfect, value);
        editor.mode(0);
        assert_eq!(editor.canvas().pixel_perfect, value);
        save_reopen(&mut editor, &root, &format!("overlay-{value}"), Mode::ScreenSpaceOverlay, value);
    }
    editor.mode(1);
    editor.click(PIXEL_TOGGLE);
    assert!(!editor.canvas().pixel_perfect);
    editor.mode(2);
    editor.key(KeyCode::KeyZ, Mods::CONTROL);
    assert_eq!(editor.canvas().render_mode, Mode::ScreenSpaceCamera);
    for _ in 0..4 {
        if editor.focus() == Some(PIXEL_TOGGLE) { break; }
        editor.key(KeyCode::Tab, NO_MODS);
        assert!(matches!(editor.focus(), Some("CanvasCameraPickBtn" | "PlaneDistance" | "CanvasBindActiveCamBtn" | PIXEL_TOGGLE)));
    }
    assert_eq!(editor.focus(), Some(PIXEL_TOGGLE));
    editor.key(KeyCode::KeyY, Mods::CONTROL);
    editor.tree();
    assert_eq!(editor.canvas().render_mode, Mode::WorldSpace);
    assert_eq!(editor.focus(), Some(MODE_PICKER));
    let history = editor.history();
    crate::inspector_2d_actions::handle_command(PIXEL_TOGGLE, &mut editor.state, &mut editor.app);
    assert_eq!(editor.history(), history);
    assert!(!editor.canvas().pixel_perfect);
    save_reopen(&mut editor, &root, "world-false", Mode::WorldSpace, false);
    editor.mode(0);
    assert!(!editor.canvas().pixel_perfect);

    let build_scene_ron = |with_canvas: bool, pixel_perfect: Option<bool>| -> Vec<u8> {
        let mut world = me_ecs::World::new();
        let mut e = world.spawn((me_ecs::LocalTransform::IDENTITY, SceneName(if with_canvas { "Canvas" } else { "Empty" }.into())));
        if with_canvas {
            e.insert(UiCanvas { pixel_perfect: pixel_perfect.unwrap_or(false), ..UiCanvas::default() });
        }
        let doc = me_scene::capture_scene_document(&mut world, "PixelPerfectRoundtrip");
        let path = root.join("tmp-build.mscene.ron");
        me_scene::save_scene_ron(&path, &doc).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let out = if with_canvas && pixel_perfect.is_none() {
            text.replace("pixel_perfect: false,", "")
        } else {
            text
        };
        let _ = fs::remove_file(&path);
        out.into_bytes()
    };
    let build_scene_bin = |pixel_perfect: bool| -> Vec<u8> {
        let mut world = me_ecs::World::new();
        world.spawn((
            me_ecs::LocalTransform::IDENTITY,
            SceneName("Canvas".into()),
            UiCanvas { pixel_perfect, ..UiCanvas::default() },
        ));
        let doc = me_scene::capture_scene_document(&mut world, "PixelPerfectRoundtripBin");
        let path = root.join("tmp-build.mscene.bin");
        me_scene::save_scene_bin(&path, &doc).unwrap();
        let bytes = fs::read(&path).unwrap();
        let _ = fs::remove_file(&path);
        bytes
    };
    for (name, source, expected) in [
        ("legacy-omitted.mscene.ron", build_scene_ron(true, None), Some(true)),
        ("legacy-true.mscene.ron", build_scene_ron(true, Some(true)), Some(true)),
        ("legacy-false.mscene.ron", build_scene_ron(true, Some(false)), Some(false)),
        ("legacy-false.mscene.bin", build_scene_bin(false), Some(false)),
        ("legacy-no-canvas.mscene.ron", build_scene_ron(false, None), None),
    ] {
        let path = root.join(name);
        fs::write(&path, source).unwrap();
        editor.state.open_scene_document(&path, &mut editor.app).unwrap();
        assert_legacy_canvas(&mut editor, expected);
        let saved = root.join(format!("reopened-{name}"));
        editor.state.active_scene_path = Some(saved.clone());
        editor.key(KeyCode::KeyS, Mods::CONTROL);
        let saved_scene = if name.ends_with(".bin") { me_scene::load_scene_bin(&saved) } else { me_scene::load_scene_ron(&saved) }.unwrap();
        assert_eq!(saved_scene.schema_version, me_scene::SCENE_SCHEMA_VERSION);
        editor.state.new_2d_scene(&mut editor.app);
        editor.state.open_scene_document(&saved, &mut editor.app).unwrap();
        assert_legacy_canvas(&mut editor, expected);
    }
}

#[test]
fn screen_match_authoring_switches_modes_with_history_and_retains_archived_settings() {
    use crate::inspector_2d_actions::screen_match::{MATCH, SCALE};
    use me_scene::{CanvasScaler, CanvasScaleMode as Scale};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2")
        .join(format!("screen-match-{}", std::process::id()));
    fs::create_dir_all(root.join("assets")).unwrap();
    let mut editor = Editor::new();
    editor.state.project_root = root.clone();
    editor.state.open_project_assets_dir(root.join("assets"));
    editor.state.create_canvas_object(&mut editor.app, "Canvas", None, None, None);
    editor.select_canvas();
    editor.width(NARROW);
    let current = |e: &Editor| *e.app.world.get::<CanvasScaler>(e.state.inspected_entity().unwrap()).unwrap();
    let pick = |e: &mut Editor, anchor: &str, index: usize| {
        e.click(anchor);
        e.click(&scaler_menu_row(e, index));
        assert_eq!(e.state.open_menu, OpenMenu::None);
    };
    let before = current(&editor);
    let depth = editor.history().0;
    assert!(find_rect(&editor.tree(), "CanvasEdit_CanvasMatch").is_some());
    pick(&mut editor, MATCH, 1);
    assert_eq!(current(&editor), CanvasScaler { scale_mode: Scale::Expand, ..before });
    assert!(find_rect(&editor.tree(), "CanvasEdit_CanvasMatch").is_none());
    assert_eq!(editor.history().0, depth + 1);
    pick(&mut editor, SCALE, 0);
    assert_eq!(current(&editor).scale_mode, Scale::Expand);
    assert_eq!(editor.history().0, depth + 1);
    editor.key(KeyCode::KeyZ, Mods::CONTROL);
    assert_eq!(current(&editor), before);
    editor.key(KeyCode::KeyY, Mods::CONTROL);
    assert_eq!(current(&editor).scale_mode, Scale::Expand);
    editor.click(MATCH);
    editor.key(KeyCode::ArrowDown, NO_MODS);
    editor.key(KeyCode::Enter, NO_MODS);
    let shrink = current(&editor);
    assert_eq!(shrink, CanvasScaler { scale_mode: Scale::Shrink, ..before });
    save_reopen(&mut editor, &root, "fit", Mode::ScreenSpaceOverlay, true);
    assert_eq!(current(&editor), shrink);
    let path = root.join("fit.mscene.bin");
    let doc = me_scene::capture_scene_snapshot(&mut editor.app.world, "Screen Match");
    me_scene::save_scene_bin(&path, &doc).unwrap();
    let bin = me_scene::load_scene_bin(&path).unwrap();
    let loaded = bin.entities.iter().find_map(|e| e.ui_canvas).unwrap();
    assert_eq!(loaded.scaler(), shrink);
    pick(&mut editor, MATCH, 0);
    assert_eq!(current(&editor), before);
    pick(&mut editor, SCALE, 1);
    assert!(find_rect(&editor.tree(), MATCH).is_none());
    assert!(find_rect(&editor.tree(), "CanvasEdit_CanvasFactor").is_some());
    editor.mode(2);
    assert!(find_rect(&editor.tree(), SCALE).is_none());
}

#[test]
fn multi_canvas_screen_match_preserves_each_scaler_and_undoes_as_a_group() {
    use crate::inspector_2d_actions::{handle_command, screen_match::{MATCH, SCALE}};
    use me_scene::{CanvasScaler, CanvasScaleMode as Scale};
    let mut editor = Editor::new();
    let owners = [(); 2].map(|()| {
        editor.state.create_canvas_object(&mut editor.app, "Canvas", None, None, None);
        editor.state.selected.unwrap()
    });
    assert_ne!(owners[0], owners[1]);
    let before = [
        CanvasScaler { scale_mode: Scale::Expand, reference_resolution: [900.0, 650.0], match_width_or_height: 0.25, scale_factor: 2.0, ..Default::default() },
        CanvasScaler { scale_mode: Scale::Shrink, reference_resolution: [1024.0, 768.0], match_width_or_height: 0.75, scale_factor: 4.0, ..Default::default() },
    ];
    for (owner, scaler) in owners.into_iter().zip(before) { editor.app.world.entity_mut(owner).insert(scaler); }
    editor.state.select_entities(crate::selection::Selection::group(owners.to_vec()), &editor.app);
    editor.width(NARROW);
    let current = |e: &Editor| owners.map(|owner| *e.app.world.get::<CanvasScaler>(owner).unwrap());
    let depth = editor.history().0;
    let tree = editor.tree();
    assert_eq!(caption(&tree, &format!("{SCALE}::lbl")), "Scale With Screen Size");
    assert_eq!(caption(&tree, &format!("{MATCH}::lbl")), "—");
    assert!(find_rect(&tree, "CanvasEdit_RefResY").is_some());
    assert!(find_rect(&tree, "CanvasEdit_CanvasMatch").is_none());

    editor.click("CanvasEdit_RefResX");
    assert_eq!(editor.focus(), Some("RefResX"));
    editor.controls.route_key(EditorKeyInput { code: Some(KeyCode::Digit1), pressed: true, repeat: false, text: Some("1280") }, &mut editor.state, &mut editor.app, None);
    editor.key(KeyCode::Enter, NO_MODS);
    let resized = before.map(|s| CanvasScaler { reference_resolution: [1280.0, s.reference_resolution[1]], ..s });
    assert_eq!(current(&editor), resized);
    editor.click(SCALE);
    editor.key(KeyCode::Enter, NO_MODS);
    assert_eq!(current(&editor), resized);
    assert_eq!(editor.history(), (depth + 1, 0));

    editor.click(MATCH);
    editor.click(&scaler_menu_row(&editor, 1));
    let expanded = resized.map(|s| CanvasScaler { scale_mode: Scale::Expand, ..s });
    assert_eq!(current(&editor), expanded);
    assert_eq!(caption(&editor.tree(), &format!("{MATCH}::lbl")), "Expand");
    editor.click(MATCH);
    editor.key(KeyCode::ArrowDown, NO_MODS);
    editor.key(KeyCode::Enter, NO_MODS);
    let shrunk = resized.map(|s| CanvasScaler { scale_mode: Scale::Shrink, ..s });
    assert_eq!(current(&editor), shrunk);
    assert_eq!(caption(&editor.tree(), &format!("{MATCH}::lbl")), "Shrink");
    assert_eq!(editor.history(), (depth + 3, 0));

    editor.click(MATCH);
    let row = scaler_menu_row(&editor, 0);
    editor.state.locked_entities.insert(owners[0].to_bits());
    assert!(handle_command(&row, &mut editor.state, &mut editor.app));
    assert_eq!(current(&editor), shrunk);
    assert_eq!(editor.history(), (depth + 3, 0));
    editor.state.close_menus();
    editor.state.locked_entities.remove(&owners[0].to_bits());
    for expected in [expanded, resized, before] {
        editor.key(KeyCode::KeyZ, Mods::CONTROL);
        assert_eq!(current(&editor), expected);
    }
    assert_eq!(editor.history(), (depth, 3));
}

#[test]
fn multi_canvas_scaler_ignores_rows_from_expired_popups() {
    use crate::inspector_2d_actions::{handle_command, screen_match::{MATCH, SCALE}};
    use me_scene::{CanvasScaleMode as Scale, CanvasScaler};
    let mut editor = Editor::new();
    let [a, b, c] = [(); 3].map(|()| {
        editor.state.create_canvas_object(&mut editor.app, "Canvas", None, None, None);
        editor.state.selected.unwrap()
    });
    assert!(a != b && a != c && b != c);
    let read = |e: &Editor| [a, b, c].map(|owner| *e.app.world.get::<CanvasScaler>(owner).unwrap());
    let original = read(&editor);
    let depth = editor.history().0;

    for (anchor, mode) in [(MATCH, Scale::Expand), (SCALE, Scale::ConstantPixelSize)] {
        editor.state.select_entities(crate::selection::Selection::group(vec![a, b]), &editor.app);
        editor.click(anchor);
        let old = scaler_menu_row(&editor, 1);
        editor.state.close_menus();
        editor.click(anchor);
        let reopened = scaler_menu_row(&editor, 1);
        assert_ne!(old, reopened);
        assert!(handle_command(&old, &mut editor.state, &mut editor.app));
        assert_eq!(read(&editor), original);

        editor.state.select_entities(crate::selection::Selection::group(vec![c, b]), &editor.app);
        assert_eq!(editor.state.open_menu, OpenMenu::None);
        assert!(handle_command(&reopened, &mut editor.state, &mut editor.app));
        assert_eq!(read(&editor), original);
        assert_eq!(editor.history().0, depth);

        editor.click(anchor);
        editor.click(&scaler_menu_row(&editor, 1));
        let [first, last, outside] = original;
        assert_eq!(read(&editor), [first, CanvasScaler { scale_mode: mode, ..last }, CanvasScaler { scale_mode: mode, ..outside }]);
        assert_eq!(editor.history(), (depth + 1, 0));
        editor.key(KeyCode::KeyZ, Mods::CONTROL);
        assert_eq!(read(&editor), original);
    }
}

#[test]
fn screen_match_expired_menu_does_not_write_to_a_different_canvas() {
    use crate::inspector_2d_actions::{self, screen_match::MATCH};
    use me_scene::CanvasScaler;
    let mut editor = Editor::new();
    editor.state.create_canvas_object(&mut editor.app, "Canvas", None, None, None);
    editor.select_canvas();
    editor.click(MATCH);
    let id = scaler_menu_row(&editor, 1);
    editor.state.close_menus();
    let other = editor.app.world.spawn((UiCanvas::default(), CanvasScaler::default())).id();
    editor.state.select_entity(Some(other), &editor.app);
    editor.tree();
    let depth = editor.history();
    assert!(inspector_2d_actions::handle_command(&id, &mut editor.state, &mut editor.app));
    assert_eq!(editor.app.world.get::<CanvasScaler>(other).copied(), Some(CanvasScaler::default()));
    assert_eq!(editor.history(), depth);
}

fn save_reopen(editor: &mut Editor, root: &Path, name: &str, mode: Mode, value: bool) {
    let path = root.join(format!("{name}.mscene.ron"));
    editor.state.active_scene_path = Some(path.clone());
    editor.key(KeyCode::KeyS, Mods::CONTROL);
    assert!(!editor.state.scene_dirty, "could not save {}: {}", path.display(), editor.state.status_message);
    assert!(fs::read_to_string(&path).unwrap().contains(&format!("pixel_perfect: {value}")));
    editor.state.new_2d_scene(&mut editor.app);
    editor.state.open_scene_document(&path, &mut editor.app).unwrap();
    editor.select_canvas();
    assert_eq!((editor.canvas().render_mode, editor.canvas().pixel_perfect), (mode, value));
}

fn assert_legacy_canvas(editor: &mut Editor, expected: Option<bool>) {
    let mut query = editor.app.world.query::<(&SceneName, &UiCanvas)>();
    let canvases: Vec<_> = query.iter(&editor.app.world).map(|(name, canvas)| (name.0.as_str(), canvas.pixel_perfect)).collect();
    assert_eq!(canvases, expected.map(|value| ("Canvas", value)).into_iter().collect::<Vec<_>>());
}
#[test]
fn wave2_canvas_camera_picker_ignores_a_delayed_press_from_another_canvas() {
    let mut editor = Editor::new();
    let camera = super::presented(&editor.app.world).unwrap();
    for index in 0..2 {
        editor
            .state
            .create_canvas_object(&mut editor.app, "Canvas", None, None, None);
        editor.mode(1);
        editor
            .app
            .world
            .get_mut::<SceneName>(editor.state.selected.unwrap())
            .unwrap()
            .0 = format!("Canvas {index}");
    }
    editor.state.select_by_name(&mut editor.app, "Canvas 0");
    let first = editor.state.inspected_entity().unwrap();
    let picker = "CanvasCameraPickBtn";
    let row = format!("CanvasPick_{picker}_{}", camera.to_bits());
    editor.click(picker);
    let old = editor.tree();
    let target = rect(&old, &row);
    let press_old = |editor: &mut Editor| {
        editor.controls.cursor_px = [
            target.x + target.width * 0.5,
            target.y + target.height * 0.5,
        ];
        for phase in [ElementState::Pressed, ElementState::Released] {
            editor.controls.handle_mouse_button(
                MouseButton::Left,
                phase,
                &old,
                &mut editor.state,
                &mut editor.app,
                None,
            );
        }
    };

    editor.state.select_by_name(&mut editor.app, "Canvas 1");
    let second = editor.state.inspected_entity().unwrap();
    let history = editor.history();
    press_old(&mut editor);
    assert!(editor.canvas().camera_binding.target().is_none());
    assert_eq!(editor.history(), history);

    editor.click(picker);
    press_old(&mut editor);
    assert!(editor.canvas().camera_binding.target().is_none());
    assert_eq!(editor.history(), history);
    assert_eq!(editor.state.open_menu, OpenMenu::CanvasPicker);
    editor.click(&row);
    assert_eq!(editor.canvas().camera_binding.target(), Some(camera));
    assert_eq!(editor.history().0, history.0 + 1);
    assert!(
        editor
            .app
            .world
            .get::<UiCanvas>(first)
            .unwrap()
            .camera_binding
            .target()
            .is_none()
    );

    assert!(editor.state.undo(&mut editor.app).is_some());
    editor.state.select_entity(Some(second), &editor.app);
    editor.click(picker);
    editor.key(KeyCode::ArrowDown, NO_MODS);
    editor.key(KeyCode::ArrowDown, NO_MODS);
    editor.key(KeyCode::Enter, NO_MODS);
    assert_eq!(editor.canvas().camera_binding.target(), Some(camera));
    assert_eq!(editor.state.open_menu, OpenMenu::None);
}
