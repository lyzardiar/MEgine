use super::*;
use crate::{AssetMeta, ImporterKind, surface_shader::{Index, validate, validate_with}};
use me_platform::{MemoryMount, Vfs};
use std::sync::Arc;

fn node(id: u32, kind: Kind) -> Node { Node { id, at: [0.0; 2], kind } }
fn link(from: u32, to: u32, input: u8) -> Link { Link { from, to, input } }
fn port(name: &str, port: Port) -> CustomPort { CustomPort { name: name.into(), port } }

fn simple_custom(name: &str, inputs: Vec<CustomPort>, output: Port, expr: &str) -> CustomFunctionSpec {
    CustomFunctionSpec { name: name.into(), inputs, output, expr: expr.into() }
}

fn wrap_subgraph(name: &str, child: &SubGraphAsset, path: impl Into<String>, guid: Option<me_base::AssetGuid>) -> SubGraphAsset {
    SubGraphAsset {
        schema_version: SUBGRAPH_SCHEMA_VERSION,
        name: name.into(),
        inputs: vec![port("Base", Port::Rgb)],
        output: Port::Rgb,
        nodes: vec![
            node(1, Kind::SubGraphInput(0)),
            node(2, Kind::SubGraph(child.reference(guid, path, String::new()))),
            node(3, Kind::SubGraphOutput),
        ],
        links: vec![link(1, 2, 0), link(2, 3, 0)],
    }
}

fn scaled_subgraph(name: &str, factor: f32) -> SubGraphAsset {
    SubGraphAsset {
        schema_version: SUBGRAPH_SCHEMA_VERSION,
        name: name.into(),
        inputs: vec![port("Base", Port::Rgb)],
        output: Port::Rgb,
        nodes: vec![
            node(1, Kind::SubGraphInput(0)),
            node(2, Kind::Float(factor)),
            node(3, Kind::Scale),
            node(4, Kind::SubGraphOutput),
        ],
        links: vec![link(1, 3, 0), link(2, 3, 1), link(3, 4, 0)],
    }
}

#[test]
fn custom_single_and_multiline_let_compile_and_round_trip() {
    let spec = simple_custom(
        "Blend",
        vec![port("color", Port::Rgb), port("r", Port::Float)],
        Port::Rgb,
        "// tint helper\nlet k = clamp(r, 0.0, 1.0);\nlet tinted: vec3<f32> = color * k;\n/* swizzle safe */ vec3<f32>(tinted.r, tinted.g, color.b)",
    );
    let graph = Graph {
        nodes: vec![node(1, Kind::Color([0.2, 0.4, 0.8])), node(2, Kind::Float(0.5)), node(3, Kind::Custom(spec)), node(4, Kind::Tint)],
        links: vec![link(1, 3, 0), link(2, 3, 1), link(3, 4, 0)],
        render_state: RenderState::default(),
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    assert!(compiled.source.starts_with("// me-surface-graph v3 "));
    assert!(compiled.source.contains("mg3_i0: vec3<f32> = n1v;"));
    assert!(compiled.source.contains("mg3_l0 = clamp(mg3_i1, 0.0, 1.0);"));
    assert!(compiled.source.contains("mg3_l1.r, mg3_l1.g, mg3_i0.b"));
    assert_eq!(read_graph(&compiled.source).unwrap(), Some(graph));
    assert_eq!(Program::compile(&compiled.source).unwrap().key(), compiled.program.key());
}

#[test]
fn custom_multiple_instances_avoid_local_name_collisions_and_work_with_pbr() {
    let spec = simple_custom(
        "Bias",
        vec![port("x", Port::Float)],
        Port::Float,
        "let tmp = x * 0.5;\ntmp + 0.1",
    );
    let graph = Graph {
        nodes: vec![
            node(1, Kind::Color([0.5, 0.5, 0.5])),
            node(2, Kind::Float(0.4)),
            node(3, Kind::Custom(spec.clone())),
            node(4, Kind::Custom(spec)),
            node(5, Kind::Pbr),
        ],
        links: vec![link(2, 3, 0), link(2, 4, 0), link(1, 5, 0), link(3, 5, 1), link(4, 5, 2)],
        render_state: RenderState { blend: BlendMode::AlphaBlend, cull: CullMode::None, depth_write: false, alpha_cutoff: 0.25, ..Default::default() },
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    assert!(compiled.source.contains("mg3_l0"));
    assert!(compiled.source.contains("mg4_l0"));
    assert_eq!(compiled.program.render_state(), graph.render_state);
    assert!(matches!(compiled.program.graph().unwrap().output(), GraphOutput::Pbr { metallic: Some(_), roughness: Some(_), .. }));
    assert_eq!(read_graph(&compiled.source).unwrap(), Some(graph));
}

#[test]
fn custom_rejects_invalid_identifiers_escapes_control_flow_and_type_mismatches() {
    let bad_specs = [
        (simple_custom("bad", vec![port("let", Port::Float)], Port::Float, "0.0"), "keyword"),
        (simple_custom("bad", vec![port("me_cf_x", Port::Float)], Port::Float, "0.0"), "reserved"),
        (simple_custom("bad", vec![port("1a", Port::Float)], Port::Float, "0.0"), "invalid WGSL"),
        (simple_custom("bad", vec![port("a", Port::Float), port("a", Port::Float)], Port::Float, "a"), "duplicate"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Float, "me_uv.x"), "Custom node 3"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Float, "n1v"), "Custom node 3"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Float, "me_cf_uv.x"), "reserved"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Float, "me_cf_out"), "reserved"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Float, "let x = 1.0;\nvar y = 2.0;\ny"), "expected 'let"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Float, "let a = 1.0;\na"), "shadows"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Float, "if (a > 0.0) { a } else { 0.0 }"), "Custom node 3"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Rgb, "a"), "Custom node 3"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Float, "vec3<f32>(a)"), "Custom node 3"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Float, "sin(a, 1.0)"), "Custom node 3"),
        (simple_custom("bad", vec![port("a", Port::Float)], Port::Float, "let x = a;"), "result value"),
        (simple_custom("me-surface-graph", vec![], Port::Float, "1.0"), "invalid name"),
        (simple_custom("bad", vec![], Port::Float, "/* unclosed"), "unclosed"),
    ];
    for (spec, expected) in bad_specs {
        let graph = Graph {
            nodes: vec![node(1, Kind::Float(1.0)), node(3, Kind::Custom(spec)), node(2, Kind::Rgb), node(4, Kind::Tint)],
            links: vec![link(1, 3, 0), link(3, 2, 0), link(3, 2, 1), link(3, 2, 2), link(2, 4, 0)],
            ..Default::default()
        };
        let err = compile_graph(&graph).err().expect("invalid custom node accepted");
        assert!(err.contains(expected), "expected '{expected}' in '{err}'");
    }

    let disconnected = Graph {
        nodes: vec![node(1, Kind::Custom(CustomFunctionSpec::default_preset())), node(2, Kind::Rgb), node(3, Kind::Tint)],
        links: vec![link(1, 2, 0), link(1, 2, 1), link(1, 2, 2), link(2, 3, 0)],
        render_state: RenderState::default(),
        ..Default::default()
    };
    assert!(compile_graph(&disconnected).err().unwrap().contains("Connect a on Custom node 1"));
}

#[test]
fn custom_presets_compile_and_unreachable_custom_preserves_legacy_body() {
    for spec in [
        CustomFunctionSpec::default_preset(),
        CustomFunctionSpec::remap_preset(),
        CustomFunctionSpec::posterize_preset(),
        CustomFunctionSpec::grayscale_preset(),
    ] {
        custom_fn::validate_spec(&spec, 7).unwrap();
    }
    let original = compile_graph(&Graph::default()).unwrap();
    let mut draft = Graph::default();
    draft.nodes.push(node(3, Kind::Custom(CustomFunctionSpec::default_preset())));
    let compiled = compile_graph(&draft).unwrap();
    assert!(compiled.source.starts_with("// me-surface-graph v3 "));
    assert_eq!(compiled.source.split_once('\n').unwrap().1, original.source.split_once('\n').unwrap().1);
    assert_eq!(compiled.program.key(), original.program.key());
    assert!(Program::compile(&compiled.source).unwrap().graph().is_none());
    assert_eq!(read_graph(&compiled.source).unwrap(), Some(draft));
}

#[test]
fn subgraph_asset_ron_validation_and_preview_graph() {
    let asset = SubGraphAsset::default();
    let ron_text = asset.to_ron().unwrap();
    let with_bom = format!("\u{feff}{}", ron_text.replace('\n', "\r\n"));
    let restored = SubGraphAsset::from_ron(&with_bom).unwrap();
    assert_eq!(restored, asset);
    let preview = restored.preview_graph();
    assert!(compile_graph(&preview).is_ok());

    let float_sg = SubGraphAsset {
        schema_version: 1,
        name: "Half".into(),
        inputs: vec![port("X", Port::Float)],
        output: Port::Float,
        nodes: vec![node(1, Kind::SubGraphInput(0)), node(2, Kind::SubGraphOutput)],
        links: vec![link(1, 2, 0)],
    };
    assert!(compile_graph(&float_sg.preview_graph()).is_ok());

    let vec2_sg = SubGraphAsset {
        schema_version: 1,
        name: "PassUv".into(),
        inputs: vec![port("UV", Port::Vec2)],
        output: Port::Vec2,
        nodes: vec![node(1, Kind::SubGraphInput(0)), node(2, Kind::SubGraphOutput)],
        links: vec![link(1, 2, 0)],
    };
    assert!(compile_graph(&vec2_sg.preview_graph()).is_ok());

    let mut bad_tint = asset.clone();
    bad_tint.nodes.push(node(10, Kind::Tint));
    assert!(bad_tint.validate().unwrap_err().contains("Tint or PBR"));

    let mut bad_pbr = asset.clone();
    bad_pbr.nodes.push(node(10, Kind::Pbr));
    assert!(bad_pbr.validate().unwrap_err().contains("Tint or PBR"));

    let mut bad_idx = asset.clone();
    bad_idx.nodes[0].kind = Kind::SubGraphInput(5);
    assert!(bad_idx.validate().unwrap_err().contains("out of range"));

    let mut cyclic = asset.clone();
    cyclic.nodes.extend([node(10, Kind::Add), node(11, Kind::Multiply)]);
    cyclic.links.extend([link(10, 11, 0), link(11, 10, 0)]);
    assert!(cyclic.validate().unwrap_err().contains("cycle"));

    let main_with_sg_in = Graph {
        nodes: vec![node(1, Kind::SubGraphInput(0)), node(2, Kind::Tint)],
        links: Vec::new(),
        render_state: RenderState::default(),
        ..Default::default()
    };
    assert!(compile_graph(&main_with_sg_in).err().unwrap().contains("only allowed inside a SubGraph"));

    let main_with_sg_out = Graph {
        nodes: vec![node(1, Kind::SubGraphOutput)],
        links: Vec::new(),
        render_state: RenderState::default(),
        ..Default::default()
    };
    assert!(compile_graph(&main_with_sg_out).err().unwrap().contains("only allowed inside a SubGraph"));
}

#[test]
fn nested_subgraphs_multi_instance_and_cycles_and_depth() {
    let leaf = SubGraphAsset {
        schema_version: 1,
        name: "Leaf".into(),
        inputs: vec![port("Base", Port::Rgb)],
        output: Port::Rgb,
        nodes: vec![
            node(1, Kind::SubGraphInput(0)),
            node(2, Kind::Time),
            node(3, Kind::Sin),
            node(4, Kind::Sample(Slot::Albedo)),
            node(5, Kind::Fresnel),
            node(6, Kind::Uv),
            node(7, Kind::Float(4.0)),
            node(8, Kind::ValueNoise),
            node(9, Kind::Custom(simple_custom("Combine", vec![port("a", Port::Float), port("b", Port::Float), port("c", Port::Float)], Port::Float, "a + b + c"))),
            node(10, Kind::Scale),
            node(11, Kind::MultiplyRgb),
            node(12, Kind::SubGraphOutput),
        ],
        links: vec![
            link(2, 3, 0),
            link(6, 4, 0),
            link(6, 8, 0),
            link(7, 8, 1),
            link(3, 9, 0),
            link(5, 9, 1),
            link(8, 9, 2),
            link(4, 10, 0),
            link(9, 10, 1),
            link(1, 11, 0),
            link(10, 11, 1),
            link(11, 12, 0),
        ],
    };
    let mid = SubGraphAsset {
        schema_version: 1,
        name: "Mid".into(),
        inputs: vec![port("Base", Port::Rgb)],
        output: Port::Rgb,
        nodes: vec![
            node(1, Kind::SubGraphInput(0)),
            node(2, Kind::SubGraph(leaf.reference(None, "assets/leaf.mgraph.ron", String::new()))),
            node(3, Kind::SubGraphOutput),
        ],
        links: vec![link(1, 2, 0), link(2, 3, 0)],
    };
    let top = SubGraphAsset {
        schema_version: 1,
        name: "Top".into(),
        inputs: vec![port("Base", Port::Rgb)],
        output: Port::Rgb,
        nodes: vec![
            node(1, Kind::SubGraphInput(0)),
            node(2, Kind::SubGraph(mid.reference(None, "assets/mid.mgraph.ron", String::new()))),
            node(3, Kind::SubGraphOutput),
        ],
        links: vec![link(1, 2, 0), link(2, 3, 0)],
    };
    let mut resolver = MemorySubGraphResolver::new();
    resolver.insert("assets/leaf.mgraph.ron", None, &leaf).unwrap();
    resolver.insert("assets/mid.mgraph.ron", None, &mid).unwrap();
    resolver.insert("assets/top.mgraph.ron", None, &top).unwrap();

    // Instantiate top twice in the same graph to verify scope isolation.
    let parent = Graph {
        nodes: vec![
            node(1, Kind::Color([0.3, 0.6, 0.9])),
            node(2, Kind::SubGraph(top.reference(None, "assets/top.mgraph.ron", String::new()))),
            node(3, Kind::SubGraph(top.reference(None, "assets/top.mgraph.ron", String::new()))),
            node(4, Kind::AddRgb),
            node(5, Kind::Tint),
        ],
        links: vec![link(1, 2, 0), link(1, 3, 0), link(2, 4, 0), link(3, 4, 1), link(4, 5, 0)],
        render_state: RenderState::default(),
        ..Default::default()
    };
    let compiled = compile_graph_with(&parent, Some(&resolver)).unwrap();
    assert!(compiled.source.starts_with("// me-surface-graph v3 "));
    assert_eq!(compiled.dependencies.len(), 3);
    assert!(compiled.program.graph().unwrap().timed_uv_preview().is_some());

    // Without a resolver: read_graph & validate succeed, Program::compile fails with clear message.
    assert!(read_graph(&compiled.source).unwrap().is_some());
    validate(&compiled.source).unwrap();
    assert!(Program::compile(&compiled.source).err().unwrap().contains("SubGraph resolver"));
    validate_with(&compiled.source, &resolver).unwrap();

    // Interface mismatch error mentions sync.
    let mut bad_iface = scaled_subgraph("Mismatch", 0.5);
    bad_iface.output = Port::Float;
    bad_iface.links.clear();
    bad_iface.nodes = vec![node(1, Kind::Float(0.5)), node(2, Kind::SubGraphOutput)];
    bad_iface.links.push(link(1, 2, 0));
    resolver.insert("assets/top.mgraph.ron", None, &bad_iface).unwrap();
    let err = compile_graph_with(&parent, Some(&resolver)).err().unwrap();
    assert!(err.contains("sync node"), "{err}");

    // Direct cycle A -> A.
    let mut cycle_r = MemorySubGraphResolver::new();
    let self_sg = scaled_subgraph("Self", 1.0);
    let self_sg = wrap_subgraph("Self", &self_sg, "assets/a.mgraph.ron", None);
    let self_ref = self_sg.reference(None, "assets/a.mgraph.ron", String::new());
    cycle_r.insert("assets/a.mgraph.ron", None, &self_sg).unwrap();
    let call_a = Graph {
        nodes: vec![node(1, Kind::Color([1.0; 3])), node(2, Kind::SubGraph(self_ref)), node(3, Kind::Tint)],
        links: vec![link(1, 2, 0), link(2, 3, 0)],
        render_state: RenderState::default(),
        ..Default::default()
    };
    let err = compile_graph_with(&call_a, Some(&cycle_r)).err().unwrap();
    assert!(err.contains("cycle") && err.contains("assets/a.mgraph.ron"), "{err}");

    // Indirect cycle A -> B -> A.
    let base = scaled_subgraph("Base", 1.0);
    let a = wrap_subgraph("A", &base, "assets/b.mgraph.ron", None);
    let b = wrap_subgraph("B", &base, "assets/a.mgraph.ron", None);
    cycle_r.insert("assets/a.mgraph.ron", None, &a).unwrap();
    cycle_r.insert("assets/b.mgraph.ron", None, &b).unwrap();
    let err = compile_graph_with(&call_a, Some(&cycle_r)).err().unwrap();
    assert!(err.contains("cycle") && err.contains("assets/b.mgraph.ron"), "{err}");

    // Exceeding MAX_SUBGRAPH_DEPTH (8).
    let mut depth_r = MemorySubGraphResolver::new();
    let mut prev = scaled_subgraph("D9", 1.0);
    depth_r.insert("assets/d9.mgraph.ron", None, &prev).unwrap();
    for i in (0..9).rev() {
        let child_path = format!("assets/d{}.mgraph.ron", i + 1);
        let cur = wrap_subgraph(&format!("D{i}"), &prev, child_path, None);
        depth_r.insert(format!("assets/d{i}.mgraph.ron"), None, &cur).unwrap();
        prev = cur;
    }
    let deep = Graph {
        nodes: vec![node(1, Kind::Color([1.0; 3])), node(2, Kind::SubGraph(prev.reference(None, "assets/d0.mgraph.ron", String::new()))), node(3, Kind::Tint)],
        links: vec![link(1, 2, 0), link(2, 3, 0)],
        render_state: RenderState::default(),
        ..Default::default()
    };
    let err = compile_graph_with(&deep, Some(&depth_r)).err().unwrap();
    assert!(err.contains("depth"), "{err}");
}

#[test]
fn vfs_index_hot_reloads_nested_subgraphs_and_detects_parent_drift() {
    let inner_path = "assets/shaders/inner.mgraph.ron";
    let outer_path = "assets/shaders/outer.mgraph.ron";
    let parent_path = "assets/shaders/parent.wgsl";
    let inner_meta = AssetMeta::for_path(inner_path, ImporterKind::Shader);
    let outer_meta = AssetMeta::for_path(outer_path, ImporterKind::Shader);
    let parent_meta = AssetMeta::for_path(parent_path, ImporterKind::Shader);

    let inner = scaled_subgraph("Inner", 0.5);
    let outer = wrap_subgraph("Outer", &inner, inner_path, Some(inner_meta.guid));
    let parent = Graph {
        nodes: vec![
            node(1, Kind::Color([0.8, 0.4, 0.2])),
            node(2, Kind::SubGraph(outer.reference(Some(outer_meta.guid), outer_path, String::new()))),
            node(3, Kind::Tint),
        ],
        links: vec![link(1, 2, 0), link(2, 3, 0)],
        render_state: RenderState::default(),
        ..Default::default()
    };

    let mount = Arc::new(MemoryMount::new());
    mount.insert(inner_path, inner.to_ron().unwrap().into_bytes()).unwrap();
    mount.insert(&format!("{inner_path}.meta"), inner_meta.encode_bin().unwrap()).unwrap();
    mount.insert(outer_path, outer.to_ron().unwrap().into_bytes()).unwrap();
    mount.insert(&format!("{outer_path}.meta"), outer_meta.encode_bin().unwrap()).unwrap();
    mount.insert(&format!("{parent_path}.meta"), parent_meta.encode_bin().unwrap()).unwrap();

    let mut mem_r = MemorySubGraphResolver::new();
    mem_r.insert(inner_path, Some(inner_meta.guid), &inner).unwrap();
    mem_r.insert(outer_path, Some(outer_meta.guid), &outer).unwrap();
    let compiled = compile_graph_with(&parent, Some(&mem_r)).unwrap();
    mount.insert(parent_path, compiled.source.as_bytes().to_vec()).unwrap();

    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let files = [
        inner_path.to_owned(), format!("{inner_path}.meta"),
        outer_path.to_owned(), format!("{outer_path}.meta"),
        parent_path.to_owned(), format!("{parent_path}.meta"),
    ];
    let index = Index::from_vfs(&vfs, &files).unwrap();
    assert_eq!(index.list_subgraphs().len(), 2);

    let loaded = index.resolve(Some(parent_meta.guid), "assets/old.wgsl").unwrap();
    assert_eq!(loaded.program.key(), compiled.program.key());
    assert_eq!(loaded.dependencies.len(), 2);
    assert!(loaded.dependencies.iter().all(|d| d.binary_metadata().unwrap().is_some()));

    // Subgraph unchanged, parent body tampered -> must report "differs".
    mount.insert(parent_path, compiled.source.replace("me_tint, 1.0", "me_tint, 0.5").into_bytes()).unwrap();
    let err = index.resolve(None, parent_path).err().expect("tampered parent accepted");
    assert!(err.contains("differs"), "{err}");

    // Restore parent WGSL, modify deep nested subgraph -> auto hot reload with new Program::key()!
    mount.insert(parent_path, compiled.source.as_bytes().to_vec()).unwrap();
    let updated_inner = scaled_subgraph("Inner", 0.25);
    mount.insert(inner_path, updated_inner.to_ron().unwrap().into_bytes()).unwrap();
    let reloaded = index.resolve(Some(parent_meta.guid), parent_path).unwrap();
    assert_ne!(reloaded.program.key(), compiled.program.key());
    assert_ne!(reloaded.program.hook(), compiled.program.hook());
    assert!(reloaded.program.hook().contains("2.5e-1") || reloaded.program.hook().contains("0.25"));
}

#[test]
fn subgraph_connect_validates_types_cycles_and_idempotence() {
    let mut sg = scaled_subgraph("Connect", 0.5);
    assert_eq!(sg.connect(link(1, 3, 0)), Ok(false));
    sg.nodes.push(node(5, Kind::Color([1.0, 0.0, 0.0])));
    assert_eq!(sg.connect(link(5, 3, 0)), Ok(true));
    assert!(sg.connect(link(2, 3, 0)).unwrap_err().contains("Expected Rgb, got Some(Float)"));
    assert!(sg.connect(link(3, 1, 0)).unwrap_err().contains("Unknown input"));
    sg.nodes.extend([node(6, Kind::Add), node(7, Kind::Add)]);
    assert_eq!(sg.connect(link(6, 7, 0)), Ok(true));
    assert!(sg.connect(link(7, 6, 0)).unwrap_err().contains("cycle"));
}

#[test]
fn empty_subgraph_hash_cannot_bypass_drift_check() {
    let sub_path = "assets/shaders/hash_sub.mgraph.ron";
    let parent_path = "assets/shaders/hash_parent.wgsl";
    let sub_meta = AssetMeta::for_path(sub_path, ImporterKind::Shader);
    let sub = scaled_subgraph("HashSub", 0.5);
    let parent = Graph {
        nodes: vec![
            node(1, Kind::Color([0.2, 0.4, 0.6])),
            node(2, Kind::SubGraph(sub.reference(Some(sub_meta.guid), sub_path, String::new()))),
            node(3, Kind::Tint),
        ],
        links: vec![link(1, 2, 0), link(2, 3, 0)],
        render_state: RenderState::default(),
        ..Default::default()
    };
    let mut mem_r = MemorySubGraphResolver::new();
    mem_r.insert(sub_path, Some(sub_meta.guid), &sub).unwrap();
    let compiled = compile_graph_with(&parent, Some(&mem_r)).unwrap();
    let (header, body) = compiled.source.split_once('\n').unwrap();
    let (prefix, json) = header.split_once("v3 ").unwrap();
    let mut saved: Graph = serde_json::from_str(json).unwrap();
    for n in &mut saved.nodes {
        if let Kind::SubGraph(r) = &mut n.kind {
            r.hash.clear();
        }
    }
    let no_hash_tampered = format!("{prefix}v3 {}\n{}", serde_json::to_string(&saved).unwrap(), body.replace("me_tint, 1.0", "me_tint, 0.5"));

    let mount = Arc::new(MemoryMount::new());
    mount.insert(sub_path, sub.to_ron().unwrap().into_bytes()).unwrap();
    mount.insert(&format!("{sub_path}.meta"), sub_meta.encode_bin().unwrap()).unwrap();
    mount.insert(parent_path, no_hash_tampered.as_bytes().to_vec()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let index = Index::from_vfs(&vfs, [sub_path, &format!("{sub_path}.meta"), parent_path]).unwrap();

    for err in [
        decode_with(&no_hash_tampered, Some(&index)).err().unwrap(),
        read_graph_with(&no_hash_tampered, Some(&index)).err().unwrap(),
        index.resolve(None, parent_path).err().unwrap(),
    ] {
        assert!(err.contains("differs"), "{err}");
    }
}

#[test]
fn validate_with_rejects_rebuilt_subgraph_over_expression_limit() {
    let sub_path = "assets/shaders/heavy.mgraph.ron";
    let mut resolver = MemorySubGraphResolver::new();
    let initial = scaled_subgraph("Heavy", 0.5);
    resolver.insert(sub_path, None, &initial).unwrap();
    let parent = Graph {
        nodes: vec![
            node(1, Kind::Color([0.3, 0.5, 0.7])),
            node(2, Kind::SubGraph(initial.reference(None, sub_path, String::new()))),
            node(3, Kind::Tint),
        ],
        links: vec![link(1, 2, 0), link(2, 3, 0)],
        render_state: RenderState::default(),
        ..Default::default()
    };
    let compiled = compile_graph_with(&parent, Some(&resolver)).unwrap();
    validate_with(&compiled.source, &resolver).unwrap();

    let mut heavy = SubGraphAsset {
        schema_version: SUBGRAPH_SCHEMA_VERSION,
        name: "Heavy".into(),
        inputs: vec![port("Base", Port::Rgb)],
        output: Port::Rgb,
        nodes: vec![node(1, Kind::SubGraphInput(0)), node(2, Kind::Uv), node(3, Kind::Float(2.0))],
        links: Vec::new(),
    };
    let mut prev = 3;
    for id in 4..120 {
        heavy.nodes.push(node(id, Kind::ValueNoise));
        heavy.links.extend([link(2, id, 0), link(prev, id, 1)]);
        prev = id;
    }
    heavy.nodes.extend([node(200, Kind::Scale), node(201, Kind::SubGraphOutput)]);
    heavy.links.extend([link(1, 200, 0), link(prev, 200, 1), link(200, 201, 0)]);
    resolver.insert(sub_path, None, &heavy).unwrap();

    let err_validate = validate_with(&compiled.source, &resolver).err().unwrap();
    let err_compile = Program::compile_with(&compiled.source, &resolver).err().unwrap();
    assert!(err_validate.contains("4096"), "{err_validate}");
    assert_eq!(err_validate, err_compile);
}

#[test]
fn custom_expr_crlf_and_cr_and_hex_float_round_trip() {
    let crlf_spec = simple_custom(
        "Crlf",
        vec![port("p2", Port::Float)],
        Port::Float,
        "// comment\r\nlet k = 0x1p2 + 0x1.8p-2f;\rlet s = p2 + k;\r\ns * 0.25",
    );
    let graph = Graph {
        nodes: vec![node(1, Kind::Float(0.5)), node(2, Kind::Custom(crlf_spec)), node(3, Kind::Rgb), node(4, Kind::Tint)],
        links: vec![link(1, 2, 0), link(2, 3, 0), link(2, 3, 1), link(2, 3, 2), link(3, 4, 0)],
        render_state: RenderState::default(),
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    let body = compiled.source.split_once('\n').unwrap().1;
    assert!(!body.contains('\r'), "generated WGSL must not contain CR");
    assert!(body.contains("0x1p2 + 0x1.8p-2f"), "hex float literal must stay intact: {body}");
    assert!(body.contains("mg2_i0 + mg2_l0"), "identifier p2 must be renamed without touching 0x1p2: {body}");
    assert_eq!(read_graph(&compiled.source).unwrap(), Some(graph));
    assert_eq!(Program::compile(&compiled.source).unwrap().key(), compiled.program.key());
}

#[test]
fn subgraph_preview_handles_u32_max_ids_and_prunes_unreachable_nodes() {
    for (out_port, in_port) in [(Port::Float, Port::Float), (Port::Vec2, Port::Vec2)] {
        let sg = SubGraphAsset {
            schema_version: SUBGRAPH_SCHEMA_VERSION,
            name: "MaxId".into(),
            inputs: vec![port("X", in_port)],
            output: out_port,
            nodes: vec![node(u32::MAX - 1, Kind::SubGraphInput(0)), node(u32::MAX, Kind::SubGraphOutput)],
            links: vec![link(u32::MAX - 1, u32::MAX, 0)],
        };
        let preview = sg.preview_graph();
        assert!(preview.nodes.iter().all(|n| n.id != 0));
        assert!(compile_graph(&preview).is_ok());
    }

    let mut dense = SubGraphAsset {
        schema_version: SUBGRAPH_SCHEMA_VERSION,
        name: "DenseVec2".into(),
        inputs: vec![port("UV", Port::Vec2)],
        output: Port::Vec2,
        nodes: vec![node(1, Kind::SubGraphInput(0)), node(2, Kind::SubGraphOutput)],
        links: vec![link(1, 2, 0)],
    };
    for id in 3..=95 {
        dense.nodes.push(node(id, Kind::Float(1.0)));
    }
    assert_eq!(dense.nodes.len(), 95);
    assert!(compile_subgraph_preview_with(&dense, None, None).is_ok());
}

#[test]
fn compile_subgraph_preview_with_blocks_direct_and_indirect_self_cycles() {
    let base = scaled_subgraph("Base", 1.0);
    let self_a = wrap_subgraph("A", &base, "assets/a.mgraph.ron", None);
    let mut resolver = MemorySubGraphResolver::new();
    resolver.insert("assets/a.mgraph.ron", None, &self_a).unwrap();

    let err_direct = compile_subgraph_preview_with(&self_a, Some("assets\\a.mgraph.ron"), Some(&resolver)).err().unwrap();
    assert!(err_direct.contains("cycle") && err_direct.contains("assets/a.mgraph.ron"), "{err_direct}");

    let a_calls_b = wrap_subgraph("A", &base, "assets/b.mgraph.ron", None);
    let b_calls_a = wrap_subgraph("B", &base, "assets/a.mgraph.ron", None);
    resolver.insert("assets/a.mgraph.ron", None, &a_calls_b).unwrap();
    resolver.insert("assets/b.mgraph.ron", None, &b_calls_a).unwrap();

    let err_indirect = compile_subgraph_preview_with(&a_calls_b, Some("assets/a.mgraph.ron"), Some(&resolver)).err().unwrap();
    assert!(err_indirect.contains("cycle") && err_indirect.contains("assets/b.mgraph.ron"), "{err_indirect}");
}

#[test]
fn compile_subgraph_preview_with_preserves_vec4_and_bool_outputs() {
    let vec4_sg = SubGraphAsset {
        schema_version: SUBGRAPH_SCHEMA_VERSION,
        name: "Vec4Out".into(),
        inputs: vec![port("In", Port::Vec4)],
        output: Port::Vec4,
        nodes: vec![node(1, Kind::SubGraphInput(0)), node(2, Kind::SubGraphOutput)],
        links: vec![link(1, 2, 0)],
    };
    let compiled_vec4 = compile_subgraph_preview_with(&vec4_sg, None, None).expect("Vec4 subgraph preview");
    assert!(compiled_vec4.source.contains(".xyz"), "{}", compiled_vec4.source);

    let bool_sg = SubGraphAsset {
        schema_version: SUBGRAPH_SCHEMA_VERSION,
        name: "BoolOut".into(),
        inputs: vec![port("Flag", Port::Bool)],
        output: Port::Bool,
        nodes: vec![node(1, Kind::SubGraphInput(0)), node(2, Kind::SubGraphOutput)],
        links: vec![link(1, 2, 0)],
    };
    let compiled_bool = compile_subgraph_preview_with(&bool_sg, None, None).expect("Bool subgraph preview");
    assert!(compiled_bool.source.contains("select(0.0f, 1.0f,"), "{}", compiled_bool.source);
}
