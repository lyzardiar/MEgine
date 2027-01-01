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

    let mut opaque = scene.draws[0].clone();
    opaque.mesh_id = 0;
    opaque.model = Mat4::from_translation(Vec3::NEG_X * 0.5) * Mat4::from_scale(Vec3::splat(0.6));
    let mut cutout = crate::ExtractedMeshDraw { model: Mat4::from_translation(Vec3::X) * opaque.model, ..opaque.clone() };
    cutout.metallic_roughness_model[3] = 0.0; // Solid white fallback albedo layer.
    cutout.tex_extra[2] = 0.5;
    scene.draws = vec![opaque.clone(), cutout.clone()];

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

#[test]
#[ignore = "requires a hardware graphics adapter"]
fn directional_csm_uploads_only_when_depth_is_rebuilt() {
    use crate::pbr_pipeline::csm::CsmPlan;
    use crate::pbr_resources::{MAX_CSM_CASCADES, ShadowPassUniform};
    use me_gpu::wgpu;

    const ATLAS: u32 = 2048;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    assert!(!gpu.caps.is_software, "four cascades require a hardware adapter");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let depth = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    renderer.shared_pipelines();
    // Keep the production layout and add COPY_SRC only to these test uniforms.
    let vp_size = std::mem::size_of::<ShadowPassUniform>() as u64;
    let pipelines = std::sync::Arc::get_mut(renderer.pipelines.as_mut().unwrap()).unwrap();
    pipelines.dir_shadow_vp_bufs = std::array::from_fn(|_| gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("csm test cascade uniform"), size: vp_size, mapped_at_creation: false,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
    }));
    let pipelines = renderer.shared_pipelines().clone();
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("csm test cascade readback"), size: vp_size * MAX_CSM_CASCADES as u64, mapped_at_creation: false,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    });
    let read_vps = || {
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for (index, buffer) in pipelines.dir_shadow_vp_bufs.iter().enumerate() {
            encoder.copy_buffer_to_buffer(buffer, 0, &readback, index as u64 * vp_size, vp_size);
        }
        gpu.queue.submit(Some(encoder.finish()));
        let slice = readback.slice(..);
        let (send, receive) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| send.send(result).unwrap());
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        receive.recv().unwrap().unwrap();
        let bytes = slice.get_mapped_range().unwrap().to_vec();
        readback.unmap();
        bytes
    };
    let sentinel = ShadowPassUniform { light_vp: Mat4::from_translation(Vec3::X * 10_000.0).to_cols_array_2d(), wind_params: [0.0; 4], wind_extra: [0.0; 4] };
    let sentinels = [sentinel; MAX_CSM_CASCADES];
    let poison_vps = || {
        for buffer in &pipelines.dir_shadow_vp_bufs {
            gpu.queue.write_buffer(buffer, 0, bytemuck::bytes_of(&sentinel));
        }
    };

    let aspect = SIZE[0] as f32 / SIZE[1] as f32;
    let mut scene = ExtractedScene::material_preview(None, aspect);
    scene.camera = crate::ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, aspect, 0.1, 100.0);
    scene.point_lights.clear();
    scene.pipeline.main_light_shadow_resolution = crate::pipeline_asset::ShadowResolution::Res2048;
    let light = scene.dir_light.as_mut().unwrap();
    light.direction = Vec3::new(-0.65, -1.0, -0.30).normalize();
    light.shadow_distance = Some(60.0);
    let cube = crate::ExtractedMeshDraw { mesh_id: 0, ..scene.draws[0].clone() };
    scene.draws = [3.0, 10.0, 22.0, 44.0].into_iter().flat_map(|distance| {
        [-0.3, -0.1, 0.12, 0.33].map(|x| crate::ExtractedMeshDraw {
            model: Mat4::from_translation(Vec3::new(x * distance, (x + 0.1) * distance * 0.4, -distance))
                * Mat4::from_scale(Vec3::splat(distance * 0.16)),
            ..cube.clone()
        })
    }).collect();

    let expected_vps = |scene: &ExtractedScene| {
        let sun = scene.dir_light.unwrap();
        let csm = CsmPlan::build(&scene.camera, SIZE, sun.direction, scene.pipeline.shadow_distance, sun.shadow_distance, ATLAS, scene.draws.len());
        assert_eq!(csm.cascade_count, MAX_CSM_CASCADES);
        let (wind_params, mut wind_extra) = scene.env.foliage_wind.to_gpu_uniforms();
        wind_extra[1] = if scene.surface_time.is_finite() { scene.surface_time.max(0.0) } else { 0.0 };
        csm.light_vps.map(|light_vp| ShadowPassUniform { light_vp, wind_params, wind_extra })
    };
    let mut render = |scene: &ExtractedScene, passes_only| {
        let mut trace = Trace { passes_only, directional_depth: Some(&depth), ..Default::default() };
        let frame = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        let stats = renderer.render_urp_frame(scene, frame, None, Some(&mut trace)).unwrap().unwrap();
        let atlas = trace.directional_size.map(|size| {
            assert_eq!(size, [ATLAS; 2]);
            depth.readback_rgba8(&gpu).unwrap()
        });
        (stats, atlas, output.readback_rgba8(&gpu).unwrap())
    };

    poison_vps();
    let (cold, cold_atlas, cold_color) = render(&scene, true);
    assert!(cold.shadow_draws > 0 && cold.shadow_draws < cold.shadow_instances, "CSM must use real instanced draws");
    assert_eq!(cold.reused_shadow_views, 0);
    let cold_atlas = cold_atlas.expect("cold CSM depth");
    let initial_vps = expected_vps(&scene);
    assert_eq!(read_vps().as_slice(), bytemuck::bytes_of(&initial_vps));

    poison_vps();
    let (warm, warm_atlas, warm_color) = render(&scene, true);
    assert_eq!((warm.shadow_draws, warm.shadow_instances, warm.reused_shadow_views), (0, 0, MAX_CSM_CASCADES));
    assert!(warm_atlas.is_none() && warm_color == cold_color);
    assert_eq!(read_vps().as_slice(), bytemuck::bytes_of(&sentinels), "cache hit uploaded CSM uniforms");

    scene.dir_light.as_mut().unwrap().direction = Vec3::new(0.65, -1.0, 0.25).normalize();
    let (moved, moved_atlas, moved_color) = render(&scene, true);
    assert!(moved.shadow_draws > 0 && moved.shadow_draws < moved.shadow_instances);
    assert_eq!(moved.reused_shadow_views, 0);
    let moved_atlas = moved_atlas.expect("changed light must redraw CSM depth");
    let moved_vps = expected_vps(&scene);
    assert_eq!(read_vps().as_slice(), bytemuck::bytes_of(&moved_vps), "changed light left a stale cascade uniform");

    let mut changed_samples = [0; MAX_CSM_CASCADES];
    let mut rendered_samples = [[0; MAX_CSM_CASCADES]; 2];
    let width = SIZE[0] as usize;
    let height = SIZE[1] as usize;
    for (pixel, (before, after)) in cold_atlas.chunks_exact(4).zip(moved_atlas.chunks_exact(4)).enumerate() {
        let cascade = 2 * (pixel / width / (height / 2)) + pixel % width / (width / 2);
        rendered_samples[0][cascade] += usize::from(before[0] < 255);
        rendered_samples[1][cascade] += usize::from(after[0] < 255);
        changed_samples[cascade] += usize::from(before[0] != after[0]);
    }
    assert!(rendered_samples.into_iter().flatten().all(|count| count > 0), "empty cascade: {rendered_samples:?}");
    assert!(changed_samples.iter().all(|&count| count > 0), "unchanged cascade: {changed_samples:?}");

    poison_vps();
    let (warm, warm_atlas, warm_color) = render(&scene, true);
    assert_eq!((warm.shadow_draws, warm.shadow_instances, warm.reused_shadow_views), (0, 0, MAX_CSM_CASCADES));
    assert!(warm_atlas.is_none() && warm_color == moved_color);
    assert_eq!(read_vps().as_slice(), bytemuck::bytes_of(&sentinels), "second cache hit uploaded CSM uniforms");

    let (replay, replay_atlas, _) = render(&scene, false);
    assert_eq!((replay.shadow_draws, replay.shadow_instances, replay.reused_shadow_views), (moved.shadow_instances, moved.shadow_instances, 0));
    assert_eq!(read_vps().as_slice(), bytemuck::bytes_of(&moved_vps), "replay left a stale cascade uniform");
    assert!(replay_atlas.unwrap() == moved_atlas, "instanced and individual draws produced different CSM depth");
    eprintln!("CSM on {}: 4 cascades, refreshed VP buffers cold/warm/moved/warm/replay=4/0/4/0/4, cold draws/instances={}/{}, changed depth samples={changed_samples:?}",
        gpu.adapter.get_info().name, cold.shadow_draws, cold.shadow_instances);
}
