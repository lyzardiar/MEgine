use super::{GpuTimingMode, RenderGraphCaptureState};
use crate::lod_draw_evidence::{GeometryCameraEvidence, GeometrySourceEvidence, indexed_triangles};
use crate::{CameraProjection, CameraStackRenderError2D, CanvasDraw, EditorOverlayRenderer, ExtractedScene, LodDrawSource, LodScenePreviewOverride, LodViewPlan, OverlayDrawDesc, SceneRenderer};
use me_base::{AssetGuid, Mat4};
use me_gpu::{GpuDevice, wgpu};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum FrameDebugTarget { #[default] GameView, SceneView }

impl FrameDebugTarget {
    pub(super) fn lighting_preview(self) -> crate::Lighting2DPreview {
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
    pub(super) const DIRECTIONAL: [Self; 3] = [Self::Color1, Self::Color2, Self::Color3];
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
    pub(super) fn effective(mut self, kind: InspectAttachmentKind) -> Self {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occlusion_stats: Option<crate::pbr_pipeline::OcclusionFrameStats>,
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
