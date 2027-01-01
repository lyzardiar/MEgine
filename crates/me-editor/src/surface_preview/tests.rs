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
    let oversized = format!("//{}\n{GOOD}", "x".repeat(me_asset::surface_shader::MAX_BYTES));
    assert!(validate(&oversized).unwrap_err().contains("256 KiB"));
}

pub(super) fn stage() -> me_project::StagingDir {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/surface-checks");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(assets).unwrap();
    stage
}

#[test]
fn native_surface_preview_requires_author_action_and_preserves_last_good_on_hot_reload() {
    let stage = stage();
    let assets = stage.path().join("assets");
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
    assert!(state.surface_preview.grid.is_none());

    let compile = control("Compile", &path);
    command(&compile, &mut state, &mut app);
    redraw(&mut state, &mut renderer);
    assert!(state.surface_preview.grid.as_ref().unwrap().current(&state));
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

    command(&compile, &mut state, &mut app);
    redraw(&mut state, &mut renderer);
    assert!(renderer.current.is_some() && state.surface_preview.grid.is_none());
    command(&control("Live", &path), &mut state, &mut app);
    state.surface_preview.session.as_mut().unwrap().recheck = None;
    redraw(&mut state, &mut renderer);
    let session = state.surface_preview.session.as_ref().unwrap();
    assert!(state.surface_preview.grid.is_none());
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
    assert!(
        state.surface_preview.grid.is_none(),
        "Live alone cannot publish a tile"
    );

    state.selected_asset = Some(replacement);
    command(&compile, &mut state, &mut app);
    redraw(&mut state, &mut renderer);
    assert!(renderer.current.is_none() && state.surface_preview.session.is_none());
}

#[test]
fn native_compiled_grid_reuses_explicit_pixels_and_respects_two_viewport_rects() {
    let stage = stage();
    let assets = stage.path().join("assets");
    let path = assets.join("a.wgsl");
    let other = assets.join("b.wgsl");
    fs::write(&path, GREEN).unwrap();
    fs::write(&other, INVALID).unwrap();
    let mut app = me_app::App::new();
    let mut state = EditorState::for_project(stage.path().into(), assets);
    state.selected_asset = Some(path.clone());
    state.project_two_column = false;
    state.project_zoom = 64.0;
    let grid_paths = |state: &EditorState| {
        let mut tree = UiTree::new();
        let body = crate::project_panel::build_project_body(&mut tree, state, 700.0, 330.0);
        tree.set_root(body);
        tree.compute_layout(700.0, 330.0);
        tree.iter()
            .filter_map(|(_, node)| match &node.kind {
                WidgetKind::ViewportSlot {
                    view_id: GRID_ID,
                    title,
                } => Some(PathBuf::from(title)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(grid_paths(&state).is_empty());
    let gpu = GpuDevice::new_headless(GpuDeviceConfig {
        enable_validation: true,
        ..Default::default()
    })
    .unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, 128, 96);
    let mut renderer = Renderer::default();
    let mut tree = UiTree::new();
    let body = build(&mut tree, &state, &path, 372.0, 400.0);
    tree.set_root(body);
    tree.compute_layout(372.0, 400.0);
    renderer.collect(&tree, &me_ui::UiPainter::collect(&tree));
    command(&control("Compile", &path), &mut state, &mut app);
    renderer.prepare(&gpu, &mut state, output.format);
    assert_eq!(grid_paths(&state), [path.clone()]);

    let mut tree = UiTree::new();
    let rect = |x, y, width, height| UiStyle {
        absolute_pos: Some([x, y]),
        width: Some(width),
        height: Some(height),
        ..Default::default()
    };
    let root = tree.spawn("Root", WidgetKind::Panel, rect(0.0, 0.0, 128.0, 96.0));
    let inspector = tree.spawn(
        "Inspector",
        WidgetKind::ViewportSlot {
            view_id: VIEW_ID,
            title: path.to_str().unwrap().into(),
        },
        rect(4.0, 4.0, 32.0, 32.0),
    );
    tree.add_child(root, inspector);
    let project = tree.spawn(
        "FloatWin_1",
        WidgetKind::Panel,
        UiStyle {
            overlay: true,
            clip_children: true,
            ..rect(48.0, 24.0, 44.0, 40.0)
        },
    );
    tree.add_child(root, project);
    attach_grid_tile(&mut tree, project, &state, 0, &path, 64.0).unwrap();
    let cover = tree.spawn(
        "FloatWin_2",
        WidgetKind::Panel,
        UiStyle {
            overlay: true,
            ..rect(64.0, 24.0, 12.0, 40.0)
        },
    );
    tree.add_child(root, cover);
    tree.set_root(root);
    tree.compute_layout(128.0, 96.0);
    let paint = me_ui::UiPainter::collect(&tree);
    renderer.collect(&tree, &paint);
    renderer.prepare(&gpu, &mut state, output.format);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    me_gpu::OrderedQuadRenderer::clear_target(&mut encoder, &output.view, wgpu::Color::BLACK, None);
    for floating in [false, true] {
        renderer.draw(
            &gpu,
            &mut encoder,
            &paint,
            &output.view,
            [128, 96],
            floating,
        );
    }
    gpu.queue.submit([encoder.finish()]);
    let image = output.readback_rgba8(&gpu).unwrap();
    let pixel = |x: usize, y: usize| &image[(y * 128 + x) * 4..(y * 128 + x) * 4 + 4];
    for (x, y) in [(20, 20), (56, 44), (84, 44)] {
        assert_eq!(pixel(x, y), [0, 255, 0, 255]);
    }
    for (x, y) in [(70, 44), (98, 44), (56, 70)] {
        assert_eq!(pixel(x, y), [0, 0, 0, 255]);
    }

    state.selected_asset = Some(other.clone());
    renderer.prepare(&gpu, &mut state, output.format);
    assert!(renderer.current.is_none() && renderer.grid.view.is_some());
    assert_eq!(grid_paths(&state), [path.clone()]);
    state.assets_root = stage.path().join("another-mount");
    renderer.prepare(&gpu, &mut state, output.format);
    assert!(renderer.grid.view.is_none() && state.surface_preview.grid.is_none());
}
