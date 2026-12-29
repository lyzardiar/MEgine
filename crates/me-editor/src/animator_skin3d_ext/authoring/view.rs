use super::*;
use crate::{inspector_skinned_3d as skin_ui, theme_ext::pk};
use me_ui::{UiNodeId, UiStyle, UiTree};

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, app: &App, parent: UiNodeId, owner: Entity, node: &AnimatorStateNode, width: f32) {
    let editable = crate::inspector_actions::components::edit_lock(state, owner).is_empty() && state.inspected_entities().len() == 1;
    let clips = skinning_3d::clip_names(app, owner);
    let mut view = View { tree, state, parent, width, editable, clips: &clips };
    view.caption("Anim3dMotionType", "Motion Type", pk::MUTED);
    view.picker(MODE, Mode::of(node).label());
    if let Some(tree) = node.blend_tree_3d.as_deref() {
        view.field(PERIOD, "Cycle (s)", &node.duration.to_string());
        match tree {
            BlendTree3D::Linear(tree) => {
                view.caption("Anim3dParamLabel", "Float Parameter", pk::MUTED);
                view.picker(PARAM_X, &tree.parameter);
                for (i, child) in tree.children.iter().enumerate() {
                    view.caption(&format!("Anim3dChildLabel_{i}"), &format!("Child {}", i + 1), pk::MUTED);
                    view.clip(&format!("{CHILD_CLIP}{i}"), &child.clip);
                    view.field(&format!("{THRESHOLD}{i}"), "Threshold", &child.threshold.to_string());
                    if tree.children.len() > 2 { view.action(&format!("{REMOVE}{i}"), "Remove Child"); }
                }
                view.action(ADD, "Add Child");
            }
            BlendTree3D::Directional(tree) => {
                for (anchor, suffix, parameter) in [(PARAM_X, "X", &tree.parameter_x), (PARAM_Y, "Y", &tree.parameter_y)] {
                    view.caption(&format!("Anim3dParamLabel{suffix}"), &format!("Float Parameter {suffix}"), pk::MUTED);
                    view.picker(anchor, parameter);
                }
                view.caption("Anim3dCenterLabel", "Center Clip", pk::MUTED);
                view.clip(CENTER, tree.center.as_deref().unwrap_or(""));
                if tree.center.is_some() { view.action(CLEAR_CENTER, "Remove Center"); }
                for (i, child) in tree.directions.iter().enumerate() {
                    view.caption(&format!("Anim3dDirectionLabel_{i}"), &format!("Direction {}", i + 1), pk::MUTED);
                    view.clip(&format!("{CHILD_CLIP}{i}"), &child.clip);
                    view.field(&format!("{DIRECTION}{i}"), "X, Y", &format!("{}, {}", child.x, child.y));
                    if tree.directions.len() > 2 { view.action(&format!("{REMOVE}{i}"), "Remove Direction"); }
                }
                view.action(ADD, "Add Direction");
            }
        }
    }
    view.caption("Anim3dEventLabel", "State Events", pk::MUTED);
    if let Some(row) = event_index(state, owner, node) {
        let event = &node.events_3d[row];
        view.picker(EVENT, &format!("{} of {} · {}", row + 1, node.events_3d.len(), event.function));
        view.field(EVENT_TICK, &format!("Tick (0–{ANIMATION_TICKS_3D})"), &event.tick.to_string());
        view.field(EVENT_FUNCTION, "Function", &event.function);
        view.caption("Anim3dEventTypeLabel", "Parameter Type", pk::MUTED);
        view.picker(EVENT_TYPE, tl::events::param_kind(&event.param));
        if event.param != Param::None { view.field(EVENT_VALUE, "Value", &tl::events::param_text(&event.param)); }
        view.action(REMOVE_EVENT, "Remove Event");
    }
    if node.events_3d.len() < MAX_CLIP_EVENTS_2D { view.action(ADD_EVENT, "Add Event"); }
}

struct View<'a> {
    tree: &'a mut UiTree,
    state: &'a EditorState,
    parent: UiNodeId,
    width: f32,
    editable: bool,
    clips: &'a [String],
}

impl View<'_> {
    fn caption(&mut self, id: &str, label: &str, color: [f32; 4]) {
        skin_ui::wrapped(self.tree, self.parent, id, label, self.width, color);
    }

    fn field(&mut self, id: &str, label: &str, value: &str) {
        self.caption(&format!("{id}::label"), label, pk::MUTED);
        if self.editable { doc::field(self.tree, self.state, self.parent, id, self.width, value); }
        else { self.caption(&format!("{id}::read"), value, pk::TEXT); }
        doc::field_error(self.tree, self.state, self.parent, id, self.width);
    }

    fn picker(&mut self, id: &str, value: &str) {
        if self.editable {
            let open = self.state.open_menu == OpenMenu::Skin3dPicker
                && self.state.skin_ui.picker.as_ref().is_some_and(|(anchor, _, _)| anchor == id);
            let text = doc::short(value, ((self.width - 20.0) / 7.0).max(5.0) as usize);
            let picker = crate::insp_widgets::picker_field(self.tree, self.state, id, None, &text, open);
            let style = self.tree.get(picker).unwrap().style;
            self.tree.set_style(picker, UiStyle { width: Some(self.width), height: Some(22.0), flex_grow: 0.0, ..style });
            self.tree.get_mut(picker).unwrap().accessible_label = Some(value.into());
            self.tree.add_child(self.parent, picker);
        } else { self.caption(&format!("{id}::read"), value, pk::TEXT); }
        doc::field_error(self.tree, self.state, self.parent, id, self.width);
    }

    fn clip(&mut self, id: &str, clip: &str) {
        if clip.is_empty() { self.picker(id, "None"); }
        else if self.clips.iter().any(|name| name == clip) { self.picker(id, clip); }
        else { self.picker(id, &format!("Missing Clip '{}'", clip)); }
    }

    fn action(&mut self, id: &str, label: &str) {
        if self.editable { skin_ui::button(self.tree, self.state, self.parent, id, label, self.width, false, pk::TEXT); }
        doc::field_error(self.tree, self.state, self.parent, id, self.width);
    }
}
