use super::*;
use crate::surface_shader::{
    BlendMode, CullMode, DepthCompare, GraphGroup, GraphKeyword, GraphProperty, GraphPropertyKind,
    PropertyId, PropertyLayout, QUEUE_ALPHA_TEST, QUEUE_GEOMETRY, QUEUE_TRANSPARENT, RenderState,
    StickyNote,
};
use std::collections::BTreeMap;

fn node(id: u32, kind: Kind) -> Node {
    Node { id, at: [0.0; 2], kind }
}

fn link(from: u32, to: u32, input: u8) -> Link {
    Link { from, to, input }
}

fn prop(name: &str, kind: GraphPropertyKind) -> GraphProperty {
    GraphProperty {
        name: name.into(),
        display_name: name.into(),
        group: String::new(),
        tooltip: String::new(),
        exposed: true,
        kind,
    }
}

#[test]
fn v4_blackboard_property_packing_and_pipeline_key_stability() {
    let props = vec![
        prop("Rough", GraphPropertyKind::Range { value: 0.3, min: 0.0, max: 1.0, power: 1.0 }),
        prop("TintColor", GraphPropertyKind::Color([0.2, 0.4, 0.6, 1.0])),
        prop("NormalDir", GraphPropertyKind::Vec3([0.0, 0.0, 1.0])),
        prop("Tiling", GraphPropertyKind::Vec2([2.0, 3.0])),
        prop("Scale", GraphPropertyKind::Float(1.5)),
        prop("Enabled", GraphPropertyKind::Bool(true)),
        prop("UvOffset", GraphPropertyKind::Vec2([0.1, 0.2])),
    ];
    let layout = PropertyLayout::build(&props).unwrap();
    assert_eq!(layout.slot_by_name("TintColor").unwrap().vec4_index, 0);
    assert_eq!(layout.slot_by_name("TintColor").unwrap().component, 0);
    assert_eq!(layout.slot_by_name("NormalDir").unwrap().vec4_index, 1);
    assert_eq!(layout.slot_by_name("Rough").unwrap().vec4_index, 1);
    assert_eq!(layout.slot_by_name("Rough").unwrap().component, 3);
    assert!(layout.wgsl_expr("me_obj", "Enabled").unwrap().contains("> 0.5f"));
    assert_eq!(
        layout.slot_by_id(PropertyId::from_name("TintColor")).unwrap().name,
        "TintColor"
    );

    let mut params = layout.pack_defaults();
    let tint_slot = layout.slot_by_name("TintColor").unwrap();
    PropertyLayout::set_slot_value(&mut params, tint_slot, [0.9, 0.1, 0.2, 1.0]);
    assert_eq!(params[0], [0.9, 0.1, 0.2, 1.0]);

    let overrides = BTreeMap::from([("Scale".to_owned(), [4.25, 0.0, 0.0, 0.0])]);
    let packed = layout.pack_overrides(&overrides);
    let scale_slot = layout.slot_by_name("Scale").unwrap();
    assert_eq!(packed[usize::from(scale_slot.vec4_index)][usize::from(scale_slot.component)], 4.25);

    // Changing Blackboard defaults must NOT change pipeline_key().
    let make_graph = |val: f32, col: [f32; 4], cutoff: f32, queue: i32| Graph {
        nodes: vec![
            node(1, Kind::Property("TintColor".into())),
            node(2, Kind::Property("Rough".into())),
            node(3, Kind::Pbr),
        ],
        links: vec![link(1, 3, 0), link(2, 3, 2)],
        render_state: RenderState { alpha_cutoff: cutoff, render_queue: queue, ..Default::default() },
        properties: vec![
            prop("TintColor", GraphPropertyKind::Color(col)),
            prop("Rough", GraphPropertyKind::Float(val)),
        ],
        keywords: vec![GraphKeyword { name: "USE_DETAIL".into(), display_name: "Detail".into(), default_enabled: false }],
        groups: vec![GraphGroup { id: 1, title: "Base".into(), color: [0.2, 0.3, 0.4], at: [0.0, 0.0], size: [300.0, 200.0] }],
        notes: vec![StickyNote { id: 1, title: "Note".into(), body: "Test".into(), at: [10.0, 10.0], size: [120.0, 80.0] }],
    };
    let g1 = make_graph(0.25, [0.1, 0.2, 0.3, 1.0], 0.0, QUEUE_GEOMETRY);
    let g2 = make_graph(0.85, [0.9, 0.5, 0.1, 1.0], 0.5, QUEUE_ALPHA_TEST);
    let c1 = compile_graph(&g1).unwrap();
    let c2 = compile_graph(&g2).unwrap();
    assert!(c1.source.starts_with("// me-surface-graph v4 "));
    assert_eq!(c1.program.pipeline_key(), c2.program.pipeline_key());
    assert_ne!(c1.program.key(), c2.program.key());
    assert_eq!(c1.program.properties().len(), 2);
    assert!(c1.program.graph().unwrap().has_properties());
    assert_eq!(read_graph(&c1.source).unwrap(), Some(g1));
    assert_eq!(Program::compile(&c2.source).unwrap().pipeline_key(), c1.program.pipeline_key());

    // Exceeding 16 floats must be rejected.
    let too_many = vec![
        prop("A", GraphPropertyKind::Vec4([0.0; 4])),
        prop("B", GraphPropertyKind::Vec4([0.0; 4])),
        prop("C", GraphPropertyKind::Vec4([0.0; 4])),
        prop("D", GraphPropertyKind::Vec4([0.0; 4])),
        prop("E", GraphPropertyKind::Float(1.0)),
    ];
    assert!(PropertyLayout::build(&too_many).unwrap_err().contains("16"));
}

#[test]
fn v4_render_state_pipeline_hash_excludes_alpha_cutoff_and_queue_only() {
    let base = RenderState::default();
    let cutoff_changed = RenderState { alpha_cutoff: 0.42, render_queue: QUEUE_TRANSPARENT, ..base.clone() };
    assert_eq!(base.pipeline_hash_bytes(), cutoff_changed.pipeline_hash_bytes());
    assert_ne!(base.hash_bytes(), cutoff_changed.hash_bytes());

    let pso_variants = [
        RenderState { blend: BlendMode::Premultiplied, ..base.clone() },
        RenderState { cull: CullMode::Front, ..base.clone() },
        RenderState { depth_write: false, ..base.clone() },
        RenderState { depth_compare: DepthCompare::GreaterEqual, ..base.clone() },
        RenderState { color_write_mask: 0x7, ..base.clone() },
        RenderState { depth_bias: -2, ..base.clone() },
        RenderState { slope_scale_bias: 1.5, ..base.clone() },
    ];
    for v in pso_variants {
        assert_ne!(base.pipeline_hash_bytes(), v.pipeline_hash_bytes(), "collision for {v:?}");
    }
    assert_eq!(DepthCompare::Less.next(), DepthCompare::LessEqual);
    assert_eq!(BlendMode::Multiply.next(), BlendMode::Premultiplied);
    assert_eq!(BlendMode::Premultiplied.next(), BlendMode::Opaque);
}

#[test]
fn v4_constant_folding_cse_and_sample_dedup() {
    let graph = Graph {
        nodes: vec![
            node(1, Kind::Float(2.0)),
            node(2, Kind::Float(3.0)),
            node(3, Kind::Add),      // folded -> 5.0
            node(4, Kind::Float(4.0)),
            node(5, Kind::Multiply), // folded -> 20.0
            node(6, Kind::Uv),
            node(7, Kind::Sample(Slot::Albedo)),
            node(8, Kind::Sample(Slot::Albedo)), // deduped!
            node(9, Kind::U),
            node(10, Kind::Sin),
            node(11, Kind::Sin),     // CSE hit!
            node(12, Kind::Add),
            node(13, Kind::MultiplyRgb),
            node(14, Kind::Scale),
            node(15, Kind::Pbr),
        ],
        links: vec![
            link(1, 3, 0), link(2, 3, 1),
            link(3, 5, 0), link(4, 5, 1),
            link(6, 7, 0), link(6, 8, 0),
            link(7, 13, 0), link(8, 13, 1),
            link(6, 9, 0), link(9, 10, 0), link(9, 11, 0),
            link(10, 12, 0), link(11, 12, 1),
            link(13, 14, 0), link(12, 14, 1),
            link(14, 15, 0), link(5, 15, 1),
        ],
        properties: vec![prop("Dummy", GraphPropertyKind::Float(0.5))],
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    let stats = compiled.program.stats().unwrap();
    assert!(stats.folded_constants >= 2, "expected folding: {stats:?}");
    assert!(stats.cse_hits >= 2, "expected CSE + sample dedup: {stats:?}");
    assert_eq!(stats.texture_samples, 1, "duplicate albedo sample must be eliminated: {stats:?}");
}

#[test]
fn v4_key_nodes_compile_and_pass_naga_validation() {
    let mut graph = Graph {
        nodes: vec![
            node(1, Kind::Uv),
            node(2, Kind::Float(4.0)),
            node(3, Kind::GradientNoise),
            node(4, Kind::Float(2.0)),
            node(5, Kind::Float(5.0)),
            node(6, Kind::Voronoi),
            node(7, Kind::Float(3.0)),
            node(8, Kind::FbmNoise),
            node(9, Kind::WorldPos),
            node(10, Kind::WorldNormal),
            node(11, Kind::TriplanarSample(Slot::Albedo)),
            node(12, Kind::Float(0.5)),
            node(13, Kind::Float(0.05)),
            node(14, Kind::ParallaxOffset),
            node(15, Kind::NormalFromHeight),
            node(16, Kind::NormalBlend),
            node(17, Kind::HsvToRgb),
            node(18, Kind::RgbToHsv),
            node(19, Kind::BlendColor(ColorBlendMode::Overlay)),
            node(20, Kind::Compare(CompareOp::Greater)),
            node(21, Kind::Branch),
            node(22, Kind::KeywordBranch("USE_ALT".into())),
            node(23, Kind::Pbr),
            node(24, Kind::SinTime),
            node(25, Kind::Rgb),
            node(26, Kind::Float(0.5)),
            node(27, Kind::Float(0.3)),
            node(28, Kind::Float(0.7)),
            node(29, Kind::Float(0.2)),
        ],
        links: vec![
            link(1, 3, 0), link(2, 3, 1),
            link(1, 6, 0), link(4, 6, 1), link(5, 6, 2),
            link(1, 8, 0), link(2, 8, 1), link(7, 8, 2),
            link(9, 11, 0), link(10, 11, 1),
            link(1, 14, 0), link(8, 14, 1), link(13, 14, 2),
            link(3, 15, 0), link(12, 15, 1),
            link(15, 16, 0), link(15, 16, 1),
            link(11, 18, 0), link(18, 17, 0),
            link(17, 19, 0), link(11, 19, 1), link(12, 19, 2),
            link(6, 20, 0), link(12, 20, 1),
            link(20, 21, 0), link(19, 21, 1), link(11, 21, 2),
            link(21, 22, 0), link(17, 22, 1),
            link(22, 23, 0),
            link(16, 23, 3),
            link(26, 23, 10), // Alpha
            link(27, 23, 11), // Alpha Clip
            link(28, 23, 12), // Specular
            link(29, 23, 13), // Anisotropy Rotation
            link(24, 25, 1),
            link(29, 25, 0),
            link(29, 25, 2),
            link(25, 23, 14), // Vertex Offset
            link(17, 23, 15), // Subsurface Color
        ],
        keywords: vec![GraphKeyword { name: "USE_ALT".into(), display_name: "Alt".into(), default_enabled: true }],
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    assert!(compiled.source.starts_with("// me-surface-graph v4 "));
    let plan = compiled.program.graph().unwrap();
    assert!(plan.uses_vertex_offset());
    let vtx = plan.vertex_body("in.pos", "in.nrm", "in.uv", "g.time", "obj").unwrap();
    assert!(vtx.contains("me_vertex_offset"));
    assert!(matches!(
        plan.output(),
        GraphOutput::Pbr {
            alpha: Some("me_alpha"),
            alpha_clip: Some("me_alpha_clip"),
            specular: Some("me_specular"),
            anisotropy_rotation: Some("me_anisotropy_rotation"),
            subsurface_color: Some("me_subsurface_color"),
            ..
        }
    ));
    graph.links.sort_unstable_by_key(|edge| (edge.to, edge.input));
    assert_eq!(read_graph(&compiled.source).unwrap(), Some(graph));
}

#[test]
fn v4_unlit_master_and_structured_diagnostic_and_cache() {
    let unlit = Graph {
        nodes: vec![
            node(1, Kind::Color([0.2, 0.9, 0.4])),
            node(2, Kind::Float(0.75)),
            node(3, Kind::Float(0.1)),
            node(4, Kind::Unlit),
        ],
        links: vec![link(1, 4, 0), link(2, 4, 1), link(3, 4, 2)],
        ..Default::default()
    };
    let compiled = compile_graph(&unlit).unwrap();
    assert!(matches!(
        compiled.program.graph().unwrap().output(),
        GraphOutput::Unlit { color: "me_unlit_color", alpha: Some("me_alpha"), alpha_clip: Some("me_alpha_clip") }
    ));
    let a = Program::compile_cached(&compiled.source).unwrap();
    let b = Program::compile_cached(&compiled.source).unwrap();
    assert!(std::sync::Arc::ptr_eq(&a, &b));

    // Structured diagnostic carries node_id and port!
    let bad = Graph {
        nodes: vec![node(1, Kind::Float(1.0)), node(2, Kind::Add), node(3, Kind::Tint)],
        links: vec![link(1, 2, 0)],
        ..Default::default()
    };
    let diag = compile_graph_detailed(&bad, None).err().unwrap();
    assert_eq!(diag.node_id, Some(3));
    assert_eq!(diag.port, Some(0));
    assert!(diag.message.contains("Connect RGB"));

    let bad_wire = Graph {
        nodes: vec![node(1, Kind::Uv), node(2, Kind::Tint)],
        links: vec![link(1, 2, 0)],
        ..Default::default()
    };
    let diag_wire = compile_graph_detailed(&bad_wire, None).err().unwrap();
    assert_eq!(diag_wire.node_id, Some(2));
    assert_eq!(diag_wire.port, Some(0));

    // Catalog fuzzy search works!
    let hits = search_catalog("voronoi");
    assert!(!hits.is_empty());
    assert!(node_catalog().len() >= 70);

    // Quick micro-benchmark: cold compile vs cached compile vs O(1) property update.
    let bench_graph = Graph {
        nodes: vec![
            node(1, Kind::Property("Tint".into())),
            node(2, Kind::Property("Rough".into())),
            node(3, Kind::Uv),
            node(4, Kind::Float(4.0)),
            node(5, Kind::GradientNoise),
            node(6, Kind::Scale),
            node(7, Kind::Pbr),
        ],
        links: vec![
            link(3, 5, 0), link(4, 5, 1),
            link(1, 6, 0), link(5, 6, 1),
            link(6, 7, 0), link(2, 7, 2),
        ],
        properties: vec![
            prop("Tint", GraphPropertyKind::Vec3([0.2, 0.5, 0.8])),
            prop("Rough", GraphPropertyKind::Float(0.4)),
        ],
        ..Default::default()
    };
    let compiled_bench = compile_graph(&bench_graph).unwrap();
    let t0 = std::time::Instant::now();
    for _ in 0..10 {
        let _ = Program::compile(&compiled_bench.source).unwrap();
    }
    let cold_us = t0.elapsed().as_micros() / 10;

    let _ = Program::compile_cached(&compiled_bench.source).unwrap();
    let t1 = std::time::Instant::now();
    for _ in 0..1000 {
        let _ = Program::compile_cached(&compiled_bench.source).unwrap();
    }
    let cached_ns = t1.elapsed().as_nanos() / 1000;

    let layout = compiled_bench.program.property_layout().unwrap();
    let slot = layout.slot_by_name("Rough").unwrap();
    let mut params = compiled_bench.program.default_custom_params();
    let t2 = std::time::Instant::now();
    for i in 0..10000 {
        PropertyLayout::set_slot_value(&mut params, slot, [i as f32 * 0.0001, 0.0, 0.0, 0.0]);
    }
    let param_ns = t2.elapsed().as_nanos() / 10000;
    println!("BENCH: cold_compile={cold_us}us cached_compile={cached_ns}ns param_update={param_ns}ns stats={:?}", compiled_bench.program.stats().unwrap());
}

#[test]
fn v4_vertex_offset_rejects_fragment_only_nodes_coerces_to_rgb_and_hashes_steps() {
    for kind in [Kind::ViewDir, Kind::CameraPos, Kind::ParallaxOffset] {
        let mut nodes = vec![node(1, kind.clone()), node(2, Kind::Pbr), node(4, Kind::Color([0.5, 0.5, 0.5]))];
        let links = match kind {
            Kind::ParallaxOffset => {
                nodes.push(node(3, Kind::Uv));
                vec![link(4, 2, 0), link(3, 1, 0), link(1, 2, 14)]
            }
            _ => vec![link(4, 2, 0), link(1, 2, 14)],
        };
        let graph = Graph { nodes, links, ..Default::default() };
        let diag = compile_graph_detailed(&graph, None).err().expect("must reject fragment-only node");
        assert_eq!(diag.node_id, Some(1), "expected offending node_id for {kind:?}: {diag:?}");
        assert!(
            diag.message.contains("fragment") && diag.message.contains("Vertex Offset"),
            "unexpected diagnostic for {kind:?}: {diag:?}"
        );
    }

    // Float, Vec2, and Vec4 connected directly to Vertex Offset coerce to vec3<f32> and pass Naga validation.
    for (src_kind, expected) in [
        (Kind::Float(0.25), "vec3<f32>("),
        (Kind::Uv, "vec3<f32>(me_uv, 0.0f)"),
        (Kind::Vec4Const([1.0, 2.0, 3.0, 4.0]), ").xyz"),
    ] {
        let graph = Graph {
            nodes: vec![
                node(1, Kind::Color([0.4, 0.5, 0.6])),
                node(2, src_kind.clone()),
                node(3, Kind::Pbr),
            ],
            links: vec![link(1, 3, 0), link(2, 3, 14)],
            ..Default::default()
        };
        let compiled = compile_graph(&graph).unwrap_or_else(|e| panic!("failed for {src_kind:?}: {e}"));
        let vbody = compiled.program.graph().unwrap().vertex_body("p", "n", "u", "t", "o").unwrap();
        assert!(vbody.contains(expected), "missing coercion {expected:?} in {vbody}");
    }

    // Graphs differing only in vertex_steps (SinTime vs CosTime, or Property slot) must differ in pipeline_key.
    let time_graph = |kind: Kind| Graph {
        nodes: vec![
            node(1, Kind::Color([0.5, 0.5, 0.5])),
            node(2, kind),
            node(3, Kind::Pbr),
        ],
        links: vec![link(1, 3, 0), link(2, 3, 14)],
        ..Default::default()
    };
    let sin_prog = compile_graph(&time_graph(Kind::SinTime)).unwrap().program;
    let cos_prog = compile_graph(&time_graph(Kind::CosTime)).unwrap().program;
    assert_ne!(sin_prog.pipeline_key(), cos_prog.pipeline_key());

    // RenderState::is_default_pipeline_state matches pipeline_hash_bytes() fields exactly.
    let base = RenderState::default();
    assert!(base.is_default_pipeline_state());
    assert!(RenderState { alpha_cutoff: 0.5, render_queue: QUEUE_ALPHA_TEST, keywords: vec!["K".into()], ..base.clone() }.is_default_pipeline_state());
    assert!(!RenderState { blend: BlendMode::AlphaBlend, ..base.clone() }.is_default_pipeline_state());
    assert!(!RenderState { cull: CullMode::None, ..base.clone() }.is_default_pipeline_state());
    assert!(!RenderState { depth_write: false, ..base.clone() }.is_default_pipeline_state());
    assert!(!RenderState { depth_compare: DepthCompare::LessEqual, ..base.clone() }.is_default_pipeline_state());
    assert!(!RenderState { color_write_mask: 0x7, ..base.clone() }.is_default_pipeline_state());
    assert!(!RenderState { depth_bias: 1, ..base.clone() }.is_default_pipeline_state());
    assert!(!RenderState { slope_scale_bias: 0.25, ..base }.is_default_pipeline_state());

    // GraphProgram::has_alpha_clip reports Pbr/Unlit alpha_clip accurately.
    let clip_unlit = Graph {
        nodes: vec![node(1, Kind::Color([1.0, 1.0, 1.0])), node(2, Kind::Float(0.5)), node(3, Kind::Unlit)],
        links: vec![link(1, 3, 0), link(2, 3, 2)],
        ..Default::default()
    };
    assert!(compile_graph(&clip_unlit).unwrap().program.graph().unwrap().has_alpha_clip());
    assert!(!sin_prog.graph().unwrap().has_alpha_clip());
}
