use super::*;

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
        mesh_draws: 8, mesh_mdi_calls: 1, mesh_mdi_draws: 4, mesh_instances: 10, mesh_triangles: 80, culled_meshes: 5, occluded_meshes: 0,
        shadow_draws: 9, shadow_mdi_calls: 2, shadow_mdi_draws: 8, shadow_instances: 12, culled_shadow_instances: 7, reused_shadow_views: 2, local_lights_uploaded: 8,
        resolved_msaa_depth: true,
    };
    stack.members[0].world.geometry = Some(stats);
    stack.members[2].world.geometry = Some(stats);
    let total = stack.frame_2d().geometry.unwrap();
    assert_eq!((total.mesh_draws, total.saved_mesh_draws(), total.mesh_triangles, total.culled_meshes), (16, 4, 160, 10));
    assert_eq!((total.shadow_draws, total.shadow_instances, total.culled_shadow_instances, total.local_lights_uploaded), (18, 24, 14, 16));
    assert_eq!((total.mesh_mdi_calls, total.mesh_mdi_draws, total.shadow_mdi_calls, total.shadow_mdi_draws), (2, 8, 4, 16));
    assert_eq!(total.reused_shadow_views, 4);
    assert!(!total.resolved_msaa_depth);
}

#[test]
fn dynamic_occlusion_lit_pixels_draw_count_and_visible_cast_shadow() {
    let mut gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    // Exercise the deterministic CPU coarse fallback contract on any adapter.
    std::sync::Arc::get_mut(&mut gpu).unwrap().caps.is_software = true;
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
        let mut draw = scene.draws[0].clone();
        draw.entity = world.spawn_empty().id();
        draw.mesh_id = 0;
        draw.model = Mat4::from_translation(Vec3::new(0.0, 0.0, z)) * Mat4::from_scale(scale);
        draw
    };
    let mut subject = cube(-5.0, Vec3::splat(0.9));
    // Parallel front faces share the same lighting in this orthographic view.
    subject.base_color = [0.02, 0.7, 0.02, 1.0];
    subject.dynamic_occlusion = false;
    let mut blocker = cube(-3.0, Vec3::new(2.0, 2.0, 0.3));
    blocker.render_flags[2] = 0.0;
    blocker.base_color = [0.1, 0.3, 0.8, 1.0];
    let mut receiver = cube(-7.0, Vec3::new(9.0, 6.0, 0.2));
    receiver.render_flags[2] = 0.0;
    scene.draws = vec![subject.clone(), blocker, receiver];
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
    // Sample inside the exposed strip (world x = 1.0..1.55), away from both edges.
    for y in 29..35 {
        let i = (y * SIZE[0] as usize + 64) * 4;
        assert!(exposed[i + 1] > exposed[i].saturating_add(8) && removed[i] > exposed[i].saturating_add(8),
            "expected green subject over neutral wall at (64, {y}): {:?} vs {:?}", &exposed[i..i + 3], &removed[i..i + 3]);
    }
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
    let mut caster = scene.draws[0].clone();
    caster.mesh_id = 0;
    caster.model = Mat4::from_translation(Vec3::NEG_Z * 5.0);
    caster.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;
    let mut wall = caster.clone();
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
