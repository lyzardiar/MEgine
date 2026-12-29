use super::{CanvasDraw, CanvasPaint, FrameTarget, SceneRenderer};
use crate::render_cpu_profile::{CaptureOptions, capture_with_hud_target};
use crate::{AntiAliasingMode, CameraClearFlags, ExtractedCamera, ExtractedScene, ShadowCastingMode};
use me_base::{Mat4, Vec3};
use me_gpu::{CanvasEffect, CanvasMask, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedPrimitive, OrderedQuad, OrderedQuadSpace, ProjectedQuad, QuadFilter, wgpu};

const SIZE: [u32; 2] = [96, 64];
const HUD_PIXEL: [u32; 2] = [8, 8];
const MESH_PIXEL: [u32; 2] = [48, 32];
const BACKGROUND_PIXEL: [u32; 2] = [88, 8];

fn pixel(rgba: &[u8], [x, y]: [u32; 2]) -> [u8; 4] {
    let offset = ((y * SIZE[0] + x) * 4) as usize;
    rgba[offset..offset + 4].try_into().unwrap()
}

fn capture_checked<T>(
    gpu: &GpuDevice, hud_target: Option<&wgpu::TextureView>, expected: (u32, u32, u32, u32), case: &str, render: impl FnOnce() -> T,
) -> T {
    let before = gpu.queue.submit(std::iter::empty()).raw_index();
    let (frame, timings, last) = capture_with_hud_target(CaptureOptions { trace_urp_finish: true, ..Default::default() }, hud_target, render);
    let last = last.expect("capture must return the last render submission").raw_index();
    let after = gpu.queue.submit(std::iter::empty()).raw_index();
    assert_eq!(last, before + u64::from(expected.0), "{case}: queue submissions");
    assert_eq!(after, last + 1, "{case}: capture returned the final submission");
    assert_eq!(
        (timings.render_submissions, timings.combined_submissions, timings.urp_finish_calls, timings.combined_finish_calls),
        expected, "{case}: render, combined, URP finish, and combined finish counts",
    );
    for (calls, start, end) in [
        (timings.urp_finish_calls, timings.urp_finish_start_ns, timings.urp_finish_end_ns),
        (timings.combined_finish_calls, timings.combined_finish_start_ns, timings.combined_finish_end_ns),
    ] {
        if calls == 0 {
            assert_eq!((start, end), (None, None), "{case}: inactive finish bounds");
        } else {
            assert!(start.zip(end).is_some_and(|(start, end)| start <= end), "{case}: invalid finish bounds {start:?}..{end:?}");
        }
    }
    frame
}

#[test]
fn offscreen_urp_hud_submission_preserves_pixels_and_falls_back_safely() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() }).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let matching_view = output.view.clone();
    let other_view = output.texture.create_view(&Default::default());
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.5);
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.clear_color = [0.0, 1.0, 0.0, 1.0];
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
    let draw = &mut scene.draws[0];
    draw.mesh_id = 5;
    draw.model = Mat4::from_translation(Vec3::new(0.0, 0.0, -3.0));
    draw.dynamic_occlusion = false;
    draw.base_color = [0.0, 0.0, 0.0, 1.0];
    draw.emissive = [0.0, 0.0, 1.0, 0.0];
    draw.render_flags[2] = ShadowCastingMode::Off as u8 as f32;

    let hud = |color| [OrderedPrimitive::Quad(OrderedQuad::solid([4.0, 4.0, 20.0, 16.0], color, 0.0, None))];
    let red_hud = hud([1.0, 0.0, 0.0, 1.0]);
    let yellow_hud = hud([1.0, 1.0, 0.0, 1.0]);
    let readback = || output.readback_rgba8(&gpu).expect("read offscreen pixels");
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };

    for aa in [AntiAliasingMode::Disabled, AntiAliasingMode::Msaa4x] {
        if aa == AntiAliasingMode::Msaa4x && (!gpu.caps.supports_msaa_4x || gpu.caps.is_software) { continue; }
        scene.pipeline.anti_aliasing = aa;
        let mut render = |primitives: &[OrderedPrimitive]| renderer.render_frame_with_draws(&scene, target(), CanvasDraw { primitives, glyph_atlas: None });
        render(&red_hud);

        let split = capture_checked(&gpu, None, (2, 0, 1, 0), "split", || render(&red_hud));
        let split_rgba = readback();
        let geometry = split.geometry.expect("scene must render forward geometry");
        assert!(geometry.mesh_instances > 0 && geometry.mesh_triangles > 0, "{aa:?}");
        assert_eq!(split.overlay.quads, 1, "{aa:?}");
        assert_eq!(pixel(&split_rgba, HUD_PIXEL), [255, 0, 0, 255], "{aa:?}");
        assert_eq!(pixel(&split_rgba, BACKGROUND_PIXEL), [0, 255, 0, 255], "{aa:?}");
        assert_eq!(pixel(&split_rgba, MESH_PIXEL), [0, 0, 255, 255], "{aa:?}");

        for (view, expected, case) in [
            (&matching_view, (1, 1, 0, 1), "combined"),
            (&other_view, (2, 0, 1, 0), "different view of the same texture"),
        ] {
            let stats = capture_checked(&gpu, Some(view), expected, case, || render(&red_hud));
            assert_eq!(stats, split, "{aa:?}: {case}");
            assert!(readback() == split_rgba, "{aa:?}: {case} changed the rendered pixels");
        }

        let empty = capture_checked(&gpu, Some(&matching_view), (1, 0, 1, 0), "empty HUD", || render(&[]));
        let empty_rgba = readback();
        assert_eq!(empty.geometry, split.geometry, "{aa:?}");
        assert_eq!(empty.overlay.quads, 0, "{aa:?}");
        assert_eq!(pixel(&empty_rgba, HUD_PIXEL), [0, 255, 0, 255], "{aa:?}");
        assert_eq!(pixel(&empty_rgba, MESH_PIXEL), pixel(&split_rgba, MESH_PIXEL), "{aa:?}");

        let effect = OrderedPrimitive::CanvasEffect(std::sync::Arc::new(CanvasEffect {
            origin: [0.0; 2], size: [8, 8], paint_to_grid: Mat4::IDENTITY, source: Vec::new(), shadow: None, outline: None,
        }));
        capture_checked(&gpu, Some(&matching_view), (2, 0, 1, 0), "effect", || render(&[effect, red_hud[0].clone()]));
        assert!(readback() == split_rgba);
        let sprite = OrderedQuad::sprite([4.0, 4.0, 10.0, 16.0], [0.0, 0.0, 1.0, 1.0], [1.0; 4], 0, QuadFilter::Nearest, None);
        let piece = ProjectedQuad::new(sprite, Mat4::IDENTITY, OrderedQuadSpace::Screen(SIZE).view_proj(), &[], None).unwrap();
        let (push, pop) = CanvasMask::new(vec![piece], 0.5).unwrap().pair(0, false).unwrap();
        let masked = red_hud[0].clone().with_stencil_depth(1);
        assert!(!masked.is_unmasked_color());
        capture_checked(&gpu, Some(&matching_view), (2, 0, 1, 0), "mask", || render(&[push, masked, pop]));
        let masked_rgba = readback();
        assert_eq!(pixel(&masked_rgba, HUD_PIXEL), [255, 0, 0, 255]);
        assert_eq!(pixel(&masked_rgba, [18, 8]), [0, 255, 0, 255]);

        let frames = capture_checked(&gpu, Some(&matching_view), (3, 1, 1, 1), "two frames in one capture", || {
            let first = render(&red_hud);
            (first, render(&yellow_hud))
        });
        assert_eq!(frames, (split, split), "{aa:?}");
        assert_eq!(pixel(&readback(), HUD_PIXEL), [255, 255, 0, 255], "{aa:?}");
    }

    let canvas = CanvasPaint::Ordered(CanvasDraw { primitives: &red_hud, glyph_atlas: None });
    assert!(canvas.can_append_to_urp(&renderer.frame_2d, &scene, &target()));
    renderer.frame_2d.textures.as_mut().unwrap().register_external(output.texture.clone(), other_view).unwrap();
    assert!(!canvas.can_append_to_urp(&renderer.frame_2d, &scene, &target()));
}
