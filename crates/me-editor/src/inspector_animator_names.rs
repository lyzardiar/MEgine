//! Entity Animator fields. Parameter identifiers are shared across all layers of a controller.
use super::{blend, doc, field_row, fields, kit, pk, row, tl, ui};
use crate::{inspector_components::animator::{change_param, index}, state::EditorState, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorParam, AnimatorParamValue as Param, AnimatorStateNode, BlendTree3D, controller::valid_graph_name_2d};
use me_app::App;
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};

const NAME: &str = "Input_AnimGraphStateName";
const SPEED: &str = "Input_AnimGraphSpeed";
const DURATION: &str = "Input_AnimGraphDuration";
const BOB: &str = "Input_AnimGraphBob";
const SPIN: &str = "Input_AnimGraphSpin";
const PARAM: &str = "Input_AnimGraphName_";
const VALUE: &str = "Input_AnimGraphValue_";

pub(super) fn tab_stop(id: &str) -> bool {
    ["AnimGraphRemove_", "AnimParamToggle_", "AnimParamTrig_", "AnimParamInc_", "AnimParamDec_"].iter().any(|prefix| id.starts_with(prefix))
}

pub(crate) fn state_fields(tree: &mut UiTree, state: &EditorState, side: UiNodeId, node: &AnimatorStateNode, width: f32, skinned: bool) {
    field_row(tree, state, side, NAME, "Name", &node.name, width);
    let speed = row(tree, side, SPEED, "Speed");
    ui::slider_bar(tree, speed, "Slider_AnimStateSpeed", node.speed, 0.1, 3.0);
    doc::field(tree, state, speed, SPEED, 62.0, &node.speed.to_string());
    doc::field_error(tree, state, side, SPEED, width);
    if !skinned {
        field_row(tree, state, side, DURATION, "Length (s)", &node.duration.to_string(), width);
        field_row(tree, state, side, BOB, "Bob Height", &node.bob_amp.to_string(), width);
        field_row(tree, state, side, SPIN, "Spin (°/s)", &node.spin_deg.to_string(), width);
    }
}

pub(crate) fn parameter_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, i: usize, param: &AnimatorParam, width: f32, skinned: bool) {
    let name = format!("{PARAM}{i}");
    let remove = format!("AnimGraphRemove_{i}");
    let header = kit::row(tree, format!("AnimParamHeader_{i}"), 20.0, 4.0, [0.0; 2]);
    let type_picker = skinned && matches!(state.tools.anim_selected, AnimatorSelection::State(_))
        && state.inspected_entity().is_some_and(|owner| crate::inspector_actions::components::edit_lock(state, owner).is_empty());
    if type_picker {
        let id = format!("{}{i}", crate::animator_skin3d_ext::authoring::PARAM_TYPE);
        crate::inspector_skinned_3d::button(tree, state, header, &id, param.value.kind_badge(), 40.0, false, pk::TEXT);
    } else {
        let kind = kit::text(tree, format!("{name}::type"), param.value.kind_badge(), 10.0, pk::MUTED, FontKind::Sans, Some(32.0));
        tree.add_child(header, kind);
    }
    if state.is_playing {
        let label = kit::text_grow(tree, format!("{name}::label"), &param.name, 11.5, pk::TEXT, FontKind::Sans);
        tree.add_child(header, label);
    } else {
        doc::field(tree, state, header, &name, width - if type_picker { 68.0 } else { 60.0 }, &param.name);
        let delete = kit::icon_btn(tree, state, &remove, ic::MINUS, 20.0, 11.0, false, pk::MUTED);
        tree.get_mut(delete).unwrap().accessible_label = Some(format!("Remove parameter {}", param.name));
        tree.add_child(header, delete);
    }
    tree.add_child(parent, header);
    for id in [&name, &remove] { doc::field_error(tree, state, parent, id, width); }
    if type_picker { doc::field_error(tree, state, parent, &format!("{}{i}", crate::animator_skin3d_ext::authoring::PARAM_TYPE), width); }
    let id = format!("{VALUE}{i}");
    let value = kit::row(tree, format!("AnimParamValue_{i}"), 21.0, 4.0, [0.0; 2]);
    let label = kit::text(tree, format!("{id}::label"), "Value", 10.0, pk::MUTED, FontKind::Sans, Some(32.0));
    tree.add_child(value, label);
    match param.value {
        Param::Float(v) => {
            ui::slider_bar(tree, value, &format!("Slider_AnimParam_{i}"), v, 0.0, 2.0);
            number(tree, state, value, &id, 68.0, v.to_string());
        }
        Param::Int(v) => {
            let dec = kit::icon_btn(tree, state, &format!("AnimParamDec_{i}"), ic::MINUS, 20.0, 11.0, false, pk::TEXT);
            let inc = kit::icon_btn(tree, state, &format!("AnimParamInc_{i}"), ic::PLUS, 20.0, 11.0, false, pk::TEXT);
            tree.add_child(value, dec);
            number(tree, state, value, &id, width - 84.0, v.to_string());
            tree.add_child(value, inc);
        }
        Param::Bool(b) => {
            let toggle = ui::checkbox_box(tree, &format!("AnimParamToggle_{i}"), b);
            tree.get_mut(toggle).unwrap().accessible_label = Some(format!("{} {b}", param.name));
            tree.add_child(value, toggle);
        }
        Param::Trigger(armed) => {
            let fire = kit::text_btn(tree, state, &format!("AnimParamTrig_{i}"), Some(ic::CIRCLE), if armed { "Reset" } else { "Fire" }, false, 20.0, true, armed, if armed { pk::WARN } else { pk::INFO });
            tree.add_child(value, fire);
        }
    }
    tree.add_child(parent, value);
    doc::field_error(tree, state, parent, &id, width);
}

fn number(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, width: f32, value: String) {
    if state.is_playing {
        let text = kit::text(tree, format!("{id}::live"), &value, 11.0, pk::HI, FontKind::Mono, Some(width));
        tree.add_child(row, text);
    } else { doc::field(tree, state, row, id, width, &value); }
}

pub(super) fn field_value(state: &EditorState, ctrl: &AnimatorController, id: &str) -> Option<String> {
    if let Some(i) = index(id, PARAM) { return Some(ctrl.parameters.get(i)?.name.clone()); }
    if let Some(i) = index(id, VALUE) {
        return match ctrl.parameters.get(i)?.value {
            Param::Float(v) => Some(v.to_string()),
            Param::Int(v) => Some(v.to_string()),
            _ => None,
        };
    }
    let AnimatorSelection::State(i) = state.tools.anim_selected else { return None };
    let node = ctrl.states.get(i)?;
    match id {
        NAME => Some(node.name.clone()),
        SPEED => Some(node.speed.to_string()),
        DURATION => Some(node.duration.to_string()),
        BOB => Some(node.bob_amp.to_string()),
        SPIN => Some(node.spin_deg.to_string()),
        _ => None,
    }
}

fn parameter_refs(ctrl: &mut AnimatorController, mut visit: impl FnMut(&mut String)) {
    let layers = std::iter::once((&mut ctrl.states, &mut ctrl.transitions)).chain(ctrl.override_layer_2d.iter_mut().map(|layer| (&mut layer.states, &mut layer.transitions)));
    for (states, transitions) in layers {
        for node in states {
            if let Some(tree) = &mut node.blend_tree_1d { visit(&mut tree.parameter); }
            if let Some(tree) = &mut node.blend_tree_2d_directional { visit(&mut tree.parameter_x); visit(&mut tree.parameter_y); }
            if let Some(tree) = &mut node.blend_tree_2d_cartesian { visit(&mut tree.parameter_x); visit(&mut tree.parameter_y); }
            match node.blend_tree_3d.as_deref_mut() {
                Some(BlendTree3D::Linear(tree)) => visit(&mut tree.parameter),
                Some(BlendTree3D::Directional(tree)) => { visit(&mut tree.parameter_x); visit(&mut tree.parameter_y); }
                None => (),
            }
        }
        for edge in transitions {
            if let Some(condition) = &mut edge.condition { visit(&mut condition.param); }
        }
    }
    if let Some(graph) = &mut ctrl.sub_state_machine_2d {
        for edge in &mut graph.edges {
            if let Some(condition) = &mut edge.condition { visit(&mut condition.param); }
        }
    }
    if let Some(graph) = &mut ctrl.sub_state_machine_3d {
        for edge in &mut graph.edges {
            if let Some(condition) = &mut edge.condition { visit(&mut condition.param); }
        }
    }
    for layer in &mut ctrl.layers_3d {
        for edge in &mut layer.transitions {
            if let Some(condition) = &mut edge.condition { visit(&mut condition.param); }
        }
        if let Some(graph) = &mut layer.sub_state_machine_3d {
            for edge in &mut graph.edges {
                if let Some(condition) = &mut edge.condition { visit(&mut condition.param); }
            }
        }
    }
}

pub(crate) fn parameter_referenced(ctrl: &mut AnimatorController, name: &str) -> bool {
    let mut used = false;
    parameter_refs(ctrl, |reference| used |= reference.as_str() == name);
    used
}

pub(super) fn remove(state: &mut EditorState, app: &mut App, index: usize, id: &str) {
    fields::animator(state, app, |state, ctrl| {
        let Some(name) = ctrl.parameters.get(index).map(|p| p.name.clone()) else { return };
        if parameter_referenced(ctrl, &name) { return blend::error(state, id, "In use by a transition or blend tree."); }
        ctrl.parameters.remove(index);
        blend::reset(state);
        if !ctrl.parameters.is_empty() { blend::set_focus(state, &format!("{PARAM}{}", index.min(ctrl.parameters.len() - 1))); }
    });
}

fn rename_state(state: &mut EditorState, ctrl: &mut AnimatorController, i: usize, name: &str) -> Result<(), &'static str> {
    if !valid_graph_name_2d(name) || name.chars().any(char::is_control) { return Err("Use a nonempty, non-reserved state name."); }
    if ctrl.states.iter().enumerate().any(|(row, node)| row != i && node.name == name) { return Err("State name already exists."); }
    let old = ctrl.states[i].name.clone();
    if let Some(graph) = &ctrl.sub_state_machine_2d {
        let id = graph.leaves.iter().find(|leaf| leaf.state == old).ok_or("Missing graph leaf.")?.id;
        ctrl.rename_graph_leaf_2d(id, name.into()).map_err(|_| "Invalid graph name or binding.")?;
    } else if let Some(graph) = &ctrl.sub_state_machine_3d {
        let id = graph.leaves.iter().find(|leaf| leaf.state == old).ok_or("Missing graph leaf.")?.id;
        ctrl.rename_graph_leaf_3d(id, name.into()).map_err(|_| "Invalid graph name or binding.")?;
    } else { ctrl.states[i].name = name.into(); }
    let update = |reference: &mut String| if *reference == old { name.clone_into(reference); };
    update(&mut ctrl.default_state);
    update(&mut ctrl.current_state);
    if let Some(source) = &mut state.tools.anim_pending_src { update(source); }
    for edge in &mut ctrl.transitions {
        update(&mut edge.from_state);
        update(&mut edge.to_state);
    }
    Ok(())
}

fn edit(state: &mut EditorState, ctrl: &mut AnimatorController, field: &str, text: &str) -> Result<(), &'static str> {
    let number = || crate::inspector_actions::finite_number(text).ok_or("Enter a finite number.");
    if let Some(i) = index(field, PARAM) {
        if text.is_empty() || text.chars().any(char::is_control) { return Err("Enter a parameter name."); }
        if ctrl.parameters.iter().enumerate().any(|(row, p)| row != i && p.name == text) { return Err("Parameter name already exists."); }
        let old = std::mem::replace(&mut ctrl.parameters[i].name, text.into());
        parameter_refs(ctrl, |reference| if *reference == old { text.clone_into(reference); });
    } else if let Some(i) = index(field, VALUE) {
        let value = match ctrl.parameters[i].value {
            Param::Float(_) => Param::Float(number()?),
            Param::Int(_) => Param::Int(text.parse().map_err(|_| "Enter a 32-bit integer.")?),
            _ => return Ok(()),
        };
        change_param(ctrl, i, value, true);
    } else if let AnimatorSelection::State(i) = state.tools.anim_selected {
        match field {
            NAME => return rename_state(state, ctrl, i, text),
            SPEED => ctrl.states[i].speed = number()?,
            DURATION => {
                let duration = number()?;
                if duration < 0.1 { return Err("Length must be at least 0.1 s."); }
                ctrl.states[i].duration = duration;
            }
            BOB => ctrl.states[i].bob_amp = number()?,
            SPIN => ctrl.states[i].spin_deg = number()?,
            _ => (),
        }
    }
    Ok(())
}

pub(super) fn commit(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if doc::controller(state, app).and_then(|ctrl| field_value(state, ctrl, field)).is_none() { return false; }
    let text = state.numeric_draft.trim().to_owned();
    if let Some(Err(reason)) = fields::animator(state, app, |state, ctrl| edit(state, ctrl, field, &text)) {
        tl::focus_field(state, field, state.numeric_draft.clone());
        blend::error(state, field, reason);
    } else { state.animator2d.blend.clear_error(field); }
    true
}
