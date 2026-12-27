use super::hosts::origin;
use crate::{
    NativeEditorRunner,
    controls::ActiveDrag,
    state::{EditorState, OpenMenu, WindowAction},
};
use me_ui::UiRect;
use std::time::{Duration, Instant};
use winit::{
    dpi::PhysicalPosition,
    event::{ElementState, TouchPhase, WindowEvent},
    event_loop::ActiveEventLoop,
    window::{ResizeDirection, Window, WindowId},
};

pub(super) fn in_client(screen: [f32; 2], base: [f32; 2], region: UiRect) -> Option<[f32; 2]> {
    let local = [screen[0] - base[0], screen[1] - base[1]];
    (local[0] >= 0.0 && local[1] >= 0.0 && local[0] < region.width && local[1] < region.height)
        .then_some([region.x + local[0], region.y + local[1]])
}

#[cfg(windows)]
fn outside_main(window: &Window, [x, y]: [f32; 2]) -> bool {
    let size = window.inner_size();
    x < 0.0 || y < 0.0 || x >= size.width as f32 || y >= size.height as f32
}

fn dock_hit(
    screen: [f32; 2],
    front: Option<WindowId>,
    clients: impl Iterator<Item = (WindowId, [f32; 2], UiRect)>,
) -> Option<[f32; 2]> {
    clients
        .filter(|(id, _, _)| front.is_none_or(|top| top == *id))
        .find_map(|(_, base, rect)| in_client(screen, base, rect))
}

// Let existing menu, draft and modal handlers decide whether the pointer press
// actually opened a replacement. Never dismiss a draft just to move a popup.
struct PreviousPopup {
    menu: OpenMenu,
    position: [f32; 2],
    anchor: String,
}

impl PreviousPopup {
    fn capture(state: &EditorState, source: Option<u64>) -> Option<Self> {
        (state.native_docks.popup_owner != source && !crate::modal_windows::blocks_workspace(state))
            .then(|| Self {
                menu: state.open_menu,
                position: state.context_pos,
                anchor: state.context_anchor_id.clone(),
            })
    }

    fn update(self, state: &mut EditorState, source: Option<u64>) {
        if crate::modal_windows::blocks_workspace(state) {
            return;
        }
        if state.open_menu == OpenMenu::None
            || state.open_menu != self.menu
            || state.context_pos != self.position
            || state.context_anchor_id != self.anchor
        {
            state.native_docks.popup_owner = source;
            state.menu_navigation.reset();
        }
    }
}

#[cfg(windows)]
fn front_window([x, y]: [f32; 2]) -> Option<WindowId> {
    use windows_sys::Win32::{
        Foundation::POINT,
        UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPoint},
    };
    let point = POINT {
        x: x.round() as i32,
        y: y.round() as i32,
    };
    // Capture sends movement to the source even when another HWND covers it.
    let hwnd = unsafe { WindowFromPoint(point) };
    if hwnd.is_null() {
        return None;
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    // winit's Windows WindowId is the top-level HWND.
    Some(WindowId::from(
        (if root.is_null() { hwnd } else { root }) as u64,
    ))
}

fn client_cursor(window: &Window) -> Option<PhysicalPosition<f64>> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Foundation::POINT, Graphics::Gdi::ScreenToClient, UI::WindowsAndMessaging::GetCursorPos,
        };
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        let mut p = POINT::default();
        if unsafe {
            GetCursorPos(&mut p) != 0 && ScreenToClient(handle.hwnd.get() as _, &mut p) != 0
        } {
            return Some(PhysicalPosition::new(p.x as f64, p.y as f64));
        }
    }
    #[cfg(not(windows))]
    let _ = window;
    None
}

const RESIZE_BAND: f64 = 5.0;

fn update_primary_scale(state: &mut EditorState, scale_factor: f64) {
    let scale = (scale_factor as f32).clamp(0.5, 4.0);
    if scale == state.ui_scale_factor { return; }
    state.ui_scale_factor = scale;
    if state.native_docks.popup_owner.is_none() || crate::modal_windows::blocks_workspace(state) { return; }
    if state.open_menu != OpenMenu::None { crate::scene_leave::close_transient_menus(state); }
    if state.open_menu == OpenMenu::None {
        state.native_docks.popup_owner = None;
        state.context_pos = [0.0; 2];
        state.context_anchor_id.clear();
    }
}

impl NativeEditorRunner {
    pub(crate) fn handle_primary_scale_change(&mut self, event_loop: &ActiveEventLoop, scale_factor: f64) {
        update_primary_scale(&mut self.editor_state, scale_factor);
        self.reconcile_docks(event_loop);
        self.sync_game_host_dpi();
        if let Some(size) = self.window.as_ref().map(|window| window.inner_size()) {
            self.sync_game_layout([size.width, size.height]);
        }
        if let Some(window) = &self.window { window.request_redraw(); }
    }

    pub(crate) fn resize_direction(&self) -> Option<ResizeDirection> {
        if self.docks.source.is_some() || self.controls.dock_tab_captured() { return None; }
        let w = self.window.as_ref()?;
        if w.is_maximized() {
            return None;
        }
        let size = w.inner_size();
        let (x, y) = self.cursor_phys;
        let (wf, hf) = (size.width as f64, size.height as f64);
        let band = RESIZE_BAND * w.scale_factor().clamp(0.5, 4.0);
        let (l, r, t, b) = (x < band, x > wf - band, y < band, y > hf - band);
        Some(match (l, r, t, b) {
            (true, _, true, _) => ResizeDirection::NorthWest,
            (_, true, true, _) => ResizeDirection::NorthEast,
            (true, _, _, true) => ResizeDirection::SouthWest,
            (_, true, _, true) => ResizeDirection::SouthEast,
            (true, _, _, _) => ResizeDirection::West,
            (_, true, _, _) => ResizeDirection::East,
            (_, _, true, _) => ResizeDirection::North,
            (_, _, _, true) => ResizeDirection::South,
            _ => return None,
        })
    }
    pub(crate) fn apply_window_action(&mut self, event_loop: &ActiveEventLoop) {
        let Some(action) = self.editor_state.window_action.take() else { return };
        let Some(w) = &self.window else { return };
        match action {
            WindowAction::Minimize => w.set_minimized(true),
            WindowAction::ToggleMaximize => w.set_maximized(!w.is_maximized()),
            WindowAction::Close => self.request_close(event_loop),
            WindowAction::CloseConfirmed => event_loop.exit(),
            WindowAction::Drag => { let _ = w.drag_window(); }
        }
    }

    pub(crate) fn source_window(&self) -> Option<&Window> {
        self.docks
            .window(self.docks.source)
            .or(self.window.as_deref())
    }

    /// Extrapolated coordinates from a captured drag are relative to its source HWND,
    /// even after the pointer crosses into a different editor window.
    fn map_cursor(&mut self, position: PhysicalPosition<f64>) -> PhysicalPosition<f64> {
        let source = self.docks.source;
        let Some(main) = &self.window else {
            return position;
        };
        let layout = &mut self.editor_state.native_docks;
        let client = [position.x as f32, position.y as f32];
        #[cfg(windows)]
        { self.docks.preview_cursor = None; }
        if source.is_none() && self.docks.windows.is_empty() {
            layout.cursor = Some(client);
            #[cfg(windows)]
            if self.controls.dock_tab_captured() && outside_main(main, client) {
                let base = origin(main);
                self.docks.preview_cursor = Some([base[0] + client[0], base[1] + client[1]]);
            }
            return position;
        }
        let main_origin = origin(main);
        let base = self.docks.window(source).map_or(main_origin, origin);
        let screen = [base[0] + client[0], base[1] + client[1]];
        let relative = [screen[0] - main_origin[0], screen[1] - main_origin[1]];
        layout.cursor = Some(relative);
        let to_position = |p: [f32; 2]| PhysicalPosition::new(p[0] as f64, p[1] as f64);
        let crosses = matches!(
            self.controls.active_drag,
            Some(
                ActiveDrag::DockTab { .. }
                    | ActiveDrag::AudioAsset { .. }
                    | ActiveDrag::SpriteAsset { .. }
                    | ActiveDrag::HierReparent { .. }
            )
        ) || self.editor_state.prefab_drag.is_some();
        let source_rect = source.and_then(|wid| layout.region(wid));
        if !crosses {
            return source_rect.map_or(position, |rect| {
                to_position([rect.x + client[0], rect.y + client[1]])
            });
        }
        #[cfg(windows)]
        let front = front_window(screen);
        #[cfg(not(windows))]
        let front: Option<WindowId> = None;
        if front == Some(main.id()) {
            #[cfg(windows)]
            if self.controls.dock_tab_captured() && outside_main(main, relative) { self.docks.preview_cursor = Some(screen); }
            return to_position(relative);
        }
        if front.is_none()
            && let Some(hit) = source_rect.and_then(|rect| in_client(screen, base, rect))
        {
            return to_position(hit);
        }
        let clients = layout.regions().iter().rev().filter_map(|&(wid, rect)| {
            let host = self.docks.windows.get(&wid)?;
            Some((host.window.id(), origin(&host.window), rect))
        });
        if let Some(hit) = dock_hit(screen, front, clients) {
            return to_position(hit);
        }
        #[cfg(windows)]
        if self.controls.dock_tab_captured() { self.docks.preview_cursor = Some(screen); }
        // A title bar or another application may cover the main dock. Keep
        // layout.cursor signed for placement, but never drop on the obscured UI.
        if front.is_some() {
            return to_position([-1.0, -1.0]);
        }
        to_position(relative)
    }

    #[cfg(windows)]
    fn sync_desktop_drag_preview(&mut self, main: &Window) {
        let state = &mut self.editor_state;
        let drag = state.dock_drag.as_ref().filter(|_| self.controls.dock_tab_captured()
            && state.native_docks.enabled() && !crate::modal_windows::blocks_workspace(state));
        state.native_docks.desktop_drag_preview = if let Some(drag) = drag {
            if let Some(cursor) = self.docks.preview_cursor.filter(|_| drag.float_drop) {
                if self.docks.drag_preview.is_none() { self.docks.drag_preview = super::drag_preview::Preview::new(main); }
                self.docks.drag_preview.as_mut().is_some_and(|preview| preview.show(main, cursor, &drag.label))
            } else {
                if let Some(preview) = &mut self.docks.drag_preview { preview.hide(); }
                false
            }
        } else {
            self.docks.preview_cursor = None;
            self.docks.drag_preview = None;
            false
        };
    }

    pub(crate) fn dispatch_native_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: WindowId,
        mut event: WindowEvent,
    ) {
        let Some(main) = self.window.as_ref().cloned() else {
            return;
        };
        let source = if main.id() == id {
            #[cfg(windows)]
            if let Some(reader) = &mut self.screen_reader {
                reader.process_event(&main, &event);
            }
            if matches!(event, WindowEvent::RedrawRequested) {
                let reconcile_started = ((!self.docks.windows.is_empty() || !self.editor_state.dock.floating.is_empty())
                    && tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::INFO))
                    .then(|| (Instant::now(), self.docks.windows.len()));
                self.reconcile_docks(event_loop);
                if let Some((started, previous_windows)) = reconcile_started {
                    let elapsed = started.elapsed();
                    self.slow_log.pre_redraw_reconcile = Some(elapsed);
                    if elapsed >= Duration::from_millis(100) {
                        tracing::debug!(target: "me_editor::slow_frame", window_id = ?id, previous_windows,
                            floating_windows = self.docks.windows.len(), floating_models = self.editor_state.dock.floating.len(),
                            reconcile_ms = elapsed.as_secs_f64() * 1000.0, "slow native dock reconcile");
                    }
                }
                self.slow_log.pre_redraw_os_drop_publish = crate::asset_db::creation::os_drop::poll(&mut self.editor_state, &mut self.app);
            }
            None
        } else {
            let Some(wid) = self.docks.by_id(id) else {
                return;
            }; // late WM_DESTROY
            #[cfg(windows)]
            if let Some(host) = self.docks.windows.get_mut(&wid) {
                host.reader.process_event(&host.window, &event);
            }
            match event {
                WindowEvent::CloseRequested | WindowEvent::Destroyed => {
                    if matches!(event, WindowEvent::CloseRequested)
                        && crate::modal_windows::blocks_workspace(&self.editor_state)
                    {
                        if !self.no_activate { main.focus_window(); }
                        return;
                    }
                    if self.docks.focused == Some(wid) && self.controls.active_drag.is_some() {
                        self.handle_focus_lost();
                    }
                    #[cfg(windows)]
                    self.sync_desktop_drag_preview(&main);
                    if self.editor_state.dock.redock_native_window(wid) {
                        self.editor_state.layout = crate::state::EditorLayout::Custom;
                    }
                    self.docks.windows.remove(&wid);
                    if self.docks.focused == Some(wid) {
                        self.docks.focused = None;
                    }
                    if self.editor_state.native_docks.popup_owner == Some(wid) {
                        self.editor_state.native_docks.popup_owner = None;
                        if !crate::modal_windows::blocks_workspace(&self.editor_state) {
                            self.editor_state.close_menus();
                        }
                    }
                    main.request_redraw();
                    return;
                }
                WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Moved(_)
                | WindowEvent::RedrawRequested
                | WindowEvent::Occluded(_) => {
                    if !matches!(event, WindowEvent::RedrawRequested)
                        && let Some(host) = self.docks.windows.get_mut(&wid)
                    {
                        host.cursor = None;
                        if let WindowEvent::Occluded(occluded) = &event { host.occluded = *occluded; }
                    }
                    // Only the primary redraw advances the world and acquires the surfaces.
                    main.request_redraw();
                    return;
                }
                WindowEvent::Focused(false) => (),
                _ if self.editor_state.native_docks.region(wid).is_none() => return,
                _ => (),
            }
            Some(wid)
        };
        // A queued loss for the old window must not cancel the new owner's gesture.
        if matches!(event, WindowEvent::Focused(false)) && self.docks.focused != source {
            return;
        }
        let pointer = if matches!(
            event,
            WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. }
        ) {
            let cached = match source {
                Some(wid) => self.docks.windows.get(&wid).and_then(|h| h.cursor),
                None => self.docks.primary_cursor,
            };
            let Some(position) =
                cached.or_else(|| client_cursor(self.docks.window(source).unwrap_or(&main)))
            else {
                return;
            };
            Some(position)
        } else {
            None
        };
        self.docks.source = source;
        #[cfg(windows)]
        if let WindowEvent::DroppedFile(path) = &event {
            crate::asset_db::creation::os_drop::dropped(self, path.clone());
            self.docks.source = None;
            return;
        }
        let mut previous = None;
        match &mut event {
            WindowEvent::Focused(true) => self.docks.focused = source,
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } => previous = PreviousPopup::capture(&self.editor_state, source),
            WindowEvent::KeyboardInput { .. } => {
                if self.editor_state.open_menu == OpenMenu::None {
                    self.editor_state.native_docks.popup_owner = source;
                }
            }
            WindowEvent::Touch(touch) => {
                if touch.phase == TouchPhase::Started {
                    previous = PreviousPopup::capture(&self.editor_state, source);
                }
                touch.location = self.map_cursor(touch.location);
            }
            WindowEvent::CursorLeft { .. } if self.controls.active_drag.is_none() => {
                if let Some(host) = source.and_then(|wid| self.docks.windows.get_mut(&wid)) {
                    host.cursor = None;
                } else {
                    self.docks.primary_cursor = None;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(host) = source.and_then(|wid| self.docks.windows.get_mut(&wid)) {
                    host.cursor = Some(*position);
                } else {
                    self.docks.primary_cursor = Some(*position);
                }
                *position = self.map_cursor(*position);
            }
            _ => (),
        }
        // Wheel/button messages don't include a cursor, and the last move may be on another HWND.
        if let Some(p) = pointer {
            let mapped = self.map_cursor(p);
            self.cursor_phys = (mapped.x, mapped.y);
            self.controls.cursor_px = super::logical_point([mapped.x, mapped.y], self.editor_state.ui_scale_factor);
        }
        crate::script_debug_ui::route_window_event(self, event_loop, event, false);
        #[cfg(windows)]
        self.sync_desktop_drag_preview(&main);
        self.slow_log.pre_redraw_reconcile = None;
        self.slow_log.pre_redraw_os_drop_publish = None;
        if let Some(previous) = previous {
            previous.update(&mut self.editor_state, source);
        }
        self.docks.source = None;
        #[cfg(windows)]
        {
            let elapsed = if let Some(host) = source.and_then(|wid| self.docks.windows.get_mut(&wid)) {
                host.reader.refresh_gate(&host.window, &self.editor_state, &self.app, self.last_tree.as_ref())
            } else {
                self.screen_reader.as_mut().and_then(|reader| reader.refresh_gate(&main, &self.editor_state, &self.app, self.last_tree.as_ref()))
            };
            if let Some(elapsed) = elapsed { self.slow_log.record_uia_gate_refresh(elapsed); }
        }
    }
}

#[cfg(test)]
#[test]
fn cross_window_coordinates_support_negative_monitors_and_exact_edges() {
    let bounds = UiRect {
        x: 32768.0,
        y: 0.0,
        width: 480.0,
        height: 320.0,
    };
    assert_eq!(
        in_client([-720.0, -360.0], [-800.0, -400.0], bounds),
        Some([32848.0, 40.0])
    );
    assert_eq!(in_client([-320.0, -360.0], [-800.0, -400.0], bounds), None);
    assert_eq!(
        in_client([-800.0, -400.0], [-800.0, -400.0], bounds),
        Some([32768.0, 0.0])
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::EditorInputController;
    use me_ui::UiTree;

    #[test]
    fn primary_scale_change_preserves_pending_tint_in_its_dock() {
        use crate::inspector_raw_image as raw;
        use me_scene::{RectTransform, UiRawImage};

        let mut state = EditorState::default();
        let mut app = crate::build_editor_app(true);
        let entity = app.world.spawn((RectTransform::default(), UiRawImage::default())).id();
        state.select_entity(Some(entity), &app);
        state.native_docks.test_region(1, region(1));
        assert!(raw::tint_command("OpenColor_UiRawImage", &mut state, &mut app));
        let tint = [0.2, 0.4, 0.6, 1.0];
        assert!(raw::stage_tint(&mut state, tint, [true; 4]));

        update_primary_scale(&mut state, 1.5);
        assert_eq!(state.open_menu, OpenMenu::ColorPicker);
        assert_eq!(state.native_docks.popup_owner, Some(1));
        assert_eq!(app.world.get::<UiRawImage>(entity).unwrap().tint, UiRawImage::default().tint);
        assert!(raw::finish_tint(&mut state, &mut app, true));
        assert_eq!(app.world.get::<UiRawImage>(entity).unwrap().tint, tint);
    }

    #[test]
    fn primary_scale_change_dismisses_stale_native_popup() {
        let mut state = EditorState::default();
        state.native_docks.test_region(1, region(1));
        state.open_menu = OpenMenu::HierContext;
        state.context_pos = [32808.0, 25.0];
        state.context_anchor_id = "HierarchyRow".into();
        update_primary_scale(&mut state, 1.0);
        assert_eq!(state.open_menu, OpenMenu::HierContext);
        assert_eq!(state.native_docks.popup_owner, Some(1));

        update_primary_scale(&mut state, 1.5);
        assert_eq!(state.ui_scale_factor, 1.5);
        assert_eq!(state.open_menu, OpenMenu::None);
        assert_eq!(state.native_docks.popup_owner, None);
        assert_eq!(state.native_docks.region(1), Some(region(1)));
        assert_eq!(state.context_pos, [0.0; 2]);
        assert!(state.context_anchor_id.is_empty());
    }

    fn region(lane: u32) -> UiRect {
        UiRect {
            x: lane as f32 * 32768.0,
            y: 0.,
            width: 480.,
            height: 320.,
        }
    }

    #[test]
    fn overlapping_targets_follow_the_visible_window_not_creation_order() {
        let lower = WindowId::from(2_u64);
        let upper = WindowId::from(1_u64);
        let clients = [
            (lower, [60., 40.], region(2)),
            (upper, [50., 30.], region(1)),
        ];
        let point = [80., 80.];
        assert_eq!(
            dock_hit(point, Some(upper), clients.into_iter()),
            Some([32798., 50.])
        );
        assert_eq!(
            dock_hit(point, Some(WindowId::from(3_u64)), clients.into_iter()),
            None
        );
    }

    #[test]
    fn right_click_retargets_same_menu_without_dismissing_a_protected_popup() {
        let mut state = EditorState::default();
        let mut app = crate::build_editor_app(true);
        state.native_docks.test_region(2, region(2));
        state.native_docks.test_region(1, region(1));
        state.open_menu = OpenMenu::DockTabContext;
        state.context_pos = [region(1).x + 30., 16.];
        PreviousPopup::capture(&state, Some(2))
            .unwrap()
            .update(&mut state, Some(2));
        assert_eq!(state.native_docks.popup_rect(state.ui_scale_factor), Some(region(1)));
        let before = PreviousPopup::capture(&state, Some(2)).unwrap();
        crate::controls_ctx::dispatch_right_click(
            [region(2).x + 30., 16.],
            "DockTab_f2_r_0",
            &UiTree::new(),
            &mut state,
            &mut app,
        );
        before.update(&mut state, Some(2));
        assert_eq!(state.open_menu, OpenMenu::DockTabContext);
        assert_eq!(state.native_docks.popup_rect(state.ui_scale_factor), Some(region(2)));
        state.active_modal = crate::state::ActiveModal::SceneSaveAs;
        assert!(PreviousPopup::capture(&state, Some(1)).is_none());
    }

    #[test]
    fn asset_capture_survives_client_exit_but_real_blur_clears_assets_and_sliders() {
        let mut state = EditorState::default();
        state.native_docks.test_region(1, region(1));
        let mut app = crate::build_editor_app(true);
        let mut controls = EditorInputController::default();
        for drag in [
            ActiveDrag::SpriteAsset {
                source: None,
                path: "x.png".into(),
                key: None,
                folder: false,
                deferred_click: None,
                inspector: None,
                start: [50., 30.],
                moved: true,
            },
            ActiveDrag::AudioAsset {
                source: None,
                pointer: crate::state::audio::input::AssetPointer::new(&state, "x.wav".into(), [50., 30.], false),
            },
            ActiveDrag::Slider {
                id: "Slider_SpotIntensity".into(),
                rect: region(1),
                thumb: None,
            },
        ] {
            controls.active_drag = Some(drag);
            controls.handle_window_cursor_left(&mut state, &mut app);
            assert!(controls.active_drag.is_some());
            controls.handle_window_focus_lost(&mut state, &mut app);
            assert!(controls.active_drag.is_none());
        }
    }
}
