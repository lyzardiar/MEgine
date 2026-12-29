//! Per-state glTF blend trees and typed animation events.

use crate::{inspector_anim2d::{self as doc, blend}, menu_engine::{MenuEntry, item_ex}, skinning_3d, state::{EditorState, OpenMenu}, timeline_2d_actions as tl, tool_state::AnimatorSelection};
use me_anim::{ANIMATION_TICKS_3D, AnimationEvent3D, AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorStateNode, BlendTree3D, anim2d::{AnimationEventParam2D as Param, MAX_CLIP_EVENTS_2D}, controller::{BlendTree1D, BlendTree2DDirectional, BlendTreeChild1D, BlendTreeDirection2D}};
use me_app::App;
use me_ecs::Entity;
use me_render::{SkinMeshKey, SkinnedMesh3D};

mod view;
pub(crate) use view::build;
const FALLBACK: &str = "Pick_AnimStateMotion3D";
const MODE: &str = "Pick_Anim3dMode";
const PARAM_X: &str = "Pick_Anim3dParamX";
const PARAM_Y: &str = "Pick_Anim3dParamY";
pub(crate) const PARAM_TYPE: &str = "Pick_Anim3dParamType_";
const CHILD_CLIP: &str = "Pick_Anim3dClip_";
const CENTER: &str = "Pick_Anim3dCenter";
const ADD: &str = "Btn_Anim3dAdd";
const REMOVE: &str = "Btn_Anim3dRemove_";
const CLEAR_CENTER: &str = "Btn_Anim3dClearCenter";
const ADD_EVENT: &str = "Btn_Anim3dAddEvent";
const REMOVE_EVENT: &str = "Btn_Anim3dRemoveEvent";
const EVENT: &str = "Pick_Anim3dEvent";
const EVENT_TYPE: &str = "Pick_Anim3dEventType";
const PERIOD: &str = "Input_Anim3dPeriod";
const THRESHOLD: &str = "Input_Anim3dThreshold_";
const DIRECTION: &str = "Input_Anim3dDirection_";
const EVENT_TICK: &str = "Input_Anim3dEventTick";
const EVENT_FUNCTION: &str = "Input_Anim3dEventFunction";
const EVENT_VALUE: &str = "Input_Anim3dEventValue";
const OPTION: &str = "SkinAnimatorOption_";

#[derive(Default)]
pub(crate) struct UiState {
    field: Option<(String, Target)>,
    picker: Option<Picker>,
    event: Option<(Entity, String, usize)>,
}

struct Target {
    owner: Entity,
    index: usize,
    model: SkinMeshKey,
    node: AnimatorStateNode,
}

struct Picker {
    anchor: String,
    target: Target,
    options: Vec<(String, Edit, bool)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode { Single, Linear, Directional }

impl Mode {
    fn of(node: &AnimatorStateNode) -> Self {
        match node.blend_tree_3d.as_deref() {
            Some(BlendTree3D::Linear(_)) => Self::Linear,
            Some(BlendTree3D::Directional(_)) => Self::Directional,
            None => Self::Single,
        }
    }

    fn label(self) -> &'static str {
        match self { Self::Single => "Single Clip", Self::Linear => "1D Blend Tree", Self::Directional => "2D Directional Blend Tree" }
    }
}

#[derive(Clone, Copy)]
enum ClipRow { Fallback, Child(usize), Center }

enum Edit {
    Mode(Mode),
    Parameter { y: bool, name: String },
    ParameterType(usize, AnimatorParam, AnimatorParamValue),
    Clip(ClipRow, String),
    AddChild,
    RemoveChild(usize),
    ClearCenter,
    Period(f32),
    Threshold(usize, f32),
    Direction(usize, f32, f32),
    AddEvent,
    RemoveEvent(usize),
    SelectEvent(usize),
    EventType(usize, Param),
    EventTick(usize, u32),
    EventFunction(usize, String),
    EventValue(usize, Param),
}

pub(crate) fn input(id: &str) -> bool { id.starts_with("Input_Anim3d") }
pub(crate) fn tab_stop(id: &str) -> bool { input(id) || id.starts_with("Pick_Anim3d") || id.starts_with("Btn_Anim3d") }
pub(crate) fn is_anchor(id: &str) -> bool { id == FALLBACK || id.starts_with("Pick_Anim3d") }
pub(crate) fn picker_row(id: &str) -> bool { id.starts_with(OPTION) }

pub(crate) fn close_picker(state: &mut EditorState) {
    if state.skin_ui.animator.picker.take().is_some() { state.skin_ui.picker = None; }
}

pub(crate) fn reset(state: &mut EditorState) {
    state.skin_ui.animator.field = None;
    state.skin_ui.animator.event = None;
    if state.skin_ui.animator.picker.is_some() { state.close_menus(); }
}

fn selected<'a>(state: &EditorState, app: &'a App) -> Option<(Entity, usize, &'a AnimatorController, &'a SkinnedMesh3D)> {
    if state.animator2d.active.is_some() || state.inspected_entities().len() != 1 || state.animator2d.layer.override_selected { return None; }
    let owner = state.inspected_entity()?;
    if !crate::inspector_actions::components::edit_lock(state, owner).is_empty() { return None; }
    let AnimatorSelection::State(index) = state.tools.anim_selected else { return None };
    let controller = app.world.get::<AnimatorController>(owner)?;
    let skin = app.world.get::<SkinnedMesh3D>(owner)?;
    controller.states.get(index)?;
    Some((owner, index, controller, skin))
}

impl Target {
    fn new(owner: Entity, index: usize, node: &AnimatorStateNode, skin: &SkinnedMesh3D) -> Self {
        Self { owner, index, model: SkinMeshKey::new(skin.model_guid, &skin.model_path, skin.skin_index), node: node.clone() }
    }

    fn controller<'a>(&self, state: &EditorState, app: &'a App) -> Option<&'a AnimatorController> {
        let (owner, index, controller, skin) = selected(state, app)?;
        (self.owner == owner && self.index == index && self.node == controller.states[index] && self.model == SkinMeshKey::new(skin.model_guid, &skin.model_path, skin.skin_index)).then_some(controller)
    }
}

fn event_index(state: &EditorState, owner: Entity, node: &AnimatorStateNode) -> Option<usize> {
    let last = node.events_3d.len().checked_sub(1)?;
    Some(state.skin_ui.animator.event.as_ref().filter(|(entity, name, _)| *entity == owner && *name == node.name).map_or(0, |(_, _, row)| (*row).min(last)))
}

fn set_event(state: &mut EditorState, target: &Target, row: usize) {
    state.skin_ui.animator.event = Some((target.owner, target.node.name.clone(), row));
}

fn child_clip(node: &AnimatorStateNode, row: ClipRow) -> Option<&str> {
    match (row, node.blend_tree_3d.as_deref()) {
        (ClipRow::Fallback, _) => Some(&node.motion),
        (ClipRow::Child(i), Some(BlendTree3D::Linear(tree))) => Some(&tree.children.get(i)?.clip),
        (ClipRow::Child(i), Some(BlendTree3D::Directional(tree))) => Some(&tree.directions.get(i)?.clip),
        (ClipRow::Center, Some(BlendTree3D::Directional(tree))) => Some(tree.center.as_deref().unwrap_or("")),
        _ => None,
    }
}

fn float_names(controller: &AnimatorController) -> impl Iterator<Item = &str> {
    controller.parameters.iter().map(|parameter| parameter.name.as_str()).filter(|name| blend::valid_float(&controller.parameters, name))
}

fn options(state: &EditorState, app: &App, owner: Entity, controller: &AnimatorController, node: &AnimatorStateNode, anchor: &str) -> Vec<(String, Edit, bool)> {
    if anchor == MODE {
        return [Mode::Single, Mode::Linear, Mode::Directional].into_iter().map(|mode| (mode.label().into(), Edit::Mode(mode), mode == Mode::of(node))).collect();
    }
    if let Some(row) = anchor.strip_prefix(PARAM_TYPE).and_then(|row| row.parse::<usize>().ok()) {
        let Some(parameter) = controller.parameters.get(row) else { return vec![] };
        return [AnimatorParamValue::Float(0.0), AnimatorParamValue::Int(0), AnimatorParamValue::Bool(false), AnimatorParamValue::Trigger(false)]
            .into_iter().map(|value| {
                let kind = value.kind_badge();
                (kind.into(), Edit::ParameterType(row, parameter.clone(), value), kind == parameter.value.kind_badge())
            }).collect();
    }
    if matches!(anchor, PARAM_X | PARAM_Y) {
        let y = anchor == PARAM_Y;
        let (current, other) = match node.blend_tree_3d.as_deref() {
            Some(BlendTree3D::Linear(tree)) if !y => (tree.parameter.as_str(), ""),
            Some(BlendTree3D::Directional(tree)) if y => (tree.parameter_y.as_str(), tree.parameter_x.as_str()),
            Some(BlendTree3D::Directional(tree)) => (tree.parameter_x.as_str(), tree.parameter_y.as_str()),
            _ => return vec![],
        };
        return float_names(controller).filter(|name| *name != other).map(|name| (name.into(), Edit::Parameter { y, name: name.into() }, name == current)).collect();
    }
    if anchor == EVENT {
        let row = event_index(state, owner, node);
        return node.events_3d.iter().enumerate().map(|(i, marker)| (format!("{} · {}", marker.tick, marker.function), Edit::SelectEvent(i), Some(i) == row)).collect();
    }
    if anchor == EVENT_TYPE {
        let Some(row) = event_index(state, owner, node) else { return vec![] };
        let current = tl::events::param_kind(&node.events_3d[row].param);
        return [Param::None, Param::Int(0), Param::Float(0.0), Param::Bool(false), Param::String(String::new())].into_iter().map(|value| {
            let kind = tl::events::param_kind(&value);
            (kind.into(), Edit::EventType(row, value), kind == current)
        }).collect();
    }
    let row = match anchor {
        FALLBACK => ClipRow::Fallback,
        CENTER => ClipRow::Center,
        _ => match anchor.strip_prefix(CHILD_CLIP).and_then(|index| index.parse().ok()) { Some(i) => ClipRow::Child(i), None => return vec![] },
    };
    let Some(current) = child_clip(node, row) else { return vec![] };
    skinning_3d::clip_names(app, owner).into_iter().filter(|name| matches!(row, ClipRow::Fallback) || !name.trim().is_empty()).map(|clip| {
        let selected = clip == current;
        (crate::inspector_skinned_3d::label_for_clip(&clip).into(), Edit::Clip(row, clip), selected)
    }).collect()
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<MenuEntry>> {
    let picker = state.skin_ui.animator.picker.as_ref().filter(|picker| picker.anchor == anchor)?;
    picker.target.controller(state, app)?;
    let prefix = if anchor == FALLBACK { "SkinClip_" } else { OPTION };
    if picker.options.is_empty() { return Some(vec![item_ex("SkinAnimatorEmpty", None, "No eligible choices", "", false, false)]); }
    Some(picker.options.iter().enumerate().map(|(i, (label, _, checked))| item_ex(format!("{prefix}{i}"), None, &doc::short(label, 42), "", true, *checked)).collect())
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(index) = name.strip_prefix(OPTION).or_else(|| {
        state.skin_ui.picker.as_ref().filter(|(anchor, _, _)| anchor == FALLBACK).and_then(|_| name.strip_prefix("SkinClip_"))
    }).and_then(|index| index.parse::<usize>().ok()) {
        if state.open_menu != OpenMenu::Skin3dPicker { return true; }
        let Some(picker) = state.skin_ui.animator.picker.take() else { return true };
        let valid = state.skin_ui.picker.as_ref().is_some_and(|(anchor, entity, _)| *anchor == picker.anchor && *entity == picker.target.owner);
        state.skin_ui.picker = None;
        state.close_menus();
        if valid && let Some((_, edit, _)) = picker.options.into_iter().nth(index) {
            apply(state, app, picker.target, &picker.anchor, edit);
        }
        return true;
    }
    if !is_anchor(name) && !tab_stop(name) { return false; }
    let Some((owner, index, controller, skin)) = selected(state, app) else { return true };
    let node = &controller.states[index];
    blend::set_focus(state, name);
    if is_anchor(name) {
        let options = options(state, app, owner, controller, node, name);
        state.skin_ui.animator.picker = Some(Picker { anchor: name.into(), target: Target::new(owner, index, node, skin), options });
        skinning_3d::open_picker(state, owner, name);
    } else if input(name) {
        if let Some(value) = field_value(state, owner, node, name) {
            state.skin_ui.animator.field = Some((name.into(), Target::new(owner, index, node, skin)));
            tl::focus_field(state, name, value);
        }
    } else {
        let edit = match name {
            ADD => Some(Edit::AddChild),
            CLEAR_CENTER => Some(Edit::ClearCenter),
            ADD_EVENT => Some(Edit::AddEvent),
            REMOVE_EVENT => event_index(state, owner, node).map(Edit::RemoveEvent),
            _ => name.strip_prefix(REMOVE).and_then(|i| i.parse().ok()).map(Edit::RemoveChild),
        };
        if let Some(edit) = edit { apply(state, app, Target::new(owner, index, node, skin), name, edit); }
    }
    true
}

fn field_value(state: &EditorState, owner: Entity, node: &AnimatorStateNode, field: &str) -> Option<String> {
    if field == PERIOD && node.blend_tree_3d.is_some() { return Some(node.duration.to_string()); }
    if let Some(i) = field.strip_prefix(THRESHOLD).and_then(|row| row.parse::<usize>().ok())
        && let Some(BlendTree3D::Linear(tree)) = node.blend_tree_3d.as_deref() { return Some(tree.children.get(i)?.threshold.to_string()); }
    if let Some(i) = field.strip_prefix(DIRECTION).and_then(|row| row.parse::<usize>().ok())
        && let Some(BlendTree3D::Directional(tree)) = node.blend_tree_3d.as_deref() {
        let direction = tree.directions.get(i)?;
        return Some(format!("{}, {}", direction.x, direction.y));
    }
    let marker = node.events_3d.get(event_index(state, owner, node)?)?;
    Some(match field {
        EVENT_TICK => marker.tick.to_string(),
        EVENT_FUNCTION => marker.function.clone(),
        EVENT_VALUE if marker.param != Param::None => tl::events::param_text(&marker.param),
        _ => return None,
    })
}

fn parse_field(state: &EditorState, owner: Entity, node: &AnimatorStateNode, field: &str) -> Result<Edit, &'static str> {
    let raw = &state.numeric_draft;
    let value = raw.trim();
    let finite = |text: &str| crate::inspector_actions::finite_number(text.trim()).ok_or("Enter a finite number.");
    if let Some(i) = field.strip_prefix(THRESHOLD).and_then(|i| i.parse().ok()) { return Ok(Edit::Threshold(i, finite(value)?)); }
    if let Some(i) = field.strip_prefix(DIRECTION).and_then(|i| i.parse().ok()) {
        let (x, y) = value.split_once(',').ok_or("Enter X, Y as two numbers.")?;
        return Ok(Edit::Direction(i, finite(x)?, finite(y)?));
    }
    if field == PERIOD { return Ok(Edit::Period(finite(value)?)); }
    let index = event_index(state, owner, node).ok_or("Select an event.")?;
    Ok(match field {
        EVENT_TICK => Edit::EventTick(index, value.parse().map_err(|_| "Enter a tick from 0 to 1000.")?),
        EVENT_FUNCTION => Edit::EventFunction(index, value.into()),
        EVENT_VALUE => Edit::EventValue(index, tl::events::parse_parameter(&node.events_3d[index].param, raw)?),
        _ => return Err("Unknown animation field."),
    })
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if !input(field) { return false; }
    state.ime_preedit.clear();
    let Some((name, target)) = state.skin_ui.animator.field.take() else { return true };
    if name != field || state.animator2d.blend.focus() != Some(field) || target.controller(state, app).is_none() { return true; }
    match parse_field(state, target.owner, &target.node, field) {
        Ok(edit) => apply(state, app, target, field, edit),
        Err(error) => blend::error(state, field, error),
    }
    true
}

fn apply(state: &mut EditorState, app: &mut App, target: Target, field: &str, edit: Edit) {
    let Some(controller) = target.controller(state, app) else { return };
    if let Edit::SelectEvent(row) = edit {
        set_event(state, &target, row);
        return;
    }
    blend::set_focus(state, field);
    state.animator2d.blend.clear_error(field);
    if let Edit::Clip(ClipRow::Fallback, clip) = edit {
        if clip.is_empty() || skinning_3d::clip_names(app, target.owner).contains(&clip) { super::set_motion(state, app, target.owner, clip); }
        return;
    }
    let mut candidate = controller.clone();
    if let Edit::ParameterType(row, previous, value) = edit {
        if candidate.parameters.get(row) != Some(&previous) || previous.value.kind_badge() == value.kind_badge() { return; }
        if crate::inspector_components::animator::graph::parameter_referenced(&mut candidate, &previous.name) {
            blend::error(state, field, "In use by a transition or blend tree.");
            return;
        }
        candidate.parameters[row].value = value;
        crate::legacy_animation::set_controller(state, app, target.owner, Some(&candidate), "Set Animator Parameter Type");
        return;
    }
    let node = &mut candidate.states[target.index];
    let clips = skinning_3d::clip_names(app, target.owner);
    let change = model::edit(node, controller, &clips, edit);
    match change {
        Ok((label, selection)) => {
            if *node == target.node { return; }
            if crate::legacy_animation::set_controller(state, app, target.owner, Some(&candidate), label)
                && let Some(row) = selection { set_event(state, &target, row); }
        }
        Err(error) => blend::error(state, field, error),
    }
}

mod model;
