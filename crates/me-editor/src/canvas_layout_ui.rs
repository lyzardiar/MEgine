//! Native PinK Inspector for Canvas layout authoring.

use crate::canvas_layout_actions as actions;
use crate::inspector_actions::{components, header::common};
use crate::insp_widgets::checkbox_value;
use crate::state::CompKind as Kind;
use crate::insp_widgets::{checkbox_box, compact_inspector_section, component_header, fmt_num, inspector_available_width, prop_row, section_body};
use crate::inspector_2d::{field_in_row, field_in_row_with_prefix, label, number, pair};
use crate::kit;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, ParentEntity};
use me_scene::{GridLayout, GridStartAxis, GridStartCorner, LayoutGroupKind, LinearLayout, UiLayoutElement, UiLayoutGroup};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::CanvasLayoutAxisSource as Source;

#[path = "canvas_content_fit_ui.rs"]
pub(crate) mod content_fit;
pub(crate) mod aspect;
mod driven_rect;
pub(crate) use driven_rect::build_driven_rect;

const DRIVEN_BG: [f32; 4] = [24.0 / 255.0, 26.0 / 255.0, 34.0 / 255.0, 1.0];

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    if let Some(&group) = app.world.get::<UiLayoutGroup>(entity) {
        let kind = actions::KINDS[actions::kind_index(group.kind)];
        let title = format!("{kind} Layout Group");
        let open = !state.canvas_fields_folded.contains(actions::GROUP_FOLD);
        group_header(tree, state, parent, &title, open, group.enabled);
        if open {
            let body = component_body(tree, parent, actions::GROUP_FOLD);
            build_group(tree, app, state, body, entity, group);
        }
    }
    build_shared(tree, app, state, parent);
    if let Some(&fitter) = app.world.get::<me_scene::ContentSizeFitter>(entity) {
        content_fit::build(tree, app, state, parent, entity, fitter);
    }
    if let Some(&fitter) = app.world.get::<me_scene::AspectRatioFitter>(entity) { aspect::build(tree, app, state, parent, entity, fitter); }
}

fn group_header(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, title: &str, open: bool, enabled: bool) {
    let width = inspector_available_width(tree, parent);
    let inline = !enabled && width >= 310.0;
    let caption = if inline { format!("{title} (Disabled)") } else { title.to_owned() };
    component_header(tree, state, parent, actions::GROUP_FOLD, Some((ic::LAYOUT_GRID, pk::IC_CANVAS)), &caption, open, Some((actions::GROUP_MENU, ic::MORE_VERTICAL)));
    let header = *tree.get(parent).unwrap().children.last().unwrap();
    if width < 240.0 {
        tree.set_style(header, UiStyle { gap: 4.0, ..tree.get(header).unwrap().style });
        let text = tree.get(header).unwrap().children[2];
        tree.get_mut(text).unwrap().kind = WidgetKind::Label { text: caption, font_size: 11.0 };
    }
    if inline {
        let text = tree.get(header).unwrap().children[2];
        tree.set_style(text, UiStyle { text_color: pk::MUTED, ..tree.get(text).unwrap().style });
    } else if !enabled {
        label(tree, parent, "Fold_LayoutGroup::disabled", "(Disabled)", pk::MUTED);
    }
}

fn component_body(tree: &mut UiTree, parent: UiNodeId, fold: &str) -> UiNodeId {
    let body = section_body(tree, &format!("{fold}Body"));
    tree.add_child(parent, body);
    compact(tree, body);
    body
}

fn compact(tree: &mut UiTree, body: UiNodeId) -> bool {
    let width = inspector_available_width(tree, body);
    compact_inspector_section(tree, body, width);
    width < 260.0
}

fn row(tree: &mut UiTree, body: UiNodeId, id: &str) -> UiNodeId {
    let row = kit::row(tree, id, 24.0, 4.0, [0.0; 2]);
    tree.add_child(body, row);
    row
}

fn property(tree: &mut UiTree, body: UiNodeId, id: &str, title: &str) -> UiNodeId {
    if compact(tree, body) {
        label(tree, body, &format!("{id}::label"), title, pk::TEXT);
        row(tree, body, id)
    } else {
        prop_row(tree, body, id, title)
    }
}

fn hint(tree: &mut UiTree, body: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
    let width = (inspector_available_width(tree, body) - 16.0).max(120.0);
    crate::canvas_binding_ui::wrapped_label(tree, body, id, text, color, width);
}

fn display_field(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, driven: bool) {
    display_field_source(tree, parent, id, value, if driven { Source::ParentGroup } else { Source::AuthoredRect });
}

fn display_field_source(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, source: Source) {
    let (color, fill_color, border_color) = match source {
        Source::SelfFitter | Source::AspectRatioFitter => (pk::IC_CANVAS, content_fit::FIT_BG, pk::IC_CANVAS),
        Source::ParentGroup => (pk::WARN, DRIVEN_BG, pk::WARN),
        _ => (pk::MUTED, pk::INPUT, pk::INPUT_BORDER),
    };
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(24.0), pad: Some([7.0, 0.0, 6.0, 0.0]),
        align_items: Some(Align::Center), fill_color, border_color, border_width: 1.0, corner_radius: 4.0, ..Default::default()
    });
    let value = kit::text_grow(tree, format!("{id}::value"), value, 11.0, color, FontKind::Sans);
    tree.add_child(node, value);
    tree.add_child(parent, node);
}

fn toggle(tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str, checked: bool, enabled: bool) {
    let group = kit::row(tree, format!("{id}::row"), 24.0, 5.0, [0.0; 2]);
    let check = checkbox_box(tree, id, checked);
    if !enabled {
        let node = tree.get(check).unwrap();
        let style = node.style;
        tree.get_mut(check).unwrap().kind = WidgetKind::Panel;
        tree.set_style(check, UiStyle { fill_color: pk::INPUT, border_color: pk::DIM, ..style });
        if let Some(icon) = tree.get(check).and_then(|node| node.children.first()).copied() {
            tree.set_style(icon, UiStyle { text_color: pk::DIM, ..tree.get(icon).unwrap().style });
        }
    }
    let text = kit::text(tree, format!("{id}::label"), title, 12.0, if enabled { pk::TEXT } else { pk::MUTED }, FontKind::Sans, None);
    tree.add_child(group, check);
    tree.add_child(group, text);
    tree.add_child(parent, group);
}

fn pick(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, value: &str) {
    let open = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id);
    let field = crate::insp_widgets::picker_field(tree, state, id, None, value, open);
    tree.add_child(parent, field);
}

fn pair_property(tree: &mut UiTree, body: UiNodeId, id: &str, title: &str) -> UiNodeId {
    let line = property(tree, body, id, title);
    if (260.0..270.0).contains(&inspector_available_width(tree, body)) {
        let caption = tree.get(line).unwrap().children[0];
        let style = tree.get(caption).unwrap().style;
        tree.set_style(caption, UiStyle { width: Some(70.0), ..style });
    }
    line
}

fn pair_fields(tree: &mut UiTree, state: &EditorState, line: UiNodeId, fields: [(&str, &str, f32); 2]) {
    for (id, prefix, value) in fields {
        field_in_row_with_prefix(tree, state, line, id, &fmt_num(value), 24.0, Some(prefix));
    }
}

fn build_group(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, group: UiLayoutGroup) {
    let compact = compact(tree, body);
    let kind = actions::KINDS[actions::kind_index(group.kind)];
    if compact {
        toggle(tree, body, "LayoutGroupEnableToggle", "Enabled", group.enabled, true);
        let line = property(tree, body, "LayoutKindRow", "Layout Kind");
        pick(tree, state, line, "LayoutKindPickBtn", kind);
    } else {
        let line = row(tree, body, "LayoutKindRow");
        toggle(tree, line, "LayoutGroupEnableToggle", "Enabled", group.enabled, true);
        label(tree, line, "LayoutKindRow::label", "Layout Kind", pk::TEXT);
        pick(tree, state, line, "LayoutKindPickBtn", kind);
    }
    let pad = group.padding;
    let upper = pair_property(tree, body, "LayoutPaddingFirstRow", "Padding");
    pair_fields(tree, state, upper, [("LayoutPadLeft", "L", pad.left), ("LayoutPadRight", "R", pad.right)]);
    let lower = if compact { row(tree, body, "LayoutPaddingSecondRow") } else { pair_property(tree, body, "LayoutPaddingSecondRow", "") };
    pair_fields(tree, state, lower, [("LayoutPadTop", "T", pad.top), ("LayoutPadBottom", "B", pad.bottom)]);
    if let LayoutGroupKind::Horizontal(linear) | LayoutGroupKind::Vertical(linear) = group.kind {
        number(tree, state, body, "LayoutSpacing", "Spacing", linear.spacing);
    }
    alignment(tree, state, body, group, compact);
    match group.kind {
        LayoutGroupKind::Horizontal(linear) | LayoutGroupKind::Vertical(linear) => build_linear(tree, body, linear, compact),
        LayoutGroupKind::Grid(grid) => build_grid(tree, state, body, grid),
    }
    if let Some(info) = actions::frame(&app.world).and_then(|frame| frame.layout_group_info(entity)).filter(|_| group.enabled) {
        let [w, h] = info.inner.size().to_array();
        let mut summary = format!("Inner: {} × {} px · {} active children ({} inactive, {} Ignore, {} other skipped)",
            fmt_num(w), fmt_num(h), info.participating, info.inactive, info.ignored, info.skipped.saturating_sub(info.inactive + info.ignored));
        if let Some([cols, rows]) = info.grid {
            summary.push_str(&format!(" · {cols} {} × {rows} {}", if cols == 1 { "col" } else { "cols" }, if rows == 1 { "row" } else { "rows" }));
        }
        hint(tree, body, "LayoutRuntimeSummary", &summary, pk::IC_CANVAS);
        if info.overflow {
            let warning = if info.clipped { "⚠ Content overflows container (clipped by UI Image)" } else { "ℹ Content overflows container bounds" };
            hint(tree, body, "LayoutOverflowHint", warning, pk::WARN);
        }
    }
    clamp_hint(tree, state, body, entity, false);
}

fn clamp_hint(tree: &mut UiTree, state: &EditorState, body: UiNodeId, entity: Entity, element: bool) {
    if let Some(message) = state.layout_inspector.clamp_hint(entity, element) { hint(tree, body, "LayoutClampHint", message, pk::WARN); }
}

fn alignment(tree: &mut UiTree, state: &EditorState, body: UiNodeId, group: UiLayoutGroup, compact: bool) {
    let selected = actions::ALIGNMENTS.iter().position(|&(value, _)| value == group.child_alignment).unwrap_or_default();
    let name = actions::ALIGNMENTS[selected].1;
    let size = if compact { 20.0 } else { 22.0 };
    let height = size * 3.0 + 6.0;
    let line = if compact {
        label(tree, body, "LayoutAlignment::title", &format!("Child Alignment · {name}"), pk::TEXT);
        row(tree, body, "LayoutAlignmentRow")
    } else {
        prop_row(tree, body, "LayoutAlignmentRow", "Child Align")
    };
    tree.set_style(line, UiStyle { height: Some(height), ..tree.get(line).unwrap().style });
    let grid = tree.spawn("LayoutAlignment::grid", WidgetKind::Panel, UiStyle { gap: 3.0, width: Some(height), height: Some(height), flex_shrink: 0.0, ..Default::default() });
    for y in 0..3 {
        let tiles = kit::row(tree, format!("LayoutAlignment::row_{y}"), size, 3.0, [0.0; 2]);
        for x in 0..3 {
            let index = y * 3 + x;
            let id = format!("LayoutAlign_{index}");
            let active = selected == index;
            let tile = tree.spawn(&id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
                width: Some(size), height: Some(size), border_width: 1.0, corner_radius: 3.0, flex_shrink: 0.0,
                align_items: Some(Align::Center), justify: Some(Align::Center),
                border_color: if active { pk::IC_CANVAS } else { pk::INPUT_BORDER },
                fill_color: if state.hovered == id { pk::HOVER } else { pk::INPUT }, ..Default::default()
            });
            let dot = tree.spawn(format!("{id}::dot"), WidgetKind::Panel, UiStyle {
                width: Some(5.0), height: Some(5.0), corner_radius: 3.0, fill_color: if active { pk::IC_CANVAS } else { pk::DIM }, ..Default::default()
            });
            tree.add_child(tile, dot);
            tree.add_child(tiles, tile);
        }
        tree.add_child(grid, tiles);
    }
    tree.add_child(line, grid);
    if !compact {
        let caption = kit::text(tree, "LayoutAlignment::selection", name, 11.0, pk::IC_CANVAS, FontKind::Sans, None);
        tree.add_child(line, caption);
    }
}

fn build_linear(tree: &mut UiTree, body: UiNodeId, linear: LinearLayout, compact: bool) {
    toggle(tree, body, "LayoutReverseToggle", "Reverse Arrangement", linear.reverse_arrangement, true);
    hint(tree, body, "LayoutReverseHint", "Flips visual slot order only; draw & hit order follow Hierarchy", pk::MUTED);
    let [w, h] = if compact { ["W", "H"] } else { ["Width", "Height"] };
    let control = property(tree, body, "LayoutControlSizeRow", if compact { "Control Child Size" } else { "Control Size" });
    toggle(tree, control, "LayoutCtrlWidthToggle", w, linear.child_control_width, true);
    toggle(tree, control, "LayoutCtrlHeightToggle", h, linear.child_control_height, true);
    let expand = property(tree, body, "LayoutForceExpandRow", "Force Expand");
    toggle(tree, expand, "LayoutExpandWidthToggle", w, linear.child_force_expand_width, linear.child_control_width);
    toggle(tree, expand, "LayoutExpandHeightToggle", h, linear.child_force_expand_height, linear.child_control_height);
    if !linear.child_control_width || !linear.child_control_height {
        hint(tree, body, "LayoutForceExpand::requires", "(Requires Control Size)", pk::MUTED);
    }
}

fn build_grid(tree: &mut UiTree, state: &EditorState, body: UiNodeId, grid: GridLayout) {
    let [x, y] = grid.cell_size;
    let cells = pair_property(tree, body, "LayoutCellSizeRow", "Cell Size");
    pair_fields(tree, state, cells, [("LayoutCellX", "X", x), ("LayoutCellY", "Y", y)]);
    let [x, y] = grid.spacing;
    let spacing = pair_property(tree, body, "LayoutGridSpacingRow", "Grid Spacing");
    pair_fields(tree, state, spacing, [("LayoutGridSpaceX", "X", x), ("LayoutGridSpaceY", "Y", y)]);
    let corner = property(tree, body, "LayoutStartCornerRow", "Start Corner");
    pick(tree, state, corner, "LayoutStartCornerPickBtn", actions::CORNERS[match grid.start_corner {
        GridStartCorner::UpperLeft => 0, GridStartCorner::UpperRight => 1, GridStartCorner::LowerLeft => 2, GridStartCorner::LowerRight => 3,
    }]);
    let axis = property(tree, body, "LayoutStartAxisRow", "Start Axis");
    pick(tree, state, axis, "LayoutStartAxisPickBtn", actions::AXES[usize::from(grid.start_axis == GridStartAxis::Vertical)]);
    let line = property(tree, body, "LayoutConstraintRow", "Constraint");
    pick(tree, state, line, "LayoutConstraintPickBtn", actions::CONSTRAINTS[actions::constraint_index(grid.constraint)]);
    let count = if inspector_available_width(tree, body) < 365.0 {
        if compact(tree, body) { row(tree, body, "LayoutConstraintCountRow") } else { prop_row(tree, body, "LayoutConstraintCountRow", "") }
    } else { line };
    if let Some(value) = actions::constraint_count(grid.constraint) {
        field_in_row(tree, state, count, "LayoutConstraintCount", &value.to_string(), 24.0);
    } else {
        display_field(tree, count, "CanvasEdit_LayoutConstraintCount", "Auto", false);
    }
    if count == line {
        let field = *tree.get(count).unwrap().children.last().unwrap();
        tree.set_style(field, UiStyle { width: Some(54.0), flex_grow: 0.0, flex_shrink: 0.0, ..tree.get(field).unwrap().style });
    }
}

pub(crate) fn build_shared(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId) {
    let Some(entity) = state.inspected_entity() else { return };
    let targets = state.inspected_entities();
    if !targets.iter().all(|&e| components::exists(app, e, Kind::LayoutElement)) { return; }
    let open = !state.canvas_fields_folded.contains(actions::ELEMENT_FOLD);
    component_header(tree, state, parent, actions::ELEMENT_FOLD, Some((ic::LAYOUT_GRID, pk::IC_CANVAS)), "Layout Element", open, Some((actions::ELEMENT_MENU, ic::MORE_VERTICAL)));
    if !open { return; }
    let body = component_body(tree, parent, actions::ELEMENT_FOLD);
    let enabled = targets.iter().all(|&e| components::editable(state, e, Kind::LayoutElement));
    let ignore = common(state, app, |app, e| app.world.get::<UiLayoutElement>(e).unwrap().ignore_layout);
    let line = property(tree, body, "LayoutElemIgnoreToggle::row", "Ignore Layout");
    let check = checkbox_value(tree, "LayoutElemIgnoreToggle", ignore, enabled);
    tree.add_child(line, check);
    if ignore != Some(false) {
        let message = if ignore.is_some() { "Parent layout is ignored. Rect Transform controls size and position." } else { "Some objects ignore layout. Clear Ignore Layout to edit sizes together." };
        hint(tree, body, "LayoutElemIgnoredNote", message, pk::MUTED);
        return;
    }
    if let Some(grid) = targets.iter().find_map(|&e| {
        let group = app.world.get::<UiLayoutGroup>(app.world.get::<ParentEntity>(e)?.0)?;
        if group.enabled && let LayoutGroupKind::Grid(grid) = group.kind { Some(grid) } else { None }
    }) {
        let [w, h] = grid.cell_size.map(fmt_num);
        let text = if targets.len() == 1 { format!("Grid Layout Group uses its cell size ({w}×{h}). Override values preserved.") }
            else { "Grid Layout Group uses its cell size for its children. Size overrides are preserved.".into() };
        hint(tree, body, "LayoutGridIgnoreHint", &text, pk::WARN);
    }
    for (row_index, fields) in actions::OVERRIDES.iter().enumerate() {
        for (axis, &(id, check)) in fields.iter().enumerate() {
            let label = ["Min", "Preferred", "Flexible"][row_index];
            let suffix = ["W", "H"][axis];
            let line = property(tree, body, &format!("{id}Row"), &format!("{label} {suffix}"));
            let read = |app: &App, e| {
                let mut element = *app.world.get::<UiLayoutElement>(e).unwrap();
                *actions::field_override(&mut element, row_index, axis)
            };
            let checked = common(state, app, |app, e| read(app, e).is_some());
            let toggle = checkbox_value(tree, check, checked, enabled);
            tree.add_child(line, toggle);
            let text = match checked {
                Some(true) => common(state, app, read).flatten().map(fmt_num),
                Some(false) => common(state, app, |app, e| actions::fallback(&app.world, e, row_index, axis)).map(|(value, source)| format!("{source} ({})", fmt_num(value))),
                None => None,
            };
            let text = text.as_deref().unwrap_or("—");
            if checked == Some(true) && enabled {
                field_in_row(tree, state, line, id, text, 24.0);
            } else {
                display_field(tree, line, &format!("CanvasEdit_{id}"), text, false);
            }
            if row_index == 1 && let Some(min) = targets.iter().find_map(|&e| {
                let value = read(app, e)?;
                let mut element = *app.world.get::<UiLayoutElement>(e)?;
                let min = actions::field_override(&mut element, 0, axis).unwrap_or_else(|| actions::fallback(&app.world, e, 0, axis).0);
                (value < min).then_some(min)
            }) {
                let message = if targets.len() == 1 { format!("Effective preferred clamped to Min ({})", fmt_num(min)) } else { "Some preferred sizes are below their minimum.".into() };
                hint(tree, body, &format!("{id}::effective"), &message, pk::MUTED);
            }
        }
    }
    clamp_hint(tree, state, body, entity, true);
}

pub(crate) fn reveal_preferred(state: &mut EditorState, app: &mut App, previous: &UiTree) {
    let Some(field) = state.numeric_field.as_deref().filter(|field| matches!(*field, "LayoutPrefW" | "LayoutPrefH")) else { return };
    let Some(window) = crate::workspace::find_rect(previous, "EditorRoot") else { return };
    let tree = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), app, state, window.width, window.height);
    if let (Some(body), Some(target)) = (crate::workspace::find_rect(&tree, "InspectorBody"), crate::workspace::find_rect(&tree, &format!("CanvasEdit_{field}"))) {
        let offset = if target.y < body.y { target.y - body.y } else { (target.y + target.height - body.y - body.height + 6.0).max(0.0) };
        state.insp_scroll = (state.insp_scroll + offset).max(0.0);
    }
}
