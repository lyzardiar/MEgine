use me_asset::{CookedMesh, CookedVertex};
use me_base::{Mat4, Vec3};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{DebugViewMode, ExtractedCamera, ExtractedScene, FrameTarget, SceneRenderer};

const SIZE: [u32; 2] = [96, 96];
const BLUE: [u8; 4] = [31, 115, 242, 255];
const GREEN: [u8; 4] = [36, 217, 87, 255];
const YELLOW: [u8; 4] = [245, 199, 26, 255];
const RED: [u8; 4] = [255, 56, 26, 255];

fn quad() -> CookedMesh {
    CookedMesh {
        vertices: [[-0.5, -0.55], [0.5, -0.55], [0.5, 0.55], [-0.5, 0.55]].map(|[x, y]| CookedVertex {
            position: [x, y, 0.0], normal: [0.0, 0.0, 1.0], uv: [x + 0.5, y + 0.55], tangent: [1.0, 0.0, 0.0, 1.0],
        }).to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
        aabb_min: [-0.5, -0.55, 0.0],
        aabb_max: [0.5, 0.55, 0.0],
        sphere_center: [0.0; 3],
        sphere_radius: 0.75,
    }
}

fn assert_pixel(pixels: &[u8], [x, y]: [u32; 2], expected: [u8; 4]) {
    let index = ((y * SIZE[0] + x) * 4) as usize;
    let pixel = &pixels[index..index + 4];
    assert!(pixel.iter().zip(expected).all(|(actual, expected)| actual.abs_diff(expected) <= 2),
        "pixel ({x}, {y}): {pixel:?}, expected {expected:?}");
}

#[test]
fn overdraw_accumulates_opaque_and_transparent_fragments_before_depth_testing() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut scene = ExtractedScene::material_preview(None, 1.0);
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::new(0.0, 0.0, 4.0), -Vec3::Z, Vec3::Y, 1.0, 1.0);
    let mut draw = scene.draws[0].clone();
    draw.mesh_id = renderer.upload_mesh(&quad()).expect("resident mesh");
    draw.tex_extra[3] = 1.0;
    let left = me_render::ExtractedMeshDraw { model: Mat4::from_translation(Vec3::new(-0.4, 0.0, 0.4)), ..draw.clone() };
    let right = me_render::ExtractedMeshDraw { model: Mat4::from_translation(Vec3::new(0.4, 0.0, -0.3)), ..draw.clone() };
    scene.draws = vec![left.clone(), right.clone()];
    let capture = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
        let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        renderer.render_urp_with_debug(scene, target, None);
        output.readback_rgba8(&gpu).expect("readable output")
    };
    let lit = capture(&mut renderer, &scene);
    scene.debug_mode = DebugViewMode::Overdraw;
    let opaque = capture(&mut renderer, &scene);
    assert_pixel(&opaque, [48, 10], [0, 0, 0, 255]);
    assert_pixel(&opaque, [22, 48], BLUE);
    assert_pixel(&opaque, [72, 48], BLUE);
    assert_pixel(&opaque, [48, 48], GREEN);
    scene.draws.swap(0, 1);
    assert_eq!(capture(&mut renderer, &scene), opaque, "coverage should be independent of draw order");
    scene.draws.swap(0, 1);

    // Two transparent surfaces behind the left opaque plane each contribute once.
    let mut transparent = right.clone();
    transparent.render_flags[3] = 1.0;
    transparent.base_color[3] = 0.4;
    scene.draws[1] = transparent.clone();
    transparent.model = Mat4::from_translation(Vec3::new(0.4, 0.0, -0.5));
    scene.draws.push(transparent.clone());
    let mut cutout = draw;
    cutout.tex_extra[2] = 0.5;
    cutout.base_color[3] = 0.0;
    scene.draws.push(cutout);
    let mixed = capture(&mut renderer, &scene);
    assert_pixel(&mixed, [22, 48], BLUE);
    assert_pixel(&mixed, [72, 48], GREEN);
    assert_pixel(&mixed, [48, 48], YELLOW);
    scene.draws.push(transparent);
    assert_pixel(&capture(&mut renderer, &scene), [48, 48], RED);

    scene.debug_mode = DebugViewMode::Lit;
    scene.draws = vec![left, right];
    assert_eq!(capture(&mut renderer, &scene), lit, "leaving overdraw restores normal rendering");
}
