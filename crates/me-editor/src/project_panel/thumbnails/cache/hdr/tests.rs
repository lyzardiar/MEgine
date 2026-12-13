use super::*;
use crate::project_panel::{
    ZOOM_MIN, build_project_body,
    tests::stage,
    thumbnails::{
        INSPECTOR_PREVIEW, Source,
        cache::{Cache, RECHECK},
        slot,
    },
};
use image::{Rgb, codecs::hdr::HdrEncoder};
use me_ui::{UiTree, WidgetKind};
use std::{
    fs::{self, FileTimes, OpenOptions},
    time::Duration,
};

fn hdr_bytes(width: usize, height: usize, pixel: impl Fn(usize) -> [f32; 3]) -> Vec<u8> {
    let pixels: Vec<_> = (0..width * height).map(|index| Rgb(pixel(index))).collect();
    let mut bytes = Vec::new();
    HdrEncoder::new(&mut bytes)
        .encode(&pixels, width, height)
        .unwrap();
    bytes
}

#[test]
fn thumbnail_hdr_tone_maps_linear_samples_and_preserves_aspect_ratio() {
    let bytes = hdr_bytes(8, 4, |i| match i % 8 {
        0 => [0.0; 3],
        1 => [0.5; 3],
        2 | 3 => [1.0; 3],
        4 | 5 => [4.0, 1.0, 0.25],
        _ => [16.0; 3],
    });
    let image = decode(bytes.as_slice(), 4, || false).unwrap();
    assert_eq!(image.dimensions(), (4, 2));
    // Averaging 0 and .5 in linear space gives .25, then Reinhard and sRGB give 124.
    assert_eq!(image[(0, 0)].0, [124, 124, 124, 255]);
    assert_eq!(image[(1, 0)].0, [188, 188, 188, 255]);
    assert_eq!(image[(2, 0)].0, [231, 124, 63, 255]);
    assert_eq!(image[(3, 1)].0, [248, 248, 248, 255]);
    assert_eq!(
        decode(bytes.as_slice(), 64, || false).unwrap().dimensions(),
        (8, 4)
    );

    let portrait = hdr_bytes(1, 9, |_| [0.125, 0.25, 1.0]);
    assert_eq!(
        decode(portrait.as_slice(), 4, || false)
            .unwrap()
            .dimensions(),
        (1, 4)
    );
    assert_eq!(
        display_pixel([f64::NAN, f64::INFINITY, -1.0]).0,
        [0, 0, 0, 255]
    );
    assert_eq!(
        display_pixel([f64::from(f32::MAX); 3]).0,
        [255, 255, 255, 255]
    );
}

#[test]
fn thumbnail_hdr_rejects_invalid_header_pixels_and_input_limits() {
    let mut bytes = hdr_bytes(8, 4, |_| [1.0, 0.5, 0.25]);
    bytes.pop();
    assert!(decode(bytes.as_slice(), 4, || false).is_none());
    assert!(decode(b"renamed PNG".as_slice(), 4, || false).is_none());
    for dimensions_line in [
        "-Y 0 +X 8",
        "-Y 1 +X 16385",
        "-Y 8192 +X 8192",
        "-Y 2 +X 4294967295",
    ] {
        let data = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n{dimensions_line}\n");
        assert!(dimensions(data.as_bytes()).is_none(), "{dimensions_line}");
    }
    let mut overlong = b"#?RADIANCE\n#".to_vec();
    overlong.resize(MAX_HEADER_BYTES as usize, b' ');
    overlong.extend_from_slice(b"\nFORMAT=32-bit_rle_rgbe\n\n-Y 4 +X 8\n");
    assert!(dimensions(overlong.as_slice()).is_none());

    let temp = stage();
    let oversized = temp.path().join("assets/Oversized.hdr");
    fs::write(&oversized, hdr_bytes(8, 4, |_| [1.0; 3])).unwrap();
    OpenOptions::new()
        .write(true)
        .open(&oversized)
        .unwrap()
        .set_len(MAX_ENCODED_INPUT + 1)
        .unwrap();
    assert!(open(&oversized, 4, || false).is_none());
    assert!(decode(overlong.as_slice(), 0, || false).is_none());
    assert!(decode(overlong.as_slice(), 4, || true).is_none());
}

#[test]
fn thumbnail_hdr_routes_grid_list_and_inspector_without_sidecar_preview() {
    let project = stage();
    let assets = project.path().join("assets");
    let path = assets.join("Sky.HDR");
    fs::write(&path, hdr_bytes(8, 4, |_| [2.0, 0.5, 0.25])).unwrap();
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    fs::write(&sidecar, b"metadata").unwrap();
    assert!(!super::super::super::supports_inspector(&sidecar));

    let mut state = crate::state::EditorState::for_project(project.path().into(), assets);
    for zoom in [72.0, ZOOM_MIN] {
        state.project_zoom = zoom;
        let mut project_tree = UiTree::new();
        let root = build_project_body(&mut project_tree, &state, 800.0, 260.0);
        project_tree.set_root(root);
        project_tree.compute_layout(800.0, 260.0);
        assert!(project_tree.iter().any(|(_, node)| matches!(&node.kind,
            WidgetKind::ViewportSlot { view_id, title }
            if slot(*view_id) && *view_id != INSPECTOR_PREVIEW && Path::new(title) == path)));
        assert!(!project_tree.iter().any(|(_, node)| matches!(&node.kind,
            WidgetKind::ViewportSlot { title, .. } if Path::new(title) == sidecar)));
    }
    let mut inspector_tree = UiTree::new();
    let root = crate::inspector_components::build_asset_inspector(
        &mut inspector_tree,
        &state,
        &path,
        320.0,
        480.0,
    );
    inspector_tree.set_root(root);
    inspector_tree.compute_layout(320.0, 480.0);
    assert!(inspector_tree.iter().any(|(_, node)| matches!(&node.kind,
        WidgetKind::ViewportSlot { view_id, title } if *view_id == INSPECTOR_PREVIEW && Path::new(title) == path)));
}

fn disk_worker(root: &Path) -> Cache {
    let mut cache = Cache::default();
    cache.set_project_root(root);
    cache.set_disk_enabled(true);
    cache
}

fn request(cache: &mut Cache, source: &Source) -> (u64, RgbaImage) {
    let selected = source.clone();
    cache.begin(1, 160);
    cache.request_many([source, &selected].into_iter(), false);
    let reply = cache
        .worker
        .as_ref()
        .unwrap()
        .replies
        .recv_timeout(Duration::from_secs(15))
        .unwrap();
    cache.arrived(reply);
    cache.request_many([source, &selected].into_iter(), false);
    let result = cache.visible(source).unwrap();
    (result.version, result.pixels.clone().unwrap())
}

#[test]
fn thumbnail_hdr_workers_share_rasters_reopen_disk_cache_and_refresh_changed_source() {
    let temp = stage();
    let root = temp.path();
    let path = root.join("assets/Sky.HdR");
    let source = Source {
        path: path.clone(),
        crop: None,
    };
    let first = hdr_bytes(512, 256, |_| [4.0, 1.0, 0.25]);
    let second = hdr_bytes(512, 256, |_| [0.25, 1.0, 4.0]);
    assert!(first.len() < 64 * 1024);
    assert_eq!(first.len(), second.len());
    fs::write(&path, &first).unwrap();

    let mut cold = disk_worker(root);
    let (version, image) = request(&mut cold, &source);
    assert_eq!(version, 1);
    assert_eq!(cold.stats.enqueued, 1);
    assert_eq!(image.dimensions(), (160, 80));
    assert_eq!(image[(0, 0)].0, [231, 124, 63, 255]);
    assert_eq!(cold.disk_counts(), (0, 1, 1));
    let mut warm = disk_worker(root);
    assert_eq!(request(&mut warm, &source), (version, image));
    assert_eq!(warm.disk_counts(), (1, 0, 0));

    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    fs::write(&path, &second).unwrap();
    OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(modified))
        .unwrap();
    warm.entries.get_mut(&source).unwrap().checked -= RECHECK;
    let (updated, replacement) = request(&mut warm, &source);
    assert!(updated > version);
    assert_eq!(replacement[(0, 0)].0, [63, 124, 231, 255]);
    assert_eq!(warm.disk_counts(), (1, 1, 1));
    assert_eq!(fs::read(&path).unwrap(), second);
    assert!(!me_asset::AssetMeta::sidecar_path(&path).exists());
}
