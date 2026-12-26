use super::{ExtractedScene, FrameTarget, GpuDevice, GpuDeviceConfig, Mat4, OffscreenCaptureTarget, SIZE, SceneRenderer, Trace, Vec3};

#[test]
#[ignore = "requires a hardware graphics adapter"]
fn directional_opaque_depth_matches_individual_draws_with_cutout() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    assert!(!gpu.caps.is_software, "directional depth regression requires hardware");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let depth = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let pipelines = renderer.shared_pipelines().clone();
    assert!(!pipelines.directional_shadow_depth_pipeline_initialized(), "loading shared pipelines must keep the depth-only pipeline lazy");
    let mut scene = ExtractedScene::material_preview(None, SIZE[0] as f32 / SIZE[1] as f32);
    let light = scene.dir_light.as_mut().unwrap();
    light.direction = Vec3::new(0.0, -1.0, -0.5).normalize();
    light.shadow_distance = Some(6.0);

    let mut opaque = scene.draws[0];
    opaque.mesh_id = 0;
    opaque.model = Mat4::from_translation(Vec3::NEG_X * 0.5) * Mat4::from_scale(Vec3::splat(0.6));
    let mut cutout = crate::ExtractedMeshDraw { model: Mat4::from_translation(Vec3::X) * opaque.model, ..opaque };
    cutout.metallic_roughness_model[3] = 0.0; // Solid white fallback albedo layer.
    cutout.tex_extra[2] = 0.5;
    scene.draws = vec![opaque, cutout];

    let mut render = |scene: &ExtractedScene, passes_only, draws| {
        renderer.release_frame_targets();
        let mut trace = Trace { passes_only, directional_depth: Some(&depth), ..Default::default() };
        let frame = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        let stats = renderer.render_urp_frame(scene, frame, None, Some(&mut trace)).unwrap().unwrap();
        assert!(trace.directional_size.is_some(), "expected a fresh directional depth pass");
        assert_eq!((stats.shadow_draws, stats.shadow_instances, stats.reused_shadow_views), (draws, draws, 0));
        if !passes_only {
            let casters = trace.events.iter().filter(|event| event.stage == "shadow_caster");
            assert!(casters.map(|event| event.pipeline.unwrap().label).eq(["me-render-shadow-pipe"; 2]), "the reference must use the fragment pipeline for both casters");
        }
        depth.readback_rgba8(&gpu).unwrap()
    };

    let references = [0.0, 1.0].map(|alpha| {
        scene.draws[1].base_color[3] = alpha;
        render(&scene, false, 2)
    });
    assert!(!pipelines.directional_shadow_depth_pipeline_initialized(), "individual draws must use the fragment pipeline");

    // Keep both objects in the scene so all captures use the same shadow projection.
    scene.draws[0].render_flags[2] = 0.0;
    render(&scene, true, 1);
    assert!(!pipelines.directional_shadow_depth_pipeline_initialized(), "a cutout-only batch must use the fragment pipeline");
    scene.draws[0] = opaque;
    scene.draws[1].render_flags[2] = 0.0;
    let opaque_depth = render(&scene, true, 1);
    assert!(pipelines.directional_shadow_depth_pipeline_initialized(), "a regular opaque batch must activate the depth-only pipeline");
    assert!(opaque_depth.chunks_exact(4).any(|pixel| pixel[0] < 255), "opaque caster must write depth");
    scene.draws[1] = cutout;
    for (alpha, reference) in [0.0, 1.0].into_iter().zip(references) {
        scene.draws[1].base_color[3] = alpha;
        let normal = render(&scene, true, 2);
        assert!(normal == reference, "directional depth differs from individual draws at alpha {alpha}");
        if alpha == 0.0 {
            assert!(normal == opaque_depth, "discarded cutout added depth");
        } else {
            let added = normal.chunks_exact(4).zip(opaque_depth.chunks_exact(4)).filter(|(drawn, control)| drawn[0] < 255 && control[0] == 255).count();
            assert!(added > 0, "accepted cutout added no depth outside the opaque silhouette");
            eprintln!("Directional CSM on {}: matched both draw paths, cutout added {added} depth samples", gpu.adapter.get_info().name);
        }
    }
}
