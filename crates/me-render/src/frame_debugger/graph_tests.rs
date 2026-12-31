use super::*;
use crate::pbr_pipeline::frame_debug_3d::{DebugPipeline, begin_graph_submit, begin_pass, close_pass, encode_draw, record_clear};
use me_gpu::{GpuDeviceConfig, GraphResourceId, PassAccess::{self, Read, Write}, RenderGraph, RenderNode, RenderPassContext, ResourceDesc, TransientTexturePool, graph::GraphNodeInfo};
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) fn assert_graph_partition(report: &FrameCaptureReport) {
    let mut covered = vec![false; report.passes.len()];
    for graph in report.render_graph.graphs() {
        assert_eq!(report.submits[graph.submit_index as usize], graph.encoder_label);
        for node in &graph.nodes {
            if node.pass_indices.is_empty() {
                assert!(node.event_span.is_none());
                assert_eq!(node.cpu_encode_us, 0.0);
                continue;
            }
            let GraphNodeStatus::Live { exec_step } = node.status else { panic!("culled node encoded passes") };
            let first = &report.passes[node.pass_indices[0] as usize];
            let last = &report.passes[*node.pass_indices.last().unwrap() as usize];
            assert_eq!(node.event_span, Some((first.event_range.0, last.event_range.1)));
            let mut next_event = first.event_range.0;
            let mut cpu = 0.0;
            let mut gpu = Some(0.0);
            for &index in &node.pass_indices {
                let pass = &report.passes[index as usize];
                assert!(!std::mem::replace(&mut covered[index as usize], true));
                assert_eq!(pass.graph_key(), Some((pass.submit_index, node.node_id, exec_step)));
                assert_eq!(pass.graph_node.as_deref(), Some(node.name.as_str()));
                assert_eq!(pass.event_range.0, next_event);
                assert!(next_event < pass.event_range.1);
                assert_eq!(report.graph_node_for_pass(index), Some((graph, node)));
                for event in next_event..pass.event_range.1 {
                    assert_eq!(report.graph_node_for_event(event), Some((graph, node)));
                }
                next_event = pass.event_range.1;
                cpu += pass.cpu_encode_us;
                gpu = gpu.zip(pass.gpu_time_ms).map(|(sum, ms)| sum + ms);
            }
            assert_eq!((node.cpu_encode_us, node.gpu_time_ms), (cpu, gpu));
        }
    }
    for &index in &report.unmapped_pass_indices {
        let pass = &report.passes[index as usize];
        assert!(!std::mem::replace(&mut covered[index as usize], true));
        assert_eq!((pass.graph_node.as_ref(), pass.graph_submit_index, pass.graph_node_id, pass.graph_exec_step), (None, None, None, None));
        assert!(report.graph_node_for_pass(index).is_none());
        for event in pass.event_range.0..pass.event_range.1 {
            assert!(report.graph_node_for_event(event).is_none());
        }
    }
    assert!(covered.into_iter().all(|covered| covered));
}

#[test]
fn frame_debug_graph_v1_ron_defaults_to_not_captured() {
    let report: FrameCaptureReport = ron::from_str(r#"(
        schema_version: 1, target_viewport: GameView, target_size: (2, 2), target_format: "Rgba8Unorm",
        adapter_name: "fixture", backend: "Vulkan", bindless_slots_per_page: 1,
        gpu_timing_mode: Unsupported(reason: DisabledByFlag), total_gpu_time_ms: None, total_cpu_encode_us: 0.0,
        culled_graph_passes: 1, timestamp_pool_exhausted: false, submits: ["legacy"],
        passes: [(pass_index: 0, submit_index: 0, graph_node: Some("legacy_node"), pass_label: "legacy_pass",
            color_target: None, depth_target: None, event_range: (0, 1), gpu_time_ms: None, cpu_encode_us: 0.0, reads: [], writes: [])],
        events: [],
    )"#).unwrap();
    assert_eq!(report.schema_version, 1);
    assert_eq!(report.culled_graph_passes, 1);
    assert_eq!(report.render_graph, RenderGraphCaptureState::NotCaptured);
    assert_eq!(report.passes[0].graph_node.as_deref(), Some("legacy_node"));
    assert!(report.passes[0].graph_key().is_none());
    assert!(report.graph_node_for_pass(0).is_none());
}

const SIZE: [u32; 2] = [8, 8];
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

struct SyntheticNode {
    name: &'static str,
    target: GraphResourceId,
    pass_labels: &'static [&'static str],
    draw: bool,
    inspection_probe: Option<Arc<AtomicUsize>>,
}

struct SyntheticRun<'a, 'b> {
    pipeline: &'a DebugPipeline,
    trace: Option<&'b mut dyn FrameDebug3d>,
}

impl RenderNode<SyntheticRun<'_, '_>> for SyntheticNode {
    fn name(&self) -> &str {
        if let Some(probe) = &self.inspection_probe { probe.fetch_add(1, Ordering::Relaxed); }
        self.name
    }

    fn execute(&self, ctx: &mut RenderPassContext<'_, SyntheticRun<'_, '_>>) {
        let view = ctx.view(self.target).unwrap();
        let pipeline = self.draw.then_some(ctx.data.pipeline);
        for &label in self.pass_labels {
            encode_synthetic_pass(ctx.gpu, ctx.encoder, &mut ctx.data.trace, label, view, Some(ctx.node), pipeline);
            if ctx.data.trace.as_ref().is_some_and(|trace| trace.stopped()) {
                ctx.stop();
                break;
            }
        }
    }
}

fn encode_synthetic_pass(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, trace: &mut Option<&mut dyn FrameDebug3d>,
    label: &'static str, view: &wgpu::TextureView, node: Option<GraphNodeInfo<'_>>, pipeline: Option<&DebugPipeline>,
) {
    let desc = wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view, depth_slice: None, resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    };
    let info = DebugPass::from_descriptor(&desc, node, "sg05 target", "", None);
    let mut pass = begin_pass(encoder, trace, desc, Some(&info));
    if let Some(pipeline) = pipeline {
        pass.set_pipeline(&pipeline.raw);
        encode_draw(trace, &mut pass, DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) }, "sg05", label, Some(pipeline), &[], None);
    } else {
        record_clear(trace, label, 0.0);
    }
    close_pass(pass, Some(&info));
    if let Some(trace) = trace { trace.end_pass(gpu, encoder, &info); }
}

fn synthetic_pipeline(gpu: &GpuDevice) -> DebugPipeline {
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sg05 shader"), source: wgpu::ShaderSource::Wgsl(r#"
            @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                return vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
            }
            @fragment fn fs() -> @location(0) vec4f { return vec4f(0.0, 1.0, 0.0, 1.0); }
        "#.into()),
    });
    DebugPipeline::new(gpu, "sg05 fullscreen draw", wgpu::RenderPipelineDescriptor {
        label: None, layout: None,
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(FORMAT.into())] }),
        primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
    })
}

fn encode_sg05(gpu: &GpuDevice, view: &wgpu::TextureView, pipeline: &DebugPipeline, trace: Option<&mut dyn FrameDebug3d>, probe: &Arc<AtomicUsize>) {
    let mut run = SyntheticRun { pipeline, trace };
    let mut graph = RenderGraph::with_context();
    let desc = ResourceDesc { width: SIZE[0], height: SIZE[1], format: FORMAT, sample_count: 1,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING };
    let acc = graph.create_transient(desc);
    let ready = graph.create_transient(desc);
    let pyramid = graph.create_transient(desc);
    let dead = graph.create_transient(desc);
    let output = graph.import_external(desc);
    graph.mark_output(output);
    let mut add = |name, target, pass_labels, draw, accesses: &[PassAccess]| {
        let inspection_probe = (name == "dead").then(|| Arc::clone(probe));
        graph.add_pass(Box::new(SyntheticNode { name, target, pass_labels, draw, inspection_probe }), accesses);
    };
    add("writer", acc, &["W0"], false, &[Write(acc)]);
    add("writer", acc, &["W1"], false, &[Write(acc)]);
    add("N_skip", ready, &[], false, &[Read(acc), Write(ready)]);
    add("N_pyramid", pyramid, &["P0", "P1", "P2"], true, &[Read(ready), Write(pyramid)]);
    add("Resolve", output, &["resolve"], false, &[Read(pyramid), Write(output)]);
    add("dead", dead, &[], false, &[Write(dead)]);

    let compiled = graph.compile().unwrap();
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    begin_graph_submit(&mut run.trace, "sg05 graph", &graph, &compiled);
    let mut pool = TransientTexturePool::new();
    let external = std::collections::HashMap::from([(output, view)]);
    graph.execute_with_context(&compiled, gpu, &mut pool, &mut encoder, &external, &mut run);
    if let Some(trace) = &mut run.trace { trace.end_submit(&mut encoder); }
    gpu.queue.submit(Some(encoder.finish()));
    if run.trace.as_ref().is_some_and(|trace| trace.stopped()) { return; }

    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    if let Some(trace) = &mut run.trace { trace.begin_submit("sg05 outside graph"); }
    encode_synthetic_pass(gpu, &mut encoder, &mut run.trace, "outside", view, None, None);
    if let Some(trace) = &mut run.trace { trace.end_submit(&mut encoder); }
    gpu.queue.submit(Some(encoder.finish()));
}

#[test]
fn frame_debug_graph_sg05_maps_real_passes_and_preserves_snapshot_on_truncation() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let view = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sg05 target"), size: wgpu::Extent3d { width: SIZE[0], height: SIZE[1], depth_or_array_layers: 1 },
        format: FORMAT, dimension: wgpu::TextureDimension::D2, mip_level_count: 1, sample_count: 1, view_formats: &[],
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
    }).create_view(&Default::default());
    let pipeline = synthetic_pipeline(&gpu);
    let probe = Arc::new(AtomicUsize::new(0));
    encode_sg05(&gpu, &view, &pipeline, None, &probe);
    assert_eq!(probe.load(Ordering::Relaxed), 0);

    let mut collector = None;
    let mut timing = PassTiming::begin(&gpu, &mut collector).unwrap();
    let mut report = FrameCaptureReport {
        schema_version: 2, target_viewport: FrameDebugTarget::GameView, target_size: SIZE, target_format: format!("{FORMAT:?}"),
        adapter_name: gpu.caps.adapter_name.clone(), backend: format!("{:?}", gpu.caps.backend), bindless_slots_per_page: 1,
        gpu_timing_mode: timing.mode(), total_gpu_time_ms: None, total_cpu_encode_us: 0.0,
        culled_graph_passes: 0, timestamp_pool_exhausted: false, submits: Vec::new(), passes: Vec::new(), events: Vec::new(),
        particle_2d_order: Vec::new(), lod_view: None, geometry_camera: None, occlusion_stats: None, render_graph: RenderGraphCaptureState::default(), unmapped_pass_indices: Vec::new(),
    };
    let mut graphs = Vec::new();
    let mut trace = FrameTrace::new(CaptureRun::Capture { report: &mut report, timing: &mut timing, graphs: &mut graphs, pixel_history: None }, DrawTruncateCursor::default(), Mat4::IDENTITY);
    encode_sg05(&gpu, &view, &pipeline, Some(&mut trace), &probe);
    assert_eq!(probe.load(Ordering::Relaxed), 1);
    let durations = timing.finish(&gpu).unwrap();
    for pass in &mut report.passes { pass.gpu_time_ms = durations.gpu_time_ms(pass.pass_index); }
    let hardware = matches!(report.gpu_timing_mode, GpuTimingMode::Hardware { .. });
    report.finish_graph_capture(graphs, NoGraphReason::NoGraphSubmitted, hardware);

    let graph = report.graph_for_submit(0).unwrap();
    assert_eq!((graph.live_node_count, graph.culled_node_count, report.culled_graph_passes), (5, 1, 1));
    assert!(graph.edges.iter().any(|edge| (edge.from_node, edge.to_node, edge.resource_id, edge.kind) == (0, 1, 0, GraphEdgeKind::WriteAfterWrite)));
    assert_eq!(graph.nodes[0].status, GraphNodeStatus::Live { exec_step: 0 });
    assert_eq!(graph.nodes[1].status, GraphNodeStatus::Live { exec_step: 1 });
    assert_eq!(graph.nodes[0].name, graph.nodes[1].name);
    let skip = graph.node(2).unwrap();
    assert!(skip.pass_indices.is_empty());
    assert_eq!((skip.event_span, skip.gpu_time_ms, skip.replay_state_at(2)), (None, hardware.then_some(0.0), GraphNodeReplayState::LiveZeroPasses));
    assert_eq!(graph.node(5).unwrap().replay_state_at(2), GraphNodeReplayState::CulledAtCompile(GraphCullReason::OutputsUnconsumed));
    assert!(graph.node(5).unwrap().gpu_time_ms.is_none());
    let pyramid = graph.node(3).unwrap();
    assert_eq!(pyramid.pass_indices, [2, 3, 4]);
    assert_eq!(pyramid.event_span, Some((2, 5)));
    assert!(report.events[2..5].iter().all(|event| matches!(event.kind, FrameEventKind::Draw { .. })));
    assert_eq!(report.unmapped_pass_indices, [6]);
    assert_graph_partition(&report);
    assert_eq!(report, ron::from_str(&ron::to_string(&report).unwrap()).unwrap());

    let frozen = report.render_graph.clone();
    let mut preview = FrameDebugPreview::new(&gpu, SIZE);
    for step in [0, 2] {
        let mut replay = FrameTrace::new(CaptureRun::Replay { step, options: Default::default(), preview: &mut preview }, DrawTruncateCursor::through(step), Mat4::IDENTITY);
        encode_sg05(&gpu, &view, &pipeline, Some(&mut replay), &probe);
        assert_eq!(replay.cursor.next_event(), step + 1);
        assert_eq!(preview.attachment(), Some(InspectAttachmentKind::Color0));
        assert_eq!(probe.load(Ordering::Relaxed), 1);
        assert_eq!(report.render_graph, frozen);
    }
    assert_eq!(graph.node(0).unwrap().replay_state_at(2), GraphNodeReplayState::CompletedBeforeStep);
    assert_eq!(graph.node(1).unwrap().replay_state_at(2), GraphNodeReplayState::CompletedBeforeStep);
    assert_eq!(pyramid.replay_state_at(2), GraphNodeReplayState::ActiveAtStep);
    assert_eq!(graph.node(4).unwrap().replay_state_at(2), GraphNodeReplayState::PendingAfterStep);
}
