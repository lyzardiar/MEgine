//! Inspector commands and reversible edits for standard Canvas controls.

use crate::canvas_ops::{canvas_ancestor, edit_op, order_key};
pub(crate) use crate::canvas_ops::standard_controls::StandardControl as Kind;
use crate::inspector_canvas_control_actions as shared;
use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasEntityTarget};
use me_scene::{CanvasBindingSlot as Slot, RuntimeCanvasEntityBinding as Binding, SceneOp, SliderDirection, TransactionBatch, UiDropdown, UiScrollbar, UiSlider, UiToggle, UiToggleGroup};

mod bindings;
mod colors;
mod fields;
mod groups;
pub(crate) mod selection;
mod scrollbar;
mod slider;
mod options;

#[cfg(test)]
mod tests;
pub(crate) use bindings::{drop_entity, group_repair_target};
pub(crate) use colors::StandardColor;
pub(crate) use fields::{callback_choice, copy_on_input, edit_field, field_ops, is_field, parameter, valid_draft, value};
pub(crate) use groups::{members, switch_reason};
pub(crate) use scrollbar::{close_picker as close_scrollbar_picker, is_control as is_scrollbar_control,
    keep_picker as keep_scrollbar_picker, order_header as order_scrollbar_header, picker_key as scrollbar_picker_key, scrollbar_binding_issue, scrollbar_rejected_pick};
pub(crate) use slider::{drag_initial, drag_value, value_at};
pub(crate) use options::{PAGE_SIZE, drop_sprite, editable_options, page, set_localization};
use options::option_index;

impl Kind {

    pub fn header(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Slider => ("Fold_UiSlider", "Chk_SliderHeaderInteractable", "Slider", "Menu_UiSlider"),
            Self::Scrollbar => ("Fold_UiScrollbar", "Chk_ScrollbarHeaderInteractable", "Scrollbar", "Menu_UiScrollbar"),
            Self::Toggle => ("Fold_UiToggle", "Chk_ToggleHeaderInteractable", "Toggle", "Menu_UiToggle"),
            Self::ToggleGroup => ("Fold_UiToggleGroup", "Chk_ToggleGroupEnabled", "Toggle Group", "Menu_UiToggleGroup"),
            Self::Dropdown => ("Fold_UiDropdown", "Chk_DropdownHeaderInteractable", "Dropdown", "Menu_UiDropdown"),
        }
    }

    pub fn callback(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Self::Slider => ("Drop_SliderOnChanged", "On Value Changed (Single)"),
            Self::Toggle => ("Drop_ToggleOnChanged", "On Value Changed (Boolean)"),
            Self::Dropdown => ("Drop_DropdownOnChanged", "On Value Changed (Int32)"),
            _ => return None,
        })
    }

    pub fn enabled(self, world: &World, e: Entity) -> Option<bool> {
        Some(match self {
            Self::Slider => world.get::<UiSlider>(e)?.interactable,
            Self::Scrollbar => world.get::<UiScrollbar>(e)?.interactable,
            Self::Toggle => world.get::<UiToggle>(e)?.interactable,
            Self::ToggleGroup => world.get::<UiToggleGroup>(e)?.enabled,
            Self::Dropdown => world.get::<UiDropdown>(e)?.interactable,
        })
    }
}

pub(crate) const DIRECTION_LABELS: [&str; 4] = ["Left To Right", "Right To Left", "Bottom To Top", "Top To Bottom"];
pub(crate) const DIRECTIONS: [SliderDirection; 4] = [SliderDirection::LeftToRight, SliderDirection::RightToLeft, SliderDirection::BottomToTop, SliderDirection::TopToBottom];

pub(crate) const SLOTS: [(Slot, &str, &str, &str); 11] = [
    (Slot::SliderFill, "Slot_SliderFill", "Btn_SliderFillPing", "Btn_SliderFillClear"),
    (Slot::SliderHandle, "Slot_SliderHandle", "Btn_SliderHandlePing", "Btn_SliderHandleClear"),
    (Slot::SliderTargetGraphic, "Slot_SliderTargetGraphic", "Btn_SliderTargetGraphicPing", "Btn_SliderTargetGraphicClear"),
    (Slot::ToggleGroup, "Slot_ToggleGroup", "Btn_ToggleGroupPing", "Btn_ToggleGroupSlotClear"),
    (Slot::ToggleGraphic, "Slot_ToggleGraphic", "Btn_ToggleGraphicPing", "Btn_ToggleGraphicClear"),
    (Slot::ToggleTargetGraphic, "Slot_ToggleTargetGraphic", "Btn_ToggleTargetGraphicPing", "Btn_ToggleTargetGraphicClear"),
    (Slot::DropdownCaptionText, "Slot_DropdownCaptionText", "Btn_DropdownCaptionTextPing", "Btn_DropdownCaptionTextClear"),
    (Slot::DropdownCaptionImage, "Slot_DropdownCaptionImage", "Btn_DropdownCaptionImagePing", "Btn_DropdownCaptionImageClear"),
    (Slot::DropdownTargetGraphic, "Slot_DropdownTargetGraphic", "Btn_DropdownTargetGraphicPing", "Btn_DropdownTargetGraphicClear"),
    (Slot::ScrollbarHandle, "Slot_ScrollbarHandle", "Btn_ScrollbarHandlePing", "Btn_ScrollbarHandleClear"),
    (Slot::ScrollbarScrollRect, "Slot_ScrollbarScrollRect", "Btn_ScrollbarScrollRectPing", "Btn_ScrollbarScrollRectClear"),
];

pub(crate) fn is_check(name: &str) -> bool {
    matches!(name, "Chk_SliderHeaderInteractable" | "Chk_SliderWholeNumbers" | "Chk_ToggleHeaderInteractable" | "Chk_ToggleIsOn"
        | "Chk_ToggleGroupEnabled" | "Chk_ToggleGroupAllowOff" | "Chk_ToggleInvert" | "Chk_DropdownHeaderInteractable" | "Chk_DropdownSyncUseText"
        | "Chk_ScrollbarHeaderInteractable")
        || option_index(name, "Chk_DropdownOptInteractable_").is_some()
}

pub(crate) fn enum_labels(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        "Drop_SliderDirection" => &DIRECTION_LABELS,
        scrollbar::AXIS => &scrollbar::AXIS_LABELS,
        "Drop_SliderOnChanged" => &["None", "Sync Text", "Set Sprite Alpha", "Script Callback", "Set Canvas Group Alpha"],
        "Drop_ToggleOnChanged" => &["None", "Sync Text", "Set Entity Active", "Script Callback", "Set Canvas Group Interactable", "Set Canvas Group Blocks Raycasts"],
        "Drop_DropdownOnChanged" => &["None", "Sync Text", "Script Callback"],
        _ => return None,
    })
}

pub(crate) fn owns_picker(id: &str) -> bool {
    enum_labels(id).is_some() || Kind::ALL.iter().any(|kind| kind.header().3 == id) || SLOTS.iter().any(|(_, field, _, _)| *field == id)
        || id == "Drop_DropdownValue" || option_index(id, "Pick_DropdownOptSprite_").is_some() || option_index(id, "Pick_DropdownOptLocKey_").is_some()
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, id: &str) -> Option<Vec<MenuEntry>> {
    let world = &app.world;
    let owner = state.inspected_entity()?;
    if scrollbar::is_picker(id) && !scrollbar::allows_command(state, world, owner, id) { return Some(Vec::new()); }
    if let Some(labels) = enum_labels(id) {
        return Some(labels.iter().enumerate().map(|(i, name)| {
            let checked = state.inspected_entities().iter().all(|&e| match id {
                scrollbar::AXIS => world.get::<UiScrollbar>(e).is_some_and(|v| v.axis == scrollbar::AXES[i]),
                "Drop_SliderDirection" => world.get::<UiSlider>(e).is_some_and(|v| v.direction == DIRECTIONS[i]),
                _ => callback_choice(world, e, id) == Some(i),
            });
            item_ex(format!("StandardCanvasPick_{id}_{i}"), None, *name, "", true, checked)
        }).collect());
    }
    if let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.header().3 == id && kind.enabled(world, owner).is_some()) {
        use crate::inspector_actions::components;
        let component = crate::state::CompKind::Standard(kind);
        let editable = components::editable(state, owner, component);
        let paste = state.copied_component.as_ref().is_some_and(|(k, _)| *k == component);
        return Some(vec![entry(id, 0, "Reset", editable), entry(id, 1, "Remove Component", editable), MenuEntry::Separator,
            entry(id, 2, "Copy Component", true), entry(id, 3, "Paste Component Values", editable && paste),
            entry(id, 4, "Paste Component As New", components::can_paste_new(state, app))]);
    }
    if let Some(&(slot, _, _, _)) = SLOTS.iter().find(|(_, field, _, _)| *field == id) {
        let selected = scrollbar::slot_index(slot).and_then(|_| slot.binding(world, owner)?.resolve(world));
        let mut entries = paged(state, shared::candidates(world, owner, slot).into_iter().map(|e| {
            item_ex(format!("StandardCanvasPick_{id}_{}", e.to_bits()), None, shared::path(world, e), "", true, selected == Some(e))
        }));
        if entries.is_empty() { entries.push(item_ex("StandardCanvasNoTargets", None, "No valid targets", "", false, false)); }
        return Some(entries);
    }
    options::picker_entries(state, world, owner, id)
}

fn entry(id: &str, index: impl std::fmt::Display, label: &str, enabled: bool) -> MenuEntry {
    item_ex(format!("StandardCanvasPick_{id}_{index}"), None, label, "", enabled, false)
}

fn paged(state: &EditorState, entries: impl Iterator<Item = MenuEntry>) -> Vec<MenuEntry> {
    let page = state.canvas_picker_page;
    let mut entries: Vec<_> = entries.skip(page * 12).take(13).collect();
    if entries.len() == 13 { entries.pop(); entries.push(item("CanvasPickerNext", None, "Next", "")); }
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    entries
}

fn open(state: &mut EditorState, id: &str) {
    state.canvas_picker = Some(id.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
}

pub(crate) fn handle(name: &str, state: &mut EditorState, app: &mut App, owner: Entity) -> bool {
    if state.inspected_entities().len() > 1 && selection::command(name, state, app) { return true; }
    if (scrollbar::is_control(name) || scrollbar::is_field(name)) && !scrollbar::allows_command(state, &app.world, owner, name) { return true; }
    if scrollbar::is_control(name) { scrollbar::focus(state, name); }
    if scrollbar::picker_is_open(state, name) {
        state.close_menus();
        return true;
    }
    for kind in Kind::ALL {
        let (fold, check, _, menu) = kind.header();
        if name == fold {
            if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
            return true;
        }
        if name == check || (kind == Kind::ToggleGroup && name == "Chk_ToggleGroupAllowOff") {
            header_change(state, app, owner, kind, name);
            return true;
        }
        if name == menu { open(state, name); return true; }
    }
    if let Some((id, key)) = name.strip_prefix("StandardCanvasPick_").or_else(|| name.strip_prefix("CanvasPick_")
        .filter(|id| id.starts_with("Pick_DropdownOptSprite_"))).and_then(|name| name.rsplit_once('_')) {
        if scrollbar::is_picker(id) {
            if !scrollbar::picker_is_open(state, id) { return true; }
            state.close_menus();
            if !scrollbar::allows_command(state, &app.world, owner, id) { return true; }
        }
        apply_pick(state, app, owner, id, key);
        return true;
    }
    if is_field(name) {
        if state.numeric_field.as_deref() != Some(name) { shared::start_field(state, app, owner, name); }
        return true;
    }
    if enum_labels(name).is_some() || SLOTS.iter().any(|(_, id, _, _)| *id == name)
        || options::picker_available(&app.world, owner, name) {
        if let Some(&(slot, _, _, _)) = SLOTS.iter().find(|(_, id, _, _)| *id == name) { scrollbar::clear_feedback(state, slot); }
        open(state, name);
        return true;
    }
    if options::handle(name, state, app, owner) { return true; }
    if matches!(name, "Chk_ToggleInvert" | "Chk_DropdownSyncUseText") {
        fields::toggle_parameter(state, app, name);
        return true;
    }
    if state.inspected_entities().len() > 1 { return false; }
    if bindings::handle(name, state, app, owner) { return true; }
    match name {
        "Chk_SliderWholeNumbers" => {
            if let Some(mut value) = app.world.get::<UiSlider>(owner).cloned() {
                value.whole_numbers = !value.whole_numbers;
                let ops = slider::value_ops(&app.world, owner, value);
                commit(state, app, "Edit Slider Range", ops);
            }
        }
        "Chk_ToggleIsOn" => groups::switch(state, app, owner),
        _ => return false,
    }
    true
}

fn header_change(state: &mut EditorState, app: &mut App, e: Entity, kind: Kind, name: &str) {
    let world = &app.world;
    let edit = match kind {
        Kind::Slider => world.get::<UiSlider>(e).cloned().map(|mut value| { value.interactable = !value.interactable; Edit::Slider(Some(value)) }),
        Kind::Scrollbar => world.get::<UiScrollbar>(e).copied().map(|mut value| { value.interactable = !value.interactable; Edit::Scrollbar(Some(value)) }),
        Kind::Toggle => world.get::<UiToggle>(e).cloned().map(|mut value| { value.interactable = !value.interactable; Edit::Toggle(Some(value)) }),
        Kind::Dropdown => world.get::<UiDropdown>(e).cloned().map(|mut value| { value.interactable = !value.interactable; Edit::Dropdown(Some(value)) }),
        Kind::ToggleGroup => {
            if let Some(mut value) = world.get::<UiToggleGroup>(e).copied() {
                if name == "Chk_ToggleGroupAllowOff" { value.allow_switch_off = !value.allow_switch_off; } else { value.enabled = !value.enabled; }
                let ops = groups::group_ops(app, e, value);
                commit(state, app, "Edit Toggle Group", ops);
            }
            return;
        }
    };
    if let Some(edit) = edit { commit(state, app, "Change Control Interactable", vec![edit_op(e, edit)]); }
}

fn apply_pick(state: &mut EditorState, app: &mut App, owner: Entity, id: &str, key: &str) {
    if options::apply_pick(state, app, owner, id, key) { return; }
    if let Some(kind) = Kind::ALL.into_iter().find(|k| k.callback().is_some_and(|(name, _)| name == id)) {
        if let Ok(index) = key.parse::<usize>() && enum_labels(id).is_some_and(|labels| index < labels.len())
            && selection::editable(state, app, kind) {
            let ops = state.inspected_entities().iter().filter_map(|&e| fields::callback_edit(&app.world, e, id, index).map(|edit| edit_op(e, edit))).collect();
            commit(state, app, "Change Value Callback", ops);
        }
        return;
    }
    if state.inspected_entities().len() > 1 {
        if let Ok(index) = key.parse() { selection::pick(state, app, id, index); }
        return;
    }
    if let Some(&(slot, _, _, _)) = SLOTS.iter().find(|(_, field, _, _)| *field == id) {
        if let Some(target) = key.parse().ok().and_then(Entity::try_from_bits) { bindings::bind(state, app, owner, slot, Some(target)); }
        else if scrollbar::slot_index(slot).is_some() { scrollbar::binding_feedback(state, owner, slot, "Target is no longer available. Pick another target.".into()); }
        return;
    }
    let Ok(index) = key.parse::<usize>() else { return; };
    if let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.header().3 == id && kind.enabled(&app.world, owner).is_some()) {
        let Some(&command) = ["CompCtx_Reset", "CompCtx_Remove", "CompCtx_Copy", "CompCtx_Paste", "CompCtx_PasteNew"].get(index) else { return; };
        state.context_comp = Some(crate::state::CompKind::Standard(kind));
        crate::inspector_actions::components::context(command, state, app, owner);
        return;
    }
    if id == "Drop_SliderDirection" {
        if let Some(&direction) = DIRECTIONS.get(index) && let Some(mut value) = app.world.get::<UiSlider>(owner).cloned()
            && value.direction != direction {
            value.direction = direction;
            let ops = slider::direction_ops(&app.world, owner, value);
            commit(state, app, "Change Slider Direction", ops);
        }
        return;
    }
    if id == scrollbar::AXIS {
        if let Some(&axis) = scrollbar::AXES.get(index) && let Some(mut value) = app.world.get::<UiScrollbar>(owner).copied() {
            value.axis = axis;
            commit(state, app, "Change Scrollbar Axis", scrollbar::axis_ops(&app.world, owner, value));
        }
        return;
    }
}

fn commit(state: &mut EditorState, app: &mut App, label: &str, ops: Vec<SceneOp>) -> bool {
    if ops.is_empty() || state.is_playing || state.is_paused { return false; }
    if ops.iter().any(|op| match op {
        SceneOp::SetCanvasComponent { entity_bits, .. } => state.locked_entities.contains(entity_bits),
        SceneOp::BindCanvasControl { owner: CanvasEntityTarget::Existing(e), .. } => state.locked_entities.contains(&e.to_bits()),
        _ => false,
    }) {
        state.status_message = "A control or linked object is locked".into();
        return false;
    }
    if state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_none() { return false; }
    state.status_message = label.into();
    true
}
