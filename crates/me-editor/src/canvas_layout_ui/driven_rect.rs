//! Inspector rendering for layout-owned Rect Transform fields.

use super::*;
use me_scene::{RectTransform, SceneName};

fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, enabled: bool, color: [f32; 4]) {
    let node = kit::text_btn(tree, state, id, None, title, false, 24.0, true, false, if enabled { color } else { pk::MUTED });
    if !enabled {
        tree.get_mut(node).unwrap().kind = WidgetKind::Panel;
        tree.set_style(node, UiStyle { fill_color: pk::INPUT, ..tree.get(node).unwrap().style });
    }
    tree.add_child(parent, node);
}

pub(crate) fn build_driven_rect(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, rect: RectTransform) -> bool {
    let sources = [0, 1].map(|axis| actions::content_fit::source(app, entity, axis));
    let fitted = sources.map(|source| matches!(source, Source::SelfFitter | Source::AspectRatioFitter));
    let parent = actions::driven_parent(app, entity);
    if !fitted.contains(&true) && parent.is_none() { return false; }
    let world = &app.world;
    let frame = actions::frame(world);
    let live = [0, 1].map(|axis| frame.and_then(|frame| frame.layout_axis(entity, axis)).map(|info| info.final_size));
    let parent_name = parent.and_then(|(parent, _)| world.get::<SceneName>(parent)).map_or("Layout Group", |name| name.0.as_str());
    let axis_info = [0, 1].map(|axis| match sources[axis] {
        Source::ParentGroup => format!("🔗 Driven by '{parent_name}'"),
        Source::SelfFitter => {
            let mode = world.get::<me_scene::ContentSizeFitter>(entity).map_or("Fit", |fitter| actions::content_fit::caption(actions::content_fit::mode(*fitter, axis)));
            format!("📐 Driven by ContentSizeFitter ({mode})")
        }
        Source::AspectRatioFitter => format!("Driven by {}", aspect::TITLE),
        source => content_fit::source_label(source).into(),
    });
    compact(tree, body);
    let banner_color = if parent.is_some() { pk::WARN } else { pk::IC_CANVAS };
    let banner = tree.spawn("RectDrivenBanner::frame", WidgetKind::Panel, UiStyle {
        gap: 3.0, padding: 5.0, flex_shrink: 0.0, fill_color: if parent.is_some() { DRIVEN_BG } else { content_fit::FIT_BG },
        border_width: 1.0, border_color: banner_color, corner_radius: 4.0, ..Default::default()
    });
    tree.add_child(body, banner);
    let banner_width = (inspector_available_width(tree, body) - 26.0).max(120.0);
    let message = if let Some((_, group)) = parent.filter(|_| !fitted.contains(&true)) {
        let fields = match group.kind.control_axes() {
            [true, true] => "Pos X/Y, Width, Height",
            [false, true] => "Locked: Pos X/Y, Height · Editable: Width",
            [true, false] => "Locked: Pos X/Y, Width · Editable: Height",
            [false, false] => "Locked: Pos X/Y · Editable: Width, Height",
        };
        format!("🔗 Driven by '{parent_name}' ({}) — {fields}", actions::KINDS[actions::kind_index(group.kind)])
    } else { format!("X: {}  |  Y: {}", axis_info[0], axis_info[1]) };
    crate::canvas_binding_ui::wrapped_label(tree, banner, "RectDrivenBanner", &message, banner_color, banner_width);
    let Some((parent, group)) = parent else {
        let root = world.get::<me_scene::UiCanvas>(entity).is_some();
        let aspect = frame.and_then(|frame| frame.aspect_fit_status(entity));
        let position = aspect.map_or([Source::AuthoredRect; 2], |status| status.position_sources);
        let effective = aspect.zip(frame.and_then(|frame| frame.node(entity))).map(|(status, node)| actions::rect_for_slot(rect, status.unscrolled_rect, node.parent_local_rect));
        if !root { crate::inspector_2d::anchor_preset_button(tree, state, body, &rect); }
        for axis in 0..2 {
            if fitted[axis] {
                let id = ["RectPosX", "RectPosY"][axis];
                let title = ["Pos X", "Pos Y"][axis];
                if position[axis] == Source::AspectRatioFitter {
                    let row = property(tree, body, &format!("{id}Row"), title);
                    let value = effective.map_or_else(|| "—".into(), |r| fmt_num(r.anchored_position[axis]));
                    display_field_source(tree, row, &format!("CanvasEdit_{id}"), &value, position[axis]);
                } else if !root { number(tree, state, body, id, title, rect.anchored_position[axis]); }
                fitted_number(tree, body, axis, live[axis], sources[axis]);
            } else if root {
                number(tree, state, body, ["RectWidth", "RectHeight"][axis], ["Width", "Height"][axis], rect.size_delta[axis]);
            } else {
                crate::inspector_2d::authored_axis(tree, state, body, &rect, axis);
            }
        }
        if !root {
            pair(tree, state, body, ["AnchorMinX", "AnchorMinY"], "Anchor Min", rect.anchor_min);
            pair(tree, state, body, ["AnchorMaxX", "AnchorMaxY"], "Anchor Max", rect.anchor_max);
        }
        authored_summary(tree, body, rect, true);
        pair(tree, state, body, ["PivotX", "PivotY"], "Pivot", rect.pivot);
        return true;
    };
    let live_driver = frame.and_then(|frame| frame.layout_driver(entity)).filter(|driver| driver.parent == parent);
    let [width, height] = sources.map(|source| source == Source::ParentGroup);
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
        if fitted[axis] {
            fitted_number(tree, body, axis, live[axis], sources[axis]);
            continue;
        }
        if rect.anchor_min[axis] < rect.anchor_max[axis] {
            let offsets = runtime.map(|r| [r.anchored_position[axis] - r.pivot[axis] * r.size_delta[axis], -r.anchored_position[axis] - (1.0 - r.pivot[axis]) * r.size_delta[axis]]);
            if axis == 0 {
                driven_number(tree, body, "RectLeft", "Left", offsets.map(|v| v[0]));
                driven_number(tree, body, "RectRight", "Right", offsets.map(|v| v[1]));
            } else {
                driven_number(tree, body, "RectTop", "Top", offsets.map(|v| v[1]));
                driven_number(tree, body, "RectBottom", "Bottom", offsets.map(|v| v[0]));
            }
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
    authored_summary(tree, body, rect, fitted.contains(&true));
    pair(tree, state, body, ["PivotX", "PivotY"], "Pivot", rect.pivot);
    true
}

fn authored_summary(tree: &mut UiTree, body: UiNodeId, rect: RectTransform, fit: bool) {
    let [sw, sh] = rect.size_delta.map(fmt_num);
    if fit {
        content_fit::wrap(tree, body, "RectAuthoredSummary", &format!("Authored Size preserved: W {sw}, H {sh}"), pk::MUTED);
    } else {
        let [px, py] = rect.anchored_position.map(fmt_num);
        let width = (inspector_available_width(tree, body) - 16.0).max(120.0);
        crate::canvas_binding_ui::wrapped_label_size(tree, body, "RectAuthoredSummary", &format!("Authored Rect preserved: Pos ({px}, {py}) · Size ({sw}, {sh})"), pk::MUTED, width, 10.5);
    }
}

fn fitted_number(tree: &mut UiTree, body: UiNodeId, axis: usize, size: Option<f32>, source: Source) {
    let id = ["RectWidth", "RectHeight"][axis];
    let row = property(tree, body, &format!("{id}Row"), ["Fitted Width", "Fitted Height"][axis]);
    let size = size.map_or_else(|| "—".to_owned(), fmt_num);
    display_field_source(tree, row, &format!("CanvasEdit_{id}"), &format!("📐 {size} px"), source);
}

fn driven_number(tree: &mut UiTree, body: UiNodeId, id: &str, title: &str, value: Option<f32>) {
    let line = prop_row(tree, body, &format!("{id}Row"), title);
    display_field(tree, line, &format!("CanvasEdit_{id}"), &locked_value(value), true);
}

fn locked_value(value: Option<f32>) -> String {
    value.map_or_else(|| "🔗 —".to_owned(), |value| format!("🔗 {}", fmt_num(value)))
}
