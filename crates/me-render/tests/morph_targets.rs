use me_base::Vec3;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::pbr_pipeline::SceneRenderer;
use me_render::{ExtractedCamera, ExtractedDirLight, ExtractedScene, primitives::create_cube_mesh};

#[test]
fn gpu_morph_target_weight_shifts_rendered_pixels_and_shadows() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);

    let cube = create_cube_mesh(0.5);
    let vertex_count = cube.vertices.len() as u32;
    let mesh_id = renderer.upload_named_mesh("MorphCube", None, &cube).expect("upload");
    let pos_deltas = vec![[1.2, 0.0, 0.0]; cube.vertices.len()];
    let norm_deltas = vec![[0.0, 0.0, 0.0]; cube.vertices.len()];
    renderer.register_morph_targets(mesh_id, vertex_count, &[(&pos_deltas, &norm_deltas)]);

    let mut scene = ExtractedScene::material_preview(None, 160.0 / 120.0);
    scene.camera = ExtractedCamera::from_pose_perspective(
        Vec3::new(0.0, 0.0, 4.5),
        Vec3::NEG_Z,
        Vec3::Y,
        45.0,
        160.0 / 120.0,
        0.1,
        50.0,
    );
    scene.dir_light = Some(ExtractedDirLight {
        source: None,
        direction: Vec3::new(-0.3, -0.8, -0.5).normalize(),
        color: Vec3::ONE,
        intensity: 3.0,
        cast_shadows: true,
        ..Default::default()
    });
    scene.draws[0].mesh_id = mesh_id;
    scene.draws[0].base_color = [0.9, 0.3, 0.15, 1.0];
    scene.draws[0].morph_weights = vec![0.0];
    let (base_rgba, _) = renderer.render_headless_capture(&scene, 160, 120).expect("base render");

    scene.draws[0].morph_weights = vec![1.0];
    let (morphed_rgba, _) = renderer.render_headless_capture(&scene, 160, 120).expect("morphed render");

    let changed = base_rgba
        .chunks_exact(4)
        .zip(morphed_rgba.chunks_exact(4))
        .filter(|(a, b)| a[0].abs_diff(b[0]) > 10 || a[1].abs_diff(b[1]) > 10 || a[2].abs_diff(b[2]) > 10)
        .count();
    assert!(changed > 200, "morph weight 1.0 must visibly displace mesh pixels, changed={changed}");
}
