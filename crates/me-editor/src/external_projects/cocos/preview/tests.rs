use std::{path::Path, sync::atomic::AtomicBool};

use super::mapping::Mapping;
use super::*;

mod selection;
mod drag;

fn fixture() -> (Source, AssetIndex, Scene) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/external-projects/Cocos385ReadOnlyDemo");
    let mut source = Source::new(&path, Arc::new(AtomicBool::new(false))).unwrap();
    source.capture(|_| true).unwrap();
    let assets = AssetIndex::build(&source, &mut Vec::new()).unwrap();
    let asset = assets
        .entries()
        .iter()
        .find(|entry| entry.kind == "scene")
        .unwrap();
    let scene = Scene::read(&source, &assets, asset, Some([320.0, 240.0])).unwrap();
    (source, assets, scene)
}

#[test]
fn external_preview_design_resolution_never_upscales() {
    let (source, assets, scene) = fixture();
    let mut prepared = prepare(&scene, &assets, &source, &mut TextureCache::default());
    assert_eq!(prepared.preview_dimensions(), [320, 240]);
    prepared.camera.as_mut().unwrap().design_resolution = [750.0, 1334.0];
    assert_eq!(prepared.preview_dimensions(), [576, 1024]);
    prepared.camera = None;
    assert_eq!(prepared.preview_dimensions(), [320, 240]);
}

#[test]
fn external_preview_slices_preserve_borders_and_collapse_center() {
    let raw = json!({"_type":1});
    let meta = json!({"borderLeft":2,"borderRight":2,"borderBottom":1,"borderTop":3});
    let source = Vec2::splat(8.0);
    let wide = Mapping::new(&raw, &meta, Vec2::splat(16.0), source)
        .unwrap()
        .unwrap();
    assert_eq!(wide.uv(0.0625, 0.875), Some((0.125, 0.75)));
    assert_eq!(wide.uv(0.5, 0.4375), Some((0.5, 0.375)));
    let small = Mapping::new(&raw, &meta, Vec2::splat(2.0), source)
        .unwrap()
        .unwrap();
    assert_eq!(small.uv(0.25, 0.125), Some((0.125, 0.0625)));
    assert_eq!(small.uv(0.75, 0.625), Some((0.875, 0.8125)));
    let zero = Mapping::new(&raw, &json!({}), Vec2::ONE, source)
        .unwrap()
        .unwrap();
    assert_eq!(zero.uv(0.25, 0.75), Some((0.25, 0.75)));
    assert!(Mapping::new(&raw, &json!({"borderLeft":9}), Vec2::ONE, source).is_err());
}

#[test]
fn external_preview_bar_fill_clips_without_stretching() {
    let bar = |fill, start, range| {
        Mapping::new(
            &json!({"_type":3,"_fillType":fill,"_fillStart":start,"_fillRange":range}),
            &Value::Null,
            Vec2::ONE,
            Vec2::ONE,
        )
        .unwrap()
    };
    let horizontal = bar(0, 0.0, 0.6).unwrap();
    assert_eq!(horizontal.uv(0.4, 0.8), Some((0.4, 0.8)));
    assert_eq!(horizontal.uv(0.6, 0.1), None);
    let vertical = bar(1, 0.75, -1.0).unwrap();
    assert_eq!(vertical.uv(0.9, 0.0), Some((0.9, 0.0)));
    assert_eq!(vertical.uv(0.1, 0.8), None);
    assert!(bar(1, 0.5, 0.0).is_none());
    assert!(unsupported_sprite(&json!({"_type":3,"_fillType":2})).is_some());
}

#[test]
fn external_preview_trim_offsets_use_the_original_frame_center() {
    let frame = textures::Frame {
        image: Arc::new(RgbaImage::new(10, 8)),
        crop: [3, 1, 6, 4],
        original_size: Vec2::new(10.0, 8.0),
        offset: Vec2::new(1.0, 1.0),
        nearest: [true; 2],
    };
    let size = Vec2::new(20.0, 16.0);
    let pivot = Vec2::splat(0.5);
    assert_eq!(
        frame.bounds(size, pivot, false),
        (Vec2::new(-4.0, -2.0), Vec2::new(8.0, 6.0))
    );
    assert_eq!(frame.bounds(size, pivot, true), (-size * 0.5, size * 0.5));
}

#[test]
fn external_preview_frames_prefab_in_root_space() {
    let (source, assets, mut scene) = fixture();
    // Reuse the translated UI branch without its scene Canvas or camera.
    scene.root = scene
        .nodes
        .iter()
        .find(|node| node.name == "Canvas")
        .unwrap()
        .object_index;
    scene.objects[0] = json!({"__type__":"cc.Prefab", "data":{"__id__":scene.root}});
    for component in &mut scene.components {
        if matches!(component.raw_type.as_str(), "cc.Camera" | "cc.Canvas") {
            component.enabled = false;
        }
    }
    let prepared = prepare(&scene, &assets, &source, &mut TextureCache::default());
    assert_eq!(prepared.sprite_count, 2);
    let frame = prepared.render(320, 240, 1.0).unwrap();
    assert_eq!(frame.status, PreviewStatus::Partial);
    assert!(
        frame
            .issues
            .iter()
            .any(|issue| issue.code == "PREFAB_STATIC_PREVIEW")
    );
    let pixels = frame.pixels.unwrap();
    assert_eq!(pixels.get_pixel(16, 16).0, [0; 4]);
    assert_eq!(pixels.get_pixel(96, 88).0, [224, 80, 48, 255]);
    assert_eq!(pixels.get_pixel(224, 152).0, [48, 208, 112, 255]);
    let reads = source.reads();
    let visible = BTreeSet::new();
    assert_eq!(prepared.pick([320, 240], [96.0, 88.0], &visible), Some(prepared.owners[0]));
    assert_eq!(prepared.pick([320, 240], [224.0, 152.0], &visible), Some(prepared.owners[1]));
    let hidden = prepared.owners.iter().copied().collect();
    assert_eq!(prepared.pick([320, 240], [96.0, 88.0], &hidden), None);
    let masked = prepared.render_visible(320, 240, 1.0, &hidden).unwrap().pixels.unwrap();
    assert!(masked.pixels().all(|p| p.0[3] == 0));
    assert_eq!(prepared.render(320, 240, 1.0).unwrap().pixels.unwrap(), pixels);
    assert_eq!(source.reads(), reads);
}

#[test]
fn external_preview_background_only_preserves_camera_and_reports_skipped_sprites() {
    let (source, assets, mut scene) = fixture();
    for component in &scene.components {
        if component.raw_type == "cc.Sprite" {
            let sprite = &mut scene.objects[component.object_index];
            sprite["_spriteFrame"] = Value::Null;
            sprite["_customMaterial"] = json!({"__uuid__": "custom"});
        }
    }
    let prepared = prepare(&scene, &assets, &source, &mut TextureCache::default());
    let frame = prepared.render(32, 24, 1.0).unwrap();
    assert_eq!(frame.status, PreviewStatus::Partial);
    assert_eq!(frame.sprite_count, 0);
    let clear = frame.camera.unwrap().clear;
    assert!(frame.pixels.unwrap().pixels().all(|pixel| pixel.0 == clear));
    assert!(
        frame
            .issues
            .iter()
            .any(|issue| issue.code == "PREVIEW_BACKGROUND_ONLY")
    );
    assert!(
        frame
            .issues
            .iter()
            .any(|issue| issue.property_path.as_deref() == Some("_customMaterial"))
    );

    for component in &mut scene.components {
        if component.raw_type == "cc.Sprite" {
            component.enabled = false;
        }
    }
    let prepared = prepare(&scene, &assets, &source, &mut TextureCache::default());
    assert_eq!(prepared.sprite_count, 0);
    assert!(
        prepared
            .issues
            .iter()
            .any(|issue| issue.code == "SPRITES_INACTIVE")
    );
}
