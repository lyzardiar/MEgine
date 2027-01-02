use super::*;
use super::decode::decode;

use crate::project_panel::tests::stage;
use image::{Rgb, RgbImage, Rgba};
use std::fs;

#[cfg(any(unix, windows))]
mod preview_stamp;
mod model_buffers;

fn image_key(path: &Path) -> Source {
    Source { path: path.to_owned(), crop: None }
}

#[test]
fn project_alpha_preview_filters_hidden_colors_and_crops_before_downsampling() {
    let dir = stage();
    let path = dir.path().join("translucent.png");
    let stripe = [[245, 15, 5, 255], [0, 255, 255, 0], [40, 150, 80, 128], [70, 0, 50, 64]];
    let pixels = RgbaImage::from_fn(4, 2, |x, _| Rgba(stripe[x as usize]));
    pixels.save(&path).unwrap();
    let preview = decode(&path, 2).unwrap();
    assert_eq!(preview.dimensions(), (2, 1));
    assert_eq!(preview[(0, 0)].0, [245, 15, 5, 128]);
    assert_eq!(preview[(1, 0)].0, [50, 100, 70, 96]);
    let crop = |rect| me_asset::thumbnail::rgba8(&pixels, rect, 1);
    assert_eq!(crop([1, 0, 2, 2]).unwrap()[(0, 0)].0, [40, 150, 80, 64]);
    assert_eq!(crop([1, 0, 1, 2]).unwrap()[(0, 0)].0, [0; 4]);
    assert!(crop([u32::MAX, 0, 2, 2]).is_none());
    assert!(crop([0, 1, 1, 2]).is_none());
    assert!(crop([0, 0, 0, 2]).is_none());
    let opaque = RgbaImage::from_pixel(23, 107, Rgba([230, 42, 5, 255]));
    let small = me_asset::thumbnail::rgba8(&opaque, [3, 2, 17, 105], 48).unwrap();
    assert_eq!(small.dimensions(), (8, 48));
    assert!(small.pixels().all(|p| p.0 == [230, 42, 5, 255]));
}

#[test]
fn thumbnail_decode_refresh_and_formats() {
    let dir = stage();
    for ext in ["png", "jpg", "jpeg", "webp", "tga"] {
        let path = dir.path().join(format!("test.{ext}"));
        RgbImage::from_pixel(320, 80, Rgb([220, 0, 1])).save(&path).unwrap();
        let preview = decode(&path, 160).unwrap();
        assert_eq!(preview.dimensions(), (160, 40));
        assert!(preview.get_pixel(30, 20)[0] > 200);
    }
    let path = dir.path().join("refresh.png");
    fs::write(&path, b"broken").unwrap();
    let mut cache = Cache::default();
    cache.begin(1, 160);
    cache.request_many(std::iter::once(&image_key(&path)), true);
    let broken = cache.visible(&image_key(&path)).unwrap();
    assert!(broken.pixels.is_none());
    let version = broken.version;
    cache.request_many(std::iter::once(&image_key(&path)), true);
    assert_eq!(cache.visible(&image_key(&path)).unwrap().version, version, "cache failures too");
    RgbaImage::from_pixel(30, 16, Rgba([1, 20, 150, 128])).save(&path).unwrap();
    cache.entries.get_mut(&image_key(&path)).unwrap().checked -= RECHECK;
    cache.begin(1, 160);
    cache.request_many(std::iter::once(&image_key(&path)), true);
    let fixed = cache.visible(&image_key(&path)).unwrap();
    assert_eq!(fixed.pixels.as_ref().unwrap().get_pixel(2, 2).0, [1, 20, 150, 128]);
    let version = fixed.version;
    cache.entries.get_mut(&image_key(&path)).unwrap().checked -= RECHECK;
    cache.request_many(std::iter::once(&image_key(&path)), true);
    assert_eq!(cache.visible(&image_key(&path)).unwrap().version, version, "unchanged timestamp");
    fs::write(&path, b"bad again").unwrap();
    cache.begin(2, 160);
    cache.request_many(std::iter::once(&image_key(&path)), true);
    assert!(cache.visible(&image_key(&path)).unwrap().pixels.is_none(), "explicit refresh");
}

#[test]
fn thumbnail_reindex_reuses_only_validated_pixels_and_rejects_missing_paths() {
    let dir = stage();
    let path = dir.path().join("sheet.png");
    let sheet = image_key(&path);
    let slice = Source { path: path.clone(), crop: Some([0, 0, 4, 4]) };
    let keys = [&sheet, &slice];
    RgbaImage::from_pixel(8, 8, Rgba([30, 90, 10, 255])).save(&path).unwrap();
    let mut cache = Cache::default();
    cache.begin(1, 64);
    cache.request_many(keys.into_iter(), true);
    let versions = keys.map(|key| cache.visible(key).unwrap().version);
    let bytes = cache.pixel_bytes();
    cache.set_preview_paths(&Arc::default(), None);
    assert!(keys.iter().all(|key| cache.visible(key).is_none()));
    cache.begin(2, 64);
    cache.request_many(keys.into_iter(), false);
    assert!(keys.iter().all(|key| cache.visible(key).is_none()));
    assert_eq!(cache.pending.len(), 1);
    let reply = cache.worker.as_ref().unwrap().replies.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(reply.job.parts.iter().all(|part| part.pixels.is_none()));
    cache.arrived(reply);
    assert_eq!(keys.map(|key| cache.visible(key).unwrap().version), versions);
    assert_eq!(cache.pixel_bytes(), bytes);

    fs::rename(&path, path.with_file_name("moved.png")).unwrap();
    cache.begin(3, 64);
    cache.request_many(keys.into_iter(), true);
    assert!(keys.iter().all(|key| cache.visible(key).unwrap().pixels.is_none()));
    assert_eq!(cache.pixel_bytes(), 0);
}

#[test]
fn thumbnail_reindex_accepts_only_current_verified_visible_sources_once() {
    let dir = stage();
    let [first, second] = ["first.png", "second.png"].map(|name| image_key(&dir.path().join(name)));
    let slice = Source { path: first.path.clone(), crop: Some([0, 0, 4, 4]) };
    let keys = [&first, &slice, &second];
    for key in [&first, &second] {
        RgbaImage::from_pixel(8, 8, Rgba([200, 0, 20, 255])).save(&key.path).unwrap();
    }
    let mut cache = Cache::default();
    cache.begin(1, 64);
    cache.request_many(keys.into_iter(), true);
    let before = cache.decoded_versions();
    let read = |revision| PageChecks::read(revision, vec![first.path.clone(), second.path.clone()], || false).unwrap();
    for (revision, page) in [(2, read(1)), (3, {
        let mut expired = read(3);
        expired.checked -= RECHECK;
        expired
    })] {
        cache.set_preview_paths(&Arc::default(), Some(&Arc::new(page)));
        cache.begin(revision, 64);
        assert!(keys.iter().all(|key| !cache.cached(key)));
    }
    RgbaImage::from_pixel(8, 8, Rgba([20, 220, 30, 255])).save(&second.path).unwrap();
    let paths = Arc::default();
    let checks = Arc::new(read(4));
    cache.set_preview_paths(&paths, Some(&checks));
    cache.begin(4, 64);
    assert!(cache.cached(&first) && cache.cached(&slice));
    assert!(!cache.cached(&second));
    cache.request_many(keys.into_iter(), false);
    assert_eq!(cache.pending.len(), 1);
    assert!(cache.pending.contains_key(&second.path));
    let reply = cache.worker.as_ref().unwrap().replies.recv_timeout(Duration::from_secs(5)).unwrap();
    cache.arrived(reply);
    assert_eq!(cache.decoded_versions(), before + 1);
    cache.set_preview_paths(&paths, Some(&checks));
    assert!(cache.page_checks.is_none());
    cache.begin(5, 64);
    assert!(keys.iter().all(|key| !cache.cached(key)));
    assert!(matches!(PageChecks::read(6, vec![first.path], || true), Err(e) if e.kind() == std::io::ErrorKind::Interrupted));
}

#[test]
fn repeated_sheet_requests_share_one_job() {
    let dir = stage();
    let path = dir.path().join("sheet.png");
    RgbaImage::from_pixel(128, 64, Rgba([3, 67, 91, 255])).save(&path).unwrap();
    let mut cache = Cache::default();
    cache.begin(1, 160);
    let crops: Vec<_> = (0..32).map(|x| Source { path: path.clone(), crop: Some([x * 4, 0, 4, 16]) }).collect();
    cache.request_many(crops.iter(), false);
    assert_eq!(cache.stats.enqueued, 1);
    assert_eq!(cache.pending.len(), 1);
}

#[test]
fn stale_decodes_cannot_fill_a_reused_project_path() {
    let dir = stage();
    let path = dir.path().join("shared.png");
    let key = image_key(&path);
    let mut cache = Cache::default();
    let old = [72, 1, 1, 255];
    let new = [3, 96, 4, 255];
    RgbaImage::from_pixel(90, 90, Rgba(old)).save(&path).unwrap();
    cache.begin(1, 160);
    cache.request_many(std::iter::once(&key), false);
    let completion = cache.worker.as_ref().unwrap().replies.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(completion.job.parts[0].pixels.as_ref().unwrap()[(0,0)].0, old);
    // A refresh may reuse this path while the cancelled work is still in
    // the worker. Admit a new job only after the old reply is drained.
    cache.hide();
    RgbaImage::from_pixel(90, 90, Rgba(new)).save(&path).unwrap();
    cache.begin(2, 160);
    cache.request_many(std::iter::once(&key), false);
    assert_eq!(completion.job.ticket.strong_count(), 0);
    assert!(cache.pending[&path].1.is_none());
    assert_eq!(cache.stats.enqueued, 1, "a second decode of the path must wait");
    cache.arrived(completion);
    assert!(cache.entries.is_empty() && !cache.pending.contains_key(&path));
    cache.request_many(std::iter::once(&key), false);
    assert_eq!(cache.stats.enqueued, 2);
    let reply = cache.worker.as_ref().unwrap().replies.recv_timeout(Duration::from_secs(5)).unwrap();
    cache.arrived(reply);
    cache.request_many(std::iter::once(&key), false);
    assert_eq!(cache.visible(&key).unwrap().pixels.as_ref().unwrap()[(0,0)].0, new);
}

#[test]
#[ignore = "explicit background image throughput probe"]
fn project_large_image_decode_probe() {
    let stage = stage();
    let keys: Vec<_> = (0..24).map(|i| image_key(&stage.path().join(format!("large{i}.png")))).collect();
    let texture = RgbaImage::from_fn(960, 540, |x, y| Rgba([x as u8, y as u8, ((x+y)/8) as u8, 255]));
    texture.save(&keys[0].path).unwrap();
    for key in &keys[1..] { fs::copy(&keys[0].path, &key.path).unwrap(); }
    for workers in [1, 2, 2, 1] {
        let mut cache = Cache { worker: Worker::with_count(workers), ..Default::default() };
        let start = Instant::now();
        let mut first = None;
        loop {
            cache.begin(1, 160);
            cache.request_many(keys.iter(), false);
            cache.trim();
            if !cache.entries.is_empty() && first.is_none() { first = Some(start.elapsed()); }
            if cache.entries.len() == keys.len() { break; }
            assert!(start.elapsed() < Duration::from_secs(90), "decoder stalled");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(keys.iter().all(|key| cache.visible(key).unwrap().pixels.as_ref().unwrap().dimensions() == (160,90)));
        assert!(cache.bytes <= MAX_BYTES);
        eprintln!("Project decode 24x960x540 workers={workers} first={:?} full={:?}", first.unwrap(), start.elapsed());
    }
}

#[test]
fn thumbnail_cache_roundtrip_and_budget() {
    let stage = stage();
    let images: Vec<_> = (0..24).map(|i| stage.path().join(format!("{i}.png"))).collect();
    RgbaImage::from_pixel(256, 160, Rgba([8, 111, 225, 178])).save(&images[0]).unwrap();
    for path in &images[1..] { fs::copy(&images[0], path).unwrap(); }
    let keys: Vec<_> = images.iter().map(|path| image_key(path)).collect();
    let mut cache = Cache::default();
    let start = Instant::now();
    cache.begin(1, 160);
    cache.request_many(keys.iter(), false);
    let enqueue = start.elapsed();
    assert_eq!(cache.pending.len(), 12, "full-size tiles keep the ordinary decode budget");
    assert!(cache.entries.is_empty(), "the UI thread must not decode");
    while cache.entries.len() != images.len() {
        assert!(start.elapsed() < Duration::from_secs(15), "worker stalled");
        std::thread::sleep(Duration::from_millis(1));
        cache.begin(1, 160);
        cache.request_many(keys.iter(), false);
    }
    assert!(keys.iter().all(|p| cache.visible(p).unwrap().pixels.is_some()));
    let cold = start.elapsed();
    let cold_bytes = cache.bytes;
    let enqueued = cache.stats.enqueued;
    let hits = cache.stats.hits;
    cache.begin(1, 160); // Scroll all thumbnails out of view.
    assert!(keys.iter().all(|p| cache.visible(p).is_none()));
    let warm_start = Instant::now();
    cache.begin(1, 160);
    cache.request_many(keys.iter(), false);
    let warm = warm_start.elapsed();
    let warm_hits = cache.stats.hits - hits;
    assert_eq!(warm_hits, images.len());
    assert_eq!(cache.stats.enqueued, enqueued);
    // Exercise the item bound without decoding a thousand additional files.
    for i in 0..MAX_ENTRIES {
        cache.entries.insert(image_key(Path::new(&format!("bad_{i}"))), Entry {
            pixels: None, stamp: None, dependencies: None, held: false, revalidating: false, version: 0, checked: Instant::now(), last_seen: 0,
        });
    }
    cache.trim();
    assert!(cache.stats.evicted > 0 && cache.entries.len() <= MAX_ENTRIES);
    assert!(cache.bytes <= MAX_BYTES && keys.iter().all(|p| cache.visible(p).is_some()));
    eprintln!("Project previews files={} enqueued={enqueued} enqueue={enqueue:?} cold={cold:?} warm_hits={warm_hits} warm={warm:?} evicted={} pixel_bytes={cold_bytes} cache_budget_bytes={MAX_BYTES}",
        images.len(), cache.stats.evicted);
}

#[test]
fn sample_source_before_scaling_tiny_adjacent_sprites() {
    let dir = stage();
    let path = dir.path().join("small_frames.png");
    let mut sheet = RgbaImage::from_pixel(2048, 128, Rgba([0, 0, 255, 255]));
    for x in 101..117 {
        for y in 31..47 {
            sheet.put_pixel(x, y, Rgba([255, 0, 0, 255]));
        }
    }
    sheet.save(&path).unwrap();
    let keys = [None, Some([101, 31, 16, 16]), Some([117, 31, 1, 1]), Some([1, 31, u32::MAX, 1]),
                Some([0, 127, 8, 2]), Some([0, 0, 0, 1]), Some([0, 0, 64, 128])]
        .map(|crop| Source { path: path.clone(), crop });
    let mut cache = Cache::default();
    cache.begin(1, 160);
    cache.request_many(keys.iter(), true);
    let pixels = |i: usize| cache.visible(&keys[i]).unwrap().pixels.as_ref();
    assert_eq!(pixels(0).unwrap().dimensions(), (160, 10));
    assert_eq!(pixels(1).unwrap().dimensions(), (16, 16));
    assert!(pixels(1).unwrap().pixels().all(|p| p.0 == [255, 0, 0, 255]));
    assert_eq!(pixels(2).unwrap().get_pixel(0, 0).0, [0, 0, 255, 255]);
    for idx in 3..6 { assert!(pixels(idx).is_none()); }
    assert_eq!(pixels(6).unwrap().dimensions(), (24, 48));
    let versions = keys.each_ref().map(|key| cache.visible(key).unwrap().version);
    cache.begin(1, 160);
    cache.request_many(keys.iter().rev(), true);
    assert_eq!(versions, keys.each_ref().map(|key| cache.visible(key).unwrap().version));
    assert_eq!(cache.entries.len(), keys.len());
}


#[test]
fn mapped_material_cache_follows_guid_and_rechecks_paired_source_between_frames() {
    use me_asset::{AssetMeta, ImporterKind};
    let project = stage();
    let root = project.path();
    let actual = root.join("assets/renamed.png");
    let meta = AssetMeta::for_path("assets/old.png", ImporterKind::TextureColor);
    let guid = ron::to_string(&meta.guid).unwrap();
    let mat = root.join("assets/Material.mat.ron");
    let write = |color| RgbaImage::from_pixel(8, 8, Rgba(color)).save(&actual).unwrap();
    write([255, 0, 0, 255]);
    meta.write(&actual).unwrap();
    fs::write(&mat, format!(r#"(schema_version:1,base_color:(1.0,1.0,1.0,1.0),metallic:0.0,
        roughness:0.3,shading_model:2,details:Some((albedo:Some((guid:Some({guid}),
        path:"assets/old.png")),transparent:false,alpha_cutoff:0.0)))"#)).unwrap();
    let state = crate::state::EditorState::for_project(root.to_owned(), root.join("assets"));
    let key = image_key(&mat);
    let mut cache = Cache::default();
    cache.set_project_root(root);
    let mut next = || {
        cache.set_preview_paths(&state.asset_refresh.preview_paths, None);
        if let Some(entry) = cache.entries.get_mut(&key) { entry.checked -= RECHECK; }
        cache.begin(7, 64);
        cache.request_many([&key, &key].into_iter(), true);
        let entry = cache.visible(&key).unwrap();
        (entry.version, entry.pixels.as_ref().map(|image| image[(32, 32)].0))
    };
    let (first, red) = next();
    // URP Neutral compresses a unit primary to 0.88 and mixes in 0.01556
    // linear white. The thumbnail stores the gamma-encoded display result.
    assert_eq!(red, Some([241, 38, 38, 255]));
    assert_eq!(next(), (first, red));
    write([0, 255, 0, 255]);
    let (second, green) = next();
    assert!(second > first);
    assert_eq!(green, Some([38, 241, 38, 255]));
    let sidecar = AssetMeta::sidecar_path(&actual);
    fs::remove_file(&sidecar).unwrap();
    assert!(next().1.is_none());
    meta.write(&actual).unwrap();
    assert_eq!(next().1, green);
    AssetMeta::for_path("assets/replacement.png", ImporterKind::TextureColor).write(&actual).unwrap();
    assert!(next().1.is_none());
}

#[test]
fn document_cache_rechecks_missing_and_replaced_dependencies_without_scene_changes() {
    let dir = stage();
    let scene = dir.path().join("assets/Mounted.prefab.ron");
    let source = dir.path().join("assets/Sprite.png");
    fs::write(&scene, r#"
        (schema_version:114,name:"Mounted",entities:[(
            stable_id:1,parent_id:None,translation:(0.0,0.0,0.0),
            rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0),
            sprite:Some((sprite_path:"assets/Sprite.png",)),
        )])
    "#).unwrap();

    let mut cache = Cache::default();
    cache.set_project_root(dir.path());
    let key = image_key(&scene);
    cache.begin(1, 64);
    cache.request_many(std::iter::once(&key), true);
    let old = cache.visible(&key).unwrap().version;
    assert!(cache.visible(&key).unwrap().pixels.is_none());

    let check_again = |cache: &mut Cache| {
        cache.entries.get_mut(&key).unwrap().checked -= RECHECK;
        cache.begin(1, 64);
        cache.request_many(std::iter::once(&key), true);
        cache.visible(&key).unwrap().version
    };
    let color = Rgba([4, 187, 51, 255]);
    RgbaImage::from_pixel(10, 20, color).save(&source).unwrap();
    let present = check_again(&mut cache);
    assert!(present > old);
    assert!(cache.visible(&key).unwrap().pixels.as_ref().unwrap().pixels().any(|pixel| *pixel == color));
    assert_eq!(check_again(&mut cache), present, "unchanged dependencies do not redraw");

    fs::remove_file(source).unwrap();
    assert!(check_again(&mut cache) > present);
    assert!(cache.visible(&key).unwrap().pixels.is_none());
}

#[test]
fn font_thumbnail_worker_rechecks_face_selection_and_source() {
    let dir = stage();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/canvas-font-assets/assets/Fonts/MeTestCollection.ttc");
    let path = dir.path().join("Faces.ttc");
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    fs::copy(&source, &path).unwrap();
    let key = image_key(&path);
    let mut cache = Cache::default();
    cache.begin(1, 80);
    cache.request_many(std::iter::once(&key), false);
    assert!(cache.entries.is_empty());
    let reply = cache.worker.as_ref().unwrap().replies.recv_timeout(Duration::from_secs(5)).unwrap();
    cache.arrived(reply);
    let first = cache.entries[&key].pixels.clone().unwrap();
    let check = |cache: &mut Cache| {
        cache.entries.get_mut(&key).unwrap().checked -= RECHECK;
        cache.begin(1, 80);
        cache.request_many(std::iter::once(&key), true);
        let entry = cache.visible(&key).unwrap();
        (entry.version, entry.pixels.clone())
    };
    let (version, same) = check(&mut cache);
    assert_eq!(same.as_ref(), Some(&first));
    let settings = fs::read_to_string(me_asset::AssetMeta::sidecar_path(&source)).unwrap();
    fs::write(&sidecar, &settings).unwrap();
    let (selected, second) = check(&mut cache);
    assert!(selected > version);
    assert_ne!(second.unwrap(), first, "face one has different proportions");
    assert_eq!(check(&mut cache).0, selected);
    let old_sidecar = fs::metadata(&sidecar).unwrap();
    let first_settings = settings.replace("face_index: 1", "face_index: 0");
    assert_ne!(settings, first_settings);
    assert_eq!(settings.len(), first_settings.len());
    fs::write(&sidecar, first_settings).unwrap();
    std::fs::OpenOptions::new().write(true).open(&sidecar).unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(old_sidecar.modified().unwrap())).unwrap();
    let (new_version, first_again) = check(&mut cache);
    assert!(new_version > selected);
    assert_eq!(first_again.as_ref(), Some(&first));
    fs::write(&sidecar, settings.replace("face_index: 1", "face_index: 123")).unwrap();
    let failure = check(&mut cache);
    assert!(failure.1.is_none());
    assert_eq!(check(&mut cache), failure);
    fs::remove_file(&sidecar).unwrap();
    assert_eq!(check(&mut cache).1, Some(first));
    fs::write(&path, b"broken").unwrap();
    assert!(check(&mut cache).1.is_none());
}

#[test]
fn document_binary_preview_worker_cold_hot_and_texture_reload() {
    let dir = stage();
    let root = dir.path();
    let path = root.join("assets/Cached.mscene.bin");
    let texture = root.join("assets/Exact.png");
    let source: me_scene::SceneAsset = ron::from_str(&format!(r#"
        (schema_version:{},name:"Static",entities:[(
            stable_id:1,name:"Sprite",tag:"Untagged",parent_id:None,
            translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0),
            sprite:Some((sprite_path:"assets/Exact.png",)),
        )])
    "#, me_scene::SCENE_SCHEMA_VERSION)).unwrap();
    fs::write(&path, me_scene::format::encode_scene_bin(&source).unwrap()).unwrap();
    let color = Rgba([12, 201, 32, 255]);
    RgbaImage::from_pixel(12, 20, color).save(&texture).unwrap();
    let key = image_key(&path);
    let mut cache = Cache::default();
    cache.set_project_root(root);
    cache.begin(1, 64);
    cache.request_many([&key].into_iter(), false);
    assert!(cache.entries.is_empty(), "interactive request queues without decoding on the UI thread");
    let reply = cache.worker.as_ref().unwrap().replies.recv_timeout(Duration::from_secs(5)).unwrap();
    cache.arrived(reply);
    cache.request_many([&key].into_iter(), false);
    let ready = cache.visible(&key).unwrap();
    assert!(ready.pixels.as_ref().unwrap().pixels().any(|pixel| *pixel == color));
    let version = ready.version;

    cache.begin(1, 64);
    cache.request_many([&key].into_iter(), false);
    assert_eq!(cache.visible(&key).unwrap().version, version);
    assert_eq!(cache.stats.enqueued, 1);
    // Dependency-only changes must requeue even though the binary archive was untouched.
    fs::remove_file(texture).unwrap();
    cache.entries.get_mut(&key).unwrap().checked -= RECHECK;
    cache.begin(1, 64);
    cache.request_many([&key].into_iter(), false);
    let reply = cache.worker.as_ref().unwrap().replies.recv_timeout(Duration::from_secs(5)).unwrap();
    cache.arrived(reply);
    cache.request_many([&key].into_iter(), false);
    let missing = cache.visible(&key).unwrap();
    assert!(missing.version > version && missing.pixels.is_none());
}

#[test]
fn dense_grid_cold_tiles_and_oldest_rechecks_progress_even_when_every_frame_is_overdue() {
    let (jobs, queue) = mpsc::sync_channel(IN_FLIGHT);
    let (_done, replies) = mpsc::sync_channel(IN_FLIGHT);
    let mut cache = Cache { worker: Some(Worker { jobs, replies }), ..Default::default() };
    cache.begin(1, 40);
    let keys: Vec<_> = (0..=2 * IN_FLIGHT).map(|i| image_key(Path::new(&format!("tile_{i}.png")))).collect();
    let (cold, warm) = keys.split_last().unwrap();
    for key in warm {
        cache.entries.insert(key.clone(), Entry {
            pixels: None, stamp: None, dependencies: None, held: false, version: 0,
            revalidating: false, checked: Instant::now() - RECHECK, last_seen: 0,
        });
    }
    // Model a slow redraw without a wall-clock sleep. Every job is eligible
    // again on the next frame, even those serviced at the top of this frame.
    let mut checked = HashSet::new();
    for frame in 0..3 {
        cache.begin(1, 40);
        cache.request_many(keys.iter(), false);
        let batch: Vec<_> = queue.try_iter().collect();
        assert_eq!(batch.len(), IN_FLIGHT);
        if frame == 0 { assert_eq!(batch[0].path, cold.path); }
        for job in batch {
            checked.insert(job.path.clone());
            cache.arrived(Reply { job, stamp: None });
        }
        for entry in cache.entries.values_mut() { entry.checked -= RECHECK; }
    }
    assert_eq!(checked.len(), keys.len(), "every visible path got a turn");
}

#[test]
fn project_audio_scrolling_revokes_active_packet_and_reopening_rebuilds_waveform() {
    let (jobs, queue) = mpsc::sync_channel(IN_FLIGHT);
    let (_done, replies) = mpsc::sync_channel(IN_FLIGHT);
    let mut cache = Cache { worker: Some(Worker { jobs, replies }), ..Default::default() };
    let source = image_key(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio-mixer-snapshots/clips/bgm_pad_48k.ogg"));
    cache.begin(1, 96);
    cache.request_many(std::iter::once(&source), false);
    cache.trim();
    let job = queue.try_recv().unwrap();
    let flag = job.ticket.upgrade().unwrap();
    let mut packets = 0;
    let result = me_asset::cooker::audio::visit_audio_samples_cancellable(
        &source.path, 32 << 20, 8 << 20, &flag, |_, _, _| {
            packets += 1;
            // Scroll away during the first decoded packet, not before dispatch.
            cache.begin(1, 96);
            cache.trim();
        });
    assert!(result.unwrap_err().to_string().contains("cancelled"));
    assert_eq!(packets, 1);
    assert!(flag.load(Ordering::Relaxed));
    let stale = job.run(None);
    assert!(stale.job.parts[0].pixels.is_none());
    cache.arrived(stale);
    assert!(cache.entries.is_empty() && cache.pending.is_empty());

    cache.begin(1, 96);
    cache.request_many(std::iter::once(&source), false);
    cache.arrived(queue.try_recv().unwrap().run(None));
    cache.request_many(std::iter::once(&source), false);
    let image = cache.visible(&source).unwrap().pixels.as_ref().unwrap();
    assert_eq!(image.dimensions(), (96, 96));
    assert!(image.pixels().any(|pixel| pixel[3] != 0));
}

#[test]
fn dense_grid_visible_upload_budget_is_available_after_a_prefetch_reversal() {
    let (jobs, queue) = mpsc::sync_channel(IN_FLIGHT);
    let (_done, replies) = mpsc::sync_channel(IN_FLIGHT);
    let mut cache = Cache { worker: Some(Worker { jobs, replies }), ..Default::default() };
    let make = |tag: &str| (0..32).map(|i| image_key(Path::new(&format!("{tag}_{i}.png")))).collect::<Vec<_>>();
    let (ahead, back) = (make("ahead"), make("back"));
    cache.begin(1, 40);
    cache.prefetch(&ahead);
    assert_eq!(cache.pending.len(), 10);
    cache.begin(1, 40);
    cache.request_many(back.iter(), false);
    cache.trim();
    let pending: Vec<_> = queue.try_iter().collect();
    assert_eq!(pending.len(), 16);
    assert!(pending[..10].iter().all(|j| j.ticket.strong_count() == 0));
    for (job, source) in pending[10..].iter().zip(&back) {
        assert_eq!(job.path, source.path);
        assert_eq!(job.ticket.strong_count(), 1);
    }
}

#[test]
fn dense_grid_prefetch_avoids_redecoding_a_row_that_cannot_fit() {
    let mut cache = Cache::default();
    cache.begin(1, 40);
    cache.begin(1, 40);
    cache.begin(1, 40);
    let ahead = image_key(Path::new("next.png"));
    for i in 0..MAX_ENTRIES {
        cache.entries.insert(image_key(Path::new(&format!("visible_{i}.png"))), Entry {
            pixels: None, stamp: None, dependencies: None, held: false, version: 0,
            revalidating: false, checked: Instant::now(), last_seen: cache.frame,
        });
    }
    cache.prefetch(std::slice::from_ref(&ahead));
    assert_eq!(cache.stats.enqueued, 0, "all available entries are pinned");
    // After shrinking the viewport, the speculative tile can displace an
    // old page and should survive trimming without becoming a visible tile.
    for entry in cache.entries.values_mut().take(256) { entry.last_seen = 1; }
    cache.entries.insert(ahead.clone(), Entry {
        pixels: None, stamp: None, dependencies: None, held: false, version: 0,
        revalidating: false, checked: Instant::now(), last_seen: 0,
    });
    cache.prefetch(std::slice::from_ref(&ahead));
    cache.trim();
    assert!(cache.entries.contains_key(&ahead));
    assert!(cache.visible(&ahead).is_none());
    assert!(cache.entries.len() <= MAX_ENTRIES);
}

#[test]
fn thumbnail_lookahead_promotes_visible_jobs_and_cancels_the_far_row() {
    let (jobs, queue) = mpsc::sync_channel(IN_FLIGHT);
    let (_done, replies) = mpsc::sync_channel(IN_FLIGHT);
    let mut cache = Cache { worker: Some(Worker { jobs, replies }), ..Default::default() };
    let keys = (0..16).map(|i| image_key(Path::new(&format!("{i}.jpg")))).collect::<Vec<_>>();
    cache.begin(1, 160);
    cache.prefetch(&keys);
    let jobs: Vec<_> = queue.try_iter().collect();
    assert_eq!(jobs.len(), PREFETCH_DEPTH);
    for (job, key) in jobs.iter().zip(&keys) { assert_eq!(job.path, key.path); }
    // The nearest row is visible now. Simulate turning prefetch off while it
    // is still decoding. A visible path keeps its original ticket and position.
    cache.begin(1, 160);
    cache.request_many(keys[..8].iter(), false);
    cache.prefetch(&[]);
    cache.trim();
    assert!(queue.try_recv().is_err());
    assert!(jobs[..8].iter().all(|job| job.ticket.strong_count() == 1));
    assert!(jobs[8..].iter().all(|job| job.ticket.strong_count() == 0));
    // A new zoom must not accept the old edge, even if paths overlap.
    cache.begin(1, 80);
    for job in jobs {
        assert_eq!(job.ticket.strong_count(), 0);
        cache.arrived(Reply { job, stamp: None });
    }
    assert!(cache.entries.is_empty());
    cache.request_many(keys[..8].iter(), false);
    cache.prefetch(&keys[8..]);
    let fresh: Vec<_> = queue.try_iter().collect();
    assert_eq!(fresh.len(), PREFETCH_DEPTH);
    for (job, key) in fresh.iter().zip(&keys) {
        assert_eq!(job.edge, 80);
        assert_eq!(job.path, key.path);
    }
}
