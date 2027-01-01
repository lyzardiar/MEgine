use super::{ExtractedDirLight, ExtractedScene, FrameTarget, GpuDevice, GpuDeviceConfig, Mat4, OffscreenCaptureTarget, SIZE, SceneRenderer, Vec3};

#[test]
fn backlit_directional_shadows_follow_mapped_normals_and_leaf_transmission() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    renderer.configure_textures_for_scene([1, 1, 0, 0], (4, 4, 4, 4));
    let normal = renderer.upload_normal_rgba(4, 4, &[255, 128, 128, 255].repeat(16));
    let leaf = renderer.upload_albedo_rgba(4, 4, &[205, 182, 103, 0, 205, 182, 103, 0, 205, 182, 103, 255, 205, 182, 103, 255].repeat(4));
    assert!(normal > 0 && leaf > 0);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = crate::ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 45.0, 1.5, 0.1, 40.0);
    scene.point_lights.clear();
    scene.pipeline.anti_aliasing = crate::pipeline_asset::AntiAliasingMode::Disabled;
    scene.env.bloom_enabled = false;
    scene.env.ssao_enabled = false;
    scene.env.background_enabled = false;
    scene.env.ibl_intensity = 0.0;
    scene.pipeline.cas_sharpness = 0.0;
    let toward = Vec3::new(0.8, 0.0, -0.6);
    scene.dir_light = Some(ExtractedDirLight { direction: -toward, intensity: 5.0, color: Vec3::ONE, cast_shadows: true,
        shadow_strength: Some(1.0), shadow_distance: Some(16.5), shadow_bias: Some(0.0), shadow_normal_bias: Some(0.0), ..Default::default() });
    let mut world = me_ecs::World::new();
    let mut quad = scene.draws[0].clone();
    quad.entity = world.spawn_empty().id();
    quad.mesh_id = 5;
    let center = Vec3::NEG_Z * 3.0;
    quad.model = Mat4::from_translation(center) * Mat4::from_scale(Vec3::splat(1.59));
    quad.base_color = [0.55, 0.49, 0.40, 1.0];
    quad.render_flags = [1.0, 1.0, 0.0, 0.0];
    let mut blocker = quad.clone();
    blocker.entity = world.spawn_empty().id();
    blocker.mesh_id = 0;
    blocker.model = Mat4::from_translation(center + toward * 1.51 + Vec3::X * 0.25) * Mat4::from_scale(Vec3::splat(0.67));
    blocker.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;
    // The geometric normal faces away from the sun. The mapped surface and the leaf still receive a shadow.
    for (model, map, cutout) in [(0, 0, 0), (3, 0, 0), (0, normal, 0), (3, normal, 0), (0, 0, leaf)] {
        quad.metallic_roughness_model = [0.0, 0.65, model as f32, cutout as f32];
        quad.emissive = [0.0, 0.0, 0.0, map as f32];
        quad.tex_extra = if cutout > 0 { [0.0, 0.0, 0.5, 1.0] } else { [0.0; 4] };
        scene.draws = vec![quad.clone(), blocker.clone()];
        let [on, off] = [1.0, 0.0].map(|receive| {
            scene.draws[0].render_flags[0] = receive;
            let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
            let stats = renderer.render_urp_frame(&scene, target, None, None).unwrap().unwrap();
            assert_eq!(stats.mesh_instances, 1);
            assert!(stats.shadow_draws > 0 || stats.reused_shadow_views > 0);
            output.readback_rgba8(&gpu).unwrap()
        });
        if map == 0 && cutout == 0 {
            assert!(on == off, "backlit model {model} must be unaffected by shadow reception");
        } else {
            let darker = on.chunks_exact(4).zip(off.chunks_exact(4)).filter(|(a, b)| a[1] < b[1]).count();
            assert!(darker > 12, "model={model}, normal={map}, leaf={cutout}: {darker} shadow pixels");
        }
    }
}
