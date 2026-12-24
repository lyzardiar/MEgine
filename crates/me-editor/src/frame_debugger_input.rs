use super::frame_debugger_actions::{self as debugger, Status};
use super::frame_debugger_graph_actions::{self as graph_actions, RgFocus, RgSection, RgZoom};
use super::frame_debugger_pixel_history::{PICK_DRAG_DISTANCE, PixelFocus};
use crate::{control_actions::apply_slider_value, controls::{ActiveDrag, EditorInputController}, controls_ctx::{find_named_rect, hover_name, region_at}, state::{EditorState, FocusPanel, FocusedInput}};
use me_app::App;
use me_ui::{UiRect, UiTree};
use winit::event::{MouseButton, MouseScrollDelta};

impl EditorInputController {
    pub(crate) fn move_frame_debugger_picker(&self, tree: Option<&UiTree>, state: &mut EditorState) {
        let history = &mut state.tools.frame_dbg.pixel_history;
        if history.picking {
            history.pointer_active = true;
            history.hovered = tree.and_then(|tree| (hover_name(tree, self.cursor_px[0], self.cursor_px[1]) == "FdAttachmentViewport").then_some(self.cursor_px));
        }
    }

    pub(crate) fn pan_frame_debugger(rect: UiRect, [dx, dy]: [f32; 2], state: &mut EditorState) {
        let fd = &mut state.tools.frame_dbg;
        if let Some(size) = fd.attachment(fd.options.attachment).map(|a| a.size) {
            let max = [((size[0] as f32 - rect.width) * 0.5).max(0.0), ((size[1] as f32 - rect.height) * 0.5).max(0.0)];
            fd.pan = [(fd.pan[0] + dx).clamp(-max[0], max[0]), (fd.pan[1] + dy).clamp(-max[1], max[1])];
        }
    }

    pub(crate) fn release_frame_debugger(&mut self, button: MouseButton, tree: &UiTree, state: &mut EditorState) -> bool {
        if button != MouseButton::Left { return false; }
        let Some(ActiveDrag::FrameDebugPick { start, dragged, can_confirm, .. }) = self.active_drag else { return false; };
        self.active_drag = None;
        let [x, y] = self.cursor_px;
        if can_confirm && !dragged && (x - start[0]).hypot(y - start[1]) < PICK_DRAG_DISTANCE && hover_name(tree, x, y) == "FdAttachmentViewport" {
            state.tools.frame_dbg.confirm_pixel_at(self.cursor_px);
        }
        true
    }

    pub(crate) fn wheel_frame_debugger_graph(&mut self, tree: &UiTree, delta: MouseScrollDelta, state: &mut EditorState) -> bool {
        let [x, y] = self.cursor_px;
        let Some(region) = region_at(tree, x, y, &["FdRgNodeScroll", "FdRgLifetimeScroll", "FdRgLifetimeNames", "FdRgDetailScroll"]) else { return false };
        let [side, up] = match delta {
            MouseScrollDelta::LineDelta(dx, dy) => [dx * 54.0, dy * 54.0],
            MouseScrollDelta::PixelDelta(delta) => [delta.x as f32, delta.y as f32],
        };
        let graph = &mut state.tools.frame_dbg.graph;
        let scroll = |offset: &std::cell::Cell<f32>, max: &std::cell::Cell<f32>, delta: f32| offset.set((offset.get() - delta).clamp(0.0, max.get()));
        match region.as_str() {
            "FdRgNodeScroll" => scroll(&graph.node_scroll, &graph.node_max, up),
            "FdRgDetailScroll" => scroll(&graph.detail_scroll, &graph.detail_max, up),
            "FdRgLifetimeNames" => scroll(&graph.lane_scroll, &graph.lane_max, up),
            _ if self.modifiers.control_key() && up != 0.0 => {
                let narrow = find_named_rect(tree, "FrameDebuggerBody").is_some_and(|rect| rect.width < 560.0);
                let zoom = match (graph.zoom_at(narrow), up > 0.0) {
                    (RgZoom::Compact, true) | (RgZoom::Wide, false) => RgZoom::Std,
                    (RgZoom::Std | RgZoom::Wide, true) => RgZoom::Wide,
                    _ => RgZoom::Compact,
                };
                graph.zoom = Some(zoom);
                graph.timeline_follow.set(None);
            }
            _ if side != 0.0 || self.modifiers.shift_key() || graph.lane_max.get() == 0.0 =>
                scroll(&graph.timeline_scroll, &graph.timeline_max, if side != 0.0 { side } else { up }),
            _ => scroll(&graph.lane_scroll, &graph.lane_max, up),
        }
        true
    }

    pub(crate) fn press_frame_debugger(&mut self, button: MouseButton, name: &str, rect: UiRect, tree: &UiTree, state: &mut EditorState, app: &mut App) -> bool {
        let [x, y] = self.cursor_px;
        if region_at(tree, x, y, &["FrameDebuggerBody"]).is_some() {
            if state.game_input.captured { state.release_game_input(); }
            state.focus_panel = FocusPanel::FrameDebugger;
            self.cancel_camera_fly();
            self.space_held = false;
            if let Some(domain) = region_at(tree, x, y, &["FdGraphPane", "FdStatePane", "FdTreePane"]) {
                state.tools.frame_dbg.graph.focus = match domain.as_str() { "FdGraphPane" => RgFocus::Graph, "FdStatePane" => RgFocus::State, _ => RgFocus::Tree };
                state.tools.frame_dbg.pixel_history.focus = PixelFocus::None;
            }
            if button == MouseButton::Left || button == MouseButton::Middle && name == "FdAttachmentViewport" {
                if let Some(section) = region_at(tree, x, y, &["FdRgNodeSection", "FdRgLifetimeSection"]) {
                    state.tools.frame_dbg.graph.section = if section == "FdRgNodeSection" { RgSection::Nodes } else { RgSection::Slots };
                }
                if !matches!((name, state.focused_input), ("Input_FdSearch", FocusedInput::FrameDebugSearch) | ("Input_FdRgSearch", FocusedInput::FrameDebugGraphSearch)) {
                    crate::keyboard::finish_text_focus(state, app);
                }
                state.close_menus();
                let graph_click = name.starts_with("FdRgNodeRow_").then(|| graph_actions::graph_for_view(&state.tools.frame_dbg))
                    .flatten().map(|graph| format!("{}:{name}", graph.submit_index));
                let double = state.register_click(graph_click.as_deref().unwrap_or(name));
                if name == "Slider_FdExposure" && double {
                    debugger::command("Btn_FdExposureReset", state, app, false);
                } else if name.starts_with("Slider_Fd") && state.tools.frame_dbg.status == Status::Frozen {
                    apply_slider_value(name, ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0), state, app);
                    self.active_drag = Some(ActiveDrag::Slider { id: name.to_owned(), rect, thumb: None });
                } else if name == "FdAttachmentViewport" && button == MouseButton::Left && state.tools.frame_dbg.pixel_history.picking {
                    let fd = &mut state.tools.frame_dbg;
                    fd.pixel_history.focus = PixelFocus::Image;
                    let can_confirm = fd.pixel_geometry().and_then(|geometry| geometry.pixel_at(self.cursor_px)).is_some();
                    self.active_drag = Some(ActiveDrag::FrameDebugPick { rect, start: self.cursor_px, dragged: false, can_confirm });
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
        state.tools.frame_dbg.graph.menu = None;
        if button == MouseButton::Left { state.tools.frame_dbg.pixel_history.focus = PixelFocus::None; }
        if button == MouseButton::Left && name == "Btn_FrozenResumeLive" {
            return debugger::command(name, state, app, false);
        }
        if (name == "scene_view" && state.tools.frame_dbg.frozen(0)) || (name == "game_view" && state.tools.frame_dbg.frozen(2)) { return true; }
        false
    }
}
