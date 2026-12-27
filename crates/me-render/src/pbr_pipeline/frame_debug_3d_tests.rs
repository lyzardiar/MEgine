use super::*;
use crate::{EditorOverlayRenderer, ExtractedDirLight, ExtractedPointLight, ExtractedScene, FrameTarget, OverlayDrawDesc, SceneRenderer};
use me_base::{Mat4, Vec3};
use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget};

#[path = "particles_3d_gpu_tests.rs"]
mod particles_3d;
#[path = "directional_opaque_depth_tests.rs"]
mod directional_opaque_depth;

#[path = "point_shadow_depth_tests.rs"]
mod point_shadow_depth;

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
    let mut transparent = scene.draws[0];
    transparent.render_flags[3] = 1.0;
    transparent.base_color[3] = 0.5;
    scene.draws.insert(0, transparent);
    let mut opaque = scene.draws[1];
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

    let mut above_light = scene.draws[0];
    above_light.model = Mat4::from_translation(Vec3::Y * 6.0);
    above_light.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;
    let distant = crate::ExtractedMeshDraw { model: Mat4::from_translation(Vec3::X * 1000.0), ..above_light };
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
    let mut cube = scene.draws[0];
    cube.mesh_id = 0;
    cube.render_flags[2] = 1.0;
    let draw = |x, z| crate::ExtractedMeshDraw { model: Mat4::from_translation(Vec3::new(x, 0.0, z)), ..cube };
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
    let mut left = scene.draws[0];
    left.mesh_id = 0;
    left.base_color = [1.0, 0.02, 0.02, 1.0];
    left.model = Mat4::from_translation(Vec3::new(-0.5, 0.0, 0.0)) * Mat4::from_scale(Vec3::splat(0.6));
    let right = crate::ExtractedMeshDraw { base_color: [0.02, 0.02, 1.0, 1.0], model: Mat4::from_translation(Vec3::X) * left.model, ..left };
    scene.draws = vec![left, right];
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
    scene.draws[1] = right;
    scene.draws[1].tex_extra[2] = 0.5;
    let mixed = render(&mut renderer, &scene);
    assert_eq!((mixed.mesh_draws, mixed.mesh_instances), (1, 2), "a single-sample run can share its cutout shader");
    assert_eq!(pipelines.forward.initialized_count(), 3);
    assert!(pixels == output.readback_rgba8(&gpu).unwrap(), "fully covered cutouts match opaque shading");
    scene.draws[1].base_color[3] = 0.25;
    assert_eq!(render(&mut renderer, &scene).mesh_draws, 1);
    let clipped = output.readback_rgba8(&gpu).unwrap();
    let right_probe = (32 * SIZE[0] as usize + 72) * 4;
    assert_ne!(pixels[right_probe..right_probe + 4], clipped[right_probe..right_probe + 4]);
    let mut trace = Trace::default();
    let replay = renderer.render_urp_frame(&scene, target(), None, Some(&mut trace)).unwrap().unwrap();
    assert_eq!(replay.mesh_draws, 2);
    assert!(clipped == output.readback_rgba8(&gpu).unwrap(), "mixed runs retain the same cutout as individual draws");
    scene.draws[1].base_color[3] = 1.0;
    scene.pipeline.anti_aliasing = crate::AntiAliasingMode::Msaa4x;
    let msaa = gpu.caps.supports_msaa_4x && !gpu.caps.is_software;
    assert_eq!(render(&mut renderer, &scene).mesh_draws, 1 + usize::from(msaa));
    assert_eq!(pipelines.forward.initialized_count(), if msaa { 5 } else { 3 });
    let mut trace = Trace::default();
    renderer.render_urp_frame(&scene, target(), None, Some(&mut trace)).unwrap();
    let labels: Vec<_> = trace.events.iter().filter(|e| e.stage == "pbr_opaque").map(|e| e.pipeline.unwrap().label).collect();
    assert_eq!(labels, ["me-render-pbr-pipe", if msaa { "me-render-pbr-a2c-pipe" } else { "me-render-pbr-pipe" }]);
    scene.draws[1] = right;
    let mut glass = left;
    glass.render_flags[3] = 1.0;
    glass.base_color[3] = 0.5;
    scene.draws.insert(1, glass);
    let stats = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.shadow_draws), (3, 2), "never include a transparent object in an opaque run");
    assert_eq!(pipelines.forward.initialized_count(), if msaa { 6 } else { 4 });
    scene.draws.push(crate::ExtractedMeshDraw { model: right.model, ..glass });
    let mut trace = Trace::default();
    renderer.render_urp_frame(&scene, target(), None, Some(&mut trace)).unwrap();
    assert!(trace.events.iter().filter(|e| e.stage == "pbr_transparent").map(|e| e.mesh.unwrap().obj_idx).eq([1, 3]));
    scene.draws.pop();
    scene.draws[1] = left;
    scene.draws[1].model = Mat4::from_translation(Vec3::X * 5.0);
    let stats = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.mesh_instances, stats.culled_meshes), (2, 2, 1), "a shadow caster between color draws occupies a buffer slot");
    assert_eq!(stats.shadow_instances, 3);
    assert_eq!(renderer.scratch_gpu_objs.len(), 3);

    let distant = crate::ExtractedMeshDraw { model: Mat4::from_translation(Vec3::X * 1000.0), ..left };
    scene.draws[1] = distant;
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

fn mean_green(pixels: &[u8], x: u32) -> f32 {
    let mut sum = 0u32;
    for y in (SIZE[1] / 2 - 2)..=(SIZE[1] / 2 + 2) {
        for x in (x - 2)..=(x + 2) {
            sum += u32::from(pixels[((y * SIZE[0] + x) * 4 + 1) as usize]);
        }
    }
    sum as f32 / 25.0
}

#[test]
fn point_shadow_six_faces_darkens_only_occluded_receiver_pixels() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.additional_light_shadows = true;
    scene.pipeline.fallback_directional_light = false;
    scene.pipeline.anti_aliasing = crate::pipeline_asset::AntiAliasingMode::Disabled;
    scene.env.ssao_enabled = false;
    scene.env.ibl_intensity = 0.0;
    scene.dir_light = None;
    let mut world = me_ecs::World::new();
    scene.point_lights = vec![ExtractedPointLight { position: Vec3::ZERO, range: 10.0, color: Vec3::ONE, intensity: 24.0 }];
    scene.point_light_sources = vec![crate::PointLightSource { entity: world.spawn_empty().id(), hierarchy_order: 0, cast_shadows: true }];

    let mut receiver = scene.draws[0];
    receiver.entity = world.spawn_empty().id();
    receiver.mesh_id = 0;
    receiver.dynamic_occlusion = false;
    receiver.render_flags[0] = 1.0;
    receiver.render_flags[2] = crate::ShadowCastingMode::Off as u8 as f32;
    let mut caster = receiver;
    caster.entity = world.spawn_empty().id();
    caster.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;

    for (direction, up) in [(Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::Y), (Vec3::Y, Vec3::Z),
        (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y)] {
        scene.camera = crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, direction, up, 1.3, 1.5);
        // The caster covers the center ray. The offset patch still sees the light.
        receiver.model = Mat4::from_translation(direction * 4.0) * Mat4::from_scale(Vec3::splat(4.0) - direction.abs() * 3.8);
        caster.model = Mat4::from_translation(direction * 2.0) * Mat4::from_scale(Vec3::splat(0.75));
        scene.draws = vec![receiver, caster];
        scene.point_light_sources[0].cast_shadows = true;
        let shadowed = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
        assert_eq!((shadowed.local_lights_uploaded, shadowed.shadow_instances), (1, 1), "{direction:?} caster must be submitted to only one face");
        let shadowed = output.readback_rgba8(&gpu).unwrap();

        scene.point_light_sources[0].cast_shadows = false;
        let lit = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
        assert_eq!((lit.local_lights_uploaded, lit.shadow_draws), (1, 0));
        let lit = output.readback_rgba8(&gpu).unwrap();
        let center = SIZE[0] / 2;
        let control = center + 30;
        assert!(mean_green(&lit, center) - mean_green(&shadowed, center) > 12.0, "{direction:?} receiver center must show a cast shadow");
        assert!(mean_green(&lit, control) > 20.0, "{direction:?} control must receive the light");
        assert!((mean_green(&lit, control) - mean_green(&shadowed, control)).abs() < 3.0, "{direction:?} unoccluded control must stay lit");
    }
}


#[test]
fn point_shadow_keeps_flat_receivers_lit_and_captures_thin_nearby_casters() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.additional_light_shadows = true;
    scene.pipeline.fallback_directional_light = false;
    scene.pipeline.anti_aliasing = crate::AntiAliasingMode::Disabled;
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 0.0;
    scene.env.ssao_enabled = false;
    scene.dir_light = None;

    let mut world = me_ecs::World::new();
    scene.point_light_sources = vec![crate::PointLightSource { entity: world.spawn_empty().id(), hierarchy_order: 0, cast_shadows: false }];
    let mut receiver = scene.draws[0];
    receiver.entity = world.spawn_empty().id();
    receiver.mesh_id = 2; // Plane extends 10 units on each side with a +Y normal.
    receiver.dynamic_occlusion = false;
    receiver.base_color = [0.8, 0.8, 0.8, 1.0];
    receiver.metallic_roughness_model[0] = 0.0;
    receiver.metallic_roughness_model[1] = 0.85;
    receiver.render_flags[0] = 1.0;
    receiver.render_flags[2] = crate::ShadowCastingMode::On as u8 as f32;
    let mut caster = receiver;
    caster.entity = world.spawn_empty().id();
    caster.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;

    for (range, surface, gap) in [(22.0, Vec3::new(12.0, -6.0, 0.0), 0.022), (60.0, Vec3::new(36.0, -18.0, 0.0), 0.5)] {
        scene.camera = crate::ExtractedCamera::from_pose_ortho(surface + Vec3::Y * 18.0, Vec3::NEG_Y, Vec3::Z, 3.0, 1.5);
        scene.camera.clear_flags = crate::CameraClearFlags::SolidColor;
        receiver.model = Mat4::from_translation(surface) * Mat4::from_scale(Vec3::new(0.5, 1.0, 0.5));
        // Put the blocker on the center light ray and leave room for the full +X PCF footprint.
        let blocker = surface * (1.0 + gap / surface.y);
        caster.model = Mat4::from_translation(blocker) * Mat4::from_scale(Vec3::new(0.195, 1.0, 0.195));
        let point = ExtractedPointLight { position: Vec3::ZERO, range, color: Vec3::ONE, intensity: 2.0 * surface.length_squared() };
        let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene, lights, casters| {
            let stats = renderer.render_urp_frame(scene, target(), None, None).unwrap().unwrap();
            assert_eq!((stats.local_lights_uploaded, stats.shadow_instances, stats.mesh_instances), (lights, casters, 1), "range {range}, gap {gap}");
            let pixels = output.readback_rgba8(&gpu).unwrap();
            [SIZE[0] / 2, SIZE[0] / 2 + 40].map(|x| mean_green(&pixels, x))
        };

        scene.draws = vec![receiver, caster];
        scene.point_light_sources[0].cast_shadows = false;
        scene.point_lights.clear();
        let no_light = render(&mut renderer, &scene, 0, 0);
        scene.point_lights.push(ExtractedPointLight { range: range * 0.25, ..point });
        let short_range = render(&mut renderer, &scene, 1, 0);
        scene.point_lights[0] = point;
        let shadows_disabled = render(&mut renderer, &scene, 1, 0);

        scene.point_light_sources[0].cast_shadows = true;
        scene.draws.truncate(1);
        let unobstructed = render(&mut renderer, &scene, 1, 1);
        scene.draws.push(caster);
        let obstructed = render(&mut renderer, &scene, 1, 2);

        for patch in 0..2 {
            let dark = no_light[patch];
            assert!(dark <= 3.0, "range {range}, patch {patch}: no-light green level {dark}");
            assert!((short_range[patch] - dark).abs() <= 3.0, "range {range}, patch {patch}: short-range green level {}", short_range[patch]);
            assert!(shadows_disabled[patch] - dark > 30.0, "range {range}, patch {patch}: lit green level {}", shadows_disabled[patch]);
        }
        let retained = |sample: [f32; 2], patch: usize| (sample[patch] - no_light[patch]) / (shadows_disabled[patch] - no_light[patch]);
        let clear = [retained(unobstructed, 0), retained(unobstructed, 1)];
        let blocked = [retained(obstructed, 0), retained(obstructed, 1)];
        eprintln!("range {range}, gap {gap}: no light {no_light:?}, short range {short_range:?}, shadows disabled {shadows_disabled:?}, clear {unobstructed:?}, blocked {obstructed:?}");
        assert!(clear.iter().all(|green| (green - 1.0).abs() <= 0.06), "range {range}, gap {gap}: unoccluded plane retained {clear:?}");
        assert!(blocked[0] <= 0.60, "range {range}, gap {gap}: center retained {}", blocked[0]);
        assert!((blocked[1] - 1.0).abs() <= 0.06, "range {range}, gap {gap}: side retained {}", blocked[1]);
    }
}

#[test]
fn point_shadow_seams_keep_sloped_receivers_and_atlas_slots_consistent() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.additional_light_shadows = true;
    scene.pipeline.fallback_directional_light = false;
    scene.pipeline.anti_aliasing = crate::AntiAliasingMode::Disabled;
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 0.0;
    scene.env.ssao_enabled = false;
    scene.dir_light = None;

    let mut world = me_ecs::World::new();
    let light = world.spawn_empty().id();
    scene.point_light_sources = [light, world.spawn_empty().id()].map(|entity| crate::PointLightSource {
        entity, hierarchy_order: 0, cast_shadows: false,
    }).to_vec();
    let mut receiver = scene.draws[0];
    receiver.entity = world.spawn_empty().id();
    receiver.mesh_id = 2;
    receiver.dynamic_occlusion = false;
    receiver.base_color = [0.8, 0.8, 0.8, 1.0];
    receiver.metallic_roughness_model[0] = 0.0;
    receiver.metallic_roughness_model[1] = 0.85;
    receiver.render_flags[0] = 1.0;
    receiver.render_flags[2] = crate::ShadowCastingMode::On as u8 as f32;
    let mut caster = receiver;
    caster.entity = world.spawn_empty().id();
    caster.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;

    for (surface, right) in [(Vec3::new(6.0, -3.0, 6.0), Vec3::X - Vec3::Z), (Vec3::new(-6.0, -6.0, 6.0), Vec3::X + Vec3::Z)] {
        let right = right.normalize();
        let normal = Vec3::Y * 0.8 - Vec3::new(surface.x, 0.0, surface.z).normalize() * 0.6;
        let up = normal.cross(right);
        scene.camera = crate::ExtractedCamera::from_pose_ortho(surface + normal * 20.0, -normal, up, 1.35, 1.5);
        scene.camera.clear_flags = crate::CameraClearFlags::SolidColor;
        let plane = |center: Vec3, scale: f32| Mat4::from_cols((right * scale).extend(0.0), normal.extend(0.0), (-up * scale).extend(0.0), center.extend(1.0));
        receiver.model = plane(surface, 0.2);
        caster.model = plane(surface * (1.0 + 0.045 / normal.dot(surface)), 0.055);
        scene.draws = vec![receiver, caster];
        scene.point_lights = vec![
            ExtractedPointLight { position: Vec3::ZERO, range: 18.0, color: Vec3::ONE, intensity: 2.0 * surface.length_squared() },
            // This light has priority for a shadow slot but cannot illuminate either mesh.
            ExtractedPointLight { position: -surface.normalize() * 12.0, range: 1.0, color: Vec3::ONE, intensity: 5_000.0 },
        ];
        let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
            let stats = renderer.render_urp_frame(scene, target(), None, None).unwrap().unwrap();
            assert_eq!((stats.local_lights_uploaded, stats.mesh_instances), (2, 1), "receiver at {surface:?}");
            let pixels = output.readback_rgba8(&gpu).unwrap();
            // Columns 47/48 cross the face blend. Row 19 samples the filtering footprint at the blocker edge.
            let probes = [(18u32, 32u32), (44, 32), (47, 32), (48, 32), (51, 32), (77, 32), (47, 19), (48, 19)];
            let green = probes.map(|(x, y)| {
                ((y - 1)..=(y + 1)).map(|row| u32::from(pixels[((row * SIZE[0] + x) * 4 + 1) as usize])).sum::<u32>() as f32 / 3.0
            });
            (stats.shadow_instances, green)
        };

        scene.point_light_sources.iter_mut().for_each(|source| source.cast_shadows = false);
        let (shadow_instances, lit) = render(&mut renderer, &scene);
        assert_eq!(shadow_instances, 0);
        assert!(lit.iter().all(|green| *green > 30.0), "receiver at {surface:?}, lit {lit:?}");
        let retained = |sample: [f32; 8]| std::array::from_fn::<_, 8, _>(|i| sample[i] / lit[i]);

        scene.point_light_sources[0].cast_shadows = true;
        scene.draws.truncate(1);
        let (shadow_instances, clear) = render(&mut renderer, &scene);
        assert!(shadow_instances >= 2, "receiver at {surface:?} must cast across the face boundary");
        let clear = retained(clear);
        assert!(clear.iter().all(|green| (1.0 - green).abs() <= 0.08), "receiver at {surface:?}, unobstructed {clear:?}");

        scene.draws.push(caster);
        assert_eq!(scene.point_shadow_status(light, &scene.camera, true), crate::PointShadowStatus::Assigned(0));
        let (shadow_instances, first_slot) = render(&mut renderer, &scene);
        assert!(shadow_instances >= 2, "blocker at {surface:?} must cast across the face boundary");
        scene.point_light_sources[1].cast_shadows = true;
        assert_eq!(scene.point_shadow_status(light, &scene.camera, true), crate::PointShadowStatus::Assigned(1));
        let (_, second_slot) = render(&mut renderer, &scene);

        let blocked = retained(first_slot);
        eprintln!("receiver at {surface:?}: lit {lit:?}, clear {clear:?}, atlas slot 0 {first_slot:?}, atlas slot 1 {second_slot:?}");
        assert!(first_slot.iter().zip(second_slot).all(|(a, b)| (a - b).abs() <= 3.0), "point shadow changed across atlas slots at {surface:?}");
        assert!(blocked[1..5].iter().all(|green| *green <= 0.60), "receiver at {surface:?}, occluded seam {blocked:?}");
        assert!([blocked[0], blocked[5]].iter().all(|green| (1.0 - green).abs() <= 0.06), "receiver at {surface:?}, side controls {blocked:?}");
        assert!(blocked[6..].iter().all(|green| (0.12..=0.96).contains(green)), "receiver at {surface:?}, blocker edge {blocked:?}");
        assert!((blocked[6] - blocked[7]).abs() <= 0.10, "receiver at {surface:?}, penumbra differs across the seam {blocked:?}");
    }
}

#[test]
fn sun_only_viewports_preserve_untouched_scene_shadow_depth() {
    use crate::pipeline_asset::ShadowResolution;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    // Exercise the editor policy even on a software adapter, which uses one shadow resolution.
    renderer.reuse_viewport_attachments = true;
    renderer.pool.set_idle_byte_budget(32 << 20);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.main_light_shadow_resolution = ShadowResolution::Res2048;
    scene.pipeline.additional_light_shadows = true;
    scene.point_lights = vec![ExtractedPointLight {
        position: Vec3::new(0.0, 3.0, 0.0), range: 10.0, color: Vec3::ONE, intensity: 7.0,
    }];
    let mut preview = ExtractedScene::material_preview(None, 1.5);
    let preview_model = preview.draws[0].model;
    let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
        let stats = renderer.render_urp_frame(scene, target(), None, None).unwrap().unwrap();
        (stats.shadow_draws, stats.reused_shadow_views)
    };
    assert_eq!(render(&mut renderer, &scene), (2, 0));
    let baseline = output.readback_rgba8(&gpu).unwrap();
    let scene_after_preview = if gpu.caps.is_software { (1, 6) } else { (0, 7) };
    for yaw in [0.3, 0.6] {
        preview.draws[0].model = Mat4::from_rotation_y(yaw) * preview_model;
        assert_eq!(render(&mut renderer, &preview), (1, 0));
        assert_eq!(render(&mut renderer, &scene), scene_after_preview);
        assert_eq!(output.readback_rgba8(&gpu).unwrap(), baseline);
    }

    preview.pipeline.main_light_shadow_resolution = scene.pipeline.main_light_shadow_resolution;
    assert_eq!(render(&mut renderer, &preview), (1, 0));
    assert_eq!(render(&mut renderer, &scene), (1, 6), "a reused physical CSM target was overwritten");
    assert_eq!(output.readback_rgba8(&gpu).unwrap(), baseline);

    preview.pipeline.additional_light_shadows = true;
    preview.point_lights = scene.point_lights.clone();
    preview.point_lights[0].position.x = 0.5;
    assert_eq!(render(&mut renderer, &preview), (2, 0));
    assert_eq!(render(&mut renderer, &scene), (2, 0), "an intervening local shadow write replaces the layer");
    assert_eq!(output.readback_rgba8(&gpu).unwrap(), baseline);

    preview.pipeline.additional_light_shadows = false;
    renderer.pool.clear();
    render(&mut renderer, &preview);
    assert_eq!(render(&mut renderer, &scene), (1, 6), "recreated transient storage cannot reuse the old sun depth");

    renderer.clear_custom_assets();
    render(&mut renderer, &preview);
    assert_eq!(render(&mut renderer, &scene), (2, 0), "an old material generation invalidates both depths");
    assert_eq!(render(&mut renderer, &scene), (0, 7));

    let mut replay = Trace { limit: Some(0), ..Default::default() };
    renderer.render_urp_with_debug(&preview, target(), Some(&mut replay));
    assert_eq!(replay.events[0].stage, "shadow_caster");
    assert_eq!(render(&mut renderer, &scene), (2, 0), "a partial debug submit clears both histories");
}

#[test]
fn static_shadows_reuse_only_live_unchanged_depth_views() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.additional_light_shadows = true;
    scene.point_lights = vec![ExtractedPointLight {
        position: Vec3::new(0.0, 3.0, 0.0), range: 10.0, color: Vec3::ONE, intensity: 7.0,
    }];
    let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
        let stats = renderer.render_urp_frame(scene, target(), None, None).unwrap().unwrap();
        (stats.shadow_draws, stats.reused_shadow_views)
    };
    assert_eq!(render(&mut renderer, &scene), (2, 0));
    let baseline = output.readback_rgba8(&gpu).unwrap();
    let mut timing = Trace { passes_only: true, ..Default::default() };
    let stats = renderer.render_urp_frame(&scene, target(), None, Some(&mut timing)).unwrap().unwrap();
    assert_eq!((stats.shadow_draws, stats.shadow_instances, stats.reused_shadow_views), (0, 0, 7));
    assert!(!timing.passes.iter().any(|(label, _)| label.starts_with("shadow_")));
    assert!(baseline == output.readback_rgba8(&gpu).unwrap());

    scene.point_lights[0].position.x += 0.5;
    assert_eq!(render(&mut renderer, &scene), (1, 1));
    scene.dir_light.as_mut().unwrap().direction = Vec3::new(0.8, -1.0, -0.5).normalize();
    assert_eq!(render(&mut renderer, &scene), (1, 6));
    scene.draws[0].base_color[0] *= 0.5;
    assert_eq!(render(&mut renderer, &scene), (0, 7), "opaque color changes cannot affect shadow depth");
    scene.draws[0].model = Mat4::from_translation(Vec3::X * 0.1) * scene.draws[0].model;
    assert_eq!(render(&mut renderer, &scene), (2, 5));
    scene.draws[0].tex_extra[2] = 0.5;
    assert_eq!(render(&mut renderer, &scene), (2, 5));
    scene.draws[0].uv_scale_offset[2] += 0.25;
    assert_eq!(render(&mut renderer, &scene), (2, 5));
    scene.draws[0].base_color[3] = 0.25;
    assert_eq!(render(&mut renderer, &scene), (2, 5));
    assert_eq!(render(&mut renderer, &scene), (0, 7));

    renderer.pool.clear();
    assert_eq!(render(&mut renderer, &scene), (1, 6), "only the transient atlas was replaced");
    renderer.release_frame_targets();
    assert_eq!(render(&mut renderer, &scene), (2, 0));
    renderer.clear_custom_assets();
    assert_eq!(render(&mut renderer, &scene), (2, 0));
    let mut replay = Trace { limit: Some(0), ..Default::default() };
    renderer.render_urp_with_debug(&scene, target(), Some(&mut replay));
    assert_eq!(replay.events[0].stage, "shadow_caster");
    assert_eq!(render(&mut renderer, &scene), (2, 0), "never cache an interrupted debug replay");
    scene.set_preview_skin_palette(&[]);
    assert_eq!(render(&mut renderer, &scene), (7, 0));
    assert_eq!(render(&mut renderer, &scene), (7, 0), "skin fallback is not a static caster");
}

#[test]
fn camera_stack_accumulates_mesh_work_only_from_rendered_members() {
    let mut stack = crate::CameraStackFrameStats2D::default();
    stack.members.resize(3, Default::default());
    assert!(stack.frame_2d().geometry.is_none());
    let stats = crate::GeometryFrameStats {
        mesh_draws: 2, mesh_instances: 4, mesh_triangles: 80, culled_meshes: 5,
        shadow_draws: 3, shadow_instances: 6, culled_shadow_instances: 7, reused_shadow_views: 2, local_lights_uploaded: 8,
        resolved_msaa_depth: true,
    };
    stack.members[0].world.geometry = Some(stats);
    stack.members[2].world.geometry = Some(stats);
    let total = stack.frame_2d().geometry.unwrap();
    assert_eq!((total.mesh_draws, total.saved_mesh_draws(), total.mesh_triangles, total.culled_meshes), (4, 4, 160, 10));
    assert_eq!((total.shadow_draws, total.shadow_instances, total.culled_shadow_instances, total.local_lights_uploaded), (6, 12, 14, 16));
    assert_eq!(total.reused_shadow_views, 4);
    assert!(!total.resolved_msaa_depth);
}

#[test]
fn dynamic_occlusion_lit_pixels_draw_count_and_visible_cast_shadow() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.5, 1.5);
    scene.dir_light = Some(ExtractedDirLight { source: None, cast_shadows: true, direction: Vec3::new(0.9, 0.1, -1.0).normalize(),
        color: Vec3::ONE, intensity: 4.0, ..Default::default() });
    scene.point_lights.clear();
    let mut world = me_ecs::World::new();
    let mut cube = |z: f32, scale: Vec3| {
        let mut draw = scene.draws[0];
        draw.entity = world.spawn_empty().id();
        draw.mesh_id = 0;
        draw.model = Mat4::from_translation(Vec3::new(0.0, 0.0, z)) * Mat4::from_scale(scale);
        draw
    };
    let mut subject = cube(-5.0, Vec3::splat(0.9));
    subject.dynamic_occlusion = false;
    let mut blocker = cube(-3.0, Vec3::new(2.0, 2.0, 0.3));
    blocker.render_flags[2] = 0.0;
    blocker.base_color = [0.1, 0.3, 0.8, 1.0];
    let mut receiver = cube(-7.0, Vec3::new(9.0, 6.0, 0.2));
    receiver.render_flags[2] = 0.0;
    scene.draws = vec![subject, blocker, receiver];
    let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
        let stats = renderer.render_urp_frame(scene, target(), None, None).unwrap().unwrap();
        (stats, output.readback_rgba8(&gpu).unwrap())
    };
    let (stats, baseline) = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.mesh_instances, stats.culled_meshes), (1, 3, 0));
    scene.draws[0].dynamic_occlusion = true;
    let (stats, optimized) = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.mesh_instances, stats.culled_meshes), (1, 2, 1));
    let mut timing = Trace { passes_only: true, ..Default::default() };
    assert_eq!(renderer.render_urp_frame(&scene, target(), None, Some(&mut timing)).unwrap(), Some(stats));
    assert!(!timing.passes.is_empty() && timing.events.is_empty());
    assert!(optimized == baseline, "hidden color draw changed the final frame");
    // Truncated debug replays need to inspect both colors, including objects drawn
    // before the occluder. Check the actual indexed submissions and shadow pass.
    let mut trace = Trace::default();
    renderer.render_urp_with_debug(&scene, target(), Some(&mut trace));
    assert_eq!(trace.events.iter().filter(|e| e.stage == "pbr_opaque").count(), 3);
    assert!(trace.events.iter().any(|e| e.stage == "shadow_caster" && e.mesh.is_some_and(|m| m.entity == subject.entity)));
    scene.draws[0].render_flags[2] = 0.0;
    let (_, unshadowed) = render(&mut renderer, &scene);
    assert!(optimized.chunks_exact(4).zip(unshadowed.chunks_exact(4)).filter(|(a,b)| a[..3].iter().zip(&b[..3]).any(|(a,b)| a.abs_diff(*b) > 4)).count() > 4,
        "fixture must expose the hidden mesh's cast shadow on the wall");
    scene.draws[0].model = Mat4::from_translation(Vec3::new(1.1, 0.0, 0.0)) * subject.model;
    let (stats, exposed) = render(&mut renderer, &scene);
    assert_eq!((stats.mesh_draws, stats.mesh_instances, stats.culled_meshes), (1, 3, 0));
    scene.draws.remove(0);
    let (_, removed) = render(&mut renderer, &scene);
    assert!(exposed != removed, "partially visible subject must contribute pixels");
}

#[test]
fn directional_receiver_controls_change_pixels_without_rebuilding_shadow_depth() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.5, 1.5);
    scene.point_lights.clear();
    let sun = ExtractedDirLight { cast_shadows: true, direction: Vec3::new(0.9, 0.1, -1.0).normalize(), color: Vec3::ONE, intensity: 4.0,
        shadow_distance: Some(12.0), ..Default::default() };
    let mut caster = scene.draws[0];
    caster.mesh_id = 0;
    caster.model = Mat4::from_translation(Vec3::NEG_Z * 5.0);
    caster.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;
    let mut wall = caster;
    wall.model = Mat4::from_translation(Vec3::NEG_Z * 7.0) * Mat4::from_scale(Vec3::new(9.0, 6.0, 0.2));
    wall.render_flags[2] = 0.0;
    scene.draws = vec![caster, wall];
    let mut render = |light: ExtractedDirLight| {
        scene.dir_light = Some(light);
        let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        let stats = renderer.render_urp_frame(&scene, target, None, None).unwrap().unwrap();
        (stats, output.readback_rgba8(&gpu).unwrap())
    };
    let (initial, dark) = render(sun);
    assert_eq!(initial.shadow_draws, 1);
    let (cached, dim) = render(ExtractedDirLight { shadow_strength: Some(0.65), ..sun });
    assert_eq!((cached.shadow_draws, cached.reused_shadow_views), (0, 1));
    let (biased, changed) = render(ExtractedDirLight { shadow_bias: Some(0.05), ..sun });
    assert_eq!((biased.shadow_draws, biased.reused_shadow_views), (0, 1));
    assert!(dark != changed);
    let (offset, moved) = render(ExtractedDirLight { shadow_normal_bias: Some(1.0), ..sun });
    assert_eq!((offset.shadow_draws, offset.reused_shadow_views), (0, 1));
    assert!(dark != moved);
    let (near, beyond) = render(ExtractedDirLight { shadow_distance: Some(6.0), ..sun });
    assert_eq!(near.reused_shadow_views, 0);
    let (off, lit) = render(ExtractedDirLight { shadow_strength: Some(0.0), ..sun });
    assert_eq!(off.shadow_draws, 0);
    assert!(beyond == lit, "receivers outside the authored range must remain lit");
    assert!(dark.iter().zip(&dim).zip(&lit).filter(|((a,b),c)| a < b && b < c).count() > 12);
}
