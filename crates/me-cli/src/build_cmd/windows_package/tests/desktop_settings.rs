use super::*;
use me_asset::{CookCache, CookedTextureFormat, TextureImportSettings, load_cooked_texture};
use me_project::{frame_pacing::{FRAME_PACING_PATH, ProjectFramePacing}, player_settings::{PLAYER_SETTINGS_PATH, ProjectPlayerSettings, WindowMode}};

#[test]
fn desktop_player_identity_follows_icon_guid_and_preserves_the_last_good_package() {
    use me_asset::window_icon;
    #[derive(Deserialize)]
    struct Identity { application_id: Option<String>, version: Option<String>, window_icon_hash: Option<String> }
    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let build = || build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let source = project.join("assets/icon.png");
    let meta = AssetMeta::for_path("assets/icon.png", ImporterKind::TextureColor);
    image::RgbaImage::from_pixel(320, 320, image::Rgba([12, 54, 89, 255])).save(&source).unwrap();
    meta.write(&source).unwrap();
    let settings = ProjectPlayerSettings {
        application_id: Some("com.studio.star".into()), version: Some("0.9.1-beta.2".into()), window_icon: Some(meta.guid),
        ..Default::default()
    };
    write(&project, PLAYER_SETTINGS_PATH, ron::to_string(&settings).unwrap().as_bytes());
    let (_, manifest) = build().unwrap();
    let identity = || ron::from_str::<Identity>(&fs::read_to_string(&manifest).unwrap()).unwrap();
    let icon = package.join(window_icon::PACKAGE_PATH);
    let published = identity();
    assert_eq!(published.application_id, settings.application_id);
    assert_eq!(published.version, settings.version);
    assert_eq!(published.window_icon_hash, Some(crate::package_output::hash_payload_file(&icon).unwrap()));
    assert_eq!(ProjectPlayerSettings::load(&package).unwrap(), settings);
    assert_eq!(window_icon::from_package(&package).unwrap().dimensions(), (256, 256));
    assert!(!package.join("assets/icon.png").exists());
    let renamed = source.with_file_name("renamed.png");
    fs::rename(&source, &renamed).unwrap();
    fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&renamed)).unwrap();
    image::RgbaImage::from_pixel(16, 16, image::Rgba([123, 0, 11, 128])).save(&renamed).unwrap();
    build().unwrap();
    assert_eq!(window_icon::from_package(&package).unwrap().dimensions(), (16, 16));
    assert_ne!(identity().window_icon_hash, published.window_icon_hash);
    let previous = fs::read(&manifest).unwrap();
    let saved = fs::read(&icon).unwrap();
    let original = fs::read(&renamed).unwrap();
    fs::write(&renamed, b"corrupt").unwrap();
    assert!(build().unwrap_err().contains("InvalidWindowIcon"));
    assert_eq!(fs::read(&icon).unwrap(), saved);
    assert_eq!(fs::read(&manifest).unwrap(), previous);
    fs::write(&renamed, original).unwrap();
    fs::remove_file(project.join(PLAYER_SETTINGS_PATH)).unwrap();
    fs::write(&icon, b"local edit").unwrap();
    assert!(build().unwrap_err().contains("WindowIconPackageFileChanged"));
    assert_eq!(fs::read(&icon).unwrap(), b"local edit");
    assert_eq!(fs::read(&manifest).unwrap(), previous);
    fs::write(&icon, saved).unwrap();
    build().unwrap();
    assert!(!icon.exists() && !package.join(PLAYER_SETTINGS_PATH).exists());
    let missing = identity();
    assert!(missing.application_id.is_none() && missing.version.is_none() && missing.window_icon_hash.is_none());
}

#[test]
fn desktop_player_settings_package_updates_retires_and_protects_user_files() {
    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let build = || build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let player = package.join(PLAYER_SETTINGS_PATH);
    let pacing = package.join(FRAME_PACING_PATH);
    write(&project, PLAYER_SETTINGS_PATH, br#"(title:"First",mode:Maximized,resolution:Some((1600,900)))"#);
    write(&project, FRAME_PACING_PATH, b"(target_frame_rate:Some(90),vsync:false)");
    let (_, manifest) = build().unwrap();
    assert_eq!(ProjectPlayerSettings::load(&package).unwrap(), ProjectPlayerSettings::load(&project).unwrap());
    assert_eq!(ProjectFramePacing::load(&package).unwrap(), ProjectFramePacing::load(&project).unwrap());
    write(&project, PLAYER_SETTINGS_PATH, br#"(title:"Second",mode:Borderless,resizable:false)"#);
    write(&project, FRAME_PACING_PATH, b"(target_frame_rate:Some(30))");
    build().unwrap();
    let updated = ProjectPlayerSettings::load(&package).unwrap();
    assert_eq!((updated.title.as_str(), updated.mode, updated.resizable), ("Second", WindowMode::Borderless, false));
    assert_eq!(ProjectFramePacing::load(&package).unwrap().target_frame_rate, Some(30));

    let previous = fs::read(&manifest).unwrap();
    let saved = fs::read(&player).unwrap();
    fs::write(&player, b"local edit").unwrap();
    fs::remove_file(project.join(PLAYER_SETTINGS_PATH)).unwrap();
    write(&project, FRAME_PACING_PATH, b"()");
    assert!(build().unwrap_err().contains("PlayerSettingsPackageFileChanged"));
    assert_eq!(fs::read(&manifest).unwrap(), previous);
    assert_eq!(fs::read(&player).unwrap(), b"local edit");
    assert!(pacing.exists());
    fs::write(&player, saved).unwrap();
    build().unwrap();
    assert!(!player.exists() && !pacing.exists());
    write(&package, PLAYER_SETTINGS_PATH, b"untracked");
    write(&project, PLAYER_SETTINGS_PATH, br#"(title:"New")"#);
    assert!(build().unwrap_err().contains("PlayerSettingsPackageFileChanged"));
    assert_eq!(fs::read(&player).unwrap(), b"untracked");
}

#[test]
fn desktop_physics_layers_package_validates_replaces_and_retires_both_dimensions() {
    use me_project::physics_layers::{PHYSICS_LAYERS_PATH, ProjectPhysicsLayers};
    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let build = || build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let output = package.join(PHYSICS_LAYERS_PATH);
    let save = |layers: &ProjectPhysicsLayers| write(&project, PHYSICS_LAYERS_PATH, ron::to_string(layers).unwrap().as_bytes());
    let (_, manifest) = build().unwrap();
    assert!(!output.exists());
    let mut layers = ProjectPhysicsLayers::default();
    for (is_3d, a, b) in [(true, 1, 31), (false, 0, 8)] {
        assert!(layers.set_pair(is_3d, a, b, false));
        save(&layers);
        build().unwrap();
        assert_eq!(ProjectPhysicsLayers::load(&package).unwrap(), layers);
    }
    let previous = fs::read(&manifest).unwrap();
    let saved = fs::read(&output).unwrap();
    for is_3d in [true, false] {
        let mut invalid = layers;
        let rows = if is_3d { &mut invalid.layers_3d } else { &mut invalid.layers_2d };
        rows[2] &= !(1 << 5);
        save(&invalid);
        let error = build().unwrap_err();
        assert!(error.contains("layers 2 and 5"), "{error}");
        assert_eq!(fs::read(&output).unwrap(), saved);
        assert_eq!(fs::read(&manifest).unwrap(), previous);
    }
    save(&ProjectPhysicsLayers::default());
    fs::write(&output, b"local edit").unwrap();
    assert!(build().unwrap_err().contains("PhysicsLayersPackageFileChanged"));
    assert_eq!(fs::read(&output).unwrap(), b"local edit");
    assert_eq!(fs::read(&manifest).unwrap(), previous);
    fs::write(&output, saved).unwrap();
    build().unwrap();
    assert!(!output.exists());
    fs::write(&output, b"untracked").unwrap();
    assert!(build().unwrap_err().contains("PhysicsLayersPackageFileChanged"));
    assert_eq!(fs::read(output).unwrap(), b"untracked");
}

#[test]
fn desktop_script_order_tracks_moves_and_keeps_the_previous_package_on_invalid_input() {
    use me_project::script_order::{ProjectScriptOrder, SCRIPT_ORDER_PATH, ScriptOrderEntry};
    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let build = || build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let output = package.join(SCRIPT_ORDER_PATH);
    let script = "assets/Startup.ts";
    let renamed = "assets/First.ts";
    let source = project.join(script);
    let moved = project.join(renamed);
    write(&project, script, b"export default {};");
    let meta = AssetMeta::for_path(script, ImporterKind::Script);
    meta.write(&source).unwrap();
    let (_, manifest) = build().unwrap();
    assert!(!output.exists());
    let mut settings = ProjectScriptOrder::default();
    settings.entries.push(ScriptOrderEntry { guid: meta.guid, priority: -900, stage_priorities: Default::default() });
    write(&project, SCRIPT_ORDER_PATH, ron::to_string(&settings).unwrap().as_bytes());
    fs::rename(&source, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&moved)).unwrap();
    build().unwrap();
    assert!(!package.join(script).exists() && !AssetMeta::sidecar_path(&package.join(script)).exists());
    assert_eq!(ProjectScriptOrder::load(&package).unwrap(), settings);
    let order = me_asset::ScriptExecutionOrder::load(&package).unwrap();
    assert_eq!(order.priority(None, renamed, 0), -900);
    assert_eq!(order.priority(Some(meta.guid), script, 0), -900);
    let previous = fs::read(&manifest).unwrap();
    let saved = fs::read(&output).unwrap();
    fs::copy(&moved, &source).unwrap();
    meta.write(&source).unwrap();
    let error = build().unwrap_err();
    assert!(error.contains("duplicated") && error.contains(&meta.guid.to_string()), "{error}");
    assert_eq!(fs::read(&manifest).unwrap(), previous);
    assert_eq!(fs::read(&output).unwrap(), saved);
    fs::remove_file(&source).unwrap();
    fs::remove_file(AssetMeta::sidecar_path(&source)).unwrap();
    fs::remove_file(project.join(SCRIPT_ORDER_PATH)).unwrap();
    fs::write(&output, b"local edit").unwrap();
    assert!(build().unwrap_err().contains("ScriptOrderPackageFileChanged"));
    assert_eq!(fs::read(&output).unwrap(), b"local edit");
    fs::write(&output, saved).unwrap();
    build().unwrap();
    assert!(!output.exists());
}

#[test]
fn desktop_script_order_refuses_retained_legacy_guids_before_merging() {
    use me_project::script_order::{ProjectScriptOrder, SCRIPT_ORDER_PATH, ScriptOrderEntry};
    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let build = |out: &Path| build_project(&project, out, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let (_, manifest) = build(&package).unwrap();
    let previous = fs::read(&manifest).unwrap();
    // Old packages copied these files without recording them in native_asset_payload.
    let old = "assets/Startup.js";
    let new = "assets/Moved.js";
    let meta = AssetMeta::for_path(old, ImporterKind::Script);
    write(&package, old, b"export default {};");
    meta.write(&package.join(old)).unwrap();
    let sidecar = AssetMeta::sidecar_path(&package.join(old));
    let saved = fs::read(&sidecar).unwrap();
    write(&package, "local.txt", b"preserve");
    write(&project, new, b"export default { priority: true };");
    meta.write(&project.join(new)).unwrap();
    let order = ProjectScriptOrder { entries: vec![ScriptOrderEntry { guid: meta.guid, priority: -17, stage_priorities: Default::default() }], ..Default::default() };
    write(&project, SCRIPT_ORDER_PATH, ron::to_string(&order).unwrap().as_bytes());
    let assert_conflict = || {
        let error = build(&package).unwrap_err();
        assert!(error.contains("ScriptOrderPackageConflict") && error.contains("Startup.js.meta") && error.contains(&meta.guid.to_string()), "{error}");
        assert_eq!(fs::read(&manifest).unwrap(), previous);
        assert_eq!(fs::read(&sidecar).unwrap(), saved);
        assert_eq!(fs::read(package.join("local.txt")).unwrap(), b"preserve");
        assert!(!package.join(new).exists() && !package.join(SCRIPT_ORDER_PATH).exists());
    };
    assert_conflict();
    assert_eq!(fs::read(package.join(old)).unwrap(), b"export default {};");
    let fresh = work.path().join("fresh");
    build(&fresh).unwrap();
    assert_eq!(me_asset::ScriptExecutionOrder::load(&fresh).unwrap().priority(None, new, 0), -17);

    // A staged path-only script can also reactivate an unowned orphan sidecar.
    fs::remove_file(package.join(old)).unwrap();
    write(&project, old, b"export default {};");
    assert_conflict();
    assert!(!package.join(old).exists());
    fs::remove_file(project.join(old)).unwrap();
    build(&package).unwrap();
    assert_eq!(fs::read(sidecar).unwrap(), saved);
    assert_eq!(me_asset::ScriptExecutionOrder::load(&package).unwrap().priority(None, new, 0), -17);
}

#[test]
fn desktop_texture_cache_package_retires_only_previous_imports_and_rejects_modified_outputs() {
    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let build = |out: &Path| build_project(&project, out, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let relative = "assets/brick_orm.png";
    let source = project.join(relative);
    image::RgbaImage::from_pixel(64, 32, image::Rgba([97, 85, 0, 255])).save(&source).unwrap();
    let bytes = fs::read(&source).unwrap();
    let mut meta = AssetMeta::for_path(relative, ImporterKind::TextureColor);
    meta.write(&source).unwrap();
    let cache = CookCache::new(project.join("Library/Cache"), u64::MAX).unwrap();
    let payload = |settings: TextureImportSettings| cache.path_for(settings.native_cook_key(&bytes)).strip_prefix(&project).unwrap().to_owned();
    let old = payload(meta.texture);
    let unrelated = format!("Library/Cache/ab/{}.mcook", "ab".repeat(32));
    write(&project, &unrelated, b"opaque non-texture cache");
    let (_, manifest) = build(&package).unwrap();
    let first = fs::read(package.join(&old)).unwrap();
    assert!(load_cooked_texture(&package.join(&old)).unwrap().mips.len() > 1);
    let previous = fs::read(&manifest).unwrap();
    meta.texture = TextureImportSettings { srgb: false, generate_mips: false, max_size: 32, ..Default::default() };
    meta.write(&source).unwrap();
    let new = payload(meta.texture);
    assert_ne!(new, old);

    fs::write(package.join(&old), b"modified").unwrap();
    assert!(build(&package).unwrap_err().contains("TextureCachePackageFileChanged"));
    assert_eq!(fs::read(&manifest).unwrap(), previous);
    assert_eq!(fs::read(package.join(&old)).unwrap(), b"modified");
    assert!(!package.join(&new).exists());
    fs::write(package.join(&old), first).unwrap();
    for out in [&package, &work.path().join("fresh")] {
        build(out).unwrap();
        assert!(project.join(&old).exists());
        assert!(!out.join(&old).exists());
        let texture = load_cooked_texture(&out.join(&new)).unwrap();
        assert_eq!((texture.width, texture.height, texture.format, texture.mips.len()), (32, 16, CookedTextureFormat::Bc7RgbaUnorm, 1));
        assert_eq!(fs::read(out.join(&unrelated)).unwrap(), b"opaque non-texture cache");
    }
    meta.texture.desktop_format = me_asset::DesktopTextureFormat::Rgba8;
    meta.write(&source).unwrap();
    let rgba = payload(meta.texture);
    build(&package).unwrap();
    assert!(!package.join(&new).exists() && project.join(&new).exists());
    let unpacked = load_cooked_texture(&package.join(&rgba)).unwrap();
    assert_eq!((unpacked.format, unpacked.mips.len(), unpacked.data.len()), (CookedTextureFormat::Rgba8Unorm, 1, 32 * 16 * 4));
    meta.texture.desktop_format = me_asset::DesktopTextureFormat::Auto;
    meta.write(&source).unwrap();
    build(&package).unwrap();
    assert!(package.join(&new).exists() && !package.join(&rgba).exists());
    assert_eq!(fs::read(package.join(&unrelated)).unwrap(), b"opaque non-texture cache");
}

#[test]
fn desktop_texture_cache_loads_cooked_only_vfs_and_invalidates_on_package_update() {
    use me_asset::{AssetServer, AssetState, DesktopTextureFormat, LoadedAsset};
    use std::{sync::Arc, time::{Duration, Instant}};
    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let build = || build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).unwrap();
    let name = "assets/icons/packed.png";
    let source = project.join(name);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(7, 5, image::Rgba([67, 89, 122, 255])).save(&source).unwrap();
    let mut meta = AssetMeta::for_path(name, ImporterKind::TextureColor);
    meta.write(&source).unwrap();
    let (_, manifest) = build();
    assert!(!package.join(name).exists() && !AssetMeta::sidecar_path(&package.join(name)).exists());
    let mut vfs = me_platform::Vfs::new();
    vfs.mount(0, Arc::new(me_platform::OsDirectoryMount::new(&package)));
    let cache = CookCache::new(work.path().join("empty-runtime-cache"), 1 << 20).unwrap();
    let mut server = AssetServer::new(Arc::new(vfs), Arc::new(cache));
    let handle = server.load_texture_async(r"assets\icons\packed.png", false);
    let wait = |server: &mut AssetServer| {
        let until = Instant::now() + Duration::from_secs(10);
        while server.stats().pending_jobs != 0 {
            server.drain_completed();
            assert!(Instant::now() < until, "texture load timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
        server.get(handle).unwrap().payload.clone()
    };
    let Some(LoadedAsset::Texture(compressed)) = wait(&mut server) else { panic!("{:?}", server.get(handle).unwrap().error); };
    assert_eq!(compressed.format, CookedTextureFormat::Bc7RgbaSrgb);
    assert_eq!((compressed.width, compressed.height, compressed.mips[0].width, compressed.mips[0].height), (7, 5, 8, 8));
    meta.texture.desktop_format = DesktopTextureFormat::Rgba8;
    meta.texture.srgb = false;
    meta.texture.generate_mips = false;
    meta.write(&source).unwrap();
    build();
    server.reload_texture(name);
    let Some(LoadedAsset::Texture(texture)) = wait(&mut server) else { panic!("{:?}", server.get(handle).unwrap().error); };
    assert_eq!((texture.width, texture.height, texture.format, texture.mips.len()), (7, 5, CookedTextureFormat::Rgba8Unorm, 1));
    assert_eq!(texture.data, [67, 89, 122, 255].repeat(35));
    let key = meta.texture.native_cook_key(&fs::read(&source).unwrap()).hex();
    let payload = package.join(format!("Library/Cache/{}/{key}.mcook", &key[..2]));
    fs::write(payload, b"changed").unwrap();
    server.reload_texture(name);
    assert!(wait(&mut server).is_none());
    let failed = server.get(handle).unwrap();
    assert_eq!(failed.state, AssetState::Failed);
    assert!(failed.error.as_ref().unwrap().contains("package hash mismatch"));
    let data = fs::read_to_string(&manifest).unwrap().replace(&key, "../invalid");
    fs::write(&manifest, data).unwrap();
    server.reload_texture(name);
    assert!(wait(&mut server).is_none());
    assert!(server.get(handle).unwrap().error.as_ref().unwrap().contains("invalid texture cache entry"));
}

#[test]
fn desktop_raw_image_package_keeps_shared_keys_and_retires_only_owned_payloads() {
    use me_asset::color_texture::{PACKAGED_DIRECTORY, PACKAGE_INDEX, PackagedColorTexture};
    let (work, project, mut scene) = fixture();
    let out = work.path().join("package");
    let build = || build_project(&project, &out, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let cache = CookCache::new(project.join("Library/Cache"), u64::MAX).unwrap();
    let color = |name: &str, value| {
        let source = project.join(name);
        image::RgbaImage::from_pixel(12, 8, image::Rgba([value, 90, 0, 255])).save(&source).unwrap();
        let meta = AssetMeta::for_path(name, ImporterKind::TextureColor);
        meta.write(&source).unwrap();
        let path = cache.path_for(meta.texture.native_cook_key(&fs::read(&source).unwrap()));
        (meta.guid, out.join(path.strip_prefix(&project).unwrap()))
    };
    let raw = "assets/raw.png";
    let alias = "assets/alias.png";
    let (guid, shared) = color(raw, 42);
    assert_eq!(color(alias, 42).1, shared);
    let (_, generic) = color("assets/generic.png", 33);
    let mut image = scene.entities[1].clone();
    image.stable_id = 3;
    image.static_mesh_3d = None;
    image.rect_transform = Some(Default::default());
    image.ui_raw_image = Some(me_scene::UiRawImage {
        texture: me_scene::RawImageTexture { guid: Some(guid), path: "assets/moved.png".into() }, ..Default::default()
    });
    scene.entities.push(image);
    save_scene(&project, &scene);
    let (_, manifest) = build().unwrap();
    let index = out.join(PACKAGE_INDEX);
    let rows: Vec<PackagedColorTexture> = ron::from_str(&fs::read_to_string(&index).unwrap()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].guid, rows[0].relative.as_str()), (guid, raw));
    assert_eq!(rows[0].raw_image_filter, me_asset::SpriteFilterMode::Nearest);
    let file = out.join(&rows[0].payload);
    let cooked = load_cooked_texture(&file).unwrap();
    assert_eq!((cooked.format, cooked.mips.len()), (CookedTextureFormat::Rgba8Srgb, 1));
    assert!(shared.is_file() && generic.is_file());
    assert!(!out.join(raw).exists() && !out.join(alias).exists());
    #[derive(Deserialize)]
    struct PublishedTextures { texture_cache_sources: std::collections::BTreeMap<String, String> }
    let active = ron::from_str::<PublishedTextures>(&fs::read_to_string(&manifest).unwrap()).unwrap().texture_cache_sources;
    assert!(active.contains_key(alias) && !active.contains_key(raw));
    let original_pixels = fs::read(&file).unwrap();
    let mut updated = AssetMeta::for_path(raw, ImporterKind::TextureColor);
    updated.texture.raw_image_filter = me_asset::SpriteFilterMode::Linear;
    updated.texture.desktop_format = me_asset::DesktopTextureFormat::Rgba8;
    updated.write(&project.join(raw)).unwrap();
    build().unwrap();
    let refreshed: Vec<PackagedColorTexture> = ron::from_str(&fs::read_to_string(&index).unwrap()).unwrap();
    assert_eq!(refreshed.len(), 1);
    assert_eq!(refreshed[0].raw_image_filter, me_asset::SpriteFilterMode::Linear);
    assert_eq!(refreshed[0].payload, rows[0].payload);
    assert_eq!(fs::read(&file).unwrap(), original_pixels);
    assert!(shared.is_file());
    fs::remove_file(project.join(alias)).unwrap();
    fs::remove_file(AssetMeta::sidecar_path(&project.join(alias))).unwrap();
    build().unwrap();
    assert!(!shared.exists() && generic.is_file());

    scene.entities.pop();
    save_scene(&project, &scene);
    let previous = fs::read(&manifest).unwrap();
    for path in [&index, &file] {
        let saved = fs::read(path).unwrap();
        fs::write(path, b"local edit").unwrap();
        assert!(build().unwrap_err().contains("RawImagePackageFileChanged"));
        assert_eq!(fs::read(path).unwrap(), b"local edit");
        assert_eq!(fs::read(&manifest).unwrap(), previous);
        fs::write(path, saved).unwrap();
    }
    let keep = out.join(PACKAGED_DIRECTORY).join("local.mcook");
    fs::write(&keep, b"keep").unwrap();
    build().unwrap();
    let key = updated.texture.native_cook_key(&fs::read(project.join(raw)).unwrap());
    let published = out.join(cache.path_for(key).strip_prefix(&project).unwrap());
    assert!(!shared.exists() && generic.is_file());
    assert_eq!(load_cooked_texture(&published).unwrap().format, CookedTextureFormat::Rgba8Srgb);
    let active = ron::from_str::<PublishedTextures>(&fs::read_to_string(&manifest).unwrap()).unwrap().texture_cache_sources;
    assert_eq!(active[raw], key.hex());
    assert!(!active.contains_key(alias));
    assert!(!index.exists() && !file.exists());
    assert_eq!(fs::read(keep).unwrap(), b"keep");
}

#[test]
fn desktop_raw_image_package_rejects_unowned_or_invalid_manifest_paths() {
    use crate::raw_image_pkg::check_output;
    use me_asset::color_texture::PACKAGE_INDEX;
    let work = test_directory();
    let root = work.path();
    write(root, PACKAGE_INDEX, b"local index");
    let mut obsolete = BTreeMap::new();
    let next = BTreeMap::from([(PACKAGE_INDEX.to_owned(), "other".to_owned())]);
    assert!(check_output(root, &BTreeMap::new(), &next, &mut obsolete).unwrap_err().contains("RawImagePackageFileChanged"));
    for name in ["Library/RawImage/../index.ron", "Library/RawImage/not-a-guid.mcook", "Library/RawImage/00000000-0000-0000-0000-000000000000.mcook"] {
        let bad = BTreeMap::from([(name.to_owned(), String::new())]);
        assert!(check_output(root, &bad, &BTreeMap::new(), &mut obsolete).unwrap_err().contains("Invalid RawImage"));
    }
    assert!(obsolete.is_empty());
}

#[test]
fn desktop_quality_settings_package_validates_updates_retires_and_protects_user_files() {
    use me_project::quality_settings::{ProjectQualitySettings, QUALITY_SETTINGS_PATH};
    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let build = || build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);
    let output = package.join(QUALITY_SETTINGS_PATH);
    let (_, manifest) = build().unwrap();
    assert!(!output.exists());

    let mut settings = ProjectQualitySettings::default();
    settings.active_level = 1;
    settings.presets[1].render_scale = 0.9;
    settings.save(&project).unwrap();
    build().unwrap();
    assert_eq!(ProjectQualitySettings::load(&package).unwrap(), settings);

    let previous = fs::read(&manifest).unwrap();
    let saved = fs::read(&output).unwrap();
    write(&project, QUALITY_SETTINGS_PATH, b"(schema_version:99)");
    let error = build().unwrap_err();
    assert!(error.contains("InvalidQualitySettings"), "{error}");
    assert_eq!(fs::read(&output).unwrap(), saved);
    assert_eq!(fs::read(&manifest).unwrap(), previous);

    fs::remove_file(project.join(QUALITY_SETTINGS_PATH)).unwrap();
    fs::write(&output, b"local edit").unwrap();
    assert!(build().unwrap_err().contains("QualitySettingsPackageFileChanged"));
    assert_eq!(fs::read(&output).unwrap(), b"local edit");
    assert_eq!(fs::read(&manifest).unwrap(), previous);

    fs::write(&output, saved).unwrap();
    build().unwrap();
    assert!(!output.exists());
    fs::write(&output, b"untracked").unwrap();
    assert!(build().unwrap_err().contains("QualitySettingsPackageFileChanged"));
    assert_eq!(fs::read(&output).unwrap(), b"untracked");
}

#[test]
fn desktop_wave8_settings_validate_and_bundle_cleanly() {
    use me_project::player_settings::SplashSettings;
    use me_project::quality_settings::{ProjectQualitySettings, ProjectTransparencyMode, QUALITY_SETTINGS_PATH, QualityPlatform};
    use me_project::script_order::{ProjectScriptOrder, SCRIPT_ORDER_PATH, ScriptLifecycleStage, ScriptOrderEntry};
    use std::collections::BTreeMap;

    let (work, project, _) = fixture();
    let package = work.path().join("package");
    let build = || build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).map_err(String::from);

    let logo_path = project.join("assets/splash.png");
    let logo_meta = AssetMeta::for_path("assets/splash.png", ImporterKind::TextureColor);
    image::RgbaImage::from_pixel(64, 32, image::Rgba([20, 40, 80, 255])).save(&logo_path).unwrap();
    logo_meta.write(&logo_path).unwrap();

    let script_rel = "assets/Init.ts";
    let script_meta = AssetMeta::for_path(script_rel, ImporterKind::Script);
    write(&project, script_rel, b"export default {};");
    script_meta.write(&project.join(script_rel)).unwrap();

    let mut quality = ProjectQualitySettings::default();
    quality.set_platform_override(QualityPlatform::Desktop, Some(1)).unwrap();
    quality.set_platform_override(QualityPlatform::Web, Some(0)).unwrap();
    quality.presets[1].transparency_mode = ProjectTransparencyMode::WeightedBlendedOit;
    quality.save(&project).unwrap();

    let player = ProjectPlayerSettings {
        splash: SplashSettings {
            enabled: true,
            logo_guid: Some(logo_meta.guid),
            background_color: [0.1, 0.2, 0.3, 1.0],
            duration_seconds: 2.0,
            fade_out_seconds: 0.5,
        },
        ..Default::default()
    };
    write(&project, PLAYER_SETTINGS_PATH, ron::to_string(&player).unwrap().as_bytes());

    let mut stage_priorities = BTreeMap::new();
    stage_priorities.insert(ScriptLifecycleStage::Awake, -100);
    stage_priorities.insert(ScriptLifecycleStage::FixedUpdate, -20);
    let script_order = ProjectScriptOrder {
        entries: vec![ScriptOrderEntry { guid: script_meta.guid, priority: 0, stage_priorities }],
        ..Default::default()
    };
    write(&project, SCRIPT_ORDER_PATH, ron::to_string(&script_order).unwrap().as_bytes());

    let (_, manifest) = build().unwrap();
    assert_eq!(ProjectQualitySettings::load(&package).unwrap(), quality);
    assert_eq!(ProjectPlayerSettings::load(&package).unwrap(), player);
    assert_eq!(ProjectScriptOrder::load(&package).unwrap(), script_order);
    assert!(package.join(QUALITY_SETTINGS_PATH).is_file());

    let previous = fs::read(&manifest).unwrap();
    let missing_guid = me_base::AssetGuid::from_hash(b"missing-splash-logo");
    let invalid_player = ProjectPlayerSettings {
        splash: SplashSettings { logo_guid: Some(missing_guid), ..player.splash.clone() },
        ..player.clone()
    };
    write(&project, PLAYER_SETTINGS_PATH, ron::to_string(&invalid_player).unwrap().as_bytes());
    let err = build().unwrap_err();
    assert!(err.contains("InvalidSplashLogo"), "{err}");
    assert_eq!(fs::read(&manifest).unwrap(), previous);

    let disabled_splash = ProjectPlayerSettings {
        splash: SplashSettings { enabled: false, logo_guid: Some(missing_guid), ..player.splash },
        ..player
    };
    write(&project, PLAYER_SETTINGS_PATH, ron::to_string(&disabled_splash).unwrap().as_bytes());
    build().unwrap();
    assert_eq!(ProjectPlayerSettings::load(&package).unwrap(), disabled_splash);
}
