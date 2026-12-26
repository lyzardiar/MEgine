use crate::{args::Options, headless_capture::begin_offscreen_session, load_app, write_png};
use me_ecs::{Entity, ParentEntity};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::{Camera3D, CameraTargetTexture, RenderTextureFrameState};
use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiCanvas, UiImage, scene_record_id};
use serde_json::json;
use std::{ffi::OsString, fs, path::Path};

const WIDTH: u32 = 128;
const HEIGHT: u32 = 96;

#[test]
#[ignore = "requires a headless GPU adapter and writes acceptance artifacts"]
fn render_texture_v57_player_offscreen() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = root.join("tmp/docs-artifacts/task_4b006823");
    fs::create_dir_all(&output).unwrap();
    let stage = me_project::StagingDir::new(&output).unwrap();
    let project = stage.path();
    fs::create_dir_all(project.join("assets")).unwrap();

    // Give the unchanged v57 path and slice key the shared acceptance atlas.
    let atlas = root.join("assets/camera-render-texture/OriginalSliced.png");
    fs::copy(&atlas, project.join("assets/legacy.png")).unwrap();
    let meta = fs::read_to_string(atlas.with_extension("png.meta")).unwrap();
    assert!(meta.contains("next_slice_id: 3") && meta.contains("id: 2, name: \"OriginalNineSlice\""));
    fs::write(project.join("assets/legacy.png.meta"), meta.replace("next_slice_id: 3", "next_slice_id: 8").replace("id: 2, name: \"OriginalNineSlice\"", "id: 7, name: \"OriginalNineSlice\"")).unwrap();

    let probes = [
        // ACES Filmic at EV 0 maps the linear clear color below to this sRGB background.
        ([4, 4], [59, 73, 96, 255]),
        ([25, 19], [236, 88, 136, 255]),
        ([64, 19], [101, 64, 230, 255]),
        ([102, 19], [120, 228, 108, 255]),
        ([25, 48], [255, 185, 50, 255]),
        ([64, 48], [69, 147, 217, 255]),
        ([102, 48], [204, 127, 63, 255]),
        ([25, 76], [180, 223, 63, 255]),
        ([64, 76], [43, 81, 173, 255]),
        ([102, 76], [237, 155, 219, 255]),
    ];
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let adapter = gpu.adapter.get_info();
    let args = ["--headless-capture", "--frames", "0", "--width", "128", "--height", "96"].map(OsString::from);
    let options = Options::parse(args).unwrap().unwrap();
    let fixtures = root.join("crates/me-scene/src/format/fixtures");
    let cases = [("ron", "render_texture_v57.ron"), ("bin", "render_texture_v57.mscene.bin")];
    let mut rows = Vec::new();
    for (format, fixture) in cases {
        let scene = format!("legacy.mscene.{format}");
        fs::copy(fixtures.join(fixture), project.join(&scene)).unwrap();
        let mut app = load_app(project, Some(Path::new(&scene)), true).unwrap();
        let camera = app.world.query::<(Entity, &Camera3D)>().single(&app.world).unwrap().0;
        assert_eq!(app.world.get::<Camera3D>(camera).unwrap().clear_color, [0.06, 0.08, 0.12, 1.0], "{format}");
        app.world.resource_mut::<me_render::RenderPipelineAsset>().tonemap_mode = me_render::TonemapMode::AcesFilmic;
        let old_id = scene_record_id(&app.world, camera);
        assert_eq!(old_id, Some(1), "{format}");
        let sprite = app.world.get::<UiImage>(camera).unwrap().clone();
        assert_eq!((sprite.sprite_path.as_str(), sprite.sprite_slice_id, sprite.draw_mode), ("assets/legacy.png", 7, me_base::SpriteDrawMode::Sliced), "{format}");
        assert_eq!(sprite.alpha_hit_threshold, Some(0.25), "{format}");
        assert!(!me_ui_bridge::render_texture::has_bindings(&mut app.world), "{format}");

        let scaler = CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() };
        let canvas_root = app.world.spawn((UiCanvas::default(), scaler)).id();
        app.world.entity_mut(camera).insert((ParentEntity(canvas_root), RectTransform { size_delta: [80.0, 60.0], ..Default::default() }));
        let (canvas, mut presentation) = begin_offscreen_session(&mut app, project, None, None, &options, &gpu).unwrap();
        canvas.refresh(&mut app);
        let (rgba, stats) = presentation.capture(&mut app, &gpu, WIDTH, HEIGHT).unwrap();
        let png = format!("v57-{format}.png");
        write_png(&output.join(&png), &rgba, WIDTH, HEIGHT).unwrap();

        let screen_camera = presentation.prepared_extracted_scene(&app).active_camera;
        let (bytes, slots) = presentation.scene_renderer().render_texture_pool_usage();
        let camera_target = app.world.get::<CameraTargetTexture>(camera).is_some();
        let frame_state = app.world.contains_resource::<RenderTextureFrameState>();
        let overlay_quads = stats.frame_2d.overlay.quads;
        let pixels: Vec<_> = probes.iter().map(|&([x, y], expected)| {
            let i = ((y * WIDTH + x) * 4) as usize;
            let actual: [u8; 4] = rgba[i..i + 4].try_into().unwrap();
            let max_rgb_diff = (0..3).map(|c| actual[c].abs_diff(expected[c])).max().unwrap();
            json!({"xy": [x, y], "expected_rgba": expected, "actual_rgba": actual, "max_rgb_diff": max_rgb_diff,
                "passed": max_rgb_diff <= 2 && actual[3] == expected[3]})
        }).collect();
        let passed = screen_camera == Some(camera) && !camera_target && !frame_state && bytes == 0 && slots == 0
            && overlay_quads == 9 && pixels.iter().all(|pixel| pixel["passed"] == true);
        rows.push(json!({"format": format, "fixture": fixture, "old_entity_id": old_id,
            "main_screen_camera_id": screen_camera.and_then(|entity| scene_record_id(&app.world, entity)),
            "camera_target_texture": camera_target, "render_texture_frame_state": frame_state, "rt_bytes": bytes, "rt_slots": slots,
            "sprite_path": sprite.sprite_path, "sprite_slice_id": sprite.sprite_slice_id, "sprite_draw_mode": "Sliced",
            "overlay_quads": overlay_quads, "pixels": pixels, "raw_frame": png, "passed": passed}));
        crate::end_player_session(&mut app);
    }
    let report = output.join("v57-report.json");
    fs::write(&report, serde_json::to_vec_pretty(&json!({"size": [WIDTH, HEIGHT], "adapter": adapter.name,
        "backend": format!("{:?}", adapter.backend), "cases": rows})).unwrap()).unwrap();
    assert!(rows.iter().all(|row| row["passed"] == true), "see {}", report.display());
}
