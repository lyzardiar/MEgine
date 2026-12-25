//! The component belongs to the inspected entity. The Animator tab can also edit a separate 2D asset.
use crate::{insp_widgets as ui, inspector_actions::fields, kit, state::{EditorState, FocusPanel}, theme_ext::pk, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorParam, AnimatorParamValue as Param};
use me_app::App;
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};

#[path = "inspector_animator_graph.rs"]
pub(crate) mod graph;

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, content: UiNodeId, ctrl: &AnimatorController) {
    let sec = ui::section_body(tree, "InspAnimBody");
    tree.add_child(content, sec);
    let row = ui::property_rows(tree, sec, "AnimCtrlRow", "Controller", 164.0, 4.0).1;
    let field = super::animation_picker(tree, state, "AnimatorPickBtn", &ctrl.controller_name, crate::state::CompKind::Animator);
    tree.add_child(row, field);
    let open = kit::text_btn(tree, state, "CtrlOpenGraph", None, "Open", false, 22.0, true, false, pk::PINK);
    tree.add_child(row, open);
    for (id, label, value, color) in [
        ("AnimDefaultRow", "Default", ctrl.default_state.clone(), pk::HI),
        ("AnimStateRow", "Current", format!("{}  {:.0}%", ctrl.current_state, ctrl.normalized_time * 100.0), pk::OK),
    ] {
        let row = ui::prop_row(tree, sec, id, label);
        let value = kit::text_grow(tree, format!("{id}::v"), &value, 12.0, color, FontKind::Sans);
        tree.add_child(row, value);
    }
    if ctrl.parameters.is_empty() { return; }
    let header = kit::text(tree, "CtrlParams", "Parameters", 11.5, pk::MUTED, FontKind::SansSemibold, None);
    tree.add_child(sec, header);
    for (i, p) in ctrl.parameters.iter().enumerate() {
        match p.value {
            Param::Float(value) => ui::inspector_slider_range(tree, state, sec, &format!("Slider_CtrlFloat_{i}"), &p.name, value, (0.0, 2.0)),
            Param::Bool(value) => ui::checkbox_row(tree, sec, &format!("CtrlBool_{i}"), &p.name, value),
            Param::Trigger(armed) => {
                let row = ui::property_rows(tree, sec, &format!("CtrlTrigRow_{i}"), &p.name, 96.0, 4.0).1;
                let fire = kit::text_btn(tree, state, &format!("CtrlTrig_{i}"), Some(ic::CIRCLE), if armed { "Reset" } else { "Trigger" }, false, 21.0, true, armed, if armed { pk::WARN } else { pk::TEXT });
                tree.add_child(row, fire);
            }
            Param::Int(value) => {
                let row = ui::property_rows(tree, sec, &format!("CtrlIntRow_{i}"), &p.name, 96.0, 4.0).1;
                if ui::integer_box(tree, state, row, &format!("Scrub_CtrlInt_{i}_Val"), value) {
                    ui::property_message(tree, sec, &format!("CtrlIntError_{i}"), "Enter a 32-bit integer.", pk::ERR);
                }
            }
        }
    }
}

fn matching(ctrl: &AnimatorController, name: &str, value: &Param) -> Option<usize> {
    let mut matches = ctrl.parameters.iter().enumerate().filter(|(_, p)| p.name == name);
    let (i, param) = matches.next()?;
    (matches.next().is_none() && std::mem::discriminant(value) == std::mem::discriminant(&param.value)).then_some(i)
}

// The active controller defines display order only. A duplicate name is ambiguous, even with different types.
pub(crate) fn shared<'a>(state: &EditorState, app: &'a App, i: usize) -> Option<(&'a AnimatorParam, bool)> {
    let owner = state.active_inspected_entity()?;
    let param = app.world.get::<AnimatorController>(owner)?.parameters.get(i)?;
    let mut mixed = false;
    if state.inspected_entities().len() > 1 {
        for &e in state.inspected_entities() {
            let ctrl = app.world.get::<AnimatorController>(e)?;
            let j = matching(ctrl, &param.name, &param.value)?;
            mixed |= ctrl.parameters[j].value != param.value;
        }
    }
    Some((param, mixed))
}

pub(crate) enum Number { Float(usize), Int(usize) }

fn index(id: &str, prefix: &str) -> Option<usize> { id.strip_prefix(prefix)?.parse().ok() }

pub(crate) fn number(field: &str) -> Option<Number> {
    let id = field.strip_suffix("_Val")?;
    index(id, "Slider_CtrlFloat_").map(Number::Float).or_else(|| index(id, "CtrlInt_").map(Number::Int))
}

impl Number {
    pub(crate) fn read(self, state: &EditorState, app: &App) -> Option<String> {
        if state.inspected_entities().iter().any(|e| state.locked_entities.contains(&e.to_bits())) { return None; }
        let i = match self { Self::Float(i) | Self::Int(i) => i };
        let (param, mixed) = shared(state, app, i)?;
        let text = match (self, &param.value) {
            (Self::Float(_), Param::Float(v)) => v.to_string(),
            (Self::Int(_), Param::Int(v)) => v.to_string(),
            _ => return None,
        };
        Some(if mixed { crate::inspector_actions::transforms::MIXED.into() } else { text })
    }

    pub(crate) fn commit(self, state: &mut EditorState, app: &mut App) {
        let text = state.numeric_draft.trim();
        match self {
            Self::Float(i) => if let Some(v) = crate::inspector_actions::finite_number(text) { set(state, app, i, Param::Float(v)); },
            Self::Int(i) => if let Ok(v) = text.parse() { set(state, app, i, Param::Int(v)); },
        }
    }
}

pub(crate) fn slider(state: &mut EditorState, app: &mut App, id: &str, t: f32) -> bool {
    let Some(i) = index(id, "Slider_CtrlFloat_") else { return false };
    if t.is_finite() { set(state, app, i, Param::Float(t.clamp(0.0, 1.0) * 2.0)); }
    true
}

pub(crate) fn change_param(ctrl: &mut AnimatorController, i: usize, value: Param, preview: bool) {
    let Some(param) = ctrl.parameters.get_mut(i) else { return };
    if param.value == value || std::mem::discriminant(&param.value) != std::mem::discriminant(&value) { return; }
    param.value = value;
    if preview { ctrl.evaluate_transitions(); }
}

fn set(state: &mut EditorState, app: &mut App, i: usize, value: Param) {
    if state.inspected_entities().len() <= 1 {
        fields::animator(state, app, |state, ctrl| change_param(ctrl, i, value, !state.is_playing));
        return;
    }
    let Some((param, _)) = shared(state, app, i) else { return; };
    let name = param.name.clone();
    let preview = !state.is_playing;
    fields::edit_selection(state, app, crate::state::CompKind::Animator, |v| {
        if let crate::inspector_actions::multi_components::Value::Animator(ctrl) = v && let Some(j) = matching(ctrl, &name, &value) {
            change_param(ctrl, j, value.clone(), preview);
        }
    });
}

pub(crate) fn command(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    if graph::command(state, app, id) { return true; }
    if id == "CtrlOpenGraph" {
        crate::inspector_anim2d::blend::reset(state);
        state.animator2d.entity_graph = state.inspected_entity();
        crate::inspector_anim2d::sync_controller(state, app);
        state.tools.anim_pending_src = None;
        state.tools.anim_selected = crate::inspector_anim2d::controller(state, app)
            .and_then(|ctrl| ctrl.states.iter().position(|st| st.name == ctrl.current_state))
            .map_or(AnimatorSelection::None, AnimatorSelection::State);
        state.focus_panel = FocusPanel::Animator;
        state.open_dock_panel("animator", "Animator", &["scene_view", "timeline"]);
        return true;
    }
    let Some(i) = index(id, "CtrlBool_").or_else(|| index(id, "CtrlTrig_")) else { return false };
    let Some((param, mixed)) = shared(state, app, i) else { return true; };
    let next = match param.value {
        Param::Bool(b) if id.starts_with("CtrlBool_") => Param::Bool(mixed || !b),
        Param::Trigger(b) if id.starts_with("CtrlTrig_") => Param::Trigger(mixed || !b),
        _ => return true,
    };
    set(state, app, i, next);
    true
}

pub(crate) fn retain_transitions(ctrl: &mut AnimatorController, mut keep: impl FnMut(usize, &me_anim::AnimatorTransition) -> bool) {
    let active = ctrl.active_transition.take();
    let (mut old, mut new) = (0, 0);
    ctrl.transitions.retain(|t| {
        let retained = keep(old, t);
        if retained {
            if let Some((i, weight)) = active && old == i { ctrl.active_transition = Some((new, weight)); }
            new += 1;
        }
        old += 1;
        retained
    });
}

pub(crate) fn reset_playhead(ctrl: &mut AnimatorController) {
    ctrl.current_state.clone_from(&ctrl.default_state);
    ctrl.state_time = 0.0;
    ctrl.precise_state_time = 0.0;
    ctrl.normalized_time = 0.0;
    ctrl.active_transition = None;
    ctrl.reset_motion();
}
