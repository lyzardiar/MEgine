use me_app::{App, CorePlugin};
use me_asset::{CookedTexture, CookedTextureFormat, SpriteFilterMode, SpriteImportSettings, cooker::MipSlice};
use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OrderedQuad, wgpu};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, CanvasOverlay, ExtractedCamera, ExtractedScene, PixelPerfectCamera2D, RenderPlugin, SceneRenderer, SpriteRenderer};

#[test]
fn pixel_perfect_layout_matches_integer_display_and_crops() {
    let mut scene = ExtractedScene {
        active_camera: Some(Entity::from_raw_u32(1).unwrap()),
        camera: ExtractedCamera {
            projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
            view: Mat4::IDENTITY, pixel_perfect_2d: Some(PixelPerfectCamera2D::default()), ..Default::default()
        },
        ..Default::default()
    };
    for (size, scale, offset, world_size) in [
        ([960, 540], 3, [0, 0], [960, 540]),
        ([1280, 720], 4, [0, 0], [1280, 720]),
        ([1025, 769], 3, [32, 114], [960, 540]),
        ([240, 135], 1, [-40, -23], [320, 180]),
    ] {
        let layout = scene.pixel_perfect_layout(size, 4096).unwrap().unwrap();
        assert_eq!((layout.scale, layout.offset, layout.world_size), (scale, offset, world_size));
    }
    assert_eq!(scene.pixel_perfect_layout([640, 0], 4096), Ok(None));
    assert!(scene.pixel_perfect_layout([640, 480], 256).is_err());
    let overlay_clip = |size| scene.pixel_perfect_layout(size, 4096).unwrap().unwrap().editor_overlay(&scene.camera).1;
    assert_eq!(overlay_clip([1025, 769]), [32, 114, 960, 540]);
    assert_eq!(overlay_clip([240, 135]), [0, 0, 240, 135]);

    scene.camera.pixel_perfect_2d = Some(PixelPerfectCamera2D { reference_resolution: [301, 101], assets_pixels_per_unit: 10 });
    scene.camera.position = Vec3::ZERO;
    let frame = scene.pixel_perfect_world_frame(4096).unwrap();
    assert_eq!(frame[0], Vec3::new(-15.1, -5.0, 0.0));
    assert_eq!(frame[2], Vec3::new(15.0, 5.1, 0.0));
    scene.camera.view = Mat4::from_rotation_z(0.01);
    assert!(scene.pixel_perfect_layout([640, 480], 4096).is_err());
    scene.camera.view = Mat4::IDENTITY;
    scene.camera.clear_flags = CameraClearFlags::Skybox;
    assert!(scene.pixel_perfect_layout([640, 480], 4096).is_err());
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.projection = CameraProjection::Perspective;
    assert!(scene.pixel_perfect_layout([640, 480], 4096).is_err());
}

#[test]
fn integer_resolve_preserves_source_pixels_and_overlays_canvas_in_bars() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.spawn((Camera3D {
        projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
        clear_color: [0.12, 0.14, 0.17, 1.0], pixel_perfect_2d: Some(PixelPerfectCamera2D::default()), ..Default::default()
    }, LocalTransform::from_translation(Vec3::new(0.004, -0.004, 10.0)), WorldTransform::default()));
    let guid = AssetGuid::from_hash(b"integer resolve stripe");
    app.world.spawn((SpriteRenderer { sprite_guid: Some(guid), ..Default::default() },
        LocalTransform::from_translation(Vec3::new(-3.75 / 32.0, 2.25 / 32.0, 0.0))));
    app.tick(0.0);

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    const RED: [u8; 4] = [255, 0, 0, 255];
    const CYAN: [u8; 4] = [0, 255, 255, 255];
    let stripe = [RED, CYAN, RED, CYAN, RED, CYAN, RED, CYAN].concat().repeat(4);
    renderer.upload_sprite_texture(guid, &CookedTexture {
        width: 8, height: 4, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 8, height: 4, offset: 0, byte_len: stripe.len() as u32 }], data: stripe,
    }, SpriteImportSettings { pixels_per_unit: 32.0, pivot: [0.0, 1.0], filter_mode: SpriteFilterMode::Nearest, ..Default::default() });
    let hud = [OrderedQuad::solid([4.0, 4.0, 24.0, 20.0], [1.0, 1.0, 0.0, 1.0], 0.0, None)];
    let scene = app.world.resource::<ExtractedScene>();
    for output in [[960, 540], [1280, 720], [1025, 769], [240, 135]] {
        let [w, h] = output;
        let display = scene.pixel_perfect_layout(output, 4096).unwrap().unwrap();
        let (rgba, _) = renderer.render_headless_capture_with_canvas(scene, w, h, CanvasOverlay { quads: &hud, glyph_atlas: None }).unwrap();
        let pixel = |x: u32, y: u32| -> [u8; 4] { rgba[((y * w + x) * 4) as usize..][..4].try_into().unwrap() };
        let [left, top] = display.offset;
        let scaled_x = (left + i64::from(156 * display.scale)) as u32;
        let scaled_y = (top + i64::from(90 * display.scale)) as u32;
        for n in 0..8 * display.scale {
            let expected = if (n / display.scale).is_multiple_of(2) { RED } else { CYAN };
            assert_eq!(pixel(scaled_x + n, scaled_y), expected, "{output:?} at stripe column {n}");
        }
        assert_eq!(pixel(8, 8), [255, 255, 0, 255], "Canvas uses its own physical size");
        if output == [1025, 769] {
            assert_eq!(pixel(2, 2), [0, 0, 0, 255]);
            assert_eq!(pixel(991, 114), [31, 36, 43, 255]);
            assert_eq!(pixel(992, 114), [0, 0, 0, 255]);
            assert_eq!(pixel(32, 654), [0, 0, 0, 255]);
        }
    }
}
