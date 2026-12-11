//! Authoring controls for per-particle 2D trails.

use super::{Issue, apply_fields, fields, settings, show_result, ui};
use crate::{insp_widgets::{checkbox_box, compact_inspector_section, section_body}, kit, state::EditorState, theme_ext::{hex, pk}};
use me_app::App;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use me_vfx::{ParticleSystem2D, ParticleTrails2D};

pub(crate) const FOLD: &str = "Particle2DFoldTrails";
pub(crate) const ENABLED: &str = "Particle2DTrailsEnabled";
pub(crate) const EDIT_GRADIENT: &str = "Particle2DTrailsEditGradient";
pub(super) const GRADIENT: &str = "trails.color_gradient";
const MAX_POINTS: &str = "trails.max_points_per_particle";
const DISTANCE: &str = "trails.min_vertex_distance";
const WIDTH: &str = "trails.width";

pub(crate) fn expanded(state: &EditorState) -> bool { state.particle_inspector.trails_open }

pub(super) fn numeric(field: &str) -> bool { matches!(field, MAX_POINTS | DISTANCE | WIDTH) }

pub(super) fn read(trails: &ParticleTrails2D, field: &str) -> Option<String> {
    Some(match field {
        MAX_POINTS => trails.max_points_per_particle.to_string(),
        DISTANCE => trails.min_vertex_distance.to_string(),
        WIDTH => trails.width.to_string(),
        _ => return None,
    })
}

pub(super) fn assign(trails: &mut ParticleTrails2D, field: &str, raw: &str) -> Result<(), Issue> {
    if field == MAX_POINTS {
        let points = fields::parse::<i64>(field, raw, "enter an integer in [2, 64]")?;
        if !(2..=64).contains(&points) { return Err(Issue::new(field, "must be in [2, 64]")); }
        trails.max_points_per_particle = points as u32;
    } else {
        let (target, max) = if field == DISTANCE { (&mut trails.min_vertex_distance, 1024.0) } else { (&mut trails.width, 64.0) };
        *target = parse_float(field, raw, max)?;
    }
    Ok(())
}

pub(super) fn parse_float(field: &str, raw: &str, max: f64) -> Result<f32, Issue> {
    let value: f64 = raw.trim().parse().map_err(|_| Issue::new(field, format!("enter a number in [0, {max}]")))?;
    if !value.is_finite() { return Err(Issue::new(field, format!("must be finite and in [0, {max}]"))); }
    if !(0.0..=max).contains(&value) { return Err(Issue::new(field, format!("must be in [0, {max}]"))); }
    Ok(value as f32)
}

pub(super) fn cancel_hidden(state: &mut EditorState) {
    if fields::current(state).is_some_and(numeric) {
        fields::cancel(state);
        state.particle_inspector.issue = None;
    }
    if state.particle_inspector.curve.as_ref().is_some_and(super::Curve::trails) { super::close_curve(state); }
}

pub(super) fn toggle_fold(state: &mut EditorState) {
    state.particle_inspector.trails_open ^= true;
    if !expanded(state) { cancel_hidden(state); }
    state.particle_inspector.focus = Some(FOLD.into());
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    match name {
        ENABLED => {
            let blur_issue = if fields::current(state).is_some_and(numeric) {
                fields::finish(state, app, false);
                state.particle_inspector.issue.as_ref().filter(|issue| numeric(&issue.field)).cloned()
            } else { None };
            cancel_hidden(state);
            if let Some(mut value) = settings(state, app).cloned() {
                let enabled = value.trails.is_none();
                value.trails = enabled.then(ParticleTrails2D::default);
                let result = apply_fields(state, app, value, if enabled { "Enable Particle Trails" } else { "Disable Particle Trails" });
                if result.is_ok() && let Some(issue) = blur_issue { state.status_message = issue.description(); }
                show_result(state, result);
                state.particle_inspector.focus = Some(ENABLED.into());
            }
        }
        EDIT_GRADIENT => {
            if !expanded(state) { return true; }
            if let Some(trails) = settings(state, app).and_then(|value| value.trails.as_ref()) {
                state.particle_inspector.curve = Some(super::Curve::new_trails(trails));
                state.particle_inspector.focus = Some("Particle2DCurveCancel".into());
            }
        }
        _ => return false,
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, value: &ParticleSystem2D, editable: bool, issue: Option<&Issue>, overridden: bool) {
    let open = expanded(state);
    let issue = issue.filter(|issue| issue.field.starts_with("trails."));
    let line = kit::hline(tree, "Particle2DFoldTrails::top");
    tree.add_child(parent, line);
    let row = kit::row(tree, "Particle2DFoldTrails::header", 28.0, 6.0, [6.0, 8.0]);
    let fold = tree.spawn(FOLD, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, align_items: Some(Align::Center), gap: 6.0, height: Some(26.0), flex_grow: 1.0,
        fill_color: if state.hovered == FOLD { pk::HOVER } else { pk::CLEAR }, ..Default::default()
    });
    tree.get_mut(fold).unwrap().accessible_label = Some("Trails".into());
    let arrow = kit::icon(tree, "Particle2DFoldTrails::chev", if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 12.0, pk::MUTED);
    tree.add_child(fold, arrow);
    let title = kit::text_grow(tree, "Particle2DFoldTrails::label", "Trails", 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(fold, title);
    tree.add_child(row, fold);
    let check = checkbox_box(tree, ENABLED, value.trails.is_some());
    let style = tree.get(check).unwrap().style;
    tree.set_style(check, UiStyle { width: Some(20.0), height: Some(20.0), ..style });
    let node = tree.get_mut(check).unwrap();
    node.accessible_label = Some("Enable Trails".into());
    if !editable { node.kind = WidgetKind::Panel; }
    tree.add_child(row, check);
    if overridden {
        let stripe = tree.spawn("Particle2DFoldTrails::override", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([0.0, 0.0]), width: Some(3.0), height: Some(28.0), fill_color: hex(0x4CA6FF), ..Default::default()
        });
        tree.add_child(row, stripe);
    }
    tree.add_child(parent, row);
    if !open {
        if let Some(issue) = issue { ui::note(tree, parent, "Particle2DFoldTrails::issue", &issue.description(), width, pk::ERR, true); }
        return;
    }
    let body = section_body(tree, "Particle2DFoldTrails::body");
    compact_inspector_section(tree, body, width);
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    let inner = width - left - right;
    tree.add_child(parent, body);
    let Some(trails) = &value.trails else {
        ui::note(tree, body, "Particle2DTrails::disabled", "Enable Trails to edit trail settings.", inner, pk::MUTED, false);
        return;
    };
    for (field, title, help) in [
        (MAX_POINTS, "Max Points per Particle", "Includes the birth point and keeps the newest points at the limit. The session limit is 65,536 points across emitters and sub emitters."),
        (DISTANCE, "Min Vertex Distance", "XY distance in simulation space. At zero, duplicate positions are still skipped."),
        (WIDTH, "Width", if trails.width == 0.0 { "No ribbon at zero width." } else { "Full ribbon width in simulation space." }),
    ] {
        ui::field_group(tree, state, body, width, title, &[(field, "", read(trails, field).unwrap())], editable);
        if let Some(issue) = issue.filter(|issue| issue.field == field) {
            ui::note(tree, body, &format!("{field}::issue"), &format!("{title} · {}", issue.reason), inner, pk::ERR, true);
        }
        ui::note(tree, body, &format!("{field}::help"), help, inner, pk::MUTED, false);
    }
    gradient(tree, state, body, inner, width < 300.0, trails, editable);
    if let Some(issue) = issue.filter(|issue| issue.field.starts_with(GRADIENT)) {
        ui::note(tree, body, "Particle2DTrails::gradientIssue", &issue.description(), inner, pk::ERR, true);
    }
    ui::note(tree, body, "Particle2DTrails::gradientHelp", "The ribbon multiplies this gradient by the particle's current color.", inner, pk::MUTED, false);
}

fn gradient(tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, stacked: bool, trails: &ParticleTrails2D, editable: bool) {
    let label = kit::text(tree, "Particle2DTrails::gradientLabel", "Color Gradient", 12.0, pk::TEXT, FontKind::Sans, None);
    tree.add_child(body, label);
    let row = kit::row(tree, "Particle2DTrails::gradientRow", 24.0, 5.0, [0.0, 0.0]);
    let count = format!("{} keys", trails.color_gradient.len());
    let count_width = kit::measure(&count, 11.0, FontKind::Sans).ceil() + 2.0;
    let band = width - count_width - 5.0 - if stacked { 0.0 } else { kit::text_btn_width("Edit Gradient", false, false) + 5.0 };
    super::curve::trail_swatch(tree, row, &trails.color_gradient, band);
    let count = kit::text(tree, "Particle2DTrails::keyCount", &count, 11.0, pk::MUTED, FontKind::Sans, Some(count_width));
    tree.add_child(row, count);
    tree.add_child(body, row);
    if !stacked { ui::button(tree, state, row, EDIT_GRADIENT, "Edit Gradient", editable); }
    let ends = kit::row(tree, "Particle2DTrails::ends", 16.0, 0.0, [0.0, 0.0]);
    let size = tree.get(ends).unwrap().style;
    tree.set_style(ends, UiStyle { width: Some(band), ..size });
    let tail = kit::text_grow(tree, "Particle2DTrails::tail", "Tail", 11.0, pk::MUTED, FontKind::Sans);
    let head = kit::text(tree, "Particle2DTrails::head", "Head", 11.0, pk::MUTED, FontKind::Sans, None);
    tree.add_child(ends, tail);
    tree.add_child(ends, head);
    tree.add_child(body, ends);
    if stacked { ui::button(tree, state, body, EDIT_GRADIENT, "Edit Gradient", editable); }
}
