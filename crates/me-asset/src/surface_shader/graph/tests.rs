use super::*;
use std::collections::BTreeSet;

fn node(id: u32, kind: Kind) -> Node {
    Node { id, at: [0.0; 2], kind }
}

fn link(from: u32, to: u32, input: u8) -> Link {
    Link { from, to, input }
}

fn compile_error(graph: &Graph, expected: &str) {
    let error = compile_graph(graph).err().expect("invalid graph accepted");
    assert!(error.contains(expected), "{error}");
}

#[test]
fn default_round_trips_and_preserves_legacy_wgsl() {
    let graph = Graph::default();
    let compiled = compile_graph(&graph).unwrap();
    let (header, body) = compiled.source.split_once('\n').unwrap();
    assert!(header.starts_with("// me-surface-graph v1 "));
    assert_eq!(body, concat!(
        "@fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> {\n",
        "    let n1 = vec3<f32>(2e-1f, 5.5e-1f, 9e-1f);\n",
        "    return vec4<f32>(n1, 1.0);\n}\n",
    ));
    assert!(compiled.program.graph().is_none());
    assert_eq!(read_graph(&compiled.source).unwrap(), Some(graph.clone()));
    let imported = format!("\u{feff}{}", compiled.source.replace('\n', "\r\n"));
    assert_eq!(read_graph(&imported).unwrap(), Some(graph));
    assert_eq!(read_graph(body).unwrap(), None);
    assert_eq!(Program::compile(body).unwrap().key(), compiled.program.key());
    assert_eq!(read_graph(&format!("// me-surface-graphical v1 example\n{body}")).unwrap(), None);
    assert_eq!(read_graph(&format!("// About me-surface-graph v1\n{body}")).unwrap(), None);
}

#[test]
fn stable_order_shared_nodes_and_layout_keep_the_hook() {
    let mut graph = Graph {
        nodes: vec![node(1, Kind::Uv), node(2, Kind::U), node(3, Kind::V), node(4, Kind::Rgb), node(5, Kind::Tint)],
        links: vec![link(1, 2, 0), link(1, 3, 0), link(2, 4, 0), link(3, 4, 1), link(2, 4, 2), link(4, 5, 0)],
        ..Default::default()
    };
    let original = compile_graph(&graph).unwrap();
    assert_eq!(original.source.matches("let n2 = ").count(), 1);
    assert!(original.source.contains("vec3<f32>(n2, n3, n2)"));
    graph.nodes.reverse();
    graph.links.reverse();
    assert_eq!(compile_graph(&graph).unwrap().source, original.source);

    graph.nodes[0].at = [-100000.0, 170.5];
    graph.nodes.push(node(6, Kind::Add));
    graph.links.push(link(3, 6, 1));
    let revised = compile_graph(&graph).unwrap();
    assert_ne!(revised.source, original.source);
    assert_eq!(revised.source.split_once('\n').unwrap().1, original.source.split_once('\n').unwrap().1);
    assert_eq!(revised.program.key(), original.program.key());
}

#[test]
fn all_value_nodes_compile_in_one_graph() {
    let graph = Graph {
        nodes: vec![
            node(1, Kind::Uv), node(2, Kind::U), node(3, Kind::V), node(4, Kind::Float(-0.25)), node(5, Kind::Add),
            node(6, Kind::Multiply), node(7, Kind::Rgb), node(8, Kind::Color([0.8, 0.3, 0.15])), node(9, Kind::AddRgb),
            node(10, Kind::MultiplyRgb), node(11, Kind::Scale), node(12, Kind::Mix), node(13, Kind::Tint),
        ],
        links: vec![
            link(1, 2, 0), link(1, 3, 0), link(2, 5, 0), link(4, 5, 1), link(5, 6, 0), link(3, 6, 1),
            link(2, 7, 0), link(3, 7, 1), link(6, 7, 2), link(7, 9, 0), link(8, 9, 1), link(9, 10, 0),
            link(8, 10, 1), link(10, 11, 0), link(3, 11, 1), link(11, 12, 0), link(7, 12, 1), link(2, 12, 2), link(12, 13, 0),
        ],
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    assert_eq!(read_graph(&compiled.source).unwrap(), Some(graph));
}

#[test]
fn malformed_records_and_body_drift_are_rejected() {
    let compiled = compile_graph(&Graph::default()).unwrap();
    let (header, body) = compiled.source.split_once('\n').unwrap();
    for (source, expected) in [
        (compiled.source.replacen(" v1 ", " v2 ", 1), "version"),
        (format!("// me-surface-graph v1 {{broken\n{body}"), "JSON"),
        (compiled.source.replacen("\"nodes\":", "\"extra\":0,\"nodes\":", 1), "unknown field"),
        (compiled.source.replacen("\"id\":1", "\"id\":1,\"id\":1", 1), "duplicate field"),
        (compiled.source.replacen("\"id\":1", "\"extra\":0,\"id\":1", 1), "unknown field"),
        (format!("\n{header}\n{body}"), "first line"),
        (format!("{header}\n{header}\n{body}"), "first line"),
        (compiled.source.replacen("n1, 1.0", "n1, 0.5", 1), "differs"),
    ] {
        let error = read_graph(&source).unwrap_err();
        assert!(error.contains(expected), "{error}");
        assert!(Program::compile(&source).is_err());
        assert!(crate::surface_shader::validate(&source).is_err());
    }
}

#[test]
fn connect_replaces_atomically_and_accepts_incomplete_drafts() {
    let mut graph = Graph::default();
    graph.nodes.extend([node(3, Kind::Color([0.1; 3])), node(4, Kind::AddRgb), node(5, Kind::Uv), node(6, Kind::AddRgb)]);
    assert!(!graph.connect(link(1, 2, 0)).unwrap());
    assert!(graph.connect(link(3, 2, 0)).unwrap());
    assert_eq!(graph.links, vec![link(3, 2, 0)]);
    let before = graph.clone();
    assert!(graph.connect(link(5, 2, 0)).unwrap_err().contains("Expected Rgb"));
    assert_eq!(graph, before);
    assert!(graph.connect(link(4, 2, 0)).unwrap());
    compile_error(&graph, "Connect A on Add RGB node 4");

    assert!(graph.connect(link(4, 6, 0)).unwrap());
    let before = graph.clone();
    assert!(graph.connect(link(6, 4, 0)).unwrap_err().contains("cycle"));
    assert_eq!(graph, before);
}

#[test]
fn verifies_the_entire_graph_including_unreachable_components() {
    let base = Graph::default();
    let mut graph = base.clone();
    graph.nodes.push(node(3, Kind::Tint));
    compile_error(&graph, "exactly one Tint");
    graph.nodes = vec![node(1, Kind::Uv)];
    compile_error(&graph, "exactly one Tint");
    for invalid_node in [
        node(1, Kind::Float(0.0)),
        node(0, Kind::Float(0.0)),
        Node { at: [f32::NAN, 0.0], ..node(3, Kind::Float(0.0)) },
        Node { at: [100001.0, 0.0], ..node(3, Kind::Float(0.0)) },
        node(3, Kind::Float(f32::INFINITY)),
        node(3, Kind::Color([f32::NAN, 0.0, 0.0])),
    ] {
        graph = base.clone();
        graph.nodes.push(invalid_node);
        compile_error(&graph, "node");
    }
    for (invalid_link, expected) in [
        (link(50, 2, 0), "Missing source"),
        (link(1, 50, 0), "Missing destination"),
        (link(1, 2, 1), "Unknown input"),
        (link(1, 2, 0), "Multiple links"),
        (link(2, 3, 0), "cannot feed"),
        (link(4, 3, 0), "cannot feed"),
    ] {
        graph = base.clone();
        graph.nodes.extend([node(3, Kind::AddRgb), node(4, Kind::Uv)]);
        graph.links.push(invalid_link);
        compile_error(&graph, expected);
    }
    graph = base;
    graph.nodes.extend([node(3, Kind::Add), node(4, Kind::Multiply)]);
    graph.links.extend([link(3, 4, 0), link(4, 3, 0)]);
    compile_error(&graph, "cycle");
    graph.nodes.extend((5..=513).map(|id| node(id, Kind::Uv)));
    compile_error(&graph, "at most 512 nodes");
}

#[test]
fn full_source_byte_budget_counts_bom_and_comment() {
    let compiled = compile_graph(&Graph::default()).unwrap();
    let (header, body) = compiled.source.split_once('\n').unwrap();
    let body = body.replace('\n', "\r\n");
    let spaces = " ".repeat(MAX_BYTES - header.len() - body.len() - "\u{feff}\r\n".len());
    let at_limit = format!("\u{feff}{header}{spaces}\r\n{body}");
    assert_eq!(at_limit.len(), MAX_BYTES);
    assert_eq!(read_graph(&at_limit).unwrap(), Some(Graph::default()));
    assert!(Program::compile(&at_limit).is_ok());
    let over_limit = format!("\u{feff}{header}{spaces} \r\n{body}");
    assert_eq!(over_limit.len(), MAX_BYTES + 1);
    assert!(read_graph(&over_limit).unwrap_err().contains("256 KiB"));
    assert!(Program::compile(&over_limit).is_err());
    assert!(crate::surface_shader::validate(&over_limit).is_err());
}

fn animated_pbr() -> Graph {
    Graph {
        nodes: vec![node(1, Kind::Sample(Slot::Albedo)), node(2, Kind::Pbr), node(3, Kind::Sample(Slot::Orm)), node(4, Kind::Channel(Channel::G)),
            node(5, Kind::Time), node(6, Kind::Sin), node(7, Kind::Vec2), node(8, Kind::Float(0.25))],
        links: vec![link(7, 1, 0), link(1, 2, 0), link(4, 2, 2), link(3, 4, 0), link(5, 6, 0), link(6, 7, 0), link(8, 7, 1)],
        ..Default::default()
    }
}

fn material_graph_math_fixture() -> Graph {
    Graph {
        nodes: vec![node(1, Kind::Uv), node(2, Kind::Float(2.0)), node(3, Kind::Float(0.25)), node(4, Kind::Vec2), node(5, Kind::Vec2),
            node(6, Kind::TilingAndOffset), node(7, Kind::Sample(Slot::Albedo)), node(8, Kind::Pbr), node(9, Kind::Subtract),
            node(10, Kind::OneMinus), node(11, Kind::Saturate)],
        links: vec![link(2, 4, 0), link(2, 4, 1), link(3, 5, 0), link(3, 5, 1), link(1, 6, 0), link(4, 6, 1), link(5, 6, 2),
            link(6, 7, 0), link(7, 8, 0), link(11, 8, 2), link(2, 9, 0), link(3, 9, 1), link(9, 10, 0), link(10, 11, 0)],
        ..Default::default()
    }
}

#[test]
fn material_graph_math_round_trips_typed_uv_and_scalar_expressions() {
    let graph = material_graph_math_fixture();
    let compiled = compile_graph(&graph).unwrap();
    assert!(compiled.source.starts_with("// me-surface-graph v2 "));
    let restored = read_graph(&compiled.source).unwrap().unwrap();
    assert_eq!(restored, graph);
    assert_eq!(compile_graph(&restored).unwrap().source, compiled.source);
    assert_eq!(Program::compile(&compiled.source).unwrap().key(), compiled.program.key());
    for line in ["let n6v = me_uv * n4v + n5v;", "let mg7_coords = n6v + vec2<f32>(0.0);", "let n9v = n2v - n3v;",
        "let n10v = 1.0f - n9v;", "let n11v = clamp(n10v, 0.0f, 1.0f);", "let me_roughness = clamp(n11v, 0.0, 1.0);"] {
        assert!(compiled.source.contains(line), "missing {line}");
    }
}

#[test]
fn material_graph_math_rejects_incompatible_wires_and_reports_disconnections() {
    let mut graph = material_graph_math_fixture();
    let original = graph.clone();
    for (edge, hint) in [(link(2, 6, 1), "Tiling on node 6. Expected Vec2"), (link(6, 10, 0), "Value on node 10. Expected Float"),
        (link(6, 6, 2), "cycle"), (link(3, 11, 1), "Unknown input 1")] {
        assert!(graph.connect(edge).unwrap_err().contains(hint));
        assert_eq!(graph, original);
    }
    for (to, input, hint) in [(6, 0, "Connect UV on UV Tiling and Offset node 6"), (6, 1, "Connect Tiling on UV Tiling and Offset node 6"),
        (6, 2, "Connect Offset on UV Tiling and Offset node 6"), (9, 1, "Connect B on Subtract node 9"),
        (10, 0, "Connect Value on One Minus node 10"), (11, 0, "Connect Value on Saturate node 11")] {
        let mut disconnected = graph.clone();
        disconnected.links.retain(|edge| edge.to != to || edge.input != input);
        compile_error(&disconnected, hint);
    }
}

#[test]
fn material_graph_math_keeps_saved_v2_bytes_and_ignores_unused_nodes_at_runtime() {
    const SAVED: &str = concat!(
        "// me-surface-graph v2 {\"nodes\":[{\"id\":1,\"at\":[40.0,72.0],\"kind\":{\"Color\":[0.2,0.55,0.9]}},{\"id\":2,\"at\":[300.0,72.0],\"kind\":\"Pbr\"}],\"links\":[{\"from\":1,\"to\":2,\"input\":0}]}\n",
        "@fragment fn fs_custom(@location(2) me_graph_v2_uv: vec2<f32>) -> @location(0) vec4<f32> {\n",
        "    let me_uv = me_graph_v2_uv + vec2<f32>(0.0);\n",
        "    let n1v = vec3<f32>(2e-1f, 5.5e-1f, 9e-1f);\n",
        "    let me_base = clamp(n1v, vec3<f32>(0.0), vec3<f32>(1.0));\n",
        "    return vec4<f32>(me_base, 1.0);\n}\n",
    );
    let mut graph = read_graph(SAVED).unwrap().unwrap();
    assert_eq!(compile_graph(&graph).unwrap().source, SAVED);
    let original = Program::compile(SAVED).unwrap();
    graph.nodes.extend([node(3, Kind::TilingAndOffset), node(4, Kind::OneMinus), node(5, Kind::Saturate), node(6, Kind::Subtract), node(7, Kind::ValueNoise), node(8, Kind::Fresnel)]);
    let draft = compile_graph(&graph).unwrap();
    assert_eq!(draft.source.split_once('\n').unwrap().1, SAVED.split_once('\n').unwrap().1);
    assert_eq!(draft.program.key(), original.key());
    assert_eq!(read_graph(&draft.source).unwrap(), Some(graph));
}

#[test]
fn material_graph_math_value_noise_round_trips_and_validates_ports() {
    let mut graph = Graph {
        nodes: vec![node(1, Kind::Uv), node(2, Kind::Float(4.0)), node(3, Kind::ValueNoise), node(4, Kind::Rgb), node(5, Kind::Tint)],
        links: vec![link(1, 3, 0), link(2, 3, 1), link(3, 4, 0), link(3, 4, 1), link(3, 4, 2), link(4, 5, 0)],
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    assert!(compiled.source.starts_with("// me-surface-graph v2 "));
    assert_eq!(read_graph(&compiled.source).unwrap(), Some(graph.clone()));
    assert_eq!(Program::compile(&compiled.source).unwrap().key(), compiled.program.key());
    for (edge, hint) in [(link(2, 3, 0), "UV on node 3. Expected Vec2"), (link(1, 3, 1), "Scale on node 3. Expected Float"),
        (link(3, 5, 0), "RGB on node 5. Expected Rgb"), (link(3, 3, 1), "cycle")] {
        assert!(graph.connect(edge).unwrap_err().contains(hint));
    }
    assert_eq!(read_graph(&compiled.source).unwrap(), Some(graph.clone()));
    for (input, name) in [(0, "UV"), (1, "Scale")] {
        let mut disconnected = graph.clone();
        disconnected.links.retain(|edge| edge.to != 3 || edge.input != input);
        compile_error(&disconnected, &format!("Connect {name} on Value Noise node 3"));
    }
}

#[test]
fn material_graph_fresnel_uses_optional_float_power_and_preserves_legacy_drafts() {
    let mut graph = Graph::default();
    let original = compile_graph(&graph).unwrap();
    graph.nodes.extend([node(3, Kind::Fresnel), node(4, Kind::Rgb), node(5, Kind::Float(2.0)), node(6, Kind::Uv)]);
    let draft = compile_graph(&graph).unwrap();
    assert_eq!(draft.source.split_once('\n').unwrap().1, original.source.split_once('\n').unwrap().1);
    assert_eq!(draft.program.key(), original.program.key());
    assert_eq!(read_graph(&draft.source).unwrap(), Some(graph.clone()));

    for edge in [link(3, 4, 0), link(3, 4, 1), link(3, 4, 2), link(4, 2, 0)] {
        assert!(graph.connect(edge).unwrap());
    }
    let default_power = compile_graph(&graph).unwrap();
    assert_ne!(default_power.program.key(), original.program.key());
    assert!(default_power.source.contains("pow(1.0 - clamp(me_normal_dot_view, 0.0, 1.0), max(1.0, 0.0001))"));
    assert!(graph.connect(link(6, 3, 0)).unwrap_err().contains("Power on node 3. Expected Float"));
    assert!(graph.connect(link(3, 2, 0)).unwrap_err().contains("Expected Rgb"));

    assert!(graph.connect(link(5, 3, 0)).unwrap());
    let powered = compile_graph(&graph).unwrap();
    assert_ne!(powered.program.key(), default_power.program.key());
    assert!(powered.source.contains("max(n5v, 0.0001)"));
    graph.links.sort_unstable_by_key(|edge| (edge.to, edge.input));
    assert_eq!(read_graph(&powered.source).unwrap(), Some(graph));
    assert_eq!(Program::compile(&powered.source).unwrap().key(), powered.program.key());
}

#[test]
fn v2_round_trip_keeps_bindings_and_distinguishes_the_same_handwritten_fragment() {
    let graph = animated_pbr();
    let compiled = compile_graph(&graph).unwrap();
    assert!(compiled.source.starts_with("// me-surface-graph v2 "));
    let windows = format!("\u{feff}{}", compiled.source.replace('\n', "\r\n"));
    let tagged = compiled.source.replace(UV, "me_graph_v2_1234567890abcdef_uv");
    for source in [&compiled.source, &windows, &tagged] {
        crate::surface_shader::validate(source).unwrap();
        let restored = read_graph(source).unwrap().unwrap();
        assert_eq!(restored, graph);
        assert_eq!(compile_graph(&restored).unwrap().source, compiled.source);
        let program = Program::compile(source).unwrap();
        assert_eq!(program.key(), compiled.program.key());
        let plan = program.graph().unwrap();
        assert!(plan.timed_uv_preview().unwrap().contains("me_preview_clock.x"));
        assert!(matches!(
            plan.output(),
            GraphOutput::Pbr {
                roughness: Some("me_roughness"),
                metallic: None,
                clearcoat: None,
                clearcoat_roughness: None,
                anisotropy: None,
                subsurface: None,
                ..
            }
        ));
    }
    let body = compiled.source.split_once('\n').unwrap().1;
    assert_eq!(read_graph(body).unwrap(), None);
    let manual = Program::compile(body).unwrap();
    assert!(manual.graph().is_none());
    assert_eq!(manual.hook(), compiled.program.hook());
    assert_ne!(manual.key(), compiled.program.key());
}

#[test]
fn v2_malformed_metadata_and_body_drift_fail_at_every_entry_point() {
    let source = compile_graph(&animated_pbr()).unwrap().source;
    let (header, body) = source.split_once('\n').unwrap();
    for bad in [
        source.replace(" v2 ", " v1 "), source.replace(" v2 ", " v9 "), source.replace("Orm", "Albedo"),
        source.replace("\"nodes\":", "\"extra\":0,\"nodes\":"), source.replace("\"id\":7", "\"id\":5"),
        source.replace("me_roughness", "manual"), source.replace(UV, "me_graph_v2_invalid_uv"),
        source.replace(UV, "me_graph_v2_1234567890abcdef_uv").replace("mg1_coords", "wrong"),
        format!("\n{source}"), format!("{header}\n{source}"), format!("{header}\n{body}// edited\n"),
    ] {
        assert_ne!(bad, source);
        assert!(read_graph(&bad).is_err(), "{bad}");
        assert!(crate::surface_shader::validate(&bad).is_err(), "{bad}");
        assert!(Program::compile(&bad).is_err(), "{bad}");
    }
}

#[test]
fn disconnected_v2_nodes_upgrade_only_the_header_until_they_are_connected() {
    let mut graph = Graph::default();
    let original = compile_graph(&graph).unwrap();
    graph.nodes.extend([node(3, Kind::Time), node(4, Kind::Sample(Slot::Orm)), node(5, Kind::Sin)]);
    let draft = compile_graph(&graph).unwrap();
    assert!(draft.source.starts_with("// me-surface-graph v2 "));
    assert_eq!(draft.source.split_once('\n').unwrap().1, original.source.split_once('\n').unwrap().1);
    assert_eq!(draft.program.key(), original.program.key());
    assert!(Program::compile(&draft.source).unwrap().graph().is_none());
    assert_eq!(read_graph(&draft.source).unwrap(), Some(graph.clone()));
    graph.connect(link(4, 2, 0)).unwrap();
    let linked = compile_graph(&graph).unwrap();
    assert_ne!(linked.program.key(), original.program.key());
    assert!(linked.program.graph().unwrap().timed_uv_preview().is_none());
    graph.nodes.truncate(2);
    graph.links = Graph::default().links;
    assert_eq!(compile_graph(&graph).unwrap().source, original.source);
}

#[test]
fn v2_order_and_layout_are_inert_but_channel_and_slot_changes_invalidate_the_cache() {
    let mut graph = animated_pbr();
    let original = compile_graph(&graph).unwrap();
    graph.nodes.reverse();
    graph.links.reverse();
    assert_eq!(compile_graph(&graph).unwrap().source, original.source);
    graph.nodes[0].at = [20.0, 10.0];
    graph.nodes.push(node(9, Kind::Sample(Slot::Emissive)));
    let moved = compile_graph(&graph).unwrap();
    assert_ne!(moved.source, original.source);
    assert_eq!(moved.program.key(), original.program.key());
    graph.connect(link(9, 2, 0)).unwrap();
    let slot = compile_graph(&graph).unwrap();
    assert_ne!(slot.program.key(), original.program.key());
    assert!(slot.program.graph().unwrap().timed_uv_preview().is_none());
    graph.connect(link(4, 2, 1)).unwrap();
    let channel = compile_graph(&graph).unwrap();
    assert_ne!(channel.program.key(), slot.program.key());
    assert!(matches!(channel.program.graph().unwrap().output(), GraphOutput::Pbr { metallic: Some(_), roughness: Some(_), .. }));
}

#[test]
fn v2_checks_optional_ports_and_rejects_invalid_drafts_atomically() {
    let mut graph = animated_pbr();
    let before = graph.clone();
    for bad in [link(5, 2, 0), link(1, 2, 6), link(1, 2, 10), link(5, 1, 0), link(3, 2, 1), link(6, 6, 0), link(99, 7, 0)] {
        assert!(graph.connect(bad).is_err());
        assert_eq!(graph, before);
    }
    graph.nodes.push(node(9, Kind::Tint));
    compile_error(&graph, "exactly one Tint or PBR");
    graph.nodes.pop();
    graph.links.retain(|edge| edge.to != 2);
    compile_error(&graph, "Base Color");
    graph.connect(link(3, 2, 0)).unwrap();
    let compiled = compile_graph(&graph).unwrap();
    assert!(!compiled.source.contains("mg5_seconds"));
    assert!(compiled.source.contains("mg3_coords = me_uv"));
}

#[test]
fn mounted_shader_with_binary_metadata_rebuilds_the_same_plan_and_rejects_edited_wgsl() {
    use crate::{AssetMeta, ImporterKind, surface_shader::Index};
    use me_platform::{MemoryMount, Vfs};
    use std::sync::Arc;
    let path = "assets/materials/scroll.wgsl";
    let sidecar = format!("{path}.meta");
    let meta = AssetMeta::for_path(path, ImporterKind::Shader);
    let compiled = compile_graph(&animated_pbr()).unwrap();
    let mount = Arc::new(MemoryMount::new());
    mount.insert(path, compiled.source.as_bytes().to_vec()).unwrap();
    mount.insert(&sidecar, meta.encode_bin().unwrap()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let index = Index::from_vfs(&vfs, [path, &sidecar]).unwrap();
    let loaded = index.resolve(Some(meta.guid), "assets/old.wgsl").unwrap();
    assert_eq!(loaded.bytes, compiled.source.as_bytes());
    assert_eq!(loaded.program.key(), compiled.program.key());
    assert!(loaded.program.graph().unwrap().timed_uv_preview().is_some());
    mount.insert(path, compiled.source.replace("me_roughness", "manual").into_bytes()).unwrap();
    let error = index.resolve(None, path).err().expect("edited shader accepted");
    assert!(error.contains(path) && error.contains("differs"), "{error}");
}

#[test]
fn dynamic_graph_enforces_the_naga_expression_budget() {
    let mut graph = Graph {
        nodes: vec![node(1, Kind::Uv), node(2, Kind::Float(2.0)), node(3, Kind::Rgb), node(4, Kind::Tint)],
        links: Vec::new(),
        ..Default::default()
    };
    let mut prev = 2;
    for id in 5..150 {
        graph.nodes.push(node(id, Kind::ValueNoise));
        graph.links.extend([link(1, id, 0), link(prev, id, 1)]);
        prev = id;
    }
    graph.links.extend([link(prev, 3, 0), link(prev, 3, 1), link(prev, 3, 2), link(3, 4, 0)]);
    compile_error(&graph, "4096 scalar/vector expressions");
}

#[test]
fn render_state_omits_default_round_trips_and_salts_program_keys() {
    let default_graph = Graph::default();
    let default_compiled = compile_graph(&default_graph).unwrap();
    assert!(!default_compiled.source.contains("render_state"));
    assert_eq!(default_compiled.program.render_state(), RenderState::default());

    let states = [
        RenderState { blend: BlendMode::AlphaBlend, depth_write: false, ..Default::default() },
        RenderState { blend: BlendMode::Additive, depth_write: false, ..Default::default() },
        RenderState { blend: BlendMode::Multiply, depth_write: false, ..Default::default() },
        RenderState { cull: CullMode::Front, ..Default::default() },
        RenderState { cull: CullMode::None, ..Default::default() },
        RenderState { depth_write: false, ..Default::default() },
        RenderState { alpha_cutoff: 0.5, ..Default::default() },
    ];
    let mut keys = BTreeSet::from([default_compiled.program.key()]);
    for state in states {
        let graph = Graph { render_state: state.clone(), ..default_graph.clone() };
        let compiled = compile_graph(&graph).unwrap();
        assert!(compiled.source.contains("\"render_state\""));
        assert_eq!(compiled.program.render_state(), state);
        assert_eq!(read_graph(&compiled.source).unwrap(), Some(graph));
        let recompiled = Program::compile(&compiled.source).unwrap();
        assert_eq!(recompiled.render_state(), state);
        assert_eq!(recompiled.key(), compiled.program.key());
        assert!(keys.insert(compiled.program.key()), "collision for {state:?}");
    }

    let neg_zero = Graph { render_state: RenderState { alpha_cutoff: -0.0, ..Default::default() }, ..default_graph.clone() };
    let neg_compiled = compile_graph(&neg_zero).unwrap();
    assert!(!neg_compiled.source.contains("render_state"));
    assert_eq!(neg_compiled.program.key(), default_compiled.program.key());

    for bad_cutoff in [-0.01, 1.01, f32::NAN, f32::INFINITY] {
        let bad = Graph { render_state: RenderState { alpha_cutoff: bad_cutoff, ..Default::default() }, ..default_graph.clone() };
        compile_error(&bad, "alpha cutoff");
    }

    let bad_json = default_compiled.source.replacen("\"nodes\":", "\"render_state\":{\"unknown\":1},\"nodes\":", 1);
    assert!(read_graph(&bad_json).unwrap_err().contains("unknown field"));
    let bad_cutoff_json = default_compiled.source.replacen("\"nodes\":", "\"render_state\":{\"alpha_cutoff\":1.5},\"nodes\":", 1);
    assert!(read_graph(&bad_cutoff_json).unwrap_err().contains("alpha cutoff"));
}

#[test]
fn render_state_works_with_v2_pbr_graphs_and_legacy_headers() {
    let mut graph = animated_pbr();
    let legacy = compile_graph(&graph).unwrap();
    assert!(!legacy.source.contains("render_state"));
    assert_eq!(read_graph(&legacy.source).unwrap().unwrap().render_state, RenderState::default());

    graph.render_state = RenderState { blend: BlendMode::AlphaBlend, cull: CullMode::None, depth_write: false, alpha_cutoff: 0.25, ..Default::default() };
    let compiled = compile_graph(&graph).unwrap();
    assert!(compiled.source.starts_with("// me-surface-graph v2 "));
    assert_ne!(compiled.program.key(), legacy.program.key());
    assert_eq!(read_graph(&compiled.source).unwrap(), Some(graph.clone()));
    assert_eq!(Program::compile(&compiled.source).unwrap().render_state(), graph.render_state);
}

#[test]
fn pbr_advanced_ports_compile_clamp_and_round_trip() {
    let graph = Graph {
        nodes: vec![
            node(1, Kind::Color([0.8, 0.2, 0.1])),
            node(2, Kind::Float(0.9)),
            node(3, Kind::Float(0.15)),
            node(4, Kind::Float(-0.75)),
            node(5, Kind::Float(0.4)),
            node(6, Kind::Pbr),
        ],
        links: vec![
            link(1, 6, 0),
            link(2, 6, 6),
            link(3, 6, 7),
            link(4, 6, 8),
            link(5, 6, 9),
        ],
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    assert!(compiled.source.starts_with("// me-surface-graph v2 "));
    let restored = read_graph(&compiled.source).unwrap().unwrap();
    assert_eq!(restored, graph);
    let program = Program::compile(&compiled.source).unwrap();
    assert_eq!(program.key(), compiled.program.key());
    assert_eq!(
        program.graph().unwrap().output(),
        GraphOutput::Pbr {
            base: "me_base",
            metallic: None,
            roughness: None,
            normal: None,
            emission: None,
            occlusion: None,
            clearcoat: Some("me_clearcoat"),
            clearcoat_roughness: Some("me_clearcoat_roughness"),
            anisotropy: Some("me_anisotropy"),
            subsurface: Some("me_subsurface"),
            alpha: None,
            alpha_clip: None,
            specular: None,
            anisotropy_rotation: None,
            subsurface_color: None,
        }
    );
    for line in [
        "let n4v = -7.5e-1f;",
        "let me_clearcoat = clamp(n2v, 0.0, 1.0);",
        "let me_clearcoat_roughness = clamp(n3v, 0.04, 1.0);",
        "let me_anisotropy = clamp(n4v, -1.0, 1.0);",
        "let me_subsurface = clamp(n5v, 0.0, 1.0);",
    ] {
        assert!(compiled.source.contains(line), "missing {line} in:\n{}", compiled.source);
    }
    assert_eq!(Kind::Pbr.inputs().len(), 16);
    assert!((6..=15).all(|i| !Kind::Pbr.required(i)));
}
