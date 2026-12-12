//! Layers authoring for a 2D Controller document.
use crate::{inspector_anim2d as doc, kit, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk, tool_state::{AnimatorSelection, AnimatorSidebarTab}};
use me_anim::{AnimatorController, AnimatorStateNode, controller::OverrideLayer2D};
use me_app::App;
use me_base::AssetGuid;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::collections::HashMap;
use winit::keyboard::KeyCode;

mod transition;
pub(crate) use transition::{is_parameter_picker, picker, state_name_field, transition_controls};

pub(crate) const BASE: &str = "AnimLayerBase";
pub(crate) const OVERRIDE: &str = "AnimLayerOverride";
const WEIGHT: &str = "Field_AnimLayerWeight";
pub(crate) const SLIDER: &str = "Slider_AnimLayerWeight";
const REMOVE: &str = "AnimLayerRemove";
const CANCEL: &str = "AnimLayerCancel";
const CONFIRM: &str = "AnimLayerConfirm";

#[derive(Clone, Copy)]
struct View { pan: [f32; 2], scroll: f32, selection: AnimatorSelection }

#[derive(Default)]
pub(crate) struct Session {
    pub override_selected: bool,
    pub compact_sidebar: bool,
    views: HashMap<(AssetGuid, bool), View>,
    confirm_remove: bool,
    drag_weight: Option<f32>,
}

pub(crate) fn states(override_selected: bool, ctrl: &AnimatorController) -> &[AnimatorStateNode] {
    if override_selected { ctrl.override_layer_2d.as_ref().map_or(&[], |layer| &layer.states) } else { &ctrl.states }
}

pub(crate) fn close_document(state: &mut EditorState, remember_view: bool) {
    let use_override = state.animator2d.layer.override_selected;
    if let Some(guid) = state.animator2d.active.as_ref().map(|reference| reference.guid) {
        if remember_view { save_view(state, guid, use_override); }
        else { state.animator2d.layer.views.retain(|(controller, _), _| *controller != guid); }
    }
    if !use_override { crate::animator_sub_state_machine::save_view(state); }
    let views = std::mem::take(&mut state.animator2d.layer.views);
    state.animator2d.layer = Session { views, ..Default::default() };
    cancel_draft(state);
    crate::animator_override_preview::invalidate(state);
}

pub(crate) fn switch(state: &mut EditorState, app: &App, use_override: bool) {
    let Some(guid) = state.animator2d.active.as_ref().map(|reference| reference.guid) else { return };
    let outgoing = state.animator2d.layer.override_selected;
    let has_override = doc::controller(state, app).is_some_and(|ctrl| ctrl.override_layer_2d.is_some());
    if use_override && !has_override { return; }
    if outgoing != use_override {
        if !outgoing || has_override { save_view(state, guid, outgoing); }
        if !outgoing { crate::animator_sub_state_machine::save_view(state); }
        doc::blend::reset(state);
        state.tools.anim_pending_src = None;
        state.animator2d.layer.confirm_remove = false;
        state.animator2d.layer.drag_weight = None;
        state.animator2d.layer.override_selected = use_override;
        if use_override { crate::animator_sub_state_machine::restore_view(state, None); } else { crate::animator_sub_state_machine::restore_controller_view(state); }
        restore_layer_view(state, app);
        if !use_override { crate::animator_sub_state_machine::sync_selection(state, app); }
    }
    cancel_draft(state);
    doc::blend::set_focus(state, if use_override { OVERRIDE } else { BASE });
}

pub(crate) fn restore_layer_view(state: &mut EditorState, app: &App) {
    let use_override = state.animator2d.layer.override_selected;
    let view = state.animator2d.active.as_ref().and_then(|asset| state.animator2d.layer.views.get(&(asset.guid, use_override))).copied();
    if use_override { state.tools.anim_pan = [16.0, 14.0]; }
    state.tools.anim_selected = AnimatorSelection::None;
    let Some(view) = view else { return; };
    state.tools.anim_pan = view.pan;
    state.animator2d.blend.scroll.set(view.scroll);
    if let Some(graph) = doc::graph(state, app) {
        state.tools.anim_selected = match view.selection {
            AnimatorSelection::State(index) if index < graph.states.len() => view.selection,
            AnimatorSelection::Transition(index) if index < graph.transitions.len() => view.selection,
            _ => AnimatorSelection::None,
        };
    }
}

fn save_view(state: &mut EditorState, guid: AssetGuid, layer: bool) {
    state.animator2d.layer.views.insert((guid, layer), View { pan: state.tools.anim_pan, scroll: state.animator2d.blend.scroll.get(), selection: state.tools.anim_selected });
}

fn authored_weight(state: &EditorState, app: &App) -> Option<f32> {
    Some(doc::controller(state, app)?.override_layer_2d.as_ref()?.weight)
}

pub(crate) fn cancel_draft(state: &mut EditorState) -> bool {
    if state.numeric_field.as_deref() != Some(WEIGHT) { return false; }
    state.numeric_field = None;
    state.numeric_draft.clear();
    state.focused_input = FocusedInput::None;
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    state.animator2d.blend.clear_error(WEIGHT);
    true
}

pub(crate) fn block_save_for_draft(state: &mut EditorState) -> bool {
    if state.numeric_field.as_deref() != Some(WEIGHT) { return false; }
    doc::blend::set_focus(state, WEIGHT);
    true
}

pub(crate) fn keep_draft_on_click(state: &EditorState, name: &str) -> bool {
    state.numeric_field.as_deref() == Some(WEIGHT) && matches!(name, WEIGHT | "AnimSaveAssetBtn")
}

pub(crate) fn weight_focus(state: &EditorState) -> Option<&'static str> {
    match state.animator2d.blend.focus() {
        Some(WEIGHT) => Some(WEIGHT),
        Some(SLIDER) => Some(SLIDER),
        _ => None,
    }
}

pub(crate) fn focus_after_history(state: &mut EditorState, weight_focus: Option<&str>) {
    if state.tools.anim_sidebar != AnimatorSidebarTab::Layers { return; }
    let focus = if state.animator2d.layer.override_selected { weight_focus.unwrap_or(OVERRIDE) } else { BASE };
    doc::blend::set_focus(state, focus);
}

pub(crate) fn save_error(state: &mut EditorState, error: &str) {
    if !error.contains("override_layer_2d") { return; }
    state.tools.anim_sidebar = AnimatorSidebarTab::Layers;
    state.animator2d.layer.compact_sidebar = true;
    doc::blend::error(state, OVERRIDE, error);
}

fn set_weight(state: &mut EditorState, app: &mut App, weight: f32) {
    if !state.animator2d.layer.override_selected { return; }
    doc::edit_controller(state, app, |_, ctrl| {
        if let Some(layer) = &mut ctrl.override_layer_2d { layer.weight = weight + 0.0; }
    });
}

pub(crate) fn set_drag_weight(state: &mut EditorState, weight: f32) {
    if state.is_playing || !state.animator2d.layer.override_selected { return; }
    state.animator2d.layer.drag_weight = Some(weight.clamp(0.0, 1.0));
    doc::blend::set_focus(state, SLIDER);
}

pub(crate) fn finish_drag(state: &mut EditorState, app: &mut App) {
    if let Some(weight) = state.animator2d.layer.drag_weight.take() { set_weight(state, app, weight); }
}

pub(crate) fn cancel_drag(state: &mut EditorState) -> bool {
    state.animator2d.layer.drag_weight.take().is_some()
}

pub(crate) fn parse_weight(text: &str) -> Result<f32, &'static str> {
    let weight = text.trim().parse::<f64>().ok().filter(|weight| weight.is_finite()).ok_or("Enter a finite number.")?;
    if !(0.0..=1.0).contains(&weight) { return Err("Weight must be between 0 and 1."); }
    OverrideLayer2D::validate_weight(weight as f32)
}

fn weight_text(weight: f32) -> String {
    if weight > 0.0 && weight < 0.0001 { format!("{weight:e}") } else { weight.to_string() }
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if field != WEIGHT { return transition::commit_field(state, app, field); }
    let value = parse_weight(&state.numeric_draft);
    match value {
        Ok(weight) => { set_weight(state, app, weight); state.animator2d.blend.clear_error(WEIGHT); }
        Err(error) => {
            state.numeric_field = Some(WEIGHT.into());
            state.focused_input = FocusedInput::InspectorCanvas;
            doc::blend::error(state, WEIGHT, error);
        }
    }
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.animator2d.active.is_none() { return false; }
    match name {
        BASE => switch(state, app, false),
        OVERRIDE => switch(state, app, true),
        "AnimLayerAny" if !state.is_playing && state.animator2d.layer.override_selected => {
            state.tools.anim_pending_src = Some("Any State".into());
            state.focus_panel = FocusPanel::Animator;
        }
        "AnimTab_Layers" | "AnimTab_Params" | "AnimLayerGraph" => {
            cancel_draft(state);
            state.animator2d.layer.confirm_remove = false;
            state.animator2d.layer.compact_sidebar = name != "AnimLayerGraph";
            if name != "AnimLayerGraph" {
                state.tools.anim_sidebar = if name == "AnimTab_Layers" { AnimatorSidebarTab::Layers } else { AnimatorSidebarTab::Parameters };
            }
            doc::blend::set_focus(state, name);
        }
        "AnimLayerAdd" if !state.is_playing => {
            doc::edit_controller(state, app, |_, ctrl| { ctrl.override_layer_2d.get_or_insert_with(OverrideLayer2D::default); });
            switch(state, app, true);
        }
        WEIGHT if !state.is_playing && state.animator2d.layer.override_selected => {
            let Some(weight) = authored_weight(state, app) else { return true; };
            if state.numeric_field.as_deref() != Some(WEIGHT) {
                state.numeric_field = Some(WEIGHT.into());
                state.numeric_draft = weight_text(weight);
                state.canvas_replace_draft = true;
            }
            state.focused_input = FocusedInput::InspectorCanvas;
            doc::blend::set_focus(state, WEIGHT);
        }
        REMOVE if !state.is_playing && state.animator2d.layer.override_selected => {
            state.animator2d.layer.confirm_remove = true;
            doc::blend::set_focus(state, CANCEL);
        }
        CANCEL if state.animator2d.layer.confirm_remove => {
            state.animator2d.layer.confirm_remove = false;
            doc::blend::set_focus(state, REMOVE);
        }
        CONFIRM if !state.is_playing && state.animator2d.layer.confirm_remove => {
            if let Some(guid) = state.animator2d.active.as_ref().map(|reference| reference.guid) { save_view(state, guid, true); }
            doc::edit_controller(state, app, |_, ctrl| ctrl.override_layer_2d = None);
            switch(state, app, false);
        }
        _ => return transition::command(name, state, app),
    }
    true
}

pub(crate) fn key(code: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
    use KeyCode::*;
    if state.focus_panel != FocusPanel::Animator || state.animator2d.active.is_none() || state.open_menu != OpenMenu::None { return false; }
    if state.numeric_field.as_deref() == Some(crate::animator_override_preview::WEIGHT) && code == Tab {
        crate::animator_override_preview::cancel_draft(state);
        return false;
    }
    if state.numeric_field.as_deref() == Some(WEIGHT) {
        return match code {
            Enter | NumpadEnter => { crate::inspector_2d_actions::commit_field(state, app); true }
            Escape => cancel_draft(state),
            Tab => { cancel_draft(state); false }
            _ => false,
        };
    }
    if code == Escape && state.animator2d.layer.confirm_remove { return command(CANCEL, state, app); }
    if state.focused_input != FocusedInput::None { return false; }
    let focus = state.animator2d.blend.focus().unwrap_or("").to_owned();
    if matches!(focus.as_str(), BASE | OVERRIDE) && matches!(code, ArrowUp | ArrowDown) {
        let next = if code == ArrowDown && authored_weight(state, app).is_some() { OVERRIDE } else { BASE };
        doc::blend::set_focus(state, next);
        return true;
    }
    if focus == SLIDER && !state.is_playing && let Some(weight) = authored_weight(state, app) {
        let next = match code {
            ArrowLeft | ArrowDown => weight - 0.01,
            ArrowRight | ArrowUp => weight + 0.01,
            Home => 0.0,
            End => 1.0,
            _ => return false,
        };
        set_weight(state, app, next.clamp(0.0, 1.0));
        return true;
    }
    if code == Space && tab_stop(&focus) { return crate::control_actions::handle_unity_command(&focus, state, app, None); }
    false
}

pub(crate) fn tab_stop(name: &str) -> bool {
    name.starts_with("AnimLayer") || name.starts_with("Field_AnimLayer") || name.starts_with("AnimOverridePreview") || matches!(name, SLIDER | "AnimTab_Params" | "AnimTab_Layers")
}

pub(super) fn message(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
    let node = tree.spawn(id, WidgetKind::Label { text: text.into(), font_size: 11.0 }, UiStyle { width: Some(width), height: Some(kit::wrapped_text_height(text, 11.0, FontKind::Sans, width).ceil() + 2.0), text_color: color, ..Default::default() });
    tree.add_child(parent, node);
}

fn layer_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, text: &str, weight: &str, selected: bool, width: f32) {
    let row = kit::text_btn(tree, state, id, (id == BASE).then_some(ic::LOCK), text, false, 24.0, true, selected, if selected { pk::HI } else { pk::TEXT });
    let node = tree.get_mut(row).unwrap();
    let mut style = node.style.clone();
    style.width = Some(width);
    if selected { style.border_color = pk::PINK; }
    let lock = if id == BASE { ", locked" } else { "" };
    let selection = if selected { ", selected" } else { "" };
    node.accessible_label = Some(format!("{text}, {weight}{lock}{selection}"));
    tree.set_style(row, style);
    let available = (width - kit::text_btn_width("", id == BASE, false)).max(0.0);
    let weight_width = (kit::measure(weight, 10.0, FontKind::Mono) + 2.0).min(available);
    let label = kit::text(tree, format!("{id}::weight"), weight, 10.0, pk::MUTED, FontKind::Mono, Some(weight_width));
    tree.add_child(row, label);
    tree.add_child(parent, row);
}

pub(crate) fn sidebar(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, authored: &AnimatorController, width: f32) {
    let session = &state.animator2d.layer;
    layer_row(tree, parent, state, BASE, "Base Layer", "Weight 1", !session.override_selected, width);
    let Some(layer) = &authored.override_layer_2d else {
        message(tree, parent, "AnimLayerBaseRequired", "Base layer is required.", pk::MUTED, width);
        if !state.is_playing { doc::button(tree, state, parent, "AnimLayerAdd", "Add Override Layer", pk::HI); }
        return;
    };
    let weight = session.drag_weight.unwrap_or(layer.weight);
    let display = weight_text(weight);
    layer_row(tree, parent, state, OVERRIDE, "Override Layer", &format!("Weight {display}"), session.override_selected, width);
    if let Some((field, error)) = state.animator2d.blend.issue().filter(|(field, _)| field == OVERRIDE) { message(tree, parent, &format!("{field}::error"), error, pk::ERR, width); }
    if !session.override_selected {
        message(tree, parent, "AnimLayerBaseRequired", "Base layer is required.", pk::MUTED, width);
        return;
    }
    if session.confirm_remove {
        message(tree, parent, "AnimLayerRemoveSummary", &format!("Remove {} states and {} transitions? Weight {display}.", layer.states.len(), layer.transitions.len()), pk::WARN, width);
        let confirm = kit::row(tree, "AnimLayerConfirmRow", 22.0, 4.0, [0.0, 0.0]);
        doc::button(tree, state, confirm, CANCEL, "Cancel", pk::HI);
        doc::button(tree, state, confirm, CONFIRM, "Remove", pk::ERR);
        tree.add_child(parent, confirm);
        return;
    }
    let status = |tree: &mut UiTree| {
        if layer.states.is_empty() { message(tree, parent, "AnimLayerEmpty", "Empty layer\nNo default state", pk::MUTED, width); }
        if weight == 0.0 { message(tree, parent, "AnimLayerZero", "Weight 0 · Base pose", pk::MUTED, width); }
    };
    let weight_error = state.animator2d.blend.issue().filter(|(field, _)| field == WEIGHT);
    if weight_error.is_none() || state.is_playing { status(tree); }
    if state.is_playing { return; }
    let row = kit::row(tree, "AnimLayerWeightRow", 22.0, 4.0, [0.0, 0.0]);
    let label = kit::text_grow(tree, "AnimLayerWeightLabel", "Weight", 11.0, pk::TEXT, FontKind::Sans);
    tree.add_child(row, label);
    doc::field(tree, state, row, WEIGHT, (width - 62.0).max(48.0), &display);
    tree.add_child(parent, row);
    if let Some((_, error)) = weight_error {
        message(tree, parent, "AnimLayerWeight::error", error, pk::ERR, width);
        status(tree);
    }
    let slider = tree.spawn(SLIDER, WidgetKind::Slider { label: String::new(), value: weight, min: 0.0, max: 1.0 }, UiStyle { width: Some(width), height: Some(20.0), corner_radius: 3.0, fill_color: pk::INPUT, ..Default::default() });
    tree.get_mut(slider).unwrap().accessible_label = Some(format!("Weight slider, {display}"));
    tree.add_child(parent, slider);
    doc::button(tree, state, parent, REMOVE, "Remove Override Layer", pk::ERR);
}

#[cfg(test)]
mod tests;
