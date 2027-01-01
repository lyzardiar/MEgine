use super::*;
use me_asset::surface_shader::Program;
use std::sync::Arc;

#[test]
fn surface_graph_samples_bound_layers_and_updates_time_without_replacing_the_program() {
    use me_asset::surface_shader::graph::{Graph, Kind, Link, Node, Slot, compile_graph};
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    renderer.configure_textures_for_scene([1; 4], (4, 4, 4, 4));
    let green = renderer.upload_albedo_rgba(1, 1, &[0, 255, 0, 255]);
    let red = renderer.upload_emissive_rgba(1, 1, &[255, 0, 0, 255]);
    assert!(green > 0 && red > 0);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 1.0, 1.5);
    scene.dir_light = None;
    scene.point_lights.clear();
    scene.env.ssao_enabled = false;
    let draw = &mut scene.draws[0];
    draw.mesh_id = 0;
    draw.entity = me_ecs::World::new().spawn_empty().id();
    draw.model = Mat4::from_translation(Vec3::new(0.0, 0.0, -3.0));
    draw.base_color = [1.0, 0.0, 0.0, 1.0];
    draw.metallic_roughness_model = [0.0, 0.5, 2.0, green as f32];
    draw.emissive = [0.0; 4];
    draw.tex_extra[1] = red as f32;
    let nodes = [Kind::Sample(Slot::Albedo), Kind::Time, Kind::Scale, Kind::Sample(Slot::Emissive), Kind::Pbr]
        .into_iter().enumerate().map(|(i, kind)| Node { id: i as u32 + 1, at: [0.0; 2], kind }).collect();
    let links = [(1, 3, 0), (2, 3, 1), (3, 5, 0), (4, 5, 4)].into_iter().map(|(from, to, input)| Link { from, to, input }).collect();
    let source = compile_graph(&Graph { nodes, links, ..Default::default() }).unwrap().source;
    let program = Arc::new(Program::compile(&source).unwrap());
    scene.surface_shaders = Some(Arc::new(crate::extract::SurfaceShaderAssignments::from([(draw.entity, program.clone())])));
    let mut sample = |seconds, scale| {
        scene.surface_time = seconds;
        scene.env.emissive_scale = scale;
        renderer.render_urp_frame(&scene, FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format }, None, None).unwrap().unwrap();
        let pixels = output.readback_rgba8(&gpu).unwrap();
        let center = ((SIZE[0] * (SIZE[1] / 2) + SIZE[0] / 2) * 4) as usize;
        [pixels[center], pixels[center + 1], pixels[center + 2]]
    };
    let emission = sample(0.0, 1.0);
    let albedo = sample(1.0, 0.0);
    assert!(emission[0] > emission[1].saturating_add(32), "{emission:?}");
    assert!(albedo[1] > albedo[0].saturating_add(32), "{albedo:?}");
    assert_eq!(sample(f32::NAN, 1.0), emission);
    assert_eq!(sample(1.0, 0.0), albedo);
}

#[test]
fn material_graph_fresnel_shades_mesh_view_angle_in_perspective_and_orthographic_cameras() {
    use crate::{DebugViewMode, pipeline_asset::AntiAliasingMode};
    use me_asset::surface_shader::graph::{Graph, Kind, Link, Node, compile_graph};
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let nodes = [Kind::Fresnel, Kind::Rgb, Kind::Pbr].into_iter().enumerate().map(|(i, kind)| Node { id: i as u32 + 1, at: [0.0; 2], kind }).collect();
    let links = [(1, 2, 0), (1, 2, 1), (1, 2, 2), (2, 3, 0)].into_iter().map(|(from, to, input)| Link { from, to, input }).collect();
    let program = Arc::new(compile_graph(&Graph { nodes, links, ..Default::default() }).unwrap().program);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.debug_mode = DebugViewMode::Albedo;
    scene.dir_light = None;
    scene.point_lights.clear();
    scene.pipeline.cas_sharpness = 0.0;
    scene.env.ssao_enabled = false;
    scene.env.tone_mapping = false;
    scene.env.background_enabled = false;
    let draw = &mut scene.draws[0];
    draw.mesh_id = 5;
    draw.entity = me_ecs::World::new().spawn_empty().id();
    draw.dynamic_occlusion = false;
    draw.tex_extra[3] = 1.0; // Double-sided.
    scene.surface_shaders = Some(Arc::new(crate::extract::SurfaceShaderAssignments::from([(draw.entity, program)])));
    let center = ((SIZE[0] * (SIZE[1] / 2) + SIZE[0] / 2) * 4) as usize;
    let mut render = |scene: &mut ExtractedScene, angle: f32| {
        scene.draws[0].model = Mat4::from_translation(Vec3::NEG_Z * 3.0) * Mat4::from_rotation_y(angle);
        renderer.render_urp_frame(scene, FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format }, None, None).unwrap().unwrap();
        let pixels = output.readback_rgba8(&gpu).unwrap();
        <[u8; 4]>::try_from(&pixels[center..center + 4]).unwrap()
    };
    for camera in [
        crate::ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 40.0, 1.5, 0.05, 20.0),
        crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 1.0, 1.5),
    ] {
        scene.camera = camera;
        scene.camera.clear_color = [1.0, 0.0, 0.0, 1.0];
        for aa in [AntiAliasingMode::Disabled, AntiAliasingMode::Msaa4x] {
            if aa == AntiAliasingMode::Msaa4x && (!gpu.caps.supports_msaa_4x || gpu.caps.is_software) { continue; }
            scene.pipeline.anti_aliasing = aa;
            let front = render(&mut scene, 0.0);
            let angled = render(&mut scene, std::f32::consts::FRAC_PI_3);
            let back = render(&mut scene, std::f32::consts::PI);
            assert!(front[..3].iter().all(|&value| value <= 8), "{front:?}");
            assert!(angled[..3].iter().all(|&value| (64..=224).contains(&value)), "{angled:?}");
            assert!(back[..3].iter().all(|&value| value <= 8), "{back:?}");
        }
    }
}

#[test]
fn custom_surface_variants_render_distinct_tints_and_restore_builtin() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 1.0, 1.5);
    scene.dir_light = None;
    scene.point_lights.clear();
    scene.env.ssao_enabled = false;
    let mut world = me_ecs::World::new();
    let mut draw = scene.draws[0].clone();
    draw.mesh_id = 0;
    draw.base_color = [1.0; 4];
    draw.metallic_roughness_model = [0.0, 0.5, 2.0, 0.0];
    draw.emissive = [0.0; 4];
    draw.tex_extra[2] = 0.5;
    scene.draws = [-0.65, 0.65].map(|x| {
        draw.entity = world.spawn_empty().id();
        draw.model = Mat4::from_translation(Vec3::new(x, 0.0, -3.0)) * Mat4::from_scale(Vec3::splat(0.65));
        draw.clone()
    }).into();
    let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
        renderer.render_urp_frame(scene, FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format }, None, None).unwrap().unwrap();
        output.readback_rgba8(&gpu).unwrap()
    };
    let builtin = render(&mut renderer, &scene);
    scene.surface_shaders = Some(Arc::new(scene.draws.iter().zip(["1.0, 0.0, 0.0", "0.0, 1.0, 0.0"]).map(|(draw, rgb)| {
        let source = format!("@fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> {{ return vec4<f32>({rgb}, 0.0); }}");
        (draw.entity, Arc::new(Program::compile(&source).unwrap()))
    }).collect()));
    let tinted = render(&mut renderer, &scene);
    let pixel = |x: u32, channel: u32| tinted[((SIZE[0] * (SIZE[1] / 2) + x) * 4 + channel) as usize];
    assert!(pixel(27, 0) > pixel(27, 1).saturating_add(32));
    assert!(pixel(69, 1) > pixel(69, 0).saturating_add(32));
    scene.surface_shaders = None;
    assert_eq!(render(&mut renderer, &scene), builtin);
}

#[test]
#[ignore = "requires a hardware GPU for URP pixel readback"]
fn surface_graph_four_slots_six_channels_follow_gpu_time() {
    use crate::{DebugViewMode, pipeline_asset::AntiAliasingMode};
    use me_asset::surface_shader::graph::{Channel, Graph, Kind, Link, Node, Slot, compile_graph};
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).expect("headless device");
    println!("adapter={:?} backend={:?} software={}", gpu.caps.adapter_name, gpu.caps.backend, gpu.caps.is_software);
    assert!(!gpu.caps.is_software, "the replay requires a hardware adapter");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    renderer.configure_textures_for_scene([6; 4], (4, 4, 4, 4));
    // Time supplies U at the center of either atlas half. Flat layers drive the built-in reference.
    // The ORM fixture supplies occlusion, roughness and metallic in distinct R/G/B values.
    let colors = [
        [[182, 80, 47, 255], [37, 190, 132, 255]],
        [[157, 119, 250, 255], [86, 156, 248, 255]],
        [[72, 196, 26, 255], [216, 61, 183, 255]],
        [[13, 12, 108, 255], [107, 28, 10, 255]],
    ];
    let upload: [fn(&mut SceneRenderer, u32, u32, &[u8]) -> u32; 4] = [
        SceneRenderer::upload_albedo_rgba, SceneRenderer::upload_normal_rgba, SceneRenderer::upload_orm_rgba, SceneRenderer::upload_emissive_rgba,
    ];
    let atlas_layers: [u32; 4] = std::array::from_fn(|slot| {
        // Distinct indices reveal swapped object fields even when every texture is present.
        for _ in 0..slot { assert_ne!(upload[slot](&mut renderer, 4, 4, &[128; 64]), 0); }
        let [left, right] = colors[slot];
        let row = [left, left, right, right].concat();
        let layer = upload[slot](&mut renderer, 4, 4, &row.repeat(4));
        assert_ne!(layer, 0);
        layer
    });
    assert!(atlas_layers.windows(2).all(|pair| pair[0] < pair[1]), "atlas layers must distinguish the four object bindings");
    let references: [[u32; 4]; 2] = std::array::from_fn(|phase| std::array::from_fn(|slot| {
        let layer = upload[slot](&mut renderer, 4, 4, &colors[slot][phase].repeat(16));
        assert_ne!(layer, 0);
        layer
    }));
    let kinds = [
        Kind::Time, Kind::Float(0.5), Kind::Vec2, Kind::Sample(Slot::Albedo), Kind::Sample(Slot::Normal),
        Kind::Sample(Slot::Orm), Kind::Sample(Slot::Emissive), Kind::Channel(Channel::R), Kind::Channel(Channel::G), Kind::Channel(Channel::B), Kind::Pbr,
    ];
    let nodes = kinds.into_iter().enumerate().map(|(i, kind)| Node { id: i as u32 + 1, at: [0.0; 2], kind }).collect();
    let links = [
        (1, 3, 0), (2, 3, 1), (3, 4, 0), (3, 5, 0), (3, 6, 0), (3, 7, 0), (6, 8, 0), (6, 9, 0), (6, 10, 0),
        (4, 11, 0), (10, 11, 1), (9, 11, 2), (5, 11, 3), (7, 11, 4), (8, 11, 5),
    ].into_iter().map(|(from, to, input)| Link { from, to, input }).collect();
    let source = compile_graph(&Graph { nodes, links, ..Default::default() }).unwrap().source;
    let program = Arc::new(Program::compile(&source).unwrap());
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 1.0, 1.5);
    scene.dir_light = Some(ExtractedDirLight { direction: Vec3::new(-0.35, -0.25, -1.0).normalize(), color: Vec3::ONE, intensity: 1.4, cast_shadows: false, ..Default::default() });
    scene.point_lights.clear();
    scene.pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    scene.pipeline.cas_sharpness = 0.0;
    scene.env.ssao_enabled = false;
    scene.env.ambient_intensity = 1.0;
    scene.env.ibl_intensity = 1.0;
    scene.env.emissive_scale = 1.0;
    let mut draw = scene.draws[0].clone();
    draw.mesh_id = 5; // Camera-facing quad with UVs across the texture.
    draw.entity = me_ecs::World::new().spawn_empty().id();
    draw.dynamic_occlusion = false;
    draw.model = Mat4::from_translation(Vec3::new(0.0, 0.0, -3.0));
    draw.render_flags = [0.0, 1.0, 0.0, 0.0];
    let bind = |[albedo, normal, orm, emissive]: [u32; 4], graph: bool| {
        let mut draw = draw.clone();
        draw.base_color = if graph { [0.2, 0.4, 0.8, 1.0] } else { [1.0; 4] };
        draw.metallic_roughness_model = if graph { [0.05, 0.95, 0.0, albedo as f32] } else { [1.0, 1.0, 0.0, albedo as f32] };
        let emission = if graph { 0.0 } else { 1.0 };
        draw.emissive = [emission, emission, emission, normal as f32];
        draw.tex_extra = [orm as f32, emissive as f32, 0.0, 0.0];
        draw
    };
    let assignment = Arc::new(crate::extract::SurfaceShaderAssignments::from([(draw.entity, program.clone())]));
    let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
        renderer.render_urp_frame(scene, FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format }, None, None).unwrap().unwrap();
        output.readback_rgba8(&gpu).unwrap()
    };
    let center = ((SIZE[0] * (SIZE[1] / 2) + SIZE[0] / 2) * 4) as usize;
    let max_delta = |actual: &[u8], expected: &[u8]| {
        assert_eq!(actual.len(), expected.len());
        actual.iter().zip(expected).map(|(&a, &b)| a.abs_diff(b)).max().unwrap()
    };
    let mut first_lit = None;
    for (step, (seconds, phase)) in [(0.25, 0), (0.75, 1), (0.25, 0)].into_iter().enumerate() {
        scene.surface_time = seconds;
        for view in [DebugViewMode::Albedo, DebugViewMode::Normal, DebugViewMode::Lit] {
            scene.debug_mode = view;
            scene.surface_shaders = None;
            scene.draws[0] = bind(references[phase], false);
            let expected = render(&mut renderer, &scene);
            scene.surface_shaders = Some(assignment.clone());
            scene.draws[0] = bind(atlas_layers, true);
            let actual = render(&mut renderer, &scene);
            let delta = max_delta(&actual, &expected);
            println!("step={step} seconds={seconds} view={view:?} graph={:?} reference={:?} max_delta={delta}", &actual[center..center + 4], &expected[center..center + 4]);
            assert!(delta <= 3, "the {view:?} graph draw differs from the built-in reference at {seconds}s");
            if view == DebugViewMode::Lit {
                match (step, &first_lit) {
                    (0, _) => first_lit = Some(actual),
                    (1, Some(previous)) => assert!(max_delta(&actual[center..center + 3], &previous[center..center + 3]) >= 20, "the time change must affect the lit center"),
                    (2, Some(previous)) => assert_eq!(max_delta(&actual, previous), 0, "returning to the first time must restore the lit frame byte for byte"),
                    _ => unreachable!(),
                }
            }
        }
    }
}

#[test]
fn debug_view_pbr_channels_and_v4_property_block_render_without_errors() {
    use crate::{DebugViewMode, MaterialPreviewOptions, MaterialPropertyBlock, PreviewLightPreset};
    use me_asset::surface_shader::{GraphProperty, GraphPropertyKind, PropertyId, graph::{Graph, Kind, Link, Node, compile_graph}};

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut world = me_ecs::World::new();
    let entity = world.spawn_empty().id();

    let graph = Graph {
        nodes: vec![
            Node { id: 1, at: [0.0; 2], kind: Kind::Property("Tint".into()) },
            Node { id: 2, at: [0.0; 2], kind: Kind::Property("Rough".into()) },
            Node { id: 3, at: [0.0; 2], kind: Kind::Float(0.25) },
            Node { id: 4, at: [0.0; 2], kind: Kind::Color([0.0, 0.0, 1.0]) },
            Node { id: 5, at: [0.0; 2], kind: Kind::Pbr },
        ],
        links: vec![
            Link { from: 1, to: 5, input: 0 },
            Link { from: 2, to: 5, input: 2 },
            Link { from: 3, to: 5, input: 1 },
            Link { from: 4, to: 5, input: 4 },
        ],
        properties: vec![
            GraphProperty { name: "Tint".into(), display_name: "Tint".into(), group: String::new(), tooltip: String::new(), exposed: true, kind: GraphPropertyKind::Vec3([0.1, 0.1, 0.1]) },
            GraphProperty { name: "Rough".into(), display_name: "Rough".into(), group: String::new(), tooltip: String::new(), exposed: true, kind: GraphPropertyKind::Float(0.8) },
        ],
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    let p_same = compile_graph(&Graph {
        properties: vec![
            GraphProperty { name: "Tint".into(), display_name: "Tint".into(), group: String::new(), tooltip: String::new(), exposed: true, kind: GraphPropertyKind::Vec3([0.9, 0.2, 0.2]) },
            GraphProperty { name: "Rough".into(), display_name: "Rough".into(), group: String::new(), tooltip: String::new(), exposed: true, kind: GraphPropertyKind::Float(0.1) },
        ],
        ..graph
    }).unwrap();
    assert_eq!(compiled.program.pipeline_key(), p_same.program.pipeline_key(), "property defaults must share PSO");

    let mut mpb = MaterialPropertyBlock::new();
    mpb.set_vec3(PropertyId::from_name("Tint"), [0.95, 0.05, 0.05])
        .set_float(PropertyId::from_name("Rough"), 0.9);
    let mut scene = ExtractedScene::material_preview_with_options(
        Some(crate::MeshRenderer { mesh_id: 5, base_color: [1.0; 4], metallic: 0.25, roughness: 0.5, ..Default::default() }),
        MaterialPreviewOptions { mesh_id: 5, light_preset: PreviewLightPreset::Outdoor, light_yaw: 0.4, light_pitch: -0.2, debug_mode: DebugViewMode::Roughness, ibl_intensity: 0.85 },
        1.5,
    );
    scene.camera = crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 1.0, 1.5);
    scene.env.ssao_enabled = false;
    scene.env.tone_mapping = false;
    scene.draws[0].entity = entity;
    scene.draws[0].model = Mat4::from_translation(Vec3::new(0.0, 0.0, -3.0));
    scene.surface_shaders = Some(Arc::new(crate::extract::SurfaceShaderAssignments::from([(entity, Arc::new(compiled.program))])));
    scene.property_blocks.insert(entity, Arc::new(mpb));

    let center = ((SIZE[0] * (SIZE[1] / 2) + SIZE[0] / 2) * 4) as usize;
    let mut sample_mode = |mode: DebugViewMode| {
        scene.debug_mode = mode;
        renderer.render_urp_frame(&scene, FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format }, None, None).unwrap().unwrap();
        let px = output.readback_rgba8(&gpu).unwrap();
        [px[center], px[center + 1], px[center + 2]]
    };

    let rough_px = sample_mode(DebugViewMode::Roughness);
    let metal_px = sample_mode(DebugViewMode::Metallic);
    let ao_px = sample_mode(DebugViewMode::AmbientOcclusion);
    let emiss_px = sample_mode(DebugViewMode::Emission);
    let albedo_px = sample_mode(DebugViewMode::Albedo);
    assert!(rough_px[0] > metal_px[0].saturating_add(64), "roughness={rough_px:?} metallic={metal_px:?}");
    assert!(ao_px[0] > 200 && ao_px[1] > 200 && ao_px[2] > 200, "ao={ao_px:?}");
    assert!(emiss_px[2] > emiss_px[0].saturating_add(64), "emission={emiss_px:?}");
    assert!(albedo_px[0] > albedo_px[1].saturating_add(64), "MPB tint override failed: albedo={albedo_px:?}");
}
