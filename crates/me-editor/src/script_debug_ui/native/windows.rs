use super::{DebugAction, NativePauseFrame, with_pause_callback};
use crate::{controls::hover_name, external_project_ui::Shortcut, native_dock, script_debug_ui::{console, keep_alive_with, paused_click, paused_key}, state::EditorState};
use me_app::App;
use me_ui::UiTree;
use std::{cell::RefCell, collections::HashMap, ptr, sync::Arc, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{ScreenToClient, ValidateRect},
    UI::{Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture}, WindowsAndMessaging::*},
};
use winit::{dpi::PhysicalSize, keyboard::{KeyCode, ModifiersState}, raw_window_handle::{HasWindowHandle, RawWindowHandle}, window::{CursorGrabMode, Window}};

thread_local! { static FALLBACK: RefCell<Option<Fallback>> = const { RefCell::new(None) }; }

pub(super) fn fallback_keep_alive() -> Option<DebugAction> {
    FALLBACK.with(|slot| slot.try_borrow_mut().ok()?.as_mut()?.pump())
}

fn window_handle(window: &Window) -> Option<HWND> {
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else { return None };
    Some(handle.hwnd.get() as HWND)
}

#[derive(Default)]
pub(super) struct FallbackOutcome { pub waited: bool, pub stop: bool, pub close: bool }

pub(super) struct Fallback {
    window: Arc<Window>,
    hwnd: HWND,
    stop: Option<me_ui::UiRect>,
    resume: Option<me_ui::UiRect>,
    close: Option<me_ui::UiRect>,
    stop_key: Option<(KeyCode, ModifiersState)>,
    outcome: FallbackOutcome,
}

impl Fallback {
    pub(super) fn new(window: Arc<Window>, tree: Option<&UiTree>, state: &EditorState) -> Option<Self> {
        let rect = |id| tree.and_then(|tree| crate::workspace::find_rect(tree, id));
        let prefs = &state.external_projects.preferences;
        let stop_key = if prefs.is_default(Shortcut::Play) { Some((KeyCode::KeyP, ModifiersState::CONTROL)) } else {
            let mods = ModifiersState::CONTROL | ModifiersState::SHIFT;
            LETTERS.iter().copied().find(|&key| prefs.shortcut(key, mods) == Some(Shortcut::Play)).map(|key| (key, mods))
        };
        Some(Self { hwnd: window_handle(&window)?, window, stop: rect("PlayButton"), resume: rect("PauseButton"), close: rect("WinCloseBtn"), stop_key, outcome: FallbackOutcome::default() })
    }

    // Canvas callbacks can run synchronously inside input dispatch. Their non-Send VM and
    // Editor state are already borrowed, so retain independent Win32 transport hit targets.
    pub(super) fn run(self, dispatch: impl FnOnce()) -> FallbackOutcome {
        struct Restore(Option<Fallback>);
        impl Drop for Restore { fn drop(&mut self) { FALLBACK.replace(self.0.take()); } }
        let _restore = Restore(FALLBACK.replace(Some(self)));
        dispatch();
        FALLBACK.replace(None).map_or_else(FallbackOutcome::default, |shell| shell.outcome)
    }

    fn pump(&mut self) -> Option<DebugAction> {
        if !self.outcome.waited {
            self.outcome.waited = true;
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
            self.window.set_cursor_visible(true);
        }
        let start = Instant::now();
        let mut msg = MSG::default();
        for _ in 0..48 {
            if start.elapsed() >= Duration::from_millis(3) || unsafe { PeekMessageW(&mut msg, self.hwnd, 0, 0, PM_REMOVE) } == 0 { break; }
            let action = match msg.message {
                WM_CLOSE | WM_QUIT => { self.outcome.close = true; Some(DebugAction::Stop) }
                WM_PAINT => { unsafe { ValidateRect(self.hwnd, ptr::null()); } None }
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    let (ctrl, shift, alt) = keys(msg.lParam);
                    if alt && msg.wParam == 0x73 { self.outcome.close = true; Some(DebugAction::Stop) }
                    else if msg.lParam & (1 << 30) == 0 { key_code(msg.wParam).and_then(|key| {
                        if self.stop_key == Some((key, super::super::modifiers(ctrl, shift, alt))) { Some(DebugAction::Stop) }
                        else { super::super::action_for_key(key, ctrl, shift, alt) }
                    }) }
                    else { None }
                }
                WM_LBUTTONDOWN => {
                    let [x, y] = coordinates(msg.lParam);
                    if self.close.is_some_and(|r| r.contains(x, y)) { self.outcome.close = true; Some(DebugAction::Stop) }
                    else if self.stop.is_some_and(|r| r.contains(x, y)) { Some(DebugAction::Stop) }
                    else if self.resume.is_some_and(|r| r.contains(x, y)) { Some(DebugAction::Continue) }
                    else { None }
                }
                _ => None,
            };
            if action.is_some() {
                self.outcome.stop |= action == Some(DebugAction::Stop);
                return action;
            }
        }
        None
    }
}

#[derive(Default)]
struct Input {
    cursor: [f32; 2],
    drag: Option<(RECT, POINT, [i32; 2])>,
    high_surrogate: Option<u16>,
}

impl Input {
    fn stop_drag(&mut self) {
        if self.drag.take().is_some() { unsafe { ReleaseCapture(); } }
    }

    fn begin_drag(&mut self, hwnd: HWND, mut screen: POINT, size: [u32; 2], title: bool) -> bool {
        let axis = |at: f32, size: u32| if at < 5.0 { -1 } else if at >= size as f32 - 5.0 { 1 } else { 0 };
        let edge = [axis(self.cursor[0], size[0]), axis(self.cursor[1], size[1])];
        if (edge == [0, 0] && !title) || unsafe { IsZoomed(hwnd) } != 0 { return false; }
        let mut initial = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut initial) } == 0 { return false; }
        unsafe { GetCursorPos(&mut screen); SetCapture(hwnd); }
        self.drag = Some((initial, screen, edge));
        true
    }

    fn move_window(&self, hwnd: HWND, mut point: POINT) {
        let Some((rect, start, edge)) = self.drag else { return };
        unsafe { GetCursorPos(&mut point); }
        let [dx, dy] = [point.x - start.x, point.y - start.y];
        let [w, h] = [rect.right - rect.left, rect.bottom - rect.top];
        let [dw, dh] = [dx * edge[0], dy * edge[1]];
        let [width, height] = [(w + dw).max(600), (h + dh).max(400)];
        let (x, y) = if edge == [0, 0] { (rect.left + dx, rect.top + dy) }
            else { (rect.left + if edge[0] < 0 { w - width } else { 0 }, rect.top + if edge[1] < 0 { h - height } else { 0 }) };
        unsafe { SetWindowPos(hwnd, ptr::null_mut(), x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE); }
    }
}

impl Drop for Input {
    fn drop(&mut self) { self.stop_drag(); }
}

pub(super) fn run<T>(frame: &mut NativePauseFrame<'_>, editor: &mut EditorState, tick: impl FnOnce() -> T) -> T {
    let Some(window) = frame.window else { return tick() };
    let Some(hwnd) = window_handle(window) else { return tick() };
    let mut input = Input::default();
    let mut shell = None;
    let mut tree = None;
    let mut redraw = true;
    let mut reload_pending = false;
    with_pause_callback(|site| {
        let entered = editor.code.debugger.paused.as_ref() != Some(site);
        if entered {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
            let mut cursor = POINT::default();
            if unsafe { GetCursorPos(&mut cursor) != 0 && ScreenToClient(hwnd, &mut cursor) != 0 } { input.cursor = [cursor.x as f32, cursor.y as f32]; }
        }
        let size = window.inner_size();
        let size = if size.width == 0 || size.height == 0 { [0; 2] } else {
            let size = native_dock::surface_size(frame.gpu, size);
            [size.width, size.height]
        };
        redraw |= entered || size != [frame.config.width, frame.config.height];
        let action = keep_alive_with(editor, site, |state| {
            let shell = shell.get_or_insert_with(|| FrozenShell::new(state));
            let pending = crate::script_ui::dap_reload_pending(state);
            let reload_changed = std::mem::replace(&mut reload_pending, pending) != pending;
            let debug_changed = state.code.debugger.inspection.poll(state.code.debugger.service.as_deref());
            redraw |= reload_changed || debug_changed;
            if entered || reload_changed || debug_changed || tree.is_none() || size != [frame.config.width, frame.config.height] { shell.rebuild(&mut tree, state, size); }
            let changed = tree.as_ref().is_some_and(|tree| pump(hwnd, &mut input, tree, state, size, frame.close));
            redraw |= changed;
            if state.code.debugger.action.is_some() || size.contains(&0) || !native_dock::window_can_acquire(window) { return; }
            if redraw {
                if changed { shell.rebuild(&mut tree, state, size); }
                native_dock::resize_surface(frame.gpu, frame.surface, frame.config, PhysicalSize::new(size[0], size[1]), Some(window), None, frame.acquire_retry);
                if let Some(tree) = &tree
                    && let (Some(texture), _) = native_dock::acquire_frame(frame.gpu, window, frame.surface, frame.config, frame.acquire_retry, None) {
                    let paint = frame.compositor.collect_ui_paint(tree);
                    let target = texture.texture.create_view(&Default::default());
                    frame.compositor.render_frame(&[], crate::overlay_cfg(&shell.app, state), false, &paint, &target, size);
                    frame.gpu.queue.present(texture);
                    redraw = false;
                }
            }
        });
        if action.is_some() { input.stop_drag(); redraw = true; }
        action
    }, tick)
}

struct FrozenShell {
    app: App,
    entities: HashMap<u64, me_ecs::Entity>,
}

impl FrozenShell {
    fn new(state: &EditorState) -> Self {
        use me_ecs::{With, Without, bevy_ecs::system::RunSystemOnce};
        let mut app = crate::build_editor_shell_app(true);
        let entities = state.play_restore.edit_snapshot.as_ref().map_or_else(HashMap::new, |(snapshot, ids)| {
            let restored = snapshot.restore(&mut app.world);
            ids.iter().filter_map(|(runtime, stable)| Some((*runtime, *restored.get(stable)?))).collect()
        });
        let _ = app.world.run_system_once(me_ecs::propagate_transforms_system);
        let camera = app.world.query_filtered::<me_ecs::Entity, (With<me_render::Camera3D>, Without<me_render::CameraTargetTexture>)>().iter(&app.world)
            .find(|entity| EditorState::is_entity_active(&app, *entity));
        app.world.resource_mut::<me_render::ExtractedScene>().active_camera = camera;
        Self { app, entities }
    }

    fn rebuild(&mut self, tree: &mut Option<UiTree>, state: &mut EditorState, size: [u32; 2]) {
        if size.contains(&0) { return; }
        let map = |entity: Option<me_ecs::Entity>| entity.and_then(|entity| self.entities.get(&entity.to_bits()).copied());
        let selected = state.selected;
        let locked = state.locked_entity;
        let flash = state.script_ui.hierarchy_flash;
        let requested = map(state.code.debugger.select_after_pause);
        state.selected = requested.or_else(|| map(selected));
        state.locked_entity = map(locked);
        if let Some(entity) = requested { state.script_ui.hierarchy_flash = Some((entity, Instant::now())); }
        *tree = Some(crate::workspace::build_editor_ui_tree(&me_ui::Theme::default(), &mut self.app, state, size[0] as f32, size[1] as f32));
        state.selected = selected;
        state.locked_entity = locked;
        state.script_ui.hierarchy_flash = flash;
    }
}

fn pump(hwnd: HWND, input: &mut Input, tree: &UiTree, state: &mut EditorState, size: [u32; 2], close: &mut bool) -> bool {
    let start = Instant::now();
    let mut changed = false;
    let mut msg = MSG::default();
    // Only consume this editor HWND's queue. Never dispatch into winit's borrowed ApplicationHandler.
    for _ in 0..48 {
        if start.elapsed() >= Duration::from_millis(3) || unsafe { PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) } == 0 { break; }
        changed |= handle(msg, hwnd, input, tree, state, size, close);
        if state.code.debugger.action.is_some() { break; }
    }
    changed
}

fn handle(msg: MSG, hwnd: HWND, input: &mut Input, tree: &UiTree, state: &mut EditorState, size: [u32; 2], close: &mut bool) -> bool {
    match msg.message {
        WM_CLOSE | WM_QUIT => { *close = true; state.code.debugger.action = Some(DebugAction::Stop); }
        WM_PAINT => { unsafe { ValidateRect(hwnd, ptr::null()); } }
        WM_MOUSEMOVE => {
            input.cursor = coordinates(msg.lParam);
            input.move_window(hwnd, msg.pt);
            state.hovered = hover_name(tree, input.cursor[0], input.cursor[1]);
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED | WM_KILLFOCUS => input.stop_drag(),
        WM_RBUTTONDOWN => {
            input.cursor = coordinates(msg.lParam);
            console::paused_context(tree, state, input.cursor);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            input.cursor = coordinates(msg.lParam);
            let name = hover_name(tree, input.cursor[0], input.cursor[1]);
            match name.as_str() {
                "WinMinBtn" => { unsafe { ShowWindow(hwnd, SW_MINIMIZE); } }
                "WinMaxBtn" => { unsafe { ShowWindow(hwnd, if IsZoomed(hwnd) == 0 { SW_MAXIMIZE } else { SW_RESTORE }); } }
                "WinCloseBtn" => { *close = true; state.code.debugger.action = Some(DebugAction::Stop); }
                _ if input.begin_drag(hwnd, msg.pt, size, matches!(name.as_str(), "TitleBar" | "TitleDragArea")) => {}
                _ => {
                    let double = state.register_click(&name) || msg.message == WM_LBUTTONDBLCLK;
                    paused_click(state, &name, double && keys(msg.lParam).2);
                }
            }
        }
        WM_MOUSEWHEEL => {
            let [x, y] = coordinates(msg.lParam);
            let mut point = POINT { x: x as i32, y: y as i32 };
            if unsafe { ScreenToClient(hwnd, &mut point) } != 0 {
                console::paused_wheel(tree, state, [point.x as f32, point.y as f32], ((msg.wParam >> 16) as i16) as f32 / 120.0);
            }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let (ctrl, shift, alt) = keys(msg.lParam);
            if alt && msg.wParam == 0x73 { *close = true; state.code.debugger.action = Some(DebugAction::Stop); return true; }
            paused_key(state, key_code(msg.wParam), None, ctrl, shift, alt, (msg.lParam & (1 << 30)) != 0);
            if (state.focused_input == crate::state::FocusedInput::ConsoleSearch || state.code.debugger.inspection.editing) && !ctrl && !alt
                && !matches!(key_code(msg.wParam), Some(KeyCode::Backspace | KeyCode::Enter | KeyCode::Escape)) {
                unsafe { TranslateMessage(&msg); }
            }
        }
        WM_CHAR | WM_IME_CHAR => {
            let unit = msg.wParam as u16;
            if (0xD800..=0xDBFF).contains(&unit) { input.high_surrogate = Some(unit); return false; }
            let units = [input.high_surrogate.take().unwrap_or(unit), unit];
            let count = if units[0] == unit { 1 } else { 2 };
            if let Ok(text) = String::from_utf16(&units[..count]) && !text.chars().any(char::is_control) {
                paused_key(state, None, Some(&text), false, false, false, false);
            }
        }
        _ => return false,
    }
    true
}

fn coordinates(lparam: isize) -> [f32; 2] { [(lparam as i16) as f32, ((lparam >> 16) as i16) as f32] }

fn keys(lparam: isize) -> (bool, bool, bool) {
    let down = |key| unsafe { GetKeyState(key) < 0 };
    (down(0x11), down(0x10), down(0x12) || (lparam & (1 << 29)) != 0)
}

const LETTERS: [KeyCode; 26] = [
    KeyCode::KeyA, KeyCode::KeyB, KeyCode::KeyC, KeyCode::KeyD, KeyCode::KeyE, KeyCode::KeyF, KeyCode::KeyG, KeyCode::KeyH, KeyCode::KeyI, KeyCode::KeyJ, KeyCode::KeyK, KeyCode::KeyL, KeyCode::KeyM,
    KeyCode::KeyN, KeyCode::KeyO, KeyCode::KeyP, KeyCode::KeyQ, KeyCode::KeyR, KeyCode::KeyS, KeyCode::KeyT, KeyCode::KeyU, KeyCode::KeyV, KeyCode::KeyW, KeyCode::KeyX, KeyCode::KeyY, KeyCode::KeyZ,
];

fn key_code(key: usize) -> Option<KeyCode> {
    if (0x41..=0x5A).contains(&key) { return Some(LETTERS[key - 0x41]); }
    Some(match key {
        0x08 => KeyCode::Backspace, 0x0D => KeyCode::Enter, 0x1B => KeyCode::Escape, 0x20 => KeyCode::Space, 0x2E => KeyCode::Delete,
        0x21 => KeyCode::PageUp, 0x22 => KeyCode::PageDown, 0x23 => KeyCode::End, 0x24 => KeyCode::Home,
        0x26 => KeyCode::ArrowUp, 0x28 => KeyCode::ArrowDown,
        0x74 => KeyCode::F5, 0x79 => KeyCode::F10, 0x7A => KeyCode::F11,
        _ => return None,
    })
}

#[cfg(test)]
#[test]
fn paused_console_native_shortcut_keys() {
    for (vk, key) in [
        (0x43, KeyCode::KeyC), (0x46, KeyCode::KeyF), (0x56, KeyCode::KeyV),
        (0x21, KeyCode::PageUp), (0x22, KeyCode::PageDown), (0x23, KeyCode::End),
        (0x24, KeyCode::Home), (0x26, KeyCode::ArrowUp), (0x28, KeyCode::ArrowDown),
    ] {
        assert_eq!(key_code(vk), Some(key));
    }
}

#[cfg(test)]
#[test]
fn native_window_stop_arrives_while_script_hook_blocks() {
    use crate::script_debug_ui::{KEEP_ALIVE, frame_unwound, keep_alive, tests::{Fixture, site}};
    use me_script::{DebugResumeAction, JsStackInspector, ScriptDebugHook, ScriptSessionOptions, SourceLocation};
    use std::{cell::{Cell, RefCell}, rc::Rc, sync::mpsc};

    struct HoldVM { hit: Rc<Cell<bool>>, observed: Rc<Cell<Option<DebugAction>>> }
    impl ScriptDebugHook for HoldVM {
        fn on_exception_thrown(&mut self, _: Option<&SourceLocation>, _: &str, _: bool, _: &dyn JsStackInspector) -> DebugResumeAction {
            self.hit.set(true);
            let (_sender, receiver) = mpsc::channel::<()>();
            for _ in 0..5 {
                assert!(matches!(receiver.recv_timeout(KEEP_ALIVE), Err(mpsc::RecvTimeoutError::Timeout)));
                if let Some(action) = keep_alive(&site()) { self.observed.set(Some(action)); break; }
            }
            DebugResumeAction::Continue
        }
    }

    let fixture = Fixture::new();
    let mut state = fixture.state();
    let mut app = crate::build_editor_app(true);
    let path = fixture.0.join("assets/Thrower.js");
    std::fs::write(&path, "export default { onUpdate() { throw new Error('native pause fixture'); } };").unwrap();
    state.select_by_name(&mut app, "HeroSphere");
    let entity = state.selected.unwrap();
    app.world.entity_mut(entity).insert(me_script::ScriptComponents::from_slots(vec![
        me_script::ScriptSlot { slot_id: 1, script_path: "assets/Thrower.js".into(), ..Default::default() },
    ], 2));
    state.enter_play_mode(&mut app);
    let hit = Rc::new(Cell::new(false));
    let observed = Rc::new(Cell::new(None));
    let mut options = ScriptSessionOptions::editor(&fixture.0, None).with_adapter(me_scene::SceneScriptHost);
    options.debug_hook = Some(Rc::new(RefCell::new(HoldVM { hit: hit.clone(), observed: observed.clone() })));
    me_script::begin_play_session(&mut app.world, options).unwrap();

    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let hwnd = unsafe { CreateWindowExW(0, class.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 880, 640, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null()) };
    assert!(!hwnd.is_null(), "{}", std::io::Error::last_os_error());
    struct Destroy(HWND);
    impl Drop for Destroy { fn drop(&mut self) { unsafe { DestroyWindow(self.0); } } }
    let _destroy = Destroy(hwnd);
    let mut shell = FrozenShell::new(&state);
    let mut tree = None;
    state.code.debugger.paused = Some(site());
    shell.rebuild(&mut tree, &mut state, [880, 640]);
    state.code.debugger.paused = None;
    let tree = tree.unwrap();
    let stop = crate::workspace::find_rect(&tree, "PlayButton").unwrap();
    let (x, y) = ((stop.x + stop.width * 0.5) as i32, (stop.y + stop.height * 0.5) as i32);
    assert_eq!(hover_name(&tree, x as f32, y as f32), "PlayButton");
    assert_ne!(unsafe { PostMessageW(hwnd, WM_LBUTTONDOWN, 1, (x | (y << 16)) as isize) }, 0);
    let mut input = Input::default();
    let mut close = false;
    with_pause_callback(|site| keep_alive_with(&mut state, site, |state| {
        assert!(hit.get());
        pump(hwnd, &mut input, &tree, state, [880, 640], &mut close);
    }), || app.tick(1.0 / 60.0));
    assert_eq!(observed.get(), Some(DebugAction::Stop));
    assert!(!close && state.is_playing);
    assert!(frame_unwound(&mut state, &mut app));
    assert!(!state.is_playing);
}
