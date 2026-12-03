use super::*;
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteAtlasManifest, SpriteFilterMode, SpriteMode, bake_sprite_atlases};
use me_gpu::{GpuDevice, QuadFilter, wgpu};
use std::{fs, path::PathBuf};

// 12x7 RGBA8 sheet with the AH-02 Alpha columns at x=1..6 and an opaque neighbor at x=6..11.
const SHEET_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x0c, 0x00, 0x00, 0x00, 0x07, 0x08, 0x06, 0x00, 0x00, 0x00, 0x3c, 0xb2, 0xac,
    0x24, 0x00, 0x00, 0x00, 0x19, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0x8f, 0x00, 0x0c,
    0x40, 0xdc, 0x80, 0xc4, 0xc6, 0x0a, 0x18, 0xd0, 0xd8, 0xa3, 0x1a, 0xb0, 0x01, 0x00, 0x21, 0x53,
    0x3d, 0x55, 0x4f, 0x81, 0xaa, 0x13, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42,
    0x60, 0x82,
];

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let root = workspace.join("tmp/docs-artifacts/subtask_d68cf295")
            .join(format!("{}-{time}", std::process::id()));
        fs::create_dir_all(root.join("assets")).unwrap();
        Self(root)
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn assert_samples(snapshot: &CanvasImageAlphaSnapshot, source_filter: SpriteFilterMode) {
    let quad = SpriteQuadRegion { target: [0.0, 0.0, 50.0, 50.0], source: [0.0, 0.0, 5.0, 5.0], sample: [0.0, 0.0, 5.0, 5.0] };
    assert_eq!(snapshot.source.rect_px, [1, 1, 5, 5]);
    assert_eq!(snapshot.source.filter_mode, source_filter);
    let sample = |x| snapshot.observe_quad([x, 25.0], &quad, SpriteDrawMode::Simple).unwrap().alpha;
    assert_eq!([5.0, 15.0, 25.0, 35.0, 45.0].map(sample), [255.0, 0.0, 128.0, 255.0, 0.0].map(|a| a / 255.0));
    assert_eq!(snapshot.observe_quad([25.0, 25.0], &quad, SpriteDrawMode::Simple).unwrap().texel, [3, 3]);
    if source_filter == SpriteFilterMode::Linear {
        for (x, expected) in [(20.0, 64.0), (30.0, 191.5), (49.75, 0.0)] { assert!((sample(x) - expected / 255.0).abs() < 1e-6); }
    } else { assert_eq!(sample(20.0), 128.0 / 255.0); }
}

#[test]
fn canvas_image_source_alpha_routes_filters_and_recovery() {
    let project = Project::new();
    let root = &project.0;
    let path = "assets/sheet.png";
    let source = root.join(path);
    fs::write(&source, SHEET_PNG).unwrap();
    let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.border = [1.0; 4];
    meta.sprite.srgb = false;
    meta.sprite.filter_mode = SpriteFilterMode::Nearest;
    let slice = meta.sprite.add_slice("Alpha".into(), [1, 1, 5, 5]).unwrap();
    let neighbor = meta.sprite.add_slice("Opaque".into(), [6, 1, 5, 5]).unwrap();
    meta.write(&source).unwrap();
    let image = UiImage { sprite_guid: Some(meta.guid), sprite_slice_id: slice, alpha_hit_threshold: Some(128.0 / 255.0), ..Default::default() };
    let mut world = World::new();
    let entity = world.spawn(image.clone()).id();
    let gpu = GpuDevice::new_headless(Default::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut assets = None;
    let sync = |world: &mut World, renderer: &mut SceneRenderer, assets: &mut _| CanvasMaskAssets::sync(world, renderer, assets, root);
    let read = |world: &World| CanvasMaskAssets::image_alpha(world, &image).unwrap().clone();
    assert!(sync(&mut world, &mut renderer, &mut assets));
    let scatter = read(&world);
    assert!(matches!(scatter.sampling, SpriteSampling::Source { .. }));
    assert_samples(&scatter, SpriteFilterMode::Nearest);
    assert!(!sync(&mut world, &mut renderer, &mut assets));
    assert_eq!(read(&world).version, scatter.version);

    let atlas_path = "assets/alpha.spriteatlas.ron";
    let atlas_file = root.join(atlas_path);
    let entries = [slice, neighbor].map(|slice_id| SpriteAtlasEntry::Sprite { guid: meta.guid, path: path.into(), slice_id }).to_vec();
    SpriteAtlas { entries, padding_px: 0, ..Default::default() }.write(&atlas_file).unwrap();
    AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas).write(&atlas_file).unwrap();
    let mut last_version = scatter.version;
    for (source_filter, draw_filter) in [(SpriteFilterMode::Nearest, QuadFilter::Linear), (SpriteFilterMode::Linear, QuadFilter::Nearest)] {
        meta.sprite.filter_mode = source_filter;
        meta.write(&source).unwrap();
        bake_sprite_atlases(root, false).unwrap();
        assert!(sync(&mut world, &mut renderer, &mut assets));
        let packed = read(&world);
        let SpriteSampling::Atlas(page) = &packed.sampling else { panic!("expected atlas, got {:?}", packed.sampling); };
        assert!(packed.version > last_version);
        assert_ne!(packed.backing.rect_px, packed.source.rect_px);
        assert_samples(&packed, source_filter);

        let sprite_assets = assets.as_mut().unwrap().as_mut().unwrap();
        let mut inverted = sprite_assets.resolve_with_source_alpha(&mut renderer, &reference(&image)).unwrap();
        let [x, y, w, _] = packed.backing.rect_px;
        let stride = packed.backing.texture_size[0];
        assert!(x + w < stride);
        assert_eq!(inverted.binding.alpha[(y * stride + x + w) as usize], 255);
        assert_ne!(inverted.binding.sprite.texture.filter, draw_filter);
        inverted.binding.sprite.texture.filter = draw_filter;
        assert_samples(&CanvasImageAlphaSnapshot::new(inverted).unwrap(), source_filter);

        let catalog = SpriteAtlasCatalog::open(root, &SpriteAssetIndex::scan(root).unwrap()).unwrap();
        let manifest = catalog.manifest(page.guid).unwrap();
        let page_path = catalog.page_path(manifest, page.page).unwrap();
        let bytes = fs::read(&page_path).unwrap();
        fs::remove_file(&page_path).unwrap();
        assert!(sync(&mut world, &mut renderer, &mut assets));
        let fallback = read(&world);
        assert!(matches!(&fallback.sampling, SpriteSampling::SourceFallback { atlas, reason, .. } if atlas == page && reason.contains("missing")));
        assert!(fallback.version > packed.version);
        assert_samples(&fallback, source_filter);
        fs::write(&page_path, bytes).unwrap();
        assert!(sync(&mut world, &mut renderer, &mut assets));
        let restored = read(&world);
        assert_eq!(restored.sampling, packed.sampling);
        assert!(restored.version > fallback.version);
        assert_samples(&restored, source_filter);
        last_version = restored.version;

        if source_filter == SpriteFilterMode::Linear {
            let mut incompatible: SpriteAtlasManifest = manifest.clone();
            let entry = incompatible.entries.iter_mut().find(|entry| entry.key.slice_id == slice).unwrap();
            entry.source_size_px[0] = 4;
            entry.content_rect_px[2] = 4;
            let manifest_path = page_path.with_file_name("manifest.ron");
            fs::write(manifest_path, ron::to_string(&incompatible).unwrap()).unwrap();
            assets.as_mut().unwrap().as_mut().unwrap().refresh().unwrap();
            assert!(sync(&mut world, &mut renderer, &mut assets));
            let fallback = read(&world);
            assert!(matches!(&fallback.sampling, SpriteSampling::SourceFallback { reason, .. } if reason.contains("invalid region")));
            assert_samples(&fallback, source_filter);
            fs::remove_file(page_path).unwrap();
        }
    }

    meta.sprite.slices.clear();
    meta.write(&source).unwrap();
    assert!(sync(&mut world, &mut renderer, &mut assets));
    assert!(matches!(CanvasMaskAssets::image_alpha(&world, &image), Err(CanvasImageAlphaUnavailable::Resolve(SpriteSourceAlphaError::InvalidSlice(_)))));
    assert!(!sync(&mut world, &mut renderer, &mut assets));
    fs::remove_file(&atlas_file).unwrap();
    fs::write(&source, b"unreadable image").unwrap();
    assert!(sync(&mut world, &mut renderer, &mut assets));
    assert!(matches!(CanvasMaskAssets::image_alpha(&world, &image), Err(CanvasImageAlphaUnavailable::Resolve(SpriteSourceAlphaError::UnreadableAlpha(_)))));
    fs::remove_file(&source).unwrap();
    assert!(sync(&mut world, &mut renderer, &mut assets));
    assert!(matches!(CanvasMaskAssets::image_alpha(&world, &image), Err(CanvasImageAlphaUnavailable::Resolve(SpriteSourceAlphaError::MissingSource(_)))));
    assert!(matches!(CanvasMaskAssets::image_alpha(&world, &UiImage::default()), Err(CanvasImageAlphaUnavailable::EmptyBinding)));
    // A GUID-only binding recovers on the first sync even when restored at an unknown path.
    let recovered_path = root.join("assets/recovered.png");
    fs::write(&recovered_path, SHEET_PNG).unwrap();
    meta.sprite.next_slice_id = slice;
    assert_eq!(meta.sprite.add_slice("Alpha".into(), [1, 1, 5, 5]).unwrap(), slice);
    meta.write(&recovered_path).unwrap();
    assert!(sync(&mut world, &mut renderer, &mut assets));
    let recovered = read(&world);
    assert!(recovered.version > last_version);
    assert_samples(&recovered, SpriteFilterMode::Linear);
    assert_samples(&scatter, SpriteFilterMode::Nearest);

    world.entity_mut(entity).insert(UiMask::default());
    assert!(sync(&mut world, &mut renderer, &mut assets));
    assert_eq!(world.resource::<CanvasMaskAssets>().sprite(image.sprite_guid, &image.sprite_path, image.sprite_slice_id), Some(recovered.backing));
    assert_eq!(read(&world).version, recovered.version);
    world.get_mut::<UiImage>(entity).unwrap().draw_mode = SpriteDrawMode::Filled;
    assert!(sync(&mut world, &mut renderer, &mut assets));
    assert!(matches!(CanvasMaskAssets::image_alpha(&world, &image), Err(CanvasImageAlphaUnavailable::Unpublished)));
    assert!(world.resource::<CanvasMaskAssets>().sprite(image.sprite_guid, &image.sprite_path, image.sprite_slice_id).is_some());
}
