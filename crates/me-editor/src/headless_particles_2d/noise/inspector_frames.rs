//! PN-05 evidence from the production Inspector and its offscreen paint batches.

use super::{PreviewCapture, Result, require};
use crate::{state::EditorState, theme_ext::pk, workspace::{SPLIT, layout_published_workspace}};
use me_app::App;
use me_gpu::{GpuDevice, OffscreenCaptureTarget};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree, WidgetKind, rect_layout::intersect_rect, tree::UiNode};
use me_vfx::ParticleSystem2D;
use serde_json::{Value, json};
use std::path::Path;

const SIZE: [u32; 2] = [880, 640];
const WIDTH: f32 = 200.0;
const EPS: f32 = 0.05;
const ERROR_PREFIX: &str = "Particle2D::note-noise.frequency-issue::text-";

pub(super) struct Capture<'a> {
    target: OffscreenCaptureTarget,
    output: &'a Path,
    pub(super) frames: Vec<Value>,
}

impl<'a> Capture<'a> {
    pub(super) fn new(gpu: &GpuDevice, output: &'a Path, state: &mut EditorState) -> Self {
        let pane = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
        let span = SIZE[0] as f32 - SPLIT;
        state.show_activity_bar = false;
        state.dock.maximized = None;
        state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (span - WIDTH) / span,
            first: pane("hierarchy", "Hierarchy"), second: pane("inspector", "Inspector") };
        Self { target: OffscreenCaptureTarget::new(gpu, SIZE[0], SIZE[1]), output, frames: Vec::new() }
    }

    pub(super) fn frame(&mut self, viewport: &mut PreviewCapture, state: &mut EditorState, app: &mut App, name: &str, frequency_draft: Option<&str>) -> Result {
        let build = |app: &mut App, state: &EditorState| layout_published_workspace(app, state, SIZE[0] as f32, SIZE[1] as f32);
        let initial = build(app, state);
        let header = node(&initial, "Particle2DFoldNoise")?.computed_rect;
        let body = node(&initial, "InspectorBody")?.computed_rect;
        state.insp_scroll = (state.insp_scroll + header.y - body.y - 12.0).max(0.0);
        let tree = build(app, state);
        let body = node(&tree, "InspectorBody")?.computed_rect;
        require((body.width - WIDTH).abs() < EPS, format!("Noise Inspector width is {} logical px", body.width))?;
        let header = node(&tree, "Particle2DFoldNoise")?;
        visible(&tree, header, body)?;
        let toggle = node(&tree, "Particle2DNoiseEnabled")?;
        let toggle_clip = visible(&tree, toggle, body)?;
        let checked = tree.iter().any(|(_, node)| node.name == "Particle2DNoiseEnabled::ck");
        let author = app.world.get::<ParticleSystem2D>(state.selected.ok_or("Noise Inspector has no selected emitter")?)
            .ok_or("selected emitter has no ParticleSystem2D")?.noise;
        require(checked == author.enabled, "Noise checkbox disagrees with author state")?;

        let paint = viewport.compositor.collect_ui_paint(&tree);
        let mut fields = Vec::new();
        for (field, committed) in [("strength", author.strength.to_string()), ("frequency", author.frequency.to_string()), ("seed", author.seed.to_string())] {
            let id = format!("Particle2DField_noise.{field}");
            let input = node(&tree, &id)?;
            let input_clip = visible(&tree, input, body)?;
            let editable = matches!(input.kind, WidgetKind::Button { .. });
            require(editable == author.enabled, format!("{id} lock state disagrees with Noise checkbox"))?;
            let draft = frequency_draft.filter(|_| field == "frequency");
            let text = node(&tree, &format!("{id}::{}", if draft.is_some() { "draft" } else { "value" }))?;
            let (displayed, focused) = match &text.kind {
                WidgetKind::TextInput { value, focused, .. } => (value.as_str(), *focused),
                WidgetKind::Label { text, .. } => (text.as_str(), false),
                _ => return Err(format!("{id} has no rendered value").into()),
            };
            require(focused == draft.is_some() && displayed == draft.unwrap_or(&committed), format!("{id} displayed {displayed:?}, focused={focused}"))?;
            let text_clip = intersect_rect(visible(&tree, text, body)?, text.computed_rect).ok_or("Noise value is clipped")?;
            let glyphs: Vec<_> = paint.text_quads.iter().filter(|q| same_rect(q.clip_rect, bounds(text_clip))).collect();
            require(glyphs.len() == displayed.chars().count() + usize::from(focused) && glyphs.iter().all(|q| {
                q.bounds[0] >= text_clip.x - EPS && q.bounds[0] + q.bounds[2] <= text_clip.x + text_clip.width + EPS
            }), format!("{id} is missing a glyph or caret inside {text_clip:?}"))?;
            let caret = focused.then(|| glyphs.last().unwrap().bounds);
            fields.push(json!({"id":id,"displayed":displayed,"committed":committed,"focused":focused,"editable":editable,
                "caret_rect":caret,"rect":bounds(input.computed_rect),"clip":bounds(input_clip),"text_clip":bounds(text_clip)}));
        }

        let mut error_lines = Vec::new();
        for (_, label) in tree.iter().filter(|(_, node)| node.name.starts_with(ERROR_PREFIX)) {
            let WidgetKind::Label { text, .. } = &label.kind else { return Err("Noise error is not a label".into()); };
            let clip = visible(&tree, label, body)?;
            error_lines.push(json!({"text":text,"rect":bounds(label.computed_rect),"clip":bounds(clip)}));
        }
        let rejected = frequency_draft == Some("65");
        require(rejected != error_lines.is_empty() && (node(&tree, "Particle2DField_noise.frequency")?.style.border_color == pk::ERR) == rejected,
            "Noise Frequency error must appear beside the rejected field")?;
        viewport.compositor.render_frame(&[], crate::overlay_cfg(app, state), false, &paint, &self.target.view, SIZE);
        let file = format!("{name}.png");
        image::save_buffer(self.output.join(&file), &self.target.readback_rgba8(&viewport.gpu)?, SIZE[0], SIZE[1], image::ColorType::Rgba8)?;
        self.frames.push(json!({"png":file,"size":SIZE,"inspector_clip":bounds(body),"author":author,"toggle":{"checked":checked,
            "rect":bounds(toggle.computed_rect),"clip":bounds(toggle_clip)},"fields":fields,"frequency_error":error_lines}));
        Ok(())
    }
}

fn node<'a>(tree: &'a UiTree, name: &str) -> Result<&'a UiNode> {
    tree.iter().find_map(|(_, node)| (node.name == name).then_some(node)).ok_or_else(|| format!("missing {name}").into())
}

fn bounds(r: UiRect) -> [f32; 4] { [r.x, r.y, r.width, r.height] }

fn same_rect(a: [f32; 4], b: [f32; 4]) -> bool { a.into_iter().zip(b).all(|(a, b)| (a - b).abs() < EPS) }

fn visible(tree: &UiTree, node: &UiNode, body: UiRect) -> Result<UiRect> {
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
