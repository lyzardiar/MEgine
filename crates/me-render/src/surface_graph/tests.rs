use super::*;
use crate::pbr_resources::pbr_forward_with_surface;
use me_asset::surface_shader::{Program, graph::{Channel, Graph, Kind, Link, Node, compile_graph}};
use me_gpu::wgpu::{self, naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}}};

fn node(id: u32, kind: Kind, x: u16, y: u16) -> Node { Node { id, at: [x.into(), y.into()], kind } }
fn link(from: u32, to: u32, input: u8) -> Link { Link { from, to, input } }

// Animated UVs drive the base map. One packed sample feeds the three scalar PBR channels.
fn scrolling_pbr() -> Graph {
    use Kind::{Pbr, Sample, Sin, Time, Vec2};
    let nodes = vec![
        node(1, Sample(Slot::Albedo), 824, 28), node(2, Pbr, 1040, 166), node(3, Sample(Slot::Normal), 824, 298),
        node(4, Sample(Slot::Orm), 624, 298), node(5, Sample(Slot::Emissive), 824, 388),
        node(6, Kind::Channel(Channel::R), 824, 478), node(7, Kind::Channel(Channel::G), 824, 208), node(8, Kind::Channel(Channel::B), 824, 118),
        node(9, Time, 24, 122), node(10, Sin, 224, 122), node(11, Kind::Uv, 24, 28), node(12, Kind::U, 224, 28),
        node(13, Kind::V, 224, 216), node(14, Kind::Add, 424, 28), node(15, Vec2, 624, 136),
    ];
    let links = vec![
        link(1, 2, 0), link(8, 2, 1), link(7, 2, 2), link(3, 2, 3), link(5, 2, 4), link(6, 2, 5),
        link(4, 6, 0), link(4, 7, 0), link(4, 8, 0), link(9, 10, 0), link(11, 12, 0), link(11, 13, 0),
        link(12, 14, 0), link(10, 14, 1), link(14, 15, 0), link(13, 15, 1), link(15, 1, 0),
    ];
    Graph { nodes, links, ..Default::default() }
}

fn validate(source: &str) {
    let module = wgsl::parse_str(source).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
}

#[test]
fn surface_graph_binds_material_slots_and_time_on_both_forward_backends() {
    let source = compile_graph(&scrolling_pbr()).unwrap().source;
    let program = Program::compile(&source).unwrap();
    assert!(!source.contains("@group"));
    let graph = program.graph().unwrap();
    let timed = graph.timed_uv_preview().unwrap();
    assert!(timed.contains("me_preview_clock.x"));
    validate(&timed);
    let runtime = forward_hook(graph, false);
    assert!(runtime.contains("globals.surface_time"));
    assert!(runtime.contains("dpdx(mg1_coords)") && runtime.contains("dpdy(mg1_coords)"));
    for (slot, layer) in [("albedo", "mr_model.w"), ("normal", "emissive.w"), ("orm", "tex_extra.x"), ("emissive", "tex_extra.y")] {
        let sample = format!("textureSampleGrad({slot}_array,");
        assert_eq!(runtime.matches(&sample).count(), 1);
        assert!(runtime.lines().any(|line| line.contains(&sample) && line.contains(&format!("me_obj.{layer}"))));
    }
    assert!(runtime.contains("SurfaceChannels(me_base, true, me_metallic, me_roughness, me_normal, me_emission, me_occlusion)"));
    let preview = forward_hook(graph, true);
    assert!(!preview.contains("textureSampleGrad"));
    assert!(preview.contains("globals.surface_time"));
    for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
        for preview in [true, false] { validate(&pbr_forward_with_surface(backend, &program, preview)); }
    }
}

#[test]
fn surface_graph_constant_outputs_inherit_defaults_and_reject_manual_lookalikes() {
    let mut graph = Graph::default();
    assert!(compile_graph(&graph).unwrap().program.graph().is_none());
    graph.nodes[1].kind = Kind::Pbr;
    graph.nodes.push(node(3, Kind::Float(0.5), 40, 168));
    graph.connect(link(3, 2, 2)).unwrap();
    let compiled = compile_graph(&graph).unwrap();
    let program = &compiled.program;
    let hook = forward_hook(program.graph().unwrap(), false);
    assert!(hook.contains("SurfaceChannels(me_base, true, -1.0, me_roughness, vec3<f32>(-1.0), vec3<f32>(-1.0), -1.0)"));
    validate(&pbr_forward_with_surface(wgpu::Backend::Gl, program, false));
    let manual = Program::compile(compiled.source.split_once('\n').unwrap().1).unwrap();
    assert_ne!(program.key(), manual.key());
    assert!(manual.graph().is_none());
    let tint = pbr_forward_with_surface(wgpu::Backend::Gl, &manual, false);
    assert!(tint.contains("return tint_channels(me_surface_tint(uv).rgb)"));
    validate(&tint);
    graph.nodes[1].kind = Kind::Tint;
    graph.links.retain(|link| link.input == 0);
    graph.nodes[0].kind = Kind::Sample(Slot::Normal);
    let program = compile_graph(&graph).unwrap().program;
    let hook = forward_hook(program.graph().unwrap(), false);
    assert!(hook.contains("return tint_channels(me_tint)") && hook.contains("normal_array"));
    validate(&pbr_forward_with_surface(wgpu::Backend::Vulkan, &program, false));
}

#[test]
fn material_graph_math_uses_the_same_transformed_uv_and_pbr_values_in_preview_and_runtime() {
    let mut graph = scrolling_pbr();
    graph.nodes.extend([node(16, Kind::Float(2.0), 0, 0), node(17, Kind::Float(0.125), 0, 0), node(18, Kind::Vec2, 0, 0),
        node(19, Kind::Vec2, 0, 0), node(20, Kind::TilingAndOffset, 0, 0), node(21, Kind::Subtract, 0, 0),
        node(22, Kind::OneMinus, 0, 0), node(23, Kind::Saturate, 0, 0)]);
    for edge in [link(16, 18, 0), link(16, 18, 1), link(17, 19, 0), link(17, 19, 1), link(15, 20, 0), link(18, 20, 1), link(19, 20, 2),
        link(20, 1, 0), link(8, 21, 0), link(7, 21, 1), link(21, 22, 0), link(22, 23, 0), link(23, 2, 2)] {
        assert!(graph.connect(edge).unwrap());
    }
    let source = compile_graph(&graph).unwrap().source;
    let program = Program::compile(&source).unwrap();
    let graph = program.graph().unwrap();
    let uv = graph.timed_uv_preview().unwrap();
    let preview = forward_hook(graph, true);
    let runtime = forward_hook(graph, false);
    for shader in [&uv, &preview, &runtime] {
        for expression in ["n20v = n15v * n18v + n19v", "mg1_coords = n20v", "n21v = n8v - n7v", "n22v = 1.0f - n21v",
            "n23v = clamp(n22v, 0.0f, 1.0f)", "me_roughness = clamp(n23v, 0.0, 1.0)"] {
            assert!(shader.contains(expression), "missing {expression}");
        }
    }
    assert!(runtime.contains("textureSampleGrad(albedo_array, mat_sampler, mg1_coords"));
    assert!(preview.contains("fract(mg1_coords.x * 4.0)"));
    validate(&uv);
    for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
        for preview in [true, false] { validate(&pbr_forward_with_surface(backend, &program, preview)); }
    }
}

#[test]
fn material_graph_math_value_noise_uses_shared_wgsl_in_every_preview_and_backend() {
    let mut graph = scrolling_pbr();
    graph.nodes.push(node(16, Kind::ValueNoise, 824, 578));
    for edge in [link(15, 16, 0), link(9, 16, 1), link(16, 2, 2)] {
        assert!(graph.connect(edge).unwrap());
    }
    let compiled = compile_graph(&graph).unwrap();
    let program = &compiled.program;
    let graph = program.graph().unwrap();
    let timed = graph.timed_uv_preview().unwrap();
    let expected = |source: &str| source.lines().filter(|line| line.contains("mg16_")).collect::<Vec<_>>().join("\n");
    let noise = expected(&compiled.source);
    assert!(noise.contains("clamp(n15v * mg9_seconds") && noise.contains("smoothstep") && noise.contains("mix(mix("));
    assert_eq!(expected(&timed), noise);
    validate(&timed);
    for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
        for preview in [true, false] {
            let source = pbr_forward_with_surface(backend, program, preview);
            assert_eq!(expected(&source), noise);
            assert!(source.contains("me_roughness = clamp(n16v"));
            validate(&source);
        }
    }
}

#[test]
fn material_graph_fresnel_uses_preview_reference_and_forward_view_angle() {
    let graph = Graph {
        nodes: vec![node(1, Kind::Time, 0, 0), node(2, Kind::Fresnel, 200, 0), node(3, Kind::Rgb, 400, 0), node(4, Kind::Pbr, 600, 0)],
        links: vec![link(1, 2, 0), link(2, 3, 0), link(2, 3, 1), link(2, 3, 2), link(3, 4, 0)],
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    let program = &compiled.program;
    let timed = program.graph().unwrap().timed_uv_preview().unwrap();
    let power = "pow(1.0 - clamp(me_normal_dot_view, 0.0, 1.0), max(mg1_seconds, 0.0001))";
    for source in [&compiled.source, &timed] {
        assert!(source.contains("let me_normal_dot_view = sqrt(max(1.0 - dot(me_uv"));
        assert!(source.contains(power));
        validate(source);
    }
    assert!(timed.contains("let mg1_seconds = me_preview_clock.x;"));
    for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
        for preview in [true, false] {
            let source = pbr_forward_with_surface(backend, program, preview);
            assert!(source.contains("let me_normal_dot_view = normal_dot_view;"));
            assert!(source.contains("me_surface_graph(in.uv, obj, dot(graph_normal, v))"));
            assert!(source.contains(power));
            validate(&source);
        }
    }
}
