use super::*;
use image::ImageEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use me_asset::{AssetMeta, ImporterKind, SpriteMode};
use std::fs::{FileTimes, OpenOptions};

fn png(path: &Path, left: [u8; 4], right: [u8; 4]) {
    let image = RgbaImage::from_fn(32, 16, |x, _| Rgba(if x < 16 { left } else { right }));
    PngEncoder::new_with_quality(
        fs::File::create(path).unwrap(),
        CompressionType::Uncompressed,
        FilterType::NoFilter,
    )
    .write_image(image.as_raw(), 32, 16, image::ExtendedColorType::Rgba8)
    .unwrap();
}

fn rewrite_preserving_metadata(path: &Path, write: impl FnOnce(&Path)) {
    let before = fs::metadata(path).unwrap();
    let modified = before.modified().unwrap();
    write(path);
    OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(modified))
        .unwrap();
    let after = fs::metadata(path).unwrap();
    assert_eq!(after.len(), before.len());
    assert_eq!(after.modified().unwrap(), modified);
}

fn request(cache: &mut Cache, key: &Source, capture: bool) -> (u64, RgbaImage) {
    if let Some(entry) = cache.entries.get_mut(key) {
        entry.checked -= RECHECK;
    }
    cache.begin(1, 64);
    cache.request_many(std::iter::once(key), capture);
    if !capture {
        let reply = cache
            .worker
            .as_ref()
            .unwrap()
            .replies
            .recv_timeout(Duration::from_secs(10))
            .unwrap();
        cache.arrived(reply);
        cache.request_many(std::iter::once(key), false);
    }
    let entry = cache.visible(key).unwrap();
    (entry.version, entry.pixels.clone().unwrap())
}

#[test]
fn thumbnail_preview_stamp_updates_png_without_disk_cache_in_worker_and_capture() {
    let temp = stage();
    for capture in [false, true] {
        let path = temp.path().join(format!("assets/Reload_{capture}.png"));
        let key = image_key(&path);
        let red = [240, 24, 15, 255];
        let blue = [12, 34, 220, 255];
        png(&path, red, red);
        let mut cache = Cache::default();
        cache.set_project_root(temp.path());
        let first = request(&mut cache, &key, capture);
        assert_eq!(first.1[(0, 0)].0, red);
        assert_eq!(request(&mut cache, &key, capture), first);

        rewrite_preserving_metadata(&path, |path| png(path, blue, blue));
        let changed = request(&mut cache, &key, capture);
        assert!(changed.0 > first.0);
        assert_eq!(changed.1[(0, 0)].0, blue);
        assert_eq!(request(&mut cache, &key, capture), changed);
        assert_eq!(cache.disk_counts(), (0, 0, 0));
    }
}

#[test]
fn thumbnail_preview_stamp_updates_document_for_same_size_texture_and_sidecar_changes() {
    let temp = stage();
    let root = temp.path();
    let path = root.join("assets/Picture.prefab.ron");
    let image = root.join("assets/Picture.png");
    let sidecar = AssetMeta::sidecar_path(&image);
    let left = [240, 24, 15, 255];
    let changed = [46, 72, 220, 255];
    let right = [20, 196, 44, 255];
    png(&image, left, right);
    let mut meta = AssetMeta::for_path("assets/Picture.png", ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let id = meta
        .sprite
        .add_slice("Crop".into(), [10, 0, 4, 12])
        .unwrap();
    fs::write(&sidecar, ron::to_string(&meta).unwrap()).unwrap();
    fs::write(
        &path,
        format!(
            r#"
            (schema_version:114,name:"Preview",entities:[(
                stable_id:1,parent_id:None,translation:(0.0,0.0,0.0),
                rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0),
                sprite:Some((sprite_path:"assets/Picture.png",sprite_slice_id:{id})),
            )])
        "#
        ),
    )
    .unwrap();
    let mut cache = Cache::default();
    cache.set_project_root(root);
    let key = image_key(&path);
    let before = request(&mut cache, &key, false);
    assert!(before.1.pixels().any(|p| p.0 == left));

    rewrite_preserving_metadata(&image, |path| png(path, changed, right));
    let texture = request(&mut cache, &key, false);
    assert!(texture.0 > before.0 && texture.1.pixels().any(|p| p.0 == changed));

    meta.sprite.slices[0].rect_px[0] = 20;
    rewrite_preserving_metadata(&sidecar, |path| {
        fs::write(path, ron::to_string(&meta).unwrap()).unwrap()
    });
    let crop = request(&mut cache, &key, false);
    assert!(crop.0 > texture.0 && crop.1.pixels().any(|p| p.0 == right));
    assert!(!crop.1.pixels().any(|p| p.0 == changed));
    assert_eq!(request(&mut cache, &key, false), crop);
}
