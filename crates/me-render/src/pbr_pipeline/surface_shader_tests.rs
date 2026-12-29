use super::*;
use me_asset::surface_shader::Program;
use std::sync::Arc;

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
    let mut draw = scene.draws[0];
    draw.mesh_id = 0;
    draw.base_color = [1.0; 4];
    draw.metallic_roughness_model = [0.0, 0.5, 2.0, 0.0];
    draw.emissive = [0.0; 4];
    draw.tex_extra[2] = 0.5;
    scene.draws = [-0.65, 0.65].map(|x| {
        draw.entity = world.spawn_empty().id();
        draw.model = Mat4::from_translation(Vec3::new(x, 0.0, -3.0)) * Mat4::from_scale(Vec3::splat(0.65));
        draw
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
