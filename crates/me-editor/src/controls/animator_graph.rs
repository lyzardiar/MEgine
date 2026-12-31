use super::{ActiveDrag, EditorInputController, EditorState, FocusPanel, MouseButton, UiTree, hover_name};
use crate::animator_sub_state_machine::{LayoutNode, LinkSource};
use crate::control_actions::handle_unity_command;
use me_anim::controller::{GraphScope2D, GraphSource2D};
use me_app::App;

pub(super) fn move_layout(node: LayoutNode, group: Option<u64>, start_cursor: [f32; 2], start_pos: [f32; 2], [x, y]: [f32; 2], state: &mut EditorState, app: &mut App) {
    let delta = [x - start_cursor[0], y - start_cursor[1]];
    let moved = delta[0].hypot(delta[1]) >= 3.5;
    if moved { state.last_click = None; }
    crate::inspector_anim2d::edit_controller(state, app, |_, controller| if let Some(position) = node.position(controller, group) {
        *position = if moved { [(start_pos[0] + delta[0]).clamp(-200.0, 1800.0), (start_pos[1] + delta[1]).clamp(-200.0, 1200.0)] } else { start_pos };
    });
}

pub(super) fn release_link(source: LinkSource, start_cursor: [f32; 2], [x, y]: [f32; 2], tree: &UiTree, state: &mut EditorState, app: &mut App) {
    if (x - start_cursor[0]).hypot(y - start_cursor[1]) >= 3.5 {
        crate::animator_sub_state_machine::drop_link(source, &hover_name(tree, x, y), state, app);
    }
}

impl EditorInputController {
    pub(super) fn press_graph(&mut self, name: &str, button: MouseButton, dbl: bool, state: &mut EditorState, app: &mut App) -> bool {
        if name == "AnimatorCanvas" || name.starts_with("AnimSSMEdge_") || name.starts_with("AnimSSMGroup_")
            || name.starts_with("AnimSSM3dGroup_") || name.starts_with("AnimSSM3dLeaf_")
            || name.starts_with("AnimSSMPort_") || name.starts_with("AnimNode_") || name.starts_with("AnimState_") {
            state.focus_panel = FocusPanel::Animator;
            crate::inspector_anim2d::blend::clear_focus(state);
        }
        if button == MouseButton::Left && !state.is_playing && let Some(id) = name.strip_prefix("AnimSSMPort_") {
            let source = match id {
                "Entry" => Some(LinkSource::Entry),
                "Any" => Some(LinkSource::Transition(GraphSource2D::AnyState(state.animator2d.graph.group.map_or(GraphScope2D::Root, GraphScope2D::Group)))),
                _ => id.parse().ok().map(|id| LinkSource::Transition(GraphSource2D::Leaf(id))),
            };
            if let Some(source) = source {
                state.focus_panel = FocusPanel::Animator;
                self.active_drag = Some(ActiveDrag::AnimGraphLink { source, start_cursor: self.cursor_px });
                return true;
            }
        }
        if dbl && let Some(id) = name.strip_prefix("AnimSSMGroup_")
            && crate::animator_sub_state_machine::command(&format!("AnimSSMOpen_{id}"), state, app) { return true; }
        if dbl && let Some(id) = name.strip_prefix("AnimSSM3dGroup_")
            && crate::animator_sub_state_machine_3d::command(&format!("AnimSSM3dOpen_{id}"), state, app) { return true; }
        if button == MouseButton::Left && !state.is_playing
            && let Some(node) = crate::animator_sub_state_machine::LayoutNode::from_widget(name) {
            let group = state.animator2d.graph.group;
            let position = crate::inspector_anim2d::controller_mut(state).and_then(|controller| node.position(controller, group)).copied();
            if let Some(start_pos) = position {
                state.close_menus();
                let _ = crate::animator_sub_state_machine::command(name, state, app);
                state.focus_panel = FocusPanel::Animator;
                crate::inspector_anim2d::begin_controller_drag(state, app);
                self.active_drag = Some(ActiveDrag::AnimGraphLayout { node, group, start_cursor: self.cursor_px, start_pos });
                return true;
            }
        }
        false
    }

    pub(super) fn press_legacy_anim_state(&mut self, name: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut super::SceneRenderer>) -> bool {
        if let Some(si) = name.strip_prefix("AnimState_").and_then(|s| s.parse::<usize>().ok()) {
            state.close_menus();
            let _ = handle_unity_command(name, state, app, renderer);
            if !state.is_playing && state.tools.anim_selected == crate::tool_state::AnimatorSelection::State(si)
                && let Some(owner) = state.inspected_entity()
                && let Some(position) = crate::inspector_anim2d::graph(state, app).and_then(|ctrl| ctrl.states.get(si).map(|st| st.position)) {
                crate::inspector_anim2d::begin_controller_drag(state, app);
                self.active_drag = Some(ActiveDrag::AnimNode {
                    owner, state_idx: si,
                    start_cursor: self.cursor_px,
                    start_pos: position,
                });
            }
            return true;
        }

        false
    }
}
