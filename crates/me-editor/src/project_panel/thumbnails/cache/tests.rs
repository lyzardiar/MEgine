use super::*;
use crate::project_panel::tests::stage;
use image::{Rgb, RgbImage, Rgba};
use std::fs;

#[test]
fn thumbnail_decode_refresh_and_formats() {
    let dir = stage();
    for ext in ["png", "jpg", "jpeg", "webp"] {
        let path = dir.path().join(format!("test.{ext}"));
        RgbImage::from_pixel(320, 80, Rgb([220, 0, 1])).save(&path).unwrap();
        let preview = decode(&path, 160).unwrap();
        assert_eq!(preview.original, [320, 80]);
        assert_eq!(preview.image.dimensions(), (160, 40));
        assert!(preview.image.get_pixel(30, 20)[0] > 200);
    }
    let path = dir.path().join("refresh.png");
    fs::write(&path, b"broken").unwrap();
    let mut cache = Cache::default();
    cache.begin(1, 160);
    cache.request(&path, true);
    let broken = cache.visible(&path).unwrap();
    assert!(broken.pixels.is_none());
    let version = broken.version;
    cache.request(&path, true);
    assert_eq!(cache.visible(&path).unwrap().version, version, "cache failures too");
    RgbaImage::from_pixel(30, 16, Rgba([1, 20, 150, 128])).save(&path).unwrap();
    cache.entries.get_mut(&path).unwrap().checked -= RECHECK;
    cache.begin(1, 160);
    cache.request(&path, true);
    let fixed = cache.visible(&path).unwrap();
    assert_eq!(fixed.pixels.as_ref().unwrap().image.get_pixel(2, 2).0, [1, 20, 150, 128]);
    let version = fixed.version;
    cache.entries.get_mut(&path).unwrap().checked -= RECHECK;
    cache.request(&path, true);
    assert_eq!(cache.visible(&path).unwrap().version, version, "unchanged timestamp");
    fs::write(&path, b"bad again").unwrap();
    cache.begin(2, 160);
    cache.request(&path, true);
    assert!(cache.visible(&path).unwrap().pixels.is_none(), "explicit refresh");
}

#[test]
fn repeated_sheet_requests_share_one_job() {
    let dir = stage();
    let path = dir.path().join("sheet.png");
    RgbaImage::from_pixel(128, 64, Rgba([3, 67, 91, 255])).save(&path).unwrap();
    let mut cache = Cache::default();
    cache.begin(1, 160);
    for _ in 0..32 { cache.request(&path, false); }
    assert_eq!(cache.stats.enqueued, 1);
    assert_eq!(cache.pending.len(), 1);
}

#[test]
fn thumbnail_cache_roundtrip_and_budget() {
    let stage = stage();
    let images: Vec<_> = (0..24).map(|i| stage.path().join(format!("{i}.png"))).collect();
    RgbaImage::from_pixel(256, 160, Rgba([8, 111, 225, 178])).save(&images[0]).unwrap();
    for path in &images[1..] { fs::copy(&images[0], path).unwrap(); }
    let mut cache = Cache::default();
    let start = Instant::now();
    cache.begin(1, 160);
    for path in &images { cache.request(path, false); }
    let enqueue = start.elapsed();
    assert_eq!(cache.pending.len(), IN_FLIGHT);
    assert!(cache.entries.is_empty(), "the UI thread must not decode");
    while cache.entries.len() != images.len() {
        assert!(start.elapsed() < Duration::from_secs(15), "worker stalled");
        std::thread::sleep(Duration::from_millis(1));
        cache.begin(1, 160);
        for path in &images { cache.request(path, false); }
    }
    assert!(images.iter().all(|p| cache.visible(p).unwrap().pixels.is_some()));
    let cold = start.elapsed();
    let cold_bytes = cache.bytes;
    let enqueued = cache.stats.enqueued;
    let hits = cache.stats.hits;
    cache.begin(1, 160); // Scroll all thumbnails out of view.
    assert!(images.iter().all(|p| cache.visible(p).is_none()));
    let warm_start = Instant::now();
    cache.begin(1, 160);
    for path in &images { cache.request(path, false); }
    let warm = warm_start.elapsed();
    let warm_hits = cache.stats.hits - hits;
    assert_eq!(warm_hits, images.len());
    assert_eq!(cache.stats.enqueued, enqueued);
    // Exercise the item bound without decoding a thousand additional files.
    for i in 0..MAX_ENTRIES {
        let job = Job { path: PathBuf::from(format!("bad_{i}")), previous: None, edge: 160, ticket: Weak::new() };
        cache.accept(Reply { job, stamp: None, pixels: None });
    }
    cache.trim();
    assert!(cache.stats.evicted > 0 && cache.entries.len() <= MAX_ENTRIES);
    assert!(cache.bytes <= MAX_BYTES && images.iter().all(|p| cache.visible(p).is_some()));
    eprintln!("Project previews files={} enqueued={enqueued} enqueue={enqueue:?} cold={cold:?} warm_hits={warm_hits} warm={warm:?} evicted={} pixel_bytes={cold_bytes} cache_budget_bytes={MAX_BYTES}",
        images.len(), cache.stats.evicted);
}
