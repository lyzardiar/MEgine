//! Browser font publication and first-layout measurements through the Canvas draw path.

use crate::{CanvasDrawCommand, CanvasFontAssets, CanvasFrame, CanvasTextIntrinsic};
use me_asset::{AssetError, FontAssetIndex};
use me_gpu::{GlyphAtlas, GpuDevice};
use me_platform::vfs::{Vfs, VfsError, normalize_virtual_path};
use me_project::{PROJECT_FONT_SETTINGS_REL_PATH, ProjectFontSettings};
use me_ui::{CanvasFontFaceKey, UiRect};
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum CanvasFontVfsError {
    #[error("read Canvas project fonts: {0}")]
    Read(#[from] VfsError),
    #[error("{PROJECT_FONT_SETTINGS_REL_PATH}: invalid UTF-8: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("{PROJECT_FONT_SETTINGS_REL_PATH}: {0}")]
    Settings(#[from] me_project::ProjectError),
    #[error("index Canvas project fonts: {0}")]
    Index(#[from] AssetError),
}

impl CanvasFontAssets {
    /// Build from the validated manifest paths and bytes in the runtime mount.
    /// Insert this resource before running the first Canvas layout.
    pub fn from_vfs(vfs: &Vfs, manifest_paths: impl IntoIterator<Item = impl AsRef<str>>, gpu: &GpuDevice, atlas: &mut GlyphAtlas) -> Result<Self, CanvasFontVfsError> {
        let paths = manifest_paths.into_iter().map(|path| normalize_virtual_path(path.as_ref())).collect::<Result<Vec<_>, _>>()?;
        let project = if paths.iter().any(|path| path == PROJECT_FONT_SETTINGS_REL_PATH) {
            let bytes = vfs.read_bytes(PROJECT_FONT_SETTINGS_REL_PATH)?;
            ProjectFontSettings::from_ron(std::str::from_utf8(&bytes)?)?
        } else {
            ProjectFontSettings::legacy_default()
        };
        let index = FontAssetIndex::from_vfs(vfs, &paths)?;
        Ok(Self::new(Arc::new(index), project, gpu, atlas))
    }
}

#[derive(Clone, Debug)]
pub struct CanvasTextLineMetrics {
    pub text: String,
    pub width: f32,
    pub baseline: f32,
    pub project_faces: Vec<CanvasFontFaceKey>,
}

#[derive(Clone, Debug)]
pub struct CanvasTextFrameMetrics {
    pub font_epoch: u64,
    pub lines: Vec<CanvasTextLineMetrics>,
    pub stack: Arc<[CanvasFontFaceKey]>,
    pub line_height: f32,
    pub node_missing_codepoints: Vec<u32>,
    pub preferred: Option<CanvasTextIntrinsic>,
    pub target_rect: UiRect,
}

impl CanvasFrame {
    /// Query the substituted text, selected project faces, and actual layout of
    /// a draw command. Missing asset and glyph diagnostics are on this frame.
    pub fn text_command_metrics(&self, command: &CanvasDrawCommand<'_>) -> Option<CanvasTextFrameMetrics> {
        let (run, _, _, _) = self.command_text_run(command)?;
        let shaped = self.shape_command_text(command)?;
        let (faces, stack) = self.with_layout_text(|engine| {
            (engine.canvas_project_faces_by_line(&shaped), engine.canvas_project_stack(self.font_query(command.font_entity())))
        });
        let lines = shaped.lines().zip(faces).map(|((bytes, width, baseline), project_faces)| CanvasTextLineMetrics {
            text: run.text[bytes].to_owned(), width, baseline, project_faces,
        }).collect();
        Some(CanvasTextFrameMetrics {
            font_epoch: self.font_epoch(),
            lines, stack, line_height: shaped.metrics().line_height,
            node_missing_codepoints: shaped.missing_codepoints().iter().map(|ch| *ch as u32).collect(),
            preferred: self.text_intrinsic(command.entity),
            target_rect: self.node(command.entity).map_or(command.rect, |node| node.target_rect),
        })
    }
}
