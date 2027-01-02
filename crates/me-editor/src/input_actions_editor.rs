use std::{cell::{Cell, RefCell}, collections::HashSet, path::Path};

use me_app::App;
use me_platform::{Modifiers, action_model::{INPUT_ACTIONS_PATH, ModifierMask}, input::InputEdge};
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

#[cfg(any(test, feature = "qa-harness"))]
#[path = "input_actions_editor_checks.rs"]
pub(crate) mod checks;

use crate::{controls_ctx::{hover_name, region_at}, input_actions_panel::{self as panel, InputActionsPanelState, PanelCommand}, keyboard::EditorKeyInput, kit, state::{ActiveModal, EditorState, FocusPanel, OpenMenu, SettingsCategory}, theme_ext::pk};
use crate::modal_windows::SETTINGS_NAV;

pub(crate) const ID: &str = "input_actions";
pub(crate) const TITLE: &str = "Input Actions";
const PROJECT_ROW: &str = "ProjInputActionsFile";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface { Settings, Dock, Inspector }

impl Surface {
    const ALL: [Self; 3] = [Self::Settings, Self::Dock, Self::Inspector];

    fn node(self) -> &'static str {
        match self {
            Self::Settings => "InputActionsSettingsHost",
            Self::Dock => "InputActionsDockHost",
            Self::Inspector => "InputActionsInspectorHost",
        }
    }
}

pub(crate) struct EditorInputActions {
    pub(crate) panel: RefCell<InputActionsPanelState>,
    sizes: [Cell<[f32; 2]>; 3],
    layout: Cell<Option<Surface>>,
    keys: HashSet<KeyCode>,
    pub(crate) settings_nav: Option<usize>,
}

impl EditorInputActions {
    pub(crate) fn new(root: &Path) -> Self {
        let mut panel = InputActionsPanelState::default();
        panel.open_project(root);
        Self { panel: RefCell::new(panel), sizes: Default::default(), layout: Cell::new(None), keys: HashSet::new(), settings_nav: None }
    }

    pub(crate) fn sync_runtime(&self, app: &App) {
        let mut panel = self.panel.borrow_mut();
        let evaluator = app.world.get_resource::<me_script::ScriptActionState>().map(me_script::ScriptActionState::evaluator);
        panel.set_runtime(evaluator.map(|eval| eval.bindings()), evaluator.is_some());
        if let Some(evaluator) = evaluator {
            let ids = evaluator.bindings().effective().maps.iter().flat_map(|map| map.actions.iter().map(move |action| format!("{}/{}", map.name, action.name)));
            panel.set_runtime_phases(ids.filter_map(|id| evaluator.state(&id).map(|phase| (id, phase))));
        }
    }

    pub(crate) fn consume_owned_key(&mut self, input: &EditorKeyInput<'_>) -> bool {
        let Some(code) = input.code else { return false; };
        if input.repeat { return self.keys.contains(&code); }
        // A fresh press means any previous capture of this physical key has ended.
        let owned = self.keys.remove(&code);
        !input.pressed && owned
    }

    pub(crate) fn suspend_capture(&mut self) {
        self.panel.get_mut().focus_lost();
    }

    pub(crate) fn focus_lost(&mut self) {
        self.keys.clear();
        self.suspend_capture();
    }

    fn layout_for(&self, app: &App, surface: Surface) {
        if self.layout.get() == Some(surface) { return; }
        let [w, h] = self.sizes[surface as usize].get();
        if w > 0.0 && h > 0.0 {
            panel::build(&mut UiTree::new(), app, &mut self.panel.borrow_mut(), w, h);
            self.layout.set(Some(surface));
        }
    }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, surface: Surface, w: f32, h: f32) -> UiNodeId {
    let host = tree.spawn(surface.node(), WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(h), direction: FlexDir::Column, clip_children: true, flex_shrink: 0.0, ..Default::default()
    });
    state.input_actions.sync_runtime(app);
    state.input_actions.panel.borrow_mut().tick(state.started_at.elapsed().as_secs_f64());
    let state = &state.input_actions;
    state.sizes[surface as usize].set([w, h]);
    let content = panel::build(tree, app, &mut state.panel.borrow_mut(), w, h);
    state.layout.set(Some(surface));
    tree.add_child(host, content);
    host
}

fn settings_active(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::InputActions
}

pub(crate) fn inspector_selected(state: &EditorState) -> bool {
    state.code.debugger.paused.is_none() && !state.inspector_locked
        && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Inspector | FocusPanel::InputActions)
        && state.selected_asset.as_ref().is_some_and(|path| *path == state.project_root.join(INPUT_ACTIONS_PATH))
}

fn active_surface(state: &EditorState) -> Option<Surface> {
    if state.game_capture_owned() || state.open_menu != OpenMenu::None { return None; }
    if state.active_modal != ActiveModal::None { return settings_active(state).then_some(Surface::Settings); }
    match state.focus_panel {
        FocusPanel::InputActions if state.dock.is_tab_active(ID) => Some(Surface::Dock),
        FocusPanel::Inspector if state.dock.is_tab_active("inspector") && inspector_selected(state) => Some(Surface::Inspector),
        _ => None,
    }
}

fn surface_at(tree: &UiTree, [x, y]: [f32; 2]) -> Option<Surface> {
    let names = Surface::ALL.map(Surface::node);
    let name = region_at(tree, x, y, &names)?;
    Surface::ALL.into_iter().find(|surface| surface.node() == name)
}

pub(crate) fn project_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32) -> f32 {
    if !state.project_root.join(INPUT_ACTIONS_PATH).is_file() { return 0.0; }
    let row = kit::text_btn(tree, state, PROJECT_ROW, Some(ic::GAMEPAD_2),
        if w < 255.0 { "InputActions.ron" } else { INPUT_ACTIONS_PATH }, false, 24.0, true, inspector_selected(state), pk::TEXT);
    if let Some(node) = tree.get_mut(row) { node.style.width = node.style.width.map(|width| width.min(w)); }
    tree.add_child(parent, row);
    24.0
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    match name {
        "SettingsCat_Input" => {
            state.settings_category = SettingsCategory::InputActions;
            state.input_actions.settings_nav = SETTINGS_NAV.iter().position(|entry| entry.0 == name);
            state.input_actions.panel.get_mut().clear_settings_focus();
        }
        "Win_InputActions" => {
            crate::keyboard::finish_text_focus(state, app);
            state.release_game_input();
            state.flush_game_pointer(app);
            state.open_dock_panel(ID, TITLE, &["inspector", "lighting"]);
            state.focus_panel = FocusPanel::InputActions;
        }
        PROJECT_ROW => {
            let path = state.project_root.join(INPUT_ACTIONS_PATH);
            if path.is_file() {
                crate::keyboard::finish_text_focus(state, app);
                state.selected_asset = Some(path);
                state.project_sprite_slice = 0;
                state.open_dock_panel("inspector", "Inspector", &[ID, "lighting"]);
                state.focus_panel = FocusPanel::Inspector;
            }
        }
        _ => return false,
    }
    true
}

fn mask(modifiers: Modifiers) -> ModifierMask {
    ModifierMask { ctrl: modifiers.ctrl, shift: modifiers.shift, alt: modifiers.alt }
}

fn finish(state: &mut EditorState, app: &mut App) {
    let commands: Vec<_> = state.input_actions.panel.get_mut().drain_commands().collect();
    for command in commands {
        match command {
            PanelCommand::Close => {
                if state.active_modal == ActiveModal::ProjectSettings {
                    state.active_modal = ActiveModal::None;
                    state.input_actions.settings_nav = None;
                }
            }
            PanelCommand::Copy(value) => {
                state.clipboard_text = value;
                crate::inspector_panel::script_console::copy_clipboard(&state.clipboard_text);
            }
            PanelCommand::Runtime(command) => {
                let result = app.world.get_resource_mut::<me_script::ScriptActionState>().map(|runtime| {
                    let runtime = runtime.into_inner();
                    let path = runtime.override_path.clone();
                    command.apply(runtime.evaluator_mut(), path.as_deref())
                });
                state.input_actions.sync_runtime(app);
                if let Some(Err(error)) = result { state.input_actions.panel.get_mut().report_runtime_error(error); }
            }
            PanelCommand::CaptureStarted => {
                state.game_input.actions.begin(&mut app.world);
                if let Some(mut runtime) = app.world.get_resource_mut::<me_script::ScriptActionState>() { runtime.evaluator_mut().interrupt(); }
            }
        }
    }
}

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], button: MouseButton, edge: ElementState, modifiers: ModifiersState, state: &mut EditorState, app: &mut App) -> bool {
    let hit = surface_at(tree, point);
    let active = active_surface(state);
    let Some(button) = crate::game_input::mouse_button(button) else { return hit.is_some(); };
    let pressed = edge.is_pressed();
    let [x, y] = point;
    let name = hover_name(tree, x, y);
    if pressed && button == me_platform::MouseButton::Left
        && (matches!(name.as_str(), "WinCloseBtn" | "DockCtx_Close") || name.starts_with("DockClose_") || name.starts_with("FloatClose_"))
    {
        return false;
    }
    if pressed && button == me_platform::MouseButton::Left && name == "Btn_CancelRebind" && let Some(surface) = hit {
        state.input_actions.layout_for(app, surface);
        if panel::control(&mut state.input_actions.panel.borrow_mut(), &name, Some(button)) {
            finish(state, app);
            return true;
        }
    }
    if let Some(surface) = active.filter(|_| !pressed || state.input_actions.panel.borrow().is_listening()) {
        state.input_actions.layout_for(app, surface);
        let handled = panel::physical(&mut state.input_actions.panel.borrow_mut(), InputEdge::Mouse { button, pressed }, false, mask(Modifiers::from_winit(modifiers)));
        finish(state, app);
        if handled { return true; }
    }
    let Some(surface) = hit else {
        if pressed && state.active_modal == ActiveModal::None && active.is_some() {
            state.input_actions.panel.get_mut().focus_lost();
            state.focus_panel = FocusPanel::Hierarchy;
        }
        return false;
    };
    if !pressed { return true; }
    crate::keyboard::finish_text_focus(state, app);
    state.close_menus();
    match surface {
        Surface::Settings => state.input_actions.settings_nav = None,
        Surface::Dock => state.focus_panel = FocusPanel::InputActions,
        Surface::Inspector => state.focus_panel = FocusPanel::Inspector,
    }
    state.input_actions.layout_for(app, surface);
    if button == me_platform::MouseButton::Left {
        panel::control(&mut state.input_actions.panel.borrow_mut(), &name, Some(button));
    }
    finish(state, app);
    true
}

pub(crate) fn wheel(tree: &UiTree, state: &mut EditorState, app: &App, point: [f32; 2], lines: f32) -> bool {
    let Some(surface) = surface_at(tree, point) else { return false; };
    state.input_actions.layout_for(app, surface);
    if lines.is_finite() && lines != 0.0 { state.input_actions.panel.borrow_mut().scroll((-lines.signum() * lines.abs().ceil()) as i32); }
    true
}

pub(crate) fn text(state: &mut EditorState, text: &str) -> bool {
    active_surface(state).is_some_and(|surface| surface != Surface::Settings || state.input_actions.settings_nav.is_none())
        && state.input_actions.panel.borrow_mut().text_input(text)
}

fn settings_key(code: KeyCode, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    let nav = state.input_actions.settings_nav;
    let last = SETTINGS_NAV.len() - 1;
    match code {
        KeyCode::Tab => {
            let next = nav.and_then(|index| if shift { index.checked_sub(1) } else { (index < last).then_some(index + 1) });
            state.input_actions.settings_nav = next.or_else(|| {
                if state.input_actions.panel.get_mut().settings_tab(shift) { None } else { Some(if shift { last } else { 0 }) }
            });
        }
        KeyCode::Enter | KeyCode::Space if let Some(index) = nav => {
            let (name, _, _, category) = SETTINGS_NAV[index];
            if category != SettingsCategory::InputActions {
                state.input_actions.settings_nav = None;
                crate::control_actions::handle_unity_command(name, state, app, None);
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn key(input: &EditorKeyInput<'_>, modifiers: Modifiers, state: &mut EditorState, app: &mut App) -> bool {
    let previously_consumed = state.input_actions.consume_owned_key(input);
    let Some(surface) = active_surface(state) else { return previously_consumed; };
    if input.pressed && !input.repeat && input.code == Some(KeyCode::F4) && modifiers.alt && !modifiers.ctrl && !modifiers.super_key {
        state.input_actions.suspend_capture();
        state.input_actions.keys.insert(KeyCode::F4);
        state.window_action = Some(crate::state::WindowAction::Close);
        return true;
    }
    state.input_actions.layout_for(app, surface);
    let listening = state.input_actions.panel.borrow().is_listening();
    let ctrl = modifiers.ctrl || modifiers.super_key;
    if surface == Surface::Settings && !listening && input.pressed && !input.repeat && !ctrl && !modifiers.alt
        && let Some(code) = input.code && settings_key(code, modifiers.shift, state, app)
    {
        state.input_actions.keys.insert(code);
        return true;
    }
    if input.pressed && !input.repeat && !listening && ctrl && !modifiers.alt && input.code == Some(KeyCode::KeyV) {
        let value = crate::inspector_panel::script_console::paste_text().unwrap_or_else(|| state.clipboard_text.clone());
        if text(state, &value) {
            state.input_actions.keys.insert(KeyCode::KeyV);
            return true;
        }
    }

    let handled = input.code.is_some_and(|code| panel::physical(&mut state.input_actions.panel.borrow_mut(),
        InputEdge::Key { key: crate::game_input::key_code(code), pressed: input.pressed }, input.repeat,
        ModifierMask { ctrl: if listening { modifiers.ctrl } else { ctrl }, ..mask(modifiers) }));
    let typed = !listening && input.pressed && !ctrl && !modifiers.alt && input.text.is_some_and(|value| text(state, value));
    let local = ctrl && !modifiers.alt && matches!(input.code, Some(KeyCode::KeyZ | KeyCode::KeyY | KeyCode::KeyS))
        || !ctrl && !modifiers.alt && matches!(input.code, Some(KeyCode::Delete | KeyCode::Backspace));
    if (handled || typed || local) && input.pressed && let Some(code) = input.code { state.input_actions.keys.insert(code); }
    finish(state, app);
    previously_consumed || handled || typed || local
}

pub(crate) fn close_settings(state: &mut EditorState, app: &mut App) -> bool {
    if !settings_active(state) { return false; }
    state.input_actions.layout_for(app, Surface::Settings);
    state.input_actions.panel.borrow_mut().request_close();
    finish(state, app);
    true
}
