use super::{
    AttachmentLoad, AttachmentMeta, CompiledGraphReport, DebugAttachment, DebugPass,
    EventSourceSummary, FrameCaptureReport, FrameDebugEvent, FrameDebugPreview,
    FrameDebugPreviewOptions, FrameEventKind, InspectAttachmentKind, LodDrawEvidence,
    OutputTracker, PassGroupRecord, PassTiming, PipelineStateSummary, PixelBatch,
    PixelHistoryCapture, StencilAttachmentMeta, WorldSpriteMaskEvent,
};
use crate::lod_draw_evidence::GeometryCameraEvidence;
use crate::pbr_pipeline::frame_debug_3d::{DebugEvent, DebugEventKind, FrameDebug3d, FrameDebugFeatures};
use crate::{CameraStackDebugScope2D, ExtractedScene, LodViewPlan};
use me_base::{Mat4, Vec4};
use me_gpu::{DrawTruncateCursor, GpuDevice, OrderedDrawInfo, wgpu};
use std::{sync::Arc, time::Instant};

pub(super) enum CaptureRun<'a, 'gpu> {
    Capture { report: &'a mut FrameCaptureReport, timing: &'a mut PassTiming<'gpu>, graphs: &'a mut Vec<CompiledGraphReport>, pixel_history: Option<&'a mut PixelHistoryCapture> },
    Replay { step: u32, options: FrameDebugPreviewOptions, preview: &'a mut FrameDebugPreview },
    History { batch: &'a mut PixelBatch },
}

pub(super) struct FrameTrace<'a, 'gpu> {
    pub(super) run: CaptureRun<'a, 'gpu>,
    pub(super) cursor: DrawTruncateCursor,
    pass_started: Option<Instant>,
    projection: Mat4,
    stack_scope: Option<CameraStackDebugScope2D>,
    pub(super) lod_plan: Option<Arc<LodViewPlan>>,
    pub(super) shared_color: Option<&'a wgpu::Texture>,
    pub(super) include_history: bool,
    history_targets: OutputTracker,
    history_submit: u32,
    history_pass: u32,
}

impl<'a, 'gpu> FrameTrace<'a, 'gpu> {
    pub(super) fn new(run: CaptureRun<'a, 'gpu>, cursor: DrawTruncateCursor, projection: Mat4) -> Self {
        Self { run, cursor, pass_started: None, projection, stack_scope: None, lod_plan: None,
            shared_color: None, include_history: true, history_targets: OutputTracker::default(), history_submit: u32::MAX, history_pass: 0 }
    }

    pub(super) fn record(&mut self, kind: FrameEventKind, stage: &str, pipeline_label: &str, source: impl FnOnce() -> EventSourceSummary,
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
