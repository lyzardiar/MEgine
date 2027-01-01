use super::frame_debug_3d::{DebugEvent, DebugPass, FrameDebug3d};
use super::SceneRenderer;
use crate::{CameraClearFlags, ExtractedCamera, ExtractedPointLight, ExtractedScene, FrameTarget, GeometryFrameStats, PointLightSource, PointShadowStatus, ShadowCastingMode};
use me_base::{Mat4, Vec3};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};

const SIZE: [u32; 2] = [96, 64];

#[derive(Default)]
struct LocalPasses(usize);

impl FrameDebug3d for LocalPasses {
    fn captures_draw_events(&self) -> bool { false }
    fn stopped(&self) -> bool { false }
    fn graph_compiled(&mut self, _: usize) {}
    fn begin_submit(&mut self, _: &'static str) {}
    fn begin_pass(&mut self, pass: &DebugPass<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.0 += usize::from(pass.label.starts_with("shadow_local_pass"));
        None
    }
    fn event(&mut self, _: DebugEvent) {}
    fn end_pass(&mut self, _: &GpuDevice, _: &mut wgpu::CommandEncoder, _: &DebugPass<'_>) {}
    fn end_submit(&mut self, _: &mut wgpu::CommandEncoder) {}
}

struct Sample {
    green: [f32; 2],
    stats: GeometryFrameStats,
    local_passes: usize,
}

fn green_patch(pixels: &[u8], center: u32) -> f32 {
    let mut sum = 0;
    for y in 30..=34 {
        for x in center - 2..=center + 2 {
            sum += u32::from(pixels[((y * SIZE[0] + x) * 4 + 1) as usize]);
        }
    }
    sum as f32 / 25.0
}

fn assert_pixels_near(actual: [f32; 2], expected: [f32; 2]) {
    assert!(actual.into_iter().zip(expected).all(|(a, b)| (a - b).abs() <= 3.0), "expected {expected:?}, got {actual:?}");
}

fn assert_reused_local_depth(sample: &Sample) {
    assert_eq!((sample.local_passes, sample.stats.shadow_draws, sample.stats.reused_shadow_views), (0, 0, 6), "the retained point slot should reuse all six depth faces");
}

fn shadow_amount(shadowed: &Sample, unshadowed: &Sample) -> f32 {
    assert!(unshadowed.green.iter().all(|&green| (25.0..245.0).contains(&green)), "direct light control out of range: {:?}", unshadowed.green);
    assert!((shadowed.green[1] - unshadowed.green[1]).abs() <= 3.0, "unoccluded control changed: {:?}, {:?}", shadowed.green, unshadowed.green);
    let linear = |green: f32| {
        let srgb = green / 255.0;
        if srgb <= 0.04045 { srgb / 12.92 } else { ((srgb + 0.055) / 1.055).powf(2.4) }
    };
    1.0 - linear(shadowed.green[0]) / linear(unshadowed.green[0])
}

#[test]
fn point_shadow_fade_preserves_direct_light_and_reuses_depth() {
    use PointShadowStatus::{Assigned, LowIntensity, OutsideDistance};
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut world = me_ecs::World::new();
    let light = world.spawn_empty().id();
    let camera = |eye_z| {
        let mut camera = ExtractedCamera::from_pose_ortho(Vec3::Z * eye_z, Vec3::NEG_Z, Vec3::Y, 1.3, 1.5);
        camera.clear_flags = CameraClearFlags::SolidColor;
        camera.clear_color = [0.0, 0.0, 0.0, 1.0];
        camera
    };

    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = camera(0.0);
    scene.pipeline.additional_light_shadows = true;
    scene.pipeline.fallback_directional_light = false;
    scene.pipeline.anti_aliasing = crate::AntiAliasingMode::Disabled;
    scene.pipeline.cas_sharpness = 0.0;
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 0.0;
    scene.env.ssao_enabled = false;
    scene.env.bloom_enabled = false;
    scene.env.fog_enabled = false;
    scene.env.tone_mapping = false;
    scene.env.exposure_ev = 0.0;
    scene.dir_light = None;
    scene.point_lights = vec![ExtractedPointLight { position: Vec3::ZERO, range: 10.0, color: Vec3::ONE, intensity: 5.99 }];
    scene.point_light_sources = vec![PointLightSource { entity: light, hierarchy_order: 0, cast_shadows: true }];

    // Use the cube receiver and shadow-only blocker from the six-face test, closer to the dim light.
    let mut receiver = scene.draws[0].clone();
    receiver.entity = world.spawn_empty().id();
    receiver.mesh_id = 0;
    receiver.base_color = [0.8, 0.8, 0.8, 1.0];
    receiver.metallic_roughness_model[0] = 0.0;
    receiver.metallic_roughness_model[1] = 0.85;
    receiver.dynamic_occlusion = false;
    receiver.model = Mat4::from_translation(Vec3::NEG_Z * 2.0) * Mat4::from_scale(Vec3::new(4.0, 4.0, 0.2));
    receiver.render_flags[0] = 1.0;
    receiver.render_flags[2] = ShadowCastingMode::Off as u8 as f32;
    let mut caster = receiver.clone();
    caster.entity = world.spawn_empty().id();
    caster.model = Mat4::from_translation(Vec3::NEG_Z) * Mat4::from_scale(Vec3::splat(0.375));
    caster.render_flags[2] = ShadowCastingMode::ShadowsOnly as u8 as f32;
    scene.draws = vec![receiver, caster];

    let mut render = |scene: &ExtractedScene| {
        let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        let mut local = LocalPasses::default();
        let stats = renderer.render_urp_frame(scene, target, None, Some(&mut local)).unwrap().unwrap();
        assert_eq!((stats.mesh_instances, stats.local_lights_uploaded), (1, scene.point_lights.len()));
        let pixels = output.readback_rgba8(&gpu).unwrap();
        Sample { green: [green_patch(&pixels, 48), green_patch(&pixels, 78)], stats, local_passes: local.0 }
    };

    let sequence = [5.99, 5.99, 6.01, 6.01, 5.99, 5.99].map(|intensity| {
        scene.point_lights[0].intensity = intensity;
        let status = if intensity <= 6.0 { LowIntensity } else { Assigned(0) };
        assert_eq!(scene.point_shadow_status(light, &scene.camera, true), status);
        render(&scene)
    });
    assert!(sequence[0].green.iter().all(|&green| green > 25.0), "the unassigned light must still illuminate the receiver");
    for sample in &sequence[1..] { assert_pixels_near(sample.green, sequence[0].green); }
    for sample in [&sequence[0], &sequence[1], &sequence[4], &sequence[5]] {
        assert_eq!((sample.local_passes, sample.stats.shadow_draws, sample.stats.reused_shadow_views), (0, 0, 0));
    }
    assert_eq!((sequence[2].local_passes, sequence[2].stats.reused_shadow_views), (1, 0));
    assert!(sequence[2].stats.shadow_instances > 0);
    assert_reused_local_depth(&sequence[3]);

    // Removing the receiver's shadow flag keeps the point light and the caster identical.
    let mut compare = |scene: &mut ExtractedScene| {
        let shadowed = render(scene);
        scene.draws[0].render_flags[0] = 0.0;
        let unshadowed = render(scene);
        scene.draws[0].render_flags[0] = 1.0;
        (shadow_amount(&shadowed, &unshadowed), shadowed, unshadowed)
    };
    let [zero, half, full] = [(6.0, LowIntensity), (6.5, Assigned(0)), (8.0, Assigned(0))].map(|(intensity, status)| {
        scene.point_lights[0].intensity = intensity;
        assert_eq!(scene.point_shadow_status(light, &scene.camera, true), status);
        compare(&mut scene)
    });
    assert_eq!((zero.1.local_passes, zero.1.stats.shadow_draws, zero.1.stats.reused_shadow_views), (0, 0, 0));
    // The first assigned sample warms the slot after the last unassigned frame.
    assert_eq!(half.1.local_passes, 1);
    assert!(half.1.stats.shadow_instances > 0);
    assert_reused_local_depth(&full.1);
    let (zero, half, full) = (zero.0, half.0, full.0);
    assert!(zero.abs() < 0.03 && full > 0.60 && (0.35..0.65).contains(&(half / full)), "intensity shadow fractions: {zero}, {half}, {full}");

    // The allocation ranks distance to the camera focus nine units forward. Move along the optical axis.
    let [distance_full, distance_half, distance_edge, distance_off] = [36.0, 38.0, 39.99, 40.0].map(|distance| {
        scene.camera = camera(distance + 9.0);
        let status = if distance >= 40.0 { OutsideDistance } else { Assigned(0) };
        assert_eq!(scene.point_shadow_status(light, &scene.camera, true), status);
        compare(&mut scene)
    });
    assert_reused_local_depth(&distance_half.1);
    assert_reused_local_depth(&distance_edge.1);
    assert!(distance_full.0 > 0.60 && (0.35..0.65).contains(&(distance_half.0 / distance_full.0)), "distance shadow fractions: {}, {}", distance_full.0, distance_half.0);
    assert!(distance_edge.0.abs() < 0.03 && distance_off.0.abs() < 0.03);
    assert_pixels_near(distance_edge.1.green, distance_off.1.green);
    assert_pixels_near(distance_full.2.green, distance_off.2.green);
    assert_eq!((distance_off.1.local_passes, distance_off.1.stats.reused_shadow_views), (0, 0));

    // A brighter point outside the receiver's light range moves the original light to a new atlas slot.
    scene.camera = camera(0.0);
    let original = render(&scene);
    let other = world.spawn_empty().id();
    scene.point_lights.push(ExtractedPointLight { position: Vec3::NEG_Z * 6.0, range: 1.0, color: Vec3::ONE, intensity: 128.0 });
    scene.point_light_sources.push(PointLightSource { entity: other, hierarchy_order: 1, cast_shadows: true });
    assert_eq!(scene.point_shadow_status(light, &scene.camera, true), Assigned(1));
    assert_eq!(scene.point_shadow_status(other, &scene.camera, true), Assigned(0));
    let shifted = render(&scene);
    assert_eq!((shifted.local_passes, shifted.stats.reused_shadow_views), (2, 0));
    assert_pixels_near(shifted.green, original.green);
    let cached = render(&scene);
    assert_eq!((cached.local_passes, cached.stats.shadow_draws, cached.stats.reused_shadow_views), (0, 0, 12));
    assert_pixels_near(cached.green, original.green);

    scene.point_lights[1].intensity = 5.99;
    assert_eq!(scene.point_shadow_status(light, &scene.camera, true), Assigned(0));
    let restored = render(&scene);
    assert_eq!((restored.local_passes, restored.stats.reused_shadow_views), (1, 0));
    assert!(restored.stats.shadow_instances > 0);
    assert_pixels_near(restored.green, original.green);
}
