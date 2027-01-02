//! Editor-side script debugger session and command boundary.

mod breakpoints;
mod console;
mod dap;
mod files;
mod inspection;
mod native;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use native::advance_clock_frame;
mod navigation;
mod view;
#[cfg(test)]
mod tests;

pub(crate) use console::{build_stack_rows, detail_actions, jump_command, paused_wheel, stack_count};
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use console::jump_command_with;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use dap::BridgeTiming;
pub(crate) use native::keep_alive;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use native::with_pause_callback;
pub(crate) use native::{NativePauseFrame, route_window_event};
pub(crate) use navigation::{code_command as code_chat_command, display_path, edit_project_text_file, edit_text_file, open_source, reap, source_file};
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use navigation::open_source_with;
pub(crate) use view::{attach_popover, build_paused_banner, build_status_pill, inspector_lock, paused_height, play_badge, status_hover};

use crate::{external_project_ui::Shortcut, state::{EditorState, FocusPanel, FocusedInput}, theme_ext::OpenMenu};
use me_script::{DebugBreakpointBinding, DebugResponse, ScriptDebugCommand, ScriptReloadGate, ScriptReloadWatch, ScriptSessionOptions, SourceLocation};
use std::{cell::Cell, collections::{BTreeMap, BTreeSet}, io, path::Path, rc::Rc, sync::mpsc};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

pub(crate) const DEFAULT_PORT: u16 = 9229;
#[cfg(all(windows, test))]
pub(crate) const KEEP_ALIVE: std::time::Duration = std::time::Duration::from_millis(16);
const LOCKED: &str = "Continue or Stop script debugging before editing the scene";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DebugAction { Continue, StepOver, StepInto, StepOut, Stop, Detach }

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum PlayRequest { Start, Step }

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PausedSite {
    pub pause_id: u64,
    pub location: SourceLocation,
    pub function: String,
    pub reason: &'static str,
    pub entity: Option<me_ecs::Entity>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SessionPhase { Disabled, ListeningIdle, AttachedEdit, RunningPlay, PausedAtSite, PortConflict }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ClientStatus {
    pub attached: bool,
    pub breakpoints: usize,
    pub hook_probe_ms: Option<f64>,
    pub dap_p95_ms: Option<f64>,
}

pub(super) type InspectionReply = Result<DebugResponse, String>;

// Transport and VM glue stay behind this boundary. It is called on the Editor thread.
pub(crate) trait DebugService {
    fn port(&self) -> u16;
    fn status(&self) -> ClientStatus { ClientStatus::default() }
    fn configure(&self, options: ScriptSessionOptions, _pause_seen: Rc<Cell<bool>>) -> ScriptSessionOptions { options }
    fn on_play(&self, _playing: bool) {}
    fn set_local_breakpoints(&self, _path: String, _lines: Vec<u32>) {}
    fn local_breakpoint(&self, _path: &str, _line: u32) -> Option<DebugBreakpointBinding> { None }
    fn inspect(&self, _pause_id: u64, _command: ScriptDebugCommand) -> Option<mpsc::Receiver<InspectionReply>> { None }
    fn detach(&self) {}
    fn take_disconnect(&self) -> Option<Disconnect> { None }
    #[cfg(any(test, feature = "qa-harness"))]
    fn last_hit(&self) -> Option<dap::HitClock> { None }
    #[cfg(any(test, feature = "qa-harness"))]
    fn measure_bridge_latency(&self) -> Option<mpsc::Receiver<BridgeTiming>> { None }
}

pub(crate) enum Disconnect { Requested, Lost }

type ServiceFactory = fn(&Path, u16) -> io::Result<Box<dyn DebugService>>;

pub(crate) struct ScriptDebugUiState {
    factory: ServiceFactory,
    service: Option<Box<dyn DebugService>>,
    session_file: Option<files::SessionFile>,
    requested_port: u16,
    bind_error: Option<(io::ErrorKind, String)>,
    pub paused: Option<PausedSite>,
    pub(crate) action: Option<DebugAction>,
    select_after_pause: Option<me_ecs::Entity>,
    waited: bool,
    pause_seen: Rc<Cell<bool>>,
    debugger_gate: Option<ScriptReloadGate>,
    reload_watch: Option<ScriptReloadWatch>,
    reload_pending: bool,
    native: bool,
    play_request: Option<PlayRequest>,
    local_points: BTreeMap<String, BTreeSet<u32>>,
    breakpoint_start: Option<usize>,
    inspection: inspection::Panel,
}

impl Default for ScriptDebugUiState {
    fn default() -> Self {
        Self { factory: dap::bind, service: None, session_file: None, requested_port: DEFAULT_PORT, bind_error: None, paused: None, action: None, select_after_pause: None, waited: false,
            pause_seen: Rc::default(), debugger_gate: None, reload_watch: None, reload_pending: false, native: false, play_request: None, local_points: BTreeMap::new(), breakpoint_start: None, inspection: inspection::Panel::default() }
    }
}

impl ScriptDebugUiState {
    pub(crate) fn enable(&mut self, root: &Path, port: u16) -> io::Result<u16> {
        self.disable();
        self.requested_port = port;
        let result: io::Result<_> = (|| {
            let service = (self.factory)(root, port)?;
            let port = service.port();
            let session = files::SessionFile::publish(root, port)?;
            for (path, lines) in &self.local_points { service.set_local_breakpoints(path.clone(), lines.iter().copied().collect()); }
            self.service = Some(service);
            self.session_file = Some(session);
            Ok(port)
        })();
        if let Err(error) = &result { self.bind_error = Some((error.kind(), error.to_string())); }
        result
    }

    fn disable(&mut self) {
        if let Some(service) = &self.service { service.detach(); }
        self.service = None;
        self.session_file = None;
        self.bind_error = None;
        self.play_request = None;
        self.clear_reload_state();
    }

    pub(crate) fn port(&self) -> Option<u16> { self.service.as_ref().map(|service| service.port()) }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn last_hit(&self) -> Option<dap::HitClock> { self.service.as_ref()?.last_hit() }
    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn measure_bridge_latency(&self) -> Option<mpsc::Receiver<BridgeTiming>> { self.service.as_ref()?.measure_bridge_latency() }

    pub(crate) fn enable_native_controls(&mut self) { self.native = cfg!(windows); }

    pub(crate) fn queue_play_request(&mut self, request: PlayRequest) -> bool {
        if !self.native || self.service.is_none() { return false; }
        self.play_request = Some(request);
        true
    }

    pub(crate) fn take_play_request(&mut self) -> Option<PlayRequest> { self.play_request.take() }

    pub(crate) fn native_breakpoints(&self) -> bool { self.native }

    pub(crate) fn local_breakpoint(&self, path: &str, line: u32) -> Option<Option<DebugBreakpointBinding>> {
        self.local_points.get(path)?.contains(&line).then(|| self.service.as_ref().and_then(|service| service.local_breakpoint(path, line)))
    }

    pub(crate) fn toggle_breakpoint(&mut self, root: &Path, path: &str, line: u32, playing: bool) -> String {
        if !self.native { return "Native script debugging is unavailable in this editor".into(); }
        let Some(path) = dap::project_source(&root.canonicalize().unwrap_or_else(|_| root.to_owned()), path) else { return "Script source is outside the project or unavailable".into() };
        if self.remove_local_breakpoint(&path, line) { return format!("Breakpoint removed · {path}:{line}"); }
        if self.local_points.get(&path).map_or(self.local_points.len() >= 256, |lines| lines.len() >= 512) { return "Too many script breakpoints or source files".into(); }
        if self.service.is_none() {
            if playing { return "Stop Play to enable script debugging".into(); }
            if let Err(error) = self.enable(root, 0) { return format!("Could not enable script debugging · {error}"); }
        }
        self.local_points.entry(path.clone()).or_default().insert(line);
        self.publish_local_breakpoints(&path);
        format!("Breakpoint set · {path}:{line}")
    }

    pub(crate) fn reload_gate(&self) -> Option<ScriptReloadGate> {
        if self.pause_seen.get() || self.paused.is_some() { Some(ScriptReloadGate::DebuggerPaused) } else { self.debugger_gate }
    }

    // The observation worker submits to the same Play inbox. Keep-alive only reads the ticket.
    pub(crate) fn set_reload_watch(&mut self, watch: ScriptReloadWatch) { self.reload_watch = Some(watch); }

    pub(crate) fn reload_pending(&self) -> bool { self.reload_pending }

    fn clear_reload_state(&mut self) {
        self.waited = false;
        self.pause_seen.set(false);
        self.debugger_gate = None;
        self.reload_watch = None;
        self.reload_pending = false;
    }

    fn client(&self) -> ClientStatus { self.service.as_ref().map_or_else(ClientStatus::default, |service| service.status()) }
    pub(crate) fn phase(&self, playing: bool) -> SessionPhase {
        if self.paused.is_some() { SessionPhase::PausedAtSite }
        else if self.bind_error.is_some() { SessionPhase::PortConflict }
        else if self.service.is_none() { SessionPhase::Disabled }
        else if playing { SessionPhase::RunningPlay }
        else if self.client().attached { SessionPhase::AttachedEdit }
        else { SessionPhase::ListeningIdle }
    }

    pub(crate) fn configure(&mut self, options: ScriptSessionOptions) -> ScriptSessionOptions {
        self.pause_seen = Rc::default();
        if let Some(service) = &self.service { service.configure(options, self.pause_seen.clone()) } else { options }
    }

    pub(crate) fn play_changed(&mut self, playing: bool) {
        self.paused = None;
        self.inspection.clear_pause();
        self.action = None;
        self.select_after_pause = None;
        self.clear_reload_state();
        if let Some(service) = &self.service { service.on_play(playing); }
    }
}

pub(crate) fn open_startup(state: &mut EditorState, port: Option<u16>) {
    if let Some(port) = port { bind(state, port); }
}

fn bind(state: &mut EditorState, port: u16) {
    match state.code.debugger.enable(&state.project_root, port) {
        Ok(port) => state.log("INFO", format!("Script debugger listening on 127.0.0.1:{port}")),
        Err(err) => state.push_console("ERR", format!("Script debugger could not listen on 127.0.0.1:{port} · {err}"), None, false),
    }
}

fn action_for_click(name: &str) -> Option<DebugAction> {
    Some(match name {
        "DbgResumeBtn" | "PauseButton" => DebugAction::Continue,
        "DbgStepOverBtn" => DebugAction::StepOver,
        "DbgStepIntoBtn" => DebugAction::StepInto,
        "DbgStepOutBtn" => DebugAction::StepOut,
        "DbgStopPlayBtn" | "PlayButton" | "StopButton" | "WinCloseBtn" => DebugAction::Stop,
        "DbgDetachClientBtn" => DebugAction::Detach,
        _ => return None,
    })
}

fn action_for_key(key: KeyCode, ctrl: bool, shift: bool, alt: bool) -> Option<DebugAction> {
    if alt { return None; }
    Some(match (key, ctrl, shift) {
        (KeyCode::F5, false, false) => DebugAction::Continue,
        (KeyCode::F10, false, false) => DebugAction::StepOver,
        (KeyCode::F11, false, false) => DebugAction::StepInto,
        (KeyCode::F11, false, true) => DebugAction::StepOut,
        _ => return None,
    })
}

fn modifiers(ctrl: bool, shift: bool, alt: bool) -> ModifiersState {
    let mut mods = ModifiersState::empty();
    mods.set(ModifiersState::CONTROL, ctrl);
    mods.set(ModifiersState::SHIFT, shift);
    mods.set(ModifiersState::ALT, alt);
    mods
}

pub(crate) fn paused_key(state: &mut EditorState, key: Option<KeyCode>, text: Option<&str>, ctrl: bool, shift: bool, alt: bool, repeat: bool) {
    let mods = modifiers(ctrl, shift, alt);
    let prefs = &state.external_projects.preferences;
    let shortcut = key.and_then(|key| prefs.shortcut(key, mods));
    if !repeat {
        if shortcut == Some(Shortcut::Play) { state.code.debugger.action = Some(DebugAction::Stop); return; }
        if let Some(action) = key.and_then(|key| action_for_key(key, ctrl, shift, alt)) { state.code.debugger.action = Some(action); return; }
        if shortcut == Some(Shortcut::Maximize) && matches!(state.focused_input, FocusedInput::None | FocusedInput::CodeEditor) && !state.code.debugger.inspection.editing { state.toggle_maximize_focused_panel(); return; }
    }
    if shortcut == Some(Shortcut::Save) { state.status_message = LOCKED.into(); return; }
    if state.code.debugger.inspection.editing {
        state.code.debugger.inspection.key(state.code.debugger.service.as_deref(), key, text, ctrl, alt, repeat);
        if key == Some(KeyCode::Escape) { state.close_menus(); }
        return;
    }
    if shortcut == Some(Shortcut::Console) {
        if !repeat { paused_click(state, "Win_Console", false); }
        return;
    }
    if key.is_some_and(|code| crate::console_panel::key(state, code, ctrl, shift, alt, repeat)) { return; }
    if key == Some(KeyCode::Escape) { state.close_menus(); state.focused_input = FocusedInput::None; return; }
    if matches!(state.focused_input, FocusedInput::ConsoleSearch | FocusedInput::ConsolePath) {
        match key {
            Some(KeyCode::Backspace) if state.focused_input == FocusedInput::ConsolePath => { state.console_io.path.pop(); }
            Some(KeyCode::Backspace) => { state.console_search.pop(); crate::console_panel::reset_scroll(state); }
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => state.focused_input = FocusedInput::None,
            _ if !ctrl && !alt => if let Some(text) = text { crate::keyboard::push_text(state, text); },
            _ => {}
        }
    } else if key.is_some_and(|key| matches!(key, KeyCode::Delete | KeyCode::KeyS | KeyCode::KeyO | KeyCode::KeyN | KeyCode::KeyZ | KeyCode::KeyY)) {
        state.status_message = LOCKED.into();
    }
}

pub(crate) fn guard_key(state: &mut EditorState, input: &crate::keyboard::EditorKeyInput<'_>, modifiers: winit::keyboard::ModifiersState) -> bool {
    if state.code.debugger.paused.is_none() { return false; }
    if input.pressed { paused_key(state, input.code, input.text, modifiers.control_key(), modifiers.shift_key(), modifiers.alt_key(), input.repeat); }
    true
}

pub(crate) fn paused_click(state: &mut EditorState, name: &str, alt: bool) {
    if state.open_menu == OpenMenu::ConsoleContext { state.close_menus(); }
    if let Some(action) = action_for_click(name) {
        if action != DebugAction::Detach || state.code.debugger.client().attached { state.code.debugger.action = Some(action); }
        return;
    }
    if command(state, name) { return; }
    if crate::code_editor::breakpoint_click(state, name) { return; }
    state.code.debugger.inspection.editing = false;
    if console::jump_command(state, name, alt) || console::pause_click(state, name) { return; }
    if let Some((path, index)) = crate::control_actions::parse_dock_tab_id(name, "DockTab_") {
        state.close_menus();
        state.focused_input = FocusedInput::None;
        state.dock.activate_tab(&path, index);
        if let Some(tab) = state.dock.get_tab(&path, index) { crate::controls_ctx::sync_focus_panel_from_tab(state, &tab.id); }
    } else if matches!(name, "StatusProblemsBtn" | "Win_Console") {
        state.close_menus();
        state.focused_input = FocusedInput::None;
        state.open_dock_panel("console", "Console", &["project", "profiler"]);
        state.focus_panel = FocusPanel::Console;
        if name == "StatusProblemsBtn" { crate::console_panel::reveal_problem(state); }
    } else if !name.starts_with("OpenMenu::") {
        state.close_menus();
        state.status_message = LOCKED.into();
    }
}

pub(crate) fn guard_mouse(state: &mut EditorState, button: MouseButton, phase: ElementState, tree: &me_ui::UiTree, cursor: [f32; 2]) -> bool {
    if state.code.debugger.paused.is_none() { return false; }
    if phase.is_pressed() && button == MouseButton::Left { paused_click(state, &crate::controls_ctx::hover_name(tree, cursor[0], cursor[1]), false); }
    if phase.is_pressed() && button == MouseButton::Right { console::paused_context(tree, state, cursor); }
    true
}

pub(crate) fn keep_menu(state: &EditorState, name: &str) -> bool {
    name == "StatusDebugPill" || state.open_menu == OpenMenu::ScriptDebugPopover && name.starts_with("Dbg")
}

pub(crate) fn command(state: &mut EditorState, name: &str) -> bool {
    if breakpoints::command(state, name) { return true; }
    let paused = state.code.debugger.paused.is_some();
    if paused && state.code.debugger.inspection.click(state.code.debugger.service.as_deref(), name) {
        state.focused_input = FocusedInput::None;
        return true;
    }
    match name {
        "StatusDebugPill" | "DbgOpenPopoverBtn" => {
            state.code.debugger.breakpoint_start = None;
            state.code.debugger.inspection.editing = false;
            state.code.debugger.inspection.open = false;
            let open = name == "DbgOpenPopoverBtn" || state.open_menu != OpenMenu::ScriptDebugPopover;
            state.close_menus();
            if open { state.open_menu = OpenMenu::ScriptDebugPopover; }
        }
        "DbgShowInspection" | "DbgShowService" if paused => {
            state.code.debugger.inspection.open = name == "DbgShowInspection";
            state.code.debugger.inspection.editing = false;
        }
        "DbgToggleServiceBtn" | "DbgBindDynamicPortBtn" | "DbgWriteLaunchJsonBtn" | "DbgRebuildCacheBtn" if paused => state.status_message = LOCKED.into(),
        "DbgToggleServiceBtn" => {
            if state.code.debugger.port().is_some() { state.code.debugger.disable(); state.log("INFO", "Script debugger disabled"); }
            else { bind(state, state.code.debugger.requested_port); }
        }
        "DbgBindDynamicPortBtn" => if state.code.debugger.bind_error.as_ref().is_some_and(|(kind, _)| *kind == io::ErrorKind::AddrInUse) { bind(state, 0); },
        "DbgWriteLaunchJsonBtn" => {
            let port = state.code.debugger.port().unwrap_or_else(|| if state.code.debugger.requested_port == 0 { DEFAULT_PORT } else { state.code.debugger.requested_port });
            state.status_message = match files::write_launch(&state.project_root, port) {
                Ok(()) => format!("Updated .vscode/launch.json (debugServer: {port})"),
                Err(err) => format!("Could not update .vscode/launch.json · {err}"),
            };
        }
        "DbgRebuildCacheBtn" => {
            let result = files::rebuild_cache(&state.project_root);
            state.status_message = match result {
                Ok(()) => {
                    state.script_ui.invalidate_assets();
                    let source = state.selected_asset.as_ref().filter(|path| crate::inspector_panel::script_assets::is_script(path)).map(|path| state.rel_path(path));
                    if let Some(source) = source {
                        match state.script_ui.schema(&state.project_root, None, &source, None).result {
                            Ok(_) => format!("Rebuilt script and SourceMap cache for {source}"),
                            Err(err) => format!("Script cache cleared · {err}"),
                        }
                    } else { "Rebuilt script and SourceMap cache".into() }
                }
                Err(err) => format!("Could not rebuild script cache · {err}"),
            };
        }
        "DbgOpenProjectInVscBtn" => navigation::open_project(state),
        "DbgCopyEndpointBtn" => if let Some(port) = state.code.debugger.port() { navigation::copy(state, &format!("127.0.0.1:{port}")); },
        "DbgDetachClientBtn" => if state.code.debugger.client().attached && let Some(service) = &state.code.debugger.service { service.detach(); },
        "DbgPausedLocBtn" => if let Some(site) = state.code.debugger.paused.clone() {
            state.code.debugger.select_after_pause = site.entity;
            if site.entity.is_some() {
                state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
                state.hierarchy_search.clear();
                state.fold_hierarchy = false;
            }
            if !crate::code_editor::open_script_location(state, &site.location) { open_source(state, &site.location); }
            state.code.debugger.inspection.editing = false;
        },
        _ => return false,
    }
    true
}

pub(crate) fn refresh_client(state: &mut EditorState) {
    if let Some(disconnect) = state.code.debugger.service.as_ref().and_then(|service| service.take_disconnect()) {
        let (level, message) = match disconnect {
            Disconnect::Requested => ("INFO", "[Debugger] VS Code detached; execution resumed"),
            Disconnect::Lost => ("WARN", "[Debugger] Connection lost; cleared VS Code breakpoints and resumed Play"),
        };
        state.log(level, message);
    }
}

pub(crate) fn frame_unwound(state: &mut EditorState, app: &mut me_app::App) -> bool {
    let paused_at_site = state.code.debugger.pause_seen.replace(false);
    let waited = std::mem::take(&mut state.code.debugger.waited) || paused_at_site;
    state.code.debugger.paused = None;
    state.code.debugger.inspection.clear_pause();
    if state.open_menu == OpenMenu::ScriptDebugPopover && waited { state.close_menus(); }
    state.code.debugger.reload_pending = false;
    let host = app.world.get_non_send::<me_script::ScriptHost>();
    let remote_stop = host.is_some_and(|host| host.poll_debugger());
    state.code.debugger.debugger_gate = host.and_then(me_script::ScriptHost::debugger_reload_gate).filter(|gate| *gate == ScriptReloadGate::DebuggerStep);
    if state.code.debugger.action.take() == Some(DebugAction::Stop) || remote_stop {
        state.exit_play_mode(app);
        if state.code.debugger.client().attached { state.status_message = "Stopped Play Mode (VS Code connection retained)".into(); }
    } else {
        if state.is_playing && state.code.debugger.port().is_some() && state.code.debugger.reload_watch.is_none()
            && let Some(watch) = me_script::script_reload_watch(&app.world) {
            state.code.debugger.set_reload_watch(watch);
        }
        if let Some(entity) = state.code.debugger.select_after_pause.take() {
            crate::inspector_panel::script_console::reveal_entity(state, app, entity, None);
        }
    }
    if waited {
        state.play_clock = None;
        state.sync_game_lifecycle(app);
    }
    refresh_client(state);
    waited
}

// Usable by the integration harness without a native HWND.
#[allow(dead_code)]
pub(crate) fn keep_alive_with(state: &mut EditorState, site: &PausedSite, pump: impl FnOnce(&mut EditorState)) -> Option<DebugAction> {
    if state.code.debugger.paused.as_ref() != Some(site) {
        state.code.debugger.waited = true;
        state.release_game_input();
        if !matches!(state.focused_input, FocusedInput::ConsoleSearch | FocusedInput::ConsolePath) { state.focused_input = FocusedInput::None; }
        state.close_menus();
        state.code.debugger.paused = Some(site.clone());
        state.code.debugger.inspection.begin_pause(state.code.debugger.service.as_deref(), site.pause_id);
        if state.code.debugger.local_points.contains_key(&site.location.script_path) || !state.code.debugger.local_points.is_empty() && site.reason == "Step" {
            crate::code_editor::open_script_location(state, &site.location);
            state.open_menu = OpenMenu::ScriptDebugPopover;
            state.code.debugger.breakpoint_start = None;
            state.code.debugger.inspection.open = true;
        }
        state.sync_particle_play_pause();
    }
    state.code.debugger.reload_pending |= state.code.debugger.reload_watch.as_ref().is_some_and(ScriptReloadWatch::has_queued_observation);
    pump(state);
    let action = state.code.debugger.action.take();
    if action == Some(DebugAction::Detach) && let Some(service) = &state.code.debugger.service { service.detach(); }
    if action == Some(DebugAction::Stop) { state.code.debugger.action = action; }
    if action.is_some() {
        if action != Some(DebugAction::Detach) {
            state.code.debugger.paused = None;
            state.code.debugger.inspection.clear_pause();
        }
        if action != Some(DebugAction::Stop) { state.sync_particle_play_pause(); }
    }
    action
}
