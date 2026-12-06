//! Render the AMX-11 workspace to whole-window PNGs without a native window.

use super::{Editor, Result, err};
use crate::compositor::EditorCompositor;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_project::StagingDir;
use me_ui::UiTree;
use serde_json::{Value, json};
use std::{path::Path, sync::Arc};

const DIRECTORY: &str = "amx-11-frames";

pub(super) struct WindowFrames {
    stage: StagingDir,
    gpu: Arc<GpuDevice>,
    compositor: Option<EditorCompositor>,
    evidence: Vec<Value>,
}

impl WindowFrames {
    pub(super) fn new(output: &Path) -> Result<Self> {
        let stage = StagingDir::new(output).map_err(err)?;
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(err)?;
        Ok(Self { stage, gpu, compositor: None, evidence: Vec::new() })
    }

    pub(super) fn save(&mut self, editor: &Editor, tree: &UiTree, name: &str) -> Result {
        let root = tree.root().and_then(|id| tree.get(id)).ok_or("missing AMX-11 workspace root")?.computed_rect;
        let size = [root.width.ceil() as u32, root.height.ceil() as u32];
        let target = OffscreenCaptureTarget::try_new(&self.gpu, size[0], size[1]).map_err(err)?;
        let compositor = self.compositor.get_or_insert_with(|| EditorCompositor::new(self.gpu.clone(), target.format));
        let paint = compositor.collect_ui_paint(tree);
        compositor.render_frame(&[], crate::overlay_cfg(&editor.app, &editor.state), false, &paint, &target.view, size);
        let rgba = target.readback_rgba8(&self.gpu).map_err(err)?;
        image::save_buffer(self.stage.path().join(name), &rgba, size[0], size[1], image::ColorType::Rgba8).map_err(err)?;
        self.evidence.push(json!({"path": format!("{DIRECTORY}/{name}"), "width": size[0], "height": size[1]}));
        Ok(())
    }

    pub(super) fn publish(self, output: &Path) -> Result<Value> {
        self.stage.publish(&output.join(DIRECTORY)).map_err(err)?;
        Ok(json!(self.evidence))
    }
}
