//! Navigation dock and its Scene-only visibility controls.

mod object;
mod surface;

pub(crate) use surface::build_surface;
pub(crate) use object::refresh as refresh_object;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use object::refresh_geometry as refresh_object_geometry;

use crate::{canvas_binding_ui::wrapped_label, insp_widgets, kit, nav_actions, state::EditorState, theme_ext::{hex, pk}, tool_state::FocusedInput};
use me_app::App;
use me_ecs::Entity;
use me_scene::{NavAreaFilter3D, NavMeshAssetStatus3D, NavMeshRegistry3D, NavPathResult3D, NavPathStatus3D};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const COMPLETE_COLOR: [f32; 4] = hex(0x57E389);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab { #[default] Bake, Object, PathPreview }

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn("NavPanel", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true, ..Default::default() });
    let tabs = kit::row(tree, "NavTabs", 30.0, 4.0, [8.0, 8.0]);
    tree.get_mut(tabs).unwrap().style.fill_color = pk::TITLE;
    for (id, title, tab) in [
        ("NavTab_Bake", "Bake", Tab::Bake),
        ("NavTab_Object", "Object", Tab::Object),
        ("NavTab_PathPreview", if w < 280.0 { "Preview" } else { "Path Preview" }, Tab::PathPreview),
    ] {
        let active = state.nav.tab == tab;
        let node = button(tree, state, tabs, id, title, true, active, if active { pk::PINK } else { pk::TEXT });
        tree.set_style(node, UiStyle { height: Some(24.0), ..tree.get(node).unwrap().style });
    }
    tree.add_child(root, tabs);
    let divider = kit::hline(tree, "NavTabs::divider");
    tree.add_child(root, divider);
    let scroll = tree.spawn("NavPanelScroll", WidgetKind::Panel, UiStyle { width: Some(w), height: Some((h - 31.0).max(0.0)), clip_children: true, corner_radius: 0.0, ..Default::default() });
    let body = tree.spawn("NavPanelContent", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, absolute_pos: Some([0.0, -state.nav.scroll]), width: Some(w),
        pad: Some([8.0, 8.0, 8.0, 8.0]), gap: 5.0, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(scroll, body);
    tree.add_child(root, scroll);
    match state.nav.tab {
        Tab::Bake => surface::bake_tab(tree, app, state, body, w),
        Tab::Object => object::build(tree, app, state, body, w),
        Tab::PathPreview => preview(tree, app, state, body, w),
    }
    root
}

fn preview(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, w: f32) {
    let nav = &state.nav;
    let editable = !state.is_playing;
    toggle(tree, state, parent, "NavPreviewEnableToggle", "Enable Preview", nav.enabled, editable);
    for (prefix, title, value, use_selected) in [
        ("NavPreviewStart", "Start XYZ", nav.start.to_array(), "NavPreviewUseStart"),
        ("NavPreviewGoal", "Target XYZ", nav.goal.to_array(), "NavPreviewUseGoal"),
        ("NavPreviewExtents", "Query Extents XYZ", nav.options.query_extents, ""),
    ] {
        vector(tree, state, parent, None, prefix, title, value, w, editable, false);
        if !use_selected.is_empty() { button(tree, state, parent, use_selected, "Use Selected", editable && state.selected.is_some(), false, pk::TEXT); }
    }
    toggle(tree, state, parent, "NavPreviewAllowPartialToggle", "Allow Partial", nav.options.allow_partial, editable);
    if let Some(error) = nav.error.as_deref().filter(|_| nav.error_field.as_deref().is_some_and(|field| field.starts_with("NavPreview"))) {
        wrapped_label(tree, parent, "NavPreviewError", error, pk::ERR, w - 20.0);
    }
    if !nav.enabled { return; }
    wrapped_label(tree, parent, "NavPreviewPickHelp::lbl", "Scene pick · Shift+click Start · Ctrl+click Target", pk::MUTED, w - 20.0);
    let registry = app.world.get_resource::<NavMeshRegistry3D>();
    if registry.is_some_and(|registry| registry.loaded_mesh.is_some()) { area_filter(tree, app, state, parent, w); }
    let result = nav_actions::preview_result(app, state);
    let (message, color) = path_feedback(&result, registry, nav.start, nav.goal, nav.options.query_extents, &nav.area_filter);
    wrapped_label(tree, parent, "NavPreviewResultCard", &message, color, w - 20.0);
    match result.status {
        NavPathStatus3D::Unreachable => { button(tree, state, parent, "NavEnablePartialBtn", "Enable Allow Partial", editable, false, pk::WARN); }
        NavPathStatus3D::NavMeshUnavailable => { button(tree, state, parent, "NavTab_Bake", "Go to Bake Tab", true, false, pk::TEXT); }
        _ => {}
    }
}

fn area_filter(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, w: f32) {
    let nav = &state.nav;
    let divider = kit::hline(tree, "NavPreviewAreaDivider");
    tree.add_child(parent, divider);
    let marker = if nav.area_open { "▾" } else { "▸" };
    let title = format!("{marker} Area Filter · {}/{} allowed", nav.area_filter.area_mask().count_ones(), me_scene::NAV_AREA_COUNT_3D);
    button(tree, state, parent, "NavPreviewAreaToggle", &title, true, nav.area_open, pk::TEXT);
    let dirty = nav_actions::areas::dirty(app);
    if dirty { wrapped_label(tree, parent, "NavPreviewAreasUnsaved", "Unsaved polygon areas", pk::WARN, w - 20.0); }
    if !nav.area_open { return; }
    number(tree, state, parent, None, "NavPreviewAreaId", "Area ID (0–31)", f32::from(nav.area_id), w, true);
    number(tree, state, parent, None, "NavPreviewAreaCost", "Cost Multiplier", nav.area_filter.area_cost(nav.area_id).unwrap_or(1.0), w, true);
    toggle(tree, state, parent, "NavPreviewAreaInclude", "Include Area", nav.area_filter.allows_area(nav.area_id), true);
    let start = nav_actions::start_polygon_area(app, state);
    let probe = start.map_or_else(|| "Pick a Start on the loaded NavMesh.".to_owned(), |(poly, area)| format!("Start polygon #{poly} · Area {area}"));
    wrapped_label(tree, parent, "NavPreviewAreaProbe", &probe, pk::MUTED, w - 20.0);
    if state.is_playing {
        let selected = state.selected.and_then(|agent| me_scene::nav_agent_area_filter_3d(&app.world, agent));
        let applied = selected == Some(nav.area_filter);
        let label = if applied { "Filter Applied to Agent" } else { "Apply to Selected Agent" };
        button(tree, state, parent, "NavPreviewAreaApplyAgent", label, selected.is_some() && !applied, applied, pk::TEXT);
    } else {
        button(tree, state, parent, "NavPreviewAreaMarkStart", "Mark Start Polygon", start.is_some_and(|(_, area)| area != nav.area_id), false, pk::TEXT);
        let actions = if w < 220.0 { parent } else {
            let row = kit::row(tree, "NavPreviewAreaActions", 26.0, 5.0, [0.0, 0.0]);
            tree.add_child(parent, row);
            row
        };
        let target = dirty.then(|| nav_actions::areas::save_target(state, app));
        button(tree, state, actions, "NavPreviewAreaSave", "Save Areas", target.is_some_and(|result| result.is_ok()), false, pk::TEXT);
        button(tree, state, actions, "NavPreviewAreaRevert", "Revert Areas", dirty, false, pk::TEXT);
        if let Some(Err(reason)) = target { wrapped_label(tree, parent, "NavPreviewAreaSaveReason", reason, pk::MUTED, w - 20.0); }
    }
    button(tree, state, parent, "NavPreviewAreaReset", "Reset Filter", nav.area_filter != NavAreaFilter3D::DEFAULT, false, pk::TEXT);
    wrapped_label(tree, parent, "NavPreviewAreaScope", "Save Areas stores polygon marks in a new NavMesh asset. Filter and cost affect previews. Agent filters reset on Stop.", pk::MUTED, w - 20.0);
}

fn path_feedback(result: &NavPathResult3D, registry: Option<&NavMeshRegistry3D>, start: me_base::Vec3, goal: me_base::Vec3, extents: [f32; 3], filter: &NavAreaFilter3D) -> (String, [f32; 4]) {
    let island = |poly: Option<u32>| poly.and_then(|p| registry?.effective_mesh()?.polygons().get(p as usize))
        .map_or_else(|| "—".into(), |p| format!("#{}", p.island_id));
    let from = island(result.start_poly);
    let arc = || result.waypoints.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
    let excluded = |point| filter.area_mask() != u32::MAX && registry.and_then(|r| r.project_point_filtered(point, extents, &NavAreaFilter3D::DEFAULT)).is_some();
    match result.status {
        NavPathStatus3D::Complete => {
            let arc = arc();
            (format!("✓ Complete · {} waypoints · Arc length {arc:.3} m · Island {from} (poly {:?} → {:?})", result.waypoints.len(), result.start_poly, result.end_poly), COMPLETE_COLOR)
        }
        NavPathStatus3D::Partial => {
            let p = result.waypoints.last().copied().unwrap_or(goal);
            (format!("⚠ Partial · Reached closest point ({:.4}, {:.4}, {:.4}) on Island {from} · Arc length {:.3} m · {:.2} m from target", p.x, p.y, p.z, arc(), p.distance(goal)), pk::WARN)
        }
        NavPathStatus3D::Unreachable if filter.area_mask() != u32::MAX => ("✖ Unreachable · No route through enabled areas".into(), pk::ERR),
        NavPathStatus3D::Unreachable => {
            let to = registry.and_then(|r| r.project_point_filtered(goal, extents, filter)).map(|hit| hit.island_id)
                .map_or_else(|| "—".into(), |id| format!("#{id}"));
            (format!("✖ Unreachable · Start (Island {from}) and Target (Island {to}) have no portal path (Allow Partial is OFF)"), pk::ERR)
        }
        NavPathStatus3D::InvalidStart if excluded(start) => ("✖ InvalidStart · Start is excluded by the area filter".into(), pk::ERR),
        NavPathStatus3D::InvalidTarget if excluded(goal) => ("✖ InvalidTarget · Target is excluded by the area filter".into(), pk::ERR),
        NavPathStatus3D::InvalidStart => (format!("✖ InvalidStart · Start has no NavMesh polygon within extents {extents:?} m"), pk::ERR),
        NavPathStatus3D::InvalidTarget => (format!("✖ InvalidTarget · Target has no NavMesh polygon within extents {extents:?} m"), pk::ERR),
        NavPathStatus3D::NavMeshUnavailable => ("✖ NavMeshUnavailable · No valid NavMesh loaded".into(), pk::ERR),
    }
}

pub(crate) fn overlay(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, w: f32, h: f32) {
    if !nav_actions::visible(app, state) || w < 76.0 || h < 50.0 { return; }
    let registry = app.world.get_resource::<NavMeshRegistry3D>();
    let stale = registry.is_some_and(|registry| registry.status == NavMeshAssetStatus3D::StaleGeometry);
    let notice = "⚠ Out of Date";
    let notice_width = kit::measure(notice, 12.0, FontKind::Sans) + 2.0;
    let rebake_width = kit::text_btn_width("Rebake", false, false);
    let stale_width = stale.then_some(notice_width + rebake_width + 6.0).unwrap_or(0.0);
    let width = (w - 16.0).min(278.0 + stale_width);
    let bar = kit::row(tree, "NavSceneOverlayBar", 28.0, 3.0, [4.0, 4.0]);
    tree.set_style(bar, UiStyle {
        width: Some(width), absolute_pos: Some([w - width - 8.0, h - 36.0]), overlay: true,
        corner_radius: 0.0, fill_color: pk::FLOAT_BG, border_color: pk::INPUT_BORDER, border_width: 1.0, ..tree.get(bar).unwrap().style
    });
    if stale {
        let msg = kit::text(tree, "NavSceneOverlayBar::stale", notice, 12.0, pk::WARN, FontKind::Sans, Some(notice_width));
        tree.add_child(bar, msg);
        let editable = registry.and_then(|registry| registry.active_surface).is_some_and(|owner| nav_actions::surface_editable(state, app, owner));
        let rebake = button(tree, state, bar, "NavSceneQuickRebakeBtn", "Rebake", editable, false, pk::WARN);
        let style = &mut tree.get_mut(rebake).unwrap().style;
        style.width = Some(rebake_width.min(width - 20.0));
        style.flex_grow = 0.0;
    }
    let ids = ["NavOverlayMeshToggle", "NavOverlayIslandsToggle", "NavOverlayPathToggle"];
    let labels = |[mesh, islands, path]: [&str; 3]| [(mesh, state.nav.mesh), (islands, state.nav.islands), (path, state.nav.path)]
        .map(|(title, checked)| (format!("{} {title}", if checked { "✓" } else { "□" }), checked));
    let full = labels(["NavMesh", "Islands", "Agent & Path"]);
    let budget = width - 14.0 - stale_width;
    let preferred = |label: &str| kit::text_btn_width(label, false, false);
    let labels = if full.iter().map(|(label, _)| preferred(label)).sum::<f32>() <= budget { full } else { labels(["Mesh", "Islands", "Path"]) };
    let total = labels.iter().map(|(label, _)| preferred(label)).sum::<f32>();
    for (id, (label, checked)) in ids.into_iter().zip(labels) {
        let node = button(tree, state, bar, id, &label, true, checked, pk::TEXT);
        tree.get_mut(node).unwrap().style.width = Some(preferred(&label) * (budget / total).clamp(0.0, 1.0));
    }
    tree.add_child(parent, bar);
}

pub(super) fn gate(tree: &mut UiTree, node: UiNodeId, enabled: bool) {
    if !enabled {
        let node = tree.get_mut(node).unwrap();
        node.kind = WidgetKind::Panel;
        node.style.hit_test_transparent = true;
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, enabled: bool, active: bool, color: [f32; 4]) -> UiNodeId {
    let node = kit::text_btn(tree, state, id, None, title, false, 26.0, true, active, if enabled { color } else { pk::DIM });
    let row = tree.get(parent).unwrap().style.direction == FlexDir::Row;
    let mut style = tree.get(node).unwrap().style;
    style.width = row.then_some(0.0);
    style.flex_grow = 1.0;
    style.corner_radius = 0.0;
    style.clip_children = true;
    tree.set_style(node, style);
    gate(tree, node, enabled);
    tree.add_child(parent, node);
    node
}

pub(super) fn toggle(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, checked: bool, editable: bool) {
    let marker = if checked { "✓" } else { "□" };
    button(tree, state, parent, id, &format!("{marker} {title}"), editable, checked, pk::TEXT);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn number(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, owner: Option<Entity>, id: &str, title: &str, value: f32, w: f32, editable: bool) {
    let scrub = editable && (id.starts_with("NavAgent_") || id.starts_with("NavObstacle"));
    let row = if w < 280.0 || scrub {
        let row = tree.spawn(format!("{id}::row"), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 2.0, ..Default::default() });
        let label = if scrub {
            kit::text_btn(tree, state, &format!("NavScrub_{id}"), None, title, false, 22.0, true, false, pk::TEXT)
        } else { kit::text(tree, format!("{id}::lbl"), title, 12.0, pk::TEXT, FontKind::Sans, None) };
        tree.add_child(row, label);
        tree.add_child(parent, row);
        row
    } else {
        crate::canvas_binding_ui::property_row(tree, parent, &format!("{id}::row"), title)
    };
    let input = insp_widgets::field_box(tree, id, editable && state.hovered == id);
    let focused = editable && state.focused_input == FocusedInput::InspectorCanvas && state.nav.field_owner == owner && state.numeric_field.as_deref() == Some(id);
    let invalid = state.nav.error_field.as_deref() == Some(id);
    let mut style = tree.get(input).unwrap().style;
    style.height = Some(24.0);
    style.clip_children = true;
    if w < 280.0 { style.width = None; style.flex_grow = 0.0; }
    if invalid { style.border_color = pk::ERR; } else if focused { style.border_color = pk::PINK; }
    tree.set_style(input, style);
    let value = if focused {
        insp_widgets::number_display::line(tree, id, "draft", "", crate::name_edit::display(state), 22.0, 12.5)
    } else {
        let value = if matches!(id, "NavPreviewAreaId" | "NavPreviewAreaCost") { value.to_string() } else { format!("{value:.4}") };
        kit::text_grow(tree, format!("{id}::value"), &value, 12.0, if editable { pk::HI } else { pk::MUTED }, FontKind::Sans)
    };
    tree.add_child(input, value);
    gate(tree, input, editable);
    tree.add_child(row, input);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn vector(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, owner: Option<Entity>, prefix: &str, title: &str, values: [f32; 3], w: f32, editable: bool, inspector: bool) {
    wrapped_label(tree, parent, &format!("{prefix}::title"), title, pk::TEXT, w - 20.0);
    let target = if w < 240.0 { parent } else {
        let row = kit::row(tree, format!("{prefix}::axes"), 44.0, 4.0, [0.0, 0.0]);
        tree.set_style(row, UiStyle { align_items: Some(Align::Stretch), ..tree.get(row).unwrap().style });
        tree.add_child(parent, row);
        row
    };
    for (axis, value) in ["X", "Y", "Z"].into_iter().zip(values) {
        let parent = if w < 240.0 { target } else {
            let col = tree.spawn(format!("{prefix}::{axis}"), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(0.0), flex_grow: 1.0, ..Default::default() });
            tree.add_child(target, col);
            col
        };
        let field = format!("{prefix}_{axis}");
        let field = if let Some(entity) = owner.filter(|_| inspector) { format!("{field}@{}", entity.to_bits()) } else { field };
        number(tree, state, parent, owner, &field, axis, value, 200.0, editable);
    }
}

pub(crate) fn register_focus(tree: &UiTree, state: &EditorState, controls: &crate::workspace::final_controls::FinalControls) {
    let mut fields: Vec<_> = controls.navigation.iter(tree).filter(|(_, node)| matches!(node.kind, WidgetKind::Button { .. }) && nav_actions::is_field(&node.name))
        .map(|(_, node)| (&node.name, node.computed_rect)).collect();
    fields.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
    *state.nav.focus_order.borrow_mut() = fields.into_iter().map(|(name, _)| name.clone()).collect();
    let limit = controls.navigation.rect(tree, "NavPanelContent").zip(controls.navigation.rect(tree, "NavPanelScroll"))
        .map_or(0.0, |(body, scroll)| (body.height - scroll.height).max(0.0));
    state.nav.scroll_max.set(limit);
}
