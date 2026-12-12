use crate::tool_state::frame_debugger_actions::{Attachment, AttachmentInfo, Channel, Event, FrozenCapture, Pass, PreviewOptions, Report, Timing};
use me_ecs::Entity;
use me_gpu::{GpuDevice, wgpu};
use me_render::frame_debugger::{self as shared, AttachmentLoad, AttachmentMeta, DepthMapping, EventSourceSummary, FrameCaptureInput,
    FrameCaptureReport, FrameDebugChannel, FrameDebugEvent, FrozenFrameSession, GpuTimingMode, InspectAttachmentKind, PixelHistoryQuery, PixelHistoryReadback, PixelHistoryTarget, TimestampUnavailable};
use me_render::{EditorOverlayRenderer, LodViewPlan, SceneRenderer, World2dSortStep, World2dStepKind};
use std::collections::HashMap;
use crate::lod_viewport::LodHudContext;

struct EditorCapture {
    session: FrozenFrameSession,
    report: Report,
    lod_hud: Option<LodHudContext>,
    owning_groups: HashMap<Entity, Entity>,
}

fn source_owner(path: &[World2dSortStep]) -> Option<(Entity, Entity)> {
    let owner = path.iter().rev().find(|step| step.kind == World2dStepKind::Group)?;
    Some((Entity::try_from_bits(path.last()?.entity_bits)?, Entity::try_from_bits(owner.entity_bits)?))
}

pub(super) fn capture(input: FrameCaptureInput<'_>) -> Result<Box<dyn FrozenCapture>, String> {
    let renderer = &mut *input.renderer;
    let session = FrozenFrameSession::capture(FrameCaptureInput { renderer, ..input })?;
    Ok(from_session(session, renderer))
}

pub(crate) fn from_session(session: FrozenFrameSession, renderer: &SceneRenderer) -> Box<dyn FrozenCapture> {
    from_view_session(session, renderer, None)
}

pub(super) fn from_view_session(session: FrozenFrameSession, renderer: &SceneRenderer, lod_hud: Option<LodHudContext>) -> Box<dyn FrozenCapture> {
    let report = editor_report(session.report(), renderer);
    let lod_hud = lod_hud.filter(|hud| session.lod_plan().is_some_and(|plan| plan.selection(hud.group).is_some()));
    let owning_groups = session.report().events.iter().flat_map(|event| &event.quad_sources)
        .filter_map(|span| source_owner(&span.world_sort_path)).collect();
    Box::new(EditorCapture { session, report, lod_hud, owning_groups })
}

impl FrozenCapture for EditorCapture {
    fn owning_group(&self, entity: Entity) -> Option<Entity> { self.owning_groups.get(&entity).copied() }
    fn report(&self) -> &Report { &self.report }
    fn shared_report(&self) -> Option<&FrameCaptureReport> { Some(self.session.report()) }
    fn lod_plan(&self) -> Option<&LodViewPlan> { self.session.lod_plan() }
    fn lod_hud(&self) -> Option<LodHudContext> { self.lod_hud }
    fn retains_sprite_bindings(&self) -> bool { self.session.retains_sprite_bindings() }
    fn resources_valid(&self, renderer: &SceneRenderer) -> bool { self.session.resources_valid(renderer) }
    fn capture_id(&self) -> Option<u64> { Some(self.session.capture_id()) }
    fn pixel_history_target(&self, step: usize) -> Option<PixelHistoryTarget> { self.session.pixel_history_target(step) }
    fn read_pixel_history(&self, gpu: &GpuDevice, renderer: &mut SceneRenderer, overlay: &EditorOverlayRenderer, query: PixelHistoryQuery) -> Result<PixelHistoryReadback, String> {
        self.session.read_pixel_history(gpu, renderer, Some(overlay), query)
    }

    fn replay(&mut self, gpu: &GpuDevice, renderer: &mut SceneRenderer, overlay: &mut EditorOverlayRenderer,
        step: usize, options: PreviewOptions) -> Result<wgpu::TextureView, String> {
        let PreviewOptions { attachment, channel, exposure, depth_linear, depth_range: [min, max], .. } = options;
        self.session.replay(gpu, renderer, Some(overlay), step, shared::PreviewOptions {
            attachment: match attachment {
                Attachment::Color => InspectAttachmentKind::Color0, Attachment::Depth => InspectAttachmentKind::Depth, Attachment::Stencil => InspectAttachmentKind::Stencil,
                Attachment::Basis0 => InspectAttachmentKind::Color1, Attachment::Basis1 => InspectAttachmentKind::Color2, Attachment::Basis2 => InspectAttachmentKind::Color3,
            },
            channel: match channel {
                Channel::Rgba => FrameDebugChannel::Rgba, Channel::Rgb => FrameDebugChannel::Rgb,
                Channel::R => FrameDebugChannel::R, Channel::G => FrameDebugChannel::G, Channel::B => FrameDebugChannel::B, Channel::A => FrameDebugChannel::A,
            },
            exposure_ev: exposure,
            depth: if depth_linear { DepthMapping::Linear } else { DepthMapping::AutoContrast { min, max } },
        })
    }
}

fn editor_report(report: &FrameCaptureReport, renderer: &SceneRenderer) -> Report {
    let timing = match report.gpu_timing_mode {
        GpuTimingMode::Hardware { timestamp_period_ns } => Timing::Hardware { period_ns: timestamp_period_ns, total_ms: report.total_gpu_time_ms },
        GpuTimingMode::Unsupported { reason: TimestampUnavailable::DisabledByFlag } => Timing::Disabled,
        GpuTimingMode::Unsupported { reason: TimestampUnavailable::AdapterFeatureMissing } => Timing::Unsupported,
    };
    let passes = report.passes.iter().map(|pass| Pass {
        submit: pass.submit_index as usize, label: pass.pass_label.clone(), graph: pass.graph_node.clone(),
        range: pass.event_range.0 as usize..pass.event_range.1 as usize, gpu_ms: pass.gpu_time_ms,
        attachments: std::array::from_fn(|i| match Attachment::ALL[i] {
            Attachment::Color => attachment_info(pass.color_target.as_ref()),
            Attachment::Depth => attachment_info(pass.depth_target.as_ref()),
            Attachment::Stencil => pass.stencil_target.as_ref().filter(|meta| meta.inspectable && meta.name == me_gpu::CanvasMaskStencil::NAME)
                .map(|meta| AttachmentInfo { name: meta.name.clone(), size: meta.size, format: meta.format.clone(), color_note: "Mask depth 0–8" }),
            kind => attachment_info(pass.directional_targets.as_ref().map(|targets| &targets[kind as usize - Attachment::Basis0 as usize])),
        }),
        reads: pass.reads.clone(), writes: pass.writes.clone(),
    }).collect();
    let events = report.events.iter().map(|event| editor_event(event, report, renderer)).collect();
    Report { target_size: report.target_size, adapter: report.adapter_name.clone(), backend: report.backend.clone(), timing,
        cpu_us: report.total_cpu_encode_us, culled: report.culled_graph_passes, slots_per_page: report.bindless_slots_per_page,
        submits: report.submits.clone(), passes, events }
}

fn attachment_info(target: Option<&AttachmentMeta>) -> Option<AttachmentInfo> {
    let meta = target.filter(|meta| meta.inspectable)?;
    let color_note = if meta.format.starts_with("Depth") { "Depth" }
        else if meta.format.ends_with("Srgb") || matches!(meta.format.as_str(), "Rgba8Unorm" | "Bgra8Unorm") { "sRGB" }
        else { "Linear → sRGB" };
    let name = meta.array_layer.map_or_else(|| meta.name.clone(), |layer| format!("{} [{layer}]", meta.name));
    Some(AttachmentInfo { name, size: meta.size, format: meta.format.clone(), color_note })
}

fn editor_event(event: &FrameDebugEvent, report: &FrameCaptureReport, renderer: &SceneRenderer) -> Event {
    let pass = &report.passes[event.pass_index as usize];
    let (source_name, entity, source) = match &event.source {
        EventSourceSummary::MeshDraw { obj_idx, mesh_id, entity_bits, vertex_count, triangle_count, double_sided, transparent,
            vertex_offset_bytes, index_offset_bytes, texture_layers } => {
            let name = renderer.mesh_metadata(*mesh_id).map_or_else(|| format!("Mesh #{mesh_id}"), |mesh| mesh.name.clone());
            (name.clone(), Entity::try_from_bits(*entity_bits), vec![
                format!("{name} · Mesh #{mesh_id} · Object #{obj_idx}"),
                format!("{vertex_count} vertices · {triangle_count} triangles"),
                format!("Double sided: {double_sided} · Transparent: {transparent}"),
                format!("Vertex offset: {vertex_offset_bytes} B · Index offset: {index_offset_bytes} B"),
                format!("Material layers (Albedo / Normal / ORM / Emissive): {texture_layers:?}"),
            ])
        }
        EventSourceSummary::QuadBatch { space, texture_page, normal_texture_page, instance_count, solid_quads, sprite_quads, glyph_quads, missing_quads } => {
            let name = format!("{space} batch · {instance_count} instances");
            let binding = if report.bindless_slots_per_page > 1 { "Bindless page" } else { "Single-slot batch" };
            let entity = event.quad_sources.first().filter(|first| first.entity_bits != 0
                && event.quad_sources.iter().all(|span| span.entity_bits == first.entity_bits))
                .and_then(|span| Entity::try_from_bits(span.entity_bits));
            let mut details = vec![name.clone(), format!("{binding} {texture_page} · {} slots/page", report.bindless_slots_per_page),
                format!("Solid {solid_quads} · Sprite {sprite_quads} · Glyph {glyph_quads} · Missing {missing_quads}")];
            if let Some(page) = normal_texture_page { details.push(format!("Normal texture page {page}")); }
            (name, entity, details)
        }
        EventSourceSummary::FullscreenOrClear { label } => {
            let name = match (pass.color_target.as_ref(), pass.depth_target.as_ref(), event.kind) {
                (Some(color), _, shared::FrameEventKind::ClearPass) => match color.load {
                    AttachmentLoad::ClearColor([r, g, b, a]) => format!("{label} · [{r:.3}, {g:.3}, {b:.3}, {a:.3}]"),
                    _ => label.clone(),
                },
                (None, Some(depth), shared::FrameEventKind::ClearPass) => match depth.load {
                    AttachmentLoad::ClearDepth(value) => format!("{label} · Depth {value:.3}"),
                    _ => label.clone(),
                },
                _ => label.clone(),
            };
            (label.clone(), None, vec![name])
        }
    };
    let state = &event.state;
    let short_name = source.first().cloned().unwrap_or_else(|| source_name.clone());
    let kind: String = match event.kind {
        shared::FrameEventKind::ClearPass => "ClearPass".into(),
        shared::FrameEventKind::Draw { vertices: (v0, v1), instances: (i0, i1) } => format!("Draw (v:{v0}..{v1}, i:{i0}..{i1})"),
        shared::FrameEventKind::DrawIndexed { indices: (i0, i1), base_vertex, instances: (s0, s1) } =>
            format!("DrawIndexed (i:{i0}..{i1}, base:{base_vertex}, inst:{s0}..{s1})"),
    };
    let stencil_event = match event.stage_tag.as_str() {
        "canvas_mask_push" => Some("MaskPush"),
        "canvas_masked_draw" => Some("MaskedDraw"),
        "canvas_mask_pop" => Some("MaskPop"),
        _ => None,
    };
    let short_name = stencil_event.map_or(short_name, |label| format!("{label} · {source_name}"));
    let kind = if let Some(label) = stencil_event { format!("{label} · {kind}") } else { kind };
    Event { pass: event.pass_index as usize, kind, short_name, stage: event.stage_tag.clone(), pipeline: event.pipeline_label.clone(),
        cpu_us: event.cpu_encode_us, entity, source_name, source, bindings: state.bindings.clone(),
        pipeline_state: vec![format!("Blend: {}", if state.blend_mode.is_empty() { "—" } else { &state.blend_mode }),
            format!("Depth compare: {} · Write: {}", state.depth_compare.as_deref().unwrap_or("—"), state.depth_write),
            format!("Cull: {} · Topology: {}", state.cull_mode.as_deref().unwrap_or("None"), state.topology.as_deref().unwrap_or("—"))],
    }
}

#[test]
fn sorting_group_capture_keeps_leaf_and_reports_nearest_captured_owner() {
    let mut world = me_ecs::World::new();
    let outer = world.spawn_empty().id();
    let owning = world.spawn_empty().id();
    let leaf = world.spawn_empty().id();
    let step = |entity: Entity, kind| World2dSortStep { key: (0, 0, 0, entity.index_u32()), entity_bits: entity.to_bits(), kind };
    let outer_step = step(outer, World2dStepKind::Group);
    let owner_step = step(owning, World2dStepKind::Group);
    let leaf_step = step(leaf, World2dStepKind::Sprite);
    assert_eq!(source_owner(&[outer_step, owner_step, leaf_step]), Some((leaf, owning)));
    assert_eq!(source_owner(&[owner_step, step(owning, World2dStepKind::Sprite)]), Some((owning, owning)));
    assert_eq!(source_owner(&[leaf_step]), None);
}
