use super::frame_debugger_actions::{self as debugger, Status};
use crate::{control_actions::apply_slider_value, controls::{ActiveDrag, EditorInputController}, controls_ctx::{find_named_rect, region_at}, state::{EditorState, FocusPanel, FocusedInput}};
use me_app::App;
use me_ui::{UiRect, UiTree};
use winit::event::MouseButton;

impl EditorInputController {
    pub(crate) fn press_frame_debugger(&mut self, button: MouseButton, name: &str, rect: UiRect, tree: &UiTree, state: &mut EditorState, app: &mut App) -> bool {
        let [x, y] = self.cursor_px;
        if region_at(tree, x, y, &["FrameDebuggerBody"]).is_some() {
            if state.game_input.captured { state.release_game_input(); }
            state.focus_panel = FocusPanel::FrameDebugger;
            self.move_axes = [0.0; 3];
            self.space_held = false;
            if button == MouseButton::Left || button == MouseButton::Middle && name == "FdAttachmentViewport" {
                if name != "Input_FdSearch" || state.focused_input != FocusedInput::FrameDebugSearch { crate::keyboard::finish_text_focus(state, app); }
                state.close_menus();
                let double = state.register_click(name);
                if name == "Slider_FdExposure" && double {
                    debugger::command("Btn_FdExposureReset", state, app, false);
                } else if name.starts_with("Slider_Fd") && state.tools.frame_dbg.status == Status::Frozen {
                    apply_slider_value(name, ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0), state, app);
                    self.active_drag = Some(ActiveDrag::Slider { id: name.to_owned(), rect });
                } else if name == "FdAttachmentViewport" && state.tools.frame_dbg.zoom_pixel {
                    self.active_drag = Some(ActiveDrag::FrameDebugPan { rect });
                } else if matches!(name, "FdSplitLeft" | "FdSplitRight") {
                    let left = name == "FdSplitLeft";
                    if let Some(pane) = find_named_rect(tree, if left { "FdTreePane" } else { "FdStatePane" }) {
                        self.active_drag = Some(ActiveDrag::FrameDebugSplit { left, start_x: x, start_width: pane.width });
                    }
                } else if !debugger::command(name, state, app, double) {
                    state.tools.frame_dbg.menu = None;
                }
            }
            return true;
        }
        state.tools.frame_dbg.menu = None;
        if button == MouseButton::Left && name == "Btn_FrozenResumeLive" {
            state.close_frame_debugger(None);
            return true;
        }
        if (name == "scene_view" && state.tools.frame_dbg.frozen(0)) || (name == "game_view" && state.tools.frame_dbg.frozen(2)) { return true; }
        false
    }
}
