//! Canvas layout authoring commands and reversible author changes.

use crate::canvas_ops::{edit_components, edit_op};
use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use me_scene::transaction::{CanvasComponentEdit as Edit, TransactionBatch};
use me_scene::{GridConstraint, GridLayout, GridStartAxis, GridStartCorner, LayoutAlignment, LayoutGroupKind, LinearLayout, RectTransform, UiCanvas, UiLayoutElement, UiLayoutGroup};
use me_ui::rect_layout::CanvasRect;
use me_ui_bridge::{CanvasFrame, CanvasRuntime};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub(crate) const GROUP_FOLD: &str = "Fold_LayoutGroup";
pub(crate) const ELEMENT_FOLD: &str = "Fold_LayoutElement";
pub(crate) const GROUP_MENU: &str = "CompMenu_LayoutGroup";
pub(crate) const ELEMENT_MENU: &str = "CompMenu_LayoutElement";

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

#[derive(Default)]
struct KindDraft {
    linear: Option<LinearLayout>,
    grid: Option<GridLayout>,
}

#[derive(Default)]
pub(crate) struct LayoutInspector {
    drafts: HashMap<Entity, KindDraft>,
    clamp: Option<(Entity, bool, &'static str, Instant)>,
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

pub(crate) fn allows_rect_field(app: &App, entity: Entity, field: &str) -> bool {
    let Some((_, group)) = driven_parent(app, entity) else { return true };
    let rect = app.world.get::<RectTransform>(entity).unwrap();
    match field {
        "RectWidth" => !group.kind.control_axes()[0] && rect.anchor_min[0] >= rect.anchor_max[0],
        "RectHeight" => !group.kind.control_axes()[1] && rect.anchor_min[1] >= rect.anchor_max[1],
        "RectPosX" | "RectPosY" | "RectLeft" | "RectRight" | "RectTop" | "RectBottom" | "AnchorMinX" | "AnchorMinY" | "AnchorMaxX" | "AnchorMaxY" => false,
        _ => true,
    }
}

pub(crate) fn picker_entries(picker: &str) -> Option<&'static [&'static str]> {
    Some(match picker {
        "LayoutKindPickBtn" => &KINDS,
        "LayoutStartCornerPickBtn" => &CORNERS,
        "LayoutStartAxisPickBtn" => &AXES,
        "LayoutConstraintPickBtn" => &CONSTRAINTS,
        _ => return None,
    })
}

pub(crate) fn context_entries(state: &EditorState, app: &App) -> Option<Vec<MenuEntry>> {
    use me_ui::icons::lucide as ic;
    Some(match state.context_anchor_id.as_str() {
        GROUP_MENU => vec![
            item("LayoutMenu_Reset", Some(ic::ROTATE_CCW), "Reset to Defaults", ""),
            item_ex("LayoutMenu_BakeToRects", Some(ic::LAYOUT_GRID), "Bake Current Layout to Children & Disable", "",
                state.inspected_entity().is_some_and(|e| app.world.get::<UiLayoutGroup>(e).is_some_and(|g| g.enabled)
                    && frame(&app.world).is_some_and(|f| f.layout_group_info(e).is_some())), false),
            item("LayoutMenu_Remove", Some(ic::TRASH_2), "Remove Component", ""),
        ],
        ELEMENT_MENU => vec![
            item("LayoutElemMenu_Reset", Some(ic::ROTATE_CCW), "Reset", ""),
            item("LayoutElemMenu_Remove", Some(ic::TRASH_2), "Remove Component", ""),
        ],
        _ => return None,
    })
}

fn set_group(state: &mut EditorState, app: &mut App, entity: Entity, group: Option<UiLayoutGroup>) {
    if app.world.get::<UiLayoutGroup>(entity).copied() != group {
        edit_components(state, app, entity, "Edit Layout Group", [Edit::LayoutGroup(group)]);
    }
}

fn set_element(state: &mut EditorState, app: &mut App, entity: Entity, element: Option<UiLayoutElement>) {
    if app.world.get::<UiLayoutElement>(entity).copied() != element {
        edit_components(state, app, entity, "Edit Layout Element", [Edit::LayoutElement(element)]);
    }
}

fn set_kind(state: &mut EditorState, app: &mut App, entity: Entity, kind: LayoutGroupKind) {
    if app.world.get::<RectTransform>(entity).is_none() { return; }
    let Some(mut group) = app.world.get::<UiLayoutGroup>(entity).copied() else {
        set_group(state, app, entity, Some(UiLayoutGroup { kind, ..Default::default() }));
        state.canvas_fields_folded.remove(GROUP_FOLD);
        return;
    };
    if kind_index(group.kind) == kind_index(kind) { return; }
    let drafts = state.layout_inspector.drafts.entry(entity).or_default();
    match group.kind {
        LayoutGroupKind::Horizontal(value) | LayoutGroupKind::Vertical(value) => drafts.linear = Some(value),
        LayoutGroupKind::Grid(value) => drafts.grid = Some(value),
    }
    group.kind = match kind {
        LayoutGroupKind::Horizontal(value) => LayoutGroupKind::Horizontal(drafts.linear.unwrap_or(value)),
        LayoutGroupKind::Vertical(value) => LayoutGroupKind::Vertical(drafts.linear.unwrap_or(value)),
        LayoutGroupKind::Grid(value) => LayoutGroupKind::Grid(drafts.grid.unwrap_or_else(|| GridLayout {
            spacing: [drafts.linear.map_or(0.0, |linear| linear.spacing); 2], ..value
        })),
    };
    set_group(state, app, entity, Some(group));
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

fn apply_picker(state: &mut EditorState, app: &mut App, entity: Entity, picker: &str, index: usize) {
    let Some(mut group) = app.world.get::<UiLayoutGroup>(entity).copied() else { return };
    if picker == "LayoutKindPickBtn" {
        let kind = [LayoutGroupKind::Horizontal(Default::default()), LayoutGroupKind::Vertical(Default::default()), LayoutGroupKind::Grid(Default::default())][index];
        set_kind(state, app, entity, kind);
        return;
    }
    let LayoutGroupKind::Grid(grid) = &mut group.kind else { return };
    match picker {
        "LayoutStartCornerPickBtn" => grid.start_corner = [GridStartCorner::UpperLeft, GridStartCorner::UpperRight, GridStartCorner::LowerLeft, GridStartCorner::LowerRight][index],
        "LayoutStartAxisPickBtn" => grid.start_axis = [GridStartAxis::Horizontal, GridStartAxis::Vertical][index],
        "LayoutConstraintPickBtn" => grid.constraint = grid_constraint(index, constraint_count(grid.constraint).unwrap_or(2)),
        _ => return,
    }
    set_group(state, app, entity, Some(group));
}

fn toggle_group(state: &mut EditorState, app: &mut App, entity: Entity, name: &str) -> Option<()> {
    let mut group = *app.world.get::<UiLayoutGroup>(entity)?;
    if name == "LayoutGroupEnableToggle" {
        group.enabled = !group.enabled;
    } else if let Some(index) = name.strip_prefix("LayoutAlign_").and_then(|i| i.parse::<usize>().ok()) {
        group.child_alignment = ALIGNMENTS.get(index)?.0;
    } else {
        let linear = match &mut group.kind {
            LayoutGroupKind::Horizontal(value) | LayoutGroupKind::Vertical(value) => value,
            LayoutGroupKind::Grid(_) => return None,
        };
        let target = match name {
            "LayoutReverseToggle" => &mut linear.reverse_arrangement,
            "LayoutCtrlWidthToggle" => &mut linear.child_control_width,
            "LayoutCtrlHeightToggle" => &mut linear.child_control_height,
            "LayoutExpandWidthToggle" if linear.child_control_width => &mut linear.child_force_expand_width,
            "LayoutExpandHeightToggle" if linear.child_control_height => &mut linear.child_force_expand_height,
            _ => return None,
        };
        *target = !*target;
    }
    set_group(state, app, entity, Some(group));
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

fn toggle_element(state: &mut EditorState, app: &mut App, entity: Entity, name: &str) -> Option<()> {
    let mut element = *app.world.get::<UiLayoutElement>(entity)?;
    if name == "LayoutElemIgnoreToggle" {
        element.ignore_layout = !element.ignore_layout;
    } else {
        if element.ignore_layout { return None; }
        let (row, axis) = override_index(name, true)?;
        let value = field_override(&mut element, row, axis);
        *value = if value.is_some() { None } else { Some(fallback(&app.world, entity, row, axis).0) };
    }
    set_element(state, app, entity, Some(element));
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

fn group_number<'a>(group: &'a mut UiLayoutGroup, field: &str) -> Option<&'a mut f32> {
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

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, entity: Entity, field: &str) -> bool {
    if !field.starts_with("Layout") { return false; }
    if field_value(&app.world, entity, field).is_none() { return true; }
    if !valid_number(field, &state.numeric_draft) {
        state.focused_input = FocusedInput::InspectorCanvas;
        state.numeric_field = Some(field.into());
        return true;
    }
    let draft = state.numeric_draft.trim();
    let override_field = override_index(field, false);
    let mut warning = None;
    if field == "LayoutConstraintCount" {
        let number: i64 = draft.parse().unwrap();
        if number < 1 { warning = Some("⚠ Constraint count must be ≥ 1 (clamped to 1)"); }
        let mut group = *app.world.get::<UiLayoutGroup>(entity).unwrap();
        if let LayoutGroupKind::Grid(grid) = &mut group.kind {
            grid.constraint = grid_constraint(constraint_index(grid.constraint), number.max(1) as u32);
        }
        set_group(state, app, entity, Some(group));
    } else {
        let mut number: f32 = draft.parse().unwrap();
        if matches!(field, "LayoutCellX" | "LayoutCellY") && number <= 0.0 {
            warning = Some("⚠ Cell Size must be > 0 (clamped to 1)");
            number = 1.0;
        } else if number < 0.0 {
            warning = Some(if field.starts_with("LayoutPad") { "⚠ Negative padding clamped to 0" } else { "⚠ Negative value clamped to 0" });
            number = 0.0;
        }
        if let Some((row, axis)) = override_field {
            let mut element = *app.world.get::<UiLayoutElement>(entity).unwrap();
            *field_override(&mut element, row, axis) = Some(number);
            set_element(state, app, entity, Some(element));
        } else {
            let mut group = *app.world.get::<UiLayoutGroup>(entity).unwrap();
            *group_number(&mut group, field).unwrap() = number;
            set_group(state, app, entity, Some(group));
        }
    }
    if let Some(message) = warning {
        state.layout_inspector.clamp = Some((entity, override_field.is_some(), message, Instant::now() + Duration::from_secs(4)));
    }
    true
}

fn edit_preferred(state: &mut EditorState, app: &mut App, entity: Entity, group: UiLayoutGroup, rect: RectTransform) {
    if matches!(group.kind, LayoutGroupKind::Grid(_)) { return; }
    let axes = group.kind.control_axes();
    let Some(first) = axes.iter().position(|&axis| axis) else { return };
    let mut element = app.world.get::<UiLayoutElement>(entity).copied().unwrap_or_default();
    for (axis, controlled) in axes.into_iter().enumerate() {
        if controlled {
            field_override(&mut element, 1, axis).get_or_insert(rect.size_delta[axis].max(0.0));
        }
    }
    set_element(state, app, entity, Some(element));
    state.canvas_fields_folded.remove(ELEMENT_FOLD);
    let field = OVERRIDES[1][first].0;
    if let Some(value) = field_value(&app.world, entity, field) { focus_number(state, field, value); }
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

fn use_fixed_size(state: &mut EditorState, app: &mut App, entity: Entity, group: UiLayoutGroup, mut rect: RectTransform) {
    let Some(size) = frame(&app.world).and_then(|frame| frame.layout_slot(entity)).map(|slot| slot.size().to_array()) else { return };
    let mut changed = false;
    for (axis, controlled) in group.kind.control_axes().into_iter().enumerate() {
        if !controlled && rect.anchor_min[axis] < rect.anchor_max[axis] {
            rect.anchor_min[axis] = 0.5;
            rect.anchor_max[axis] = 0.5;
            rect.size_delta[axis] = size[axis];
            changed = true;
        }
    }
    if changed { edit_components(state, app, entity, "Use Fixed Size", [Edit::Rect(Some(rect))]); }
}

fn bake(state: &mut EditorState, app: &mut App, entity: Entity) -> Option<()> {
    let mut group = *app.world.get::<UiLayoutGroup>(entity)?;
    if !group.enabled { return None; }
    let frame = frame(&app.world)?;
    let info = frame.layout_group_info(entity)?;
    let mut ops = Vec::new();
    let mut baked_count = 0;
    for node in &frame.nodes {
        if !frame.layout_driver(node.entity).is_some_and(|driver| driver.parent == entity) { continue; }
        let rect = *app.world.get::<RectTransform>(node.entity)?;
        let slot = frame.layout_slot(node.entity)?;
        let baked = rect_for_slot(rect, slot, node.parent_local_rect);
        if !baked.anchored_position.into_iter().chain(baked.size_delta).all(f32::is_finite) { return None; }
        if baked != rect { ops.push(edit_op(node.entity, Edit::Rect(Some(baked)))); }
        baked_count += 1;
    }
    if baked_count != info.participating { return None; }
    group.enabled = false;
    ops.push(edit_op(entity, Edit::LayoutGroup(Some(group))));
    state.commit_tx(app, TransactionBatch { label: "Bake Layout Group".into(), ops })?;
    Some(())
}

fn move_slot(state: &mut EditorState, app: &mut App, entity: Entity, after: bool) {
    let Some(frame) = frame(&app.world) else { return };
    let Some(driver) = frame.layout_driver(entity) else { return };
    // Frame order follows the Hierarchy even when the layout reverses positions.
    let siblings = frame.nodes.iter().filter(|node| frame.layout_driver(node.entity).is_some_and(|other| other.parent == driver.parent));
    let target = if after {
        siblings.skip_while(|node| node.entity != entity).nth(1)
    } else {
        siblings.take_while(|node| node.entity != entity).last()
    };
    if let Some(target) = target { state.drop_sibling(app, entity, target.entity, after); }
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    match name {
        GROUP_FOLD | ELEMENT_FOLD => {
            let fold = if name == GROUP_FOLD { GROUP_FOLD } else { ELEMENT_FOLD };
            if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        }
        GROUP_MENU | ELEMENT_MENU => {
            state.context_anchor_id = name.into();
            state.open_menu = OpenMenu::CompContext;
        }
        "LayoutMenu_Reset" => {
            if let Some(group) = app.world.get::<UiLayoutGroup>(entity) {
                let kind = [LayoutGroupKind::Horizontal(Default::default()), LayoutGroupKind::Vertical(Default::default()), LayoutGroupKind::Grid(Default::default())][kind_index(group.kind)];
                set_group(state, app, entity, Some(UiLayoutGroup { kind, ..Default::default() }));
            }
        }
        "LayoutMenu_Remove" => set_group(state, app, entity, None),
        "LayoutMenu_BakeToRects" => {
            if bake(state, app, entity).is_none() { state.status_message = "Layout preview is unavailable for Bake".into(); }
        }
        "LayoutElemMenu_Reset" => {
            if app.world.get::<UiLayoutElement>(entity).is_some() { set_element(state, app, entity, Some(UiLayoutElement::default())); }
        }
        "LayoutElemMenu_Remove" => set_element(state, app, entity, None),
        "Add2D_LayoutElement" => {
            if app.world.get::<RectTransform>(entity).is_some() && app.world.get::<UiCanvas>(entity).is_none() {
                if app.world.get::<UiLayoutElement>(entity).is_none() { set_element(state, app, entity, Some(UiLayoutElement::default())); }
                state.canvas_fields_folded.remove(ELEMENT_FOLD);
            }
        }
        "Add2D_LayoutHorizontal" | "Add2D_LayoutVertical" | "Add2D_LayoutGrid" => set_kind(state, app, entity, kind_named(&name[6..]).unwrap()),
        "RectSelectLayoutParentBtn" | "RectEditPrefSizeBtn" | "RectConvertPointAnchorBtn" => {
            if let Some((parent, group)) = driven_parent(app, entity) {
                let rect = *app.world.get::<RectTransform>(entity).unwrap();
                match name {
                    "RectSelectLayoutParentBtn" => {
                        if state.inspector_locked { state.locked_entity = Some(parent); state.insp_scroll = 0.0; }
                        state.select_entity(Some(parent), app);
                    }
                    "RectEditPrefSizeBtn" => edit_preferred(state, app, entity, group, rect),
                    _ => use_fixed_size(state, app, entity, group, rect),
                }
            }
        }
        "LayoutMovePrevBtn" | "LayoutMoveNextBtn" => move_slot(state, app, entity, name == "LayoutMoveNextBtn"),
        _ => {
            if picker_entries(name).is_some() {
                state.canvas_picker = Some(name.into());
                state.canvas_picker_page = 0;
                state.open_menu = OpenMenu::CanvasPicker;
            } else if let Some((picker, index)) = name.strip_prefix("CanvasPick_").and_then(|key| key.rsplit_once('_'))
                && let Some(entries) = picker_entries(picker) {
                if let Ok(index) = index.parse::<usize>() && index < entries.len() { apply_picker(state, app, entity, picker, index); }
            } else if let Some(field) = name.strip_prefix("CanvasEdit_").filter(|field| field.starts_with("Layout")) {
                if state.numeric_field.as_deref() != Some(field) || state.focused_input != FocusedInput::InspectorCanvas {
                    if let Some(value) = field_value(&app.world, entity, field) { focus_number(state, field, value); }
                }
            } else if toggle_group(state, app, entity, name).is_none() && toggle_element(state, app, entity, name).is_none() {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests;
