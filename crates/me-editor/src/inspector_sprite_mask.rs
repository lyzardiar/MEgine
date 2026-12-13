//! World Sprite Mask authoring commands and Inspector-local cutoff drafts.

use crate::{canvas_ops::edit_components, menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::Entity;
use me_render::{SORTING_LAYERS_2D, SpriteMask2D, SpriteMaskInteraction, SpriteRenderer};
use me_scene::CanvasComponentEdit as Edit;
use me_ui::UiRect;
use std::cell::Cell;

mod ui;
pub(crate) use ui::{build, interaction};

pub(crate) const CREATE: &str = "CreateSpriteMaskBtn";
const ADD: &str = "AddComp_SpriteMask2D";
pub(crate) const FOLD: &str = "Fold_SpriteMask2D";
const MENU: &str = "SpriteMask2D_Menu";
const REMOVE: &str = "RemoveComp_SpriteMask2D";
const ENABLED: &str = "SpriteMask2D_Enabled";
const SOURCE: &str = "SpriteMask2D_Source";
pub(crate) const CUTOFF: &str = "SpriteMask2D_Cutoff";
const CUTOFF_VALUE: &str = "SpriteMask2D_CutoffValue";
const FLIP_X: &str = "SpriteMask2D_FlipX";
const FLIP_Y: &str = "SpriteMask2D_FlipY";
const RANGE: &str = "SpriteMask2D_Range";
const LOWER_LAYER: &str = "SpriteMask2D_LowerLayer";
const LOWER_ORDER: &str = "SpriteMask2D_LowerOrder";
const UPPER_LAYER: &str = "SpriteMask2D_UpperLayer";
const UPPER_ORDER: &str = "SpriteMask2D_UpperOrder";
const SWAP: &str = "SpriteMask2D_SwapBounds";
const INTERACTION: &str = "SpriteMask2D_Interaction";
pub(crate) const ICON: char = crate::inspector_2d::inspector_ui_mask_actions::SCAN;
const PICKERS: [&str; 5] = [SOURCE, LOWER_LAYER, UPPER_LAYER, INTERACTION, MENU];
const MODES: [(SpriteMaskInteraction, &str, &str); 3] = [(SpriteMaskInteraction::None, "None", "None"),
    (SpriteMaskInteraction::VisibleInside, "VisibleInside", "Visible Inside"), (SpriteMaskInteraction::VisibleOutside, "VisibleOutside", "Visible Outside")];

#[cfg(test)]
#[path = "inspector_sprite_mask/source_menu_tests.rs"]
mod source_menu_tests;

#[derive(Default)]
pub(crate) struct EditorUi {
    drag: Cell<Option<CutoffDrag>>,
    number_owner: Option<Entity>,
    picker_owner: Option<Entity>,
}

fn editable(state: &EditorState, owner: Entity) -> bool {
    !state.is_playing && !state.locked_entities.contains(&owner.to_bits())
}

pub(crate) fn add_entry(state: &EditorState, app: &App, owner: Option<Entity>, enabled: bool) -> MenuEntry {
    let added = owner.is_some_and(|entity| app.world.get::<SpriteMask2D>(entity).is_some());
    let reason = if state.is_playing { "Read-only while playing" } else if added { "Already added" } else { "" };
    item_ex(ADD, Some(ICON), "Sprite Mask", reason, enabled && !added && owner.is_some_and(|entity| editable(state, entity)), false)
}

fn edit_mask(state: &mut EditorState, app: &mut App, owner: Entity, label: &str, change: impl FnOnce(&mut SpriteMask2D)) {
    let Some(before) = app.world.get::<SpriteMask2D>(owner) else { return };
    let mut value = before.clone();
    change(&mut value);
    // Compare the authored cutoff separately so an unchanged NaN does not manufacture history.
    let cutoff = std::mem::replace(&mut value.alpha_cutoff, 0.0);
    let changed_cutoff = cutoff != before.alpha_cutoff && cutoff.to_bits() != before.alpha_cutoff.to_bits();
    if changed_cutoff || value != (SpriteMask2D { alpha_cutoff: 0.0, ..before.clone() }) {
        value.alpha_cutoff = cutoff;
        edit_components(state, app, owner, label, [Edit::SpriteMask2D(Some(value))]);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CutoffDrag { owner: Entity, bounds: UiRect, original: u32, value: f32 }

impl CutoffDrag {
    pub(crate) fn begin(state: &EditorState, app: &App, bounds: UiRect) -> bool {
        let Some(owner) = state.inspected_entity().filter(|&entity| editable(state, entity)) else { return false };
        let Some(mask) = app.world.get::<SpriteMask2D>(owner) else { return false };
        state.canvas_controls.sprite_mask.drag.set(Some(Self { owner, bounds, original: mask.alpha_cutoff.to_bits(), value: mask.effective_cutoff().0 }));
        true
    }

    pub(crate) fn update(state: &EditorState, app: &App, x: f32) {
        Self::cancel_if_stale(state, app);
        if let Some(mut drag) = state.canvas_controls.sprite_mask.drag.get() {
            drag.value = ((x - drag.bounds.x) / drag.bounds.width.max(1.0)).clamp(0.0, 1.0);
            state.canvas_controls.sprite_mask.drag.set(Some(drag));
        }
    }

    pub(crate) fn finish(state: &mut EditorState, app: &mut App, x: f32, save: bool) {
        if save { Self::update(state, app, x); }
        if let Some(drag) = state.canvas_controls.sprite_mask.drag.take() && save {
            edit_mask(state, app, drag.owner, "Edit Sprite Mask Cutoff", |mask| mask.alpha_cutoff = drag.value);
        }
    }

    pub(crate) fn cancel(state: &EditorState) -> bool { state.canvas_controls.sprite_mask.drag.take().is_some() }

    pub(crate) fn cancel_if_stale(state: &EditorState, app: &App) {
        if state.canvas_controls.sprite_mask.drag.get().is_some_and(|drag| state.inspected_entity() != Some(drag.owner) || !editable(state, drag.owner)
            || app.world.get::<SpriteMask2D>(drag.owner).is_none_or(|mask| mask.alpha_cutoff.to_bits() != drag.original)) { Self::cancel(state); }
    }
}

fn number_field(id: &str) -> bool { matches!(id, CUTOFF_VALUE | LOWER_ORDER | UPPER_ORDER) }

fn valid_number(id: &str, draft: &str) -> bool {
    if id == CUTOFF_VALUE { super::inspector_2d::inspector_ui_mask_actions::parse_cutoff(draft).is_some() }
    else { draft.trim().parse::<i32>().is_ok() }
}

pub(crate) fn cancel_number(state: &mut EditorState) -> bool {
    state.canvas_controls.sprite_mask.number_owner = None;
    if state.focused_input != FocusedInput::InspectorCanvas || !state.numeric_field.as_deref().is_some_and(number_field) { return false; }
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    true
}

pub(crate) fn keep_number_focus(state: &EditorState, id: &str) -> bool {
    number_field(id) && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(id)
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    if !number_field(id) { return false; }
    let Some(owner) = state.canvas_controls.sprite_mask.number_owner.take().filter(|&owner| state.inspected_entity() == Some(owner) && editable(state, owner)) else { return true };
    let draft = state.numeric_draft.trim();
    if id == CUTOFF_VALUE {
        if let Some(value) = super::inspector_2d::inspector_ui_mask_actions::parse_cutoff(draft) {
            edit_mask(state, app, owner, "Edit Sprite Mask Cutoff", |mask| mask.alpha_cutoff = value);
        }
    } else if let Ok(value) = draft.parse::<i32>() && app.world.get::<SpriteMask2D>(owner).is_some_and(|mask| mask.range_enabled) {
        edit_mask(state, app, owner, "Edit Sprite Mask Order", |mask| {
            if id == LOWER_ORDER { mask.lower.order_in_layer = value; } else { mask.upper.order_in_layer = value; }
        });
    }
    true
}

fn picker_active(state: &EditorState, id: &str) -> bool {
    PICKERS.contains(&id) && state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id)
        && state.canvas_controls.sprite_mask.picker_owner.is_some_and(|owner| state.inspected_entity() == Some(owner) && editable(state, owner))
}

pub(crate) fn cancel_authoring(state: &mut EditorState) {
    CutoffDrag::cancel(state);
    cancel_number(state);
    if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().is_some_and(|id| PICKERS.contains(&id)) { state.close_menus(); }
    state.canvas_controls.sprite_mask.picker_owner = None;
}

fn picked(name: &str) -> Option<(&str, &str)> {
    name.strip_prefix("CanvasPick_").and_then(|name| name.rsplit_once('_')).filter(|(id, _)| PICKERS.contains(id))
}

pub(crate) fn keep_menu(state: &EditorState, name: &str) -> bool {
    name == ADD && state.open_menu == OpenMenu::Component || state.canvas_picker.as_deref().is_some_and(|id| picker_active(state, id)
        && (name == REMOVE || picked(name).is_some() || matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious")))
}

pub(crate) fn picker_entries(state: &EditorState, id: &str) -> Option<Vec<MenuEntry>> {
    if !PICKERS.contains(&id) { return None; }
    if !picker_active(state, id) { return Some(Vec::new()); }
    let option = |value: &str, label: &str| item(format!("CanvasPick_{id}_{value}"), None, label, "");
    Some(match id {
        MENU => vec![item(REMOVE, None, "Remove Component", "")],
        INTERACTION => MODES.iter().map(|(_, key, label)| option(key, label)).collect(),
        LOWER_LAYER | UPPER_LAYER => SORTING_LAYERS_2D.iter().map(|(name, _)| option(name, name)).collect(),
        SOURCE => {
            let choices = crate::inspector_2d_actions::sprite_choices(state);
            let page = state.canvas_picker_page.min(choices.len().saturating_sub(1) / 16);
            let mut entries = vec![option("none", "None")];
            entries.extend(choices.iter().skip(page * 16).take(16).map(|(index, slice, label)| option(&format!("{index}-{slice}"), label)));
            if (page + 1) * 16 < choices.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
            if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            entries
        }
        _ => Vec::new(),
    })
}

fn bind_source(state: &mut EditorState, app: &mut App, owner: Entity, value: &str) {
    if app.world.get::<SpriteMask2D>(owner).is_none() { return; }
    if value == "none" {
        edit_mask(state, app, owner, "Clear Sprite Mask Source", |mask| (mask.sprite_guid, mask.sprite_path, mask.sprite_slice_id) = (None, String::new(), 0));
        return;
    }
    let Some((index, slice)) = value.split_once('-').and_then(|(index, slice)| Some((index.parse::<usize>().ok()?, slice.parse::<u32>().ok()?))) else { return };
    let Some(path) = state.asset_index.get(index).filter(|entry| !entry.is_dir && crate::canvas_ops::image_asset(&entry.path)).map(|entry| &entry.path) else { return };
    let relative = state.rel_path(path);
    let Ok((w, h)) = image::image_dimensions(path) else { return };
    let meta = if slice == 0 { AssetMeta::load_or_create(path, &relative, ImporterKind::Sprite) } else { AssetMeta::read(path, &relative, ImporterKind::Sprite) };
    let Ok(meta) = meta else { return };
    if meta.importer != ImporterKind::Sprite || meta.sprite.region([w, h], slice).is_err() { return; }
    edit_mask(state, app, owner, "Bind Sprite Mask Source", |mask| (mask.sprite_guid, mask.sprite_path, mask.sprite_slice_id) = (Some(meta.guid), relative, slice));
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == CREATE {
        if !state.is_playing {
            let position = state.scene_ctx_point_2d.take();
            state.create_canvas_object(app, "Sprite Mask", None, position, None);
            state.canvas_fields_folded.remove(FOLD);
        }
        return true;
    }
    let selection = picked(name);
    if !PICKERS.contains(&name) && !number_field(name) && !matches!(name, ADD | REMOVE | ENABLED | FLIP_X | FLIP_Y | RANGE | SWAP | CUTOFF) && selection.is_none() { return false; }
    let owner = if name == ADD && state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    let Some(owner) = owner.filter(|&owner| editable(state, owner)) else { return true };
    if name == ADD {
        state.close_menus();
        if app.world.get_entity(owner).is_ok() && app.world.get::<SpriteMask2D>(owner).is_none() {
            edit_components(state, app, owner, "Add Sprite Mask", [Edit::SpriteMask2D(Some(SpriteMask2D::default()))]);
            state.canvas_fields_folded.remove(FOLD);
        }
        return true;
    }
    if let Some((id, value)) = selection {
        if picker_active(state, id) && (id != SOURCE || picker_entries(state, id).is_some_and(|rows|
            rows.iter().any(|row| matches!(row, MenuEntry::Item { id, enabled: true, .. } if id == name))))
        {
            apply_pick(state, app, owner, id, value);
            state.close_menus();
        }
        return true;
    }
    if name == INTERACTION {
        if app.world.get::<SpriteRenderer>(owner).is_some() { open_picker(state, owner, name); }
        return true;
    }
    let Some(mask) = app.world.get::<SpriteMask2D>(owner) else { return true };
    match name {
        SOURCE | MENU => open_picker(state, owner, name),
        LOWER_LAYER | UPPER_LAYER if mask.range_enabled => open_picker(state, owner, name),
        CUTOFF_VALUE | LOWER_ORDER | UPPER_ORDER if name == CUTOFF_VALUE || mask.range_enabled => {
            if !keep_number_focus(state, name) {
                state.numeric_draft = match name { LOWER_ORDER => mask.lower.order_in_layer.to_string(), UPPER_ORDER => mask.upper.order_in_layer.to_string(), _ => mask.alpha_cutoff.to_string() };
                state.canvas_controls.sprite_mask.number_owner = Some(owner);
                state.numeric_field = Some(name.into());
                state.canvas_replace_draft = true;
                state.focused_input = FocusedInput::InspectorCanvas;
                state.focus_panel = FocusPanel::Inspector;
            }
        }
        REMOVE if picker_active(state, MENU) => { state.close_menus(); edit_components(state, app, owner, "Remove Sprite Mask", [Edit::SpriteMask2D(None)]); }
        ENABLED => edit_mask(state, app, owner, "Toggle Sprite Mask", |mask| mask.enabled = !mask.enabled),
        FLIP_X => edit_mask(state, app, owner, "Flip Sprite Mask X", |mask| mask.flip_x = !mask.flip_x),
        FLIP_Y => edit_mask(state, app, owner, "Flip Sprite Mask Y", |mask| mask.flip_y = !mask.flip_y),
        RANGE => edit_mask(state, app, owner, "Toggle Sprite Mask Range", |mask| mask.range_enabled = !mask.range_enabled),
        SWAP if mask.range_enabled => edit_mask(state, app, owner, "Swap Sprite Mask Bounds", |mask| std::mem::swap(&mut mask.lower, &mut mask.upper)),
        _ => {}
    }
    true
}

fn open_picker(state: &mut EditorState, owner: Entity, id: &str) {
    state.canvas_controls.sprite_mask.picker_owner = Some(owner);
    state.canvas_picker = Some(id.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
    state.focus_panel = FocusPanel::Inspector;
}

fn apply_pick(state: &mut EditorState, app: &mut App, owner: Entity, id: &str, value: &str) {
    match id {
        SOURCE => bind_source(state, app, owner, value),
        LOWER_LAYER | UPPER_LAYER if SORTING_LAYERS_2D.iter().any(|(name, _)| *name == value)
            && app.world.get::<SpriteMask2D>(owner).is_some_and(|mask| mask.range_enabled) => {
            edit_mask(state, app, owner, "Edit Sprite Mask Sorting Layer", |mask| {
                let bound = if id == LOWER_LAYER { &mut mask.lower } else { &mut mask.upper };
                bound.sorting_layer = value.into();
            });
        }
        INTERACTION => {
            if let Some(&(mode, _, _)) = MODES.iter().find(|(_, key, _)| *key == value)
                && let Some(mut sprite) = app.world.get::<SpriteRenderer>(owner).cloned() && sprite.mask_interaction != mode {
                sprite.mask_interaction = mode;
                edit_components(state, app, owner, "Edit Sprite Mask Interaction", [Edit::Sprite(Some(sprite))]);
            }
        }
        _ => {}
    }
}
