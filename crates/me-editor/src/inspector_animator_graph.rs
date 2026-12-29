//! Authoring for the Animator component on the inspected entity. The 2D document owns its own history.
use crate::{insp_widgets as ui, inspector_actions::fields, inspector_anim2d::{self as doc, blend}, kit, menu_engine::{MenuEntry, item_ex}, state::EditorState, theme_ext::pk, timeline_2d_actions as tl, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorParam, AnimatorParamValue as Param, AnimatorTransition, ConditionOp as Op, ParamCondition};
use me_app::App;
use me_ui::{FontKind, UiNodeId, UiTree};

#[path = "inspector_animator_names.rs"]
mod names;
pub(crate) use names::{parameter_referenced, parameter_row, state_fields};

const PARAM: &str = "AnimGraphParameter";
const OP: &str = "AnimGraphOperation";
const BLEND: &str = "Input_AnimGraphBlend";
const THRESHOLD: &str = "Input_AnimGraphThreshold";
const EXIT: &str = "Input_AnimGraphExit";
const TOGGLE: &str = "AnimTransExitToggle";

pub(crate) fn input(id: &str) -> bool { id.starts_with("Input_AnimGraph") }
pub(crate) fn is_picker(id: &str) -> bool { matches!(id, PARAM | OP) }
pub(crate) fn tab_stop(id: &str) -> bool { input(id) || is_picker(id) || matches!(id, TOGGLE | "AnimDelTransitionBtn" | "Pick_AnimStateMotion3D") || names::tab_stop(id) || crate::animator_skin3d_ext::authoring::tab_stop(id) }

pub(crate) fn leave(state: &mut EditorState) {
    if state.animator2d.active.is_none() {
        state.tools.anim_pending_src = None;
        blend::reset(state);
    }
}

fn editable(state: &EditorState) -> bool {
    !state.is_playing && state.animator2d.active.is_none() && !state.animator2d.layer.override_selected
        && state.inspected_entity().is_some_and(|e| !state.locked_entities.contains(&e.to_bits()))
}

fn operation(op: Op) -> &'static str {
    match op { Op::Greater => "Greater", Op::Less => "Less", Op::Equals => "Equals", Op::IfTrue => "True", Op::IfFalse => "False" }
}

fn row(tree: &mut UiTree, side: UiNodeId, id: &str, label: &str) -> UiNodeId {
    let row = kit::row(tree, format!("{id}::row"), 22.0, 4.0, [0.0; 2]);
    let caption = kit::text(tree, format!("{id}::label"), label, 11.0, pk::TEXT, FontKind::Sans, Some(70.0));
    tree.add_child(row, caption);
    tree.add_child(side, row);
    row
}

fn field_row(tree: &mut UiTree, state: &EditorState, side: UiNodeId, id: &str, label: &str, value: &str, width: f32) {
    let row = row(tree, side, id, label);
    doc::field(tree, state, row, id, (width - 74.0).max(48.0), value);
    doc::field_error(tree, state, side, id, width);
}

fn dropdown(tree: &mut UiTree, state: &EditorState, side: UiNodeId, id: &str, label: &str, value: &str, width: f32) {
    let row = row(tree, side, id, label);
    let button = kit::text_btn(tree, state, id, None, &doc::short(value, ((width - 100.0) / 7.0).max(5.0) as usize), true, 20.0, true, false, pk::HI);
    tree.get_mut(button).unwrap().accessible_label = Some(format!("{label} {value}"));
    let mut style = tree.get(button).unwrap().style;
    style.width = Some((width - 74.0).max(46.0));
    style.clip_children = true;
    tree.set_style(button, style);
    tree.add_child(row, button);
}

pub(crate) fn transition(tree: &mut UiTree, state: &EditorState, side: UiNodeId, ctrl: &AnimatorController, tr: &AnimatorTransition, width: f32) {
    let row = row(tree, side, BLEND, "Blend (s)");
    ui::slider_bar(tree, row, "Slider_AnimTransDur", tr.duration, 0.0, 1.0);
    doc::field(tree, state, row, BLEND, 62.0, &tr.duration.to_string());
    doc::field_error(tree, state, side, BLEND, width);
    dropdown(tree, state, side, PARAM, "Condition", tr.condition.as_ref().map_or("None", |c| &c.param), width);
    if let Some(rule) = &tr.condition {
        dropdown(tree, state, side, OP, "Operation", operation(rule.op), width);
        if !matches!(rule.op, Op::IfTrue | Op::IfFalse) {
            field_row(tree, state, side, THRESHOLD, "Threshold", &format_threshold(rule.threshold, parameter(ctrl, tr)), width);
        }
    }
}

pub(crate) fn exit_time(tree: &mut UiTree, state: &EditorState, side: UiNodeId, tr: &AnimatorTransition, width: f32) {
    doc::field_error(tree, state, side, TOGGLE, width);
    if tr.has_exit_time { field_row(tree, state, side, EXIT, "Exit Time", &tr.exit_time.to_string(), width); }
}

fn edge<'a>(state: &EditorState, ctrl: &'a AnimatorController) -> Option<&'a AnimatorTransition> {
    let AnimatorSelection::Transition(i) = state.tools.anim_selected else { return None };
    ctrl.transitions.get(i)
}

fn parameter<'a>(ctrl: &'a AnimatorController, tr: &AnimatorTransition) -> Option<&'a Param> {
    condition_parameter(&ctrl.parameters, tr.condition.as_ref()?)
}

pub(crate) fn condition_parameter<'a>(parameters: &'a [AnimatorParam], condition: &ParamCondition) -> Option<&'a Param> {
    parameters.iter().find(|p| p.name == condition.param).map(|p| &p.value)
}

pub(crate) fn picker(state: &EditorState, app: &App, anchor: &str, count: usize) -> Option<Vec<MenuEntry>> {
    if !editable(state) || state.anim2d.picker_owner != state.inspected_entity() { return None; }
    let ctrl = doc::controller(state, app)?;
    let tr = edge(state, ctrl)?;
    let entries = if anchor == PARAM {
        let mut entries = vec![item_ex("AnimGraphClear", None, "None", "Exit Time", true, tr.condition.is_none())];
        entries.extend(ctrl.parameters.iter().enumerate().map(|(i, p)| item_ex(format!("AnimGraphBind_{i}"), None, &p.name, p.value.kind_badge(), true, tr.condition.as_ref().is_some_and(|c| c.param == p.name))));
        entries
    } else {
        let current = tr.condition.as_ref()?.op;
        doc::operations(parameter(ctrl, tr)?).iter().enumerate()
            .map(|(i, &op)| item_ex(format!("AnimGraphOp_{i}"), None, operation(op), op.symbol(), true, op == current)).collect()
    };
    Some(tl::paginate_by(state, entries, count))
}

fn field_value(state: &EditorState, ctrl: &AnimatorController, id: &str) -> Option<String> {
    if let Some(value) = names::field_value(state, ctrl, id) { return Some(value); }
    let tr = edge(state, ctrl)?;
    let value = match id {
        BLEND => tr.duration,
        EXIT if tr.has_exit_time => tr.exit_time,
        THRESHOLD => {
            let param = parameter(ctrl, tr).filter(|param| matches!(param, Param::Float(_) | Param::Int(_)))?;
            return Some(format_threshold(tr.condition.as_ref()?.threshold, Some(param)));
        }
        _ => return None,
    };
    Some(value.to_string())
}

pub(crate) fn command(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    if !input(id) && !id.starts_with("AnimGraph") && !(id == TOGGLE && state.animator2d.active.is_none()) { return false; }
    if !editable(state) { return true; }
    let Some(ctrl) = doc::controller(state, app) else { return true };
    if let Some(index) = super::index(id, "AnimGraphRemove_") {
        names::remove(state, app, index, id);
        return true;
    }
    if id == "AnimGraphAny" {
        if ctrl.sub_state_machine_2d.is_none() {
            blend::reset(state);
            state.focus_panel = crate::state::FocusPanel::Animator;
            state.tools.anim_pending_src = Some("Any State".into());
        }
        return true;
    }
    if input(id) {
        if let Some(value) = field_value(state, ctrl, id) {
            blend::set_focus(state, id);
            tl::focus_field(state, id, value);
        }
        return true;
    }
    let Some(tr) = edge(state, ctrl) else { return true };
    if is_picker(id) {
        if id == PARAM || parameter(ctrl, tr).is_some() {
            blend::set_focus(state, id);
            blend::open_picker(state, id);
        }
        return true;
    }
    let mut next = tr.clone();
    let focus = if id == TOGGLE {
        if next.has_exit_time && next.condition.is_none() {
            blend::error(state, TOGGLE, "Select a condition first.");
            return true;
        }
        next.has_exit_time = !next.has_exit_time;
        TOGGLE
    } else if id == "AnimGraphClear" {
        next.condition = None;
        next.has_exit_time = true;
        PARAM
    } else if let Some(p) = super::index(id, "AnimGraphBind_").and_then(|i| ctrl.parameters.get(i)) {
        if next.condition.as_ref().is_none_or(|c| c.param != p.name) {
            next.condition = Some(ParamCondition { param: p.name.clone(), op: doc::operations(&p.value)[0], threshold: 0.0 });
        }
        PARAM
    } else if let Some(i) = super::index(id, "AnimGraphOp_") {
        let Some(&op) = parameter(ctrl, tr).and_then(|v| doc::operations(v).get(i)) else { return true };
        if let Some(rule) = &mut next.condition { rule.op = op; }
        OP
    } else { return true };
    if focus != TOGGLE && (state.animator2d.blend.focus() != Some(focus) || state.canvas_picker.as_deref() != Some(focus) || state.anim2d.picker_owner != state.inspected_entity()) { return true; }
    state.close_menus();
    state.canvas_picker = None;
    state.animator2d.blend.clear_error(TOGGLE);
    blend::set_focus(state, focus);
    apply(state, app, next);
    true
}

fn apply(state: &mut EditorState, app: &mut App, next: AnimatorTransition) {
    let AnimatorSelection::Transition(i) = state.tools.anim_selected else { return };
    fields::animator(state, app, |_, ctrl| if let Some(tr) = ctrl.transitions.get_mut(i) { *tr = next; });
}

pub(crate) fn parse_threshold(text: &str, parameter: Option<&Param>) -> Result<f32, &'static str> {
    if matches!(parameter, Some(Param::Int(_))) {
        let value = text.trim().parse::<i32>().map_err(|_| "Enter a 32-bit integer.")?;
        if f64::from(value as f32) != f64::from(value) { return Err("This threshold cannot be stored exactly."); }
        return Ok(value as f32);
    }
    crate::inspector_actions::finite_number(text).ok_or("Enter a finite number.")
}

pub(crate) fn format_threshold(value: f32, parameter: Option<&Param>) -> String {
    let integer = value as i32;
    if matches!(parameter, Some(Param::Int(_))) && f64::from(integer) == f64::from(value) { integer.to_string() } else { value.to_string() }
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if !input(field) { return false; }
    state.ime_preedit.clear();
    if !editable(state) || state.animator2d.blend.focus() != Some(field) { return true; }
    if names::commit(state, app, field) { return true; }
    let Some(ctrl) = doc::controller(state, app) else { return true };
    if field_value(state, ctrl, field).is_none() { return true; }
    let Some(tr) = edge(state, ctrl) else { return true };
    let param = if field == THRESHOLD { parameter(ctrl, tr) } else { None };
    let value = parse_threshold(&state.numeric_draft, param).and_then(|value| {
        if field != THRESHOLD && value < 0.0 { Err("Use zero or a positive value.") } else { Ok(value) }
    });
    match value {
        Ok(value) => {
            let mut next = tr.clone();
            match field {
                EXIT => next.exit_time = value,
                BLEND => next.duration = value,
                THRESHOLD => if let Some(c) = &mut next.condition { c.threshold = value; },
                _ => return true,
            }
            state.animator2d.blend.clear_error(field);
            apply(state, app, next);
        }
        Err(message) => {
            tl::focus_field(state, field, state.numeric_draft.clone());
            blend::error(state, field, message);
        }
    }
    true
}
