//! Pointer and keyboard commands for 2D Animator transition controls.
use crate::{animator_blend_preview as preview, inspector_anim2d as doc, state::{EditorState, FocusPanel, FocusedInput}, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorParamValue, AnimatorTransition, ConditionOp, ParamCondition, anim2d::BlendCurve2D};
use me_app::App;

fn selected(state: &EditorState, app: &App) -> Option<usize> {
    let index = preview::selected_transition(state)?;
    doc::controller(state, app)?.transitions.get(index)?;
    Some(index)
}

fn edit(state: &mut EditorState, app: &mut App, edit: impl FnOnce(&AnimatorController, &mut AnimatorTransition)) {
    let Some(index) = preview::selected_transition(state) else { return };
    doc::edit_controller(state, app, |_, ctrl| {
        if let Some(mut transition) = ctrl.transitions.get(index).cloned() {
            edit(ctrl, &mut transition);
            ctrl.transitions[index] = transition;
        }
    });
}

fn get_value(tr: &AnimatorTransition, id: &str) -> Option<f32> {
    match id {
        "Input_AnimTransExitTime" => Some(tr.exit_time),
        "Input_AnimTransBlendDur" => Some(tr.blend_2d.sanitized().duration_sec),
        "Input_AnimTransSwitchWeight" => Some(tr.blend_2d.sanitized().discrete_switch_weight),
        "Input_AnimTransCondVal" => tr.condition.as_ref().map(|c| c.threshold),
        _ => None,
    }
}

fn set_value(tr: &mut AnimatorTransition, id: &str, value: f32) {
    match id {
        "Input_AnimTransExitTime" => tr.exit_time = value,
        "Input_AnimTransBlendDur" => tr.blend_2d.duration_sec = value,
        "Input_AnimTransSwitchWeight" => tr.blend_2d.discrete_switch_weight = value,
        "Input_AnimTransCondVal" => if let Some(c) = tr.condition.as_mut() { c.threshold = value; },
        _ => {}
    }
}

pub(crate) fn slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if state.animator2d.active.is_none() { return false; }
    if id == "Slider_AnimBlendPreviewStep" {
        if !state.is_playing { preview::seek_fraction(state, app, t); }
        return true;
    }
    let (field, value) = match id {
        "Slider_AnimTransBlendDur" => ("Input_AnimTransBlendDur", if state.canvas_nav.alt { t * 5.0 } else { (t * 100.0).round() * 0.05 }),
        "Slider_AnimTransExitTime" => ("Input_AnimTransExitTime", t),
        "Slider_AnimTransSwitchWeight" => ("Input_AnimTransSwitchWeight", t),
        _ => return false,
    };
    edit(state, app, |_, tr| set_value(tr, field, value));
    true
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    let bounds = match id {
        "Input_AnimTransBlendDur" | "Input_AnimTransExitTime" => Some((0.0, 10.0)),
        "Input_AnimTransSwitchWeight" => Some((0.0, 1.0)),
        "Input_AnimTransCondVal" => None,
        _ => return false,
    };
    let feedback = std::time::Instant::now() + std::time::Duration::from_millis(200);
    let Some(value) = state.numeric_draft.trim().parse::<f32>().ok().filter(|v| v.is_finite()) else {
        state.tools.anim_field_feedback = Some((id.into(), true, feedback));
        return true;
    };
    let adjusted = bounds.map_or(value, |(min, max)| value.clamp(min, max));
    state.tools.anim_field_feedback = (adjusted != value).then(|| (id.into(), false, feedback));
    edit(state, app, |ctrl, tr| {
        let is_int = id == "Input_AnimTransCondVal" && tr.condition.as_ref().is_some_and(|c| {
            ctrl.parameters.iter().any(|p| p.name == c.param && matches!(p.value, AnimatorParamValue::Int(_)))
        });
        set_value(tr, id, if adjusted == 0.0 { 0.0 } else if is_int { adjusted.round() } else { adjusted });
    });
    true
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.animator2d.active.is_none() { return false; }
    if preview::command(id, state, app) { return true; }
    let known = id.starts_with("Input_AnimTrans") || id.starts_with("AnimCondPick_") || id.starts_with("Btn_AnimTrans")
        || matches!(id, "Seg_AnimTransBlendCurve" | "Chk_AnimTransInterruptible" | "AnimDelTransBtn" | "AnimTransExitToggle");
    if !known { return false; }
    state.focus_panel = FocusPanel::Animator;
    let Some(index) = selected(state, app).filter(|_| !state.is_playing) else { return true };
    if id.starts_with("Input_AnimTrans") {
        let value = doc::controller(state, app).and_then(|ctrl| get_value(&ctrl.transitions[index], id));
        if let Some(value) = value {
            state.focused_input = FocusedInput::InspectorCanvas;
            state.numeric_field = Some(id.into());
            state.numeric_draft = value.to_string();
            state.canvas_replace_draft = true;
        }
        return true;
    }
    match id {
        "AnimDelTransBtn" => {
            doc::edit_controller(state, app, |state, ctrl| {
                ctrl.transitions.remove(index);
                state.tools.anim_selected = AnimatorSelection::None;
            });
            preview::exit(state);
        }
        "Btn_AnimTransCondParam" => state.tools.anim_condition_picker = !state.tools.anim_condition_picker,
        "Btn_AnimTransCondClear" | "AnimCondPick_None" => {
            state.tools.anim_condition_picker = false;
            edit(state, app, |_, tr| tr.condition = None);
        }
        "Btn_AnimTransCondOp" => edit(state, app, |ctrl, tr| {
            let Some(condition) = tr.condition.as_mut() else { return };
            let Some(parameter) = ctrl.parameters.iter().find(|p| p.name == condition.param) else { return };
            condition.op = match parameter.value {
                AnimatorParamValue::Bool(_) => if condition.op == ConditionOp::IfTrue { ConditionOp::IfFalse } else { ConditionOp::IfTrue },
                AnimatorParamValue::Trigger(_) => ConditionOp::IfTrue,
                _ => match condition.op { ConditionOp::Greater => ConditionOp::Less, ConditionOp::Less => ConditionOp::Equals, _ => ConditionOp::Greater },
            };
        }),
        "Btn_AnimTransQuickCut" => edit(state, app, |_, tr| tr.blend_2d.duration_sec = if tr.blend_2d.sanitized().duration_sec == 0.0 { 0.25 } else { 0.0 }),
        "Seg_AnimTransBlendCurve" => edit(state, app, |_, tr| tr.blend_2d.curve = if tr.blend_2d.curve == BlendCurve2D::Linear { BlendCurve2D::SmoothStep } else { BlendCurve2D::Linear }),
        "Chk_AnimTransInterruptible" => edit(state, app, |_, tr| tr.blend_2d.interruptible = !tr.blend_2d.interruptible),
        "AnimTransExitToggle" => edit(state, app, |_, tr| tr.has_exit_time = !tr.has_exit_time),
        _ => {
            if let Some(value) = id.strip_prefix("Btn_AnimTransSwPreset_").and_then(|s| s.parse::<u32>().ok()).filter(|v| [0, 50, 100].contains(v)) {
                edit(state, app, |_, tr| tr.blend_2d.discrete_switch_weight = value as f32 / 100.0);
            } else if let Some(index) = id.strip_prefix("AnimCondPick_").and_then(|s| s.parse::<usize>().ok()) {
                state.tools.anim_condition_picker = false;
                edit(state, app, |ctrl, tr| {
                    if let Some(param) = ctrl.parameters.get(index) {
                        let op = match param.value {
                            AnimatorParamValue::Bool(_) | AnimatorParamValue::Trigger(_) => ConditionOp::IfTrue,
                            _ => ConditionOp::Greater,
                        };
                        if tr.condition.as_ref().is_none_or(|condition| condition.param != param.name) {
                            tr.condition = Some(ParamCondition { param: param.name.clone(), op, threshold: 0.0 });
                        }
                    }
                });
            }
        }
    }
    true
}
