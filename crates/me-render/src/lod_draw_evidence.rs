//! Read-only evidence from the ordinary 3D encoder or a formal frozen frame report.

use crate::frame_2d::CanvasPaint;
use crate::pbr_pipeline::frame_debug_3d::{DebugEvent, DebugEventKind, DebugPass, FrameDebug3d, FrameDebugFeatures};
use crate::{CameraProjection, CameraStackDrawInput2D, CameraStackFrameStats2D, CameraStackMode2D, CameraStackRenderError2D, CanvasDraw, EventSourceSummary, ExtractedScene, Frame2dStats, FrameCaptureReport, FrameDebugTarget, FrameEventKind, FrameTarget, Lighting2DPreview, LodDrawEvidence, LodPassEvidence, LodViewEvidence, LodViewPlan, SceneRenderer};
use me_gpu::{GpuDevice, wgpu};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct GeometryCameraEvidence {
    pub entity_bits: Option<u64>,
    pub projection: CameraProjection,
    pub view: [f32; 16],
    pub view_projection: [f32; 16],
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GeometrySourceEvidence {
    pub renderer_stable_id: Option<u64>,
    pub mesh_identity: u64,
    /// SHA-256 bytes of the uploaded triangle indices as little-endian u32 words, in order.
    pub index_sha256: [u8; 32],
    pub color_decision: GeometryColorDecision,
    /// MeshRenderer shadow mode: Off=0, On=1, TwoSided=2, ShadowsOnly=3.
    pub cast_shadows: u8,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GeometryColorDecision { Eligible, OutsideFrustum, ShadowsOnly, WireframeOnly }

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GeometryPassKind {
    Forward,
    DirectionalShadow { cascade: u32 },
    LocalShadow { slot: u32 },
}

impl GeometryPassKind {
    fn encoded(label: &str, depth_layer: Option<u32>) -> Option<Self> {
        match label {
            "forward_pbr_pass" => Some(Self::Forward),
            // The current renderer encodes one directional shadow map.
            "shadow_csm_pass" => Some(Self::DirectionalShadow { cascade: depth_layer.unwrap_or(0) }),
            label if label.starts_with("shadow_local_pass[") => depth_layer.map(|slot| Self::LocalShadow { slot }),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct GeometryDrawEvidence {
    pub event_id: u32,
    pub stage: String,
    pub pipeline: String,
    pub cull_mode: Option<String>,
    pub indices: (u32, u32),
    pub base_vertex: i32,
    pub instances: (u32, u32),
    pub index_offset_bytes: u64,
    pub entity_bits: u64,
    /// Absent when importing a frozen report written before geometry evidence was added.
    pub source: Option<GeometrySourceEvidence>,
    pub lod: Option<LodDrawEvidence>,
}

impl GeometryDrawEvidence {
    pub fn triangles(&self) -> u64 { indexed_triangles(self.indices, self.instances) }
}

pub(crate) fn indexed_triangles((i0, i1): (u32, u32), (s0, s1): (u32, u32)) -> u64 {
    u64::from(i1.saturating_sub(i0) / 3) * u64::from(s1.saturating_sub(s0))
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct GeometryPassEvidence {
    pub pass_index: u32,
    pub submit_index: u32,
    pub label: String,
    pub kind: GeometryPassKind,
    pub draws: Vec<GeometryDrawEvidence>,
}

impl GeometryPassEvidence {
    pub fn lod_triangles(&self) -> u64 { self.lod_triangles_matching(|_| true) }

    pub fn lod_triangles_for(&self, group_stable_id: u64) -> u64 {
        self.lod_triangles_matching(|lod| lod.group_stable_id == Some(group_stable_id))
    }

    fn lod_triangles_matching(&self, include: impl Fn(&LodDrawEvidence) -> bool) -> u64 {
        self.draws.iter().filter(|draw| draw.lod.as_ref().is_some_and(&include)).map(GeometryDrawEvidence::triangles).sum()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct LodFrameDrawEvidence {
    pub target: FrameDebugTarget,
    pub target_size: [u32; 2],
    pub camera: Option<GeometryCameraEvidence>,
    pub lod_view: Option<LodViewEvidence>,
    /// Includes encoded geometry passes with zero triangle Draws.
    pub passes: Vec<GeometryPassEvidence>,
}

impl LodFrameDrawEvidence {
    /// Project the formal report without encoding a new frame or consulting current scene state.
    pub fn from_frozen(report: &FrameCaptureReport) -> Self {
        let mut evidence = Self::new(report.target_viewport, report.target_size);
        evidence.camera = report.geometry_camera;
        evidence.lod_view = report.lod_view.clone();
        for pass in &report.passes {
            let Some(kind) = GeometryPassKind::encoded(&pass.pass_label, pass.depth_target.as_ref().and_then(|target| target.array_layer)) else { continue; };
            let events = report.events.get(pass.event_range.0 as usize..pass.event_range.1 as usize).unwrap_or_default();
            let draws = events.iter().filter_map(|event| {
                let FrameEventKind::DrawIndexed { indices, base_vertex, instances } = event.kind else { return None; };
                let EventSourceSummary::MeshDraw { entity_bits, index_offset_bytes, .. } = event.source else { return None; };
                if !is_geometry_stage(&event.stage_tag) || event.state.topology.as_deref() != Some("TriangleList") { return None; }
                Some(GeometryDrawEvidence { event_id: event.event_id, stage: event.stage_tag.clone(), pipeline: event.pipeline_label.clone(),
                    cull_mode: event.state.cull_mode.clone(), indices, base_vertex, instances, index_offset_bytes, entity_bits, source: event.geometry_source, lod: event.lod_source })
            }).collect();
            evidence.passes.push(GeometryPassEvidence { pass_index: pass.pass_index, submit_index: pass.submit_index, label: pass.pass_label.clone(), kind, draws });
        }
        evidence.finish()
    }

    fn new(target: FrameDebugTarget, target_size: [u32; 2]) -> Self {
        Self { target, target_size, camera: None, lod_view: None, passes: Vec::new() }
    }

    fn finish(mut self) -> Self {
        if let Some(view) = &mut self.lod_view {
            view.pass_triangles = self.passes.iter().map(|pass| LodPassEvidence { pass_index: pass.pass_index, triangles: pass.lod_triangles() }).collect();
        }
        self
    }
}

impl SceneRenderer {
    /// Render the ordinary composed viewport and observe its 3D submission. Pass the Scene
    /// preview plan when the viewport uses one. A mismatched plan follows the normal render guard.
    pub fn render_frame_with_draw_evidence(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>,
        viewport: FrameDebugTarget, preview: Lighting2DPreview, plan: Option<&LodViewPlan>,
    ) -> (Frame2dStats, LodFrameDrawEvidence) {
        let mut trace = GeometryTrace::new(viewport, target.size);
        let stats = self.render_composed_frame_with_world(scene, target, CanvasPaint::Ordered(canvas), &[], preview, None, Some(&mut trace), None, plan);
        (stats, trace.evidence.finish())
    }

    /// Observe the normal Game camera-stack path. Stacked 2D targets have no 3D submission.
    pub fn render_camera_stack_2d_with_draw_evidence(&mut self, input: CameraStackDrawInput2D<'_>, target: FrameTarget<'_>, plan: Option<&LodViewPlan>,
    ) -> Result<(CameraStackFrameStats2D, LodFrameDrawEvidence), CameraStackRenderError2D> {
        let mut trace = GeometryTrace::new(FrameDebugTarget::GameView, target.size);
        let observer = (input.plan.mode() == CameraStackMode2D::Single).then_some(&mut trace as &mut dyn FrameDebug3d);
        let stats = self.render_camera_stack_2d_inner(input, target, observer, plan)?;
        Ok((stats, trace.evidence.finish()))
    }
}

fn is_geometry_stage(stage: &str) -> bool { matches!(stage, "pbr_opaque" | "pbr_transparent" | "shadow_caster") }

pub(crate) fn index_fingerprint(indices: &[u32]) -> [u8; 32] {
    #[cfg(target_endian = "little")]
    { Sha256::digest(bytemuck::cast_slice(indices)).into() }
    #[cfg(target_endian = "big")]
    {
        let mut hash = Sha256::new();
        for index in indices { hash.update(index.to_le_bytes()); }
        hash.finalize().into()
    }
}

struct GeometryTrace {
    evidence: LodFrameDrawEvidence,
    submit_count: u32,
    pass_count: u32,
    event_count: u32,
    in_geometry_pass: bool,
}

impl GeometryTrace {
    fn new(target: FrameDebugTarget, size: [u32; 2]) -> Self {
        Self { evidence: LodFrameDrawEvidence::new(target, size), submit_count: 0, pass_count: 0, event_count: 0, in_geometry_pass: false }
    }
}

impl FrameDebug3d for GeometryTrace {
    fn stopped(&self) -> bool { false }
    fn features(&self) -> FrameDebugFeatures { FrameDebugFeatures::GEOMETRY_ONLY }
    fn wants_geometry_evidence(&self) -> bool { true }
    fn geometry_view(&mut self, camera: Option<GeometryCameraEvidence>, scene: &ExtractedScene, plan: Option<&LodViewPlan>) {
        self.evidence.camera = camera;
        self.evidence.lod_view = plan.map(|plan| LodViewEvidence::from_plan(plan, scene));
    }
    fn graph_compiled(&mut self, _: usize) {}
    fn begin_submit(&mut self, _: &'static str) { self.submit_count += 1; }
    fn begin_pass(&mut self, pass: &DebugPass<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let kind = GeometryPassKind::encoded(pass.label, pass.depth.as_ref().and_then(|depth| depth.array_layer));
        self.in_geometry_pass = kind.is_some();
        if let Some(kind) = kind {
            self.evidence.passes.push(GeometryPassEvidence { pass_index: self.pass_count, submit_index: self.submit_count - 1,
                label: pass.label.into(), kind, draws: Vec::new() });
        }
        self.pass_count += 1;
        None
    }
    fn event(&mut self, event: DebugEvent) {
        let event_id = self.event_count;
        self.event_count += 1;
        if !self.in_geometry_pass || !is_geometry_stage(event.stage) { return; }
        let DebugEventKind::DrawIndexed { indices, base_vertex, instances } = event.kind else { return; };
        let (Some(mesh), Some(pipeline)) = (event.mesh, event.pipeline) else { return; };
        if pipeline.topology != wgpu::PrimitiveTopology::TriangleList { return; }
        self.evidence.passes.last_mut().unwrap().draws.push(GeometryDrawEvidence { event_id, stage: event.stage.into(), pipeline: pipeline.label.into(),
            cull_mode: pipeline.cull_mode.map(|mode| format!("{mode:?}")), indices, base_vertex, instances, index_offset_bytes: mesh.index_offset_bytes,
            entity_bits: mesh.entity.to_bits(), source: mesh.geometry_source, lod: mesh.lod_source.map(LodDrawEvidence::from) });
    }
    fn end_pass(&mut self, _: &GpuDevice, _: &mut wgpu::CommandEncoder, _: &DebugPass<'_>) { self.in_geometry_pass = false; }
    fn end_submit(&mut self, _: &mut wgpu::CommandEncoder) {}
}
