use super::{doc, kit, message, pk, parse_weight};
use crate::{menu_engine::{MenuEntry, item}, state::{EditorState, FocusedInput}, timeline_2d_actions as tl, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorParamValue, AnimatorTransition, ConditionOp, anim2d::{BlendCurve2D, MAX_BLEND_DURATION_2D}, controller::{ParamCondition, valid_graph_name_2d}};
use me_app::App;
use me_ui::{FontKind, UiNodeId, UiTree};

const PARAM: &str = "AnimLayerConditionParam";
const OP: &str = "AnimLayerConditionOp";
const CURVE: &str = "AnimLayerTransitionCurve";
const INTERRUPT: &str = "AnimLayerTransitionInterrupt";
const DELETE: &str = "AnimLayerDeleteTransition";
const EXIT: &str = "Field_AnimLayerExitTime";
const DURATION: &str = "Field_AnimLayerBlendDuration";
const SWITCH: &str = "Field_AnimLayerDiscreteSwitch";
const THRESHOLD: &str = "Field_AnimLayerConditionThreshold";
const NAME: &str = "Field_AnimLayerStateName";

pub(crate) fn is_parameter_picker(anchor: &str) -> bool { anchor == PARAM }

fn operations(value: &AnimatorParamValue) -> &'static [ConditionOp] {
    use ConditionOp::*;
    match value {
        AnimatorParamValue::Float(_) | AnimatorParamValue::Int(_) => &[Greater, Less, Equals],
        AnimatorParamValue::Bool(_) | AnimatorParamValue::Trigger(_) => &[IfTrue, IfFalse],
    }
}

fn field_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, value: &str, width: f32) {
    let row = kit::row(tree, format!("{id}::row"), 22.0, 4.0, [0.0, 0.0]);
    let caption = kit::text_grow(tree, format!("{id}::label"), label, 11.0, pk::TEXT, FontKind::Sans);
    tree.add_child(row, caption);
    doc::field(tree, state, row, id, (width - 86.0).max(48.0), value);
    tree.add_child(parent, row);
    if let Some((_, error)) = state.animator2d.blend.issue().filter(|(field, _)| field == id) {
        message(tree, parent, &format!("{id}::error"), error, pk::ERR, width);
    }
}

pub(crate) fn state_name_field(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, name: &str, width: f32) {
    field_row(tree, state, parent, NAME, "Name", name, width);
}

pub(crate) fn transition_controls(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, ctrl: &AnimatorController, edge: &AnimatorTransition, width: f32) {
    if state.is_playing { return; }
    let parameter = edge.condition.as_ref().map_or("None", |guard| guard.param.as_str());
    let label = format!("Condition: {}", doc::short(parameter, 15));
    let node = doc::button(tree, state, parent, PARAM, &label, pk::HI);
    tree.get_mut(node).unwrap().accessible_label = Some(format!("Condition parameter {parameter}"));
    if let Some(condition) = &edge.condition {
        doc::button(tree, state, parent, OP, &format!("Operation {}", condition.op.symbol()), pk::HI);
        if !matches!(condition.op, ConditionOp::IfTrue | ConditionOp::IfFalse) {
            field_row(tree, state, parent, THRESHOLD, "Threshold", &condition.threshold.to_string(), width);
        }
    }
    if edge.has_exit_time { field_row(tree, state, parent, EXIT, "Exit Time", &edge.exit_time.to_string(), width); }
    field_row(tree, state, parent, DURATION, "Blend (s)", &edge.blend_2d.duration_sec.to_string(), width);
    field_row(tree, state, parent, SWITCH, "Frame switch", &edge.blend_2d.discrete_switch_weight.to_string(), width);
    doc::button(tree, state, parent, CURVE, &format!("Curve: {:?}", edge.blend_2d.curve), pk::HI);
    doc::button(tree, state, parent, INTERRUPT, if edge.blend_2d.interruptible { "Interruptible: On" } else { "Interruptible: Off" }, pk::HI);
    if edge.condition.as_ref().is_some_and(|rule| !ctrl.parameters.iter().any(|param| param.name == rule.param)) {
        message(tree, parent, "AnimLayerMissingCondition", "Select an existing Controller parameter.", pk::ERR, width);
    }
    doc::button(tree, state, parent, DELETE, "Delete Transition", pk::ERR);
}

fn parameter_controller<'a>(state: &'a EditorState, app: &'a App) -> Option<&'a AnimatorController> {
    if state.is_playing || !state.animator2d.layer.override_selected || state.animator2d.layer.confirm_remove { return None; }
    let AnimatorSelection::Transition(index) = state.tools.anim_selected else { return None };
    let controller = doc::controller(state, app)?;
    controller.override_layer_2d.as_ref()?.transitions.get(index)?;
    Some(controller)
}

pub(crate) fn picker(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<MenuEntry>> {
    if anchor != PARAM { return None; }
    let controller = parameter_controller(state, app)?;
    let mut choices = vec![item("AnimLayerParameterNone", None, "None", "")];
    choices.extend(controller.parameters.iter().enumerate().map(|(index, param)| item(format!("AnimLayerParameter_{index}"), None, &param.name, param.value.kind_badge())));
    Some(tl::paginate_by(state, choices, 10))
}

fn numeric_value(ctrl: &AnimatorController, selection: AnimatorSelection, field: &str) -> Option<String> {
    if let AnimatorSelection::State(index) = selection && field == NAME { return ctrl.states.get(index).map(|node| node.name.clone()); }
    let AnimatorSelection::Transition(index) = selection else { return None };
    let edge = ctrl.transitions.get(index)?;
    let value = match field {
        EXIT => edge.exit_time,
        DURATION => edge.blend_2d.duration_sec,
        SWITCH => edge.blend_2d.discrete_switch_weight,
        THRESHOLD => edge.condition.as_ref()?.threshold,
        _ => return None,
    };
    Some(value.to_string())
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.is_playing || !state.animator2d.layer.override_selected || state.animator2d.layer.confirm_remove { return false; }
    if matches!(name, NAME | EXIT | DURATION | SWITCH | THRESHOLD) {
        let value = doc::graph(state, app).and_then(|ctrl| numeric_value(&ctrl, state.tools.anim_selected, name));
        if let Some(value) = value {
            tl::focus_field(state, name, value);
            doc::blend::set_focus(state, name);
        }
        return true;
    }
    let AnimatorSelection::Transition(index) = state.tools.anim_selected else { return false; };
    if name == PARAM {
        if parameter_controller(state, app).is_some() {
            tl::open_picker(state, PARAM, state.inspected_entity());
            doc::blend::set_focus(state, PARAM);
        }
        return true;
    }
    let parameter = name.strip_prefix("AnimLayerParameter_").and_then(|index| index.parse::<usize>().ok());
    if parameter.is_none() && !matches!(name, OP | CURVE | INTERRUPT | DELETE | "AnimLayerParameterNone") { return false; }
    doc::edit_graph(state, app, |state, ctrl| {
        let Some(edge) = ctrl.transitions.get_mut(index) else { return; };
        if let Some(parameter) = parameter {
            if let Some(param) = ctrl.parameters.get(parameter) {
                edge.condition = Some(ParamCondition { param: param.name.clone(), op: operations(&param.value)[0], threshold: 0.0 });
            }
            return;
        }
        match name {
            "AnimLayerParameterNone" => edge.condition = None,
            OP => if let Some(condition) = &mut edge.condition && let Some(param) = ctrl.parameters.iter().find(|param| param.name == condition.param) {
                let choices = operations(&param.value);
                condition.op = choices[choices.iter().position(|op| *op == condition.op).map_or(0, |index| (index + 1) % choices.len())];
            },
            CURVE => edge.blend_2d.curve = match edge.blend_2d.curve { BlendCurve2D::Linear => BlendCurve2D::SmoothStep, BlendCurve2D::SmoothStep => BlendCurve2D::Linear },
            INTERRUPT => edge.blend_2d.interruptible = !edge.blend_2d.interruptible,
            DELETE => { ctrl.transitions.remove(index); state.tools.anim_selected = AnimatorSelection::None; }
            _ => {}
        }
    });
    true
}

pub(super) fn commit_field(state: &mut EditorState, app: &mut App, name: &str) -> bool {
    if !matches!(name, NAME | EXIT | DURATION | SWITCH | THRESHOLD) { return false; }
    if state.is_playing || !state.animator2d.layer.override_selected { return true; }
    let text = state.numeric_draft.trim().to_owned();
    let result = doc::edit_graph(state, app, |state, ctrl| edit_value(ctrl, state.tools.anim_selected, name, &text));
    if matches!(result, Some(Ok(()))) { state.animator2d.blend.clear_error(name); }
    if let Some(Err(error)) = result {
        state.numeric_field = Some(name.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        doc::blend::error(state, name, error);
    }
    true
}

fn edit_value(ctrl: &mut AnimatorController, selection: AnimatorSelection, field: &str, text: &str) -> Result<(), &'static str> {
    if let AnimatorSelection::State(index) = selection && field == NAME {
        if !valid_graph_name_2d(text) || ctrl.states.iter().enumerate().any(|(row, node)| row != index && node.name == text) {
            return Err("Use a unique state name in this layer.");
        }
        let Some(node) = ctrl.states.get_mut(index) else { return Ok(()); };
        let old = std::mem::replace(&mut node.name, text.into());
        if ctrl.default_state == old { ctrl.default_state.clone_from(&node.name); }
        for edge in &mut ctrl.transitions {
            if edge.from_state == old { edge.from_state.clone_from(&node.name); }
            if edge.to_state == old { edge.to_state.clone_from(&node.name); }
        }
        return Ok(());
    }
    let AnimatorSelection::Transition(index) = selection else { return Ok(()); };
    let Some(edge) = ctrl.transitions.get_mut(index) else { return Ok(()); };
    let finite = || text.parse::<f32>().ok().filter(|v| v.is_finite()).ok_or("Enter a finite number.");
    match field {
        EXIT => { edge.exit_time = in_range(finite()?, f32::MAX, "Enter a non-negative exit time.")?; }
        DURATION => { edge.blend_2d.duration_sec = in_range(finite()?, MAX_BLEND_DURATION_2D, "Blend duration must be between 0 and 10 seconds.")?; }
        SWITCH => { edge.blend_2d.discrete_switch_weight = parse_weight(text)?; }
        THRESHOLD => if let Some(condition) = &mut edge.condition { condition.threshold = finite()?; },
        _ => {}
    }
    Ok(())
}

fn in_range(value: f32, max: f32, error: &'static str) -> Result<f32, &'static str> {
    (0.0..=max).contains(&value).then_some(value + 0.0).ok_or(error)
}
