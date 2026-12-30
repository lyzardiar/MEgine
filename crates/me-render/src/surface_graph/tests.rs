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
    Graph { nodes, links }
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
