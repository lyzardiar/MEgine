//! Native PinK Inspector for Canvas layout authoring.

use crate::canvas_layout_actions as actions;
use crate::insp_widgets::{checkbox_box, compact_inspector_section, component_header, fmt_num, inspector_available_width, prop_row, section_body};
use crate::inspector_2d::{field_in_row, field_in_row_with_prefix, label, number, pair};
use crate::kit;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, ParentEntity};
use me_scene::{GridLayout, GridStartAxis, GridStartCorner, LayoutGroupKind, LinearLayout, RectTransform, SceneName, UiLayoutElement, UiLayoutGroup};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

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
    if let Some(&element) = app.world.get::<UiLayoutElement>(entity) {
        let open = !state.canvas_fields_folded.contains(actions::ELEMENT_FOLD);
        component_header(tree, state, parent, actions::ELEMENT_FOLD, Some((ic::LAYOUT_GRID, pk::IC_CANVAS)), "Layout Element", open, Some((actions::ELEMENT_MENU, ic::MORE_VERTICAL)));
        if open {
            let body = component_body(tree, parent, actions::ELEMENT_FOLD);
            build_element(tree, app, state, body, entity, element);
        }
    }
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
    let color = if driven { pk::WARN } else { pk::MUTED };
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(24.0), pad: Some([7.0, 0.0, 6.0, 0.0]),
        align_items: Some(Align::Center), fill_color: if driven { DRIVEN_BG } else { pk::INPUT },
        border_color: if driven { pk::WARN } else { pk::INPUT_BORDER }, border_width: 1.0, corner_radius: 4.0, ..Default::default()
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

fn build_element(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, mut element: UiLayoutElement) {
    toggle(tree, body, "LayoutElemIgnoreToggle", "Ignore Layout", element.ignore_layout, true);
    if element.ignore_layout {
        hint(tree, body, "LayoutElemIgnoredNote", "Element ignores parent layout; authored RectTransform is active", pk::MUTED);
        return;
    }
    if let Some(parent) = app.world.get::<ParentEntity>(entity)
        && let Some(group) = app.world.get::<UiLayoutGroup>(parent.0)
        && group.enabled && let LayoutGroupKind::Grid(grid) = group.kind {
        let [w, h] = grid.cell_size.map(fmt_num);
        hint(tree, body, "LayoutGridIgnoreHint", &format!("ℹ Size overrides ignored while parent is Grid Layout Group (Cell {w}×{h}); values preserved."), pk::WARN);
    }
    for (row_index, fields) in actions::OVERRIDES.iter().enumerate() {
        for (axis, &(id, check)) in fields.iter().enumerate() {
            let label = ["Min", "Preferred", "Flexible"][row_index];
            let suffix = ["W", "H"][axis];
            let line = property(tree, body, &format!("{id}Row"), &format!("{label} {suffix}"));
            let value = *actions::field_override(&mut element, row_index, axis);
            let toggle = checkbox_box(tree, check, value.is_some());
            tree.add_child(line, toggle);
            if let Some(value) = value {
                field_in_row(tree, state, line, id, &fmt_num(value), 24.0);
                if row_index == 1 {
                    let min = actions::field_override(&mut element, 0, axis).unwrap_or_else(|| actions::fallback(&app.world, entity, 0, axis).0);
                    if value < min {
                        hint(tree, body, &format!("{id}::effective"), &format!("Effective preferred clamped to Min ({})", fmt_num(min)), pk::MUTED);
                    }
                }
            } else {
                let (fallback, source) = actions::fallback(&app.world, entity, row_index, axis);
                display_field(tree, line, &format!("CanvasEdit_{id}"), &format!("{source} ({})", fmt_num(fallback)), false);
            }
        }
    }
    clamp_hint(tree, state, body, entity, true);
}

fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, enabled: bool, color: [f32; 4]) {
    let node = kit::text_btn(tree, state, id, None, title, false, 24.0, true, false, if enabled { color } else { pk::MUTED });
    if !enabled {
        tree.get_mut(node).unwrap().kind = WidgetKind::Panel;
        tree.set_style(node, UiStyle { fill_color: pk::INPUT, ..tree.get(node).unwrap().style });
    }
    tree.add_child(parent, node);
}

pub(crate) fn build_driven_rect(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, rect: RectTransform) -> bool {
    let Some((parent, group)) = actions::driven_parent(app, entity) else { return false };
    let world = &app.world;
    let frame = actions::frame(world);
    let live_driver = frame.and_then(|frame| frame.layout_driver(entity)).filter(|driver| driver.parent == parent);
    let [width, height] = group.kind.control_axes();
    let parent_name = world.get::<SceneName>(parent).map_or("Layout Group", |name| name.0.as_str());
    let kind = actions::KINDS[actions::kind_index(group.kind)];
    let fields = match [width, height] {
        [true, true] => "Pos X/Y, Width, Height",
        [false, true] => "Locked: Pos X/Y, Height · Editable: Width",
        [true, false] => "Locked: Pos X/Y, Width · Editable: Height",
        [false, false] => "Locked: Pos X/Y · Editable: Width, Height",
    };
    compact(tree, body);
    let banner = tree.spawn("RectDrivenBanner::frame", WidgetKind::Panel, UiStyle {
        gap: 3.0, padding: 5.0, flex_shrink: 0.0, fill_color: DRIVEN_BG, border_width: 1.0, border_color: pk::WARN, corner_radius: 4.0, ..Default::default()
    });
    tree.add_child(body, banner);
    let banner_width = (inspector_available_width(tree, body) - 26.0).max(120.0);
    crate::canvas_binding_ui::wrapped_label(tree, banner, "RectDrivenBanner", &format!("🔗 Driven by '{parent_name}' ({kind}) — {fields}"), pk::WARN, banner_width);
    let narrow = inspector_available_width(tree, body) < 240.0;
    let buttons = if narrow { banner } else { row(tree, banner, "RectDrivenBanner::actions") };
    button(tree, state, buttons, "RectSelectLayoutParentBtn", "Select Parent", true, pk::IC_CANVAS);
    if !matches!(group.kind, LayoutGroupKind::Grid(_)) && (width || height) {
        button(tree, state, buttons, "RectEditPrefSizeBtn", if narrow { "Edit Pref Size" } else { "Edit Preferred Size" }, true, pk::PINK);
    }
    if let Some(driver) = live_driver {
        let line = row(tree, banner, "LayoutSiblingOrderRow");
        label(tree, line, "LayoutSiblingOrderRow::slot", &format!("Slot #{} of {}", driver.slot_index + 1, driver.slot_count), pk::MUTED);
        let buttons = if inspector_available_width(tree, body) < 300.0 { row(tree, banner, "LayoutSiblingOrderRow::actions") } else { line };
        button(tree, state, buttons, "LayoutMovePrevBtn", "↑ Earlier", driver.slot_index > 0, pk::TEXT);
        button(tree, state, buttons, "LayoutMoveNextBtn", "↓ Later", driver.slot_index + 1 < driver.slot_count, pk::TEXT);
    }

    let slot = live_driver.and_then(|_| frame?.layout_slot(entity));
    let node = live_driver.and_then(|_| frame?.node(entity));
    let runtime = slot.zip(node).map(|(slot, node)| actions::rect_for_slot(rect, slot, node.parent_local_rect));
    let size = slot.map(|slot| slot.size().to_array());
    let anchor = prop_row(tree, body, "RectAnchorPresetRow", "Anchor");
    display_field(tree, anchor, "RectAnchorPresetBtn", "🔗 Layout Slot", true);
    let mut stretched = false;
    for (axis, controlled) in [width, height].into_iter().enumerate() {
        let pos = runtime.map(|r| r.anchored_position[axis]);
        driven_number(tree, body, ["RectPosX", "RectPosY"][axis], ["Pos X", "Pos Y"][axis], pos);
        if rect.anchor_min[axis] < rect.anchor_max[axis] {
            let offsets = runtime.map(|r| [r.anchored_position[axis] - r.pivot[axis] * r.size_delta[axis], -r.anchored_position[axis] - (1.0 - r.pivot[axis]) * r.size_delta[axis]]);
            driven_number(tree, body, ["RectLeft", "RectBottom"][axis], ["Left", "Bottom"][axis], offsets.map(|v| v[0]));
            driven_number(tree, body, ["RectRight", "RectTop"][axis], ["Right", "Top"][axis], offsets.map(|v| v[1]));
        }
        let id = ["RectWidth", "RectHeight"][axis];
        let title = ["Width", "Height"][axis];
        let stretch = rect.anchor_min[axis] < rect.anchor_max[axis];
        if controlled {
            driven_number(tree, body, id, title, size.map(|v| v[axis]));
        } else if stretch {
            let line = prop_row(tree, body, &format!("{id}Row"), title);
            let value = size.map_or_else(|| "—".to_owned(), |size| format!("{} px", fmt_num(size[axis])));
            display_field(tree, line, &format!("CanvasEdit_{id}"), &value, false);
            stretched = true;
        } else {
            number(tree, state, body, id, title, rect.size_delta[axis]);
        }
    }
    if stretched { button(tree, state, body, "RectConvertPointAnchorBtn", "Use Fixed Size", size.is_some(), pk::OK); }
    let anchors = slot.zip(node).map(|(slot, node)| {
        let parent = node.parent_local_rect;
        let size = parent.size().to_array();
        [slot.min, slot.max].map(|edge| std::array::from_fn::<_, 2, _>(|axis| {
            (size[axis] > 0.0).then(|| (edge[axis] - parent.min[axis]) / size[axis])
        }))
    });
    for (index, (ids, caption)) in [
        (["AnchorMinX", "AnchorMinY"], "Anchor Min"),
        (["AnchorMaxX", "AnchorMaxY"], "Anchor Max"),
    ].into_iter().enumerate() {
        let line = property(tree, body, &format!("{}Row", ids[0]), caption);
        for (axis, id) in ids.into_iter().enumerate() {
            let value = anchors.and_then(|values| values[index][axis]);
            display_field(tree, line, &format!("CanvasEdit_{id}"), &locked_value(value), true);
        }
    }
    let [px, py] = rect.anchored_position.map(fmt_num);
    let [sw, sh] = rect.size_delta.map(fmt_num);
    let wrap = (inspector_available_width(tree, body) - 16.0).max(120.0);
    crate::canvas_binding_ui::wrapped_label_size(tree, body, "RectAuthoredSummary", &format!("Authored Rect preserved: Pos ({px}, {py}) · Size ({sw}, {sh})"), pk::MUTED, wrap, 10.5);
    pair(tree, state, body, ["PivotX", "PivotY"], "Pivot", rect.pivot);
    true
}

fn driven_number(tree: &mut UiTree, body: UiNodeId, id: &str, title: &str, value: Option<f32>) {
    let line = prop_row(tree, body, &format!("{id}Row"), title);
    display_field(tree, line, &format!("CanvasEdit_{id}"), &locked_value(value), true);
}

fn locked_value(value: Option<f32>) -> String {
    value.map_or_else(|| "🔗 —".to_owned(), |value| format!("🔗 {}", fmt_num(value)))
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
