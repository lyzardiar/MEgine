use super::*;
use crate::{EditorOverlayRenderer, ExtractedDirLight, ExtractedPointLight, ExtractedScene, FrameTarget, OverlayDrawDesc, SceneRenderer};
use me_base::{Mat4, Vec3};
use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget};

#[path = "particles_3d_gpu_tests.rs"]
mod particles_3d;
#[path = "directional_opaque_depth_tests.rs"]
mod directional_opaque_depth;
#[path = "directional_receiver_tests.rs"]
mod directional_receiver;
#[cfg(feature = "surface-shader")]
#[path = "surface_shader_tests.rs"]
mod surface_shader;

#[path = "point_shadow_depth_tests.rs"]
mod point_shadow_depth;
#[path = "point_shadow_coverage_tests.rs"]
mod point_shadow_coverage;
#[path = "shadow_reuse_and_occlusion_tests.rs"]
mod shadow_reuse_and_occlusion;
#[cfg(windows)]
#[path = "indexed_mdi_tests.rs"]
mod indexed_mdi;

const SIZE: [u32; 2] = [96, 64];

fn downward_test_spot() -> crate::ExtractedSpotLight {
    crate::ExtractedSpotLight {
        entity: me_ecs::Entity::PLACEHOLDER, hierarchy_order: 0, position: Vec3::Y * 3.0, direction: Vec3::NEG_Y,
        light: crate::SpotLight { color: [1.0; 3], intensity: 6.0, range: 10.0, inner_angle_deg: 148.0, outer_angle_deg: 148.0,
            shadow_near: 0.25, ..Default::default() },
    }
}

#[derive(Default)]
struct Trace<'a> {
    passes_only: bool,
    limit: Option<usize>,
    expected_culled: usize,
    submits: Vec<&'static str>,
    passes: Vec<(String, Option<String>)>,
    events: Vec<DebugEvent>,
    preview: Option<&'a OffscreenCaptureTarget>,
    directional_depth: Option<&'a OffscreenCaptureTarget>,
    local_depth: Option<&'a OffscreenCaptureTarget>,
    local_depth_load: Option<wgpu::LoadOp<f32>>,
    directional_size: Option<[u32; 2]>,
    forward_preview: Option<(&'a OffscreenCaptureTarget, &'a OffscreenCaptureTarget)>,
}

impl FrameDebug3d for Trace<'_> {
    fn captures_draw_events(&self) -> bool { !self.passes_only }

    fn stopped(&self) -> bool {
        self.limit.is_some_and(|limit| self.events.len() > limit)
    }

    fn graph_compiled(&mut self, culled_passes: usize) {
        assert_eq!(culled_passes, self.expected_culled);
    }

    fn begin_submit(&mut self, label: &'static str) {
        self.submits.push(label);
    }

    fn begin_pass(&mut self, pass: &DebugPass<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.passes.push((pass.label.to_owned(), pass.graph.map(|node| node.name.to_owned())));
        if let Some(node) = pass.graph {
            for &id in node.reads.iter().chain(node.writes) {
                let info = node.resource(id).unwrap();
                assert!(info.label.is_some());
                assert_eq!(info.physical_slot.is_none(), info.external);
            }
        }
        if pass.label.starts_with("shadow_local_pass") {
            assert_eq!(pass.depth.as_ref().unwrap().array_layer, Some(0));
        }
        if self.local_depth.is_some() && pass.label == "shadow_local_pass[0]" {
            self.local_depth_load = Some(pass.depth.as_ref().unwrap().ops.load);
        }
        if pass.label.starts_with("bloom_up") || pass.label.contains("overlay") {
            assert_eq!(pass.color.as_ref().unwrap().ops.load, wgpu::LoadOp::Load);
        }
        None
    }

    fn event(&mut self, event: DebugEvent) {
        assert!(!self.stopped());
        assert!(event.cpu_encode_us.is_finite());
        self.events.push(event);
    }

    fn end_pass(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, pass: &DebugPass<'_>) {
        if let Some(target) = self.directional_depth.filter(|_| pass.label == "shadow_csm_pass") {
            let view = pass.depth.as_ref().unwrap().view;
            self.directional_size = Some([view.texture().width(), view.texture().height()]);
            sample_attachment(gpu, encoder, view, &target.view, true);
        }
        if let Some(target) = self.local_depth.filter(|_| pass.label == "shadow_local_pass[0]") {
            sample_attachment(gpu, encoder, pass.depth.as_ref().unwrap().view, &target.view, true);
        }
        if let Some((color, depth)) = self.forward_preview.filter(|_| pass.label == "forward_pbr_pass") {
            sample_attachment(gpu, encoder, pass.color.as_ref().unwrap().view, &color.view, false);
            sample_attachment(gpu, encoder, pass.depth.as_ref().unwrap().view, &depth.view, true);
        }
        if let Some(preview) = self.preview.filter(|_| self.stopped()) {
            let (view, is_depth) = if let Some(color) = &pass.color {
                assert!(color.can_sample());
                (color.view, false)
            } else {
                let depth = pass.depth.as_ref().unwrap();
                assert!(depth.can_sample());
                assert_eq!(depth.format(), wgpu::TextureFormat::Depth32Float);
                (depth.view, true)
            };
            sample_attachment(gpu, encoder, view, &preview.view, is_depth);
        }
    }

    fn end_submit(&mut self, _: &mut wgpu::CommandEncoder) {}
}

// Small GPU probe, using the exact view handed off at the end of the truncated pass.
fn sample_attachment(gpu: &GpuDevice, enc: &mut wgpu::CommandEncoder, src: &wgpu::TextureView, dst: &wgpu::TextureView, depth: bool) {
    let (texture_type, value) = if depth { ("texture_depth_2d", "vec4f(vec3f(sample), 1.0)") }
        else { ("texture_2d<f32>", "sample") };
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("frame-debugger-test-sample"),
        source: wgpu::ShaderSource::Wgsl(format!(r#"
            @group(0) @binding(0) var source: {texture_type};
            @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {{
                return vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
            }}
            @fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f {{
                let px = vec2i(p.xy * vec2f(textureDimensions(source)) / vec2f({w}.0, {h}.0));
                let sample = textureLoad(source, px, 0);
                return {value};
            }}
        "#, w = SIZE[0], h = SIZE[1]).into()),
    });
    let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb.into())],
        }),
        primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
    });
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None, layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src) }],
    });
    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: dst, depth_slice: None, resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    });
    pass.set_pipeline(&pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
}

#[test]
fn disabled_post_effects_skip_gpu_work_and_keep_fog_coverage() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), target.format);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.env.bloom_threshold = 0.05;
    scene.env.ssao_enabled = true;
    scene.pipeline.ssao_intensity = 0.0;
    scene.env.fog_density = 0.1;
    let mut reference = None;
    for (enabled, intensity, fog, active) in [
        (false, 1.0, false, false), (true, 0.0, false, false), (true, 0.001, false, false),
        (true, 1.0, false, true), (false, 1.0, false, false), (false, 0.0, true, false),
    ] {
        scene.env.bloom_enabled = enabled;
        scene.env.bloom_intensity = intensity;
        scene.env.fog_enabled = fog;
        let mut trace = Trace { expected_culled: 2, ..Default::default() };
        renderer.render_urp_with_debug(&scene, FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format }, Some(&mut trace));
        let passes = |prefix: &str| trace.passes.iter().filter(|(name, _)| name.starts_with(prefix)).count();
        assert_eq!(passes("bloom_"), if active { 9 } else { 0 });
        assert_eq!(passes("ssao_"), 0);
        assert_eq!(passes("depth_coverage"), usize::from(fog));
        let bindings = trace.events.iter().find(|e| e.source_label == "tonemap_agx_pass").unwrap().bindings;
        assert_eq!(bindings[5], if active { "bloom_mip0" } else { "hdr_color" });
        assert_eq!(bindings[6], if fog { "depth_coverage" } else { "hdr_color" });
        let rgba = target.readback_rgba8(&gpu).unwrap();
        if reference.is_none() {
            assert_eq!(renderer.probe_urp_allocations()[1], 0);
            reference = Some(rgba);
        } else if active {
            assert_eq!(renderer.probe_urp_allocations()[1], 4);
            assert_ne!(reference.as_ref().unwrap(), &rgba);
        } else if !fog {
            assert_eq!(reference.as_ref().unwrap(), &rgba);
        }
    }
}

#[test]
fn frame_debug_3d_truncates_live_gpu_passes_and_preserves_final_color() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let preview = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), target.format);
    let frame_target = || FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format };
    let mut scene = ExtractedScene::material_preview(None, SIZE[0] as f32 / SIZE[1] as f32);
    scene.pipeline.additional_light_shadows = true;
    scene.env.bloom_enabled = true;
    scene.dir_light = Some(ExtractedDirLight { source: None, cast_shadows: true, direction: Vec3::new(-0.5, -1.0, -0.5).normalize(), color: Vec3::ONE, intensity: 3.0, ..Default::default() });
    // Keep the local trace to one depth view so its draw steps are independent of cube-face ordering.
    scene.point_lights.clear();
    scene.spot_lights.push(downward_test_spot());
    let mut transparent = scene.draws[0].clone();
    transparent.render_flags[3] = 1.0;
    transparent.base_color[3] = 0.5;
    scene.draws.insert(0, transparent);
    let mut opaque = scene.draws[1].clone();
    opaque.model = Mat4::from_translation(Vec3::new(0.45, 0.0, 0.0)) * opaque.model;
    scene.draws.push(opaque);
    let mut world = me_ecs::World::new();
    for draw in &mut scene.draws {
        draw.entity = world.spawn_empty().id();
    }
    scene.debug_mode = crate::DebugViewMode::ShadedWireframe;

    let geometry = renderer.render_urp_frame(&scene, frame_target(), None, None).unwrap().unwrap();
    let live = target.readback_rgba8(&gpu).unwrap();
    let mut full = Trace::default();
    renderer.render_urp_with_debug(&scene, frame_target(), Some(&mut full));
    assert_eq!((geometry.mesh_draws, geometry.mesh_instances, geometry.saved_mesh_draws()), (5, 6, 1));
    assert_eq!((geometry.shadow_draws, geometry.shadow_instances, geometry.culled_shadow_instances), (2, 4, 0));
    assert_eq!(geometry.mesh_instances, full.events.iter().filter(|event| {
        matches!(event.stage, "pbr_opaque" | "pbr_transparent" | "wireframe")
    }).count());
    assert_eq!(geometry.local_lights_uploaded, 1);
    assert_eq!(full.submits, ["me-render-frame-encoder"]);
    let mut nodes: Vec<_> = full.passes.iter().filter_map(|(_, graph)| graph.as_deref()).collect();
    nodes.dedup();
    assert_eq!(nodes, ["shadow_csm", "forward_pbr", "ssao_half", "ssao_blur", "bloom_5mip_kawase", "tonemap_agx", "resolve_cas_fxaa"]);
    let bloom: Vec<_> = full.passes.iter().filter(|(_, graph)| graph.as_deref() == Some("bloom_5mip_kawase")).map(|(label, _)| label.as_str()).collect();
    assert_eq!(bloom, ["bloom_prefilter", "bloom_down1", "bloom_down2", "bloom_down3", "bloom_down4", "bloom_up3", "bloom_up2", "bloom_up1", "bloom_up0"]);
    let first_opaque = full.events.iter().position(|event| event.stage == "pbr_opaque").unwrap();
    assert_eq!(first_opaque, 4);
    let first_mesh = full.events[first_opaque].mesh.unwrap();
    assert_eq!(first_mesh.obj_idx, 1);
    assert_eq!(first_mesh.entity, scene.draws[1].entity);
    assert!(full.events[first_opaque].pipeline.unwrap().depth_write);
    assert_eq!(full.events[first_opaque + 2].stage, "pbr_transparent");
    assert_eq!(full.events[first_opaque + 2].mesh.unwrap().obj_idx, 0);
    assert_eq!(full.events[first_opaque + 2].pipeline.unwrap().blend, Some(wgpu::BlendState::ALPHA_BLENDING));
    assert_eq!(full.events[first_opaque + 3].stage, "wireframe");
    let bloom_step = full.events.iter().position(|event| event.source_label == "bloom_down2").unwrap();
    let final_step = full.events.len() - 1;
    for (step, last_pass) in [(1, "shadow_csm_pass"), (3, "shadow_local_pass[0]"), (first_opaque, "forward_pbr_pass"),
        (bloom_step, "bloom_down2"), (final_step, "resolve_cas_fxaa_pass")] {
        let mut trace = Trace { limit: Some(step), preview: Some(&preview), ..Default::default() };
        renderer.render_urp_with_debug(&scene, frame_target(), Some(&mut trace));
        assert_eq!(trace.events.len(), step + 1);
        assert_eq!(trace.passes.last().unwrap().0, last_pass);
        let pixels = preview.readback_rgba8(&gpu).unwrap();
        if step == 1 {
            assert!(pixels.chunks_exact(4).any(|pixel| pixel[0] < 255));
        }
        if step == first_opaque {
            assert!(pixels.chunks_exact(4).any(|pixel| pixel[0] > 0));
        }
        if step == final_step {
            assert_eq!(live.iter().zip(&pixels).map(|(a, b)| a.abs_diff(*b)).max(), Some(0));
        }
    }
    scene.draws[1].render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;
    let shadow_only = renderer.render_urp_frame(&scene, frame_target(), None, None).unwrap().unwrap();
    assert_eq!(shadow_only.mesh_instances + 2, geometry.mesh_instances);
    assert_eq!(shadow_only.mesh_draws, 4);
    assert_eq!(shadow_only.shadow_instances, geometry.shadow_instances);

    let overlay = EditorOverlayRenderer::new(&gpu, target.format);
    let desc = OverlayDrawDesc { selection_model: Some(Mat4::IDENTITY), ..Default::default() };
    let mut trace = Trace { limit: Some(0), ..Default::default() };
    overlay.render_desc_with_debug(&gpu, &target.view, None, scene.camera.proj * scene.camera.view, desc.clone(), 2, 0, false, &mut trace);
    assert!(trace.passes.is_empty());
    overlay.render_desc_with_debug(&gpu, &target.view, None, scene.camera.proj * scene.camera.view, desc, 0, 0, false, &mut trace);
    assert_eq!(trace.events.len(), 1);
    assert_eq!(trace.events[0].source_label, "grid");
    assert_eq!(trace.passes.len(), 1);
    renderer.render_urp_with_debug(&scene, frame_target(), Some(&mut trace));
    assert_eq!(trace.submits, ["me-render-overlay-enc"]);
    assert!(!capture_editor_overlay(2, 2, false));
    assert!(capture_editor_overlay(2, 2, true));
    assert!(!capture_editor_overlay(1, 1, true));

    scene.draws.clear();
    scene.spot_lights.clear();
    let mut empty = Trace { limit: Some(1), ..Default::default() };
    renderer.render_urp_with_debug(&scene, frame_target(), Some(&mut empty));
    assert_eq!(empty.passes.last().unwrap().0, "forward_pbr_pass");
    assert_eq!(empty.events.len(), 2);
    assert!(empty.events.iter().all(|event| matches!(event.kind, DebugEventKind::ClearPass)));
    eprintln!("Frame Debugger GPU probe: {} nodes, {} bloom passes, {} events, final max-channel delta 0", nodes.len(), bloom.len(), full.events.len());
}

#[test]
fn directional_cast_shadows_disables_only_the_sun_depth_draws() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let depth = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), target.format);
    let mut scene = ExtractedScene::material_preview(None, SIZE[0] as f32 / SIZE[1] as f32);
    scene.pipeline.additional_light_shadows = true;
    scene.point_lights.clear();
    scene.spot_lights.push(downward_test_spot());

    for (enabled, strength, distance) in [
        (true, None, None), (false, None, None), (true, Some(0.0), None), (true, None, Some(0.0)), (true, None, None),
    ] {
        let light = scene.dir_light.as_mut().unwrap();
        light.cast_shadows = enabled;
        light.shadow_strength = strength;
        light.shadow_distance = distance;
        let cast_shadows = enabled && strength.is_none() && distance.is_none();
        let mut trace = Trace { directional_depth: Some(&depth), ..Default::default() };
        let frame = FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format };
        renderer.render_urp_with_debug(&scene, frame, Some(&mut trace));
        let resolution = if !cast_shadows { 1 } else if gpu.caps.is_software { crate::pbr_resources::SHADOW_SIZE_SW }
            else { scene.pipeline.main_light_shadow_resolution.size() };
        assert_eq!(trace.directional_size, Some([resolution; 2]));
        assert!(trace.passes.iter().any(|(label, _)| label == "shadow_local_pass[0]"));
        let caster_count = trace.events.iter().filter(|event| event.stage == "shadow_caster").count();
        assert_eq!(caster_count, 1 + usize::from(cast_shadows), "one mesh, one local shadow plus optional sun shadow");
        assert!(trace.events.iter().any(|event| event.stage == "pbr_opaque"));

        let pixels = depth.readback_rgba8(&gpu).unwrap();
        assert_eq!(pixels.chunks_exact(4).any(|pixel| pixel[0] < 255), cast_shadows);
    }

    let mut above_light = scene.draws[0].clone();
    above_light.model = Mat4::from_translation(Vec3::Y * 6.0);
    above_light.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;
    let distant = crate::ExtractedMeshDraw { model: Mat4::from_translation(Vec3::X * 1000.0), ..above_light.clone() };
    scene.draws.extend([above_light, distant]);
    let mut trace = Trace::default();
    let frame = FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format };
    renderer.render_urp_with_debug(&scene, frame, Some(&mut trace));
    let live = FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format };
    let stats = renderer.render_urp_frame(&scene, live, None, None).unwrap().unwrap();
    assert_eq!((stats.shadow_draws, stats.shadow_instances, stats.culled_shadow_instances), (2, 3, 3));
    assert_eq!(stats.culled_meshes, 0, "shadow-only draws are not camera candidates");
    let ids: Vec<_> = trace.events.iter().filter(|e| e.stage == "shadow_caster").map(|e| e.mesh.unwrap().obj_idx).collect();
    assert_eq!(ids, [0, 1, 0], "the sun sees two casters, the downward spotlight only sees the first");
}

#[test]
fn camera_frustum_skips_static_color_only_and_keeps_offscreen_casters() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.point_lights.clear();
    scene.dir_light = Some(ExtractedDirLight { source: None, cast_shadows: true, direction: Vec3::new(1.0, 0.1, -1.0).normalize(), color: Vec3::ONE, intensity: 4.0, ..Default::default() });
    let mut cube = scene.draws[0].clone();
    cube.mesh_id = 0;
    cube.render_flags[2] = 1.0;
    let draw = |x, z| crate::ExtractedMeshDraw { model: Mat4::from_translation(Vec3::new(x, 0.0, z)), ..cube.clone() };
    let mesh = renderer.cpu_mesh(cube.mesh_id);
    assert!(crate::pbr_pipeline::visibility::Bounds::for_draw(mesh, cube.model, true).is_none(), "bind-pose bounds cannot cull an animated mesh");
    assert!(crate::pbr_pipeline::visibility::Bounds::for_draw(mesh, cube.model, false).is_some());
    scene.draws = vec![draw(0.0, -3.0), draw(-6.0, -3.0), draw(0.0, 3.0), draw(0.0, -25.0)];
    scene.camera = crate::ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, 1.5, 0.1, 10.0);
    let mut trace = Trace::default();
    renderer.render_urp_with_debug(&scene, target(), Some(&mut trace));
    let ids = |stage| trace.events.iter().filter(|e| e.stage == stage).map(|e| e.mesh.unwrap().obj_idx).collect::<Vec<_>>();
    assert_eq!(ids("pbr_opaque"), [0]);
    assert!(ids("shadow_caster").contains(&1), "color culling must not discard an offscreen shadow");
    let rendered = output.readback_rgba8(&gpu).unwrap();
    scene.draws.truncate(1);
    renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
    assert!(rendered == output.readback_rgba8(&gpu).unwrap());
    scene.camera = crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.5);
    scene.draws = vec![draw(3.1, -2.0), draw(4.5, -2.0)];
    for mode in [crate::DebugViewMode::Lit, crate::DebugViewMode::Wireframe, crate::DebugViewMode::Overdraw, crate::DebugViewMode::Depth] {
        scene.debug_mode = mode;
        let mut trace = Trace { expected_culled: if matches!(mode, crate::DebugViewMode::Depth | crate::DebugViewMode::Overdraw) { 2 } else { 0 }, ..Default::default() };
        renderer.render_urp_with_debug(&scene, target(), Some(&mut trace));
        let visible: Vec<_> = trace.events.iter().filter(|e| e.stage != "shadow_caster").filter_map(|e| e.mesh.map(|m| m.obj_idx)).collect();
        assert_eq!(visible, [0], "{mode:?}");
    }

    // The cube is wholly left of the camera. Its diagonal shadow reaches the visible wall.
    scene.debug_mode = crate::DebugViewMode::Lit;
    let mut wall = draw(0.0, -7.0);
    wall.model *= Mat4::from_scale(Vec3::new(8.0, 5.0, 0.2));
    wall.render_flags[2] = 0.0;
    scene.draws = vec![draw(-5.0, -2.0), wall];
    let stats = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
    assert_eq!((stats.mesh_draws, stats.culled_meshes, stats.shadow_instances), (1, 1, 1));
    let shadowed = output.readback_rgba8(&gpu).unwrap();
    let cached = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
    assert_eq!((cached.shadow_draws, cached.reused_shadow_views), (0, 1));
    assert!(shadowed == output.readback_rgba8(&gpu).unwrap(), "the offscreen caster must still shade the wall");
    scene.draws.remove(0);
    let cleared = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
    assert_eq!(cleared.reused_shadow_views, 0, "removing the last caster must clear its shadow");
    let lit = output.readback_rgba8(&gpu).unwrap();
    assert!(shadowed.iter().zip(&lit).filter(|(a, b)| a.abs_diff(**b) > 4).count() > 12);
}

#[test]
fn adjacent_static_instances_preserve_materials_and_respect_pipeline_boundaries() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.occlusion_culling = false;
    let mut left = scene.draws[0].clone();
    left.mesh_id = 0;
    left.base_color = [1.0, 0.02, 0.02, 1.0];
    left.model = Mat4::from_translation(Vec3::new(-0.5, 0.0, 0.0)) * Mat4::from_scale(Vec3::splat(0.6));
    let right = crate::ExtractedMeshDraw { base_color: [0.02, 0.02, 1.0, 1.0], model: Mat4::from_translation(Vec3::X) * left.model, ..left.clone() };
    scene.draws = vec![left.clone(), right.clone()];
    let render = |r: &mut SceneRenderer, scene: &ExtractedScene| r.render_urp_frame(scene, target(), None, None).unwrap().unwrap();
    let pipelines = renderer.shared_pipelines().clone();
    assert_eq!(pipelines.forward.initialized_count(), 0);
    let stats = render(&mut renderer, &scene);
    assert_eq!(pipelines.forward.initialized_count(), 1);
    assert_eq!((stats.mesh_draws, stats.mesh_instances, stats.mesh_triangles, stats.shadow_draws, stats.shadow_instances), (1, 2, 24, 1, 2));
    let pixels = output.readback_rgba8(&gpu).unwrap();
    for (x, channel) in [(24, 0), (72, 2)] {
        let i = (32 * SIZE[0] as usize + x) * 4;
        assert!(pixels[i + channel] > pixels[i + 2 - channel], "each instance must fetch its own material");
    }
    let mut trace = Trace::default();
    let replay = renderer.render_urp_frame(&scene, target(), None, Some(&mut trace)).unwrap().unwrap();
    assert_eq!((replay.mesh_draws, replay.shadow_draws, replay.saved_mesh_draws()), (2, 2, 0));
    assert!(trace.events.iter().filter_map(|e| e.mesh).map(|mesh| mesh.obj_idx).eq([0, 1, 0, 1]));
    assert_eq!(pipelines.forward.initialized_count(), 1);
    assert!(pixels == output.readback_rgba8(&gpu).unwrap());
    scene.draws[1].tex_extra[3] = 1.0;
    let stats = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.shadow_draws), (2, 2));
    assert_eq!(pipelines.forward.initialized_count(), 2);
    scene.draws[1] = right.clone();
    scene.draws[1].tex_extra[2] = 0.5;
    scene.pipeline.anti_aliasing = crate::AntiAliasingMode::Msaa4x;
    let msaa = gpu.caps.supports_msaa_4x && !gpu.caps.is_software;
    assert_eq!(render(&mut renderer, &scene).mesh_draws, 1 + usize::from(msaa));
    assert_eq!(pipelines.forward.initialized_count(), if msaa { 4 } else { 2 });
    let mut trace = Trace::default();
    renderer.render_urp_frame(&scene, target(), None, Some(&mut trace)).unwrap();
    let labels: Vec<_> = trace.events.iter().filter(|e| e.stage == "pbr_opaque").map(|e| e.pipeline.unwrap().label).collect();
    assert_eq!(labels, ["me-render-pbr-pipe", if msaa { "me-render-pbr-a2c-pipe" } else { "me-render-pbr-pipe" }]);
    scene.draws[1] = right.clone();
    let mut glass = left.clone();
    glass.render_flags[3] = 1.0;
    glass.base_color[3] = 0.5;
    scene.draws.insert(1, glass.clone());
    let stats = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.shadow_draws), (2, 1), "opaque bucket sort merges identical opaques while keeping transparent separate");
    assert_eq!((stats.mesh_instances, stats.shadow_instances), (3, 2));
    assert_eq!(pipelines.forward.initialized_count(), if msaa { 5 } else { 3 });
    scene.draws.push(crate::ExtractedMeshDraw { model: right.model, ..glass });
    let mut trace = Trace::default();
    renderer.render_urp_frame(&scene, target(), None, Some(&mut trace)).unwrap();
    assert!(trace.events.iter().filter(|e| e.stage == "pbr_transparent").map(|e| e.mesh.unwrap().obj_idx).eq([1, 3]));
    scene.draws.pop();
    scene.draws[1] = left.clone();
    scene.draws[1].model = Mat4::from_translation(Vec3::X * 5.0);
    let stats = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.mesh_instances, stats.culled_meshes), (1, 2, 1), "opaque bucket sort keeps offscreen caster out of color run");
    assert_eq!(stats.shadow_instances, 3);
    assert_eq!(renderer.scratch_gpu_objs.len(), 3);

    let distant = crate::ExtractedMeshDraw { model: Mat4::from_translation(Vec3::X * 1000.0), ..left.clone() };
    scene.draws[1] = distant.clone();
    let stats = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.shadow_draws, stats.culled_meshes, stats.culled_shadow_instances), (1, 1, 1, 1));
    assert_eq!(renderer.scratch_gpu_objs.len(), 2);
    let compact = output.readback_rgba8(&gpu).unwrap();
    let mut trace = Trace::default();
    renderer.render_urp_frame(&scene, target(), None, Some(&mut trace)).unwrap();
    assert!(trace.events.iter().filter_map(|e| e.mesh).map(|mesh| mesh.obj_idx).eq([0, 2, 0, 2]));
    assert!(compact == output.readback_rgba8(&gpu).unwrap());
    scene.draws = vec![distant];
    let stats = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.shadow_draws, stats.culled_meshes), (0, 0, 1));
    assert!(renderer.scratch_gpu_objs.is_empty());

    scene.draws = vec![left, right];
    scene.set_preview_skin_palette(&[]);
    assert!(scene.draws[0].skin.is_some());
    let stats = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.shadow_draws), (2, 2), "a skin fallback retains its own packet");
}
