//! Narrow Inspector evidence from the production workspace and paint batches.

use super::{Result, require};
use crate::{compositor::EditorCompositor, state::EditorState, workspace::{SPLIT, layout_published_workspace}};
use me_app::App;
use me_gpu::{GpuDevice, OffscreenCaptureTarget};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree, WidgetKind, paint::PaintOutput, rect_layout::intersect_rect, tree::UiNode};
use serde::Serialize;
use std::path::Path;

pub(super) const SIZE: [u32; 2] = [880, 640];
const WIDTH: f32 = 200.0;
const EPS: f32 = 0.05;

pub(super) struct Capture(OffscreenCaptureTarget);

impl Capture {
    pub(super) fn new(gpu: &GpuDevice, state: &mut EditorState) -> Self {
        let pane = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
        let span = SIZE[0] as f32 - SPLIT;
        state.show_activity_bar = false;
        state.dock.maximized = None;
        state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (span - WIDTH) / span,
            first: pane("hierarchy", "Hierarchy"), second: pane("inspector", "Inspector") };
        Self(OffscreenCaptureTarget::new(gpu, SIZE[0], SIZE[1]))
    }

    pub(super) fn save(&self, compositor: &mut EditorCompositor, gpu: &GpuDevice, app: &App, state: &EditorState, paint: &PaintOutput, path: &Path) -> Result {
        compositor.render_frame(&[], crate::overlay_cfg(app, state), false, paint, &self.0.view, SIZE);
        image::save_buffer(path, &self.0.readback_rgba8(gpu)?, SIZE[0], SIZE[1], image::ColorType::Rgba8)?;
        Ok(())
    }
}

pub(super) fn layout(app: &mut App, state: &EditorState) -> Result<(UiTree, UiRect)> {
    let tree = layout_published_workspace(app, state, SIZE[0] as f32, SIZE[1] as f32);
    let body = node(&tree, "InspectorBody")?.computed_rect;
    require((body.width - WIDTH).abs() < EPS, format!("Inspector width is {} logical px", body.width))?;
    Ok((tree, body))
}

pub(super) fn scroll_to_group(app: &mut App, state: &mut EditorState, group: &str) -> Result<(UiTree, UiRect)> {
    let (initial, body) = layout(app, state)?;
    let header = node(&initial, group)?.computed_rect;
    state.insp_scroll = (state.insp_scroll + header.y - body.y - 12.0).max(0.0);
    let (tree, body) = layout(app, state)?;
    visible(&tree, node(&tree, group)?, body)?;
    Ok((tree, body))
}

#[derive(Serialize)]
pub(super) struct Field<'a> {
    id: &'a str,
    displayed: &'a str,
    committed: &'a str,
    focused: bool,
    pub(super) editable: bool,
    caret_rect: Option<[f32; 4]>,
    rect: [f32; 4],
    clip: [f32; 4],
    text_clip: [f32; 4],
}

pub(super) fn field<'a>(tree: &'a UiTree, body: UiRect, paint: &PaintOutput, id: &'a str, committed: &'a str, draft: Option<&str>) -> Result<Field<'a>> {
    let input = node(tree, id)?;
    let input_clip = visible(tree, input, body)?;
    let editable = matches!(input.kind, WidgetKind::Button { .. });
    let text = node(tree, &format!("{id}::{}", if draft.is_some() { "draft" } else { "value" }))?;
    let (displayed, focused) = match &text.kind {
        WidgetKind::TextInput { value, focused, .. } => (value.as_str(), *focused),
        WidgetKind::Label { text, .. } => (text.as_str(), false),
        _ => return Err(format!("{id} has no rendered value").into()),
    };
    require(focused == draft.is_some() && displayed == draft.unwrap_or(committed), format!("{id} displayed {displayed:?}, focused={focused}"))?;
    let text_clip = intersect_rect(visible(tree, text, body)?, text.computed_rect).ok_or("Inspector value is clipped")?;
    let glyphs: Vec<_> = paint.text_quads.iter().filter(|q| same_rect(q.clip_rect, bounds(text_clip))).collect();
    require(glyphs.len() == displayed.chars().count() + usize::from(focused) && glyphs.iter().all(|q| {
        q.bounds[0] >= text_clip.x - EPS && q.bounds[0] + q.bounds[2] <= text_clip.x + text_clip.width + EPS
    }), format!("{id} is missing a glyph or caret inside {text_clip:?}"))?;
    // The focused TextInput painter appends the caret after the value glyphs.
    let caret = if focused {
        let [x, y, width, height] = glyphs.last().ok_or("focused Inspector has no caret")?.bounds;
        let rect = UiRect { x, y, width, height };
        require(intersect_rect(text_clip, rect).is_some_and(|clip| same_rect(bounds(clip), bounds(rect))),
            format!("{id} caret {rect:?} is clipped inside {text_clip:?}"))?;
        Some(bounds(rect))
    } else { None };
    Ok(Field { id, displayed, committed, focused, editable, caret_rect: caret,
        rect: bounds(input.computed_rect), clip: bounds(input_clip), text_clip: bounds(text_clip) })
}

pub(super) fn node<'a>(tree: &'a UiTree, name: &str) -> Result<&'a UiNode> {
    tree.iter().find_map(|(_, node)| (node.name == name).then_some(node)).ok_or_else(|| format!("missing {name}").into())
}

pub(super) fn bounds(r: UiRect) -> [f32; 4] { [r.x, r.y, r.width, r.height] }

fn same_rect(a: [f32; 4], b: [f32; 4]) -> bool { a.into_iter().zip(b).all(|(a, b)| (a - b).abs() < EPS) }

pub(super) fn visible(tree: &UiTree, node: &UiNode, body: UiRect) -> Result<UiRect> {
    let clipped = || format!("{} is clipped in the 200 px Inspector ({:?} within {body:?})", node.name, node.computed_rect);
    let mut clip = body;
    let mut parent = node.parent;
    while let Some(ancestor) = parent.and_then(|id| tree.get(id)) {
        if ancestor.style.clip_children { clip = intersect_rect(clip, ancestor.computed_rect).ok_or_else(clipped)?; }
        parent = ancestor.parent;
    }
    require(intersect_rect(clip, node.computed_rect).is_some_and(|r| same_rect(bounds(r), bounds(node.computed_rect))), clipped())?;
    Ok(clip)
}
