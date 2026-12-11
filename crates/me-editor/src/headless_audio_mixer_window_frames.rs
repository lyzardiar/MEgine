//! Render the AMX-11 workspace to whole-window PNGs without a native window.

use super::{Editor, Result, err, require, ui::mixer_glyph_buttons};
use crate::compositor::EditorCompositor;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_project::StagingDir;
use me_ui::{UiStyle, UiTree, WidgetKind, paint::PaintOutput};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc};

const DIRECTORY: &str = "amx-11-frames";

pub(super) struct WindowFrames {
    stage: StagingDir,
    gpu: Arc<GpuDevice>,
    compositor: Option<EditorCompositor>,
    evidence: Vec<Value>,
    directory: &'static str,
}

impl WindowFrames {
    pub(super) fn new(output: &Path) -> Result<Self> {
        Self::for_directory(output, DIRECTORY)
    }

    pub(super) fn for_directory(output: &Path, directory: &'static str) -> Result<Self> {
        let stage = StagingDir::new(output).map_err(err)?;
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(err)?;
        Ok(Self { stage, gpu, compositor: None, evidence: Vec::new(), directory })
    }

    pub(super) fn save(&mut self, editor: &Editor, tree: &UiTree, name: &str) -> Result {
        let root = tree.root().and_then(|id| tree.get(id)).ok_or("missing AMX-11 workspace root")?.computed_rect;
        let size = [root.width.ceil() as u32, root.height.ceil() as u32];
        let target = OffscreenCaptureTarget::try_new(&self.gpu, size[0], size[1]).map_err(err)?;
        let compositor = self.compositor.get_or_insert_with(|| EditorCompositor::new(self.gpu.clone(), target.format));
        let paint = compositor.collect_ui_paint(tree);
        let glyphs = if name == "mixer-200.png" { verify_painted_glyphs(compositor, tree, &paint)? } else { 0 };
        compositor.render_frame(&[], crate::overlay_cfg(&editor.app, &editor.state), false, &paint, &target.view, size);
        let rgba = target.readback_rgba8(&self.gpu).map_err(err)?;
        image::save_buffer(self.stage.path().join(name), &rgba, size[0], size[1], image::ColorType::Rgba8).map_err(err)?;
        self.evidence.push(json!({"path": format!("{}/{name}", self.directory), "width": size[0], "height": size[1]}));
        if glyphs > 0 { self.evidence.last_mut().unwrap()["unclipped_glyph_quads"] = json!(glyphs); }
        Ok(())
    }

    pub(super) fn publish(self, output: &Path) -> Result<Value> {
        self.stage.publish(&output.join(self.directory)).map_err(err)?;
        Ok(json!(self.evidence))
    }
}

fn verify_painted_glyphs(compositor: &mut EditorCompositor, tree: &UiTree, paint: &PaintOutput) -> Result<usize> {
    let mut count = 0;
    for (button, _, glyph) in mixer_glyph_buttons(tree) {
        let label = button.children.iter().filter_map(|id| tree.get(*id))
            .find(|child| matches!(child.kind, WidgetKind::Label { .. })).ok_or_else(|| format!("{} has no paint label", button.name))?;
        let r = label.computed_rect;
        let clip = [r.x, r.y, r.width, r.height];
        let mut painted = paint.text_quads.iter().filter(|quad| quad.clip_rect == clip);
        let quad = painted.next().ok_or_else(|| format!("{} produced no glyph quad", button.name))?;
        require(painted.next().is_none(), format!("{} produced extra glyph quads", button.name))?;

        let mut reference = UiTree::new();
        let root = reference.spawn("FullGlyph", label.kind.clone(), UiStyle { width: Some(64.0), height: Some(r.height), ellipsis: false, ..label.style });
        reference.set_root(root);
        reference.compute_layout(64.0, r.height);
        let full = compositor.collect_ui_paint(&reference);
        require(full.text_quads.len() == 1 && quad.uv_rect == full.text_quads[0].uv_rect,
            format!("{} painted a substitute for {glyph:?}", button.name))?;
        let [x, y, w, h] = quad.bounds;
        require(x >= r.x && y >= r.y && x + w <= r.x + r.width && y + h <= r.y + r.height,
            format!("{} clipped the painted {glyph:?} quad", button.name))?;
        count += 1;
    }
    Ok(count)
}
