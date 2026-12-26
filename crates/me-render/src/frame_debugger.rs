//! Single-viewport capture and inclusive replay shared by Editor and Player.

use crate::frame_2d::{CanvasPaint, bypasses_3d_graph};
use crate::lod_draw_evidence::{GeometryCameraEvidence, GeometrySourceEvidence, indexed_triangles};
pub use crate::frame_debug_preview::FrameDebugPreview;
use crate::pbr_pipeline::frame_debug_3d::{DebugAttachment, DebugEvent, DebugEventKind, DebugPass, FrameDebug3d, FrameDebugFeatures};
use crate::{CameraProjection, CameraStackCanvas2D, CameraStackDebugScope2D, CameraStackDrawInput2D, CameraStackMemberCanvas2D, CameraStackMode2D, CameraStackPlan2D, CameraStackRenderError2D, CanvasDraw, EditorOverlayRenderer, ExtractedScene, FrameTarget, LodDrawSource, LodScenePreviewOverride, LodViewPlan, OverlayDrawDesc, SceneRenderer};
use me_base::{AssetGuid, Mat4, Vec4};
use me_gpu::{DrawTruncateCursor, GlyphAtlas, GpuDevice, OrderedDrawInfo, OrderedPrimitive, wgpu};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fmt, sync::Arc, time::Instant};

mod graph_report;
pub use graph_report::*;
mod ordered;
mod pixel_history;
pub use pixel_history::*;
use pixel_history::{OutputTracker, PixelBatch, PixelHistoryCapture};
mod render_texture;
mod timing;
pub use timing::{GpuTimingMode, TimestampUnavailable};
use timing::PassTiming;

#[cfg(test)]
mod graph_tests;

#[cfg(test)]
#[path = "frame_debugger_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrameDebugTarget { #[default] GameView, SceneView }

impl FrameDebugTarget {
    fn lighting_preview(self) -> crate::Lighting2DPreview {
        match self {
            Self::SceneView => crate::Lighting2DPreview::Scene { enabled: true },
            Self::GameView => crate::Lighting2DPreview::Enabled,
        }
    }

    pub fn view_id(self) -> u32 { match self { Self::GameView => 2, Self::SceneView => 0 } }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum InspectAttachmentKind { #[default] Color0, Depth, Color1, Color2, Color3, Stencil }

impl InspectAttachmentKind {
    const DIRECTIONAL: [Self; 3] = [Self::Color1, Self::Color2, Self::Color3];
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum FrameDebugChannel { #[default] Rgba, Rgb, R, G, B, A }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DepthMapping { AutoContrast { min: f32, max: f32 }, Linear }

impl Default for DepthMapping {
    fn default() -> Self { Self::AutoContrast { min: 0.0, max: 1.0 } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameDebugPreviewOptions {
    pub attachment: InspectAttachmentKind,
    pub channel: FrameDebugChannel,
    pub exposure_ev: f32,
    pub depth: DepthMapping,
}

pub use FrameDebugPreviewOptions as PreviewOptions;

pub use crate::frame_debug_preview::CANVAS_STENCIL_PALETTE;

impl FrameDebugPreviewOptions {
    fn effective(mut self, kind: InspectAttachmentKind) -> Self {
        self.attachment = kind;
        match kind {
            InspectAttachmentKind::Color0 | InspectAttachmentKind::Color1 | InspectAttachmentKind::Color2 | InspectAttachmentKind::Color3 => {
                self.depth = DepthMapping::default();
                self.exposure_ev = if self.exposure_ev.is_finite() { self.exposure_ev.clamp(-6.0, 6.0) } else { 0.0 };
                if self.channel == FrameDebugChannel::A { self.exposure_ev = 0.0; }
            }
            InspectAttachmentKind::Depth => {
                self.channel = FrameDebugChannel::default();
                self.exposure_ev = 0.0;
                if let DepthMapping::AutoContrast { min, max } = self.depth {
                    let min = min.clamp(0.0, 1.0);
                    let max = max.clamp(0.0, 1.0);
                    self.depth = if max > min { DepthMapping::AutoContrast { min, max } } else { DepthMapping::default() };
                }
            }
            InspectAttachmentKind::Stencil => return Self { attachment: kind, ..Default::default() },
        }
        self
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub enum AttachmentLoad { Load, ClearColor([f64; 4]), ClearDepth(f32) }

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct AttachmentMeta {
    pub name: String,
    pub size: [u32; 2],
    pub format: String,
    pub array_layer: Option<u32>,
    pub load: AttachmentLoad,
    pub stored: bool,
    pub inspectable: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StencilAttachmentMeta {
    pub name: String,
    pub size: [u32; 2],
    pub format: String,
    pub clear: Option<u32>,
    pub stored: bool,
    #[serde(default)]
    pub inspectable: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct PassGroupRecord {
    pub pass_index: u32,
    pub submit_index: u32,
    pub graph_node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph_submit_index: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph_node_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph_exec_step: Option<u32>,
    pub pass_label: String,
    pub color_target: Option<AttachmentMeta>,
    pub depth_target: Option<AttachmentMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directional_targets: Option<[AttachmentMeta; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stencil_target: Option<StencilAttachmentMeta>,
    pub event_range: (u32, u32),
    pub gpu_time_ms: Option<f64>,
    pub cpu_encode_us: f64,
    pub reads: Vec<String>,
    pub writes: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrameEventKind {
    ClearPass,
    Draw { vertices: (u32, u32), instances: (u32, u32) },
    DrawIndexed { indices: (u32, u32), base_vertex: i32, instances: (u32, u32) },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum EventSourceSummary {
    MeshDraw { obj_idx: u32, mesh_id: u32, entity_bits: u64, vertex_count: u32, triangle_count: u32,
        double_sided: bool, transparent: bool, vertex_offset_bytes: u64, index_offset_bytes: u64, texture_layers: [u32; 4] },
    QuadBatch { space: String, texture_page: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        normal_texture_page: Option<usize>,
        instance_count: u32, solid_quads: u32, sprite_quads: u32, glyph_quads: u32, missing_quads: u32 },
    FullscreenOrClear { label: String },
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct PipelineStateSummary {
    pub blend_mode: String,
    pub depth_compare: Option<String>,
    pub depth_write: bool,
    pub cull_mode: Option<String>,
    pub topology: Option<String>,
    pub target_size: [u32; 2],
    pub bindings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stencil_reference: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stencil_write_mask: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world_sprite_mask: Option<WorldSpriteMaskEvent>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct WorldSpriteMaskEvent {
    pub attachment: String,
    pub sort_pair: crate::SpriteMaskSortPair,
    pub interaction: Option<crate::SpriteMaskInteraction>,
    pub samples: Vec<crate::SpriteMaskSampleInfo>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct QuadSourceSpan {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub world_sort_path: Vec<crate::World2dSortStep>,
    pub instances: (u32, u32),
    pub kind: String,
    pub entity_bits: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_record_id: Option<u64>,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_slice_id: u32,
    pub sprite_sort_key: Option<crate::sprite_pass::SpriteSortKey>,
    /// Lightmap slice encoded in the submitted instances, when lighting is enabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lightmap_slice: Option<u8>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Particle2dDrawEvidence {
    pub event_id: u32,
    /// Half-open range in the instance buffer for this draw event.
    pub instances: (u32, u32),
    pub emitter_entity_bits: u64,
    pub ordinal: u64,
    /// Sorting layer rank, order in layer, quantized world Z, and hierarchy preorder.
    pub sort_key: Option<crate::World2dSortKey>,
    pub frame_index: Option<u8>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct LodDrawEvidence {
    pub group_stable_id: Option<u64>,
    pub member_stable_id: u64,
    pub mesh_identity: u64,
    pub requested_level: Option<usize>,
    pub effective_level: usize,
    pub coverage: Option<f64>,
}

impl From<LodDrawSource> for LodDrawEvidence {
    fn from(source: LodDrawSource) -> Self {
        Self { group_stable_id: source.group_stable_id, member_stable_id: source.member_stable_id, mesh_identity: source.mesh_identity.0,
            requested_level: source.requested_level, effective_level: source.effective_level, coverage: source.coverage }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct LodSelectionEvidence {
    pub group_entity_bits: u64,
    pub group_stable_id: Option<u64>,
    pub requested_level: Option<usize>,
    pub effective_level: Option<usize>,
    pub coverage: Option<f64>,
    pub pixel_height: Option<f64>,
    pub color_visible: Option<bool>,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<LodScenePreviewEvidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world_sphere: Option<LodWorldSphereEvidence>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable_levels: Vec<LodLevelEvidence>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum LodScenePreviewEvidence {
    Level { level: usize },
    Cull,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct LodWorldSphereEvidence {
    pub center: [f64; 3],
    pub diameter: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct LodLevelEvidence {
    pub level: usize,
    pub empty: bool,
    pub member_issues: Vec<(u64, String)>,
}

/// Actual camera and group selections for this report's target, including groups with no Draw.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct LodViewEvidence {
    pub camera_entity_bits: Option<u64>,
    pub projection: CameraProjection,
    pub projection_rect: Option<[i64; 4]>,
    pub selections: Vec<LodSelectionEvidence>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pass_triangles: Vec<LodPassEvidence>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LodPassEvidence {
    pub pass_index: u32,
    pub triangles: u64,
}

impl LodViewEvidence {
    pub(crate) fn from_plan(plan: &LodViewPlan, scene: &ExtractedScene) -> Self {
        let camera = plan.frame_camera();
        Self { camera_entity_bits: camera.map_or(scene.active_camera, |camera| camera.entity).map(|entity| entity.to_bits()), projection: plan.camera.projection,
            projection_rect: camera.map(|camera| camera.projection_rect), selections: plan.selections().iter().map(|selection| LodSelectionEvidence {
                group_entity_bits: selection.group.to_bits(), group_stable_id: selection.group_stable_id,
                requested_level: selection.requested_level, effective_level: selection.effective_level, coverage: selection.coverage,
                pixel_height: selection.pixel_height, color_visible: selection.color_visible, status: format!("{:?}", selection.status),
                preview: selection.preview.map(|preview| match preview {
                    LodScenePreviewOverride::Level { level, .. } => LodScenePreviewEvidence::Level { level },
                    LodScenePreviewOverride::Cull { .. } => LodScenePreviewEvidence::Cull,
                }),
                world_sphere: selection.world_sphere.map(|sphere| LodWorldSphereEvidence { center: sphere.center, diameter: sphere.diameter }),
                issues: selection.issues.iter().map(|issue| format!("{issue:?}")).collect(),
                unavailable_levels: selection.levels.iter().enumerate().filter(|(_, level)| !level.is_usable()).map(|(index, level)| LodLevelEvidence {
                    level: index, empty: level.empty,
                    member_issues: level.member_issues.iter().map(|issue| (issue.stable_id, format!("{:?}", issue.kind))).collect(),
                }).collect(),
            }).collect(), pass_triangles: Vec::new() }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct FrameDebugEvent {
    pub event_id: u32,
    pub pass_index: u32,
    pub submit_index: u32,
    pub kind: FrameEventKind,
    pub pipeline_label: String,
    pub stage_tag: String,
    pub source: EventSourceSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lod_source: Option<LodDrawEvidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry_source: Option<GeometrySourceEvidence>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quad_sources: Vec<QuadSourceSpan>,
    pub state: PipelineStateSummary,
    pub inspectable_attachments: Vec<InspectAttachmentKind>,
    pub cpu_encode_us: f64,
}

impl FrameDebugEvent {
    pub fn preferred_attachment(&self, preferred: InspectAttachmentKind) -> Option<InspectAttachmentKind> {
        if self.inspectable_attachments.contains(&preferred) { Some(preferred) } else { self.inspectable_attachments.first().copied() }
    }

    /// Submitted LOD triangles, using the exact ranges encoded by this triangle-list draw.
    pub fn lod_triangles(&self) -> u64 {
        let FrameEventKind::DrawIndexed { indices, instances, .. } = self.kind else { return 0; };
        if self.lod_source.is_none() || self.state.topology.as_deref() != Some("TriangleList") { return 0; }
        indexed_triangles(indices, instances)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct FrameCaptureReport {
    pub schema_version: u32,
    pub target_viewport: FrameDebugTarget,
    pub target_size: [u32; 2],
    pub target_format: String,
    pub adapter_name: String,
    pub backend: String,
    pub bindless_slots_per_page: u32,
    pub gpu_timing_mode: GpuTimingMode,
    pub total_gpu_time_ms: Option<f64>,
    pub total_cpu_encode_us: f64,
    pub culled_graph_passes: usize,
    pub timestamp_pool_exhausted: bool,
    pub submits: Vec<String>,
    pub passes: Vec<PassGroupRecord>,
    pub events: Vec<FrameDebugEvent>,
    /// CPU 2D particles in encoded draw order, including texture and blend batch boundaries.
    #[serde(default)]
    pub particle_2d_order: Vec<Particle2dDrawEvidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lod_view: Option<LodViewEvidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry_camera: Option<GeometryCameraEvidence>,
    #[serde(default)]
    pub render_graph: RenderGraphCaptureState,
    #[serde(default)]
    pub unmapped_pass_indices: Vec<u32>,
}

impl FrameCaptureReport {
    pub fn canvas_mask_stencil(&self) -> Option<&StencilAttachmentMeta> {
        self.passes.iter().filter_map(|pass| pass.stencil_target.as_ref())
            .find(|stencil| stencil.inspectable && stencil.name == me_gpu::CanvasMaskStencil::NAME)
    }

    /// This report belongs to one captured target. Each shadow layer has its own pass index.
    pub fn lod_triangles_in_pass(&self, pass_index: u32) -> u64 {
        self.events.iter().filter(|event| event.pass_index == pass_index).map(FrameDebugEvent::lod_triangles).sum()
    }
}

#[derive(Clone)]
pub struct FrameDebugOverlay { pub desc: OverlayDrawDesc, pub projection: Mat4, pub depth: bool }

pub struct FrameCaptureInput<'a> {
    pub gpu: &'a GpuDevice,
    pub renderer: &'a mut SceneRenderer,
    pub overlay_renderer: Option<&'a mut EditorOverlayRenderer>,
    pub overlay: Option<FrameDebugOverlay>,
    pub scene: &'a ExtractedScene,
    pub canvas: CanvasDraw<'a>,
    pub target: FrameDebugTarget,
    pub size: [u32; 2],
    pub format: wgpu::TextureFormat,
}

pub struct FrameDebugCaptureInput<'a> {
    pub target: FrameDebugTarget,
    pub size: [u32; 2],
    pub format: wgpu::TextureFormat,
    pub scene: &'a ExtractedScene,
    pub canvas: CanvasDraw<'a>,
    pub overlay: Option<FrameDebugOverlay>,
}

#[derive(Debug)]
pub enum FrameDebugError {
    TargetViewportUnavailable([u32; 2]), UnsupportedTargetFormat(wgpu::TextureFormat), OverlayRendererMissing, LodPlanTargetMismatch,
    ResourcesChanged, EmptyCapture, StepOutOfRange { step: u32, last: u32 }, MissingAttachment(u32), Timing(me_gpu::GpuError), InvalidPreview(String),
    CameraStack(CameraStackRenderError2D),
}

impl fmt::Display for FrameDebugError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TargetViewportUnavailable([w, h]) => write!(f, "Frame Debugger target viewport unavailable ({w}x{h})"),
            Self::UnsupportedTargetFormat(format) => write!(f, "Frame Debugger target format {format:?} is unsupported"),
            Self::OverlayRendererMissing => f.write_str("Frame Debugger capture requires its editor overlay renderer"),
            Self::LodPlanTargetMismatch => f.write_str("Frame Debugger LOD plan does not match the target size, camera or preview scope"),
            Self::ResourcesChanged => f.write_str("Frame Debugger render resources changed"),
            Self::EmptyCapture => f.write_str("Frame Debugger capture encoded no draw or clear"),
            Self::StepOutOfRange { step, last } => write!(f, "Frame Debugger replay step {step} is outside 0..={last}"),
            Self::Timing(error) => write!(f, "Frame Debugger timing initialization failed: {error}"),
            Self::InvalidPreview(error) => write!(f, "Frame Debugger attachment preview failed: {error}"),
            Self::MissingAttachment(step) => write!(f, "Frame Debugger step {step} has no available attachment"),
            Self::CameraStack(error) => fmt::Display::fmt(error, f),
        }
    }
}

impl std::error::Error for FrameDebugError {}

pub struct FrozenFrameSession {
    report: FrameCaptureReport,
    capture_id: u64,
    pixel_history: PixelHistoryCapture,
    resources: Arc<()>,
    sprite_revision: u64,
    inputs: FrozenFrameInputs,
    preview: FrameDebugPreview,
    last_preview: Option<(u32, FrameDebugPreviewOptions)>,
    auxiliary: Option<Box<FrozenFrameSession>>,
    preview_is_auxiliary: bool,
}

struct FrozenFrameInputs {
    target: FrameDebugTarget,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    scene: ExtractedScene,
    lod_plan: Option<Arc<LodViewPlan>>,
    lighting_preview: crate::Lighting2DPreview,
    primitives: Vec<OrderedPrimitive>,
    glyphs: Option<GlyphAtlas>,
    overlay: Option<FrameDebugOverlay>,
    color: wgpu::TextureView,
    depth: Option<wgpu::TextureView>,
    stack: Option<FrozenCameraStack2D>,
    sprites: Option<std::cell::RefCell<FrozenSpriteBindings>>,
    textures: Option<std::cell::RefCell<me_gpu::BindlessTextureTable>>,
    auxiliary_label: Option<String>,
}

struct FrozenSpriteBindings {
    _lease: Arc<()>,
    sprites: std::collections::HashMap<(AssetGuid, u32), crate::SpriteTexture>,
    normals: std::collections::HashMap<(AssetGuid, u32), crate::SpriteTexture>,
    masks: std::collections::HashMap<crate::sprite_assets::SpriteReference, crate::sprite_mask::MaskSample>,
    tiles: crate::tilemap::TilemapCache,
}

impl FrozenSpriteBindings {
    fn new(state: &crate::frame_2d::Frame2d) -> Self {
        Self { _lease: state.sprite_debug_lease.clone(), sprites: state.sprites.clone(), normals: state.sprite_normals.clone(),
            masks: state.mask_assets.samples.clone(), tiles: state.tilemaps.freeze_bindings() }
    }

    fn swap(&mut self, state: &mut crate::frame_2d::Frame2d) {
        std::mem::swap(&mut self.sprites, &mut state.sprites);
        std::mem::swap(&mut self.normals, &mut state.sprite_normals);
        std::mem::swap(&mut self.masks, &mut state.mask_assets.samples);
        std::mem::swap(&mut self.tiles, &mut state.tilemaps);
    }
}

struct FrozenCameraStack2D {
    plan: CameraStackPlan2D,
    layers: HashMap<me_ecs::Entity, u8>,
    members: Vec<(Vec<OrderedPrimitive>, Vec<OrderedPrimitive>)>,
    overlay: Vec<OrderedPrimitive>,
    glyphs: Option<GlyphAtlas>,
}

impl FrozenFrameSession {
    pub fn capture(input: FrameCaptureInput<'_>) -> Result<Self, String> {
        let preview = input.target.lighting_preview();
        Self::capture_with_lighting(input, preview)
    }

    pub fn capture_with_lighting(input: FrameCaptureInput<'_>, preview: crate::Lighting2DPreview) -> Result<Self, String> {
        let FrameCaptureInput { gpu, renderer, overlay_renderer, overlay, scene, canvas, target, size, format } = input;
        if gpu.device != renderer.gpu.device { return Err("Frame Debugger GPU does not match the scene renderer".into()); }
        renderer.capture_frame_debug_with_lighting(FrameDebugCaptureInput { target, size, format, scene, canvas, overlay }, overlay_renderer.as_deref(), preview)
            .map_err(|error| error.to_string())
    }

    pub fn replay(&mut self, gpu: &GpuDevice, renderer: &mut SceneRenderer, overlay_renderer: Option<&mut EditorOverlayRenderer>,
        step: usize, options: PreviewOptions) -> Result<wgpu::TextureView, String> {
        if gpu.device != renderer.gpu.device { return Err("Frame Debugger GPU does not match the scene renderer".into()); }
        let step = u32::try_from(step).map_err(|_| format!("Frame Debugger replay step {step} is outside 0..={}", self.last_step()))?;
        renderer.replay_frame_debug(self, overlay_renderer.as_deref(), step, options)
            .map(|preview| preview.view().clone()).map_err(|error| error.to_string())
    }

    pub fn report(&self) -> &FrameCaptureReport { &self.report }
    pub fn lod_plan(&self) -> Option<&LodViewPlan> { self.inputs.lod_plan.as_deref() }
    pub fn last_step(&self) -> u32 { self.report.events.len().saturating_sub(1) as u32 }
    pub fn preview(&self) -> &FrameDebugPreview {
        match self.auxiliary.as_deref() {
            Some(auxiliary) if self.preview_is_auxiliary => auxiliary.preview(),
            _ => &self.preview,
        }
    }
    /// This capture retains its 2D sampling inputs across Sprite and Tile asset refreshes.
    pub fn retains_sprite_bindings(&self) -> bool { self.inputs.sprites.is_some() }
    pub fn resources_valid(&self, renderer: &SceneRenderer) -> bool {
        Arc::ptr_eq(&self.resources, &renderer.frame_debug_resources)
            && (self.retains_sprite_bindings() || self.sprite_revision == renderer.frame_2d.sprite_debug_revision)
    }
}

impl FrozenFrameInputs {
    fn encode(&self, renderer: &mut SceneRenderer, overlay_renderer: Option<&EditorOverlayRenderer>, run: CaptureRun<'_, '_>) {
        let cursor = match &run { CaptureRun::Replay { step, .. } => DrawTruncateCursor::through(*step), _ => DrawTruncateCursor::default() };
        let mut trace = FrameTrace::new(run, cursor, self.lod_plan.as_ref().map_or(self.scene.camera.proj, |plan| plan.camera.proj));
        trace.lod_plan = self.lod_plan.clone();
        trace.shared_color = Some(self.color.texture());
        let target = FrameTarget { color: &self.color, depth: self.depth.as_ref(), size: self.size, format: self.format };
        let mut sprites = self.sprites.as_ref().map(std::cell::RefCell::borrow_mut);
        if let Some(sprites) = &mut sprites { sprites.swap(&mut renderer.frame_2d); }
        let mut textures = self.textures.as_ref().map(std::cell::RefCell::borrow_mut);
        if let Some(textures) = &mut textures { std::mem::swap(&mut **textures, renderer.frame_2d.textures.as_mut().expect("frozen texture table")); }
        if let Some(label) = &self.auxiliary_label {
            renderer.swap_auxiliary_render_caches();
            renderer.frame_2d.render_texture_label = Some(label.clone());
        }
        let resolved_msaa_depth = if let Some(stack) = &self.stack {
            let members: Vec<_> = stack.members.iter().map(|(world, camera)| CameraStackMemberCanvas2D { world, camera }).collect();
            let canvas = CameraStackCanvas2D { members: &members, overlay: &stack.overlay, glyph_atlas: stack.glyphs.as_ref() };
            renderer.render_camera_stack_2d_inner(CameraStackDrawInput2D { scene: &self.scene, plan: &stack.plan, entity_layers: &stack.layers, canvas }, target, Some(&mut trace), None)
                .expect("validated frozen camera stack inputs");
            false
        } else {
            let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: self.glyphs.as_ref() };
            renderer.render_composed_frame_with_debug_lighting(&self.scene, target, CanvasPaint::Ordered(canvas), self.lighting_preview, &mut trace)
                .geometry.is_some_and(|geometry| geometry.resolved_msaa_depth)
        };
        if let Some(sprites) = &mut sprites { sprites.swap(&mut renderer.frame_2d); }
        if let Some(textures) = &mut textures { std::mem::swap(&mut **textures, renderer.frame_2d.textures.as_mut().expect("frozen texture table")); }
        if self.auxiliary_label.is_some() {
            renderer.frame_2d.render_texture_label = None;
            renderer.swap_auxiliary_render_caches();
        }
        if let (Some(overlay), Some(overlay_renderer)) = (self.overlay.as_ref(), overlay_renderer) && !trace.stopped()
            && !matches!(&trace.run, CaptureRun::History { .. }) {
            trace.include_history = false;
            let target = self.target.view_id();
            let mut desc = overlay.desc.clone();
            desc.resolved_msaa_depth = resolved_msaa_depth;
            overlay_renderer.render_desc_with_debug(&renderer.gpu, &self.color, self.depth.as_ref().filter(|_| overlay.depth),
                overlay.projection, desc, target, target, true, &mut trace);
        }
    }
}

impl SceneRenderer {
    pub(crate) fn invalidate_frame_debug_resources(&mut self) {
        if Arc::strong_count(&self.frame_debug_resources) > 1 { self.frame_debug_resources = Arc::new(()); }
    }

    pub fn capture_frame_debug(&mut self, input: FrameDebugCaptureInput<'_>, overlay: Option<&EditorOverlayRenderer>) -> Result<FrozenFrameSession, FrameDebugError> {
        let preview = input.target.lighting_preview();
        self.capture_frame_debug_with_lighting(input, overlay, preview)
    }

    pub fn capture_frame_debug_with_lighting(&mut self, input: FrameDebugCaptureInput<'_>, overlay: Option<&EditorOverlayRenderer>,
        lighting_preview: crate::Lighting2DPreview,
    ) -> Result<FrozenFrameSession, FrameDebugError> {
        self.capture_frame_debug_inputs(input, overlay, lighting_preview, None, None, None)
    }

    /// Capture an existing viewport plan, including a Scene-only preview override.
    pub fn capture_frame_debug_with_lod_plan(&mut self, input: FrameDebugCaptureInput<'_>, overlay: Option<&EditorOverlayRenderer>,
        lighting_preview: crate::Lighting2DPreview, plan: LodViewPlan,
    ) -> Result<FrozenFrameSession, FrameDebugError> {
        self.capture_frame_debug_inputs(input, overlay, lighting_preview, None, Some(plan), None)
    }

    /// Capture the same main-screen packets supplied to `render_camera_stack_2d`.
    pub fn capture_camera_stack_2d(&mut self, input: CameraStackDrawInput2D<'_>, format: wgpu::TextureFormat) -> Result<FrozenFrameSession, FrameDebugError> {
        self.capture_camera_stack_2d_with_lod_plan(input, format, None)
    }

    pub fn capture_camera_stack_2d_with_lod_plan(&mut self, input: CameraStackDrawInput2D<'_>, format: wgpu::TextureFormat, lod_plan: Option<LodViewPlan>) -> Result<FrozenFrameSession, FrameDebugError> {
        let CameraStackDrawInput2D { scene, plan, canvas, entity_layers } = input;
        let size = plan.target().size;
        if plan.mode() == CameraStackMode2D::Suspended { return Err(FrameDebugError::TargetViewportUnavailable(size)); }
        input.validate_canvas().map_err(FrameDebugError::CameraStack)?;
        let glyphs = canvas.glyph_atlas.filter(|_| canvas.overlay.iter().chain(canvas.members.iter().flat_map(|member| member.world.iter().chain(member.camera)))
            .any(OrderedPrimitive::uses_glyph_atlas)).map(|atlas| atlas.snapshot(&self.gpu));
        let stack = FrozenCameraStack2D { plan: plan.clone(), layers: entity_layers.clone(), glyphs,
            members: canvas.members.iter().map(|member| (member.world.to_vec(), member.camera.to_vec())).collect(), overlay: canvas.overlay.to_vec() };
        self.capture_frame_debug_inputs(FrameDebugCaptureInput { target: FrameDebugTarget::GameView, size, format, scene, canvas: CanvasDraw::default(), overlay: None },
            None, crate::Lighting2DPreview::Enabled, Some(stack), lod_plan, None)
    }

    fn capture_frame_debug_inputs(&mut self, input: FrameDebugCaptureInput<'_>, overlay: Option<&EditorOverlayRenderer>,
        lighting_preview: crate::Lighting2DPreview, stack: Option<FrozenCameraStack2D>, lod_plan: Option<LodViewPlan>, offscreen: Option<(bool, String)>,
    ) -> Result<FrozenFrameSession, FrameDebugError> {
        let FrameDebugCaptureInput { target, size, format, scene, canvas, overlay: frozen_overlay } = input;
        let gpu = Arc::clone(&self.gpu);
        if size.contains(&0) || size.into_iter().max().unwrap() > gpu.device.limits().max_texture_dimension_2d {
            return Err(FrameDebugError::TargetViewportUnavailable(size));
        }
        if !matches!(format, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb
            | wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Rgba16Float) {
            return Err(FrameDebugError::UnsupportedTargetFormat(format));
        }
        if frozen_overlay.is_some() && overlay.is_none() { return Err(FrameDebugError::OverlayRendererMissing); }
        let mut frozen_scene = scene.clone();
        let allows_3d = stack.as_ref().is_none_or(|stack| stack.plan.mode() == CameraStackMode2D::Single);
        if let Some(stack) = &stack && allows_3d {
            let member = &stack.plan.members()[0];
            frozen_scene.camera = member.camera;
            frozen_scene.active_camera = member.entity();
        }
        if let Some(plan) = &lod_plan {
            if !Arc::ptr_eq(&plan.resources.generation, &self.frame_debug_resources) { return Err(FrameDebugError::ResourcesChanged); }
            // The plan may have adjusted the horizontal projection for the target aspect.
            let mut camera = frozen_scene.camera;
            camera.proj.x_axis.x = plan.camera.proj.x_axis.x;
            if !allows_3d || plan.target_size() != size || plan.camera != camera
                || plan.frame_camera().is_some_and(|camera| camera.entity != frozen_scene.active_camera)
                || (target != FrameDebugTarget::SceneView && plan.selections().iter().any(|selection| selection.preview.is_some())) {
                return Err(FrameDebugError::LodPlanTargetMismatch);
            }
        }
        let lod_plan = lod_plan.or_else(|| (allows_3d && !scene.lod_groups.is_empty()).then(|| self.build_lod_view_plan(&frozen_scene, size, None)));
        let mut collector = None;
        let mut timing = PassTiming::begin(&gpu, &mut collector).map_err(FrameDebugError::Timing)?;
        let gpu_timing_mode = timing.mode();
        let mut report = FrameCaptureReport { schema_version: 2, target_viewport: target, target_size: size, target_format: format!("{format:?}"),
            adapter_name: gpu.caps.adapter_name.clone(), backend: format!("{:?}", gpu.caps.backend), bindless_slots_per_page: 1,
            gpu_timing_mode, total_gpu_time_ms: None, total_cpu_encode_us: 0.0, culled_graph_passes: 0, timestamp_pool_exhausted: false,
            submits: Vec::new(), passes: Vec::new(), events: Vec::new(), lod_view: lod_plan.as_ref().map(|plan| LodViewEvidence::from_plan(plan, &frozen_scene)),
            particle_2d_order: Vec::new(), geometry_camera: None, render_graph: RenderGraphCaptureState::default(), unmapped_pass_indices: Vec::new() };
        let target_view = |label, format, copy| gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label), size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | copy, view_formats: &[],
        }).create_view(&Default::default());
        let glyphs = canvas.glyph_atlas.filter(|_| canvas.primitives.iter().any(OrderedPrimitive::uses_glyph_atlas)).map(|atlas| atlas.snapshot(&gpu));
        let textures = self.freeze_render_texture_bindings().map(std::cell::RefCell::new);
        let sprites = (textures.is_some() || !scene.sprite_mask_receivers.is_empty() || !scene.trails_2d.is_empty() || !scene.lines_2d.is_empty()).then(|| std::cell::RefCell::new(FrozenSpriteBindings::new(&self.frame_2d)));
        let has_depth = offscreen.as_ref().map_or_else(|| stack.as_ref().is_none_or(|stack| stack.plan.target().has_depth), |(depth, _)| *depth);
        let is_auxiliary = offscreen.is_some();
        let inputs = FrozenFrameInputs { target, size, format, scene: frozen_scene, lod_plan: lod_plan.map(Arc::new), lighting_preview, stack,
            primitives: canvas.primitives.to_vec(), glyphs, overlay: frozen_overlay, sprites, textures, auxiliary_label: offscreen.map(|(_, label)| label),
            color: target_view("Frame Debugger frozen scene color", format, wgpu::TextureUsages::COPY_SRC),
            depth: has_depth.then(|| target_view("Frame Debugger frozen scene depth", wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::empty())) };
        let mut graphs = Vec::new();
        let mut pixel_history = PixelHistoryCapture::default();
        inputs.encode(self, overlay, CaptureRun::Capture { report: &mut report, timing: &mut timing, graphs: &mut graphs, pixel_history: Some(&mut pixel_history) });
        pixel_history.seal();
        if report.events.is_empty() { return Err(FrameDebugError::EmptyCapture); }
        if !inputs.scene.trails_2d.is_empty() || !inputs.scene.lines_2d.is_empty() || !inputs.scene.sorting_groups_2d.is_empty() || inputs.scene.particle_draws_2d.trail_segments() != 0 {
            use crate::{World2dDrawKind, World2dOrder};
            let line_ids: std::collections::HashMap<_, _> = inputs.scene.lines_2d.iter().filter_map(|line| Some((line.order.entity_bits(), line.scene_record_id?))).collect();
            let particles: std::collections::HashSet<_> = report.particle_2d_order.iter().map(|draw| (draw.event_id, draw.instances)).collect();
            let world_spans = report.events.iter_mut().filter(|event| event.stage_tag == "world_sprite_batch").flat_map(|event| {
                let id = event.event_id;
                event.quad_sources.iter_mut().map(move |span| (id, span))
            });
            for (event_id, span) in world_spans {
                if let Some(key) = span.sprite_sort_key {
                    let kind = if particles.contains(&(event_id, span.instances)) { World2dDrawKind::Particle }
                    else if span.kind == "LineRenderer2D" {
                        span.scene_record_id = line_ids.get(&span.entity_bits).copied();
                        World2dDrawKind::LineRenderer2D
                    } else if span.kind == "Trail" { World2dDrawKind::Trail } else {
                        let entity = me_ecs::Entity::from_bits(span.entity_bits);
                        if inputs.scene.sprites.iter().any(|item| item.entity == entity && item.sort_key == key) { World2dDrawKind::Sprite }
                        else if inputs.scene.tilemaps.layers.iter().any(|item| item.entity == entity && item.sort_key == key) { World2dDrawKind::Tilemap }
                        else { World2dDrawKind::Particle }
                    };
                    let order = World2dOrder::new(key, me_ecs::Entity::from_bits(span.entity_bits), kind);
                    span.world_sort_path = inputs.scene.sorting_groups_2d.path(order).collect();
                }
            }
        }
        if report.lod_view.is_some() {
            let triangles = report.passes.iter().filter(|pass| matches!(pass.graph_node.as_deref(), Some("shadow_csm" | "forward_pbr")))
                .map(|pass| LodPassEvidence { pass_index: pass.pass_index, triangles: report.lod_triangles_in_pass(pass.pass_index) }).collect();
            report.lod_view.as_mut().unwrap().pass_triangles = triangles;
        }
        report.bindless_slots_per_page = self.frame_2d.textures.as_ref().map_or(1, |table| table.slots_per_page());
        report.timestamp_pool_exhausted = timing.pool_exhausted();
        let timing_result = timing.finish(&gpu);
        let gpu_timing_valid = timing_result.is_ok() && matches!(gpu_timing_mode, GpuTimingMode::Hardware { .. });
        match timing_result {
            Ok(durations) => {
                for pass in &mut report.passes { pass.gpu_time_ms = durations.gpu_time_ms(pass.pass_index); }
                report.total_gpu_time_ms = durations.total_gpu_time_ms();
            }
            Err(error) => tracing::warn!(%error, "Frame Debugger timestamp readback failed"),
        }
        let pure_2d = is_auxiliary && !has_depth || inputs.stack.as_ref().is_some_and(|stack| stack.plan.mode() == CameraStackMode2D::Stacked) || bypasses_3d_graph(&inputs.scene);
        let no_graph = if pure_2d { NoGraphReason::PureOrtho2DBypass } else { NoGraphReason::NoGraphSubmitted };
        report.finish_graph_capture(graphs, no_graph, gpu_timing_valid);
        let mut session = FrozenFrameSession { report, capture_id: pixel_history::next_capture_id(), pixel_history,
            resources: Arc::clone(&self.frame_debug_resources), sprite_revision: self.frame_2d.sprite_debug_revision, inputs,
            preview: FrameDebugPreview::new(&gpu, size), last_preview: None, auxiliary: None, preview_is_auxiliary: false };
        if !is_auxiliary && target == FrameDebugTarget::GameView && let Some(aux) = self.render_textures.auxiliary.take() {
            let result = self.capture_frame_debug_inputs(FrameDebugCaptureInput { target, size: aux.size, format: wgpu::TextureFormat::Rgba8UnormSrgb,
                scene: &aux.scene, canvas: CanvasDraw { primitives: &aux.primitives, glyph_atlas: aux.glyphs.as_ref() }, overlay: None },
                None, crate::Lighting2DPreview::Enabled, None, None, Some((aux.has_depth, format!("me-render-offscreen-rt:{}", aux.name))));
            let mut captured = match result {
                Ok(captured) => captured,
                Err(error) => {
                    self.render_textures.auxiliary = Some(aux);
                    return Err(error);
                }
            };
            render_texture::prepend(&mut session.report, &mut captured.report, &aux);
            self.render_textures.auxiliary = Some(aux);
            session.auxiliary = Some(Box::new(captured));
        }
        let last = session.last_step();
        self.replay_frame_debug(&mut session, overlay, last, FrameDebugPreviewOptions::default())?;
        Ok(session)
    }

    pub fn replay_frame_debug<'a>(&mut self, session: &'a mut FrozenFrameSession, overlay: Option<&EditorOverlayRenderer>, step: u32,
        options: FrameDebugPreviewOptions,
    ) -> Result<&'a FrameDebugPreview, FrameDebugError> {
        if !session.resources_valid(self) { return Err(FrameDebugError::ResourcesChanged); }
        if session.inputs.overlay.is_some() && overlay.is_none() { return Err(FrameDebugError::OverlayRendererMissing); }
        let prefix = session.auxiliary.as_ref().map_or(0, |aux| aux.report.events.len() as u32);
        if step < prefix {
            session.preview_is_auxiliary = true;
            return self.replay_frame_debug(session.auxiliary.as_mut().unwrap(), None, step, options);
        }
        session.preview_is_auxiliary = false;
        let event = session.report.events.get(step as usize).ok_or(FrameDebugError::StepOutOfRange { step, last: session.last_step() })?;
        let kind = if options.attachment == InspectAttachmentKind::Stencil && session.report.canvas_mask_stencil().is_some() { Some(InspectAttachmentKind::Stencil) }
            else { event.preferred_attachment(options.attachment) }.ok_or(FrameDebugError::MissingAttachment(step))?;
        let options = options.effective(kind);
        if session.last_preview != Some((step, options)) {
            session.last_preview = None;
            session.preview.attachment = None;
            session.preview.error = None;
            session.inputs.encode(self, overlay, CaptureRun::Replay { step: step - prefix, options, preview: &mut session.preview });
            if let Some(error) = session.preview.error.take() { return Err(FrameDebugError::InvalidPreview(error)); }
            if kind == InspectAttachmentKind::Stencil && session.preview.attachment().is_none() { session.preview.clear_stencil(&self.gpu); }
            if session.preview.attachment().is_none() { return Err(FrameDebugError::MissingAttachment(step)); }
            session.last_preview = Some((step, options));
        }
        Ok(&session.preview)
    }
}

enum CaptureRun<'a, 'gpu> {
    Capture { report: &'a mut FrameCaptureReport, timing: &'a mut PassTiming<'gpu>, graphs: &'a mut Vec<CompiledGraphReport>, pixel_history: Option<&'a mut PixelHistoryCapture> },
    Replay { step: u32, options: FrameDebugPreviewOptions, preview: &'a mut FrameDebugPreview },
    History { batch: &'a mut PixelBatch },
}

struct FrameTrace<'a, 'gpu> {
    run: CaptureRun<'a, 'gpu>, cursor: DrawTruncateCursor, pass_started: Option<Instant>, projection: Mat4, stack_scope: Option<CameraStackDebugScope2D>,
    lod_plan: Option<Arc<LodViewPlan>>,
    shared_color: Option<&'a wgpu::Texture>,
    include_history: bool,
    history_targets: OutputTracker,
    history_submit: u32,
    history_pass: u32,
}

impl<'a, 'gpu> FrameTrace<'a, 'gpu> {
    fn new(run: CaptureRun<'a, 'gpu>, cursor: DrawTruncateCursor, projection: Mat4) -> Self {
        Self { run, cursor, pass_started: None, projection, stack_scope: None, lod_plan: None,
            shared_color: None, include_history: true, history_targets: OutputTracker::default(), history_submit: u32::MAX, history_pass: 0 }
    }

    fn record(&mut self, kind: FrameEventKind, stage: &str, pipeline_label: &str, source: impl FnOnce() -> EventSourceSummary,
        state: impl FnOnce() -> PipelineStateSummary, cpu_encode_us: f64,
    ) -> Option<&mut FrameDebugEvent> {
        let event_id = self.cursor.record()?;
        let CaptureRun::Capture { report, .. } = &mut self.run else { return None; };
        let pass = report.passes.last().expect("draw events belong to an open pass");
        let attach = |value: &Option<AttachmentMeta>| value.as_ref().is_some_and(|data| data.inspectable);
        let inspectable_attachments = [
            attach(&pass.color_target).then_some(InspectAttachmentKind::Color0),
            attach(&pass.depth_target).then_some(InspectAttachmentKind::Depth),
            pass.stencil_target.as_ref().is_some_and(|data| data.inspectable).then_some(InspectAttachmentKind::Stencil),
        ].into_iter().flatten().chain(pass.directional_targets.iter().flatten().zip(InspectAttachmentKind::DIRECTIONAL)
            .filter_map(|(target, kind)| target.inspectable.then_some(kind))).collect();
        let mut state = state();
        state.target_size = pass.color_target.as_ref().or(pass.depth_target.as_ref()).map_or(report.target_size, |target| target.size);
        report.events.push(FrameDebugEvent { event_id, pass_index: pass.pass_index, submit_index: pass.submit_index, kind,
            pipeline_label: pipeline_label.into(), stage_tag: stage.into(), source: source(), lod_source: None, geometry_source: None, quad_sources: Vec::new(), state, inspectable_attachments, cpu_encode_us });
        report.events.last_mut()
    }
}

impl FrameDebug3d for FrameTrace<'_, '_> {
    fn stopped(&self) -> bool { self.cursor.stopped() }
    fn frozen_lod_plan(&self) -> Option<Arc<LodViewPlan>> { self.lod_plan.clone() }
    fn camera_stack_scope(&mut self, scope: CameraStackDebugScope2D, projection: Mat4) {
        self.stack_scope = Some(scope);
        self.projection = projection;
        self.history_targets.camera_scope = scope.order;
        if let CaptureRun::Capture { pixel_history: Some(history), .. } = &mut self.run { history.set_camera_scope(scope.order); }
    }
    fn features(&self) -> FrameDebugFeatures {
        match self.run { CaptureRun::Capture { .. } => FrameDebugFeatures::GRAPH_INSPECTION, _ => FrameDebugFeatures::default() }
    }
    fn wants_geometry_evidence(&self) -> bool { matches!(self.run, CaptureRun::Capture { .. }) }
    fn geometry_view(&mut self, camera: Option<GeometryCameraEvidence>, _: &ExtractedScene, _: Option<&LodViewPlan>) {
        if let CaptureRun::Capture { report, .. } = &mut self.run { report.geometry_camera = camera; }
    }
    fn graph_compiled(&mut self, culled_passes: usize) {
        if let CaptureRun::Capture { report, .. } = &mut self.run { report.culled_graph_passes += culled_passes; }
    }
    fn begin_submit(&mut self, label: &'static str) {
        self.history_submit = self.history_submit.wrapping_add(1);
        if let CaptureRun::Capture { report, .. } = &mut self.run {
            report.submits.push(self.stack_scope.map_or_else(|| label.into(), |scope| scope.submit_label(label)));
        }
    }
    fn graph_inspected(&mut self, inspection: me_gpu::GraphInspection) {
        if let CaptureRun::Capture { report, graphs, .. } = &mut self.run {
            let submit_index = (report.submits.len() - 1) as u32;
            graphs.push(CompiledGraphReport::from_inspection(submit_index, report.submits[submit_index as usize].clone(), inspection));
        }
    }
    fn begin_pass(&mut self, pass: &DebugPass<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let CaptureRun::Capture { report, timing, .. } = &mut self.run else { return None; };
        self.pass_started = Some(Instant::now());
        let pass_index = report.passes.len() as u32;
        let graph_resources = |writes| pass.graph.map(|graph| {
            let ids = if writes { graph.writes } else { graph.reads };
            ids.iter().filter_map(|&id| graph.resource(id)).map(|r| {
                format!("{} [{}; slot {:?}]", r.label.unwrap_or("unnamed"), r.id.0, r.physical_slot)
            }).collect()
        }).unwrap_or_default();
        let mut reads: Vec<String> = graph_resources(false);
        if pass.sampled_lightmap { reads.push("lightmap_2d array".into()); }
        let mut writes: Vec<String> = graph_resources(true);
        writes.extend(pass.color.iter().chain(pass.directional_colors.iter().flatten())
            .filter_map(|color| color.array_layer.map(|layer| format!("{} [{layer}]", color.name))));
        let color_meta = |attachment: &DebugAttachment<'_, wgpu::Color>| attachment_meta(attachment, InspectAttachmentKind::Color0,
            |c| AttachmentLoad::ClearColor([c.r, c.g, c.b, c.a]));
        let submit_index = (report.submits.len() - 1) as u32;
        report.passes.push(PassGroupRecord { pass_index, submit_index,
            graph_node: pass.graph.map(|graph| graph.name.into()), graph_submit_index: pass.graph.map(|_| submit_index),
            graph_node_id: pass.graph.map(|graph| graph.node_id.0), graph_exec_step: pass.graph.map(|graph| graph.exec_step), pass_label: pass.label.into(),
            color_target: pass.color.as_ref().map(color_meta),
            directional_targets: pass.directional_colors.as_ref().map(|colors| std::array::from_fn(|i| color_meta(&colors[i]))),
            depth_target: pass.depth.as_ref().map(|a| attachment_meta(a, InspectAttachmentKind::Depth, AttachmentLoad::ClearDepth)),
            stencil_target: pass.stencil.as_ref().map(|a| StencilAttachmentMeta { name: a.name.into(), size: a.size,
                format: format!("{:?}", a.format), stored: a.ops.store == wgpu::StoreOp::Store, inspectable: a.inspectable_view().is_some(),
                clear: match a.ops.load { wgpu::LoadOp::Clear(value) => Some(value), _ => None } }),
            event_range: (self.cursor.next_event(), self.cursor.next_event()), gpu_time_ms: None, cpu_encode_us: 0.0,
            reads, writes });
        timing.pass_writes(pass_index)
    }
    fn event(&mut self, event: DebugEvent) {
        let kind = match event.kind {
            DebugEventKind::ClearPass => FrameEventKind::ClearPass,
            DebugEventKind::Draw { vertices, instances } => FrameEventKind::Draw { vertices, instances },
            DebugEventKind::DrawIndexed { indices, base_vertex, instances } => FrameEventKind::DrawIndexed { indices, base_vertex, instances },
        };
        let recorded = self.record(kind, event.stage, event.pipeline.map_or("", |p| p.label), || match event.mesh {
            Some(mesh) => EventSourceSummary::MeshDraw { obj_idx: mesh.obj_idx, mesh_id: mesh.mesh_id, entity_bits: mesh.entity.to_bits(),
                vertex_count: mesh.vertex_count, triangle_count: mesh.triangle_count, double_sided: mesh.double_sided, transparent: mesh.transparent,
                vertex_offset_bytes: mesh.vertex_offset_bytes, index_offset_bytes: mesh.index_offset_bytes, texture_layers: mesh.texture_layers },
            None => EventSourceSummary::FullscreenOrClear { label: event.source_label.into() },
        }, || {
            let mut state = PipelineStateSummary { bindings: event.bindings.iter().map(|label| (*label).into()).collect(), ..Default::default() };
            if let Some(p) = event.pipeline {
                state.blend_mode = p.blend.map_or_else(|| "Opaque".into(), |blend| format!("{blend:?}"));
                state.depth_compare = p.depth_compare.map(|compare| format!("{compare:?}"));
                state.depth_write = p.depth_write;
                state.cull_mode = p.cull_mode.map(|face| format!("{face:?}"));
                state.topology = Some(format!("{:?}", p.topology));
            }
            state
        }, event.cpu_encode_us);
        if let Some(recorded) = recorded && let Some(mesh) = event.mesh {
            recorded.lod_source = mesh.lod_source.map(LodDrawEvidence::from);
            recorded.geometry_source = mesh.geometry_source;
        }
    }
    fn ordered_draw(&mut self, stage: &'static str, draw: OrderedDrawInfo) {
        self.record_ordered_draw(stage, draw);
    }
    fn world_mask_established(&mut self, pair: crate::SpriteMaskSortPair, samples: &[crate::SpriteMaskSampleInfo]) {
        let kind = if samples.is_empty() { FrameEventKind::ClearPass }
            else { FrameEventKind::Draw { vertices: (0, 4), instances: (0, samples.len() as u32) } };
        self.record(kind, "world_sprite_mask_establish", "World Sprite Mask Alpha union",
            || EventSourceSummary::FullscreenOrClear { label: "World Sprite Mask coverage".into() },
            || PipelineStateSummary { bindings: vec!["World Sprite Mask Alpha pages".into()], world_sprite_mask: Some(WorldSpriteMaskEvent {
                attachment: "world_sprite_mask_coverage".into(), sort_pair: pair, interaction: None, samples: samples.to_vec(),
            }), ..Default::default() }, 0.0);
    }
    fn world_mask_receiver_draw(&mut self, pair: crate::SpriteMaskSortPair, mode: crate::SpriteMaskInteraction, draw: OrderedDrawInfo) {
        self.record_ordered_draw_with_mask("world_sprite_batch", draw, Some((pair, mode)));
    }
    fn end_pass(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, pass: &DebugPass<'_>) {
        match &mut self.run {
            CaptureRun::Capture { report, pixel_history, .. } => {
                let group = report.passes.last_mut().expect("end_pass after begin_pass");
                group.event_range.1 = self.cursor.next_event();
                group.cpu_encode_us = self.pass_started.take().unwrap().elapsed().as_secs_f64() * 1_000_000.0;
                report.total_cpu_encode_us += group.cpu_encode_us;
                if let Some(history) = pixel_history {
                    if self.include_history { history.record(self.history_submit, pass, self.shared_color); }
                    else { history.record_preview(self.history_submit, pass, self.shared_color); }
                }
            }
            CaptureRun::History { batch } => {
                let colors = self.history_targets.observe(self.history_submit, pass, self.shared_color);
                batch.copy(encoder, self.history_pass, &colors);
                self.history_pass += 1;
            }
            CaptureRun::Replay { options, preview, .. } if self.cursor.stopped() || options.attachment == InspectAttachmentKind::Stencil => {
                let view = match options.attachment {
                    InspectAttachmentKind::Color0 => pass.color.as_ref().filter(|a| inspectable(a, options.attachment)).map(|a| a.view),
                    InspectAttachmentKind::Depth => pass.depth.as_ref().filter(|a| inspectable(a, options.attachment)).map(|a| a.view),
                    InspectAttachmentKind::Stencil => pass.stencil.as_ref().and_then(|a| a.inspectable_view()),
                    kind => InspectAttachmentKind::DIRECTIONAL.iter().position(|&candidate| candidate == kind)
                        .and_then(|i| pass.directional_colors.as_ref()?.get(i)).filter(|a| inspectable(a, kind)).map(|a| a.view),
                };
                if let Some(view) = view {
                    let projection = self.projection;
                    let shadow_csm = pass.label == "shadow_csm_pass";
                    let linear = shadow_csm || projection.w_axis.w != 0.0;
                    let range = if shadow_csm { [0.5, 140.0] } else { projection_planes(projection) };
                    preview.encode(gpu, encoder, view, *options, range, linear);
                }
            }
            CaptureRun::Replay { .. } => {}
        }
    }
    fn end_submit(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if let CaptureRun::Capture { report, timing, .. } = &mut self.run {
            timing.resolve_passes(encoder, report.passes.len() as u32);
        }
    }
}

fn projection_planes(projection: Mat4) -> [f32; 2] {
    let inverse = projection.inverse();
    let planes = [0.0, 1.0].map(|z| { let view = inverse * Vec4::new(0.0, 0.0, z, 1.0); -view.z / view.w });
    if planes[0].is_finite() && planes[1].is_finite() && planes[0] > 0.0 && planes[1] > planes[0] { planes } else { [0.1, 1000.0] }
}

fn inspectable<T>(attachment: &DebugAttachment<'_, T>, kind: InspectAttachmentKind) -> bool {
    attachment.can_sample() && match kind {
        InspectAttachmentKind::Color0 | InspectAttachmentKind::Color1 | InspectAttachmentKind::Color2 | InspectAttachmentKind::Color3 => matches!(attachment.format(), wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb
            | wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Rgba16Float
            | wgpu::TextureFormat::R16Float | wgpu::TextureFormat::R8Unorm | wgpu::TextureFormat::R32Float),
        InspectAttachmentKind::Depth => matches!(attachment.format(), wgpu::TextureFormat::Depth32Float | wgpu::TextureFormat::Depth24Plus | wgpu::TextureFormat::Depth16Unorm),
        InspectAttachmentKind::Stencil => false,
    }
}

fn attachment_meta<T: Copy>(attachment: &DebugAttachment<'_, T>, kind: InspectAttachmentKind, clear: impl FnOnce(T) -> AttachmentLoad) -> AttachmentMeta {
    AttachmentMeta { name: attachment.name.into(), size: attachment.size(), format: format!("{:?}", attachment.format()),
        array_layer: attachment.array_layer, stored: attachment.ops.store == wgpu::StoreOp::Store, inspectable: inspectable(attachment, kind),
        load: match attachment.ops.load { wgpu::LoadOp::Clear(value) => clear(value), _ => AttachmentLoad::Load } }
}
