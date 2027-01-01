use super::SceneRenderer;
use crate::pipeline_asset::{AntiAliasingMode, TonemapMode};
use crate::{CameraClearFlags, ExtractedCamera, ExtractedScene, FrameTarget, ShadowCastingMode};
use me_base::{Mat4, Vec3};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};

const SIZE: [u32; 2] = [96, 64];
const SKY: [u32; 2] = [8, 8];
const METAL: [u32; 2] = [48, 32];
const GLASS: [u32; 2] = [66, 32];
const OUTSIDE_GLASS: [u32; 2] = [62, 32];

fn pixel(pixels: &[u8], [x, y]: [u32; 2]) -> [u8; 4] {
    let offset = ((y * SIZE[0] + x) * 4) as usize;
    pixels[offset..offset + 4].try_into().unwrap()
}

fn assert_rgba_near(actual: [u8; 4], expected: [u8; 4], tolerance: u8) {
    assert!(actual.into_iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= tolerance), "expected {expected:?} within {tolerance}, got {actual:?}");
}

#[test]
fn environment_background_controls_preserve_surface_lighting_and_coverage() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.5);
    let opaque_clear = [0.125, 0.25, 0.5, 1.0];
    scene.camera.clear_color = opaque_clear;
    scene.pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    scene.pipeline.cas_sharpness = 0.0;
    scene.pipeline.fallback_directional_light = false;
    scene.pipeline.tonemap_mode = TonemapMode::AcesFilmic;
    scene.dir_light = None;
    scene.point_lights.clear();
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 1.0;
    scene.env.ssao_enabled = false;
    scene.env.bloom_enabled = false;
    scene.env.fog_enabled = false;
    scene.env.exposure_ev = 0.0;

    let mut metal = scene.draws[0].clone();
    metal.mesh_id = 5; // Quad, facing the camera along +Z.
    metal.model = Mat4::from_translation(Vec3::new(0.0, 0.0, -3.0));
    metal.dynamic_occlusion = false;
    metal.metallic_roughness_model[0] = 1.0;
    metal.render_flags[2] = ShadowCastingMode::Off as u8 as f32;
    let mut glass = metal.clone();
    glass.model = Mat4::from_translation(Vec3::new(1.5, 0.0, -3.0));
    glass.base_color = [0.25, 0.25, 0.25, 0.5];
    glass.render_flags[3] = 1.0;
    scene.draws = vec![metal, glass];

    let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
        let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        renderer.render_urp_frame(scene, target, None, None).unwrap().unwrap();
        output.readback_rgba8(&gpu).unwrap()
    };

    let studio = render(&mut renderer, &scene);
    let studio_size = renderer.environment_texture_size();
    drop(renderer);
    let mut renderer = SceneRenderer::with_project_startup(gpu.clone(), output.format, None);
    assert_eq!(renderer.environment_texture_size(), (1, 1, 1));
    renderer.reset_default_environment();
    renderer.upload_environment_hdr_f16(&[]);
    assert_eq!(renderer.environment_texture_size(), (1, 1, 1));
    assert!(render(&mut renderer, &scene) == studio, "the first project draw must restore the same studio lighting");
    assert_eq!(renderer.environment_texture_size(), studio_size);
    assert!(i16::from(pixel(&studio, SKY)[2]) - i16::from(pixel(&studio, SKY)[0]) > 20, "the default studio must retain the opaque camera clear");
    scene.env.background_intensity = Some(0.0);
    renderer.upload_environment_hdr_f16(&[]);
    assert!(render(&mut renderer, &scene) == studio, "changing gain or rejecting an incomplete HDRI must preserve the fallback clear");

    // Every mip contains the same linear RGBA16F texel [0.25, 0.125, 0.0625, 1.0].
    let texel = [0x00, 0x34, 0x00, 0x30, 0x00, 0x2c, 0x00, 0x3c];
    renderer.upload_environment_hdr_f16(&texel.repeat(crate::prepared_env_hdr_byte_len() / texel.len()));
    scene.env.background_intensity = None;
    let inherited = render(&mut renderer, &scene);
    assert!(i16::from(pixel(&inherited, SKY)[0]) - i16::from(pixel(&inherited, SKY)[2]) > 20, "a loaded HDRI must supply the inherited sky over an opaque camera default");
    scene.env.background_intensity = Some(1.05);
    assert!(render(&mut renderer, &scene) == inherited, "an explicit gain must match the inherited gain of 1.05 at IBL 1.0");
    assert!(pixel(&inherited, SKY)[0] > 60, "the HDR sky must be visible");
    assert!(pixel(&inherited, METAL)[0] > 48, "the metal must receive specular IBL");
    assert_eq!(pixel(&inherited, OUTSIDE_GLASS), pixel(&inherited, SKY));
    assert!(pixel(&inherited, GLASS)[0] + 8 < pixel(&inherited, OUTSIDE_GLASS)[0], "glass must cover the sampled edge pixel");

    scene.env.background_intensity = Some(0.0);
    let zero = render(&mut renderer, &scene);
    assert_eq!(pixel(&zero, SKY), [0, 0, 0, 255]);
    assert_eq!(pixel(&zero, OUTSIDE_GLASS), pixel(&zero, SKY));
    assert_eq!(pixel(&zero, METAL), pixel(&inherited, METAL));
    assert!(pixel(&zero, GLASS)[0] + 12 < pixel(&inherited, GLASS)[0], "the transparent edge must composite against the changed sky");

    scene.env.background_intensity = Some(1.05);
    scene.env.ibl_intensity = 0.0;
    let no_ibl = render(&mut renderer, &scene);
    assert_eq!(pixel(&no_ibl, SKY), pixel(&inherited, SKY));
    assert!(pixel(&no_ibl, METAL)[0] + 24 < pixel(&inherited, METAL)[0], "IBL must control the surface independently of sky gain");

    scene.env.ibl_intensity = 1.0;
    scene.env.background_enabled = false;
    scene.camera.clear_color = [32.0 / 255.0, 64.0 / 255.0, 128.0 / 255.0, 0.25];
    let disabled = render(&mut renderer, &scene);
    assert_rgba_near(pixel(&disabled, SKY), [32, 64, 128, 64], 1);
    assert_eq!(pixel(&disabled, METAL), pixel(&inherited, METAL));
    assert!(pixel(&disabled, GLASS)[3].abs_diff(159) <= 2, "glass must preserve coverage over a partially transparent clear color");
    scene.env.background_enabled = true;
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    assert!(render(&mut renderer, &scene) == disabled, "disabling the sky must match the camera's SolidColor clear");

    scene.camera.clear_flags = CameraClearFlags::Skybox;
    scene.camera.clear_color = [0.0; 4];
    scene.env.background_intensity = Some(1.0);
    scene.env.exposure_ev = 1.0;
    let aces = pixel(&render(&mut renderer, &scene), SKY);
    scene.env.tone_mapping = false;
    let exposed = pixel(&render(&mut renderer, &scene), SKY);
    // +1 EV doubles linear RGB to [0.5, 0.25, 0.125] before sRGB encoding.
    assert_rgba_near(exposed, [188, 137, 99, 255], 2);
    assert!(aces[..3].iter().zip(&exposed[..3]).any(|(&a, &b)| a.abs_diff(b) > 6), "bypassing tone mapping must bypass the ACES curve");
    scene.pipeline.tonemap_mode = TonemapMode::AgxPunchy;
    assert_eq!(pixel(&render(&mut renderer, &scene), SKY), exposed);
    scene.env.exposure_ev = 0.0;
    assert_rgba_near(pixel(&render(&mut renderer, &scene), SKY), [137, 99, 71, 255], 2);

    renderer.reset_default_environment();
    scene.camera.clear_color = opaque_clear;
    scene.env.background_intensity = Some(0.0);
    scene.env.tone_mapping = true;
    scene.pipeline.tonemap_mode = TonemapMode::AcesFilmic;
    assert!(render(&mut renderer, &scene) == studio, "resetting to the default studio must restore the original clear");
}

#[test]
fn solid_color_alpha_composites_in_linear_display_space() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.5);
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    scene.pipeline.cas_sharpness = 0.0;
    scene.pipeline.fallback_directional_light = false;
    scene.dir_light = None;
    scene.point_lights.clear();
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 0.0;
    scene.env.ssao_enabled = false;
    scene.env.bloom_enabled = false;
    scene.env.fog_enabled = false;
    scene.env.exposure_ev = 0.0;
    scene.env.tone_mapping = false;

    let mut white = scene.draws[0].clone();
    white.mesh_id = 5;
    white.model = Mat4::from_translation(Vec3::new(0.0, 0.0, -3.0));
    white.dynamic_occlusion = false;
    white.base_color = [0.0, 0.0, 0.0, 0.5];
    white.emissive = [1.0, 1.0, 1.0, 0.0];
    white.render_flags[2] = ShadowCastingMode::Off as u8 as f32;
    white.render_flags[3] = 1.0;
    scene.draws = vec![white];

    let mut render = |scene: &ExtractedScene| {
        let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        renderer.render_urp_frame(scene, target, None, None).unwrap().unwrap();
        output.readback_rgba8(&gpu).unwrap()
    };

    for (clear, empty_pixel, covered_pixel) in [
        // Linear 0.5 over opaque black encodes to sRGB 188, with alpha 255.
        ([0.0, 0.0, 0.0, 1.0], [0, 0, 0, 255], [188, 188, 188, 255]),
        // The background contributes 0.125 coverage, giving straight RGB and alpha 0.625.
        ([0.5, 0.25, 0.75, 0.25], [128, 64, 191, 64], [236, 232, 244, 159]),
        ([32.0 / 255.0, 64.0 / 255.0, 128.0 / 255.0, 0.0], [32, 64, 128, 0], [255, 255, 255, 128]),
    ] {
        scene.camera.clear_color = clear;
        let samples = render(&scene);
        assert_rgba_near(pixel(&samples, SKY), empty_pixel, 1);
        assert_rgba_near(pixel(&samples, METAL), covered_pixel, 1);
    }

    scene.draws[0].base_color[3] = 1.0;
    scene.draws[0].render_flags[3] = 0.0;
    assert_rgba_near(pixel(&render(&scene), METAL), [255; 4], 1);
}

#[test]
fn orthographic_fog_uses_view_depth_and_parallel_bloom_rays() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let ortho = |far| {
        let mut camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.5);
        camera.proj = glam::camera::rh::proj::directx::orthographic(-3.0, 3.0, -2.0, 2.0, 0.1, far);
        camera
    };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = ortho(3.0);
    scene.pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    scene.pipeline.cas_sharpness = 0.0;
    scene.pipeline.fallback_directional_light = false;
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 0.0;
    scene.env.ssao_enabled = false;
    scene.env.tone_mapping = false;
    scene.env.exposure_ev = 0.0;
    scene.env.bloom_enabled = false;
    scene.env.fog_enabled = false;
    scene.env.fog_density = 0.22;
    scene.env.fog_color = [0.0, 1.0, 0.0];
    scene.env.background_intensity = Some(0.0);
    scene.point_lights.clear();
    scene.dir_light = Some(crate::ExtractedDirLight { direction: Vec3::Z, color: Vec3::X, intensity: 5.0, ..Default::default() });

    // The backlit quad stays black without fog. Green isolates fog opacity and red isolates sun scatter.
    let mut quad = scene.draws[0].clone();
    quad.mesh_id = 5;
    quad.model = Mat4::from_translation(Vec3::NEG_Z * 2.0) * Mat4::from_scale(Vec3::new(8.0, 5.0, 1.0));
    quad.base_color = [0.0, 0.0, 0.0, 1.0];
    quad.dynamic_occlusion = false;
    scene.draws = vec![quad];
    let mut render = |scene: &ExtractedScene| {
        let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        let stats = renderer.render_urp_frame(scene, target, None, None).unwrap().unwrap();
        assert_eq!(stats.mesh_instances as usize, scene.draws.len());
        let pixels = output.readback_rgba8(&gpu).unwrap();
        [pixel(&pixels, [48, 32]), pixel(&pixels, [88, 32])]
    };

    for sample in render(&scene) { assert_rgba_near(sample, [0, 0, 0, 255], 2); }
    scene.env.fog_enabled = true;
    let [parallel_center, parallel_edge] = render(&scene);
    assert!(parallel_center[0] > 70 && parallel_center[1] > 100, "fog and scatter must be visible: {parallel_center:?}");
    assert_rgba_near(parallel_edge, parallel_center, 2);

    scene.camera = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 90.0, 1.5, 0.1, 3.0);
    let [perspective_center, perspective_edge] = render(&scene);
    assert_rgba_near(perspective_center, parallel_center, 2);
    assert!(i16::from(perspective_edge[1]) - i16::from(perspective_center[1]) > 25, "perspective slant distance must increase fog: {perspective_center:?}, {perspective_edge:?}");
    assert!(i16::from(perspective_center[0]) - i16::from(perspective_edge[0]) > 25, "perspective direction must shift sun scatter: {perspective_center:?}, {perspective_edge:?}");

    // Sky Bloom receives radiance from the fog's aligned sun scatter alone.
    scene.draws.clear();
    scene.dir_light.as_mut().unwrap().color = Vec3::ONE;
    scene.env.fog_color = [0.0; 3];
    scene.camera = ortho(3.0);
    let [no_bloom, _] = render(&scene);
    scene.env.bloom_enabled = true;
    scene.env.bloom_threshold = 0.05;
    scene.env.bloom_intensity = 0.25;
    let [near_center, near_edge] = render(&scene);
    assert!(i16::from(near_center[0]) - i16::from(no_bloom[0]) > 10, "the fog sky must contribute to Bloom: {no_bloom:?}, {near_center:?}");
    assert_rgba_near(near_edge, near_center, 2);
    scene.camera = ortho(100.0);
    for sample in render(&scene) { assert_rgba_near(sample, near_center, 2); }
}

#[test]
fn orthographic_ibl_rays_keep_parallel_sky_and_reflections() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };

    // The -Z sky samples blue and the +Z reflection samples red. Neighboring bands have distinct intensities.
    let [width, height] = [128, 8];
    let mut environment = Vec::new();
    for _ in 0..height {
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let red = if u < 0.72 { 0.0625 } else if u < 0.78 { 0.25 } else { 0.75 };
            let blue = if u < 0.22 { 0.125 } else if u < 0.28 { 0.375 } else { 0.75 };
            let rgb = if u < 0.5 { [0.015625, 0.015625, blue] } else { [red, 0.015625, 0.015625] };
            environment.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 1.0]);
        }
    }
    renderer.upload_environment_hdr_rgba32f(width, height, &environment);

    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.fallback_directional_light = false;
    scene.pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    scene.pipeline.tonemap_mode = TonemapMode::Neutral;
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 1.0;
    scene.env.ssao_enabled = false;
    scene.dir_light = None;
    scene.point_lights.clear();

    let mirror = &mut scene.draws[0];
    mirror.mesh_id = 2;
    mirror.model = Mat4::from_translation(Vec3::NEG_Z * 4.0) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2) * Mat4::from_scale(Vec3::new(0.06, 1.0, 0.06));
    mirror.dynamic_occlusion = false;
    mirror.base_color = [1.0; 4];
    mirror.metallic_roughness_model[0] = 1.0;
    mirror.metallic_roughness_model[1] = 0.04;

    let mean_rgb = |pixels: &[u8], x: u32, y: u32| {
        let mut sum = [0.0; 3];
        for y in (y - 1)..=(y + 1) {
            for x in (x - 1)..=(x + 1) {
                let pixel = ((y * SIZE[0] + x) * 4) as usize;
                for channel in 0..3 {
                    sum[channel] += f32::from(pixels[pixel + channel]);
                }
            }
        }
        sum.map(|value| value / 9.0)
    };
    let mut render = |perspective: bool| {
        [(-1.5, 72), (1.5, 24)].map(|(eye_x, mirror_x)| {
            let eye = Vec3::X * eye_x;
            scene.camera = if perspective {
                let fov = (2.0 * 0.5_f32.atan()).to_degrees();
                ExtractedCamera::from_pose_perspective(eye, Vec3::NEG_Z, Vec3::Y, fov, 1.5, 0.1, 6.0)
            } else {
                let mut camera = ExtractedCamera::from_pose_ortho(eye, Vec3::NEG_Z, Vec3::Y, 2.0, 1.5);
                camera.proj = glam::camera::rh::proj::directx::orthographic(-3.0, 3.0, -2.0, 2.0, 0.1, 6.0);
                camera
            };
            let stats = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
            assert_eq!(stats.mesh_instances, 1);
            let pixels = output.readback_rgba8(&gpu).unwrap();
            [mean_rgb(&pixels, mirror_x, 32), mean_rgb(&pixels, 8, 8), mean_rgb(&pixels, 87, 8)]
        })
    };
    let same_rgb = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 4.0);
    let [[ortho_mirror_left, ortho_sky_ll, ortho_sky_lr], [ortho_mirror_right, ortho_sky_rl, ortho_sky_rr]] = render(false);
    let [[persp_mirror_left, persp_sky_ll, persp_sky_lr], [persp_mirror_right, persp_sky_rl, persp_sky_rr]] = render(true);

    assert!(ortho_sky_ll[2] - ortho_sky_ll[0] > 25.0, "orthographic sky did not sample -Z: {ortho_sky_ll:?}");
    assert!([ortho_sky_lr, ortho_sky_rl, ortho_sky_rr].into_iter().all(|sample| same_rgb(ortho_sky_ll, sample)), "orthographic sky varied across the image or after translation: {:?}, {:?}", [ortho_sky_ll, ortho_sky_lr], [ortho_sky_rl, ortho_sky_rr]);
    assert!(ortho_mirror_left[0] - ortho_mirror_left[2] > 25.0, "orthographic reflection did not sample +Z: {ortho_mirror_left:?}");
    assert!(same_rgb(ortho_mirror_left, ortho_mirror_right), "orthographic reflection varied after translation: {ortho_mirror_left:?}, {ortho_mirror_right:?}");
    assert!(persp_sky_lr[2] - persp_sky_ll[2] > 30.0 && same_rgb(persp_sky_ll, persp_sky_rl) && same_rgb(persp_sky_lr, persp_sky_rr), "perspective sky did not vary across the image or changed after translation: {:?}, {:?}", [persp_sky_ll, persp_sky_lr], [persp_sky_rl, persp_sky_rr]);
    assert!(persp_mirror_right[0] - persp_mirror_left[0] > 30.0, "perspective reflection did not shift to the brighter red band after translation: {persp_mirror_left:?}, {persp_mirror_right:?}");
}

#[test]
fn bloom_spreads_past_solid_clear_without_changing_alpha() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.5);
    scene.pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    scene.pipeline.cas_sharpness = 0.0;
    scene.pipeline.fallback_directional_light = false;
    scene.dir_light = None;
    scene.point_lights.clear();
    scene.env.background_enabled = false;
    scene.env.tone_mapping = false;
    scene.env.fog_enabled = false;
    scene.env.ssao_enabled = false;
    scene.env.exposure_ev = 1.0;
    scene.env.bloom_intensity = 1.0;
    scene.env.bloom_threshold = 0.2;

    let mut emitter = scene.draws[0].clone();
    emitter.mesh_id = 5;
    emitter.model = Mat4::from_translation(Vec3::NEG_Z * 3.0);
    emitter.base_color = [0.0, 0.0, 0.0, 0.5];
    emitter.emissive = [12.0, 0.0, 0.0, 0.0];
    emitter.metallic_roughness_model = [0.0, 0.5, 2.0, 0.0];
    emitter.render_flags[2] = ShadowCastingMode::Off as u8 as f32;
    emitter.render_flags[3] = 1.0;
    emitter.tex_extra = [0.0; 4];
    emitter.dynamic_occlusion = false;

    let mut render = |scene: &ExtractedScene| {
        let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        renderer.render_urp_frame(scene, target, None, None).unwrap().unwrap();
        output.readback_rgba8(&gpu).unwrap()
    };
    let outside = [58, 32]; // The quad's right edge is at x=56.
    for (alpha, alpha_byte) in [(0.0, 0), (0.25, 64), (1.0, 255)] {
        scene.camera.clear_color = [32.0 / 255.0, 64.0 / 255.0, 128.0 / 255.0, alpha];
        let clear = [32, 64, 128, alpha_byte];
        scene.draws.clear();
        scene.env.bloom_enabled = true;
        let empty = render(&scene);
        assert_rgba_near(pixel(&empty, outside), clear, 1);

        scene.draws.push(emitter.clone());
        scene.env.bloom_enabled = false;
        let plain = render(&scene);
        assert_rgba_near(pixel(&plain, outside), clear, 1);
        assert!(pixel(&plain, METAL)[0] > 170, "emitter must cover its center");

        scene.env.bloom_enabled = true;
        let bloom = render(&scene);
        let glow = pixel(&bloom, outside);
        assert!(glow[0] > clear[0] + 12, "the halo must reach a zero-coverage pixel: {clear:?} → {glow:?}");
        assert_rgba_near(glow, [glow[0], clear[1], clear[2], clear[3]], 1);
        assert!(bloom.chunks_exact(4).zip(plain.chunks_exact(4)).all(|(a, b)| a[3] == b[3]), "Bloom must preserve scene alpha");

        scene.camera.clear_flags = CameraClearFlags::SolidColor;
        scene.env.background_enabled = true;
        assert!(render(&scene) == bloom, "disabling the sky must match explicit SolidColor");
        if alpha == 1.0 {
            // A neighboring black half-alpha quad adds coverage without changing Bloom.
            let mut glass = emitter.clone();
            glass.model = Mat4::from_translation(Vec3::new(1.0, 0.0, -3.0));
            glass.emissive = [0.0; 4];
            scene.draws.push(glass);
            let through = pixel(&render(&scene), outside);
            assert!(through[0].abs_diff(glow[0]) <= 8, "partial coverage must keep the halo: {glow:?} → {through:?}");
            scene.draws.truncate(1);
        }
        scene.camera.clear_flags = CameraClearFlags::Skybox;
        scene.env.background_enabled = false;
    }
}

#[test]
fn near_opaque_unlit_transparency_retains_hdr_background() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    // Every mip is linear [64, 64, 64, 1]. The opaque camera clear enters the custom HDR branch.
    let texel = [0x00, 0x54, 0x00, 0x54, 0x00, 0x54, 0x00, 0x3c];
    renderer.upload_environment_hdr_f16(&texel.repeat(crate::prepared_env_hdr_byte_len() / texel.len()));
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.5);
    scene.camera.clear_color = [1.0; 4];
    scene.pipeline.cas_sharpness = 0.0;
    scene.env.background_intensity = Some(1.0);
    scene.env.tone_mapping = false;
    scene.env.ssao_enabled = false;
    scene.env.fog_enabled = false;
    scene.env.bloom_enabled = false;
    scene.env.exposure_ev = 0.0;

    let mut quad = scene.draws[0].clone();
    quad.mesh_id = 5;
    quad.model = Mat4::from_translation(Vec3::NEG_Z * 3.0) * Mat4::from_scale(Vec3::splat(12.0));
    quad.base_color = [0.0; 4];
    quad.emissive = [0.0; 4];
    quad.metallic_roughness_model = [0.0, 0.5, 2.0, 0.0];
    quad.render_flags[2] = ShadowCastingMode::Off as u8 as f32;
    quad.render_flags[3] = 1.0;
    quad.tex_extra = [0.0; 4];
    quad.dynamic_occlusion = false;
    scene.draws = vec![quad];

    let mut render = |scene: &ExtractedScene| {
        let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        renderer.render_urp_frame(scene, target, None, None).unwrap().unwrap();
        pixel(&output.readback_rgba8(&gpu).unwrap(), METAL)
    };
    for aa in [AntiAliasingMode::Disabled, AntiAliasingMode::Msaa4x] {
        if aa == AntiAliasingMode::Msaa4x && (!gpu.caps.supports_msaa_4x || gpu.caps.is_software) { continue; }
        scene.pipeline.anti_aliasing = aa;
        // 254/255 lies between two f16 values. The remaining HDR is 8/32 or 9/32.
        scene.draws[0].base_color[3] = 254.0 / 255.0;
        let pixel = render(&scene);
        let expected = if pixel[0] < 141 { 137 } else { 145 };
        assert_rgba_near(pixel, [expected, expected, expected, 255], 1);
        // Use an exact f16 input for Bloom and solid-clear comparisons on every backend.
        scene.draws[0].base_color[3] = 255.0 / 256.0;
        assert_rgba_near(render(&scene), [137, 137, 137, 255], 2);
        scene.env.bloom_enabled = true;
        scene.env.bloom_threshold = 0.05;
        scene.env.bloom_intensity = 0.5;
        let bloomed = render(&scene);
        assert!(bloomed[0] > 145, "the transmitted HDR must contribute to bloom: {bloomed:?}");
        scene.env.bloom_enabled = false;
        scene.env.background_enabled = false;
        assert_rgba_near(render(&scene), [13, 13, 13, 255], 2);
        scene.env.background_enabled = true;
    }
}

#[test]
fn msaa_4x_opaque_cutout_and_continuous_alpha_keep_color_coverage_and_depth() {
    use me_gpu::wgpu;

    let Ok(gpu) = GpuDevice::new_headless(GpuDeviceConfig::default()) else {
        eprintln!("MSAA coverage skipped: headless adapter unavailable");
        return;
    };
    if !gpu.caps.supports_msaa_4x || gpu.caps.is_software {
        eprintln!("MSAA coverage skipped: hardware 4x MSAA unavailable");
        return;
    }
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let depth = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("MSAA coverage test depth"),
        size: wgpu::Extent3d { width: SIZE[0], height: SIZE[1], depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
    }).create_view(&Default::default());
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.5);
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.clear_color = [0.0; 4];
    scene.pipeline.cas_sharpness = 0.0;
    scene.pipeline.fallback_directional_light = false;
    scene.dir_light = None;
    scene.point_lights.clear();
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 0.0;
    scene.env.tone_mapping = false;
    scene.env.ssao_enabled = false;
    scene.env.bloom_enabled = false;
    scene.env.fog_enabled = false;
    scene.env.exposure_ev = 0.0;

    let mut front = scene.draws[0].clone();
    front.mesh_id = 5;
    front.model = Mat4::from_translation(Vec3::NEG_Z * 2.0) * Mat4::from_scale(Vec3::new(2.0, 2.0, 1.0));
    front.base_color = [0.0, 0.0, 0.0, 0.5];
    front.emissive = [0.25, 0.0, 0.0, 0.0];
    front.metallic_roughness_model = [0.0, 0.5, 0.0, 0.0];
    front.render_flags[2] = ShadowCastingMode::Off as u8 as f32;
    front.render_flags[3] = 0.0;
    front.tex_extra = [0.0; 4];
    front.dynamic_occlusion = false;

    let mut back = front.clone();
    back.model = Mat4::from_translation(Vec3::new(0.5, 0.0, -3.0));
    back.base_color = [0.0, 0.0, 1.0, 1.0];
    back.emissive = [0.0; 4];
    back.metallic_roughness_model[2] = 2.0;
    scene.draws = vec![front.clone(), back];

    let mut check = |scene: &ExtractedScene, expected: [[u8; 4]; 2]| {
        let target = FrameTarget { color: &output.view, depth: Some(&depth), size: SIZE, format: output.format };
        let stats = renderer.render_urp_frame(scene, target, None, None).unwrap().unwrap();
        assert_eq!(stats.mesh_instances, 2);
        assert_eq!(stats.resolved_msaa_depth, scene.pipeline.anti_aliasing == AntiAliasingMode::Msaa4x);
        let pixels = output.readback_rgba8(&gpu).unwrap();
        assert_rgba_near(pixel(&pixels, SKY), [0; 4], 1);
        // Both pixels are inside the red quad. Only the right pixel also has blue geometry behind it.
        for (position, rgba) in [[40, 32], [56, 32]].into_iter().zip(expected) {
            assert_rgba_near(pixel(&pixels, position), rgba, 2);
        }
    };
    let opaque = [[137, 0, 0, 255]; 2];
    scene.pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    check(&scene, opaque);
    scene.pipeline.anti_aliasing = AntiAliasingMode::Msaa4x;
    check(&scene, opaque);
    // The CPU pipeline selector and WGSL both treat the cutoff boundary itself as opaque.
    scene.draws[0].base_color[3] = 0.0;
    scene.draws[0].tex_extra[2] = 0.001;
    check(&scene, opaque);
    scene.draws[0].tex_extra[2] = 0.001_f32.next_up();
    check(&scene, [[0; 4], [0, 0, 255, 255]]);
    scene.draws[0] = front.clone();
    scene.draws[0].tex_extra[2] = 0.5;
    check(&scene, [[137, 0, 0, 128], [99, 0, 188, 255]]);
    scene.draws[0].tex_extra[2] = 0.0;
    scene.draws[0].base_color[3] = 0.25;
    scene.draws[0].render_flags[3] = 1.0;
    check(&scene, [[137, 0, 0, 64], [71, 0, 225, 255]]);
    scene.draws[0] = front;
    scene.pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    check(&scene, opaque);
}
