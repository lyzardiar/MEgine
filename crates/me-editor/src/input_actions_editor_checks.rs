use std::{fs, path::{Path, PathBuf}};

use me_platform::{KeyCode as Key, MouseButton as Mouse, action_model::{InputActionAsset, InputBinding, InputTrigger}};
use me_scene::transaction::TransactionLog;
use me_ui::{UiRect, UiTree, WidgetKind};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

use super::*;
use crate::{control_actions::handle_unity_command, controls::EditorInputController, workspace::{find_rect, layout_published_workspace}};

struct Editor {
    app: App,
    state: EditorState,
    input: EditorInputController,
    path: PathBuf,
    capture: Option<&'static [u32; 2]>,
}

type Check<T = ()> = Result<T, String>;

impl Editor {
    fn new(project: &Path) -> Check<Self> {
        let assets = project.join("assets");
        fs::create_dir_all(&assets).map_err(|err| err.to_string())?;
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(project.to_path_buf(), assets);
        state.new_2d_scene(&mut app);
        Ok(Self { app, state, input: EditorInputController::default(), path: project.join(INPUT_ACTIONS_PATH), capture: None })
    }

    fn tree(&mut self) -> UiTree { layout_published_workspace(&mut self.app, &self.state, 1600.0, 1050.0) }

    fn narrow(&mut self) -> UiTree {
        layout_published_workspace(&mut self.app, &self.state, 1003.0, 936.0)
    }

    fn capture(&self, tree: &UiTree, name: &str) -> Check {
        let Some(&size) = self.capture else { return Ok(()); };
        let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()).map_err(|err| err.to_string())?;
        let target = me_gpu::OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
        let mut compositor = crate::compositor::EditorCompositor::new(gpu.clone(), target.format);
        let paint = compositor.collect_ui_paint(tree);
        compositor.render_frame(&[], crate::overlay_cfg(&self.app, &self.state), false, &paint, &target.view, size);
        let rgba = target.readback_rgba8(&gpu).map_err(|err| err.to_string())?;
        let path = self.path.parent().and_then(Path::parent).ok_or("missing capture project")?.join(name);
        image::RgbaImage::from_raw(size[0], size[1], rgba).ok_or("invalid capture dimensions")?.save(path).map_err(|err| err.to_string())
    }

    fn command(&mut self, id: &str) -> Check {
        require(handle_unity_command(id, &mut self.state, &mut self.app, None), format!("unhandled command {id}"))
    }

    fn click(&mut self, tree: &UiTree, id: &str) -> Check {
        let rect = find_rect(tree, id).ok_or_else(|| format!("{id} missing"))?;
        let point = center(rect);
        require(hover_name(tree, point[0], point[1]) == id, format!("{id} center is not hit-testable"))?;
        self.pointer(tree, point, MouseButton::Left);
        Ok(())
    }

    fn pointer(&mut self, tree: &UiTree, [x, y]: [f32; 2], button: MouseButton) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(button, edge, tree, &mut self.state, &mut self.app, None);
        }
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn insert(&mut self, value: &str) {
        self.input.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(value) }, &mut self.state, &mut self.app, None);
    }

    fn overwrite(&mut self, n: usize, value: &str) {
        for _ in 0..n { self.key(KeyCode::Backspace, ModifiersState::empty()); }
        self.insert(value);
    }

    fn scene(&self) -> (bool, usize, usize) {
        let history = self.app.world.resource::<TransactionLog>();
        (self.state.scene_dirty, history.undo_len(), history.redo_len())
    }

    fn asset(&self) -> Check<InputActionAsset> { InputActionAsset::load(&self.path).map_err(|err| err.to_string()) }
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn require(ok: bool, message: impl Into<String>) -> Check {
    if ok { Ok(()) } else { Err(message.into()) }
}

fn host(tree: &UiTree, surface: Surface) -> Check {
    require(find_rect(tree, surface.node()).is_some(), format!("{surface:?} host missing"))
}

fn field<'a>(tree: &'a UiTree, id: &str) -> Check<(&'a str, [f32; 4])> {
    tree.iter().find_map(|(_, n)| match &n.kind {
        WidgetKind::TextInput { value, .. } if n.name == id => Some((value.as_str(), n.style.border_color)),
        _ => None,
    }).ok_or_else(|| format!("missing field {id}"))
}

fn button_label<'a>(tree: &'a UiTree, name: &str) -> Check<&'a str> {
    let label = format!("{name}::lbl");
    tree.iter().find_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } if n.name == label => Some(text.as_str()),
        _ => None,
    }).ok_or_else(|| format!("{name} label missing"))
}

fn option_id(tree: &UiTree, label: &str) -> Check<String> {
    tree.iter().find_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } if text == label => n.parent.and_then(|id| tree.get(id)).map(|button| button.name.clone()),
        _ => None,
    }).ok_or_else(|| format!("missing picker option {label}"))
}

/// Reusable by the single Editor --verify-input-actions runner. Pass a fresh project directory.
pub(crate) fn iab_01(project: &Path, capture: bool) -> Check<String> {
    let mut editor = Editor::new(project)?;
    editor.capture = capture.then_some(&[1600, 1050]);
    editor.command("CreateEmptyBtn")?;
    editor.state.scene_dirty = false;
    let scene = editor.scene();
    require(scene.1 > 0, "the scene undo sentinel was not created")?;

    editor.command("OpenProjectSettingsBtn")?;
    let tree = editor.tree();
    editor.click(&tree, "SettingsCat_Input")?;
    let tree = editor.tree();
    host(&tree, Surface::Settings)?;
    require(find_rect(&tree, "InputLegacyBanner").is_some() && !project.join("ProjectSettings").exists(), "legacy preview must be read-only")?;
    let input_category = SETTINGS_NAV.iter().position(|entry| entry.3 == SettingsCategory::InputActions).ok_or("Input Actions category missing")?;
    require(editor.state.input_actions.settings_nav == Some(input_category), "Input Actions category did not receive focus")?;
    for index in input_category + 1..SETTINGS_NAV.len() {
        editor.key(KeyCode::Tab, ModifiersState::empty());
        require(editor.state.input_actions.settings_nav == Some(index), format!("Tab skipped SettingsNav category {}", SETTINGS_NAV[index].0))?;
    }
    editor.key(KeyCode::Tab, ModifiersState::empty());
    require(editor.state.input_actions.panel.borrow().focus_id() == Some("Btn_CreateInputActions"), "SettingsNav did not advance to Create")?;
    editor.key(KeyCode::Tab, ModifiersState::SHIFT);
    require(editor.state.input_actions.settings_nav == Some(SETTINGS_NAV.len() - 1), "Shift+Tab did not return to SettingsNav")?;
    editor.key(KeyCode::Tab, ModifiersState::empty());
    editor.key(KeyCode::Enter, ModifiersState::empty());
    let baseline = fs::read(&editor.path).map_err(|err| err.to_string())?;
    require(editor.asset()?.maps.iter().map(|map| map.actions.len()).eq([10, 2]), "Create must persist 12 built-in actions")?;
    require(editor.scene() == scene, "Create changed scene history or dirty flag")?;
    let tree = editor.tree();
    let dialog = find_rect(&tree, "ModalDialog").ok_or("Project Settings dialog missing")?;
    require((dialog.width, dialog.height) == (720.0, 470.0), "default Project Settings dimensions changed")?;
    let group = find_rect(&tree, "MapRow_0").ok_or("wide action group row missing")?;
    let primary = find_rect(&tree, "Btn_BindSlot_0_0_0").ok_or("wide primary slot missing")?;
    let secondary = find_rect(&tree, "Btn_BindSlot_0_0_1").ok_or("wide secondary slot missing")?;
    let action = find_rect(&tree, "Inp_ActionName_0_0").ok_or("wide action name missing")?;
    require(group.x + group.width < action.x && (action.y, primary.y) == (primary.y, secondary.y) && primary.x + primary.width <= secondary.x,
        "default settings did not lay out a separate group column and one action row")?;
    editor.capture(&tree, "settings-wide.png")?;
    editor.click(&tree, "MapRow_1")?;
    let tree = editor.tree();
    editor.click(&tree, "Btn_BindSlot_1_0_0")?;
    editor.key(KeyCode::KeyI, ModifiersState::empty());
    let tree = editor.tree();
    assert_conflict_buttons(&tree, false)?;
    editor.capture(&tree, "settings-wide-conflict.png")?;
    editor.key(KeyCode::Escape, ModifiersState::empty());
    editor.command("CloseModalBtn")?;

    editor.command("Win_InputActions")?;
    let tree = editor.tree();
    host(&tree, Surface::Dock)?;
    select_map(&mut editor, tree, 1, false)?;
    let tree = editor.tree();
    editor.click(&tree, "Btn_InputAddAction_1")?;
    let tree = editor.tree();
    let id = "Inp_ActionName_1_2";
    let initial = field(&tree, id)?.0.chars().count();
    editor.overwrite(initial, "Jump/2");
    let tree = editor.tree();
    require(field(&tree, id)? == ("Jump/2", pk::ERR), "invalid action name must be outlined")?;
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    require(fs::read(&editor.path).map_err(|err| err.to_string())? == baseline, "invalid save changed the project file")?;
    editor.overwrite("Jump/2".len(), "Dash");
    let tree = editor.tree();
    editor.click(&tree, PROJECT_ROW)?;
    let tree = editor.tree();
    host(&tree, Surface::Inspector)?;
    require(field(&tree, id)?.0 == "Dash", "Inspector did not inherit the unsaved Dock draft")?;
    editor.state.open_project_assets_dir(project.to_owned());
    require(!editor.state.asset_index.iter().any(|entry| entry.path == editor.path), "configuration appeared in the asset index")?;

    let tree = editor.tree();
    editor.click(&tree, PROJECT_ROW)?;
    let tree = editor.tree();
    editor.click(&tree, "Btn_BindSlot_1_2_0")?;
    editor.key(KeyCode::ShiftLeft, ModifiersState::SHIFT);
    let tree = editor.tree();
    editor.click(&tree, "Btn_SlotDropdown_1_2_1")?;
    let tree = editor.tree();
    let option = option_id(&tree, "Mouse Right")?;
    editor.click(&tree, &option)?;
    editor.command("OpenProjectSettingsBtn")?;
    let tree = editor.tree();
    host(&tree, Surface::Settings)?;
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    let tree = editor.tree();
    require(button_label(&tree, "Btn_BindSlot_1_2_1")?.contains("Unbound"), "undo did not clear Mouse Right in the Settings draft")?;
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    let tree = editor.tree();
    require(button_label(&tree, "Btn_BindSlot_1_2_1")? == "Mouse Right", "redo did not restore Mouse Right in the Settings draft")?;
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);

    let asset = editor.asset()?;
    let bindings = asset.action("UI/Dash").ok_or("saved Dash missing")?.bindings;
    require(bindings == [
        InputBinding::new(InputTrigger::Key(Key::ShiftLeft)), InputBinding::new(InputTrigger::Mouse(Mouse::Right)),
    ], format!("unexpected saved slots: {bindings:?}"))?;
    require(!editor.path.with_extension("ron.meta").exists() && editor.scene() == scene, "sidecar, scene dirty or scene history changed")?;
    Ok("IAB-01 PASS 720x470 Settings with separate map column and single-line dual slots, horizontal conflict card, three hosts, legacy/Create, local edit/history and scene isolation".into())
}

fn select_map(editor: &mut Editor, mut tree: UiTree, map: usize, narrow: bool) -> Check {
    if find_rect(&tree, "Btn_InputMapDropdown").is_some() {
        editor.click(&tree, "Btn_InputMapDropdown")?;
        tree = if narrow { editor.narrow() } else { editor.tree() };
    }
    editor.click(&tree, &format!("MapRow_{map}"))
}

/// Reusable by the shared runner. Exercises the real native keyboard route at 200 logical pixels.
pub(crate) fn iab_12(project: &Path, capture: bool) -> Check<String> {
    use me_ui::{DockNode, DockTab, SplitAxis};
    let mut editor = Editor::new(project)?;
    editor.capture = capture.then_some(&[1003, 936]);
    editor.command("Win_InputActions")?;
    editor.state.show_activity_bar = false;
    editor.state.dock.maximized = None;
    editor.state.dock.floating.clear();
    editor.state.dock.main = DockNode::Split {
        axis: SplitAxis::Horizontal, ratio: 0.8001,
        first: Box::new(DockNode::Tabs { tabs: vec![DockTab::new("scene", "Scene", true)], active: 0 }),
        second: Box::new(DockNode::Tabs { tabs: vec![DockTab::new(ID, TITLE, true)], active: 0 }),
    };
    let tree = editor.narrow();
    let dock = find_rect(&tree, Surface::Dock.node()).ok_or("Input Actions dock host missing")?;
    require((dock.width - 200.0).abs() < 0.01, format!("invalid dock width: {dock:?}"))?;
    editor.click(&tree, "Btn_CreateInputActions")?;
    let tree = editor.narrow();
    select_map(&mut editor, tree, 1, true)?;
    let id = "Btn_BindSlot_1_0_0";
    let code = ModifiersState::empty();
    for activation in [KeyCode::Enter, KeyCode::Space] {
        let tree = editor.narrow();
        let rect = find_rect(&tree, id).ok_or("primary capture button missing at 200px")?;
        require((rect.width - 122.0).abs() < 0.01 && rect.x >= dock.x && rect.x + rect.width <= dock.x + dock.width, format!("invalid capture button rect: {rect:?}"))?;
        let mut found = false;
        for _ in 0..48 {
            editor.key(KeyCode::Tab, code);
            if editor.state.input_actions.panel.borrow().focus_id() == Some(id) { found = true; break; }
        }
        require(found, "Tab never reached the primary capture button")?;
        editor.key(activation, code);
        require(editor.state.input_actions.panel.borrow().is_listening(), format!("{activation:?} self-recorded"))?;
        if activation == KeyCode::Enter {
            let tree = editor.narrow();
            let countdown = tree.iter().find_map(|(_, n)| (n.name == format!("{id}::countdown")).then_some(n)).ok_or("listening countdown missing")?;
            require(countdown.computed_rect.height == 2.0 && countdown.style.corner_radius == 0.0, "listening countdown must be 2px square")?;
            assert_hit_geometry(&tree, "Win_InputActions", dock)?;
            editor.capture(&tree, "dock-200-listening.png")?;
        }
        editor.key(KeyCode::KeyJ, code);
        require(!editor.state.input_actions.panel.borrow().is_listening(), "J did not finish capture")?;
        editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
        require(editor.asset()?.action("UI/Pause").is_some_and(|action| action.bindings[0] == InputBinding::new(InputTrigger::Key(Key::J))), "J was not saved")?;
    }
    let tree = editor.narrow();
    editor.click(&tree, id)?;
    editor.key(KeyCode::KeyI, code);
    let tree = editor.narrow();
    let card = find_rect(&tree, "InputConflictCard").ok_or("same-map conflict card missing at 200px")?;
    require(card.x >= dock.x && card.x + card.width <= dock.x + dock.width, "conflict card crossed its 200px parent")?;
    assert_conflict_buttons(&tree, true)?;
    assert_hit_geometry(&tree, "Win_InputActions", dock)?;
    editor.capture(&tree, "dock-200-conflict.png")?;
    editor.key(KeyCode::Escape, code);
    require(editor.state.input_actions.panel.borrow().focus_id() == Some(id), "Escape did not restore conflict slot focus")?;
    let tree = editor.narrow();
    editor.click(&tree, "Btn_SlotDropdown_1_0_0")?;
    let tree = editor.narrow();
    let popup = find_rect(&tree, "InputTriggerPickerPopup").ok_or("trigger picker missing")?;
    require(popup.width == 192.0 && popup.x >= dock.x && popup.x + popup.width <= dock.x + dock.width, "picker escaped its 200px dock")?;
    assert_hit_geometry(&tree, "InputTriggerPickerPopup", dock)?;
    editor.capture(&tree, "dock-200-picker.png")?;
    editor.key(KeyCode::Escape, code);

    let tree = editor.narrow();
    editor.click(&tree, id)?;
    editor.key(KeyCode::KeyQ, code);
    let baseline = fs::read(&editor.path).map_err(|err| err.to_string())?;
    editor.state.enter_play_mode(&mut editor.app);
    let tree = editor.narrow();
    require(find_rect(&tree, "InputPlaySandboxBanner").is_some(), "Play sandbox banner missing")?;
    editor.click(&tree, id)?;
    editor.key(KeyCode::F8, code);
    let binding = |app: &App| app.world.get_resource::<me_script::ScriptActionState>().and_then(|state| state.evaluator().binding_label("UI/Pause", 0));
    require(binding(&editor.app).as_deref() == Some("F8"), "panel rebind did not reach the live evaluator")?;
    let tree = editor.narrow();
    let mark = tree.iter().find_map(|(_, n)| (n.name == format!("{id}::ovr_bar")).then_some(n)).ok_or("override stripe missing")?;
    require(mark.computed_rect.width <= 4.0 && mark.style.corner_radius == 0.0, "override stripe must have square corners")?;
    assert_hit_geometry(&tree, "Win_InputActions", dock)?;
    editor.click(&tree, "Btn_ResetSlot_1_0_0")?;
    require(binding(&editor.app).as_deref() == Some("J"), "panel reset did not restore the live evaluator")?;
    editor.state.exit_play_mode(&mut editor.app);
    let tree = editor.narrow();
    require(binding(&editor.app).is_none() && button_label(&tree, id)? == "Q", "Stop did not clear the runtime view and restore the authoring draft")?;
    require(fs::read(&editor.path).map_err(|err| err.to_string())? == baseline
        && !project.join(me_platform::action_model::INPUT_OVERRIDES_PATH).exists(), "Play modified project or override files")?;
    Ok("IAB-12 PASS 200px dock, 122px capture button, 2px countdown, vertical conflict, 192px picker, zero overlap and center hits, Enter/Space and Play/Stop isolation".into())
}

fn assert_conflict_buttons(tree: &UiTree, vertical: bool) -> Check {
    let mut previous: Option<UiRect> = None;
    for id in ["Btn_ConflictSwap", "Btn_ConflictReplace", "Btn_ConflictCancel"] {
        let rect = find_rect(tree, id).ok_or_else(|| format!("{id} missing"))?;
        let [x, y] = center(rect);
        require(hover_name(tree, x, y) == id, format!("{id} center is obscured"))?;
        if let Some(prev) = previous {
            require(if vertical { prev.x == rect.x && prev.y + prev.height <= rect.y } else { prev.y == rect.y && prev.x + prev.width <= rect.x }, "conflict buttons have the wrong flow")?;
        }
        previous = Some(rect);
    }
    Ok(())
}

fn assert_hit_geometry(tree: &UiTree, root: &str, bounds: UiRect) -> Check {
    let mut buttons = Vec::<(&str, UiRect)>::new();
    for (_, node) in tree.iter() {
        let rect = node.computed_rect;
        let [x, y] = center(rect);
        if !matches!(node.kind, WidgetKind::Button { .. }) || node.style.hit_test_transparent { continue; }
        let mut ancestor = node.parent;
        while let Some(parent) = ancestor.and_then(|id| tree.get(id)) {
            if parent.name == root { break; }
            ancestor = parent.parent;
        }
        if ancestor.is_none() { continue; }
        let parent = node.parent.and_then(|id| tree.get(id)).ok_or_else(|| format!("missing parent for {}", node.name))?.computed_rect;
        require(rect.x >= parent.x - 0.01 && rect.x + rect.width <= parent.x + parent.width + 0.01 && rect.x + rect.width <= bounds.x + bounds.width + 0.01, format!("{} overflows parent", node.name))?;
        require(hover_name(tree, x, y) == node.name, format!("{} center is obscured", node.name))?;
        for &(name, other) in &buttons {
            let overlap_x = (rect.x + rect.width).min(other.x + other.width) - rect.x.max(other.x);
            let overlap_y = (rect.y + rect.height).min(other.y + other.height) - rect.y.max(other.y);
            require(overlap_x <= 0.01 || overlap_y <= 0.01, format!("{} overlaps {name}", node.name))?;
        }
        buttons.push((&node.name, rect));
    }
    require(!buttons.is_empty(), format!("{root} has no hit-tested buttons"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, check: impl FnOnce(&Path) -> Check<String>) {
        let evidence_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_1dc5b1e7");
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let project = evidence_dir.join(format!("{name}-{stamp}"));
        fs::create_dir_all(&project).expect("create IAB fixture path");
        let report = check(&project);
        let evidence = match &report { Ok(line) => line.clone(), Err(error) => format!("{name} FAIL {error}") };
        fs::write(evidence_dir.join(format!("{name}.txt")), format!("{evidence}\nfixture={}\n", project.display())).expect("write IAB evidence");
        println!("{evidence}");
        report.expect("IAB check");
    }

    #[test]
    fn iab_01_three_editor_entries() { run("iab_01", |path| iab_01(path, false)); }

    #[test]
    fn iab_12_keyboard_activation_edges() { run("iab_12", |path| iab_12(path, false)); }

    fn dirty_input_dock(editor: &mut Editor) -> Check {
        editor.command("Win_InputActions")?;
        let tree = editor.tree();
        editor.click(&tree, "Btn_CreateInputActions")?;
        let tree = editor.tree();
        select_map(editor, tree, 1, false)?;
        let tree = editor.tree();
        editor.click(&tree, "Btn_InputAddAction_1")?;
        let tree = editor.tree();
        editor.click(&tree, "Btn_BindSlot_1_0_0")?;
        let panel = editor.state.input_actions.panel.borrow();
        require(panel.is_dirty() && panel.is_listening(), "fixture did not create a dirty draft and active capture")
    }

    #[test]
    fn closing_input_actions_dock_cancels_capture_and_keeps_draft() {
        run("input_actions_dock_close", |project| {
            let mut editor = Editor::new(project)?;
            dirty_input_dock(&mut editor)?;
            let tree = editor.tree();
            let button = tree.iter().find_map(|(_, node)| {
                let (path, index) = crate::control_actions::parse_dock_tab_id(&node.name, "DockClose_")?;
                editor.state.dock.get_tab(&path, index).filter(|tab| tab.id == ID).map(|_| node.name.clone())
            }).ok_or("Input Actions close button missing")?;
            editor.click(&tree, &button)?;
            require(!editor.state.dock.is_tab_present(ID), "binding capture swallowed the dock close click")?;
            require(!editor.state.input_actions.panel.borrow().is_listening(), "closed dock retained a listening capture")?;
            editor.command("Win_InputActions")?;
            let tree = editor.tree();
            require(button_label(&tree, "Btn_BindSlot_1_0_0")? == "Escape" && editor.state.input_actions.panel.borrow().is_dirty(),
                "dock close changed the existing binding or discarded the shared draft")?;
            Ok("Input Actions dock close preserves draft and releases capture PASS".into())
        });
    }

    #[test]
    fn scene_file_shortcuts_release_capture_and_keep_project_input_actions() {
        run("input_actions_scene_files", |project| {
            let mut editor = Editor::new(project)?;
            dirty_input_dock(&mut editor)?;
            let original = fs::read(&editor.path).map_err(|error| error.to_string())?;
            editor.key(KeyCode::KeyS, ModifiersState::CONTROL | ModifiersState::SHIFT);
            require(editor.state.active_modal == ActiveModal::SceneSaveAs && !editor.state.input_actions.panel.borrow().is_listening(),
                "scene shortcut failed to release Input Actions capture")?;
            editor.insert("LocalScene");
            editor.key(KeyCode::Enter, ModifiersState::empty());
            let path = project.join("assets/Another.mscene.ron");
            me_scene::save_scene_ron(&path, &crate::canvas_ops::new_2d_template()).map_err(|error| error.to_string())?;
            editor.state.refresh_assets();
            editor.key(KeyCode::KeyO, ModifiersState::CONTROL);
            editor.insert("Another");
            editor.key(KeyCode::Enter, ModifiersState::empty());
            require(editor.state.active_scene_path == Some(path) && editor.state.input_actions.panel.borrow().is_dirty(),
                "scene switch discarded the shared Input Actions draft")?;
            require(fs::read(&editor.path).map_err(|error| error.to_string())? == original, "scene shortcut saved Input Actions")?;
            Ok("Scene file shortcuts preserve Input Actions PASS".into())
        });
    }

    #[test]
    fn workspace_leave_preserves_input_actions_on_conflict_and_later_cancel() {
        use crate::scene_leave::{self, Action};
        use crate::state::WindowAction;
        run("input_actions_workspace_leave", |project| {
            let mut editor = Editor::new(project)?;
            dirty_input_dock(&mut editor)?;
            let original = fs::read(&editor.path).map_err(|err| err.to_string())?;
            scene_leave::request(Action::Exit, &mut editor.state, &mut editor.app, None);
            require(scene_leave::title(&editor.state) == "Unsaved Input Actions" && !editor.state.input_actions.panel.borrow().is_listening(),
                "close missed the Input Actions prompt or failed to end binding capture")?;
            editor.key(KeyCode::Enter, ModifiersState::empty());
            require(editor.state.window_action.is_none() && editor.state.input_actions.panel.borrow().is_dirty(), "default Cancel lost the Input Actions draft")?;

            fs::write(&editor.path, b"external bytes").map_err(|err| err.to_string())?;
            scene_leave::request(Action::Exit, &mut editor.state, &mut editor.app, None);
            editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
            require(scene_leave::title(&editor.state) == "Unsaved Input Actions" && editor.state.window_action.is_none(), "failed save escaped the leave dialog")?;
            require(editor.state.input_actions.panel.borrow().is_dirty() && fs::read(&editor.path).map_err(|err| err.to_string())? == b"external bytes",
                "failed save overwrote the external revision or cleared the draft")?;
            editor.command("SceneLeaveCancel")?;

            editor.command("CreateEmptyBtn")?;
            let scene_before = editor.scene();
            scene_leave::request(Action::Project(project.join("AnotherProject")), &mut editor.state, &mut editor.app, None);
            require(scene_leave::title(&editor.state) == "Unsaved Input Actions", "project switch missed the Input Actions prompt")?;
            editor.command("SceneLeaveDiscard")?;
            require(scene_leave::title(&editor.state) == "Unsaved Scene Changes", "Input Actions discard did not advance to the scene prompt")?;
            let previous_path = editor.state.active_scene_path.take();
            let blocker = project.join("blocked");
            fs::write(&blocker, b"keep").map_err(|err| err.to_string())?;
            editor.state.active_scene_path = Some(blocker.join("Draft.mscene.ron"));
            editor.command("SceneLeaveSave")?;
            require(editor.state.active_modal == ActiveModal::SceneLeave && editor.state.input_actions.panel.borrow().is_dirty()
                && fs::read(&editor.path).map_err(|err| err.to_string())? == b"external bytes", "a later scene save failure lost the discarded draft or changed its external file")?;
            editor.state.active_scene_path = previous_path;
            editor.command("SceneLeaveCancel")?;
            require(editor.state.input_actions.panel.borrow().is_dirty() && editor.scene() == scene_before,
                "later cancellation lost the Input Actions draft or changed scene history")?;

            fs::write(&editor.path, original).map_err(|err| err.to_string())?;
            scene_leave::request(Action::Exit, &mut editor.state, &mut editor.app, None);
            editor.command("SceneLeaveSave")?;
            require(!editor.state.input_actions.panel.borrow().is_dirty() && editor.asset()?.maps[1].actions.len() == 3,
                "explicit Save did not persist the Input Actions draft")?;
            editor.command("SceneLeaveDiscard")?;
            require(editor.state.window_action == Some(WindowAction::CloseConfirmed), "the confirmed close did not reach the runner")?;
            Ok("Input Actions conflict, later cancel and guarded Save PASS".into())
        });
    }

    #[test]
    fn input_actions_external_changes_require_explicit_reload() {
        run("input_actions_external_changes", |project| {
            let mut editor = Editor::new(project)?;
            let mut external = InputActionAsset::builtin_default();
            external.save(&editor.path).map_err(|err| err.to_string())?;
            let read = |path: &Path| fs::read(path).map_err(|err| err.to_string());
            let original = read(&editor.path)?;
            editor.command("OpenProjectSettingsBtn")?;
            editor.command("SettingsCat_Input")?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_CreateInputActions")?;
            let tree = editor.tree();
            require(find_rect(&tree, "InputActionsAssetError").is_some() && read(&editor.path)? == original,
                "Create must preserve a file that appeared after the preview opened")?;
            editor.click(&tree, "Btn_InputReload")?;

            let tree = editor.tree();
            editor.click(&tree, "Btn_InputAddAction_0")?;
            external.maps[0].name = "External".into();
            external.save(&editor.path).map_err(|err| err.to_string())?;
            let external_bytes = read(&editor.path)?;
            editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
            let tree = editor.tree();
            require(find_rect(&tree, "InputActionsAssetError").is_some(), "Save conflict message missing")?;
            require(editor.state.input_actions.panel.borrow().is_dirty() && read(&editor.path)? == external_bytes,
                "Ctrl+S overwrote the external asset or lost the local draft")?;

            editor.command("CloseModalBtn")?;
            let tree = editor.tree();
            host(&tree, Surface::Settings)?;
            editor.click(&tree, "Btn_CloseSave")?;
            let tree = editor.tree();
            require(find_rect(&tree, "InputDraftCloseConfirm").is_some() && read(&editor.path)? == external_bytes,
                "Save & Close must leave the conflict and draft open")?;
            editor.click(&tree, "Btn_CloseCancel")?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_InputReload")?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_CancelInputReload")?;
            let tree = editor.tree();
            require(field(&tree, "Inp_MapName_0")?.0 == "Gameplay" && editor.state.input_actions.panel.borrow().is_dirty(),
                "Cancel Reload did not preserve the dirty draft")?;
            editor.click(&tree, "Btn_InputReload")?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_ConfirmInputReload")?;
            let tree = editor.tree();
            require(field(&tree, "Inp_MapName_0")?.0 == "External" && !editor.state.input_actions.panel.borrow().is_dirty(),
                "Confirmed Reload did not adopt the external revision")?;

            editor.command("CloseModalBtn")?;
            editor.command("Win_InputActions")?;
            let tree = editor.tree();
            host(&tree, Surface::Dock)?;
            require(field(&tree, "Inp_MapName_0")?.0 == "External", "Dock did not inherit the reloaded revision")?;
            editor.click(&tree, "Btn_InputAddAction_0")?;
            let corrupt = b"invalid RON";
            fs::write(&editor.path, corrupt).map_err(|err| err.to_string())?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_InputSave")?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_InputReload")?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_ConfirmInputReload")?;
            let tree = editor.tree();
            require(find_rect(&tree, "InputActionsAssetError").is_some() && read(&editor.path)? == corrupt
                && editor.state.input_actions.panel.borrow().is_dirty(), "Corrupt file or dirty draft was lost")?;

            fs::remove_file(&editor.path).map_err(|err| err.to_string())?;
            editor.click(&tree, "Btn_InputSave")?;
            require(!editor.path.exists() && editor.state.input_actions.panel.borrow().is_dirty(), "Save recreated a deleted asset")?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_InputReload")?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_ConfirmInputReload")?;
            let tree = editor.tree();
            require(find_rect(&tree, "InputLegacyBanner").is_some() && !editor.path.exists(), "Reload of deletion must open the default preview")?;
            editor.click(&tree, "Btn_CreateInputActions")?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_InputAddAction_0")?;
            let tree = editor.tree();
            editor.click(&tree, "Btn_InputSave")?;
            require(editor.asset()?.maps[0].actions.len() == 11 && !editor.state.input_actions.panel.borrow().is_dirty(),
                "Explicit creation after reload did not establish a baseline for saving")?;
            Ok("Input Actions external-change protection PASS".into())
        });
    }
}
