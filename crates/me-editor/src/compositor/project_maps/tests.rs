use super::*;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::LocalTransform;
use me_gpu::{GpuDevice, wgpu};
use me_scene::MeshTextureRefs;
use std::{fs, path::Path, time::{Duration, Instant}};

/// Export the same authored material through the editor save path for cold-start
/// comparisons in distinct Editor, Player and packaged Player processes.
#[test]
#[ignore = "exports a fresh project for the native material render comparison"]
fn mesh_texture_cold_start_project_probe() {
    use me_scene::format::capture_scene_document;
    let label = std::env::var("ME_MESH_MAP_PROBE").expect("set ME_MESH_MAP_PROBE to a new directory name");
    assert!(!label.is_empty() && label.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap().join(label);
    fs::create_dir(&root).expect("the probe never replaces a previous export");
    let assets = root.join("assets");
    fs::create_dir_all(assets.join("Maps")).unwrap();
    fs::create_dir_all(assets.join("scenes")).unwrap();
    let color = "assets/Maps/Coral.png";
    let normal = "assets/Maps/Ridges.png";
    for (file, kind) in [(color, ImporterKind::TextureColor), (normal, ImporterKind::TextureNormal), ("assets/Maps/Unused.png", ImporterKind::TextureColor)] {
        let image = image::RgbaImage::from_fn(128, 128, |x, y| {
            let odd = (x / 16 + y / 16) % 2 == 0;
            image::Rgba(if file == normal {
                if odd { [52, 180, 214, 255] } else { [208, 82, 222, 255] }
            } else if file == color {
                if odd { [243, 85, 47, 255] } else { [24, 194, 190, 255] }
            } else { [0, 255, 0, 255] })
        });
        image.save(root.join(file)).unwrap();
        AssetMeta::for_path(file, kind).write(&root.join(file)).unwrap();
    }
    let mut state = EditorState::for_project(root.clone(), assets);
    let mut app = crate::build_editor_app(true);
    state.select_by_name(&mut app, "HeroSphere");
    let hero = state.inspected_entity().unwrap();
    let mut mesh = app.world.get_mut::<MeshRenderer>(hero).unwrap();
    mesh.metallic = 0.18;
    mesh.roughness = 0.43;
    mesh.base_color = [1.0; 4];
    let mut renderer = SceneRenderer::new(GpuDevice::new_headless(Default::default()).unwrap(), wgpu::TextureFormat::Rgba8UnormSrgb);
    // Force non-default layer order during authoring. Newly started hosts don't have this layer.
    renderer.upload_albedo_rgba(1, 1, &[0, 255, 0, 255]);
    let mut rows = Vec::new();
    for (name, assign) in [("Plain.mscene.ron", None), ("Base.mscene.ron", Some((false, color))),
        // The RON source also emits Both.mscene.bin when packaged. Keep the
        // independently authored binary under a distinct archive name.
        ("Both.mscene.ron", Some((true, normal))), ("BothBinary.mscene.bin", None)] {
        if let Some((norm, file)) = assign {
            let index = state.asset_index.iter().position(|row| row.path == root.join(file)).unwrap();
            state.assign_project_texture(index, norm, &mut app, Some(&mut renderer));
            let map = app.world.get::<MeshTextureRefs>(hero).unwrap().get(norm).unwrap();
            assert_eq!(map.path, file);
            assert!(map.guid.is_some());
        }
        let scene = capture_scene_document(&mut app.world, "Material Preview");
        let relative = format!("assets/scenes/{name}");
        let path = root.join(&relative);
        crate::scene_document::save_scene_document(&path, &relative, &scene).unwrap();
        let guid = AssetMeta::for_path(&relative, ImporterKind::Scene).guid;
        let enabled = name.starts_with("Both");
        rows.push(format!("(guid:{},path:{relative:?},enabled:{enabled})", ron::to_string(&guid).unwrap()));
    }
    fs::write(root.join("meproject.ron"), format!("(schema_version:1,name:\"Map Capture\",engine_version:\"2.0.0-alpha.0\",startup_scene:\"assets/scenes/Both.mscene.ron\",scenes:Some([{}]))", rows.join(","))).unwrap();
    let mesh = app.world.get::<MeshRenderer>(hero).unwrap();
    assert!(mesh.albedo_tex > 1 && mesh.normal_tex != 0);
    println!("Map capture {} base={} normal={}", root.display(), mesh.albedo_tex, mesh.normal_tex);
}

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
fn interactive_map_requests_continue_from_completion_wakes() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/mesh-texture-sync");
    fs::create_dir_all(&scratch).unwrap();
    let dir = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let root = dir.path();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let mut sources = (0u8..6).map(|i| {
        let name = format!("map-{i}.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 128 + i, 255, 255])).save(assets.join(&name)).unwrap();
        MeshTextureRef { guid: None, path: format!("assets/{name}") }
    }).collect::<Vec<_>>();
    let normal = sources.pop().unwrap();
    let missing = "assets/missing.png";
    let missing = MeshTextureRef { guid: Some(AssetMeta::for_path(missing, ImporterKind::TextureColor).guid), path: missing.into() };
    let mut state = EditorState::for_project(root.to_owned(), assets.clone());
    let mut app = crate::build_editor_app(true);
    let owner = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default(), MeshTextureRefs { base: Some(missing), normal: Some(normal.clone()), ..Default::default() })).id();
    let gpu = GpuDevice::new_headless(Default::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.configure_textures_for_scene([8, 8, 0, 0], (8, 8, 8, 8));
    let (wake, events) = mpsc::channel();
    let mut maps = ProjectMaps::default();
    maps.set_wake(Arc::new(move || { let _ = wake.send(()); }));

    let (unfinished, job) = mpsc::sync_channel(1);
    maps.pending = Some(Pending { epoch: maps.epoch, path: normal.path.clone(), key: normal, normal: true, job });
    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert!(maps.pending.is_some());
    assert!(matches!(events.try_recv(), Err(mpsc::TryRecvError::Empty)));
    drop(unfinished);

    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert!(maps.pending.is_none());
    events.recv_timeout(Duration::from_secs(5)).expect("missing GUID must wake the next request");
    let others = sources.into_iter().map(|mut base| {
        base.path = base.path.replace('/', "\\");
        app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default(), MeshTextureRefs { base: Some(base), ..Default::default() })).id()
    }).collect::<Vec<_>>();
    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert!(maps.pending.is_some());
    state.asset_index_revision = state.asset_index_revision.wrapping_add(1);
    events.recv_timeout(Duration::from_secs(5)).expect("stale completion must still wake the editor");
    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert_eq!(maps.decoded, 0, "the retired epoch must not upload");

    for _ in 0..8 {
        if maps.pending.is_none() && maps.next(&app.world).is_none() { break; }
        events.recv_timeout(Duration::from_secs(5)).expect("work stalled without a completion wake");
        maps.sync(&mut app.world, &mut state, &mut renderer, false);
    }
    assert_eq!(maps.decoded, 6);
    assert!(maps.pending.is_none());
    assert!(maps.next(&app.world).is_none());
    let mesh = app.world.get::<MeshRenderer>(owner).unwrap();
    assert_eq!(mesh.albedo_tex, 0);
    assert_ne!(mesh.normal_tex, 0);
    assert!(others.iter().all(|&entity| app.world.get::<MeshRenderer>(entity).unwrap().albedo_tex != 0));
    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert!(matches!(events.recv_timeout(Duration::from_millis(50)), Err(mpsc::RecvTimeoutError::Timeout)));

    if cfg!(windows) { assert_eq!(path_key("assets\\MAP-1.PNG"), path_key("assets/map-1.png")); }
    fs::remove_file(assets.join("map-0.png")).unwrap();
    state.refresh_assets();
    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert_eq!(app.world.get::<MeshRenderer>(others[0]).unwrap().albedo_tex, 0, "deleted path-only map must clear on the first redraw");
    assert_ne!(app.world.get::<MeshRenderer>(others[1]).unwrap().albedo_tex, 0, "unchanged path-only map must stay visible during recheck");
}

#[test]
fn interactive_map_sync_reuses_startup_layers_and_keeps_legacy_slots() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/mesh-texture-sync");
    fs::create_dir_all(&scratch).unwrap();
    let dir = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let root = dir.path();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let write = |name: &str, pixel: [u8; 4]| image::RgbaImage::from_pixel(4, 4, image::Rgba(pixel)).save(assets.join(name)).unwrap();
    write("base.png", [176, 130, 231, 255]);
    write("normal.tga", [128, 128, 255, 255]);
    write("new-normal.png", [78, 155, 237, 255]);
    let source = |path: &str| Some(MeshTextureRef { guid: None, path: format!("assets/{path}") });
    let refs = MeshTextureRefs { base: source("base.png"), normal: source("normal.tga"), orm: source("base.png"), emission: source("base.png") };
    let mut state = EditorState::for_project(root.to_owned(), assets.clone());
    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default(), refs.clone())).id();
    let gpu = GpuDevice::new_headless(Default::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.configure_textures_for_scene([0; 4], (8, 16, 8, 8));
    assert!(state.sync_project_textures(&mut app, &mut renderer));
    let layers = |world: &World, entity| MaterialMap::ALL.map(|map| map.layer(world.get::<MeshRenderer>(entity).unwrap()));
    let staged = layers(&app.world, entity);
    assert!(!staged.contains(&0));
    let mut maps = ProjectMaps::default();
    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert_eq!(layers(&app.world, entity), staged);
    native_binding(&mut maps, &mut state, &mut app.world, &mut renderer);
    assert_eq!(maps.decoded, 0);
    assert_eq!(layers(&app.world, entity), staged);

    let mut new_refs = refs;
    new_refs.normal = source("new-normal.png");
    let new = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default(), new_refs)).id();
    let legacy = |map, source: &MeshTextureRef| !owns(map, source);
    assert!(state.sync_project_textures_with(&mut app, &mut renderer, legacy));
    assert_eq!(layers(&app.world, new), [0, 0, staged[2], staged[3]]);
    native_binding(&mut maps, &mut state, &mut app.world, &mut renderer);
    let live = layers(&app.world, new);
    assert_eq!(live[0], staged[0]);
    assert!(live[1] > staged[1]);
    assert_eq!(maps.decoded, 1);
    write("base.png", [31, 118, 63, 255]);
    state.refresh_assets();
    state.sync_project_textures_with(&mut app, &mut renderer, legacy);
    assert_eq!(layers(&app.world, new)[0], live[0]);
    native_binding(&mut maps, &mut state, &mut app.world, &mut renderer);
    let after = layers(&app.world, new);
    assert_ne!(after[0], live[0]);
    assert_eq!(after[1], live[1]);
    assert_eq!(layers(&app.world, entity)[0], after[0]);
    assert!(!state.sync_project_textures_with(&mut app, &mut renderer, legacy));
    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert_eq!(layers(&app.world, new), after);
    assert_eq!(layers(&app.world, entity)[0], after[0]);
}

/// Reimporting an unrelated asset must not produce even one frame with both
/// texture slots reset. Use a real GPU bank and an actual asynchronous refresh.
#[test]
#[ignore = "headless GPU map refresh continuity probe"]
fn mesh_texture_reimport_keeps_previous_layers_until_new_data_is_ready() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/mesh-texture-sync");
    fs::create_dir_all(&scratch).unwrap();
    let dir = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let root = dir.path();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let path = assets.join("surface.png");
    let write = |rgba| image::RgbaImage::from_pixel(32, 32, image::Rgba(rgba)).save(&path).unwrap();
    write([176u8, 130, 231, 255]);
    let meta = AssetMeta::for_path("assets/surface.png", ImporterKind::TextureColor);
    meta.write(&path).unwrap();
    let source = MeshTextureRef { guid: Some(meta.guid), path: "assets/surface.png".into() };
    let refs = MeshTextureRefs { base: Some(source.clone()), normal: Some(source), ..Default::default() };
    let mut state = EditorState::for_project(root.to_owned(), assets.clone());
    let mut app = crate::build_editor_app(true);
    let owner = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default(), refs.clone())).id();
    let gpu = GpuDevice::new_headless(Default::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut maps = ProjectMaps::default();
    let layers = |world: &World| {
        let m = world.get::<MeshRenderer>(owner).unwrap();
        [m.albedo_tex, m.normal_tex]
    };
    native_binding(&mut maps, &mut state, &mut app.world, &mut renderer);
    let first = layers(&app.world);
    assert!(!first.contains(&0));
    let decoded = maps.decoded;
    for i in 0..3 {
        fs::write(assets.join("unrelated.txt"), [i]).unwrap();
        state.refresh_assets();
        maps.sync(&mut app.world, &mut state, &mut renderer, false);
        let waiting = layers(&app.world);
        native_binding(&mut maps, &mut state, &mut app.world, &mut renderer);
        let finished = layers(&app.world);
        println!("unrelated refresh {i}: first={first:?} awaiting={waiting:?} finished={finished:?}");
        assert_eq!(finished, first);
        assert_eq!(waiting, first, "unrelated reindex produced a blank material frame");
        assert_eq!(maps.decoded, decoded, "reindex must reuse the GPU layer");
    }
    write([38, 195, 226, 255]);
    let digest = *blake3::hash(&fs::read(&path).unwrap()).as_bytes();
    state.refresh_assets();
    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert_eq!(layers(&app.world), first);
    native_binding(&mut maps, &mut state, &mut app.world, &mut renderer);
    let updated = layers(&app.world);
    assert_eq!(maps.decoded, decoded + 2);
    println!("source refresh: first={first:?} updated={updated:?}");
    assert_ne!(updated, first);
    for (role, layer) in updated.into_iter().enumerate() {
        assert_eq!(Some(layer), renderer.project_texture_layer(role == 1, digest));
    }
    fs::remove_file(&path).unwrap();
    state.refresh_assets();
    maps.sync(&mut app.world, &mut state, &mut renderer, false);
    assert_eq!(layers(&app.world), [0, 0], "a missing GUID cannot keep stale pixels");
    assert_eq!(app.world.get::<MeshTextureRefs>(owner), Some(&refs));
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
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().albedo_tex, base);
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
