use super::*;
use image::{Rgba, RgbaImage};
use me_asset::{AssetMeta, ImporterKind, SpriteAtlas, SpriteAtlasEntry, SpriteFilterMode, SpriteMode, bake_sprite_atlases};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, QuadFilter};
use std::fs;

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        let nonce = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
        let path = root.join(format!("sprite-alpha-{}-{nonce}", std::process::id()));
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn staging_observes_each_texture_once_then_resumes_live_checks() {
    let project = Project::new();
    let base = project.0.join("assets");
    let a = base.join("a.png");
    let b = base.join("b.png");
    let meta = me_asset::AssetMeta::sidecar_path(&a);
    fs::write(&a, b"a").unwrap();
    fs::write(&b, b"bb").unwrap();
    let mut resident = ResidentTextures { staged_stamps: Some(HashMap::new()), ..Default::default() };
    let first = resident.texture_stamp(&a);
    assert!(first.0.is_some() && first.1.is_none());
    fs::write(&a, b"longer").unwrap();
    fs::write(&meta, b"edited").unwrap();
    assert_ne!(resident.texture_stamp(&b).0, first.0);
    assert_eq!(resident.dimension_stamp(&a), first.0);
    assert_eq!(resident.texture_stamp(&a), first);
    assert_eq!(resident.staged_stamps.as_ref().unwrap().len(), 2);
    resident.staged_stamps = None;
    assert_ne!(resident.dimension_stamp(&a), first.0);
    assert!(resident.texture_stamp(&a).1.is_some());
}

fn slice_alpha(loaded: &LoadedSpriteAlpha) -> Vec<u8> {
    let texture = loaded.sprite.texture;
    let [x, y, w, h] = texture.rect_px.map(|v| v as usize);
    let [width, height] = texture.texture_size.map(|v| v as usize);
    assert_eq!(loaded.alpha.len(), width * height);
    (y..y + h).flat_map(|row| &loaded.alpha[row * width + x..row * width + x + w]).copied().collect()
}

#[test]
fn sprite_alpha_follows_source_atlas_and_fallback_bindings() {
    let project = Project::new();
    let root = &project.0;
    let path = "assets/sheet.png";
    let image = root.join(path);
    let old_alpha = [255, 0, 13, 255, 255, 12, 254, 255];
    RgbaImage::from_fn(4, 2, |x, y| Rgba([255, 0, 255, old_alpha[(y * 4 + x) as usize]])).save(&image).unwrap();
    let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.filter_mode = SpriteFilterMode::Nearest;
    let id = meta.sprite.add_slice("Mask".into(), [1, 0, 2, 2]).unwrap();
    let neighbor = meta.sprite.add_slice("Neighbor".into(), [3, 0, 1, 2]).unwrap();
    meta.write(&image).unwrap();
    let reference = SpriteReference { guid: Some(meta.guid), path: path.into(), slice_id: id };

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 4, 4);
    let mut renderer = SceneRenderer::new(gpu, target.format);
    let mut assets = SpriteAssets::open(root).unwrap();
    let source = assets.resolve_with_alpha(&mut renderer, &reference).unwrap();
    assert!(matches!(source.sampling, SpriteSampling::Source { .. }));
    assert_eq!(&*source.alpha, &old_alpha);
    assert_eq!(source.sprite.texture.rect_px, [1, 0, 2, 2]);
    assert_eq!(source.sprite.texture.filter, QuadFilter::Nearest);
    assert_eq!(slice_alpha(&source), [0, 13, 12, 254]);
    let invalid = SpriteReference { slice_id: 9999, ..reference.clone() };
    assert!(assets.resolve_with_alpha(&mut renderer, &invalid).err().unwrap().contains("missing slice ID 9999"));

    let atlas_path = "assets/masks.spriteatlas.ron";
    let atlas = root.join(atlas_path);
    let entries = [id, neighbor].map(|slice_id| SpriteAtlasEntry::Sprite { guid: meta.guid, path: path.into(), slice_id }).to_vec();
    SpriteAtlas { entries, ..Default::default() }.write(&atlas).unwrap();
    AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas).write(&atlas).unwrap();
    bake_sprite_atlases(root, false).unwrap();
    assets.refresh().unwrap();
    let packed = assets.resolve_with_alpha(&mut renderer, &reference).unwrap();
    let SpriteSampling::Atlas(page) = &packed.sampling else { panic!("expected atlas binding"); };
    let neighbor = assets.resolve_with_alpha(&mut renderer, &SpriteReference { slice_id: neighbor, ..reference.clone() }).unwrap();
    assert!(Arc::ptr_eq(&packed.alpha, &neighbor.alpha));
    assert_eq!(slice_alpha(&packed), [0, 13, 12, 254]);
    assert_eq!(slice_alpha(&neighbor), [255, 255]);
    assert_eq!(packed.sprite.texture.filter, QuadFilter::Nearest);
    assert!(assets.resolve_with_alpha(&mut renderer, &invalid).is_err());

    let page_path = assets.atlas.page_path(assets.atlas.manifest(page.guid).unwrap(), page.page).unwrap();
    fs::remove_file(page_path).unwrap();
    assert!(assets.atlas_pages_changed());
    assets.refresh().unwrap();
    let fallback = assets.resolve_with_alpha(&mut renderer, &reference).unwrap();
    assert!(matches!(&fallback.sampling, SpriteSampling::SourceFallback { atlas, .. } if atlas == page));
    assert!(Arc::ptr_eq(&source.alpha, &fallback.alpha));
    assert_eq!(fallback.sprite.texture, source.sprite.texture);

    RgbaImage::from_fn(5, 3, |x, y| Rgba([0, 255, 0, (41 + 7 * x + 13 * y) as u8])).save(&image).unwrap();
    let updated = assets.resolve_with_alpha(&mut renderer, &reference).unwrap();
    assert!(matches!(updated.sampling, SpriteSampling::SourceFallback { .. }));
    assert_eq!(updated.sprite.texture.texture_size, [5, 3]);
    assert_eq!(slice_alpha(&updated), [48, 55, 61, 68]);
    assert_eq!(slice_alpha(&source), [0, 13, 12, 254]);

    meta.sprite.filter_mode = SpriteFilterMode::Linear;
    meta.write(&image).unwrap();
    bake_sprite_atlases(root, true).unwrap();
    assets.refresh().unwrap();
    let rebaked = assets.resolve_with_alpha(&mut renderer, &reference).unwrap();
    assert!(matches!(&rebaked.sampling, SpriteSampling::Atlas(current) if current.generation != page.generation));
    assert!(!Arc::ptr_eq(&packed.alpha, &rebaked.alpha));
    assert_eq!(rebaked.sprite.texture.filter, QuadFilter::Linear);
    assert_eq!(slice_alpha(&rebaked), [48, 55, 61, 68]);
    assert_eq!(slice_alpha(&packed), [0, 13, 12, 254]);
}

#[test]
fn world_mask_stable_slice_republishes_and_recovers() {
    let project = Project::new();
    let root = &project.0;
    let path = "assets/mask.png";
    let image = root.join(path);
    RgbaImage::from_fn(4, 2, |x, _| Rgba([255, 255, 255, if x == 1 { 255 } else { 0 }])).save(&image).unwrap();
    let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.srgb = false;
    let id = meta.sprite.add_slice("Mask".into(), [1, 0, 2, 2]).unwrap();
    meta.write(&image).unwrap();
    let reference = SpriteReference { guid: Some(meta.guid), path: "assets/old-name.png".into(), slice_id: id };
    let alias = SpriteReference { path: String::new(), ..reference.clone() };
    let other_path = "assets/other.png";
    RgbaImage::from_pixel(2, 2, Rgba([255; 4])).save(root.join(other_path)).unwrap();
    let other_meta = AssetMeta::for_path(other_path, ImporterKind::Sprite);
    other_meta.write(&root.join(other_path)).unwrap();
    let other = SpriteReference { guid: Some(other_meta.guid), path: other_path.into(), slice_id: 0 };
    let atlas_path = "assets/masks.spriteatlas.ron";
    let atlas_file = root.join(atlas_path);
    let atlas_meta = AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas);
    atlas_meta.write(&atlas_file).unwrap();
    let entry = |reference: &SpriteReference, path: &str| SpriteAtlasEntry::Sprite {
        guid: reference.guid.unwrap(), path: path.into(), slice_id: reference.slice_id,
    };
    let mut atlas = SpriteAtlas { entries: vec![entry(&reference, path)], ..Default::default() };
    atlas.write(&atlas_file).unwrap();
    bake_sprite_atlases(root, false).unwrap();

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut state = SpriteMaskAssets::default();
    let mut assets = None;
    let mut warnings = Vec::new();
    let mut published = HashMap::new();
    let mut sync = |state: &mut SpriteMaskAssets, warnings: &mut Vec<String>, published: &mut HashMap<SpriteReference, LoadedSpriteAlpha>| {
        state.sync(root, &mut renderer, &mut assets, [reference.clone(), alias.clone(), other.clone()], |_, key, binding| {
            if let Some(binding) = binding { published.insert(key.clone(), binding); }
            else { published.remove(key); }
            None
        }, |warning| warnings.push(warning));
    };
    let packed = |sample: &SpriteMaskSample, page| assert!(matches!(&sample.sampling, SpriteSampling::Atlas(binding) if binding.page == page));
    sync(&mut state, &mut warnings, &mut published);
    let first = state.get(&reference).unwrap().clone();
    packed(&first, 0);
    sync(&mut state, &mut warnings, &mut published);
    assert_eq!(state.get(&reference).unwrap().generation, first.generation);

    atlas.entries.push(entry(&other, other_path));
    atlas.write(&atlas_file).unwrap();
    bake_sprite_atlases(root, false).unwrap();
    sync(&mut state, &mut warnings, &mut published);
    let moved = state.get(&reference).unwrap().clone();
    packed(&moved, 1); // sRGB pages pack before linear pages.
    assert_eq!(moved.sprite.key, first.sprite.key);
    assert!(moved.generation > first.generation);
    assert_eq!(slice_alpha(&published[&reference]), [255, 0, 255, 0]);

    let index = SpriteAssetIndex::scan(root).unwrap();
    let catalog = SpriteAtlasCatalog::open(root, &index).unwrap();
    let page = catalog.page_path(catalog.manifest(atlas_meta.guid).unwrap(), 1).unwrap();
    let bytes = fs::read(&page).unwrap();
    fs::remove_file(&page).unwrap();
    sync(&mut state, &mut warnings, &mut published);
    let fallback = state.get(&reference).unwrap().clone();
    assert!(matches!(&fallback.sampling, SpriteSampling::SourceFallback { atlas, .. } if atlas.page == 1));
    assert_eq!(fallback.sprite.texture.rect_px, [1, 0, 2, 2]);
    assert!(fallback.generation > moved.generation);
    assert!(state.get(&other).is_some());
    assert_eq!(slice_alpha(&published[&reference]), [255, 0, 255, 0]);

    let original = meta.clone();
    meta.sprite.slices.clear();
    meta.write(&image).unwrap();
    for _ in 0..2 {
        sync(&mut state, &mut warnings, &mut published);
        assert!(state.get(&reference).is_none() && state.get(&alias).is_none());
        assert!(state.missing(&reference).unwrap().contains(&format!("missing slice ID {id}")));
        assert!(state.get(&other).is_some());
        assert!(!published.contains_key(&reference) && !published.contains_key(&alias) && published.contains_key(&other));
    }
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    original.write(&image).unwrap();
    fs::write(&page, bytes).unwrap();
    sync(&mut state, &mut warnings, &mut published);
    let recovered = state.get(&reference).unwrap();
    packed(recovered, 1);
    assert_eq!(recovered.sprite.key, first.sprite.key);
    assert!(recovered.generation > fallback.generation && state.missing(&reference).is_none());
    assert_eq!(slice_alpha(&published[&reference]), [255, 0, 255, 0]);
}

#[test]
fn canvas_inline_sprite_tracks_atlas_pages_fallback_and_stable_identity() {
    let project = Project::new();
    let root = &project.0;
    let path = "assets/inline.png";
    let image = root.join(path);
    RgbaImage::from_pixel(4, 2, Rgba([0, 224, 255, 255])).save(&image).unwrap();
    let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.srgb = false;
    meta.sprite.filter_mode = SpriteFilterMode::Nearest;
    let id = meta.sprite.add_slice("Coin".into(), [1, 0, 2, 2]).unwrap();
    meta.sprite.add_slice("Other".into(), [3, 0, 1, 2]).unwrap();
    meta.write(&image).unwrap();
    let reference = SpriteReference { guid: Some(meta.guid), path: path.into(), slice_id: id };

    let atlas_rel = "assets/inline.spriteatlas.ron";
    let atlas_path = root.join(atlas_rel);
    let mut atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: meta.guid, path: path.into(), slice_id: id }], ..Default::default() };
    atlas.write(&atlas_path).unwrap();
    let atlas_meta = AssetMeta::for_path(atlas_rel, ImporterKind::SpriteAtlas);
    atlas_meta.write(&atlas_path).unwrap();
    bake_sprite_atlases(root, false).unwrap();

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 4, 4);
    let mut renderer = SceneRenderer::new(gpu, target.format);
    let mut assets = SpriteAssets::open(root).unwrap();
    let mut sample = |assets: &mut SpriteAssets| assets.resolve_inline_sprite(&mut renderer, &reference);
    let initial = sample(&mut assets);
    let InlineSpriteState::Ready { sampling: SpriteSampling::Atlas(first), .. } = &initial.state else { panic!("{initial:?}"); };
    assert_eq!((first.guid, first.page), (atlas_meta.guid, 0));
    assets.refresh().unwrap();
    assert_eq!(sample(&mut assets), initial);

    let neighbor = "assets/srgb.png";
    let neighbor_path = root.join(neighbor);
    RgbaImage::from_pixel(2, 2, Rgba([255, 0, 0, 255])).save(&neighbor_path).unwrap();
    let neighbor_meta = AssetMeta::for_path(neighbor, ImporterKind::Sprite);
    neighbor_meta.write(&neighbor_path).unwrap();
    atlas.entries.push(SpriteAtlasEntry::Sprite { guid: neighbor_meta.guid, path: neighbor.into(), slice_id: 0 });
    atlas.write(&atlas_path).unwrap();
    bake_sprite_atlases(root, false).unwrap();
    assert!(assets.inline_sprite_sources_changed());
    assets.refresh().unwrap();
    let repacked = sample(&mut assets);
    let InlineSpriteState::Ready { sprite, sampling: SpriteSampling::Atlas(page) } = &repacked.state else { panic!("{repacked:?}"); };
    assert_eq!((sprite.key.guid, sprite.key.slice_id, page.guid, page.page), (meta.guid, id, first.guid, 1));
    assert_eq!(sprite.texture.rect_px, assets.atlas.lookup(sprite.key).unwrap().1.content_rect_px);
    assert_ne!(page.generation, first.generation);
    assert!(repacked.generation > initial.generation);

    let page_path = assets.atlas.page_path(assets.atlas.manifest(page.guid).unwrap(), page.page).unwrap();
    let page_bytes = fs::read(&page_path).unwrap();
    fs::remove_file(&page_path).unwrap();
    assert!(assets.inline_sprite_sources_changed());
    assets.refresh().unwrap();
    let fallback = sample(&mut assets);
    assert!(matches!(&fallback.state, InlineSpriteState::Ready { sprite, sampling: SpriteSampling::SourceFallback { atlas, .. } }
        if atlas == page && sprite.texture.rect_px == [1, 0, 2, 2] && sprite.texture.filter == QuadFilter::Nearest));
    assert!(fallback.generation > repacked.generation);
    assert_eq!(sample(&mut assets), fallback);

    let mut without_slice = meta.clone();
    without_slice.sprite.slices.retain(|slice| slice.id != id);
    without_slice.write(&image).unwrap();
    assert!(assets.inline_sprite_sources_changed());
    assets.refresh().unwrap();
    let missing = sample(&mut assets);
    assert!(matches!(&missing.state, InlineSpriteState::Missing { reason } if reason.contains("missing slice ID")));
    assert!(missing.generation > fallback.generation);

    meta.write(&image).unwrap();
    assets.refresh().unwrap();
    let source_restored = sample(&mut assets);
    assert!(matches!(source_restored.state, InlineSpriteState::Ready { sprite, sampling: SpriteSampling::SourceFallback { .. } } if sprite.key.slice_id == id));
    assert!(source_restored.generation > missing.generation);
    fs::write(&page_path, page_bytes).unwrap();
    assets.refresh().unwrap();
    let restored = sample(&mut assets);
    assert!(matches!(&restored.state, InlineSpriteState::Ready { sprite, sampling: SpriteSampling::Atlas(atlas) } if atlas == page && sprite.key == SpriteKey { guid: meta.guid, slice_id: id }));
    assert!(restored.generation > source_restored.generation);

    let moved = root.join("assets/moved.png");
    fs::copy(&image, &moved).unwrap();
    meta.write(&moved).unwrap();
    let mut replacement = meta.clone();
    replacement.guid = AssetGuid::from_hash(b"replacement asset");
    replacement.write(&image).unwrap();
    assets.refresh().unwrap();
    assert!(matches!(sample(&mut assets).state, InlineSpriteState::Ready { sprite, .. } if sprite.key.guid == meta.guid));
    fs::remove_file(AssetMeta::sidecar_path(&moved)).unwrap();
    fs::remove_file(moved).unwrap();
    assert!(assets.inline_sprite_sources_changed());
    assets.refresh().unwrap();
    assert!(matches!(sample(&mut assets).state, InlineSpriteState::Missing { reason } if reason.contains("identity conflict")));
}
