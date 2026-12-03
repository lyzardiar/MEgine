//! PN-05 evidence from the production Inspector and its offscreen paint batches.

use super::{PreviewCapture, Result, require};
use super::super::inspector_capture::{self, SIZE, bounds, node, visible};
use crate::{state::EditorState, theme_ext::pk};
use me_app::App;
use me_gpu::GpuDevice;
use me_ui::WidgetKind;
use me_vfx::ParticleSystem2D;
use serde_json::{Value, json};
use std::path::Path;

const ERROR_PREFIX: &str = "Particle2D::note-noise.frequency-issue::text-";

pub(super) struct Capture<'a> {
    capture: inspector_capture::Capture,
    output: &'a Path,
    pub(super) frames: Vec<Value>,
}

impl<'a> Capture<'a> {
    pub(super) fn new(gpu: &GpuDevice, output: &'a Path, state: &mut EditorState) -> Self {
        Self { capture: inspector_capture::Capture::new(gpu, state), output, frames: Vec::new() }
    }

    pub(super) fn frame(&mut self, viewport: &mut PreviewCapture, state: &mut EditorState, app: &mut App, name: &str, frequency_draft: Option<&str>) -> Result {
        let (tree, body) = inspector_capture::scroll_to_group(app, state, "Particle2DFoldNoise")?;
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
            let draft = frequency_draft.filter(|_| field == "frequency");
            let sample = inspector_capture::field(&tree, body, &paint, &id, &committed, draft)?;
            require(sample.editable == author.enabled, format!("{id} lock state disagrees with Noise checkbox"))?;
            fields.push(serde_json::to_value(sample)?);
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
        let file = format!("{name}.png");
        self.capture.save(&mut viewport.compositor, &viewport.gpu, app, state, &paint, &self.output.join(&file))?;
        self.frames.push(json!({"png":file,"size":SIZE,"inspector_clip":bounds(body),"author":author,"toggle":{"checked":checked,
            "rect":bounds(toggle.computed_rect),"clip":bounds(toggle_clip)},"fields":fields,"frequency_error":error_lines}));
        Ok(())
    }
}
