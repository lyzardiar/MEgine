//! Canvas layout authoring commands and reversible author changes.

use crate::canvas_ops::{edit_components, edit_op};
use crate::inspector_actions::multi_components::{self as components, Value};
use crate::state::CompKind as Kind;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use me_scene::transaction::{CanvasComponentEdit as Edit, TransactionBatch};
use me_scene::{GridConstraint, GridLayout, GridStartAxis, GridStartCorner, LayoutAlignment, LayoutGroupKind, LinearLayout, RectTransform, UiCanvas, UiLayoutElement, UiLayoutGroup};
use me_ui::rect_layout::CanvasRect;
use me_ui_bridge::{CanvasFrame, CanvasRuntime};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub(crate) mod content_fit;
pub(crate) mod aspect;
mod commands;
pub(crate) use commands::{allows_rect_field, handle_command};

pub(crate) const GROUP_FOLD: &str = "Fold_LayoutGroup";
pub(crate) const ELEMENT_FOLD: &str = "Fold_LayoutElement";
pub(crate) const GROUP_MENU: &str = "CompMenu_LayoutGroup";
pub(crate) const ELEMENT_MENU: &str = "CompMenu_LayoutElement";

pub(crate) const GROUP_PICKERS: [&str; 4] = ["LayoutKindPickBtn", "LayoutStartCornerPickBtn", "LayoutStartAxisPickBtn", "LayoutConstraintPickBtn"];
pub(crate) const KINDS: [&str; 3] = ["Horizontal", "Vertical", "Grid"];
pub(crate) const CORNERS: [&str; 4] = ["Upper Left", "Upper Right", "Lower Left", "Lower Right"];
pub(crate) const AXES: [&str; 2] = ["Horizontal", "Vertical"];
pub(crate) const CONSTRAINTS: [&str; 3] = ["Flexible", "Fixed Column Count", "Fixed Row Count"];
pub(crate) const ALIGNMENTS: [(LayoutAlignment, &str); 9] = [
    (LayoutAlignment::UpperLeft, "Upper Left"), (LayoutAlignment::UpperCenter, "Upper Center"), (LayoutAlignment::UpperRight, "Upper Right"),
    (LayoutAlignment::MiddleLeft, "Middle Left"), (LayoutAlignment::MiddleCenter, "Middle Center"), (LayoutAlignment::MiddleRight, "Middle Right"),
    (LayoutAlignment::LowerLeft, "Lower Left"), (LayoutAlignment::LowerCenter, "Lower Center"), (LayoutAlignment::LowerRight, "Lower Right"),
];
pub(crate) const OVERRIDES: [[(&str, &str); 2]; 3] = [
    [("LayoutMinW", "LayoutElemMinWToggle"), ("LayoutMinH", "LayoutElemMinHToggle")],
    [("LayoutPrefW", "LayoutElemPrefWToggle"), ("LayoutPrefH", "LayoutElemPrefHToggle")],
    [("LayoutFlexW", "LayoutElemFlexWToggle"), ("LayoutFlexH", "LayoutElemFlexHToggle")],
];

#[derive(Clone, Copy, Default)]
struct KindDraft {
    linear: Option<LinearLayout>,
    grid: Option<GridLayout>,
}

#[derive(Default)]
pub(crate) struct LayoutInspector {
    drafts: HashMap<Entity, KindDraft>,
    clamp: Option<(Entity, bool, &'static str, Instant)>,
    aspect_picker_owner: Option<Box<[Entity]>>,
    aspect_ratio_owner: Option<Box<[Entity]>>,
}

impl LayoutInspector {
    pub(crate) fn clamp_hint(&self, entity: Entity, element: bool) -> Option<&'static str> {
        let (target, for_element, message, until) = self.clamp?;
        (entity == target && element == for_element && Instant::now() < until).then_some(message)
    }
}

pub(crate) fn kind_index(kind: LayoutGroupKind) -> usize {
    match kind { LayoutGroupKind::Horizontal(_) => 0, LayoutGroupKind::Vertical(_) => 1, LayoutGroupKind::Grid(_) => 2 }
}

pub(crate) fn kind_named(name: &str) -> Option<LayoutGroupKind> {
    Some(match name {
        "HBox" | "LayoutHorizontal" => LayoutGroupKind::Horizontal(LinearLayout::default()),
        "VBox" | "LayoutVertical" => LayoutGroupKind::Vertical(LinearLayout::default()),
        "Grid" | "LayoutGrid" => LayoutGroupKind::Grid(GridLayout::default()),
        _ => return None,
    })
}

pub(crate) fn frame(world: &World) -> Option<&CanvasFrame> {
    Some(world.get_resource::<CanvasRuntime>()?.frame())
}

pub(crate) fn driven_parent(app: &App, entity: Entity) -> Option<(Entity, UiLayoutGroup)> {
    let world = &app.world;
    if world.get::<RectTransform>(entity).is_none() || world.get::<UiCanvas>(entity).is_some()
        || world.get::<UiLayoutElement>(entity).is_some_and(|element| element.ignore_layout)
        || !EditorState::is_entity_active(app, entity) {
        return None;
    }
    let parent = world.get::<ParentEntity>(entity)?.0;
    let group = *world.get::<UiLayoutGroup>(parent)?;
    group.enabled.then_some((parent, group))
}

pub(crate) fn picker_entries(picker: &str) -> Option<&'static [&'static str]> {
    Some(match picker {
        "LayoutKindPickBtn" => &KINDS,
        "LayoutStartCornerPickBtn" => &CORNERS,
        "LayoutStartAxisPickBtn" => &AXES,
        "LayoutConstraintPickBtn" => &CONSTRAINTS,
        key if content_fit::PICKERS.contains(&key) => &content_fit::MODES,
        _ => return None,
    })
}

pub(crate) fn owns_component_menu(anchor: &str) -> bool {
    matches!(anchor, GROUP_MENU | ELEMENT_MENU | aspect::MENU | content_fit::MENU)
}

pub(crate) fn context_entries(state: &EditorState, app: &App) -> Option<Vec<MenuEntry>> {
    use me_ui::icons::lucide as ic;
    let &[entity] = state.inspected_entities() else { return None };
    let (reset, remove) = match state.context_comp? {
        Kind::LayoutGroup => ("LayoutMenu_Reset", "LayoutMenu_Remove"),
        Kind::LayoutElement => ("LayoutElemMenu_Reset", "LayoutElemMenu_Remove"),
        Kind::ContentSizeFitter => ("FitterMenu_Reset", "FitterMenu_Remove"),
        Kind::AspectRatioFitter => ("CompCtx_Reset", aspect::REMOVE),
        _ => return None,
    };
    let mut entries = crate::context_menus::build_component_context_menu(state, app);
    for entry in &mut entries {
        if let MenuEntry::Item { id, .. } = entry {
            if id == "CompCtx_Reset" { *id = reset.into(); }
            if id == "CompCtx_Remove" { *id = remove.into(); }
        }
    }
    match state.context_comp? {
        Kind::LayoutGroup => entries.insert(1, item_ex("LayoutMenu_BakeToRects", Some(ic::LAYOUT_GRID), "Bake Current Layout to Children & Disable", "",
            commands::can_bake(state, app, entity), false)),
        Kind::ContentSizeFitter => entries.insert(1, item_ex(content_fit::BAKE, Some(ic::MAXIMIZE_2), "Bake Fitted Size to RectTransform & Disable", "",
            components::editable(state, entity, Kind::ContentSizeFitter) && content_fit::can_bake(&app.world, entity), false)),
        _ => {}
    }
    Some(entries)
}

fn set_element(state: &mut EditorState, app: &mut App, entity: Entity, element: Option<UiLayoutElement>) {
    if app.world.get::<UiLayoutElement>(entity).copied() != element {
        edit_components(state, app, entity, "Edit Layout Element", [Edit::LayoutElement(element)]);
    }
}

pub(crate) fn default_kind(index: usize) -> LayoutGroupKind {
    match index {
        0 => LayoutGroupKind::Horizontal(Default::default()),
        1 => LayoutGroupKind::Vertical(Default::default()),
        _ => LayoutGroupKind::Grid(Default::default()),
    }
}

pub(crate) fn switch_kind(state: &mut EditorState, app: &mut App, targets: &[Entity], kind: LayoutGroupKind) {
    let mut values = Vec::with_capacity(targets.len());
    let mut drafts = Vec::new();
    for &e in targets {
        if !components::editable(state, e, Kind::LayoutGroup) || app.world.get::<RectTransform>(e).is_none() { return; }
        let Some(mut group) = app.world.get::<UiLayoutGroup>(e).copied() else { return };
        if kind_index(group.kind) == kind_index(kind) { continue; }
        let mut draft = state.layout_inspector.drafts.get(&e).copied().unwrap_or_default();
        match group.kind {
            LayoutGroupKind::Horizontal(value) | LayoutGroupKind::Vertical(value) => draft.linear = Some(value),
            LayoutGroupKind::Grid(value) => draft.grid = Some(value),
        }
        group.kind = match kind {
            LayoutGroupKind::Horizontal(value) => LayoutGroupKind::Horizontal(draft.linear.unwrap_or(value)),
            LayoutGroupKind::Vertical(value) => LayoutGroupKind::Vertical(draft.linear.unwrap_or(value)),
            LayoutGroupKind::Grid(value) => LayoutGroupKind::Grid(draft.grid.unwrap_or_else(|| GridLayout {
                spacing: [draft.linear.map_or(0.0, |linear| linear.spacing); 2], ..value
            })),
        };
        drafts.push((e, draft));
        values.push((e, Value::LayoutGroup(group)));
    }
    if components::commit_values(state, app, Kind::LayoutGroup, values, "Change") { state.layout_inspector.drafts.extend(drafts); }
}

fn grid_constraint(index: usize, count: u32) -> GridConstraint {
    match index { 1 => GridConstraint::FixedColumnCount(count), 2 => GridConstraint::FixedRowCount(count), _ => GridConstraint::Flexible }
}

pub(crate) fn constraint_index(value: GridConstraint) -> usize {
    match value { GridConstraint::Flexible => 0, GridConstraint::FixedColumnCount(_) => 1, GridConstraint::FixedRowCount(_) => 2 }
}

pub(crate) fn constraint_count(value: GridConstraint) -> Option<u32> {
    match value { GridConstraint::Flexible => None, GridConstraint::FixedColumnCount(n) | GridConstraint::FixedRowCount(n) => Some(n) }
}

fn apply_picker(state: &mut EditorState, app: &mut App, picker: &str, index: usize) {
    if picker == "LayoutKindPickBtn" {
        switch_kind(state, app, &state.inspected_entities().to_vec(), default_kind(index));
        return;
    }
    apply(state, app, Kind::LayoutGroup, |world, e| {
        let mut group = *world.get::<UiLayoutGroup>(e)?;
        let LayoutGroupKind::Grid(grid) = &mut group.kind else { return None };
        match picker {
            "LayoutStartCornerPickBtn" => grid.start_corner = [GridStartCorner::UpperLeft, GridStartCorner::UpperRight, GridStartCorner::LowerLeft, GridStartCorner::LowerRight][index],
            "LayoutStartAxisPickBtn" => grid.start_axis = [GridStartAxis::Horizontal, GridStartAxis::Vertical][index],
            "LayoutConstraintPickBtn" => grid.constraint = grid_constraint(index, constraint_count(grid.constraint).unwrap_or(2)),
            _ => return None,
        }
        Some(Value::LayoutGroup(group))
    });
}

fn group_flag<'a>(group: &'a mut UiLayoutGroup, name: &str) -> Option<&'a mut bool> {
    if name == "LayoutGroupEnableToggle" { return Some(&mut group.enabled); }
    let (LayoutGroupKind::Horizontal(linear) | LayoutGroupKind::Vertical(linear)) = &mut group.kind else { return None };
    Some(match name {
        "LayoutReverseToggle" => &mut linear.reverse_arrangement,
        "LayoutCtrlWidthToggle" => &mut linear.child_control_width,
        "LayoutCtrlHeightToggle" => &mut linear.child_control_height,
        "LayoutExpandWidthToggle" if linear.child_control_width => &mut linear.child_force_expand_width,
        "LayoutExpandHeightToggle" if linear.child_control_height => &mut linear.child_force_expand_height,
        _ => return None,
    })
}

fn toggle_group(state: &mut EditorState, app: &mut App, name: &str) -> Option<()> {
    let alignment = name.strip_prefix("LayoutAlign_").and_then(|i| ALIGNMENTS.get(i.parse::<usize>().ok()?)).map(|entry| entry.0);
    if alignment.is_none() && !(name.starts_with("Layout") && name.ends_with("Toggle") && !name.starts_with("LayoutElem")) { return None; }
    let checked = alignment.is_none() && !state.inspected_entities().iter().all(|&e| app.world.get::<UiLayoutGroup>(e).copied().is_some_and(|mut group| group_flag(&mut group, name).copied() == Some(true)));
    apply(state, app, Kind::LayoutGroup, |world, e| {
        let mut group = *world.get::<UiLayoutGroup>(e)?;
        if let Some(alignment) = alignment { group.child_alignment = alignment; } else { *group_flag(&mut group, name)? = checked; }
        Some(Value::LayoutGroup(group))
    });
    Some(())
}

pub(crate) fn field_override(element: &mut UiLayoutElement, row: usize, axis: usize) -> &mut Option<f32> {
    match (row, axis) {
        (0, 0) => &mut element.min_width, (0, _) => &mut element.min_height,
        (1, 0) => &mut element.preferred_width, (1, _) => &mut element.preferred_height,
        (2, 0) => &mut element.flexible_width, _ => &mut element.flexible_height,
    }
}

fn override_index(name: &str, toggle: bool) -> Option<(usize, usize)> {
    OVERRIDES.iter().enumerate().find_map(|(row, fields)| fields.iter().position(|(field, check)| if toggle { *check == name } else { *field == name }).map(|axis| (row, axis)))
}

fn apply(state: &mut EditorState, app: &mut App, kind: Kind, mut edit: impl FnMut(&World, Entity) -> Option<Value>) {
    let Some(values) = state.inspected_entities().iter().map(|&e| Some((e, edit(&app.world, e)?))).collect::<Option<Vec<_>>>() else { return };
    components::commit_values(state, app, kind, values, "Edit");
}

fn toggle_element(state: &mut EditorState, app: &mut App, name: &str) -> Option<()> {
    let field = override_index(name, true);
    if field.is_none() && name != "LayoutElemIgnoreToggle" { return None; }
    let checked = !state.inspected_entities().iter().all(|&e| app.world.get::<UiLayoutElement>(e).copied().is_some_and(|mut element| {
        field.map_or(element.ignore_layout, |(row, axis)| field_override(&mut element, row, axis).is_some())
    }));
    apply(state, app, Kind::LayoutElement, |world, e| {
        let mut element = *world.get::<UiLayoutElement>(e)?;
        if let Some((row, axis)) = field {
            if element.ignore_layout { return None; }
            let value = field_override(&mut element, row, axis);
            if checked { value.get_or_insert_with(|| fallback(world, e, row, axis).0); } else { *value = None; }
        } else {
            element.ignore_layout = checked;
        }
        Some(Value::LayoutElement(element))
    });
    Some(())
}

pub(crate) fn fallback(world: &World, entity: Entity, row: usize, axis: usize) -> (f32, &'static str) {
    let authored = world.get::<RectTransform>(entity).map_or(0.0, |r| r.size_delta[axis].max(0.0));
    let live = frame(world).and_then(|frame| frame.layout_element_fallback(entity));
    let measured = live.is_some_and(|value| value.measured);
    match row {
        0 if measured => (live.map_or(0.0, |value| value.min[axis]), "Measured"),
        0 => (0.0, "Auto"),
        1 if measured => (live.map_or(authored, |value| value.preferred[axis]), "Measured"),
        1 => (authored, "Rect"),
        _ => {
            let flex = live.map_or_else(|| parent_flex(world, entity, axis), |value| value.flexible[axis]);
            (flex, if flex > 0.0 { "Group" } else { "Off" })
        }
    }
}

fn parent_flex(world: &World, entity: Entity, axis: usize) -> f32 {
    let group = world.get::<ParentEntity>(entity).and_then(|p| world.get::<UiLayoutGroup>(p.0));
    let Some(group) = group.filter(|group| group.enabled) else { return 0.0 };
    let linear = match group.kind {
        LayoutGroupKind::Horizontal(value) | LayoutGroupKind::Vertical(value) => value,
        LayoutGroupKind::Grid(_) => return 0.0,
    };
    if group.kind.control_axes()[axis] && [linear.child_force_expand_width, linear.child_force_expand_height][axis] { 1.0 } else { 0.0 }
}

pub(super) fn group_number<'a>(group: &'a mut UiLayoutGroup, field: &str) -> Option<&'a mut f32> {
    match field {
        "LayoutPadLeft" => Some(&mut group.padding.left), "LayoutPadRight" => Some(&mut group.padding.right),
        "LayoutPadTop" => Some(&mut group.padding.top), "LayoutPadBottom" => Some(&mut group.padding.bottom),
        _ => match (&mut group.kind, field) {
            (LayoutGroupKind::Horizontal(linear) | LayoutGroupKind::Vertical(linear), "LayoutSpacing") => Some(&mut linear.spacing),
            (LayoutGroupKind::Grid(grid), "LayoutCellX") => Some(&mut grid.cell_size[0]),
            (LayoutGroupKind::Grid(grid), "LayoutCellY") => Some(&mut grid.cell_size[1]),
            (LayoutGroupKind::Grid(grid), "LayoutGridSpaceX") => Some(&mut grid.spacing[0]),
            (LayoutGroupKind::Grid(grid), "LayoutGridSpaceY") => Some(&mut grid.spacing[1]),
            _ => None,
        },
    }
}

pub(crate) fn valid_number(field: &str, draft: &str) -> bool {
    if field == "LayoutConstraintCount" {
        draft.trim().parse::<i64>().is_ok_and(|n| n <= i64::from(u32::MAX))
    } else {
        draft.trim().parse::<f32>().is_ok_and(f32::is_finite)
    }
}

fn focus_number(state: &mut EditorState, field: &str, value: String) {
    state.focused_input = FocusedInput::InspectorCanvas;
    state.focus_panel = FocusPanel::Inspector;
    state.numeric_field = Some(field.into());
    state.numeric_draft = value;
    state.canvas_replace_draft = true;
}

fn field_value(world: &World, entity: Entity, name: &str) -> Option<String> {
    if let Some((row, axis)) = override_index(name, false) {
        let mut element = *world.get::<UiLayoutElement>(entity)?;
        if element.ignore_layout { return None; }
        return field_override(&mut element, row, axis).map(|v| v.to_string());
    }
    let mut group = *world.get::<UiLayoutGroup>(entity)?;
    if name == "LayoutConstraintCount" && let LayoutGroupKind::Grid(grid) = group.kind {
        return constraint_count(grid.constraint).map(|n| n.to_string());
    }
    group_number(&mut group, name).map(|value| value.to_string())
}

fn selection_value(state: &EditorState, app: &App, field: &str) -> Option<String> {
    let mut values = state.inspected_entities().iter().map(|&e| field_value(&app.world, e, field));
    let first = values.next()??;
    let mut mixed = false;
    for value in values { mixed |= value? != first; }
    Some(if mixed { "—".into() } else { first })
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, entity: Entity, field: &str, replace: bool) -> bool {
    if !field.starts_with("Layout") { return false; }
    if replace && state.numeric_draft == "—" || selection_value(state, app, field).is_none() { return true; }
    let override_field = override_index(field, false);
    let kind = if override_field.is_some() { Kind::LayoutElement } else { Kind::LayoutGroup };
    if state.inspected_entities().iter().any(|&e| !components::editable(state, e, kind) || crate::inspector_2d_actions::object_locked(state, &app.world, e)) { return true; }
    if !valid_number(field, &state.numeric_draft) {
        state.focused_input = FocusedInput::InspectorCanvas;
        state.numeric_field = Some(field.into());
        return true;
    }
    let draft = state.numeric_draft.trim();
    let mut warning = None;
    if field == "LayoutConstraintCount" {
        let Ok(number) = draft.parse::<i64>() else { return true; };
        if number < 1 { warning = Some("⚠ Constraint count must be ≥ 1 (clamped to 1)"); }
        apply(state, app, kind, |world, e| {
            let mut group = *world.get::<UiLayoutGroup>(e)?;
            let LayoutGroupKind::Grid(grid) = &mut group.kind else { return None };
            grid.constraint = grid_constraint(constraint_index(grid.constraint), number.max(1) as u32);
            Some(Value::LayoutGroup(group))
        });
    } else {
        let Ok(mut number) = draft.parse::<f32>() else { return true; };
        if !number.is_finite() { return true; }
        if matches!(field, "LayoutCellX" | "LayoutCellY") && number <= 0.0 {
            warning = Some("⚠ Cell Size must be > 0 (clamped to 1)");
            number = 1.0;
        } else if number < 0.0 {
            warning = Some(if field.starts_with("LayoutPad") { "⚠ Negative padding clamped to 0" } else { "⚠ Negative value clamped to 0" });
            number = 0.0;
        }
        if let Some((row, axis)) = override_field {
            apply(state, app, Kind::LayoutElement, |world, e| {
                let mut element = *world.get::<UiLayoutElement>(e)?;
                *field_override(&mut element, row, axis) = Some(number);
                Some(Value::LayoutElement(element))
            });
        } else {
            apply(state, app, kind, |world, e| {
                let mut group = *world.get::<UiLayoutGroup>(e)?;
                *group_number(&mut group, field)? = number;
                Some(Value::LayoutGroup(group))
            });
        }
    }
    if let Some(message) = warning {
        state.layout_inspector.clamp = Some((entity, override_field.is_some(), message, Instant::now() + Duration::from_secs(4)));
    }
    true
}

// Invert RectTransformSpec::solve in the slot’s parent-local coordinates.
pub(crate) fn rect_for_slot(mut rect: RectTransform, slot: CanvasRect, parent: CanvasRect) -> RectTransform {
    let span = parent.size().to_array();
    let size = slot.size().to_array();
    for axis in 0..2 {
        let anchor_span = span[axis] * (rect.anchor_max[axis] - rect.anchor_min[axis]).max(0.0);
        let anchor_min = parent.min[axis] + span[axis] * rect.anchor_min[axis];
        rect.size_delta[axis] = size[axis] - anchor_span;
        rect.anchored_position[axis] = slot.min[axis] - anchor_min + rect.pivot[axis] * rect.size_delta[axis];
    }
    rect
}

#[cfg(test)]
mod tests;
