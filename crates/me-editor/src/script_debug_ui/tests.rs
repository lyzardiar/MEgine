use super::*;
use crate::{controls_ctx::hover_name, inspector_panel::script_assets, theme_ext::pk, workspace::{build_editor_ui_tree, find_rect}};
use me_ui::{Theme, UiRect, UiTree, WidgetKind};
use std::{cell::Cell, fs, net::{Ipv4Addr, TcpListener}, path::PathBuf, rc::Rc, time::{SystemTime, UNIX_EPOCH}};

pub(super) struct Fixture(pub PathBuf);
impl Fixture {
    pub(super) fn new() -> Self {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/script-debug-ui-{}-{stamp}", std::process::id()));
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path.canonicalize().unwrap())
    }

    pub(super) fn state(&self) -> EditorState { EditorState::for_project(self.0.clone(), self.0.join("assets")) }
}
impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

pub(super) fn site() -> PausedSite {
    PausedSite { pause_id: 1, location: SourceLocation { script_path: "assets/DebugMover.ts".into(), line: 21, col: 25 }, function: "onUpdate".into(), reason: "Breakpoint", entity: None }
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }
fn bound(tree: &UiTree, id: &str) -> UiRect {
    let r = rect(tree, id);
    assert!(r.width >= 20.0 && r.height >= 18.0, "{id} {r:?}");
    assert_eq!(hover_name(tree, r.x + r.width * 0.5, r.y + r.height * 0.5), id);
    r
}

fn contains(outer: UiRect, inner: UiRect) -> bool {
    inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.width <= outer.x + outer.width + 0.1 && inner.y + inner.height <= outer.y + outer.height + 0.1
}

fn text(tree: &UiTree, id: &str) -> String {
    tree.iter().find_map(|(_, node)| match &node.kind { WidgetKind::Label { text, .. } if node.name == id => Some(text.clone()), _ => None }).unwrap()
}

#[test]
fn play_badge_explains_game_input_without_moving_frame_readings() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.is_playing = true;
    state.open_dock_panel("game_view", "Game", &["scene_view"]);
    let mut position = None;
    for (captured, label) in [(false, "PLAYING · Click Game for input"), (true, "PLAYING · Game Input (Esc to release)")] {
        state.game_input.captured = captured;
        let tree = build_editor_ui_tree(&Theme::default(), &mut app, &state, 1280.0, 720.0);
        assert_eq!(text(&tree, "StatusPlayBadge::lbl"), label);
        assert!(rect(&tree, "StatusPlayBadge").width >= crate::kit::measure(label, 11.0, me_ui::FontKind::SansSemibold));
        let current = [rect(&tree, "StatusDebugPill").x, rect(&tree, "StatusPerf").x];
        assert_eq!(*position.get_or_insert(current), current);
    }
    state.is_paused = true;
    let tree = build_editor_ui_tree(&Theme::default(), &mut app, &state, 1280.0, 720.0);
    assert_eq!(text(&tree, "StatusPlayBadge::lbl"), "PAUSED");
}

#[test]
fn debug_status_pill_stays_in_place_as_frame_stats_change() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.gpu_label = "Vulkan · Test".into();
    let full_width = crate::kit::measure("0000 FPS  0000.00 ms CPU", 11.0, me_ui::FontKind::Mono) + 2.0;
    let widths = [(260.0, 2.0, true), (260.0, 1.5, false), (320.0, 1.5, false), (359.0, 1.0, false),
        (360.0, 2.0, false), (880.0, 1.5, false), (1280.0, 1.0, false)];
    for (w, scale, playing) in widths {
        state.is_playing = playing;
        let mut position = None;
        for (fps, cpu, short, full) in [
            (0.0, 0.0, "— FPS", "— FPS"), (125.0, 6.75, "125 FPS", "125 FPS  6.75 ms CPU"),
            (0.5, 115.0, "0.50 FPS", "0.50 FPS  115.00 ms CPU"), (0.0, 0.0, "— FPS", "— FPS"),
        ] {
            state.status_message = if fps == 0.0 { String::new() } else { "Status with a long operation in progress. ".repeat(12) };
            state.suspend_present_timing(&mut None);
            if fps > 0.0 { state.record_frame_timing(cpu, 1000.0 / fps); }
            let mut tree = build_editor_ui_tree(&Theme::default(), &mut app, &state, w, 640.0);
            tree.set_scale_factor(scale);
            let debug = bound(&tree, "StatusDebugPill");
            let message = rect(&tree, "StatusMsg");
            let perf = rect(&tree, "StatusPerf");
            let compact = w <= 320.0 || w <= 360.0 && 120.0 + debug.width + full_width > w;
            assert_eq!(text(&tree, "StatusDebugPill::lbl"), "Debug: Off");
            let expected = if compact { short } else { full };
            assert_eq!(text(&tree, "StatusPerf"), expected);
            assert!(perf.width >= crate::kit::measure(expected, 11.0, me_ui::FontKind::Mono));
            assert!(message.x + message.width <= debug.x && contains(rect(&tree, "StatusBar"), perf) && perf.x >= debug.x + debug.width);
            if playing { let badge = rect(&tree, "StatusPlayBadge"); assert!(badge.x >= debug.x + debug.width && badge.x + badge.width <= perf.x); }
            assert_eq!(*position.get_or_insert([debug.x, perf.x, perf.width]), [debug.x, perf.x, perf.width], "width {w}, scale {scale}");
        }
    }
}

struct MockService { port: u16, attached: Cell<bool>, lifecycle: Cell<Option<bool>>, event: Cell<Option<Disconnect>> }
impl DebugService for Rc<MockService> {
    fn port(&self) -> u16 { self.port }
    fn status(&self) -> ClientStatus {
        ClientStatus { attached: self.attached.get(), breakpoints: if self.attached.get() { 2 } else { 0 }, hook_probe_ms: Some(0.11), dap_p95_ms: None }
    }
    fn on_play(&self, playing: bool) { self.lifecycle.set(Some(playing)); }
    fn detach(&self) { self.attached.set(false); self.event.set(Some(Disconnect::Requested)); }
    fn take_disconnect(&self) -> Option<Disconnect> { self.event.take() }
}

fn mock(state: &mut EditorState, attached: bool) -> Rc<MockService> {
    let service = Rc::new(MockService { port: 9229, attached: Cell::new(attached), lifecycle: Cell::new(None), event: Cell::new(None) });
    state.code.debugger.service = Some(Box::new(service.clone()));
    service
}

#[test]
fn six_states_conflict_session_metadata_and_explicit_jsonc_merge() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let session = fixture.0.join("Library/Temp/dap-session.json");
    let launch = fixture.0.join(".vscode/launch.json");
    let phase = |state: &EditorState| state.code.debugger.phase(state.is_playing);
    let assert_pill = |state: &EditorState, fill, color, label: &str| {
        let mut tree = UiTree::new();
        let pill = build_status_pill(&mut tree, state, 1600.0);
        assert_eq!(tree.get(pill).unwrap().style.fill_color, fill);
        assert_eq!(tree.get(pill).unwrap().style.border_color, color);
        assert!(text(&tree, "StatusDebugPill::lbl").contains(label));
    };
    assert_eq!(phase(&state), SessionPhase::Disabled);
    assert_pill(&state, pk::CLEAR, pk::MUTED, "Debug: Off");
    assert!(!session.exists() && !launch.exists());
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    open_startup(&mut state, Some(port));
    assert_eq!(phase(&state), SessionPhase::PortConflict);
    assert_pill(&state, view::ERROR_BG, pk::ERR, "Busy");
    assert!(!session.exists() && !launch.exists());
    command(&mut state, "DbgBindDynamicPortBtn");
    let actual = state.code.debugger.port().unwrap();
    assert_ne!(actual, port);
    assert_eq!(phase(&state), SessionPhase::ListeningIdle);
    assert_pill(&state, crate::theme_ext::hex(0x1C2634), pk::INFO, "Waiting");
    assert!(!launch.exists());
    let metadata: serde_json::Value = serde_json::from_slice(&fs::read(&session).unwrap()).unwrap();
    assert_eq!(metadata["port"], actual);
    assert_eq!(metadata["host"], "127.0.0.1");
    assert_eq!(metadata["pid"], std::process::id());
    assert_eq!(metadata["protocol"], "dap");
    fs::create_dir_all(launch.parent().unwrap()).unwrap();
    let original = concat!(
        "\u{feff}{\r\n  // root\r\n  \"version\": \"0.2.0\",\r\n  \"configurations\": [\r\n",
        "    { \"name\": \"Other\", \"url\": \"https://example.test/a\" }, // other\r\n",
        "    { \"name\": \"Attach to MEngine Editor\", \"debugServer\": /* actual */ 9000, \"custom\": true, },\r\n",
        "    /* duplicate */ { \"name\": \"Attach to MEngine Editor\", /* duplicate properties */ \"debugServer\": 9400 },\r\n  ],\r\n}\r\n"
    );
    fs::write(&launch, original).unwrap();
    command(&mut state, "DbgWriteLaunchJsonBtn");
    let first = fs::read_to_string(&launch).unwrap();
    assert_eq!(first.matches("Attach to MEngine Editor").count(), 1);
    for preserved in ["// root", "// other", "/* actual */", "/* duplicate */", "/* duplicate properties */", "\"custom\": true", "{ \"name\": \"Other\", \"url\": \"https://example.test/a\" }"] {
        assert!(first.contains(preserved), "lost {preserved}");
    }
    assert!(first.contains(&format!("/* actual */ {actual}")));
    assert!(first.contains("\"request\": \"attach\"") && first.contains("\"localRoot\": \"${workspaceFolder}\""));
    command(&mut state, "DbgWriteLaunchJsonBtn");
    assert_eq!(first, fs::read_to_string(&launch).unwrap());
    command(&mut state, "DbgToggleServiceBtn");
    assert!(!session.exists());
    open_startup(&mut state, Some(0));
    assert_eq!(first, fs::read_to_string(&launch).unwrap());
    let service = mock(&mut state, true);
    assert_eq!(phase(&state), SessionPhase::AttachedEdit);
    assert_pill(&state, crate::theme_ext::hex(0x1B2E24), pk::OK, "2 BPs");
    state.is_playing = true;
    assert_eq!(phase(&state), SessionPhase::RunningPlay);
    assert_pill(&state, crate::theme_ext::hex(0x1B2E24), pk::OK, "Debugging");
    service.attached.set(false);
    assert_pill(&state, crate::theme_ext::hex(0x1C2634), pk::INFO, "Debug Armed");
    state.code.debugger.paused = Some(site());
    assert_eq!(phase(&state), SessionPhase::PausedAtSite);
    assert_pill(&state, crate::theme_ext::hex(0x3A2B14), pk::WARN, "PAUSED");
    drop(state);
    assert!(!session.exists());
    fs::write(&launch, "{ malformed").unwrap();
    assert!(files::write_launch(&fixture.0, 42).is_err());
    assert_eq!(fs::read_to_string(&launch).unwrap(), "{ malformed");
}

#[test]
fn hot_reload_feedback_keeps_latched_dap_pending_visible() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    state.is_playing = true;
    state.code.debugger.paused = Some(site());
    assert!(!crate::script_ui::dap_reload_pending(&state));
    state.code.debugger.reload_pending = true;

    for (width, height) in [(419.0, 68.0), (620.0, 48.0)] {
        let mut tree = UiTree::new();
        let root = tree.spawn("Test", WidgetKind::Panel, me_ui::UiStyle { width: Some(width), height: Some(height), ..Default::default() });
        tree.set_root(root);
        build_paused_banner(&mut tree, root, &state, width);
        tree.compute_layout(width, height);
        assert_eq!(paused_height(&state, width), height);
        let bar = rect(&tree, "GameDebugPausedBar");
        assert!(contains(bar, rect(&tree, "GameDebugPausedBar::reload")));
        assert!(rect(&tree, "DbgStopPlayBtn").y + rect(&tree, "DbgStopPlayBtn").height <= rect(&tree, "GameDebugPausedBar::reload").y);
    }
    let mut tree = UiTree::new();
    let root = tree.spawn("Test", WidgetKind::Panel, Default::default());
    tree.set_root(root);
    assert!(inspector_lock(&mut tree, root, &state, 200.0) > 0.0);
    assert!(tree.iter().any(|(_, node)| node.name.starts_with("InspectorScriptDebugLock::reload")));
    state.code.debugger.paused = None;
    assert!(!crate::script_ui::dap_reload_pending(&state));
}

#[test]
fn viewport_console_and_inspector_geometry_and_bindings() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let mut app = crate::build_editor_app(true);
    state.select_by_name(&mut app, "HeroSphere");
    state.is_playing = true;
    state.code.debugger.paused = Some(site());
    state.gpu_label = "Vulkan · Test".into();
    state.frame_timing.fps = 60.0;
    mock(&mut state, true);
    for source in ["DebugMover.ts", "MathHelper.js"] { fs::write(fixture.0.join("assets").join(source), "export default {};").unwrap(); }
    state.push_console("ERR", "RangeError: Step overflow".into(), Some(me_script::ScriptLogOrigin {
        script_path: "assets/DebugMover.ts".into(), stack_trace: "at clampStep (assets/MathHelper.js:2:9)\nat onUpdate (assets/DebugMover.ts:21:25)\nat prior (assets/DebugMover.ts:18:0)".into(),
        ..Default::default()
    }), false);
    state.console_selected = state.console_logs.len().checked_sub(1);
    for (w, h, layout) in [(1600.0, 900.0, crate::state::EditorLayout::TwoByThree), (1024.0, 720.0, crate::state::EditorLayout::Default), (880.0, 640.0, crate::state::EditorLayout::Default)] {
        state.apply_layout(layout);
        state.open_dock_panel("game_view", "Game", &["scene_view"]);
        state.open_dock_panel("console", "Console", &["project", "profiler"]);
        let tree = build_editor_ui_tree(&Theme::default(), &mut app, &state, w, h);
        if w == 880.0 {
            let split = state.dock_split_rects.borrow().iter().find(|(_, axis, r)| *axis == me_ui::SplitAxis::Horizontal && r.x > 480.0).map(|(path, _, _)| path.clone());
            if let Some(split) = split { state.dock.set_split_ratio(&split, 0.77); }
        }
        let tree = if w == 880.0 { build_editor_ui_tree(&Theme::default(), &mut app, &state, w, h) } else { tree };
        let status = rect(&tree, "StatusBar");
        assert!(contains(status, bound(&tree, "StatusDebugPill")));
        assert!(rect(&tree, "StatusPlayBadge").x >= rect(&tree, "StatusDebugPill").x + rect(&tree, "StatusDebugPill").width);
        assert_eq!(find_rect(&tree, "StatusGpu").is_some(), w >= 1100.0);
        let inspector = rect(&tree, "InspectorOuter");
        assert!(contains(inspector, rect(&tree, "InspectorScriptDebugLock")));
        if w == 880.0 { assert!((195.0..=225.0).contains(&inspector.width), "{inspector:?}"); }
        let game = rect(&tree, "GamePane");
        let bar = tree.iter().filter(|(_, node)| node.name == "GameDebugPausedBar").map(|(_, node)| node.computed_rect).find(|r| contains(game, *r)).unwrap();
        assert_eq!(bar.height, if game.width < 420.0 { 48.0 } else { 28.0 });
        assert!(bar.y >= rect(&tree, "GameToolbar").y + rect(&tree, "GameToolbar").height);
        assert!(bar.y + bar.height <= rect(&tree, "GameViewportStage").y);
        if let Some(view) = find_rect(&tree, "game_view") { assert!(bar.y + bar.height <= view.y); }
        if let Some(scene_pane) = find_rect(&tree, "ScenePane") {
            let top = find_rect(&tree, "SceneBreadcrumb").map_or(scene_pane.y, |crumb| crumb.y + crumb.height);
            assert!(tree.iter().any(|(_, node)| node.name == "GameDebugPausedBar" && (node.computed_rect.y - top).abs() < 0.1));
        }
    }
    for (w, expect_height) in [(648.0, 28.0), (440.0, 28.0), (419.0, 48.0), (272.0, 48.0)] {
        let mut tree = UiTree::new();
        let root = tree.spawn("Test", WidgetKind::Panel, me_ui::UiStyle { width: Some(w), height: Some(expect_height), ..Default::default() });
        tree.set_root(root);
        build_paused_banner(&mut tree, root, &state, w);
        tree.compute_layout(w, expect_height);
        let bar = rect(&tree, "GameDebugPausedBar");
        let mut end = 0.0;
        for id in ["DbgResumeBtn", "DbgStepOverBtn", "DbgStepIntoBtn", "DbgStepOutBtn", "DbgStopPlayBtn"] {
            let b = bound(&tree, id);
            assert!(contains(bar, b) && b.x >= end, "{id} {b:?} {bar:?}");
            end = b.x + b.width;
            assert_eq!(find_rect(&tree, &format!("{id}::lbl")).is_none(), w < 280.0);
        }
        assert!(end + 5.9 <= w);
    }
    for w in [760.0, 512.0, 419.0, 256.0] {
        let mut tree = UiTree::new();
        let root = crate::console_panel::build_console_body(&mut tree, &app, &state, w, 205.0);
        tree.set_root(root);
        tree.compute_layout(w, 205.0);
        let detail = rect(&tree, "ConsoleDetailPane");
        for id in ["ConsoleOpenIdeBtn", "ConsoleSelectOriginBtn", "ConsoleLocateScriptBtn", "ConsoleCopyStackBtn", "ConsoleStackRow_0", "ConsoleStackRow_1"] {
            assert!(contains(detail, bound(&tree, id)), "{w} {id}");
        }
        assert!(text(&tree, "ConsoleStackRow_0::lbl").contains("assets/MathHelper.js:2:9"));
        assert_eq!(rect(&tree, "ConsoleOpenIdeBtn").width == 22.0, w < 440.0);
    }
    crate::console_panel::scroll_detail(&mut state, -1.0);
    let mut tree = UiTree::new();
    let root = crate::console_panel::build_console_body(&mut tree, &app, &state, 419.0, 205.0);
    tree.set_root(root);
    tree.compute_layout(419.0, 205.0);
    assert!(text(&tree, "ConsoleStackRow_2::lbl").contains("(col ?)  [SourceMap fallback]"));
    command(&mut state, "StatusDebugPill");
    let tree = build_editor_ui_tree(&Theme::default(), &mut app, &state, 880.0, 640.0);
    let popover = rect(&tree, "OpenMenu::ScriptDebugPopover");
    assert_eq!(popover.width, 272.0);
    assert_eq!(popover.y + popover.height + 4.0, rect(&tree, "StatusBar").y);
    assert!(contains(popover, bound(&tree, "DbgDetachClientBtn")));
}

#[test]
fn typed_script_creation_respects_existing_sdk_and_unavailable_project_directory() {
    for blocked in [true, false] {
        let fixture = Fixture::new();
        let mut state = fixture.state();
        let kept = if blocked {
            fixture.0.join("scripts")
        } else {
            fs::create_dir_all(fixture.0.join("scripts/sdk")).unwrap();
            fixture.0.join("scripts/sdk/mengine.d.ts")
        };
        fs::write(&kept, "// user's declarations\n").unwrap();
        state.is_playing = true;
        assert!(script_assets::create_ts(&mut state).is_none());
        state.is_playing = false;
        let path = script_assets::create_ts(&mut state).unwrap();
        let source = fs::read_to_string(path).unwrap();
        assert_eq!(source.contains("satisfies BehaviourModule"), !blocked);
        assert_eq!(source.contains("onUpdate(ctx: unknown, dt: number)"), blocked);
        assert!(!fixture.0.join("tsconfig.json").exists());
        assert_eq!(fs::read_to_string(&kept).unwrap(), "// user's declarations\n");
        let schema = me_script::query_script_schema(&fixture.0, None, "assets/NewBehaviour.ts").unwrap();
        assert_eq!(schema.fields[0].default, me_script::ScriptFieldValue::F32(1.0));
    }
}

#[test]
fn source_boundary_and_paired_typescript_asset() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let path = script_assets::create_ts(&mut state).unwrap();
    let source = fs::read_to_string(&path).unwrap();
    assert!(source.contains("from \"@mengine/sdk\";"));
    assert!(source.contains("@component\nexport default class NewBehaviour extends Behaviour"));
    assert!(source.contains("@serializeField(\"f32\") speed = 1.0;"));
    let schema = me_script::query_script_schema(&fixture.0, None, "assets/NewBehaviour.ts").unwrap();
    assert_eq!(schema.fields[0].name, "speed");
    assert_eq!(schema.fields[0].default, me_script::ScriptFieldValue::F32(1.0));
    assert!(fs::read_to_string(fixture.0.join("scripts/sdk/mengine.d.ts")).unwrap().contains("export type BehaviourModule"));
    assert!(path.ends_with("NewBehaviour.ts") && script_assets::attachable(&path));
    assert_eq!(script_assets::safe_meta(&state, &path).unwrap().importer, me_asset::ImporterKind::Script);
    assert!(!script_assets::attachable(Path::new("asset.D.TS")));
    let mut tree = UiTree::new();
    let root = tree.spawn("Inspector", WidgetKind::Panel, me_ui::UiStyle { width: Some(200.0), height: Some(300.0), ..Default::default() });
    tree.set_root(root);
    crate::inspector_panel::script::asset_summary(&mut tree, &state, root, &path, 200.0);
    tree.compute_layout(200.0, 300.0);
    let card = rect(&tree, "ScriptSchemaCard");
    let open = bound(&tree, "AssetOpenScriptExternalBtn");
    let rebuild = bound(&tree, "DbgRebuildCacheBtn");
    assert!(contains(card, open) && contains(card, rebuild));
    assert!(open.y + open.height <= rebuild.y);
    assert!(navigation::source_file(&state, "assets/NewBehaviour.ts").is_some());
    assert!(navigation::source_file(&state, path.to_str().unwrap()).is_some());
    let loc = SourceLocation { script_path: "assets/NewBehaviour.ts".into(), line: 21, col: 25 };
    navigation::open_source_with(&mut state, &loc, |args| {
        assert_eq!(args.len(), 3);
        assert_eq!(args[0], "--reuse-window");
        assert_eq!(args[1], "--goto");
        assert!(args[2].to_string_lossy().ends_with("NewBehaviour.ts:21:25"));
        Ok(())
    }, |_| panic!("valid code invocation unexpectedly fell back"), |_| panic!("unexpected clipboard write"));
    navigation::open_source_with(&mut state, &loc, |_| Err(io::ErrorKind::NotFound.into()), |path| path.ends_with("NewBehaviour.ts"), |text| {
        assert_eq!(text, "assets/NewBehaviour.ts:21:25");
        true
    });
    assert_eq!(state.clipboard_text, "assets/NewBehaviour.ts:21:25");
    assert!(state.status_message.contains("copied assets/NewBehaviour.ts:21:25"));
    fs::write(fixture.0.join("Outside.ts"), "").unwrap();
    fs::write(fixture.0.join("assets/readme.txt"), "").unwrap();
    for invalid in ["Outside.ts", "assets/../Outside.ts", "assets/missing.ts", "assets/readme.txt", "assets/NewBehaviour.ts\n"] {
        assert!(navigation::source_file(&state, invalid).is_none(), "{invalid:?}");
    }
    assert!(!state.scene_dirty);
}

#[test]
fn paused_keys_detach_and_snapshot_stop_preserve_identity_and_history() {
    use me_scene::{SceneOp, TransactionBatch, TransactionLog};
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let service = mock(&mut state, true);
    let mut app = crate::build_editor_app(true);
    state.select_by_name(&mut app, "HeroSphere");
    let selected = state.selected.unwrap();
    let local = *app.world.get::<me_ecs::LocalTransform>(selected).unwrap();
    let mut log = app.world.remove_resource::<TransactionLog>().unwrap();
    for name in ["Edited Hero", "After Redo"] {
        log.apply(&mut app.world, TransactionBatch { label: name.into(), ops: vec![SceneOp::SetName { entity_bits: selected.to_bits(), name: name.into() }] }).unwrap();
    }
    log.undo(&mut app.world).unwrap();
    let undo = log.undo_labels();
    let redo = log.redo_labels();
    app.world.insert_resource(log);
    state.scene_dirty = true;
    state.enter_play_mode(&mut app);
    state.game_input.captured = true;
    state.focused_input = FocusedInput::ConsoleSearch;
    for (key, shift, expected) in [(KeyCode::F5, false, DebugAction::Continue), (KeyCode::F10, false, DebugAction::StepOver), (KeyCode::F11, false, DebugAction::StepInto), (KeyCode::F11, true, DebugAction::StepOut)] {
        assert_eq!(keep_alive_with(&mut state, &site(), |state| paused_key(state, Some(key), None, false, shift, false, false)), Some(expected));
    }
    assert!(!state.game_input.captured);
    assert_eq!(keep_alive_with(&mut state, &site(), |state| paused_click(state, "DbgDetachClientBtn", false)), Some(DebugAction::Detach));
    assert!(frame_unwound(&mut state, &mut app));
    assert!(state.is_playing);
    assert_eq!(state.code.debugger.phase(true), SessionPhase::RunningPlay);
    assert_eq!(state.console_logs.iter().filter(|entry| entry.message.contains("VS Code detached")).count(), 1);
    service.event.set(Some(Disconnect::Lost));
    frame_unwound(&mut state, &mut app);
    frame_unwound(&mut state, &mut app);
    assert!(state.is_playing);
    assert_eq!(state.console_logs.iter().filter(|entry| entry.message.contains("Connection lost")).count(), 1);
    service.attached.set(true);
    app.world.get_mut::<me_ecs::LocalTransform>(selected).unwrap().translation[0] += 22.0;
    assert_eq!(keep_alive_with(&mut state, &site(), |state| {
        paused_click(state, "SaveSceneBtn", false);
        assert!(state.status_message.contains("before editing"));
        paused_key(state, Some(KeyCode::KeyP), None, true, false, false, false);
    }), Some(DebugAction::Stop));
    assert!(state.is_playing);
    assert!(frame_unwound(&mut state, &mut app));
    assert!(!state.is_playing && state.scene_dirty);
    assert_eq!(service.lifecycle.get(), Some(false));
    assert_eq!(state.code.debugger.phase(false), SessionPhase::AttachedEdit);
    assert_eq!(state.code.debugger.client().breakpoints, 2);
    let selected = state.selected.unwrap();
    assert_eq!(app.world.get::<me_scene::SceneName>(selected).unwrap().0, "Edited Hero");
    assert_eq!(app.world.get::<me_ecs::LocalTransform>(selected).unwrap().translation, local.translation);
    let mut log = app.world.remove_resource::<TransactionLog>().unwrap();
    assert_eq!(log.undo_labels(), undo);
    assert_eq!(log.redo_labels(), redo);
    log.redo(&mut app.world).unwrap();
    assert_eq!(app.world.get::<me_scene::SceneName>(selected).unwrap().0, "After Redo");
}
