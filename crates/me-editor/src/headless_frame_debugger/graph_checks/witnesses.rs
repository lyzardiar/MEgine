use super::*;
use crate::tool_state::frame_debugger_actions::{FrozenCapture, PreviewOptions, Report};
use me_gpu::{PassAccess::{Read, Write}, RenderNode, RenderPassContext, ResourceDesc};
use me_render::{EditorOverlayRenderer, SceneRenderer};
use me_render::frame_debugger::{GraphCullReason, GraphDependencyEdge, GraphEdgeKind, GraphNodeRecord, GraphNodeStatus, GraphResourceRecord, UnusedResourceReason};

struct Witness {
    frozen: Box<dyn FrozenCapture>,
    report: FrameCaptureReport,
}

impl FrozenCapture for Witness {
    fn report(&self) -> &Report { self.frozen.report() }
    fn shared_report(&self) -> Option<&FrameCaptureReport> { Some(&self.report) }
    fn resources_valid(&self, renderer: &SceneRenderer) -> bool { self.frozen.resources_valid(renderer) }

    fn replay(&mut self, gpu: &GpuDevice, renderer: &mut SceneRenderer, overlay: &mut EditorOverlayRenderer, step: usize,
        options: PreviewOptions) -> std::result::Result<wgpu::TextureView, String> {
        self.frozen.replay(gpu, renderer, overlay, step, options)
    }
}

fn install(editor: &mut Editor, report: FrameCaptureReport) -> Result {
    let session = &mut editor.state.tools.frame_dbg.session;
    let frozen = session.take().ok_or("RGI witness requires a real frozen preview")?;
    *session = Some(Box::new(Witness { frozen, report }));
    Ok(())
}

struct NoPass(&'static str);

impl RenderNode for NoPass {
    fn name(&self) -> &str { self.0 }
    fn execute(&self, _: &mut RenderPassContext<'_>) {}
}

// SG-01 dead branch plus SG-05's live zero-Pass writer. Keep the actual PBR event/Pass indices.
fn dead_branch(graph: &mut CompiledGraphReport) -> Result<(u32, u32)> {
    let mut witness = RenderGraph::new();
    let desc = ResourceDesc { width: 16, height: 16, format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT, sample_count: 1 };
    let output = witness.import_external(desc);
    witness.mark_output(output);
    let upstream = witness.create_transient(desc);
    let leaf = witness.create_transient(desc);
    let unused = witness.create_transient(desc);
    for (id, name) in [(upstream, "dead_upstream_texture"), (leaf, "dead_leaf_texture"), (unused, "never_used_texture")] {
        witness.label_resource(id, name);
    }
    witness.add_pass(Box::new(NoPass("N_skip")), &[Write(output)]);
    witness.add_pass(Box::new(NoPass("probe_nowrite")), &[Read(output)]);
    witness.add_pass(Box::new(NoPass("dead_upstream")), &[Write(upstream)]);
    witness.add_pass(Box::new(NoPass("dead_leaf")), &[Read(upstream), Write(leaf)]);
    let compiled = witness.compile()?;
    let report = witness.inspect(&compiled);
    require(report.live_node_count == 1 && report.culled_node_count == 3 && report.physical_slot_count == 0,
        "RGI-02 SG witness must compile one zero-Pass node and three unallocated culled nodes")?;
    let base_node = graph.declared_node_count;
    let base_resource = graph.declared_resource_count;
    let viewport = graph.resources.iter_mut().find(|r| r.label == "viewport_color").ok_or("SG witness requires viewport_color")?;
    let prior = *viewport.live_writers.last().ok_or("SG witness requires a viewport writer")?;
    let output_id = viewport.resource_id;
    let resource_id = |id: u32| if id == 0 { output_id } else { base_resource + id - 1 };
    viewport.live_writers.push(base_node);
    viewport.declared_writers.push(base_node);
    viewport.declared_readers.push(base_node + 1);
    viewport.live_lifetime = viewport.live_lifetime.map(|(start, _)| (start, graph.live_node_count));
    graph.edges.push(GraphDependencyEdge { from_node: prior, to_node: base_node, resource_id: output_id, kind: GraphEdgeKind::WriteAfterWrite });
    for node in report.nodes.into_iter().map(GraphNodeRecord::from) {
        graph.nodes.push(GraphNodeRecord {
            node_id: node.node_id + base_node,
            status: match node.status {
                GraphNodeStatus::Live { exec_step } => GraphNodeStatus::Live { exec_step: graph.live_node_count + exec_step },
                culled => culled,
            },
            reads: node.reads.into_iter().map(resource_id).collect(), writes: node.writes.into_iter().map(resource_id).collect(), ..node
        });
    }
    for resource in report.resources.into_iter().skip(1).map(GraphResourceRecord::from) {
        graph.resources.push(GraphResourceRecord { resource_id: resource_id(resource.resource_id),
            declared_writers: resource.declared_writers.into_iter().map(|id| id + base_node).collect(),
            declared_readers: resource.declared_readers.into_iter().map(|id| id + base_node).collect(), ..resource });
    }
    graph.declared_node_count += report.declared_node_count;
    graph.live_node_count += report.live_node_count;
    graph.culled_node_count += report.culled_node_count;
    graph.declared_resource_count += report.declared_resource_count - 1;
    Ok((base_node, base_resource))
}

pub(super) fn verify(editor: &mut Editor, errors: &mut Vec<String>) -> Result {
    let mut report = shared(editor)?.clone();
    let RenderGraphCaptureState::Captured { graphs } = &mut report.render_graph else { return Err("SG witness requires a real capture".into()); };
    let (zero, dead_resource) = dead_branch(&mut graphs[0])?;
    let snapshot = report.render_graph.clone();
    install(editor, report)?;
    let inspections = RenderGraph::<()>::inspection_count();
    run::record(errors, "RGI-02 filters, search and unused resources", filters(editor, zero, dead_resource));
    let steps = non_jumping(editor, zero).and_then(|()| immutable(editor, &snapshot, inspections));
    run::record(errors, "RGI-04 culled and zero-Pass preview invariance", steps);
    Ok(())
}

fn filters(editor: &mut Editor, zero: u32, dead_resource: u32) -> Result {
    let (_, reuse) = expected_pool(editor);
    for (chip, filter, shown) in [
        ("Chip_FdRgLive", RgFilter::Live, 0),
        ("Chip_FdRgCulled", RgFilter::Culled, zero + 1),
        ("Chip_FdRgAliased", RgFilter::Aliased, 2),
        ("Chip_FdRgExternal", RgFilter::External, 1),
    ] {
        editor.click(chip)?;
        let tree = editor.tree();
        require(fd(editor).graph.filter == filter && has(&tree, &format!("FdRgNodeRow_{shown}")),
            format!("RGI-02 {chip} did not reveal its expected row N{shown}"))?;
        let slots: Vec<_> = tree.iter().filter_map(|(_, n)| n.name.strip_prefix("FdRgSlotRow_")?.parse::<u32>().ok()).collect();
        match filter {
            RgFilter::Live => require(!has(&tree, &format!("FdRgNodeRow_{}", zero + 1)), "RGI-02 Live included a culled node")?,
            RgFilter::Aliased => require(slots == [reuse] && !has(&tree, "FdRgNodeRow_0"),
                format!("RGI-02 Aliased expected only Slot #{reuse} and no unrelated node, got slots {slots:?}"))?,
            RgFilter::External => require(slots.is_empty(), "RGI-02 External included transient pool slots")?,
            _ => {}
        }
    }
    editor.click("Chip_FdRgCulled")?;
    let tree = editor.tree();
    let nodes: Vec<_> = tree.iter().filter_map(|(_, n)| n.name.strip_prefix("FdRgNodeRow_")?.parse::<u32>().ok()).collect();
    require(nodes == [zero + 1, zero + 2, zero + 3], format!("RGI-02 Culled returned unexpected nodes {nodes:?}"))?;
    for (offset, reason) in [(1, GraphCullReason::NoDeclaredWrites), (2, GraphCullReason::DownstreamCulled), (3, GraphCullReason::OutputsUnconsumed)] {
        require(label(&tree, &format!("FdRgNodeRow_{}::Label", zero + offset)).contains(&format!("{reason:?}")), "RGI-02 exact cull reason missing")?;
    }
    for (offset, reason) in [(0, UnusedResourceReason::OnlyCulledNodes), (1, UnusedResourceReason::OnlyCulledNodes), (2, UnusedResourceReason::NeverReferenced)] {
        let id = dead_resource + offset;
        let resource = &graph(editor)?.resources[id as usize];
        require(resource.unused_reason == Some(reason) && resource.physical_slot.is_none()
            && label(&tree, &format!("FdRgResourceRow_{id}::Label")).contains(&format!("{reason:?}")),
            format!("RGI-02 unused resource R{id} did not expose {reason:?} without a slot"))?;
    }
    editor.click("Chip_FdRgAll")?;
    search(editor, "bloom")?;
    let bloom = graph(editor)?.nodes[4].pass_indices.clone();
    require(bloom.len() == 9 && has(&editor.tree(), "FdRgNodeRow_4"), "RGI-02 Bloom node or its nine-Pass witness is missing")?;
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..10 {
        let tree = editor.tree();
        seen.extend(bloom.iter().copied().filter(|id| has(&tree, &format!("FdRgSubPass_{id}"))));
        if seen.len() == bloom.len() { break; }
        wheel(editor, &tree, "FdRgNodeScroll")?;
    }
    require(seen.into_iter().eq(bloom), "RGI-02 Bloom search did not expose all nine actual Pass rows")?;
    search_clear(editor)?;
    for (term, id) in [("Rgba16Float", 4), ("DownstreamCulled", zero + 2)] {
        search(editor, term)?;
        require(has(&editor.tree(), &format!("FdRgNodeRow_{id}")), format!("RGI-02 search for {term} did not find N{id}"))?;
        search_clear(editor)?;
    }
    require(has(&editor.tree(), "FdRgNodeRow_0"), "RGI-02 clearing the graph search did not restore the full node list")
}

fn non_jumping(editor: &mut Editor, zero: u32) -> Result {
    editor.click("Chip_FdRgAll")?;
    search(editor, "DownstreamCulled")?;
    non_jumping_row(editor, zero + 2, GraphNodeReplayState::CulledAtCompile(GraphCullReason::DownstreamCulled))?;
    search(editor, "N_skip")?;
    non_jumping_row(editor, zero, GraphNodeReplayState::LiveZeroPasses)?;
    require(detail(&editor.tree()).contains("WAW") && detail(&editor.tree()).contains("no GPU RenderPass"),
        "RGI-04 zero Pass detail lacks WAW edge or the no-Pass explanation")?;
    search_clear(editor)
}

fn non_jumping_row(editor: &mut Editor, node: u32, replay_state: GraphNodeReplayState) -> Result {
    editor.frozen()?;
    let selected = fd(editor).selected;
    let attachment = fd(editor).options.attachment;
    let before = fd(editor).preview.clone().ok_or("RGI-04 missing frozen preview")?;
    let pixels = read_preview(&editor.gpu, &before)?;
    double_click(editor, &format!("FdRgNodeRow_{node}"))?;
    editor.frozen()?;
    let fd = fd(editor);
    let after = fd.preview.as_ref().ok_or("RGI-04 preview disappeared after selecting no-output row")?;
    require(fd.graph.selection == Some(RgSelection::Node(0, node)) && fd.selected == selected && fd.options.attachment == attachment
        && *after == before && pixel_delta(&pixels, &read_preview(&editor.gpu, after)?)?.1 == 0
        && graph(editor)?.nodes[node as usize].replay_state_at(selected as u32) == replay_state,
        format!("RGI-04 N{node} changed the step, attachment or actual preview instead of selecting only its details"))
}

fn wheel(editor: &mut Editor, tree: &UiTree, id: &str) -> Result {
    let rect = crate::workspace::find_rect(tree, id).ok_or_else(|| format!("missing {id}"))?;
    editor.controls.handle_cursor_moved(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5, Some(tree), &mut editor.state, &mut editor.app);
    editor.controls.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, -1.0), Some(tree), &mut editor.state, &mut editor.app);
    Ok(())
}

pub(super) fn legacy_recapture(editor: &mut Editor) -> Result {
    let mut no_submit = shared(editor)?.clone();
    no_submit.render_graph = RenderGraphCaptureState::NotApplicable { reason: NoGraphReason::NoGraphSubmitted };
    install(editor, no_submit)?;
    let tree = editor.tree();
    require(has(&tree, "Card_FdRgNoGraphSubmitted") && !has(&tree, "FdRgNodeSection"),
        "RGI-07 missing no-graph-submitted card")?;
    let report: FrameCaptureReport = ron::from_str(r#"(
        schema_version: 1, target_viewport: GameView, target_size: (2, 2), target_format: "Rgba8Unorm",
        adapter_name: "legacy", backend: "Vulkan", bindless_slots_per_page: 1,
        gpu_timing_mode: Unsupported(reason: DisabledByFlag), total_gpu_time_ms: None, total_cpu_encode_us: 0.0,
        culled_graph_passes: 0, timestamp_pool_exhausted: false, submits: ["legacy"], passes: [], events: [],
    )"#)?;
    require(report.schema_version == 1 && report.render_graph == RenderGraphCaptureState::NotCaptured, "RGI-07 v1 RON failed the default graph migration")?;
    install(editor, report)?;
    let tree = editor.tree();
    require(has(&tree, "Card_FdRgNotCaptured") && !has(&tree, "FdRgNodeSection"), "RGI-07 missing v1 unavailable card")?;
    editor.click("Btn_FdRgRecaptureV2")?;
    editor.frozen()?;
    require(shared(editor)?.schema_version == 2 && !graph(editor)?.nodes.is_empty() && !has(&editor.tree(), "Card_FdRgNotCaptured"),
        "RGI-07 v1 recapture did not replace the witness with a real v2 graph")
}
