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
