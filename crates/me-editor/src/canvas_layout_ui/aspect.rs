//! Aspect Ratio Fitter fields and shared authoring feedback from one Canvas frame.

use super::*;
use crate::canvas_layout_actions::aspect as commands;
use crate::state::FocusedInput;
use me_ecs::World;
use me_scene::{AspectRatioFitMode as Mode, AspectRatioFitter, SceneName};
use me_ui_bridge::{CanvasAspectFitIssue as Issue, CanvasAspectFitStatus as Status};

pub(crate) use commands::TITLE;
const AXES: [&str; 2] = ["Width", "Height"];

pub(crate) fn source_name(source: Source) -> &'static str {
    match source {
        Source::AuthoredRect => "Authored Rect",
        Source::ScreenCanvasRoot => "Viewport",
        Source::ParentGroup => "Layout Group",
        Source::SelfFitter => "Content Size Fitter",
        Source::AspectRatioFitter => TITLE,
    }
}

pub(crate) fn diagnostic_lines(world: &World, status: Status) -> Vec<String> {
    let Some(issue) = status.issue else { return Vec::new(); };
    match issue {
        Issue::InvalidAspectRatio => vec!["Aspect inactive · Ratio must be finite and greater than 0.".into()],
        Issue::AspectAxisConflict { sources } => sources.into_iter().zip(AXES).filter_map(|(source, axis)| {
            Some(format!("Aspect inactive · {axis} driven by {}", source_name(source?)))
        }).collect(),
        Issue::AspectParentPlacementConflict => vec!["Aspect inactive · Position driven by parent Layout Group".into()],
        Issue::AspectHeightDependency { entity, source } => {
            let owner = if entity == status.entity { "This object".into() }
                else { world.get::<SceneName>(entity).map_or_else(|| "Parent height chain".into(), |name| format!("Parent height chain · {}", name.0)) };
            vec!["Aspect inactive · Height is unavailable during width layout".into(), format!("{owner} · {}", source_name(source))]
        }
        Issue::AspectParentBoundsUnavailable => vec!["Aspect inactive".into(), "Parent bounds unavailable".into()],
        Issue::AspectSizeOutOfRange { .. } => vec!["Aspect inactive".into(), "Size is outside the supported range".into()],
        Issue::UnsupportedScreenCanvasRoot => vec!["Aspect inactive".into(), "Root size driven by Viewport".into()],
    }
}

pub(crate) fn parent_relationship(mode: Mode) -> Option<&'static str> {
    match mode {
        Mode::FitInParent => Some("Fits inside parent"),
        Mode::EnvelopeParent => Some("Covers parent"),
        _ => None,
    }
}

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, targets: &[Entity]) {
    let open = !state.canvas_fields_folded.contains(commands::FOLD);
    let editable = targets.iter().all(|&e| commands::editable(state, e));
    component_header(tree, state, parent, commands::FOLD, Some((ic::MAXIMIZE_2, pk::IC_CANVAS)), TITLE, open, editable.then_some((commands::MENU, ic::MORE_VERTICAL)));
    if !open { return; }
    let body = section_body(tree, "Fold_AspectRatioFitter::body");
    let width = inspector_available_width(tree, parent);
    let stacked = width < 310.0 || !width.is_finite();
    if stacked { tree.set_style(body, UiStyle { gap: 4.0, pad: Some([8.0, 2.0, 8.0, 8.0]), ..tree.get(body).unwrap().style }); }
    tree.add_child(parent, body);
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    let inner = if width.is_finite() { (width - left - right).max(1.0) } else { 184.0 };

    let field = |tree: &mut UiTree, id: &str, title: &str| if stacked { field_group(tree, body, id, title) } else { prop_row(tree, body, &format!("AspectFitter::{id}Group"), title) };
    let group = field(tree, "AspectMode", "Aspect Mode");
    let value = common_for(targets, app, |app, e| commands::mode_label(app.world.get::<AspectRatioFitter>(e).unwrap().mode)).unwrap_or("—");
    let visible = if stacked { crate::inspector_canvas_controls::wrap_caption(value, (inner - 32.0).max(12.0)) } else { value.to_owned() };
    let height = (visible.lines().count() as f32 * 16.0 + 8.0).max(24.0);
    let picker = crate::insp_widgets::picker_field(tree, state, commands::PICK, None, &visible, commands::picked(state));
    let style = tree.get(picker).unwrap().style;
    tree.set_style(picker, UiStyle { width: if stacked { None } else { style.width }, height: Some(height), flex_grow: if stacked { 0.0 } else { style.flex_grow }, flex_shrink: 0.0,
        border_color: if state.canvas_controls.focus.as_deref() == Some(commands::PICK) { pk::PINK } else { style.border_color }, ..style });
    let text = tree.get(picker).unwrap().children[0];
    tree.get_mut(text).unwrap().kind = WidgetKind::Label { text: visible, font_size: 11.0 };
    tree.get_mut(text).unwrap().style.ellipsis = false;
    if !editable { tree.get_mut(picker).unwrap().kind = WidgetKind::Panel; }
    tree.add_child(group, picker);

    let group = field(tree, "AspectRatio", "Aspect Ratio (W/H)");
    let ratio = common_for(targets, app, |app, e| app.world.get::<AspectRatioFitter>(e).unwrap().aspect_ratio).map(|v| v.to_string());
    field_in_row(tree, state, group, commands::RATIO, ratio.as_deref().unwrap_or("—"), 24.0);
    let input = *tree.get(group).unwrap().children.last().unwrap();
    let style = tree.get(input).unwrap().style;
    let drafting = state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(commands::RATIO);
    let invalid = drafting && !(state.canvas_replace_draft && state.numeric_draft == "—") && commands::valid_ratio(&state.numeric_draft).is_none();
    let focused = state.canvas_controls.focus.as_deref() == Some(commands::FIELD);
    tree.set_style(input, UiStyle { clip_children: true, border_color: if invalid { pk::ERR } else if focused { pk::PINK } else { style.border_color }, ..style });
    if !editable { tree.get_mut(input).unwrap().kind = WidgetKind::Panel; }
    if invalid { wrap(tree, body, "RatioError", commands::RATIO_ERROR, pk::ERR, inner); }

    let &[entity] = targets else { return };
    let world = &app.world;
    let frame = actions::frame(world);
    let status = frame.and_then(|frame| frame.aspect_fit_status(entity));
    let size = status.map(|value| value.unscrolled_rect.size().to_array());
    let group = field_group(tree, body, "AspectEffective", "Effective Size");
    for (axis, title) in AXES.into_iter().enumerate() {
        let value = size.map_or_else(|| "—".into(), |v| size_label(v[axis]));
        wrap(tree, group, title, &format!("{title}  {value}"), pk::TEXT, inner);
    }
    if let Some(status) = status {
        for (i, message) in diagnostic_lines(world, status).into_iter().enumerate() { wrap(tree, body, &format!("Issue_{i}"), &message, pk::WARN, inner); }
        for (i, message) in source_lines(status).into_iter().enumerate() { wrap(tree, body, &format!("Source_{i}"), &message, pk::IC_CANVAS, inner); }
    } else { wrap(tree, body, "Unavailable", "Layout unavailable", pk::MUTED, inner); }
}

fn field_group(tree: &mut UiTree, body: UiNodeId, id: &str, title: &str) -> UiNodeId {
    let group = tree.spawn(format!("AspectFitter::{id}Group"), WidgetKind::Panel, UiStyle { gap: 2.0, flex_shrink: 0.0, ..Default::default() });
    label(tree, group, &format!("AspectFitter::{id}Label"), title, pk::TEXT);
    tree.add_child(body, group);
    group
}

fn wrap(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
    crate::canvas_binding_ui::wrapped_label(tree, parent, &format!("AspectFitter::{id}"), text, color, width);
}

fn size_label(size: f32) -> String {
    if size.abs() >= 1e6 || (0.0 < size.abs() && size.abs() < 1e-3) { format!("{size:.3e}") } else { fmt_num(size) }
}

fn source_lines(status: Status) -> Vec<String> {
    let mut rows = Vec::new();
    if status.issue.is_none() {
        if status.mode == Mode::None { rows.push("No aspect constraint".into()); }
        if let Some(relationship) = parent_relationship(status.mode) {
            return vec![format!("Width, height and position driven by {TITLE}"), relationship.into()];
        }
    }
    for (title, source) in AXES.into_iter().zip(status.size_sources) {
        if source != Source::AuthoredRect { rows.push(format!("{title} driven by {}", source_name(source))); }
    }
    let [x, y] = status.position_sources;
    if x == y && x != Source::AuthoredRect { rows.push(format!("Position driven by {}", source_name(x))); }
    if x != y {
        for (axis, source) in ["X", "Y"].into_iter().zip([x, y]) {
            if source != Source::AuthoredRect { rows.push(format!("Position {axis} driven by {}", source_name(source))); }
        }
    }
    rows
}
