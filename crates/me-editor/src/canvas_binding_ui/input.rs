use super::{CAMERA_PICKER, MODE_PICKER, MODES, PIXEL_TOGGLE};
use crate::inspector_2d_actions::{handle_command, picker_entries};
use crate::menu_engine::MenuEntry;
use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_scene::UiCanvas;
use winit::keyboard::KeyCode;

pub(crate) fn tab_control(id: &str) -> bool {
    matches!(id, MODE_PICKER | PIXEL_TOGGLE | CAMERA_PICKER | crate::inspector_2d::rect_scale::LINK | "CanvasPingCameraBtn" | "CanvasClearCameraBtn" |
        "CanvasBindActiveCamBtn" | "CanvasClampPlaneBtn" | "CanvasFixWorldSizeBtn" | "CanvasCreateCam2DBtn" | "CanvasScaleModePickBtn" | "CanvasScreenMatchPickBtn" |
        "CanvasSendNavToggle" | "CanvasFirstSelectedPickBtn" | "CanvasPingFirstSelectedBtn" | "CanvasClearFirstSelectedBtn" | "CanvasBindFirstFocusableBtn")
}

pub(crate) fn owns_picker(id: &str) -> bool {
    matches!(id, MODE_PICKER | CAMERA_PICKER | "CanvasScaleModePickBtn" | "CanvasScreenMatchPickBtn" | "CanvasFirstSelectedPickBtn")
}

pub(crate) fn command(id: &str, state: &mut EditorState, canvas: Option<&UiCanvas>) -> bool {
    if id != MODE_PICKER { return false; }
    let Some(canvas) = canvas else { return true; };
    state.focus_panel = FocusPanel::Inspector;
    state.canvas_controls.focus = Some(id.into());
    if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id) {
        state.close_menus();
    } else {
        state.canvas_picker = Some(id.into());
        state.canvas_picker_page = 0;
        state.open_menu = OpenMenu::CanvasPicker;
        let selected = MODES.iter().position(|(mode, _)| *mode == canvas.render_mode).unwrap_or_default();
        state.hovered = format!("CanvasPick_{id}_{selected}");
    }
    true
}

pub(crate) fn key(key: KeyCode, repeat: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.active_modal != ActiveModal::None || state.focus_panel != FocusPanel::Inspector || state.focused_input != FocusedInput::None { return false; }
    if state.open_menu == OpenMenu::CanvasPicker && let Some(anchor) = state.canvas_picker.clone().filter(|id| owns_picker(id)) {
        if key == KeyCode::Escape { state.close_menus(); return true; }
        if key == KeyCode::Tab { state.close_menus(); return false; }
        if !matches!(key, KeyCode::ArrowDown | KeyCode::ArrowUp | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) { return false; }
        let items: Vec<_> = picker_entries(state, app).into_iter().filter_map(|entry| match entry {
            MenuEntry::Item { id, enabled: true, .. } => Some(id),
            _ => None,
        }).collect();
        let count = items.len();
        let current = items.iter().position(|id| *id == state.hovered);
        if count > 0 {
            match key {
                KeyCode::ArrowDown => state.hovered = items[current.map_or(0, |i| (i + 1) % count)].clone(),
                KeyCode::ArrowUp => state.hovered = items[current.map_or(count - 1, |i| (i + count - 1) % count)].clone(),
                _ if !repeat => {
                    let selected = &items[current.unwrap_or(0)];
                    if anchor != CAMERA_PICKER && !matches!(selected.as_str(), "CanvasPickerNext" | "CanvasPickerPrevious") {
                        state.close_menus();
                    }
                    state.canvas_controls.focus = Some(anchor);
                    handle_command(selected, state, app);
                }
                _ => {}
            }
        }
        return true;
    }
    if state.open_menu != OpenMenu::None || !matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) { return false; }
    let Some(control) = state.canvas_controls.focus.clone().filter(|id| tab_control(id)) else { return false; };
    if !state.canvas_tab_order.borrow().1.iter().any(|(id, _)| *id == control) { return false; }
    if !repeat && (control != PIXEL_TOGGLE || key == KeyCode::Space) { handle_command(&control, state, app); }
    true
}

pub(crate) fn reconcile_focus(state: &mut EditorState) -> bool {
    if state.focus_panel != FocusPanel::Inspector { return false; }
    let focus = state.numeric_field.as_deref().or(state.canvas_controls.focus.as_deref());
    if !focus.is_some_and(|id| tab_control(id) || matches!(id, "PlaneDistance" | "WorldPpu" | "RefResX" | "RefResY" | "CanvasMatch" | "CanvasFactor")) { return false; }
    let offset = {
        let (viewport, fields) = &*state.canvas_tab_order.borrow();
        if fields.iter().any(|(id, _)| Some(id.as_str()) == focus) { return false; }
        let Some((_, rect)) = fields.iter().find(|(id, _)| id == MODE_PICKER) else { return false; };
        if rect.y < viewport.y { rect.y - viewport.y } else { (rect.y + rect.height - viewport.y - viewport.height).max(0.0) }
    };
    state.close_menus();
    state.numeric_field = None;
    state.focused_input = FocusedInput::None;
    state.ime_preedit.clear();
    state.canvas_controls.focus = Some(MODE_PICKER.into());
    state.insp_scroll = (state.insp_scroll + offset).max(0.0);
    true
}
