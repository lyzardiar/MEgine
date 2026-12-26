use super::*;
use me_gpu::{GlyphAtlas, GpuDevice, GpuDeviceConfig, wgpu};
use me_render::{CameraTargetTexture, SceneRenderer};
use me_scene::UiImage;
use me_script::RenderTextureIdentifier;
use me_ui::{TextEngine, UiRect, ViewportSlotRect};
use me_ui_bridge::render_texture::{RT_PREVIEW_VIEW_ID, RenderTexturePreview, has_bindings};
use std::{fs, path::Path};

fn index_fixture() -> (me_project::StagingDir, std::path::PathBuf, &'static str) {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let project = me_project::StagingDir::new(&artifacts).unwrap();
    let assets = project.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let path = assets.join("MiniMap256.rendertexture.ron");
    let descriptor = include_str!("../../../../assets/camera-render-texture/MiniMap256.rendertexture.ron");
    fs::write(&path, descriptor).unwrap();
    fs::write(me_asset::AssetMeta::sidecar_path(&path), include_bytes!("../../../../assets/camera-render-texture/MiniMap256.rendertexture.ron.meta")).unwrap();
    (project, path, descriptor)
}

#[test]
fn render_texture_idle_releases_and_reopens_in_same_play_frame() {
    let (project, path, descriptor) = index_fixture();
    let mut state = EditorState::for_project(project.path().to_path_buf(), project.path().join("assets"));
    crate::render_texture_actions::refresh(&mut state);
    let guid = state.render_texture.index.resolve_identifier("MiniMap256").unwrap().guid;

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut atlas = GlyphAtlas::new(&gpu, 256);
    let mut text = TextEngine::new();
    let mut resources = CanvasResources { gpu: &gpu, renderer: &mut renderer, atlas: &mut atlas, text: &mut text };
    let mut app = crate::build_editor_shell_app(true);
    let mut canvas = CanvasPreview::default();
    app.world.insert_resource(RenderTexturePreview(Some(guid)));
    let visible = PaintOutput { viewports: vec![ViewportSlotRect { view_id: RT_PREVIEW_VIEW_ID, rect: UiRect::default() }], ..Default::default() };
    let hidden = PaintOutput::default();
    let frame = |canvas: &mut CanvasPreview, app: &mut App, state: &mut EditorState, resources: &mut CanvasResources<'_>, paint: &PaintOutput| {
        canvas.prepare_render_textures(app, state, paint, resources, &ParticleDrawFrame2D::default(), &ParticleDrawFrame3D::default());
    };
    let size = |app: &App| app.world.resource::<RenderTextureFrameState>().asset(guid).unwrap().effective_size;
    let resize = |app: &mut App, size| app.world.insert_resource(RenderTextureResizes(vec![(RenderTextureIdentifier::Name("MiniMap256".into()), size)]));
    let released = |app: &App, resources: &CanvasResources<'_>| {
        assert!(!app.world.contains_resource::<RenderTextureFrameState>());
        assert!(!app.world.contains_resource::<RenderTextureSizes>());
        assert_eq!(resources.renderer.render_texture_pool_usage(), (0, 0));
    };

    frame(&mut canvas, &mut app, &mut state, &mut resources, &visible);
    assert_eq!(size(&app), Some([256, 256]));
    state.is_playing = true;
    resize(&mut app, [160, 64]);
    frame(&mut canvas, &mut app, &mut state, &mut resources, &visible);
    assert_eq!(size(&app), Some([160, 64]));
    frame(&mut canvas, &mut app, &mut state, &mut resources, &hidden);
    released(&app, &resources);
    let last_work = canvas.render_texture_edit_frame;
    frame(&mut canvas, &mut app, &mut state, &mut resources, &hidden);
    assert_eq!(canvas.render_texture_edit_frame, last_work);

    resize(&mut app, [96, 48]);
    frame(&mut canvas, &mut app, &mut state, &mut resources, &hidden);
    released(&app, &resources);
    assert!(!app.world.contains_resource::<RenderTextureResizes>());
    frame(&mut canvas, &mut app, &mut state, &mut resources, &visible);
    assert_eq!(size(&app), Some([96, 48]));
    frame(&mut canvas, &mut app, &mut state, &mut resources, &hidden);
    released(&app, &resources);

    state.is_playing = false;
    frame(&mut canvas, &mut app, &mut state, &mut resources, &hidden);
    released(&app, &resources);
    fs::write(&path, descriptor.replace("width: 256", "width: 128")).unwrap();
    state.is_playing = true;
    frame(&mut canvas, &mut app, &mut state, &mut resources, &visible);
    assert_eq!(size(&app), Some([128, 256]));
}

#[test]
fn render_texture_bindings_ignore_standby_camera_and_source_image() {
    let mut world = me_ecs::World::new();
    let camera = world.spawn(CameraTargetTexture::default()).id();
    let image = world.spawn(UiImage::default()).id();
    let target = me_asset::RenderTextureRef { guid: None, path: "assets/missing.rendertexture.ron".into() };
    assert!(!has_bindings(&mut world));

    world.get_mut::<CameraTargetTexture>(camera).unwrap().set_target(target.clone());
    assert!(has_bindings(&mut world));
    world.get_mut::<CameraTargetTexture>(camera).unwrap().set_target(Default::default());
    assert!(!has_bindings(&mut world));
    assert!(world.get::<CameraTargetTexture>(camera).is_some());

    world.get_mut::<UiImage>(image).unwrap().set_render_texture(target);
    assert!(has_bindings(&mut world));
    world.get_mut::<UiImage>(image).unwrap().set_render_texture(Default::default());
    assert!(!has_bindings(&mut world));
}

#[test]
fn idle_render_texture_index_publishes_once() {
    let (project, path, descriptor) = index_fixture();
    let mut state = EditorState::for_project(project.path().to_path_buf(), project.path().join("assets"));
    let mut canvas = CanvasPreview::default();
    canvas.render_texture_index.update(&mut state, true, Instant::now());
    fs::write(&path, descriptor.replace("width: 256", "width: 128")).unwrap();

    let (send, receive) = mpsc::channel();
    canvas.render_texture_index.pending = Some(IndexScan::new(&state, receive));
    let now = canvas.render_texture_index.completed.unwrap() + INDEX_REFRESH_INTERVAL * 2;
    assert!(!canvas.poll_render_texture_index(&mut state, now));
    send.send(Some(RenderTextureAssetIndex::scan(project.path()).unwrap())).unwrap();
    assert!(canvas.poll_render_texture_index(&mut state, now));
    assert!(!canvas.poll_render_texture_index(&mut state, now));
    assert!(canvas.render_texture_index.pending.is_none());
    assert_eq!(canvas.render_texture_index.completed, Some(now));
    assert_eq!(state.render_texture.index.resolve_identifier("MiniMap256").unwrap().descriptor.width, 128);
}

#[test]
fn active_index_reuses_snapshot_and_rescans_on_reentry() {
    let (project, path, descriptor) = index_fixture();
    let mut state = EditorState::for_project(project.path().to_path_buf(), project.path().join("assets"));
    state.render_texture.index = Default::default();
    let mut refresh = IndexRefresh::default();
    let width = |state: &EditorState| state.render_texture.index.resolve_identifier("MiniMap256").map(|source| source.descriptor.width).ok();
    refresh.update(&mut state, false, Instant::now());
    assert_eq!(width(&state), None);
    assert!(refresh.pending.is_none());

    refresh.update(&mut state, true, Instant::now());
    assert_eq!(width(&state), Some(256));
    let completed = refresh.completed.unwrap();
    fs::write(&path, descriptor.replace("width: 256", "width: 128")).unwrap();
    for _ in 0..4 { refresh.update(&mut state, true, completed + INDEX_REFRESH_INTERVAL / 2); }
    assert_eq!(width(&state), Some(256));
    assert!(refresh.pending.is_none());

    let (send, receive) = mpsc::channel();
    refresh.pending = Some(IndexScan::new(&state, receive));
    refresh.update(&mut state, false, completed);
    assert_eq!(width(&state), Some(256));
    refresh.update(&mut state, true, completed);
    assert_eq!(width(&state), Some(128));
    send.send(Some(RenderTextureAssetIndex::default())).unwrap();
    let reopened = refresh.completed.unwrap();
    refresh.update(&mut state, true, reopened);
    assert_eq!(width(&state), Some(128));
    assert!(refresh.pending.is_none());
}

#[test]
fn completed_index_work_is_rate_limited_and_superseded_scans_are_discarded() {
    let (project, path, descriptor) = index_fixture();
    let mut state = EditorState::for_project(project.path().to_path_buf(), project.path().join("assets"));
    let mut refresh = IndexRefresh::default();
    let width = |state: &EditorState| state.render_texture.index.resolve_identifier("MiniMap256").unwrap().descriptor.width;
    refresh.update(&mut state, true, Instant::now());
    fs::write(&path, descriptor.replace("width: 256", "width: 128")).unwrap();

    let (send, receive) = mpsc::channel();
    refresh.pending = Some(IndexScan::new(&state, receive));
    let received = refresh.completed.unwrap() + INDEX_REFRESH_INTERVAL * 2;
    refresh.update(&mut state, true, received);
    assert_eq!(width(&state), 256);
    send.send(Some(RenderTextureAssetIndex::scan(project.path()).unwrap())).unwrap();
    refresh.update(&mut state, true, received);
    assert_eq!(width(&state), 128);
    assert_eq!(refresh.completed, Some(received));
    refresh.update(&mut state, true, received + INDEX_REFRESH_INTERVAL / 2);
    assert!(refresh.pending.is_none());

    let invalidate: [fn(&mut EditorState); 4] = [
        |state| { state.project_root.push("other-project"); },
        |state| { state.assets_root.push("other-mount"); },
        |state| { state.asset_index_revision += 1; },
        |state| { crate::render_texture_actions::refresh(state); },
    ];
    let mut now = received;
    for change in invalidate {
        let (send, receive) = mpsc::channel();
        refresh.pending = Some(IndexScan::new(&state, receive));
        change(&mut state);
        send.send(Some(RenderTextureAssetIndex::default())).unwrap();
        now += INDEX_REFRESH_INTERVAL;
        refresh.update(&mut state, true, now);
        assert!(refresh.pending.is_none());
        assert_eq!(width(&state), 128);
        state.project_root = project.path().to_path_buf();
    }
}
