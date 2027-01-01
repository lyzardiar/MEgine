use super::*;

#[test]
#[ignore = "requires a Windows hardware Vulkan adapter with native indexed multi-draw"]
fn indexed_mdi_matches_frame_debug_across_consecutive_cameras() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let info = gpu.adapter.get_info();
    assert_eq!(info.backend, wgpu::Backend::Vulkan, "adapter: {info:?}");
    assert!(gpu.caps.supports_multi_draw_indirect && !gpu.caps.is_software, "adapter does not meet the MDI device filter: {info:?}");

    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.env.background_enabled = false;
    scene.env.ssao_enabled = false;
    scene.point_lights.clear();
    scene.pipeline.anti_aliasing = crate::AntiAliasingMode::Disabled;
    let sun = scene.dir_light.as_mut().unwrap();
    sun.direction = Vec3::new(-0.3, -1.0, -0.3).normalize();
    sun.shadow_distance = Some(5.0);
    let views = [(-4.5, 5usize), (4.5, 4)];
    let mut draw = scene.draws[0].clone();
    draw.render_flags[0] = 1.0;
    draw.dynamic_occlusion = false;
    draw.tex_extra[2] = 0.0;
    // Both paths use the same shadow pipeline. Alternating meshes keep each packet a separate draw.
    draw.tex_extra[3] = 1.0;
    scene.draws.clear();
    for (view, (center, count)) in views.into_iter().enumerate() {
        for i in 0..count {
            let x = center + (i as f32 - (count - 1) as f32 * 0.5) * 0.55;
            let model = Mat4::from_translation(Vec3::new(x, (i % 2) as f32 * 0.20, 0.0)) * Mat4::from_scale(Vec3::splat(0.46));
            let base_color = if view == 0 { [1.0, 0.1 + i as f32 * 0.12, 0.05, 1.0] } else { [0.05, 0.1 + i as f32 * 0.12, 1.0, 1.0] };
            scene.draws.push(crate::ExtractedMeshDraw { mesh_id: ((view + i) % 2) as u32, model, base_color, ..draw.clone() });
        }
    }

    let make_target = |_| OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mdi_outputs = views.map(make_target);
    let direct_outputs = views.map(make_target);
    let mut renderer = SceneRenderer::new(gpu.clone(), mdi_outputs[0].format);
    let mut render_views = |outputs: &[OffscreenCaptureTarget; 2], passes_only| {
        let stats: [_; 2] = std::array::from_fn(|view| {
            let (center, visible) = views[view];
            let eye = Vec3::new(center, 0.15, 3.2);
            let forward = Vec3::new(if view == 0 { 0.08 } else { -0.08 }, 0.0, -1.0);
            scene.camera = crate::ExtractedCamera::from_pose_perspective(eye, forward, Vec3::Y, 45.0, 1.5, 0.1, 12.0);
            let output = &outputs[view];
            let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
            let mut trace = Trace { passes_only, expected_culled: 2, ..Default::default() };
            let stats = renderer.render_urp_frame(&scene, target, None, Some(&mut trace)).unwrap().unwrap();
            assert_eq!((stats.mesh_draws, stats.mesh_instances), (visible, visible), "camera {view}");
            if !passes_only {
                assert_eq!(trace.events.iter().filter(|e| e.stage == "pbr_opaque").count(), visible, "camera {view}");
                assert_eq!(trace.events.iter().filter(|e| e.stage == "shadow_caster").count(), stats.shadow_draws, "camera {view}");
            }
            stats
        });
        // Readbacks wait for the GPU. Submit both cameras before reading either output.
        let pixels = outputs.each_ref().map(|output| output.readback_rgba8(&gpu).unwrap());
        (stats, pixels)
    };
    let (mdi_stats, mdi_pixels) = render_views(&mdi_outputs, true);
    let (direct_stats, direct_pixels) = render_views(&direct_outputs, false);
    assert!(mdi_pixels[0] != mdi_pixels[1], "the two camera outputs must differ");
    for view in 0..views.len() {
        let mdi = mdi_stats[view];
        assert!(mdi.mesh_mdi_calls > 0 && mdi.mesh_mdi_draws >= 4, "camera {view}: {mdi:?}");
        assert!(mdi.shadow_mdi_calls > 0 && mdi.shadow_mdi_draws >= 4, "camera {view}: {mdi:?}");
        let expected = crate::GeometryFrameStats { mesh_mdi_calls: 0, mesh_mdi_draws: 0, shadow_mdi_calls: 0, shadow_mdi_draws: 0, ..mdi };
        assert_eq!(direct_stats[view], expected, "camera {view}");
        let pixels = &mdi_pixels[view];
        assert!(pixels.chunks_exact(4).any(|pixel| pixel != &pixels[..4]), "camera {view} must show geometry");
        let differences = pixels.chunks_exact(4).zip(direct_pixels[view].chunks_exact(4)).filter(|(mdi, direct)| mdi != direct).count();
        assert_eq!(differences, 0, "camera {view}: MDI and Frame Debug pixels differ");
        println!("camera {view}: forward {}/{} MDI calls/draws, shadow {}/{}, pixel differences {differences}",
            mdi.mesh_mdi_calls, mdi.mesh_mdi_draws, mdi.shadow_mdi_calls, mdi.shadow_mdi_draws);
    }
}
