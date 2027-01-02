use super::{controller, edit_controller, events};
use crate::inspector_components::animator::graph as entity_graph;
use crate::{state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, timeline_2d_actions as tl, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorStateNode, anim2d::ClipRef, controller::{BlendTree1D, BlendTreeChild1D, BlendTreeError1D}};
use me_app::App;
use me_base::AssetGuid;
use std::cell::{Cell, RefCell};
use winit::keyboard::KeyCode;

#[path = "inspector_anim2d_blend/drafts.rs"]
mod drafts;
#[path = "inspector_anim2d_blend/ui.rs"]
mod ui;
#[path = "inspector_anim2d_blend/directional.rs"]
pub(super) mod directional;
pub(crate) use ui::{build, layout, parameter, tooltip};

#[derive(Default)]
pub(crate) struct Sidebar {
    target: Option<drafts::Target>,
    parked: std::collections::BTreeMap<drafts::Target, drafts::Parked>,
    pub(super) draft: Option<BlendTree1D>,
    directional: directional::Editor,
    error: Option<(String, String)>,
    rejected_threshold: Option<String>,
    adding: bool,
    threshold_entered: bool,
    picker_focus: Option<String>,
    picker_page_size: Cell<usize>,
    focus: Option<String>,
    reveal: Cell<bool>,
    controls: RefCell<Vec<String>>,
    pub scroll: Cell<f32>,
    pub scroll_max: Cell<f32>,
}

impl Sidebar {
    pub(crate) fn has_unapplied_tree(&self) -> bool {
        self.editing() || !self.parked.is_empty()
    }
    pub(crate) fn focus(&self) -> Option<&str> { self.focus.as_deref() }
    pub(crate) fn issue(&self) -> Option<&(String, String)> { self.error.as_ref() }
    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn has_tab_stops(&self) -> bool { !self.controls.borrow().is_empty() }
    pub(crate) fn clear_error(&mut self, target: &str) {
        if self.error.as_ref().is_some_and(|(field, _)| field == target) { self.error = None; }
    }
}

fn selected(state: &EditorState) -> Option<usize> {
    if state.animator2d.layer.override_selected { return None; }
    let AnimatorSelection::State(index) = state.tools.anim_selected else { return None };
    Some(index)
}

fn tree<'a>(state: &'a EditorState, node: &'a AnimatorStateNode) -> Option<&'a BlendTree1D> {
    state.animator2d.blend.draft.as_ref().or(node.blend_tree_1d.as_ref())
}

pub(crate) fn set_focus(state: &mut EditorState, id: &str) {
    state.focus_panel = FocusPanel::Animator;
    if state.animator2d.active.is_none() && state.animator2d.blend.issue().is_some_and(|(field, _)| field != id) {
        state.animator2d.blend.error = None;
    }
    state.animator2d.blend.focus = Some(id.into());
    state.animator2d.blend.reveal.set(true);
}

pub(crate) fn clear_focus(state: &mut EditorState) {
    state.animator2d.blend.focus = None;
    state.animator2d.blend.reveal.set(false);
}

fn sidebar_field(id: &str) -> bool { id.starts_with("Input_AnimBt") || id.starts_with("Input_AnimSSM") || entity_graph::input(id) || crate::animator_skin3d_ext::authoring::input(id) }

pub(crate) fn reset(state: &mut EditorState) {
    crate::animator_skin3d_ext::authoring::reset(state);
    if state.numeric_field.as_deref().is_some_and(sidebar_field) {
        state.canvas_replace_draft = false;
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
        state.ime_preedit.clear();
    }
    if state.canvas_picker.as_deref().is_some_and(animator_picker) {
        if state.open_menu == OpenMenu::CanvasPicker { state.close_menus(); }
        state.canvas_picker = None;
    }
    let parked = state.animator2d.blend.park();
    state.animator2d.blend = Sidebar { parked, ..Default::default() };
}

pub(crate) fn error(state: &mut EditorState, target: &str, message: impl Into<String>) {
    state.animator2d.blend.rejected_threshold = None;
    state.animator2d.blend.error = Some((target.into(), message.into()));
    set_focus(state, target);
}

pub(crate) fn valid_float(parameters: &[AnimatorParam], name: &str) -> bool {
    if name.is_empty() { return false; }
    let mut matches = parameters.iter().filter(|param| param.name == name);
    matches.next().is_some_and(|param| matches!(param.value, AnimatorParamValue::Float(v) if v.is_finite())) && matches.next().is_none()
}

fn float_parameter(state: &EditorState, app: &App, index: usize) -> Option<String> {
    let ctrl = controller(state, app)?;
    let name = &ctrl.parameters.get(index)?.name;
    valid_float(&ctrl.parameters, name).then(|| name.clone())
}

fn validate(state: &EditorState, ctrl: &AnimatorController, candidate: &mut BlendTree1D) -> Result<Vec<usize>, (String, &'static str)> {
    use BlendTreeError1D::*;
    let order = candidate.canonicalize(&ctrl.parameters).map_err(|issue| match issue {
        Parameter => ("AnimBtParam".into(), "Select a valid Float parameter."),
        TooFewChildren => ("AnimBtAdd".into(), "Add at least 2 children."),
        NonFiniteThreshold(row) => (format!("Input_AnimBtThreshold_{row}"), "Enter a finite number."),
        DuplicateThreshold(row) => (format!("Input_AnimBtThreshold_{row}"), "Duplicate threshold"),
        UnsortedThreshold(row) => (format!("Input_AnimBtThreshold_{row}"), "Unsorted threshold"),
        EmptyClip(row) => (format!("AnimBtClip_{row}"), "Select a 2D Clip."),
    })?;
    for (index, child) in candidate.children.iter().enumerate() {
        if !events::stored_clip_available(state, &child.clip) { return Err((format!("AnimBtClip_{}", order[index]), "Clip missing. Select a replacement.")); }
    }
    Ok(order)
}

fn commit_tree(state: &mut EditorState, app: &mut App, mut candidate: BlendTree1D, target: &str) {
    let Some((index, ctrl)) = selected(state).zip(controller(state, app)) else { return };
    if ctrl.states.get(index).is_none() { return; }
    let order = match validate(state, ctrl, &mut candidate) {
        Ok(order) => order,
        Err((field, message)) => {
            let target = if state.animator2d.blend.draft.is_some() { &field } else { target };
            error(state, target, message);
            return;
        }
    };
    let new_target = target.rsplit_once('_').and_then(|(prefix, row)| {
        let row = row.parse::<usize>().ok()?;
        Some(format!("{prefix}_{}", order.iter().position(|&old| old == row)?))
    });
    if edit_controller(state, app, |_, ctrl| { ctrl.states[index].blend_tree_1d = Some(candidate); ctrl.states[index].blend_tree_2d_directional = None; ctrl.states[index].blend_tree_2d_cartesian = None; }).is_some() {
        state.animator2d.blend.draft = None;
        state.animator2d.blend.adding = false;
        state.animator2d.blend.rejected_threshold = None;
        state.animator2d.blend.error = None;
        set_focus(state, new_target.as_deref().unwrap_or(target));
    }
}

fn edit_tree(state: &mut EditorState, app: &mut App, target: &str, change: impl FnOnce(&mut BlendTree1D) -> Option<()>) {
    let Some(node) = selected(state).and_then(|index| controller(state, app)?.states.get(index)) else { return };
    let Some(mut candidate) = tree(state, node).cloned() else { return };
    if state.animator2d.blend.adding {
        let pending_index = candidate.children.len() - 1;
        let pending = target.rsplit_once('_').and_then(|(_, row)| row.parse().ok()) == Some(pending_index);
        if !pending {
            let pending_child = candidate.children.pop().unwrap();
            if change(&mut candidate).is_none() { return; }
            let entered = state.animator2d.blend.threshold_entered;
            state.animator2d.blend.draft = None;
            commit_tree(state, app, candidate, target);
            if let Some(mut current) = selected(state).and_then(|row| controller(state, app)?.states.get(row)?.blend_tree_1d.clone()) {
                current.children.push(pending_child);
                state.animator2d.blend.draft = Some(current);
                state.animator2d.blend.adding = true;
                state.animator2d.blend.threshold_entered = entered;
            }
            return;
        }
    }
    if change(&mut candidate).is_none() { return; }
    if state.animator2d.blend.draft.is_some() {
        let pending = state.animator2d.blend.adding;
        let ready = state.animator2d.blend.threshold_entered && candidate.children.last().is_some_and(|row| events::stored_clip_available(state, &row.clip));
        state.animator2d.blend.error = None;
        state.animator2d.blend.rejected_threshold = None;
        state.animator2d.blend.draft = Some(candidate.clone());
        if pending && ready { commit_tree(state, app, candidate, target); return; }
        set_focus(state, target);
    } else {
        commit_tree(state, app, candidate, target);
    }
}

fn start_draft(state: &mut EditorState, app: &App, adding: bool) {
    if state.animator2d.blend.directional.draft.is_some() { return; }
    let Some(ctrl) = controller(state, app) else { return };
    let Some(node) = selected(state).and_then(|index| ctrl.states.get(index)) else { return };
    if adding && state.animator2d.blend.adding {
        let row = tree(state, node).unwrap().children.len() - 1;
        let focus = if state.animator2d.blend.threshold_entered { format!("AnimBtClip_{row}") } else { format!("Input_AnimBtThreshold_{row}") };
        set_focus(state, &focus);
        return;
    }
    let empty = ClipRef { guid: AssetGuid::default(), path: String::new() };
    let mut draft = if adding {
        let Some(tree) = tree(state, node) else { return };
        tree.clone()
    } else {
        if tree(state, node).is_some() { return; }
        BlendTree1D { parameter: ctrl.parameters.iter().find(|param| valid_float(&ctrl.parameters, &param.name)).map_or(String::new(), |param| param.name.clone()),
            children: vec![BlendTreeChild1D { threshold: 0.0, clip: node.motion_2d.clone().unwrap_or_else(|| empty.clone()) },
                BlendTreeChild1D { threshold: 1.0, clip: empty.clone() }] }
    };
    if adding {
        let mut threshold = draft.children.len() as f32;
        while draft.children.iter().any(|row| row.threshold == threshold) { threshold += 1.0; }
        draft.children.push(BlendTreeChild1D { threshold, clip: empty });
    }
    let focus = if adding { format!("Input_AnimBtThreshold_{}", draft.children.len() - 1) } else { "AnimBtParam".into() };
    state.animator2d.blend.adding = adding && node.blend_tree_1d.is_some();
    state.animator2d.blend.threshold_entered = false;
    state.animator2d.blend.draft = Some(draft);
    state.animator2d.blend.error = None;
    set_focus(state, &focus);
}

fn input_value(state: &EditorState, app: &App, id: &str) -> Option<String> {
    let (kind, index) = indexed(id, "Input_AnimBt")?;
    let ctrl = controller(state, app)?;
    match kind {
        "Threshold" => Some(tree(state, ctrl.states.get(selected(state)?)?)?.children.get(index)?.threshold.to_string()),
        "Name" => Some(ctrl.parameters.get(index)?.name.clone()),
        "Default" => match ctrl.parameters.get(index)?.value {
            AnimatorParamValue::Float(value) => Some(value.to_string()),
            AnimatorParamValue::Int(value) => Some(value.to_string()),
            _ => None,
        },
        _ => None,
    }
}

fn indexed<'a>(id: &'a str, prefix: &str) -> Option<(&'a str, usize)> {
    let (kind, index) = id.strip_prefix(prefix)?.rsplit_once('_')?;
    Some((kind, index.parse().ok()?))
}

fn edit_parameter(state: &mut EditorState, app: &mut App, field: &str, edit: impl FnOnce(&mut Vec<AnimatorParam>)) {
    state.animator2d.blend.error = None;
    set_focus(state, field);
    edit_controller(state, app, |_, ctrl| edit(&mut ctrl.parameters));
}

pub(crate) fn same_direction_group(state: &EditorState, next: &str) -> bool {
    state.numeric_field.as_deref().and_then(directional::coordinate).zip(directional::coordinate(next))
        .is_some_and(|((previous, _), (row, _))| previous == row)
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if (field.starts_with("Input_AnimBtThreshold_") || directional::coordinate(field).is_some())
        && (!drafts::bound(state) || drafts::pending(state).is_some()) { return true; }
    if directional::coordinate(field).is_some() {
        if !state.is_playing {
            directional::stage(state, app, field);
            directional::finish(state, app, field);
        }
        return true;
    }
    let Some((kind, index)) = indexed(field, "Input_AnimBt") else { return false };
    if state.is_playing || state.animator2d.active.is_none() { return true; }
    let input = state.numeric_draft.trim().to_owned();
    let finite = || input.parse::<f32>().ok().filter(|value| value.is_finite()).map(|value| value + 0.0);
    match kind {
        "Threshold" => if let Some(value) = finite() {
            let current = selected(state).and_then(|row| tree(state, controller(state, app)?.states.get(row)?));
            if let Some(conflict) = current.and_then(|tree| {
                let end = tree.children.len() - usize::from(state.animator2d.blend.adding);
                tree.children[..end].iter().enumerate().find(|(row, child)| *row != index && child.threshold == value)
            }) {
                let message = format!("Duplicate threshold {value}.\nUsed by {}.", ui::clip_name(&conflict.1.clip));
                error(state, field, message);
                state.animator2d.blend.rejected_threshold = Some(input);
            } else {
                if state.animator2d.blend.adding && current.is_some_and(|tree| index + 1 == tree.children.len()) {
                    state.animator2d.blend.threshold_entered = true;
                }
                edit_tree(state, app, field, |tree| { tree.children.get_mut(index)?.threshold = value; Some(()) });
            }
        } else {
            error(state, field, "Enter a finite number.");
            state.animator2d.blend.rejected_threshold = Some(input);
        },
        "Name" => {
            let Some(ctrl) = controller(state, app) else { return true };
            if input.is_empty() || ctrl.parameters.iter().enumerate().any(|(i, parameter)| i != index && parameter.name == input) {
                error(state, field, "Use a unique name");
            } else {
                edit_parameter(state, app, field, |params| if let Some(p) = params.get_mut(index) { p.name = input; });
            }
        }
        "Default" => {
            let current = controller(state, app).and_then(|ctrl| ctrl.parameters.get(index)).map(|p| &p.value);
            let value = match current {
                Some(AnimatorParamValue::Float(_)) => finite().map(AnimatorParamValue::Float),
                Some(AnimatorParamValue::Int(_)) => input.parse().ok().map(AnimatorParamValue::Int),
                _ => None,
            };
            if let Some(value) = value {
                edit_parameter(state, app, field, |params| if let Some(p) = params.get_mut(index) { p.value = value; });
            } else {
                let affected = controller(state, app).and_then(|ctrl| {
                    let name = &ctrl.parameters.get(index)?.name;
                    ctrl.states.iter().find(|node| directional::references_parameter(node, name))
                });
                let message = affected.map_or_else(|| "Invalid default value.".into(), |node| format!("Invalid default value.\nUsed by state {}.", node.name));
                error(state, field, message);
            }
        }
        _ => {}
    }
    true
}

// A clip row may outlive both the Project index and the controller state it described.
// The history revision changes across controller reloads as well as Undo/Redo.
pub(crate) fn clip_stamp(state: &EditorState) -> Option<String> {
    let owner = state.inspected_entity()?.to_bits();
    let index = selected(state)?;
    let active = state.animator2d.active.as_ref()?;
    let doc = state.animator2d.docs.get(&active.guid)?;
    doc.value.states.get(index)?;
    Some(format!("{}-{owner}-{}-{index}", state.asset_index_revision, doc.revision()))
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !id.starts_with("AnimBt") && !id.starts_with("Input_AnimBt") || id.starts_with("Input_AnimSSM") { return false; }
    if state.is_playing || state.animator2d.active.is_none() { return true; }
    if drafts::intercept(state, id) { return true; }
    let id = if id.starts_with("AnimBtSetClip_") || id.starts_with("AnimBtDirSetClip_") || id.starts_with("AnimBtDirSetCenter_") {
        let Some((choice, stamp)) = id.split_once('@') else { return true; };
        if clip_stamp(state).as_deref() != Some(stamp) {
            state.status_message = "Animation or asset list changed. Reopen the clip picker.".into();
            return true;
        }
        choice
    } else { id };
    if state.numeric_field.as_deref() == Some(id) && directional::coordinate(id).is_some() { return true; }
    if let Some(previous) = state.numeric_field.clone().filter(|field| directional::coordinate(field).is_some()) && previous != id {
        if directional::coordinate(&previous).map(|(row, _)| row) == directional::coordinate(id).map(|(row, _)| row) {
            directional::stage(state, app, &previous);
            state.numeric_field = None;
        } else {
            crate::inspector_2d_actions::commit_field(state, app);
            if state.animator2d.blend.error.is_some() { return true; }
        }
    }
    set_focus(state, id);
    if directional::command(id, state, app) { return true; }
    if let Some(mut value) = input_value(state, app, id) {
        if state.animator2d.blend.error.as_ref().is_some_and(|(field, _)| field == id)
            && let Some(rejected) = state.animator2d.blend.rejected_threshold.take() { value = rejected; }
        state.animator2d.blend.error = None;
        tl::focus_field(state, id, value);
        return true;
    }
    match id {
        "AnimBtMotion" => open_picker(state, id),
        "AnimBtEnable" => {
            set_focus(state, "AnimBtMotion");
            state.animator2d.blend.directional = directional::Editor::default();
            start_draft(state, app, false);
        }
        "AnimBtAdd" => start_draft(state, app, true),
        "AnimBtApply" => if !state.animator2d.blend.adding && let Some(draft) = state.animator2d.blend.draft.clone() { commit_tree(state, app, draft, "AnimBtParam"); },
        "AnimBtCancel" => { cancel_draft(state); }
        "AnimBtDisable" => if let Some(index) = selected(state) {
            edit_controller(state, app, |_, ctrl| if let Some(node) = ctrl.states.get_mut(index) { node.blend_tree_1d = None; node.blend_tree_2d_directional = None; node.blend_tree_2d_cartesian = None; });
            state.animator2d.blend.directional = directional::Editor::default();
            state.animator2d.blend.draft = None;
            state.animator2d.blend.adding = false;
            state.animator2d.blend.error = None;
            state.animator2d.blend.rejected_threshold = None;
            set_focus(state, "AnimBtMotion");
        },
        "AnimBtParam" => open_picker(state, id),
        _ => if let Some((kind, index)) = indexed(id, "AnimBt") {
            match kind {
                "Clip" | "Type" => open_picker(state, id),
                "Remove" => {
                    let Some(len) = selected(state).and_then(|row| tree(state, controller(state, app)?.states.get(row)?)).map(|tree| tree.children.len()) else { return true };
                    if index >= len { return true; }
                    if state.animator2d.blend.adding && index + 1 == len {
                        cancel_draft(state);
                        set_focus(state, &format!("Input_AnimBtThreshold_{}", index - 1));
                        return true;
                    }
                    let remaining = len - usize::from(state.animator2d.blend.adding);
                    if remaining <= 2 && (state.animator2d.blend.draft.is_none() || state.animator2d.blend.adding) {
                        error(state, id, "Keep at least 2 children.");
                        return true;
                    }
                    let row = index.min(remaining.saturating_sub(2));
                    edit_tree(state, app, &format!("Input_AnimBtThreshold_{row}"), |tree| {
                        if index >= tree.children.len() { return None; }
                        tree.children.remove(index);
                        Some(())
                    });
                }
                "Bind" => if let Some(name) = float_parameter(state, app, index) {
                    edit_tree(state, app, "AnimBtParam", |tree| { tree.parameter = name; Some(()) });
                }
                "Delete" => edit_parameter(state, app, id, |params| { if index < params.len() { params.remove(index); } }),
                _ => if let Some((kind, row)) = indexed(kind, "Set") {
                    if kind == "Clip" {
                        let clip = directional::clip_at(state, index);
                        let field = format!("AnimBtClip_{row}");
                        if let Some(clip) = clip {
                            edit_tree(state, app, &field, |tree| { tree.children.get_mut(row)?.clip = clip; Some(()) });
                        } else { error(state, &field, "Choose a 2D clip"); }
                    } else if kind == "Type" {
                        edit_parameter(state, app, &format!("AnimBtType_{row}"), |params| if let Some(p) = params.get_mut(row) {
                            let value = match index { 0 => AnimatorParamValue::Float(0.0), 1 => AnimatorParamValue::Int(0),
                                2 => AnimatorParamValue::Bool(false), _ => AnimatorParamValue::Trigger(false) };
                            if p.value.kind_badge() != value.kind_badge() { p.value = value; }
                        });
                    }
                }
            }
        },
    }
    true
}

pub(crate) fn picker(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    use crate::menu_engine::{item, item_ex};
    if entity_graph::is_picker(anchor) { return entity_graph::picker(state, app, anchor, state.animator2d.blend.picker_page_size.get().max(1)); }
    if state.is_playing || state.animator2d.active.is_none() || !drafts::bound(state) { return None; }
    let ctrl = controller(state, app)?;
    if anchor == "AnimBtMotion" {
        if state.animator2d.blend.editing() {
            return Some(vec![item_ex("AnimBtCancel", None, "Discard pending Blend Tree", "", true, false)]);
        }
        let node = ctrl.states.get(selected(state)?)?;
        let linear = state.animator2d.blend.directional.draft.is_none() && tree(state, node).is_some();
        let mode = directional::tree(state, node).map(|tree| tree.mode);
        return Some(vec![
            item_ex("AnimBtDisable", None, "Clip", "", true, !linear && mode.is_none()),
            item_ex("AnimBtEnable", None, "1D Blend Tree", "", true, linear),
            item_ex("AnimBtDirEnable", None, directional::Mode::Directional.label(), "", true, mode == Some(directional::Mode::Directional)),
            item_ex("AnimBtCartEnable", None, directional::Mode::Cartesian.label(), "", true, mode == Some(directional::Mode::Cartesian)),
        ]);
    }
    if anchor.starts_with("AnimBtDir") { return directional::picker(state, app, anchor); }
    if anchor == "AnimBtParam" {
        let current = selected(state).and_then(|index| tree(state, ctrl.states.get(index)?)).map(|tree| tree.parameter.as_str());
        let mut entries: Vec<_> = ctrl.parameters.iter().enumerate().filter(|(_, p)| valid_float(&ctrl.parameters, &p.name))
            .map(|(index, p)| item_ex(format!("AnimBtBind_{index}"), None, &p.name, "", true, current == Some(p.name.as_str()))).collect();
        if entries.is_empty() { entries.push(item_ex("AnimBtNoFloat", None, "No valid Float parameters", "", false, false)); }
        return Some(tl::paginate_by(state, entries, state.animator2d.blend.picker_page_size.get().max(1)));
    }
    let (kind, row) = indexed(anchor, "AnimBt")?;
    match kind {
        "Clip" => {
            let stamp = clip_stamp(state)?;
            let mut entries: Vec<_> = state.asset_index.iter().enumerate().filter(|(_, asset)| !asset.is_dir && tl::is_clip(&asset.path))
                .map(|(index, asset)| item(format!("AnimBtSetClip_{row}_{index}@{stamp}"), None, &asset.name, "")).collect();
            if entries.is_empty() { entries.push(item_ex("AnimBtNoClips", None, "No 2D clips", "", false, false)); }
            Some(tl::paginate_by(state, entries, state.animator2d.blend.picker_page_size.get().max(1)))
        }
        "Type" => Some(["Float", "Int", "Bool", "Trigger"].into_iter().enumerate().map(|(index, label)| item(format!("AnimBtSetType_{row}_{index}"), None, label, "")).collect()),
        _ => None,
    }
}

pub(crate) fn open_picker(state: &mut EditorState, id: &str) {
    state.animator2d.blend.picker_focus = None;
    tl::open_picker(state, id, state.inspected_entity());
}

pub(crate) fn size_picker(state: &EditorState, height: f32) {
    state.animator2d.blend.picker_page_size.set((((height - 22.0) / 25.0).floor() as usize).saturating_sub(2).clamp(1, 13));
}

pub(crate) fn picker_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().is_some_and(animator_picker)
}

fn animator_picker(id: &str) -> bool { id.starts_with("AnimBt") || entity_graph::is_picker(id) || crate::animator_override_layers::is_parameter_picker(id) }

pub(crate) fn picker_focused(state: &EditorState, id: &str) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.animator2d.blend.picker_focus.as_deref() == Some(id)
}

fn picker_key(state: &mut EditorState, app: &mut App, anchor: &str, code: KeyCode, shift: bool) -> bool {
    use crate::menu_engine::MenuEntry;
    let entries: Vec<_> = crate::timeline_2d_actions::pick_entries(state, app, anchor).into_iter().flatten().filter_map(|entry| match entry {
        MenuEntry::Item { id, enabled: true, .. } => Some(id),
        _ => None,
    }).collect();
    let current = state.animator2d.blend.picker_focus.as_ref().and_then(|id| entries.iter().position(|entry| entry == id));
    match code {
        KeyCode::Escape => {
            state.close_menus();
            if entity_graph::is_picker(anchor) { state.canvas_picker = None; }
            set_focus(state, anchor);
        }
        KeyCode::ArrowDown | KeyCode::ArrowUp | KeyCode::Tab => if !entries.is_empty() {
            let backwards = code == KeyCode::ArrowUp || code == KeyCode::Tab && shift;
            let len = entries.len();
            let index = if backwards { current.map_or(len - 1, |i| (i + len - 1) % len) } else { current.map_or(0, |i| (i + 1) % len) };
            state.animator2d.blend.picker_focus = Some(entries[index].clone());
        },
        KeyCode::Enter | KeyCode::NumpadEnter => if let Some(id) = entries.get(current.unwrap_or(0)) {
            if id.starts_with("CanvasPicker") {
                crate::inspector_2d_actions::handle_command(id, state, app);
            } else {
                state.close_menus();
                if entity_graph::is_picker(anchor) {
                    entity_graph::command(state, app, id);
                } else if crate::animator_override_layers::is_parameter_picker(anchor) {
                    crate::animator_override_layers::command(id, state, app);
                    set_focus(state, anchor);
                } else { command(id, state, app); }
                if state.animator2d.blend.focus.as_deref() == Some(id.as_str()) { set_focus(state, anchor); }
            }
            state.animator2d.blend.picker_focus = None;
        },
        _ => return false,
    }
    true
}

pub(crate) fn picker_wheel(tree: &me_ui::UiTree, state: &mut EditorState, app: &App, point: [f32; 2], lines: f32) -> bool {
    if state.open_menu != OpenMenu::CanvasPicker || lines == 0.0 { return false; }
    let Some(anchor) = state.canvas_picker.as_deref().filter(|id| animator_picker(id)) else { return false };
    if !crate::workspace::find_rect(tree, "ActivePopoverMenu").is_some_and(|rect| rect.contains(point[0], point[1])) { return false; }
    let direction = if lines < 0.0 { "CanvasPickerNext" } else { "CanvasPickerPrevious" };
    if crate::timeline_2d_actions::pick_entries(state, app, anchor).into_iter().flatten().any(|entry| matches!(entry, crate::menu_engine::MenuEntry::Item { id, .. } if id == direction)) {
        state.canvas_picker_page = if lines < 0.0 { state.canvas_picker_page + 1 } else { state.canvas_picker_page.saturating_sub(1) };
        state.animator2d.blend.picker_focus = None;
    }
    true
}

fn cancel_draft(state: &mut EditorState) -> bool {
    let linear = state.animator2d.blend.draft.take().is_some();
    let directional = state.animator2d.blend.directional.draft.take().is_some();
    if !linear && !directional { return false; }
    state.animator2d.blend.directional.xy = None;
    state.animator2d.blend.error = None;
    state.animator2d.blend.rejected_threshold = None;
    state.animator2d.blend.adding = false;
    if state.numeric_field.as_deref().is_some_and(sidebar_field) {
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
        state.ime_preedit.clear();
    }
    set_focus(state, "AnimBtMotion");
    true
}

pub(crate) fn escape(state: &mut EditorState) -> bool {
    if state.focus_panel != FocusPanel::Animator { return false; }
    if state.open_menu == OpenMenu::CanvasPicker && let Some(anchor) = state.canvas_picker.clone().filter(|id| animator_picker(id)) {
        state.close_menus();
        if entity_graph::is_picker(&anchor) { state.canvas_picker = None; }
        set_focus(state, &anchor);
        return true;
    }
    if state.open_menu != OpenMenu::None { return false; }
    if state.numeric_field.as_deref().and_then(directional::coordinate).is_some() || state.animator2d.blend.directional.xy.is_some() {
        state.animator2d.blend.directional.xy = None;
        state.animator2d.blend.error = None;
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
        return true;
    }
    if state.numeric_field.as_deref().is_some_and(sidebar_field) {
        if state.numeric_field.as_deref().is_some_and(entity_graph::input) { state.animator2d.blend.error = None; }
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
        return true;
    }
    if state.animator2d.blend.rejected_threshold.take().is_some() {
        state.animator2d.blend.error = None;
        return true;
    }
    if state.tools.anim_pending_src.take().is_some() { return true; }
    if state.animator2d.active.is_none() && state.animator2d.blend.error.take().is_some() { return true; }
    drafts::bound(state) && cancel_draft(state)
}

pub(crate) fn navigate(state: &mut EditorState, app: &mut App, code: KeyCode, shift: bool) -> bool {
    if state.focus_panel != FocusPanel::Animator { return false; }
    if state.is_playing && (state.animator2d.active.is_none() || state.focused_input != FocusedInput::None) { return false; }
    if state.open_menu == OpenMenu::CanvasPicker && let Some(anchor) = state.canvas_picker.clone().filter(|id| animator_picker(id)) {
        return picker_key(state, app, &anchor, code, shift);
    }
    if state.open_menu != OpenMenu::None { return false; }
    if code == KeyCode::NumpadEnter && state.numeric_field.as_deref().is_some_and(sidebar_field) {
        crate::inspector_2d_actions::commit_field(state, app);
        return true;
    }
    if code == KeyCode::Tab {
        if let Some(field) = state.numeric_field.clone() && let Some((row, axis)) = directional::coordinate(&field)
            && ((axis == 0 && !shift) || (axis == 1 && shift))
        {
            let other = if axis == 0 { "Y" } else { "X" };
            return command(&format!("Input_AnimBtDir{other}_{row}"), state, app);
        }
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref().is_some_and(sidebar_field) {
            crate::inspector_2d_actions::commit_field(state, app);
            if state.animator2d.blend.error.is_some() { return true; }
        }
        let next = {
            let controls = state.animator2d.blend.controls.borrow();
            if controls.is_empty() { return false; }
            let current = state.animator2d.blend.focus.as_ref().and_then(|id| controls.iter().position(|control| control == id));
            // Enter the selected node or edge first. Reverse Tab still reaches all parameter fields above it.
            let next = match current {
                Some(i) if shift => (i + controls.len() - 1) % controls.len(),
                Some(i) => (i + 1) % controls.len(),
                None if shift => controls.len() - 1,
                None if state.tools.anim_sidebar == crate::tool_state::AnimatorSidebarTab::Parameters && !controls[0].starts_with("AnimTab_") =>
                    controls.iter().position(|id| matches!(id.as_str(), "AnimSSMSource" | "AnimBtMotion" | "Input_AnimGraphStateName" | "Input_AnimGraphBlend")).unwrap_or(0),
                None => 0,
            };
            controls[next].clone()
        };
        set_focus(state, &next);
        return true;
    }
    if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter) && state.focused_input == FocusedInput::None {
        let id = state.animator2d.blend.focus.as_ref().filter(|id| state.animator2d.blend.controls.borrow().contains(id)).cloned();
        if let Some(id) = id { return crate::control_actions::handle_unity_command(&id, state, app, None); }
    }
    false
}

pub(crate) fn parameter_error(state: &mut EditorState, name: &str) {
    let field = state.animator2d.blend.focus.clone().unwrap_or_default();
    let message = format!("Used by state {name}");
    if field.is_empty() { state.log("ERR", message); } else { error(state, &field, message); }
}

#[cfg(test)]
#[path = "inspector_anim2d_blend/tests.rs"]
mod tests;
