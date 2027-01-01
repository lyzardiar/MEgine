use super::*;

#[test]
fn point_shadow_dirty_faces_preserve_cached_depth() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let depth = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.additional_light_shadows = true;
    scene.pipeline.fallback_directional_light = false;
    scene.env.ssao_enabled = false;
    scene.dir_light = None;
    scene.point_lights = vec![ExtractedPointLight { position: Vec3::ZERO, range: 10.0, color: Vec3::ONE, intensity: 8.0 }];

    let mut cube = scene.draws[0].clone();
    cube.mesh_id = 0;
    cube.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;
    let caster = |face: Vec3| crate::ExtractedMeshDraw {
        model: Mat4::from_translation(face * 2.0) * Mat4::from_scale(Vec3::splat(0.5)), ..cube.clone()
    };
    let set_casters = |scene: &mut ExtractedScene, moving: Option<Vec3>| {
        scene.draws = vec![caster(Vec3::NEG_X)];
        scene.draws.extend(moving.map(caster));
    };
    let sample = |pixels: &[u8], x: usize, y: usize| pixels[(y * SIZE[0] as usize + x) * 4];
    let mut render = |scene: &ExtractedScene, passes_only| {
        let mut trace = Trace { passes_only, expected_culled: 2, local_depth: Some(&depth), ..Default::default() };
        let stats = renderer.render_urp_frame(scene, target(), None, Some(&mut trace)).unwrap().unwrap();
        let local_passes: Vec<_> = trace.passes.iter().filter(|(label, _)| label.starts_with("shadow_local_pass[")).collect();
        assert!(local_passes.len() <= 1);
        let pixels = local_passes.first().map(|(label, graph)| {
            assert_eq!(label, "shadow_local_pass[0]");
            assert_eq!(graph.as_deref(), Some("shadow_csm"));
            depth.readback_rgba8(&gpu).unwrap()
        });
        ((stats.shadow_draws, stats.shadow_instances, stats.reused_shadow_views), trace.local_depth_load, pixels)
    };

    // Keep the -X caster static while the other caster crosses from +X to -Z and then leaves.
    let cases = [
        (Some(Vec3::X), (2, 2, 0), wgpu::LoadOp::Clear(1.0), [true, true, false]),
        (Some(Vec3::NEG_Z), (1, 1, 4), wgpu::LoadOp::Load, [false, true, true]),
        (None, (0, 0, 5), wgpu::LoadOp::Load, [false, true, false]),
    ];
    let mut depths = Vec::new();
    for (index, &(moving, expected, load, occupied)) in cases.iter().enumerate() {
        set_casters(&mut scene, moving);
        let (stats, actual_load, pixels) = render(&scene, true);
        assert_eq!(stats, expected);
        assert_eq!(actual_load, Some(load));
        let pixels = pixels.expect("dirty point slot encodes one local pass");
        // Sample the centers of the +X, -X and -Z tiles in the 3-by-2 atlas.
        let actual = [sample(&pixels, 16, 10), sample(&pixels, 48, 10), sample(&pixels, 80, 32)];
        assert_eq!(actual.map(|value| value < 250), occupied, "sampled depths: {actual:?}");
        depths.push(pixels);
        if index == 0 {
            assert_eq!(render(&scene, true), ((0, 0, 6), None, None), "six reused faces skip the slot pass");
        }
    }

    for ((moving, ..), cached) in cases.into_iter().zip(depths) {
        set_casters(&mut scene, moving);
        let (stats, load, pixels) = render(&scene, false);
        let draws = 1 + usize::from(moving.is_some());
        assert_eq!(stats, (draws, draws, 0), "full draw capture re-encodes the complete point slot");
        assert_eq!(load, Some(wgpu::LoadOp::Clear(1.0)));
        assert!(pixels.as_ref() == Some(&cached), "cached atlas differs from the full redraw");
    }
}
