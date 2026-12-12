use super::*;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::LocalTransform;
use me_gpu::{GpuDevice, wgpu};
use me_scene::MeshTextureRefs;
use std::{fs, time::{Duration, Instant}};

fn native_binding(maps: &mut ProjectMaps, state: &mut EditorState, world: &mut World, renderer: &mut SceneRenderer) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        maps.sync(world, state, renderer, false);
        if maps.pending.is_none() && maps.next(world).is_none() { break; }
        assert!(Instant::now() < deadline, "map decode did not settle");
        std::thread::yield_now();
    }
}

#[test]
fn mesh_textures_editor_gpu_refresh_relocation_and_stale_worker_isolation() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/mesh-texture-sync");
    fs::create_dir_all(&scratch).unwrap();
    let dir = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let root = dir.path();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let path = assets.join("same.png");
    let write = |color| image::RgbaImage::from_pixel(4, 4, image::Rgba(color)).save(&path).unwrap();
    write([234, 26, 44, 222]);
    let meta = AssetMeta::for_path("assets/same.png", ImporterKind::TextureColor);
    meta.write(&path).unwrap();
    let source = MeshTextureRef { guid: Some(meta.guid), path: "assets/same.png".into() };
    let mut state = EditorState::for_project(root.to_owned(), assets.clone());
    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default())).id();
    state.select_entity(Some(entity), &app);
    let index = state.asset_index.iter().position(|e| e.path == path).unwrap();
    let gpu = GpuDevice::new_headless(Default::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.configure_textures_for_scene([0; 4], (8, 8, 8, 8));
    state.assign_project_texture(index, false, &mut app, Some(&mut renderer));
    state.assign_project_texture(index, true, &mut app, Some(&mut renderer));
    let red = *blake3::hash(&fs::read(&path).unwrap()).as_bytes();
    let refs = app.world.get::<MeshTextureRefs>(entity).unwrap().clone();
    assert_eq!(refs.base.as_ref(), Some(&source));
    assert_eq!(refs.normal.as_ref(), Some(&source));
    let base = renderer.project_texture_layer(false, red).unwrap();
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().albedo_tex, base);
    let mut maps = ProjectMaps::default();
    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert!(maps.pending.is_some());
    write([18, 153, 231, 255]);
    let blue = *blake3::hash(&fs::read(&path).unwrap()).as_bytes();
    state.refresh_assets();
    native_binding(&mut maps, &mut state, &mut app.world, &mut renderer);
    let mesh = app.world.get::<MeshRenderer>(entity).unwrap();
    assert_ne!(mesh.albedo_tex, base);
    assert_eq!(Some(mesh.albedo_tex), renderer.project_texture_layer(false, blue));
    assert_eq!(Some(mesh.normal_tex), renderer.project_texture_layer(true, blue));

    // Force different slots for the next bank. The old path now names an unrelated asset.
    let moved = assets.join("moved.png");
    fs::rename(&path, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&path), AssetMeta::sidecar_path(&moved)).unwrap();
    write([44, 12, 196, 255]);
    AssetMeta::for_path("assets/unrelated.png", ImporterKind::Sprite).write(&path).unwrap();
    state.refresh_assets();
    renderer.configure_textures_for_scene([0; 4], (16, 16, 16, 16));
    assert_eq!(renderer.project_texture_layer(false, blue), None);
    for _ in 0..3 { assert_ne!(renderer.upload_albedo_rgba(1, 1, &[22, 12, 37, 255]), 0); }
    maps.sync(&mut app.world, &mut state, &mut renderer, true);
    let mesh = app.world.get::<MeshRenderer>(entity).unwrap();
    assert!(mesh.albedo_tex > 3);
    assert_eq!(Some(mesh.albedo_tex), renderer.project_texture_layer(false, blue));
    assert_eq!(Some(mesh.normal_tex), renderer.project_texture_layer(true, blue));
    let old = mesh.albedo_tex;
    fs::remove_file(&moved).unwrap();
    // Stable index and GPU bank must not trigger another disk read on every redraw.
    for _ in 0..8 { maps.sync(&mut app.world, &mut state, &mut renderer, false); }
    assert!(maps.pending.is_none());
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().albedo_tex, old);
    state.refresh_assets();
    native_binding(&mut maps, &mut state, &mut app.world, &mut renderer);
    let mesh = app.world.get::<MeshRenderer>(entity).unwrap();
    assert_eq!((mesh.albedo_tex, mesh.normal_tex), (0, 0));
    assert_eq!(app.world.get::<MeshTextureRefs>(entity), Some(&refs));
}
