use me_app::{App, CorePlugin};
use me_asset::{CookedTexture, CookedTextureFormat, SpriteFilterMode, SpriteImportSettings, cooker::MipSlice};
use me_base::{AssetGuid, Mat4, Vec3, Vec4};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedPrimitive, OrderedQuad, OrderedQuadStats, ProjectedQuad, wgpu};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, CanvasDraw, CanvasOverlay, ExtractedCamera, ExtractedScene, FrameTarget, PixelPerfectCamera2D, RenderPlugin, SceneRenderer, SpriteRenderer};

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
    for (size, scale, world_rect, crop) in [
        ([960, 540], 3, [0, 0, 960, 540], [0; 4]),
        ([1280, 720], 4, [0, 0, 1280, 720], [0; 4]),
        ([1025, 769], 3, [32, 114, 960, 540], [0; 4]),
        ([240, 135], 1, [-40, -23, 320, 180], [40, 40, 23, 22]),
    ] {
        let layout = scene.pixel_perfect_layout(size, 4096).unwrap().unwrap();
        assert_eq!((layout.scale, layout.world_rect(), layout.crop()), (scale, world_rect, crop));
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

#[test]
fn frame_camera_reports_effective_projection_and_fallback_identity() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let eye = Vec3::new(2.0, 3.0, 12.0);
    let entity = app.world.spawn((Camera3D {
        near: -1.0, far: 17.5, ..Default::default()
    }, LocalTransform::from_translation(eye), WorldTransform::default())).id();
    app.tick(0.0);
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    let target = [720, 512];
    let camera = scene.frame_camera(target, 4096).unwrap();
    assert_eq!(camera.entity, Some(entity));
    assert_eq!(camera.projection, CameraProjection::Perspective);
    assert_eq!((camera.position, camera.right, camera.up, camera.forward), (eye, Vec3::X, Vec3::Y, -Vec3::Z));
    assert!((camera.near - 0.01).abs() < 1e-6 && (camera.far - 17.5).abs() < 0.002, "{camera:?}");
    assert_eq!(camera.projection_rect, [0, 0, 720, 512]);
    assert_eq!(camera.visible_rect, [0, 0, 720, 512]);
    assert_eq!(camera.view_proj, scene.camera.proj * scene.camera.view);
    let clip = camera.view_proj * (eye - Vec3::Z).extend(1.0);
    let restored = camera.inv_view_proj * clip;
    assert!((restored.truncate() / restored.w).abs_diff_eq(eye - Vec3::Z, 0.0002), "{restored:?}");
    assert!(scene.frame_camera([720, 0], 4096).is_none());
    scene.camera.view = Mat4::ZERO;
    assert!(scene.frame_camera(target, 4096).is_none());
    assert_eq!(ExtractedScene::default().frame_camera(target, 4096).unwrap().entity, None);
}

#[test]
fn camera_description_drives_projected_canvas_on_the_final_pixel_target() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let entity = app.world.spawn((Camera3D {
        projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
        clear_color: [0.0, 0.0, 0.0, 1.0], orthographic_size: 6.0, near: 1.0, far: 21.0,
        pixel_perfect_2d: Some(PixelPerfectCamera2D::default()), ..Default::default()
    }, LocalTransform::from_translation(Vec3::new(0.018, -0.018, 10.0)), WorldTransform::default())).id();
    app.world.spawn((SpriteRenderer { color: [1.0, 0.0, 1.0, 1.0], ..Default::default() }, LocalTransform::default()));
    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>();
    let fallback = scene.frame_camera([1024, 768], 256).unwrap();
    assert_eq!(fallback.projection_rect, [0, 0, 1024, 768]);
    assert!((fallback.view_proj.x_axis.x - fallback.view_proj.y_axis.y * 0.75).abs() < 1e-6);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    for (size, rect, visible) in [
        ([1024, 768], [32, 114, 960, 540], [32, 114, 960, 540]),
        ([240, 135], [-40, -23, 320, 180], [0, 0, 240, 135]),
    ] {
        let camera = renderer.frame_camera(scene, size).unwrap();
        assert_eq!(camera.entity, Some(entity));
        assert_eq!((camera.projection_rect, camera.visible_rect), (rect, visible));
        assert!((camera.near - 1.0).abs() < 1e-5 && (camera.far - 21.0).abs() < 1e-5);
        assert_eq!(camera.position, Vec3::new(1.0 / 32.0, -1.0 / 32.0, 10.0));
        let center = camera.inv_view_proj * Vec4::new(0.0, 0.0, 0.0, 1.0);
        assert!((center.truncate() / center.w).abs_diff_eq(camera.position + camera.forward, 1e-5));
        let [w, h] = size;
        let world = OrderedQuad::solid([-10.0, -10.0, 20.0, 20.0], [0.0, 0.0, 1.0, 1.0], 0.0, None);
        let overlay = OrderedQuad::solid([0.0, 0.0, 16.0, 16.0], [1.0, 1.0, 0.0, 1.0], 0.0, None);
        let draws = [
            OrderedPrimitive::Projected(ProjectedQuad::new(world, Mat4::IDENTITY, camera.target_view_proj(), &[], Some(camera.target_clip())).unwrap()),
            OrderedPrimitive::Quad(overlay),
        ];
        let target = OffscreenCaptureTarget::new(&gpu, w, h);
        let stats = renderer.render_frame_with_draws(scene, FrameTarget { color: &target.view, depth: None, size, format: target.format },
            CanvasDraw { primitives: &draws, glyph_atlas: None });
        let rgba = target.readback_rgba8(&gpu).unwrap();
        let pixel = |x: u32, y: u32| -> [u8; 4] { rgba[((y * w + x) * 4) as usize..][..4].try_into().unwrap() };
        assert_eq!(stats.world, OrderedQuadStats { batches: 1, quads: 1 });
        assert_eq!(stats.overlay, OrderedQuadStats { batches: 2, quads: 2 });
        assert_eq!(pixel(8, 8), [255, 255, 0, 255], "Overlay runs after the camera-projected Canvas");
        assert_eq!(pixel(w / 2, h / 2), [0, 0, 255, 255], "the projected Canvas paints over world sprites");
        if w == 1024 {
            assert_eq!(pixel(32, 114), [0, 0, 255, 255]);
            assert_eq!(pixel(991, 653), [0, 0, 255, 255]);
            assert_eq!(pixel(31, 114), [0, 0, 0, 255]);
            assert_eq!(pixel(992, 653), [0, 0, 0, 255]);
        } else {
            assert_eq!(pixel(w - 1, h - 1), [0, 0, 255, 255]);
        }
        eprintln!("{} {:?}: {size:?}, R={rect:?}, V={visible:?}; sprites 1 batch / 1 quad, canvas 2 batches / 2 quads", gpu.caps.adapter_name, gpu.caps.backend);
    }
}
