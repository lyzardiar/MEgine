//! Shared Tilemap style fields for the inspected selection.

use super::*;
use crate::{inspector_actions::components, inspector_2d_actions::world_sorting_layer_entries, menu_engine::MenuEntry, state::FocusPanel};
use std::cell::RefCell;

const ENABLED: &str = "MultiTilemapEnabled";
pub(super) const LAYER: &str = "MultiTilemapSortingLayerPickBtn";
pub(super) const LAYER_OPTION: &str = "CanvasPick_MultiTilemapSortingLayerPickBtn_";
const ORDER: &str = "MultiTilemapOrder";
const EDIT_ORDER: &str = "CanvasEdit_MultiTilemapOrder";
const MIXED: &str = "—";

type Styles = Vec<(Entity, TilemapStyle)>;

#[derive(Default)]
pub(crate) struct Inspector {
    layout: RefCell<Styles>,
    picker: Option<Styles>,
    order: Option<Styles>,
}

fn styles(state: &EditorState, app: &App) -> Option<Styles> {
    let targets = state.inspected_entities();
    if targets.len() < 2 { return None; }
    targets.iter().map(|&entity| Some((entity, TilemapStyle::from(app.world.get::<Tilemap>(entity)?)))).collect()
}

fn common<T: PartialEq>(styles: &Styles, read: impl Fn(&TilemapStyle) -> T) -> Option<T> {
    let first = read(&styles.first()?.1);
    styles.iter().skip(1).all(|(_, style)| read(style) == first).then_some(first)
}

fn order_text(styles: &Styles) -> String {
    common(styles, |style| style.order_in_layer).map_or_else(|| MIXED.into(), |value| value.to_string())
}

fn blocked(state: &EditorState, app: &App) -> Option<&'static str> {
    state.inspected_entities().iter().map(|&owner| components::blocked(state, app, owner)).find(|reason| !reason.is_empty())
}

fn validate(state: &EditorState, app: &App, before: &Styles) -> Result<(), &'static str> {
    if let Some(reason) = blocked(state, app) { return Err(reason); }
    if styles(state, app).as_ref() != Some(before) { return Err("Tilemap selection or style changed. Open the control again."); }
    Ok(())
}

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    let mut layout = state.tilemap_inspector.layout.borrow_mut();
    *layout = styles(state, app).unwrap_or_default();
    if layout.is_empty() { return; }

    let reason = blocked(state, app);
    let open = !state.canvas_fields_folded.contains(TILEMAP_FOLD);
    let check = component_header_checkable(tree, state, parent, TILEMAP_FOLD, ENABLED, common(&layout, |style| style.enabled), Some((ic::LAYERS, pk::IC_CANVAS)), "Tilemap", open, "");
    if reason.is_some() { crate::insp_widgets::disable_checkbox(tree, check); }
    if !open { return; }

    let body = section_body(tree, "Fold_TilemapBody");
    tree.add_child(parent, body);
    crate::insp_widgets::compact_inspector_section(tree, body, width);
    let layer = common(&layout, |style| style.sorting_layer.clone());
    let layer = layer.as_deref().unwrap_or(MIXED);
    let order = order_text(&layout);
    let (_, row) = property_rows(tree, body, "MultiTilemapSortingLayerRow", "Sorting Layer", 86.0, 5.0);
    if reason.is_some() {
        label(tree, row, "MultiTilemapSortingLayerValue", layer, pk::MUTED);
    } else {
        let picker = picker_field(tree, state, LAYER, None, layer, picked(state));
        tree.add_child(row, picker);
    }
    let (_, row) = property_rows(tree, body, "MultiTilemapOrderRow", "Order in Layer", 72.0, 5.0);
    if let Some(reason) = reason {
        label(tree, row, "MultiTilemapOrderValue", &order, pk::MUTED);
        summary(tree, body, "MultiTilemapReadOnly", reason, width, pk::MUTED);
    } else {
        field_in_row(tree, state, row, ORDER, &order, 24.0);
    }
}

pub(super) fn picked(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(LAYER)
}

pub(super) fn keep_picker(state: &EditorState, name: &str) -> bool {
    picked(state) && (name == LAYER || name.starts_with(LAYER_OPTION))
}

pub(super) fn picker_entries(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    let Some(before) = state.tilemap_inspector.picker.as_ref().filter(|before| picked(state) && validate(state, app, before).is_ok()) else { return Vec::new(); };
    let layer = common(before, |style| style.sorting_layer.clone());
    world_sorting_layer_entries(LAYER_OPTION, layer.as_deref())
}

fn reject(state: &mut EditorState, reason: &'static str) {
    state.status_message = reason.into();
    state.log("WARN", reason);
}

fn commit(state: &mut EditorState, app: &mut App, before: Styles, change: impl Fn(&mut TilemapStyle)) {
    if let Err(reason) = validate(state, app, &before) { return reject(state, reason); }
    let ops: Vec<_> = before.into_iter().filter_map(|(entity, initial)| {
        let mut style = initial.clone();
        change(&mut style);
        (style != initial).then_some(SceneOp::SetTilemapStyle { entity_bits: entity.to_bits(), style })
    }).collect();
    if ops.is_empty() { return; }
    if state.commit_tx(app, TransactionBatch { label: "Edit Tilemap".into(), ops }).is_none() {
        reject(state, "Tilemap edit rejected");
        return;
    }
    *state.tilemap_inspector.layout.borrow_mut() = styles(state, app).unwrap_or_default();
    tile_palette::sync(state, app);
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(option) = name.strip_prefix(LAYER_OPTION) {
        if !picked(state) { return true; }
        let before = state.tilemap_inspector.picker.take();
        state.close_menus();
        if let Some(before) = before && let Some(layer) = option.parse::<usize>().ok().and_then(|index| SORTING_LAYERS.get(index)) {
            commit(state, app, before, |style| style.sorting_layer = (*layer).into());
        }
        return true;
    }
    if !matches!(name, ENABLED | LAYER | EDIT_ORDER) { return false; }
    if name == LAYER && picked(state) {
        state.tilemap_inspector.picker = None;
        state.close_menus();
        return true;
    }
    let before = state.tilemap_inspector.layout.borrow().clone();
    if let Err(reason) = validate(state, app, &before) {
        reject(state, reason);
        return true;
    }
    state.focus_panel = FocusPanel::Inspector;
    match name {
        ENABLED => {
            let enable = common(&before, |style| style.enabled) != Some(true);
            commit(state, app, before, |style| style.enabled = enable);
        }
        LAYER => {
            let layer = common(&before, |style| style.sorting_layer.clone());
            state.hovered = layer.as_deref().and_then(|layer| SORTING_LAYERS.iter().position(|&name| name == layer))
                .map_or_else(|| LAYER.into(), |index| format!("{LAYER_OPTION}{index}"));
            state.tilemap_inspector.picker = Some(before);
            state.canvas_picker = Some(LAYER.into());
            state.open_menu = OpenMenu::CanvasPicker;
        }
        EDIT_ORDER => {
            state.numeric_draft = order_text(&before);
            state.tilemap_inspector.order = Some(before);
            state.numeric_field = Some(ORDER.into());
            state.focused_input = FocusedInput::InspectorCanvas;
            state.canvas_replace_draft = true;
        }
        _ => {}
    }
    true
}

pub(super) fn commit_field(state: &mut EditorState, app: &mut App) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas || state.numeric_field.as_deref() != Some(ORDER) { return false; }
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    let replacing = std::mem::take(&mut state.canvas_replace_draft);
    state.ime_preedit.clear();
    let Some(before) = state.tilemap_inspector.order.take() else { return true; };
    if replacing && state.numeric_draft == order_text(&before) { return true; }
    match state.numeric_draft.trim().parse::<i32>() {
        Ok(order) => commit(state, app, before, |style| style.order_in_layer = order),
        Err(_) => {
            state.script_ui.flash = Some((EDIT_ORDER.into(), std::time::Instant::now()));
            reject(state, "Order in Layer requires a 32-bit integer");
        }
    }
    true
}

#[cfg(test)]
mod tests;
