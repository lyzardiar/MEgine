use super::*;
use me_gpu::GpuDeviceConfig;
use std::fs;

const GOOD: &str = "@fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> { return vec4(uv.x, uv.y, 0.0, 1.0); }";
const GREEN: &str = "@fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> { return vec4(0.0, 1.0, 0.0, 1.0); }";
const INVALID: &str = "@fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> { return invalid_expression; }";

#[test]
fn preview_validates_the_explicit_uv_fragment_contract() {
    validate(GOOD).unwrap();
    let malformed = validate(INVALID).unwrap_err();
    assert!(malformed.contains("invalid_expression"), "{malformed}");
    let wrong_location = GOOD.replace("@location(2)", "@location(1)");
    assert!(
        validate(&wrong_location)
            .unwrap_err()
            .contains("location(2)")
    );
    let resource = format!("@group(0) @binding(0) var tex: texture_2d<f32>; {GOOD}");
    assert!(validate(&resource).is_err());
    let looping = GOOD.replace("return", "var value = 1.0; loop { value += 0.5; } return");
    assert!(validate(&looping).is_err());
    let function = format!("fn extra(x: f32) -> f32 {{ return x * x; }} {GOOD}");
    assert!(validate(&function).is_err());
    let array = GOOD.replace("return", "let large = array(0.0, 0.5); return");
    assert!(validate(&array).is_err());
    let oversized = format!("//{}\n{GOOD}", "x".repeat(MAX_BYTES as usize));
    assert!(validate(&oversized).unwrap_err().contains("16 KiB"));
}

#[test]
fn native_surface_preview_requires_author_action_and_preserves_last_good_on_hot_reload() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/surface-checks");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let path = assets.join("preview.wgsl");
    let replacement = assets.join("different.wgsl");
    fs::write(&path, GOOD).unwrap();
    fs::write(&replacement, GREEN).unwrap();
    let mut app = me_app::App::new();
    let mut state = EditorState::for_project(stage.path().to_owned(), assets);
    state.selected_asset = Some(path.clone());
    let gpu = GpuDevice::new_headless(GpuDeviceConfig {
        enable_validation: true,
        ..Default::default()
    })
    .unwrap();
    let mut renderer = Renderer::default();
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let redraw = |state: &mut EditorState, renderer: &mut Renderer| {
        let mut tree = UiTree::new();
        let panel = build(&mut tree, state, &path, 372.0, 400.0);
        tree.set_root(panel);
        tree.compute_layout(372.0, 400.0);
        renderer.collect(&tree, &me_ui::UiPainter::collect(&tree));
        renderer.prepare(&gpu, state, format);
    };
    redraw(&mut state, &mut renderer);
    assert!(renderer.current.is_none());

    let compile = control("Compile", &path);
    command(&compile, &mut state, &mut app);
    redraw(&mut state, &mut renderer);
    let gradient = renderer
        .current
        .as_ref()
        .unwrap()
        .readback_rgba8(&gpu)
        .unwrap();
    let channel = |pixels: &[u8], x, y, c| pixels[((y * EDGE + x) * 4 + c) as usize];
    assert!(channel(&gradient, 4, 30, 0) < channel(&gradient, EDGE - 4, 30, 0));
    assert!(channel(&gradient, 30, 4, 1) < channel(&gradient, 30, EDGE - 4, 1));

    fs::write(&path, INVALID).unwrap();
    redraw(&mut state, &mut renderer);
    assert!(
        state
            .surface_preview
            .session
            .as_ref()
            .unwrap()
            .error
            .is_none()
    );

    command(&control("Live", &path), &mut state, &mut app);
    state.surface_preview.session.as_mut().unwrap().recheck = None;
    redraw(&mut state, &mut renderer);
    let session = state.surface_preview.session.as_ref().unwrap();
    assert!(
        session
            .error
            .as_ref()
            .unwrap()
            .contains("invalid_expression")
    );
    let unchanged = renderer
        .current
        .as_ref()
        .unwrap()
        .readback_rgba8(&gpu)
        .unwrap();
    assert_eq!(unchanged, gradient);

    fs::write(&path, GREEN).unwrap();
    state.surface_preview.session.as_mut().unwrap().recheck = None;
    redraw(&mut state, &mut renderer);
    assert!(
        state
            .surface_preview
            .session
            .as_ref()
            .unwrap()
            .error
            .is_none()
    );
    let green = renderer
        .current
        .as_ref()
        .unwrap()
        .readback_rgba8(&gpu)
        .unwrap();
    assert_eq!(green[0..4], [0, 255, 0, 255]);

    state.selected_asset = Some(replacement);
    command(&compile, &mut state, &mut app);
    redraw(&mut state, &mut renderer);
    assert!(renderer.current.is_none() && state.surface_preview.session.is_none());
}
