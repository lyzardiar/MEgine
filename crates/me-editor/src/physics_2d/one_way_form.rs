//! Inspector layout, collision diagnostics, and live one-way status.

use super::form::Form;
use super::one_way::{ARC_SLIDER, FOLD, PEN_SCRUB, PRESETS, sensor, valid_up};
use super::one_way_gizmo::{anchor, runtime_status, world_up};
use super::{Field, SOLID, collider_issue};
use crate::insp_widgets::{SLIDER_FRACTIONS, component_header_checkable, field_box, fmt_num};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ecs::Entity;
use me_physics::{Collider2D, OneWayPlatform2D, TilemapCollider2D};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity) {
    let Some(&platform) = form.app.world.get::<OneWayPlatform2D>(entity) else { return; };
    let open = !form.state.canvas_fields_folded.contains(FOLD);
    let (enabled, menu) = if form.state.is_playing { ("P2OneWayEnabled::readonly", "P2OneWayMenu::readonly") } else { ("P2OneWayEnabled", "P2OneWayMenu") };
    component_header_checkable(tree, form.state, parent, FOLD, enabled, platform.enabled, Some((ic::CHEVRON_UP, SOLID)), "One-Way Platform 2D", open, menu);
    if !open { return; }
    let section = form.section(tree, parent, "P2OneWaySection");
    if form.width < 260.0 {
        let style = tree.get(section).unwrap().style;
        tree.set_style(section, UiStyle { pad: Some([11.0, 2.0, 11.0, 8.0]), ..style });
    }
    let editable = platform.enabled && !form.state.is_playing;
    let effective = platform.sanitized();
    diagnostics(tree, form, section, entity, editable);
    form.number(tree, section, Field::OneWayUp, "Local Up");
    presets(tree, form, section, effective.local_up, editable);
    let summary = world_up(&form.app.world, entity, platform).map_or_else(|| "Unavailable".into(), |normal| {
        let ceiling = if normal.y < -0.7 { " [Inverted Ceiling]" } else { "" };
        format!("({:.2}, {:+.2}) · Angle {:.1}°{ceiling}", display_zero(normal.x), display_zero(normal.y), normal.y.atan2(normal.x).to_degrees().rem_euclid(360.0))
    });
    form.message(tree, section, "P2OneWayWorldNormalTitle", "Effective World Up", if editable { pk::TEXT } else { pk::MUTED });
    form.message(tree, section, "P2OneWayWorldNormal::lbl", &summary, if platform.enabled { pk::HI } else { pk::MUTED });
    arc(tree, form, section, effective.surface_arc_deg, editable);
    form.number(tree, section, Field::OneWayPenetration, "Max Penetration (m)");
    if form.state.is_playing {
        let (hooked, actors) = runtime_status(&form.app.world, entity);
        let summary = if actors == 0 { format!("{} · Pass-through: 0", if hooked { "Active" } else { "Inactive" }) }
            else { format!("Pass-through active: {actors} {}", if actors == 1 { "actor" } else { "actors" }) };
        form.message(tree, section, "P2OneWayTelemetryTitle", "Runtime Status", pk::TEXT);
        form.message(tree, section, "P2OneWayTelemetry::lbl", &summary, if actors > 0 { pk::WARN } else { pk::MUTED });
    }
}

fn display_zero(value: f32) -> f32 { if value.abs() < 0.005 { 0.0 } else { value } }

fn diagnostics(tree: &mut UiTree, form: &Form<'_>, section: UiNodeId, entity: Entity, editable: bool) {
    let world = &form.app.world;
    let collider = world.get::<Collider2D>(entity);
    let tilemap = world.get::<TilemapCollider2D>(entity);
    if collider.is_none() && tilemap.is_none() {
        warning(tree, form, section, "P2OneWayMissingColWarn",
            "⚠ Add a solid Collider 2D or Tilemap Collider 2D to enable one-way collision.", "P2OneWayAddBoxColBtn", "Add Box Collider 2D", editable);
    } else if !EditorState::is_entity_active(form.app, entity) || (!collider.is_some_and(|c| c.enabled) && !tilemap.is_some_and(|c| c.enabled)) {
        diagnostic_line(tree, form, section, "P2OneWayStandby", "Standby · Collider disabled or GameObject inactive in Hierarchy", pk::MUTED);
    } else if sensor(world, entity) {
        warning(tree, form, section, "P2OneWaySensorWarn",
            "⚠ Collider is Trigger Sensor — One-Way solid blocking is ignored (Trigger events stay two-sided).", "P2OneWayConvertSolidBtn", "Disable Is Trigger", editable);
    } else if let Some((_, issue)) = collider.and_then(|c| collider_issue(form.app, entity, c)) {
        if form.state.canvas_fields_folded.contains("P2FoldCollider") { form.message(tree, section, "P2ColliderIssue", issue, pk::ERR); }
    } else if tilemap.is_some_and(|c| c.enabled) {
        if anchor(world, entity).is_some() {
            diagnostic_line(tree, form, section, "P2OneWayTilemapHint", "Shared across all solid Tilemap chunks", super::SENSOR);
        } else {
            form.message(tree, section, "P2ColliderIssue", "Collider inactive · check Transform scale", pk::ERR);
        }
    }
}

fn diagnostic_line(tree: &mut UiTree, form: &Form<'_>, section: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
    let row = tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 0.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(section, row);
    form.message(tree, row, id, text, color);
}

#[allow(clippy::too_many_arguments)]
fn warning(tree: &mut UiTree, form: &Form<'_>, section: UiNodeId, id: &str, text: &str, action: &str, title: &str, editable: bool) {
    let card = tree.spawn(id, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, gap: 4.0, flex_shrink: 0.0, border_color: pk::WARN, border_width: 1.0,
        corner_radius: 3.0, pad: Some([4.0, 4.0, 4.0, 4.0]), ..Default::default()
    });
    tree.add_child(section, card);
    let nested = Form { width: form.width - 8.0, ..*form };
    nested.message(tree, card, id, text, pk::WARN);
    let row = kit::row(tree, format!("{id}::action"), 24.0, 0.0, [0.0; 2]);
    tree.add_child(card, row);
    button(tree, form.state, row, action, title, 24.0, false, editable, pk::WARN);
}

fn presets(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, up: [f32; 2], editable: bool) {
    let mut row = form.row_tinted(tree, parent, "P2OneWayPresetsRow", "Direction Presets", if editable { pk::TEXT } else { pk::MUTED });
    for (i, (id, title, direction)) in PRESETS.into_iter().enumerate() {
        if i == 2 && form.width < 260.0 {
            row = kit::row(tree, "P2OneWayPresetsRow2", 24.0, 5.0, [0.0; 2]);
            tree.add_child(parent, row);
        }
        let active = (up[0] - direction[0]).hypot(up[1] - direction[1]) < 1e-4;
        button(tree, form.state, row, id, title, 22.0, active, editable, pk::TEXT);
    }
}

#[allow(clippy::too_many_arguments)]
fn button(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, title: &str, height: f32, active: bool, editable: bool, color: [f32; 4]) {
    let id = readonly(id, editable);
    let node = kit::text_btn(tree, state, &id, None, title, false, height, true, active && editable, if editable { color } else { pk::MUTED });
    let style = tree.get(node).unwrap().style;
    let pad = if height == 22.0 { [1.0, 0.0, 1.0, 0.0] } else { [4.0, 0.0, 4.0, 0.0] };
    tree.set_style(node, UiStyle {
        width: Some(0.0), flex_grow: 1.0, pad: Some(pad), fill_color: if active && editable { pk::SEL } else { style.fill_color }, ..style
    });
    tree.add_child(row, node);
}

fn arc(tree: &mut UiTree, form: &Form<'_>, section: UiNodeId, angle: f32, editable: bool) {
    let row = form.row_tinted(tree, section, "P2OneWayArcRow", "Surface Arc (°)", if editable { pk::TEXT } else { pk::MUTED });
    let id = readonly(ARC_SLIDER, editable);
    let hit = tree.spawn(&id, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(24.0), corner_radius: 0.0, align_items: Some(Align::Center), ..Default::default()
    });
    let track = tree.spawn(format!("{id}::track"), WidgetKind::Panel, UiStyle {
        flex_grow: 1.0, height: Some(3.0), corner_radius: 1.5, fill_color: if editable { pk::INPUT_BORDER } else { pk::DIM }, ..Default::default()
    });
    tree.add_child(hit, track);
    tree.add_child(row, hit);
    if editable { SLIDER_FRACTIONS.with(|sliders| sliders.borrow_mut().push((id, (angle - 1.0) / 179.0))); }
    let number = if form.width < 260.0 {
        let number = kit::row(tree, "P2OneWayArcNumberRow", 24.0, 0.0, [0.0; 2]);
        tree.add_child(section, number);
        number
    } else {
        let width = if form.width < 300.0 { 52.0 } else { 56.0 };
        let number = tree.spawn("P2OneWayArcNumberRow", WidgetKind::Panel, UiStyle {
            direction: FlexDir::Row, height: Some(24.0), width: Some(width), flex_shrink: 0.0, align_items: Some(Align::Center), ..Default::default()
        });
        tree.add_child(row, number);
        number
    };
    form.number_with_row(tree, section, Field::OneWayArc, "Surface Arc", Some(number));
    let half = angle * 0.5;
    form.message(tree, section, "P2OneWayArcHalf", &format!("Half-angle ±{half:.1}° · dot >= {:.2}", half.to_radians().cos().max(0.0)), pk::MUTED);
}

pub(super) fn penetration_row(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, id: &str, editable: bool) -> UiNodeId {
    let width = if form.width < 300.0 { 100.0 } else { 126.0 };
    let stacked = form.width < 260.0;
    let row = kit::row(tree, id, 24.0, 5.0, [0.0; 2]);
    let scrub_id = readonly(PEN_SCRUB, editable);
    let scrub = field_box(tree, &scrub_id, false);
    let style = tree.get(scrub).unwrap().style;
    tree.set_style(scrub, UiStyle {
        width: (!stacked).then_some(width), flex_grow: 0.0, height: Some(if stacked { 18.0 } else { 24.0 }),
        pad: None, border_width: 0.0, fill_color: pk::CLEAR, ..style
    });
    let title = kit::text_grow(tree, format!("{scrub_id}::lbl"), "Max Penetration (m)", if form.width < 300.0 && !stacked { 10.0 } else { 11.5 }, if editable { pk::TEXT } else { pk::MUTED }, FontKind::Sans);
    tree.add_child(scrub, title);
    tree.add_child(if stacked { parent } else { row }, scrub);
    tree.add_child(parent, row);
    row
}

fn readonly(id: &str, editable: bool) -> String { if editable { id.into() } else { format!("{id}::readonly") } }

pub(super) fn format_value(field: Field, value: f32) -> String {
    if !value.is_finite() { return value.to_string(); }
    match field {
        Field::OneWayUp => format!("{:.2}", display_zero(value)),
        Field::OneWayArc => format!("{value:.1}"),
        Field::OneWayPenetration => fmt_num(value),
        _ => value.to_string(),
    }
}

pub(super) fn fallback_message(field: Field, values: [f32; 2]) -> Option<String> {
    match field {
        Field::OneWayUp if !valid_up(values) => Some("Runtime uses (0, 1) · enter a non-zero vector to repair".into()),
        Field::OneWayArc if !(1.0..=180.0).contains(&values[0]) => {
            let arc = OneWayPlatform2D { surface_arc_deg: values[0], ..Default::default() }.sanitized().surface_arc_deg;
            Some(format!("Runtime uses {arc}° · enter 1..180 to repair"))
        }
        Field::OneWayPenetration if !(0.0..=4.0).contains(&values[0]) => {
            let pen = OneWayPlatform2D { max_penetration: values[0], ..Default::default() }.sanitized().max_penetration;
            Some(format!("Runtime uses {pen} m · enter 0..4 to repair"))
        }
        _ => None,
    }
}
