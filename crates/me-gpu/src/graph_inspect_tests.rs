use super::*;
use crate::graph::{GraphError, PassAccess, RenderNode, RenderPassContext};
use PassAccess::{Read, Write};
use wgpu::{TextureFormat, TextureUsages};

struct TestNode(&'static str);

impl RenderNode for TestNode {
    fn name(&self) -> &str { self.0 }
    fn execute(&self, _: &mut RenderPassContext<'_>) {}
}

fn add(graph: &mut RenderGraph, name: &'static str, accesses: &[PassAccess]) -> GraphNodeId {
    GraphNodeId(graph.add_pass(Box::new(TestNode(name)), accesses) as u32)
}

fn desc() -> ResourceDesc {
    ResourceDesc {
        width: 512, height: 512, format: TextureFormat::Rgba16Float,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING, sample_count: 1,
    }
}

#[test]
fn sg01_culling_and_unused_resources() {
    let mut graph = RenderGraph::new();
    let gbuf = graph.create_transient(desc());
    let output = graph.import_external(desc());
    let upstream = graph.create_transient(desc());
    let leaf = graph.create_transient(desc());
    let unreferenced = graph.create_transient(desc());
    let unwritten_output = graph.import_external(desc());
    graph.label_resource(gbuf, "gbuf");
    graph.mark_output(output);
    graph.mark_output(unwritten_output);
    add(&mut graph, "live_gbuf", &[Write(gbuf)]);
    add(&mut graph, "live_out", &[Read(gbuf), Write(output)]);
    add(&mut graph, "probe_nowrite", &[Read(gbuf)]);
    add(&mut graph, "dead_upstream", &[Write(upstream)]);
    add(&mut graph, "dead_leaf", &[Read(upstream), Write(leaf)]);
    let compiled = graph.compile().unwrap();
    let report = graph.inspect(&compiled);

    assert_eq!((report.declared_node_count, report.live_node_count, report.culled_node_count), (5, 2, 3));
    assert_eq!(report.declared_resource_count, 6);
    assert_eq!(report.nodes.iter().map(|node| node.status).collect::<Vec<_>>(), [
        GraphNodeStatus::Live { exec_step: 0 }, GraphNodeStatus::Live { exec_step: 1 },
        GraphNodeStatus::Culled { reason: GraphCullReason::NoDeclaredWrites },
        GraphNodeStatus::Culled { reason: GraphCullReason::DownstreamCulled },
        GraphNodeStatus::Culled { reason: GraphCullReason::OutputsUnconsumed },
    ]);
    let gbuf_record = &report.resources[gbuf.0 as usize];
    assert_eq!(gbuf_record.physical_slot, Some(0));
    assert_eq!(gbuf_record.declared_readers, [GraphNodeId(1), GraphNodeId(2)]);
    assert_eq!(gbuf_record.live_readers, [GraphNodeId(1)]);
    assert_eq!(gbuf_record.label, "gbuf");
    assert!(gbuf_record.has_explicit_label);
    assert_eq!(report.physical_slot_count, 1);
    for (id, reason) in [
        (upstream, UnusedResourceReason::OnlyCulledNodes), (leaf, UnusedResourceReason::OnlyCulledNodes),
        (unreferenced, UnusedResourceReason::NeverReferenced), (unwritten_output, UnusedResourceReason::UnreadTerminalExternal),
    ] {
        let record = &report.resources[id.0 as usize];
        assert_eq!((record.resource_id, record.live_lifetime, record.physical_slot, record.unused_reason), (id, None, None, Some(reason)));
        assert_eq!(record.label, format!("unnamed_resource_{}", id.0));
        assert!(!record.has_explicit_label);
    }
    assert_eq!(report.edges, [GraphDependencyEdge {
        from_node: GraphNodeId(0), to_node: GraphNodeId(1), resource_id: gbuf, kind: GraphEdgeKind::ReadAfterWrite,
    }]);
}

#[test]
fn sg02_slot_reuse_uses_last_access_including_s4() {
    let mut graph = RenderGraph::new();
    let a = graph.create_transient(desc());
    let b = graph.create_transient(desc());
    let c = graph.create_transient(desc());
    let output = graph.import_external(desc());
    graph.mark_output(output);
    add(&mut graph, "S0", &[Write(a)]);
    add(&mut graph, "S1", &[Read(a), Write(b)]);
    add(&mut graph, "S2", &[Write(c)]);
    add(&mut graph, "S3", &[Read(b), Read(c), Write(output)]);
    add(&mut graph, "S4", &[Read(b), Read(c), Write(output)]);

    let compiled = graph.compile().unwrap();
    let report = graph.inspect(&compiled);
    assert_eq!(compiled.pass_order, [0, 1, 2, 3, 4]);
    assert_eq!(report.nodes[4].reads, [b, c]);
    assert_eq!(report.physical_slot_count, 2);
    for (id, first, last, slot) in [(a, 0, 1, 0), (b, 1, 4, 1), (c, 2, 4, 0)] {
        let record = &report.resources[id.0 as usize];
        assert_eq!(record.live_lifetime, Some((first, last)));
        assert_eq!(record.physical_slot, Some(slot));
        assert_eq!(compiled.resource_to_slot[&id].0, slot as usize);
    }
    let occupants = |slot: usize| report.transient_slots[slot].occupants.iter()
        .map(|span| (span.resource_id, span.first_step, span.last_step)).collect::<Vec<_>>();
    assert!(report.transient_slots[0].reused);
    assert_eq!(occupants(0), [(a, 0, 1), (c, 2, 4)]);
    assert!(!report.transient_slots[1].reused);
    assert_eq!(occupants(1), [(b, 1, 4)]);
    assert_eq!((report.unaliased_transient_bytes, report.aliased_pool_bytes, report.saved_transient_bytes), (6_291_456, 4_194_304, 2_097_152));
}

#[test]
fn sg03_touching_closed_intervals_cannot_alias() {
    let mut graph = RenderGraph::new();
    let input = graph.create_transient(desc());
    let output = graph.create_transient(desc());
    let terminal = graph.import_external(desc());
    graph.mark_output(terminal);
    add(&mut graph, "S0", &[Write(input)]);
    add(&mut graph, "S1", &[Read(input), Write(output)]);
    add(&mut graph, "S2", &[Read(output), Write(terminal)]);

    let report = graph.inspect(&graph.compile().unwrap());
    assert_eq!(report.resources[0].live_lifetime, Some((0, 1)));
    assert_eq!(report.resources[1].live_lifetime, Some((1, 2)));
    assert_ne!(report.resources[0].physical_slot, report.resources[1].physical_slot);
    assert_eq!(report.physical_slot_count, 2);
    assert_eq!(report.saved_transient_bytes, 0);
}

#[test]
fn sg04_incompatible_descriptors_and_external_resources_do_not_alias() {
    let mut graph = RenderGraph::new();
    let descriptors = [
        desc(), ResourceDesc { width: 256, ..desc() }, ResourceDesc { format: TextureFormat::Rgba8Unorm, ..desc() },
        ResourceDesc { usage: desc().usage | TextureUsages::COPY_SRC, ..desc() }, ResourceDesc { sample_count: 4, ..desc() },
    ];
    let external = graph.import_external(desc());
    let terminal = graph.import_external(desc());
    graph.mark_output(terminal);
    for descriptor in descriptors {
        let scratch = graph.create_transient(descriptor);
        add(&mut graph, "scratch", &[Write(scratch), Write(external)]);
    }
    add(&mut graph, "resolve", &[Read(external), Write(terminal)]);

    let report = graph.inspect(&graph.compile().unwrap());
    assert_eq!(report.physical_slot_count, 5);
    let external = &report.resources[external.0 as usize];
    assert_eq!((external.kind, external.live_lifetime, external.physical_slot), (GraphResourceKind::External, Some((0, 5)), None));
    assert!(report.resources[terminal.0 as usize].is_terminal_output);
    for (step, slot) in report.transient_slots.iter().enumerate() {
        let step = step as u32;
        assert_eq!(slot.slot_index, step);
        assert!(!slot.reused);
        assert_eq!(slot.occupants.len(), 1);
        let span = &slot.occupants[0];
        assert_eq!((span.first_step, span.last_step), (step, step));
        assert_eq!(slot.desc, report.resources[span.resource_id.0 as usize].desc);
    }
    assert_eq!(report.transient_slots[0].desc.format, "Rgba16Float");
    assert_eq!(report.transient_slots[3].desc.usage_flags, ["COPY_SRC", "TEXTURE_BINDING", "RENDER_ATTACHMENT"]);
    assert_eq!(report.transient_slots[4].desc.estimated_bytes, 8_388_608);
    assert_eq!(report.unaliased_transient_bytes, 14_680_064);
    assert_eq!(report.aliased_pool_bytes, report.unaliased_transient_bytes);
}

#[test]
fn sg05_waw_preserves_declaration_order_with_distinct_raw_edges() {
    use GraphEdgeKind::{ReadAfterWrite, WriteAfterWrite};

    let mut graph = RenderGraph::new();
    let acc = graph.create_transient(desc());
    let gate = graph.create_transient(desc());
    let output = graph.import_external(desc());
    graph.mark_output(output);
    let resolve = add(&mut graph, "resolve", &[Read(acc), Write(output)]);
    let w0 = add(&mut graph, "writer", &[Read(gate), Write(acc), Write(acc)]);
    let w1 = add(&mut graph, "writer", &[Read(acc), Write(acc), Write(acc)]);
    let producer = add(&mut graph, "producer", &[Write(gate)]);

    let compiled = graph.compile().unwrap();
    let report = graph.inspect(&compiled);
    assert_eq!(compiled.pass_order, [3, 1, 2, 0]);
    assert_eq!(graph.live_nodes(&compiled).map(|node| (node.node_id, node.exec_step)).collect::<Vec<_>>(),
        [(producer, 0), (w0, 1), (w1, 2), (resolve, 3)]);
    assert_eq!(report.nodes.iter().map(|node| node.node_id).collect::<Vec<_>>(), [resolve, w0, w1, producer]);
    assert_eq!(report.nodes[w0.0 as usize].name, report.nodes[w1.0 as usize].name);
    assert_eq!(report.nodes[w0.0 as usize].writes, [acc]);
    assert_eq!(report.resources[acc.0 as usize].declared_readers, [resolve, w1]);
    assert_eq!(report.resources[acc.0 as usize].live_readers, [w1, resolve]);
    let edge = |from_node, to_node, resource_id, kind| GraphDependencyEdge { from_node, to_node, resource_id, kind };
    assert_eq!(report.edges, [
        edge(producer, w0, gate, ReadAfterWrite),
        edge(w0, w1, acc, ReadAfterWrite), edge(w0, w1, acc, WriteAfterWrite),
        edge(w0, resolve, acc, ReadAfterWrite), edge(w1, resolve, acc, ReadAfterWrite),
    ]);
    assert_eq!(report, graph.inspect(&graph.compile().unwrap()));
}

#[test]
fn sg05_waw_orders_multiple_writers_without_a_read_dependency() {
    let mut graph = RenderGraph::new();
    let acc = graph.create_transient(desc());
    let gate = graph.create_transient(desc());
    let output = graph.import_external(desc());
    graph.mark_output(output);
    let w0 = add(&mut graph, "W0", &[Read(gate), Write(acc)]);
    let w1 = add(&mut graph, "W1", &[Write(acc)]);
    let w2 = add(&mut graph, "W2", &[Write(acc)]);
    add(&mut graph, "producer", &[Write(gate)]);
    add(&mut graph, "resolve", &[Read(gate), Read(acc), Read(gate), Write(output)]);

    let compiled = graph.compile().unwrap();
    assert_eq!(compiled.pass_order, [3, 0, 1, 2, 4]);
    let report = graph.inspect(&compiled);
    assert_eq!(report.nodes[4].reads, [gate, acc]);
    assert_eq!(report.edges.iter().filter(|e| e.kind == GraphEdgeKind::WriteAfterWrite)
        .map(|e| (e.from_node, e.to_node, e.resource_id)).collect::<Vec<_>>(), [(w0, w1, acc), (w1, w2, acc)]);
}

#[test]
fn sg06_invalid_graphs_fail_compilation() {
    let mut graph = RenderGraph::new();
    assert!(matches!(graph.compile(), Err(GraphError::NoOutput)));

    let a = graph.create_transient(desc());
    graph.mark_output(a);
    add(&mut graph, "unknown_resource", &[Read(GraphResourceId(99)), Write(a)]);
    assert!(matches!(graph.compile(), Err(GraphError::UnknownResource(GraphResourceId(99)))));

    graph.clear();
    let a = graph.create_transient(desc());
    let b = graph.create_transient(desc());
    graph.mark_output(a);
    add(&mut graph, "A", &[Read(b), Write(a)]);
    add(&mut graph, "B", &[Read(a), Write(b)]);
    assert!(matches!(graph.compile(), Err(GraphError::Cycle(_))));
}

#[test]
fn sg07_compile_shared_producer_with_high_fanout_and_repeated_reads() {
    let mut graph = RenderGraph::new();
    let a = graph.create_transient(desc());
    let b = graph.create_transient(desc());
    let output = graph.import_external(desc());
    graph.mark_output(output);
    let branch_outputs: Vec<_> = (0..64).map(|_| graph.create_transient(desc())).collect();
    let mut resolve_reads: Vec<_> = branch_outputs.iter().copied().map(Read).collect();
    resolve_reads.push(Write(output));
    let resolve = add(&mut graph, "resolve", &resolve_reads);
    let branches: Vec<_> = branch_outputs.iter().map(|&branch| add(&mut graph, "branch", &[Read(a), Read(b), Read(a), Write(branch)])).collect();
    let producer = add(&mut graph, "producer", &[Write(a), Write(b)]);
    add(&mut graph, "dead reader", &[Read(a)]);

    let compiled = graph.compile().unwrap();
    assert_eq!(compiled.culled_pass_count, 1);
    assert_eq!(graph.live_nodes(&compiled).map(|node| node.node_id).collect::<Vec<_>>(),
        std::iter::once(producer).chain(branches).chain(std::iter::once(resolve)).collect::<Vec<_>>());
}

#[test]
fn sg08_compile_without_producer_edges() {
    let mut graph = RenderGraph::new();
    let input = graph.import_external(desc());
    let output = graph.import_external(desc());
    graph.mark_output(output);
    let empty = graph.compile().unwrap();
    assert!(empty.pass_order.is_empty());
    assert_eq!(empty.culled_pass_count, 0);

    add(&mut graph, "resolve", &[Read(input), Read(output), Write(output)]);
    let single = graph.compile().unwrap();
    assert_eq!(single.pass_order, [0]);
    assert_eq!(single.physical_slot_count, 0);
    assert_eq!(single.culled_pass_count, 0);
}
