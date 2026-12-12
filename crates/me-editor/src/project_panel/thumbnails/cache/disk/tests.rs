use super::*;
use crate::project_panel::{
    tests::stage,
    thumbnails::cache::{Cache, RECHECK, Source},
};
use image::{ImageEncoder, Rgba, RgbaImage};
use std::{
    fs::{FileTimes, OpenOptions},
    time::{Duration, Instant},
};

fn worker_cache(project: &Path) -> Cache {
    let mut cache = Cache::default();
    cache.set_project_root(project);
    cache.set_disk_enabled(true);
    cache
}

fn request(cache: &mut Cache, key: &Source, edge: u32) -> RgbaImage {
    cache.begin(1, edge);
    cache.request_many(std::iter::once(key), false);
    let reply = cache
        .worker
        .as_ref()
        .unwrap()
        .replies
        .recv_timeout(Duration::from_secs(15))
        .unwrap();
    cache.arrived(reply);
    cache.request_many(std::iter::once(key), false);
    cache.visible(key).unwrap().pixels.clone().unwrap()
}

fn picture(path: &Path, color: [u8; 4]) {
    let pixels = RgbaImage::from_pixel(512, 384, Rgba(color));
    image::codecs::tga::TgaEncoder::new(File::create(path).unwrap())
        .disable_rle()
        .write_image(pixels.as_raw(), 512, 384, image::ExtendedColorType::Rgba8)
        .unwrap();
}

fn key(path: &Path) -> Source {
    Source {
        path: path.to_owned(),
        crop: None,
    }
}

#[test]
fn thumbnail_disk_cache_reopens_hashes_content_and_keeps_edge_and_version_separate() {
    let stage = stage();
    let project = stage.path();
    let path = project.join("assets/big.tga");
    let source = key(&path);
    let red = [229, 22, 66, 255];
    let blue = [20, 45, 220, 255];
    picture(&path, red);

    let mut cold = worker_cache(project);
    assert_eq!(request(&mut cold, &source, 160)[(12, 10)].0, red);
    assert_eq!(
        (
            cold.stats.disk_hits,
            cold.stats.disk_decodes,
            cold.stats.disk_writes
        ),
        (0, 1, 1)
    );
    let mut warm = worker_cache(project);
    assert_eq!(request(&mut warm, &source, 160)[(12, 10)].0, red);
    assert_eq!((warm.stats.disk_hits, warm.stats.disk_decodes), (1, 0));

    let original = fs::metadata(&path).unwrap();
    picture(&path, blue);
    OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(original.modified().unwrap()))
        .unwrap();
    assert_eq!(fs::metadata(&path).unwrap().len(), original.len());
    assert_eq!(
        fs::metadata(&path).unwrap().modified().unwrap(),
        original.modified().unwrap()
    );
    // A live worker notices the OS change stamp even though size and mtime match.
    warm.entries.get_mut(&source).unwrap().checked -= RECHECK;
    assert_eq!(request(&mut warm, &source, 160)[(12, 10)].0, blue);
    // A separate editor session always checks the source bytes.
    let mut reopened = worker_cache(project);
    assert_eq!(request(&mut reopened, &source, 160)[(12, 10)].0, blue);
    assert_eq!(
        (reopened.stats.disk_hits, reopened.stats.disk_decodes),
        (1, 0)
    );

    let small = request(&mut reopened, &source, 96);
    assert_eq!(small.dimensions(), (96, 72));
    assert!(reopened.stats.disk_decodes >= 1);

    let input = Input::read(project, &path, 96, || false).unwrap();
    let slot = input.key.slot(&input.project, false).unwrap().path.clone();
    let mut bytes = fs::read(&slot).unwrap();
    bytes[8..12].copy_from_slice(&(VERSION + 1).to_le_bytes());
    fs::write(slot, bytes).unwrap();
    let mut old_version = worker_cache(project);
    assert_eq!(request(&mut old_version, &source, 96)[(12, 10)].0, blue);
    assert_eq!(
        (old_version.stats.disk_hits, old_version.stats.disk_decodes),
        (0, 1)
    );
}

#[test]
fn thumbnail_disk_cache_collisions_reopen_and_never_write_through_a_hard_link() {
    let stage = stage();
    let project = stage.path();
    let make = |n: u8| {
        let mut bytes = [0_u8; 32];
        bytes[0] = 253;
        bytes[1] = 2;
        bytes[2] = n;
        Key {
            digest: blake3::Hash::from_bytes(bytes),
            edge: 160,
        }
    };
    let image = |n| RgbaImage::from_pixel(160, 80, Rgba([n, n, n, 255]));
    for n in 0..12 {
        make(n).store(project, &image(n)).unwrap();
    }
    for n in 0..12 {
        assert_eq!(make(n).load(project).unwrap(), image(n));
    }
    let path = make(0).slot(project, false).unwrap().path;
    let original = project.join("independent-copy.bin");
    fs::hard_link(&path, &original).unwrap();
    let bytes = fs::read(&original).unwrap();
    make(0).store(project, &image(55)).unwrap();
    assert_eq!(fs::read(&original).unwrap(), bytes);
    assert_eq!(make(0).load(project).unwrap(), image(55));
    // Even an adversarial set sharing the same home and stride has bounded work.
    make(12).store(project, &image(12)).unwrap();
    assert_eq!(make(12).load(project).unwrap(), image(12));
    assert_eq!(
        project
            .join("Library")
            .join(FOLDER)
            .read_dir()
            .unwrap()
            .count(),
        12
    );
}

#[test]
fn thumbnail_disk_cache_repairs_corrupt_payload_preserves_foreign_files_and_skips_capture() {
    let stage = stage();
    let project = stage.path();
    let path = project.join("assets/file.tga");
    picture(&path, [1, 99, 55, 255]);
    let source = key(&path);
    let mut capture = worker_cache(project);
    capture.begin(1, 160);
    capture.request_many(std::iter::once(&source), true);
    assert!(capture.visible(&source).is_some());
    assert!(!project.join("Library").join(FOLDER).exists());

    let mut cold = worker_cache(project);
    let wanted = request(&mut cold, &source, 160);
    let input = Input::read(project, &path, 160, || false).unwrap();
    let slot = input.key.slot(&input.project, false).unwrap().path.clone();
    let mut bytes = fs::read(&slot).unwrap();
    bytes[HEADER + 4] ^= 0xff;
    fs::write(&slot, bytes).unwrap();
    let mut repaired = worker_cache(project);
    assert_eq!(request(&mut repaired, &source, 160), wanted);
    assert_eq!(
        (
            repaired.stats.disk_hits,
            repaired.stats.disk_decodes,
            repaired.stats.disk_writes
        ),
        (0, 1, 1)
    );
    assert_eq!(input.cached().unwrap(), wanted);

    fs::write(&slot, b"foreign file").unwrap();
    let mut foreign = worker_cache(project);
    assert_eq!(request(&mut foreign, &source, 160), wanted);
    assert_eq!(foreign.stats.disk_writes, 0);
    assert_eq!(fs::read(&slot).unwrap(), b"foreign file");
}

#[cfg(unix)]
#[test]
fn thumbnail_disk_cache_refuses_a_linked_cache_or_source() {
    use std::os::unix::fs::symlink;
    let stage = stage();
    let project = stage.path();
    let outside = project.join("unrelated");
    fs::create_dir(&outside).unwrap();
    let path = project.join("assets/in.tga");
    picture(&path, [1, 2, 3, 255]);
    symlink(&outside, project.join("Library")).unwrap();
    let mut cache = worker_cache(project);
    assert_eq!(
        request(&mut cache, &key(&path), 160)[(2, 2)].0,
        [1, 2, 3, 255]
    );
    assert_eq!(cache.stats.disk_writes, 0);
    assert!(outside.read_dir().unwrap().next().is_none());

    let source_link = project.join("assets/link.tga");
    symlink(&path, &source_link).unwrap();
    assert!(Input::read(project, &source_link, 160, || false).is_none());
}

#[test]
#[ignore = "explicit cold/warm CPU and filesystem throughput probe"]
fn project_disk_thumbnail_warm_probe() {
    let stage = stage();
    let project = stage.path();
    let path = project.join("assets/large.png");
    let mut seed = 17_u32;
    RgbaImage::from_fn(2048, 2048, |_, _| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let bytes = seed.to_le_bytes();
        Rgba([bytes[0], bytes[1], bytes[2], 255])
    })
    .save(&path)
    .unwrap();
    let start = Instant::now();
    let mut cold = worker_cache(project);
    let expected = request(&mut cold, &key(&path), 160);
    let cold_elapsed = start.elapsed();
    assert_eq!(cold.stats.disk_decodes, 1);
    let start = Instant::now();
    let mut warm = worker_cache(project);
    assert_eq!(request(&mut warm, &key(&path), 160), expected);
    let warm_elapsed = start.elapsed();
    assert_eq!((warm.stats.disk_hits, warm.stats.disk_decodes), (1, 0));
    eprintln!("2048x2048 PNG cold={cold_elapsed:?} warm={warm_elapsed:?}");
}
