use super::*;
use crate::controls::EditorInputController;

#[cfg(test)]
mod linked;
use crate::keyboard::EditorKeyInput;
use me_ui::UiTree;
use std::time::{Duration, Instant};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

pub(crate) fn verify(fixture: &Path, native_root: &Path) -> Result<(), String> {
    let mut native = EditorState::for_project(native_root.to_path_buf(), native_root.join("assets"));
    let replacement = native::prepare(&mut native, native_root, true).ok_or("UI replay could not open the MEgine project")?;
    let app = replacement.app;
    let mut state = replacement.state;
    let _reporter = replacement.reporter;
    state.external_projects = State::with_registry(Registry::memory());
    state.scene_dirty = true;
    state.selected = app.world.iter_entities().next().map(|entity| entity.id());
    let selected = state.selected;
    let history = app.world.resource::<me_scene::TransactionLog>().undo_len();
    let mut replay = Replay { app, state, controls: EditorInputController::default(), size: [1600.0, 900.0] };
    replay.open(OPEN_EXTERNAL)?;
    require(matches!(replay.ui().dialog, Some(Dialog::Settings)) && !replay.ui().registry.busy(), "disabled menu probed instead of opening settings")?;
    replay.click("ExternalAdapter_0")?;
    replay.click("ExternalCancel")?;
    replay.open(OPEN_EXTERNAL)?;
    replay.text_path(fixture)?;
    replay.key(KeyCode::Escape, ModifiersState::empty());
    require(!replay.ui().routed() && !replay.ui().registry.busy() && replay.ui().focus == "Menu_File", "Escape did not cancel folder selection")?;
    replay.open(OPEN_EXTERNAL)?;
    replay.text_path(fixture)?;
    replay.click("ExternalSubmit")?;
    replay.click("ExternalCancel")?;
    let _ = poll_effect(&mut replay.state, None);
    require(!replay.ui().routed() && !replay.ui().registry.busy(), "cancelled adapter request remained active")?;
    replay.open(OPEN_EXTERNAL)?;
    replay.text_path(fixture)?;
    replay.click("ExternalSubmit")?;
    let deadline = Instant::now() + Duration::from_secs(20);
    while replay.ui().frame().is_none() {
        let _ = poll_effect(&mut replay.state, None);
        require(Instant::now() < deadline, "UI replay did not receive a preview frame")?;
        std::thread::sleep(Duration::from_millis(5));
    }
    require(replay.ui().frame().is_some_and(|(_, frame)| frame.dimensions() == (320, 240)), "incorrect UI preview size")?;
    let (asset_index, query) = replay.ui().session().and_then(|session| session.data.assets.entries().iter().enumerate()
        .find(|(_, asset)| asset.kind == "scene").map(|(index, asset)| (index, asset.path.to_uppercase())))
        .ok_or("fixture has no scene asset to search")?;
    replay.click("ExternalAssetSearch")?;
    require(replay.ui().ime_field() == Some("ExternalAssetSearch"), "asset search did not own IME focus")?;
    crate::keyboard::handle_ime_commit(&mut replay.state, &query);
    let name = format!("ExternalAsset_{asset_index}");
    require(crate::workspace::find_rect(&replay.layout(), &name).is_some(), "asset path search did not find scene")?;
    replay.click(&name)?;
    require(replay.ui().ime_field().is_none(), "asset search retained IME after selecting a result")?;
    replay.click("ExternalClearAssetSearch")?;
    require(replay.ui().asset_query.is_empty(), "clearing asset search did not restore the tree")?;
    for size in [[1600.0, 900.0], [1024.0, 720.0], [880.0, 640.0]] {
        replay.size = size;
        let tree = replay.layout();
        for name in ["ExternalAssetRoot", "ExternalFrame", "ExternalPreviewViewport", "ExternalReportTab", OPEN_NATIVE] {
            let rect = crate::workspace::find_rect(&tree, name).ok_or_else(|| format!("{name} missing at {size:?}"))?;
            require(rect.x >= 0.0 && rect.y >= 0.0 && rect.x + rect.width <= size[0] + 1.0 && rect.y + rect.height <= size[1] + 1.0, "external workspace control exceeded the window")?;
        }
    }
    replay.ui_mut().left_width = 200.0;
    replay.click("ExternalHierarchyTab")?;
    replay.click("ExternalReportTab")?;
    let script = replay.ui().report_issues().iter().position(|issue| issue.code == "SCRIPT_UNSUPPORTED").ok_or("UI report lost the script issue")?;
    replay.click(&format!("ExternalIssue_{script}"))?;
    replay.click("ExternalLocate")?;
    require(matches!(replay.ui().selected, Some(Selection::Component(_))) && replay.ui().content == Content::Details, "Locate did not open the script component")?;
    let tree = replay.layout();
    require(crate::workspace::find_rect(&tree, "ExternalField___type__").is_some(), "Locate did not show the source component type")?;
    replay.click("ExternalReferencesTab")?;
    let tree = replay.layout();
    require(tree.iter().any(|(_, node)| node.name.starts_with("ExternalTarget_")), "script target is not navigable")?;
    for key in [KeyCode::KeyS, KeyCode::KeyZ, KeyCode::KeyY, KeyCode::KeyX, KeyCode::KeyP] { replay.key(key, ModifiersState::CONTROL); }
    replay.key(KeyCode::Delete, ModifiersState::empty());
    replay.key(KeyCode::F2, ModifiersState::empty());
    require(replay.state.scene_dirty && !replay.state.is_playing && replay.state.selected == selected
        && replay.app.world.resource::<me_scene::TransactionLog>().undo_len() == history, "external shortcuts changed the native draft")?;
    replay.check_creator_exit_guards()?;
    let selected = replay.state.selected;
    replay.open(OPEN_NATIVE)?;
    replay.text_path(fixture)?;
    replay.click("ExternalSubmit")?;
    require(replay.ui().active() && replay.ui().error.is_some(), "native preflight accepted a Creator project")?;
    replay.click("ExternalCancel")?;
    replay.click(OPEN_NATIVE)?;
    replay.text_path(native_root)?;
    replay.click("ExternalSubmit")?;
    require(!replay.ui().active() && replay.ui().frame().is_none() && replay.state.scene_dirty && replay.state.selected == selected,
        "opening the suspended MEgine project did not restore its draft")?;
    Ok(())
}

fn require(value: bool, failure: &str) -> Result<(), String> {
    if value { Ok(()) } else { Err(failure.into()) }
}

struct Replay { app: App, state: EditorState, controls: EditorInputController, size: [f32; 2] }

impl Replay {
    fn ui(&self) -> &State { &self.state.external_projects }
    fn ui_mut(&mut self) -> &mut State { &mut self.state.external_projects }
    fn layout(&mut self) -> UiTree {
        crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, self.size[0], self.size[1])
    }

    fn click(&mut self, name: &str) -> Result<(), String> {
        let tree = self.layout();
        let rect = crate::workspace::find_rect(&tree, name).ok_or_else(|| format!("UI replay control {name} missing"))?;
        let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        let hit = crate::controls_ctx::hover_name(&tree, x, y);
        if hit != name { return Err(format!("UI replay control {name} hit {hit} at {x}, {y}")); }
        self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        self.controls.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut self.state, &mut self.app, None);
        self.controls.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut self.state, &mut self.app, None);
        Ok(())
    }

    fn open(&mut self, option: &str) -> Result<(), String> {
        self.click("Menu_File")?;
        self.click("MenuSub_file-open-project")?;
        self.click(option)
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.controls.modifiers = ModifiersState::empty();
    }

    fn text_path(&mut self, path: &Path) -> Result<(), String> {
        self.click("ExternalPath")?;
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        crate::keyboard::handle_ime_commit(&mut self.state, path.to_str().ok_or("invalid replay path")?);
        Ok(())
    }

    fn dispatch_window_close(&mut self) -> Result<(), String> {
        require(self.state.window_action.take() == Some(crate::state::WindowAction::Close), "preview skipped the guarded window close")?;
        crate::scene_leave::request(crate::scene_leave::Action::Exit, &mut self.state, &mut self.app, None);
        Ok(())
    }

    fn check_creator_exit_guards(&mut self) -> Result<(), String> {
        use crate::state::ActiveModal;
        let before = self.state.mixer.asset.clone();
        self.state.mixer.edit(|asset| {
            asset.scene_load_policy = match asset.scene_load_policy {
                me_project::audio_mixer::SceneLoadMixerPolicy::ResetToStartupSnapshot => me_project::audio_mixer::SceneLoadMixerPolicy::KeepCurrentSnapshot,
                me_project::audio_mixer::SceneLoadMixerPolicy::KeepCurrentSnapshot => me_project::audio_mixer::SceneLoadMixerPolicy::ResetToStartupSnapshot,
            };
        })?;
        require(self.state.mixer.dirty(), "fixture did not create a dirty authoring mixer")?;
        self.state.enter_play_mode(&mut self.app);
        require(self.state.is_playing && self.state.play_restore.pre_play_dirty, "fixture did not suspend a dirty Play session")?;
        self.key(KeyCode::KeyP, ModifiersState::CONTROL);
        self.key(KeyCode::KeyS, ModifiersState::CONTROL);
        require(self.state.is_playing && self.state.mixer.dirty(), "preview leaked Play or Save shortcut into the native workspace")?;
        self.click("WinCloseBtn")?;
        self.dispatch_window_close()?;
        require(self.state.active_modal == ActiveModal::AudioMixerLeave, "preview title close missed the Mixer prompt")?;
        require(crate::workspace::find_rect(&self.layout(), "MixerLeaveCancel").is_some(), "Mixer prompt was not visible above Creator preview")?;
        self.key(KeyCode::Enter, ModifiersState::empty());
        require(self.ui().active() && self.state.is_playing && self.state.mixer.dirty(), "default Cancel changed the suspended workspace")?;

        self.key(KeyCode::F4, ModifiersState::ALT);
        self.dispatch_window_close()?;
        self.key(KeyCode::Tab, ModifiersState::SHIFT);
        self.key(KeyCode::Enter, ModifiersState::empty());
        require(self.state.active_modal == ActiveModal::SceneLeave && self.state.mixer.dirty(), "Mixer discard took effect before the scene decision")?;
        self.click("SceneLeaveCancel")?;
        require(self.ui().active() && self.state.is_playing && self.state.play_restore.pre_play_dirty && self.state.mixer.dirty()
            && self.state.window_action.is_none(), "cancelling the scene prompt lost a suspended draft or stopped Play")?;

        self.click("Menu_File")?;
        self.click("ExternalExit")?;
        self.dispatch_window_close()?;
        self.click("MixerLeaveDiscard")?;
        self.click("SceneLeaveDiscard")?;
        require(self.state.window_action.take() == Some(crate::state::WindowAction::CloseConfirmed), "affirmative exit did not reach the runner")?;

        // The replay intercepts CloseConfirmed and continues with native-project navigation.
        self.state.exit_play_mode(&mut self.app);
        self.state.mixer.asset = before;
        Ok(())
    }
}

#[cfg(test)]
const NATIVE_PICKER_SCENE: &str = "assets/scenes/Main.mscene.ron";

#[cfg(test)]
fn native_picker_fixture() -> (me_project::StagingDir, PathBuf) {
    use std::fs;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit/scene-tests");
    fs::create_dir_all(&base).unwrap();
    let fixture = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let destination = fixture.path().join("other");
    fs::create_dir_all(fixture.path().join("assets")).unwrap();
    fs::create_dir_all(destination.join("assets/scenes")).unwrap();
    crate::scene_document::save_scene_document(&destination.join(NATIVE_PICKER_SCENE), NATIVE_PICKER_SCENE, &crate::canvas_ops::new_2d_template()).unwrap();
    fs::write(destination.join(me_project::PROJECT_FILE), format!(r#"(name: "Other", engine_version: "1.0.0", startup_scene: "{NATIVE_PICKER_SCENE}")"#)).unwrap();
    (fixture, destination)
}

#[test]
fn native_picker_keeps_canvas_template_and_headless_source() -> Result<(), String> {
    use std::fs;
    let (fixture, destination) = native_picker_fixture();
    let path = destination.join(NATIVE_PICKER_SCENE);
    let source = br#"(schema_version: 95, name: "Overlay", entities: [])"#;
    fs::write(&path, source).unwrap();
    fs::write(destination.join(me_project::PROJECT_FILE), format!(r#"(name: "Overlay", engine_version: "2.0.0", template: Some(Canvas2D), startup_scene: "{NATIVE_PICKER_SCENE}")"#)).unwrap();
    let mut state = EditorState::for_replay(fixture.path());
    {
        let next = native::prepare(&mut state, &destination, true).ok_or("headless project switch failed")?;
        assert!(next.state.canvas_project);
        assert_eq!(next.state.active_scene_path.as_deref(), Some(path.as_path()));
        assert_eq!(fs::read(&path).unwrap(), source);
    }
    let mut next = native::prepare(&mut state, &destination, false).ok_or("native project switch failed")?;
    next.state.finish_native_startup_assets();
    assert!(next.state.canvas_project && next.state.auto_convert_legacy_scenes_on_load);
    assert_eq!(next.scene.as_deref(), Some(path.as_path()));
    Ok(())
}

#[test]
fn scene_leave_native_picker_waits_for_save_cancel_or_explicit_discard() -> Result<(), String> {
    use crate::state::ActiveModal;
    use std::fs;
    let (fixture, destination) = native_picker_fixture();
    let root = fixture.path();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.to_path_buf(), root.join("assets"));
    state.external_projects = State::with_registry(Registry::memory());
    state.new_2d_scene(&mut app);
    state.spawn_gameobject("empty", None, &mut app);
    let selected = state.selected;
    let blocker = root.join("blocked");
    fs::write(&blocker, b"keep").unwrap();
    state.active_scene_path = Some(blocker.join("Draft.mscene.ron"));
    let mut replay = Replay { app, state, controls: EditorInputController::default(), size: [1024.0, 720.0] };
    replay.open(OPEN_NATIVE)?;
    replay.text_path(&destination)?;
    replay.click("ExternalSubmit")?;
    assert_eq!(replay.state.active_modal, ActiveModal::SceneLeave);
    replay.click("SceneLeaveSave")?;
    assert!(replay.ui().effect.is_none() && replay.state.scene_dirty && replay.state.selected == selected);
    replay.click("SceneLeaveCancel")?;
    assert!(replay.ui().effect.is_none() && replay.state.active_modal == ActiveModal::None);
    replay.click("ExternalSubmit")?;
    replay.click("SceneLeaveDiscard")?;
    let next = poll_effect(&mut replay.state, None).ok_or("project switch was not resumed")?;
    assert!(me_project::same_directory(&next.state.project_root, &destination));
    assert_eq!(next.state.active_scene_path, Some(destination.join(NATIVE_PICKER_SCENE)));
    assert!(next.state.asset_index.iter().any(|entry| entry.path.ends_with(NATIVE_PICKER_SCENE)));
    assert!(next.state.frame_timing.profiler_recording && !next.state.frame_timing.profiler_start_pending);
    Ok(())
}

#[test]
fn native_picker_publishes_the_initial_asset_index_once() -> Result<(), String> {
    let (fixture, destination) = native_picker_fixture();
    let mut state = EditorState::for_project(fixture.path().to_path_buf(), fixture.path().join("assets"));
    let region = me_ui::UiRect { x: 32769.0, y: 0.0, width: 600.0, height: 450.0 };
    state.native_docks.test_region(1, region);
    state.ui_scale_factor = 1.5;
    state.open_menu = crate::state::OpenMenu::HierContext;
    assert!(native::prepare(&mut state, &fixture.path().join("missing"), false).is_none());
    assert!(state.external_projects.error.is_some());
    assert_eq!(state.native_docks.region(1), Some(region));

    let mut next = native::prepare(&mut state, &destination, false).ok_or("native project switch could not be prepared")?;
    assert!(next.state.native_docks.enabled());
    assert_eq!(next.state.ui_scale_factor, 1.5);
    assert!(next.state.native_docks.regions().is_empty());
    assert_eq!(next.state.native_docks.popup_rect(1.5), None);
    assert_eq!(next.state.open_menu, crate::state::OpenMenu::None);
    assert_eq!(next.state.asset_index_revision, 0);
    assert!(next.state.asset_index.is_empty());
    assert_eq!(next.scene, Some(destination.join(NATIVE_PICKER_SCENE)));
    next.state.finish_native_startup_assets();
    assert_eq!(next.state.asset_index_revision, 1);
    assert!(next.state.asset_index.iter().any(|entry| entry.path.ends_with(NATIVE_PICKER_SCENE)));
    next.state.finish_native_startup_assets();
    assert_eq!(next.state.asset_index_revision, 1);
    assert!(me_project::same_directory(&state.project_root, fixture.path()));
    Ok(())
}

#[test]
fn native_picker_starts_profiler_on_first_drawable_panel() -> Result<(), String> {
    let (fixture, destination) = native_picker_fixture();
    let root = fixture.path();
    let mut state = EditorState::for_project(root.to_path_buf(), root.join("assets"));
    let mut next = native::prepare(&mut state, &destination, false).ok_or("native project switch could not be prepared")?;
    assert!(!crate::dock_host::panel_visible(&next.state, "profiler"));
    assert!(!next.state.frame_timing.profiler_recording && next.state.frame_timing.profiler_start_pending);
    next.state.start_pending_profiler(false);
    assert!(!next.state.frame_timing.profiler_recording && next.state.frame_timing.profiler_start_pending);
    next.state.open_dock_panel("profiler", "Profiler", &["project", "console"]);
    let drawable = crate::dock_host::panel_visible_on(&next.state, "profiler", true, |_| false);
    assert!(drawable);
    next.state.start_pending_profiler(drawable);
    assert!(next.state.frame_timing.profiler_recording && !next.state.frame_timing.profiler_start_pending);
    Ok(())
}

/// Optional integration check for a local project. Exercise the same asynchronous
/// registry, editor input, GPU image upload and viewport clipping as the native UI.
#[test]
#[ignore = "requires ME_EXTERNAL_TEST_PROJECT, ME_EXTERNAL_TEST_DOCUMENTS and a GPU"]
fn external_creator_gpu_project_switches_documents() {
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    let root = PathBuf::from(std::env::var_os("ME_EXTERNAL_TEST_PROJECT").unwrap());
    let engine = std::env::var_os("ME_EXTERNAL_TEST_ENGINE").map(PathBuf::from);
    let documents = std::env::var("ME_EXTERNAL_TEST_DOCUMENTS").unwrap();
    let paths = documents.split(';').collect::<Vec<_>>();
    assert!(paths.len() >= 2);
    let mut state = EditorState::default();
    open_cli(&mut state, &root, Some(paths[0]), engine.as_deref()).unwrap();
    let mut replay = Replay {
        app: crate::build_editor_app(true), state, controls: EditorInputController::default(), size: [1600.0, 900.0],
    };
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, 1600, 900);
    let mut comp = crate::EditorCompositor::new(gpu.clone(), output.format);
    let evidence = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E459/ui");
    std::fs::create_dir_all(&evidence).unwrap();
    let mut asset_index = None;
    for (index, path) in paths.into_iter().enumerate() {
        let start = Instant::now();
        if index != 0 {
            if replay.ui().project_scenes { replay.click("ExternalAssetsMode").unwrap(); }
            replay.click("ExternalAssetSearch").unwrap();
            replay.key(KeyCode::KeyA, ModifiersState::CONTROL);
            crate::keyboard::handle_ime_commit(&mut replay.state, path);
            let row = replay.ui().session().unwrap().data.assets.entries().iter().position(|item| item.path == path).unwrap();
            let target = format!("ExternalAsset_{row}");
            replay.click(&target).unwrap();
            replay.click(&target).unwrap();
        }
        let mut last_phase = String::new();
        loop {
            let _ = poll_effect(&mut replay.state, None);
            assert!(replay.ui().blocked.is_none(), "opening the Creator project was rejected");
            if let Some(message) = replay.ui().registry.scan_status() {
                let phase = message.split('·').next().unwrap_or_default().trim();
                if phase != last_phase {
                    let tree = replay.layout();
                    assert!(crate::workspace::find_rect(&tree, "ExternalProgress").is_some());
                    println!("progress: {message}");
                    last_phase = phase.to_owned();
                }
            }
            if !replay.ui().registry.busy() && replay.ui().preview.receiver.is_none() { break; }
            assert!(start.elapsed() < Duration::from_secs(300));
            std::thread::sleep(Duration::from_millis(5));
        }
        let ui = replay.ui();
        let scene = ui.scene().expect("Expected a selected scene or prefab");
        assert_eq!(scene.path, path);
        let assets = &ui.session().unwrap().data.assets;
        if let Some(previous) = &asset_index { assert!(Arc::ptr_eq(previous, assets)); }
        asset_index = Some(Arc::clone(assets));
        let (_, frame) = ui.frame().expect("expected visible preview");
        assert!(frame.pixels().any(|pixel| pixel != frame.get_pixel(0, 0)));
        let frame = Arc::clone(frame);
        println!("open {path} = {:?}, {} nodes, {:?} preview", start.elapsed(), scene.nodes.len(), frame.dimensions());
        let tree = replay.layout();
        let viewport = crate::workspace::find_rect(&tree, "ExternalFrame").unwrap();
        assert!(viewport.width > 100. && viewport.height > 100.);
        let paint = comp.collect_ui_paint(&tree);
        comp.set_external_frame(Some(&frame));
        comp.render_frame(&[], Default::default(), false, &paint, &output.view, [1600, 900]);
        let pixels = output.readback_rgba8(&gpu).unwrap();
        let result = image::RgbaImage::from_raw(1600, 900, pixels).unwrap();
        let inside = image::imageops::crop_imm(&result, viewport.x as u32, viewport.y as u32, viewport.width as u32, viewport.height as u32);
        let mut colors = std::collections::BTreeSet::new();
        for pixel in inside.to_image().pixels() { colors.insert(pixel.0); if colors.len() > 16 { break; } }
        assert!(colors.len() > 16, "composited viewport is empty");
        result.save(evidence.join(format!("workspace-{index}.png"))).unwrap();
        if let Ok(node_name) = std::env::var("ME_EXTERNAL_TEST_HIDE")
            && let Some((row, object)) = view::node_rows(replay.ui()).iter().enumerate().find_map(|(row, (node, _))| {
                (node.name == node_name).then_some((row, node.object_index))
            })
        {
            let settle = |replay: &mut Replay| {
                let start = Instant::now();
                while replay.ui().preview.receiver.is_some() {
                    let _ = poll_effect(&mut replay.state, None);
                    assert!(start.elapsed() < Duration::from_secs(20));
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            replay.ui_mut().pages.nodes = row;
            let before = replay.ui().session().unwrap().report().source_reads;
            replay.click(&format!("ExternalNodeVisibility_{object}")).unwrap();
            settle(&mut replay);
            let (_, filtered) = replay.ui().frame().unwrap();
            assert_ne!(filtered.as_raw(), frame.as_raw());
            let filtered = Arc::clone(filtered);
            let hidden_tree = replay.layout();
            let paint = comp.collect_ui_paint(&hidden_tree);
            comp.set_external_frame(Some(&filtered));
            comp.render_frame(&[], Default::default(), false, &paint, &output.view, [1600, 900]);
            let pixels = output.readback_rgba8(&gpu).unwrap();
            image::RgbaImage::from_raw(1600, 900, pixels).unwrap()
                .save(evidence.join(format!("workspace-{index}-filtered.png"))).unwrap();
            println!("hide {node_name}, {} suppressed nodes", replay.ui().preview.suppressed.len());
            replay.click("ExternalShowAll").unwrap();
            settle(&mut replay);
            assert_eq!(replay.ui().frame().unwrap().1.as_raw(), frame.as_raw());
            assert_eq!(replay.ui().session().unwrap().report().source_reads, before);
            assert!(replay.ui().preview.hidden.is_empty());
        }
    }
}
