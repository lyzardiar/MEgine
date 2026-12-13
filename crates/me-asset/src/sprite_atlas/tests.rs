use super::*;
use crate::{SpriteImportSettings, SpriteSlice};

pub(super) struct Fixture(pub(super) PathBuf);

impl Fixture {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("me-sprite-atlas-{}", crate::file::unique_name()));
        std::fs::create_dir_all(path.join("assets/Sprites")).unwrap();
        Self(path)
    }

    pub(super) fn sprite(&self, file: &str, id: u8, image: &image::RgbaImage, sprite: SpriteImportSettings) -> SpriteKey {
        let path = self.0.join(file);
        image.save(&path).unwrap();
        let mut meta = AssetMeta::for_path(file, ImporterKind::Sprite);
        meta.guid = AssetGuid::from_bytes([id; 16]);
        meta.sprite = sprite;
        meta.write(&path).unwrap();
        SpriteKey { guid: meta.guid, slice_id: 0 }
    }

    pub(super) fn atlas(&self, filename: &str, atlas: &SpriteAtlas) -> AssetGuid {
        let meta = AssetMeta::for_path(filename, ImporterKind::SpriteAtlas);
        let file = self.0.join(filename);
        atlas.write(&file).unwrap();
        meta.write(&file).unwrap();
        meta.guid
    }

    pub(super) fn catalog(&self) -> SpriteAtlasCatalog {
        SpriteAtlasCatalog::open(&self.0, &SpriteAssetIndex::scan(&self.0).unwrap()).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn small_sprite() -> image::RgbaImage {
    image::RgbaImage::from_fn(20, 15, |x, y| image::Rgba([x as u8, y as u8, 90, (x + y) as u8]))
}

fn page_pixel(page: &CookedTexture, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * page.width + x) * 4) as usize;
    page.data[at..at + 4].try_into().unwrap()
}

#[test]
fn clean_and_warm_pages_are_deterministic_and_extrude_rgba() {
    let fixture = Fixture::new();
    let large = image::RgbaImage::from_pixel(1536, 1536, image::Rgba([45, 85, 145, 72]));
    let a = fixture.sprite("assets/Sprites/A.png", 1, &large, SpriteImportSettings::default());
    let b = fixture.sprite("assets/Sprites/B.png", 2, &large, SpriteImportSettings::default());
    let c = fixture.sprite("assets/Sprites/C.png", 3, &small_sprite(), SpriteImportSettings {
        mode: SpriteMode::Multiple, filter_mode: SpriteFilterMode::Nearest, next_slice_id: 4,
        slices: vec![SpriteSlice { id: 3, name: "Panel".into(), rect_px: [3, 2, 16, 12], pivot: None, border: Some([2.0, 3.0, 4.0, 1.0]) }],
        ..Default::default()
    });
    let c = SpriteKey { slice_id: 3, ..c };
    let linear = fixture.sprite("assets/Sprites/Linear.png", 4, &small_sprite(), SpriteImportSettings { srgb: false, ..Default::default() });
    let atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Folder { path: "assets/Sprites".into() }, SpriteAtlasEntry::Sprite { guid: a.guid, path: "assets/Sprites/A.png".into(), slice_id: 0 }], ..Default::default() };
    let atlas_guid = fixture.atlas("assets/Pages.spriteatlas.ron", &atlas);
    let manifests = bake_sprite_atlases(&fixture.0, true).unwrap();
    let index_path = SpriteAtlasCatalog::index_path(&fixture.0);
    let first_index = std::fs::read(&index_path).unwrap();
    assert_eq!(manifests, bake_sprite_atlases(&fixture.0, false).unwrap());
    assert_eq!(manifests, bake_sprite_atlases(&fixture.0, true).unwrap());
    assert_eq!(std::fs::read(&index_path).unwrap(), first_index);

    let catalog = fixture.catalog();
    assert!(catalog.is_current(atlas_guid));
    let manifest = catalog.manifest(atlas_guid).unwrap();
    assert_eq!(manifest.pages.len(), 3);
    assert_eq!(manifest.pages.iter().map(|page| page.srgb).collect::<Vec<_>>(), vec![true, true, false]);
    for (key, page_index) in [(a, 0), (b, 1), (c, 0), (linear, 2)] {
        assert_eq!(catalog.lookup(key).unwrap().1.page_index, page_index);
    }
    let (_, region) = catalog.lookup(c).unwrap();
    let [x, y, w, h] = region.content_rect_px;
    let page = catalog.load_page(manifest, 0).unwrap();
    assert_eq!(page_pixel(&page, x - 2, y - 2), small_sprite().get_pixel(3, 2).0);
    assert_eq!(page_pixel(&page, x + w + 1, y + h + 1), small_sprite().get_pixel(18, 13).0);
    assert_eq!(page_pixel(&page, x + 7, y + 5), small_sprite().get_pixel(10, 7).0);
    assert_eq!(catalog.load_page(manifest, 2).unwrap().format, CookedTextureFormat::Rgba8Unorm);

    std::fs::remove_file(catalog.page_path(manifest, 1).unwrap()).unwrap();
    assert!(catalog.load_page(manifest, 1).is_err());
    assert!(catalog.load_page(manifest, 0).is_ok());
    assert_eq!(bake_sprite_atlases(&fixture.0, false).unwrap(), manifests);
    let repaired = fixture.catalog();
    assert!(repaired.load_page(repaired.manifest(atlas_guid).unwrap(), 1).is_ok());
}

#[test]
fn stable_identity_moves_and_failed_cooks_keep_last_publication() {
    let fixture = Fixture::new();
    let name = "assets/Sprites/C.png";
    let mut settings = SpriteImportSettings { mode: SpriteMode::Multiple, ..Default::default() };
    let id = settings.add_slice("Full".into(), [2, 2, 7, 9]).unwrap();
    let key = SpriteKey { slice_id: id, ..fixture.sprite(name, 3, &small_sprite(), settings) };
    let authored = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: key.guid, slice_id: key.slice_id, path: name.into() }], ..Default::default() };
    let atlas_guid = fixture.atlas("assets/First.spriteatlas.ron", &authored);
    let original = bake_sprite_atlases(&fixture.0, false).unwrap();
    let index_path = SpriteAtlasCatalog::index_path(&fixture.0);
    let published = std::fs::read(&index_path).unwrap();

    let old = fixture.0.join(name);
    let moved = fixture.0.join("assets/Sprites/Moved.png");
    std::fs::rename(&old, &moved).unwrap();
    std::fs::rename(AssetMeta::sidecar_path(&old), AssetMeta::sidecar_path(&moved)).unwrap();
    assert_eq!(bake_sprite_atlases(&fixture.0, false).unwrap(), original);
    let other = fixture.sprite(name, 4, &small_sprite(), SpriteImportSettings::default());
    let source = SpriteAssetIndex::scan(&fixture.0).unwrap();
    assert_eq!(source.resolve(Some(key.guid), name).unwrap().path, moved);
    assert_eq!(source.resolve(None, name).unwrap().meta.guid, other.guid);
    assert!(source.resolve(Some(AssetGuid::from_bytes([9; 16])), name).unwrap_err().to_string().contains("identity conflict"));
    assert!(source.resolve(Some(key.guid), "assets/../outside.png").is_err());

    let extra = fixture.atlas("assets/Conflict.spriteatlas.ron", &authored);
    let failure = bake_sprite_atlases(&fixture.0, true).unwrap_err().to_string();
    assert!(failure.contains(&atlas_guid.to_string()) && failure.contains(&extra.to_string()) && failure.contains(&key.guid.to_string()));
    assert_eq!(published, std::fs::read(&index_path).unwrap());
    let conflict = fixture.0.join("assets/Conflict.spriteatlas.ron");
    std::fs::remove_file(&conflict).unwrap();
    std::fs::remove_file(AssetMeta::sidecar_path(&conflict)).unwrap();

    let mut image = small_sprite();
    image.put_pixel(2, 2, image::Rgba([255, 9, 0, 1]));
    image.save(&moved).unwrap();
    let stale = fixture.catalog();
    assert!(!stale.is_current(atlas_guid));
    assert!(stale.lookup(key).is_none());
    assert!(stale.warnings().iter().any(|warning| warning.contains("stale")));
    let previous = stale.manifest(atlas_guid).unwrap();
    assert!(stale.load_page(previous, 0).is_ok());
    assert_ne!(bake_sprite_atlases(&fixture.0, false).unwrap()[0].content_key, original[0].content_key);

    let new_index = std::fs::read(&index_path).unwrap();
    let mut meta = AssetMeta::read(&moved, "assets/Sprites/Moved.png", ImporterKind::Sprite).unwrap();
    meta.sprite.slices[0].rect_px = [20, 0, 1, 1];
    meta.write(&moved).unwrap();
    assert!(bake_sprite_atlases(&fixture.0, true).unwrap_err().to_string().contains("outside source"));
    assert_eq!(std::fs::read(index_path).unwrap(), new_index);
}


#[test]
fn tga_atlas_preserves_rgba_and_derived_normal_slices_after_failed_rebake() {
    let fixture = Fixture::new();
    let albedo_path = "assets/Sprites/Albedo.TGA";
    let normal_path = "assets/Sprites/Normal.tga";
    let albedo_pixels = small_sprite();
    let normal_pixels = image::RgbaImage::from_fn(20, 15, |x, y| image::Rgba([128 + x as u8, 128 + y as u8, 239, 173]));
    let normal = fixture.sprite(normal_path, 8, &normal_pixels, SpriteImportSettings { srgb: false, ..Default::default() });
    let mut settings = SpriteImportSettings {
        mode: SpriteMode::Multiple,
        normal_map_guid: Some(normal.guid),
        normal_map_path: normal_path.into(),
        ..Default::default()
    };
    let slice_id = settings.add_slice("Crop".into(), [3, 4, 5, 6]).unwrap();
    let albedo = SpriteKey { slice_id, ..fixture.sprite(albedo_path, 9, &albedo_pixels, settings) };
    let authored = SpriteAtlas { entries: vec![SpriteAtlasEntry::Folder { path: "assets/Sprites".into() }], ..Default::default() };
    fixture.atlas("assets/Tga.spriteatlas.ron", &authored);

    let path = fixture.0.join(albedo_path);
    let bytes = std::fs::read(&path).unwrap();
    assert!(image::guess_format(&bytes).is_err());
    let manifests = bake_sprite_atlases(&fixture.0, false).unwrap();
    assert_eq!(bake_sprite_atlases(&fixture.0, false).unwrap(), manifests);
    let catalog = fixture.catalog();
    let sprites = SpriteAssetIndex::scan(&fixture.0).unwrap();
    let pair = sprites.resolve_normal_pair(albedo).unwrap().unwrap();
    assert_eq!(pair.atlas_key(), Some(SpriteKey { slice_id, ..normal }));
    for (key, expected, format) in [
        (albedo, &albedo_pixels, CookedTextureFormat::Rgba8Srgb),
        (pair.atlas_key().unwrap(), &normal_pixels, CookedTextureFormat::Rgba8Unorm),
    ] {
        let (manifest, entry) = catalog.lookup(key).unwrap();
        let [x, y, w, h] = entry.content_rect_px;
        assert_eq!([w, h], [5, 6]);
        let page = catalog.load_page(manifest, entry.page_index).unwrap();
        assert_eq!(page.format, format);
        assert_eq!(page_pixel(&page, x - 1, y - 1), expected.get_pixel(3, 4).0);
        assert_eq!(page_pixel(&page, x + w - 1, y + h - 1), expected.get_pixel(7, 9).0);
    }

    let index = SpriteAtlasCatalog::index_path(&fixture.0);
    let published = std::fs::read(&index).unwrap();
    std::fs::write(&path, &bytes[..18]).unwrap();
    let error = bake_sprite_atlases(&fixture.0, false).unwrap_err().to_string();
    assert!(error.contains(albedo_path), "{error}");
    assert_eq!(std::fs::read(index).unwrap(), published);
    let (manifest, entry) = catalog.lookup(albedo).unwrap();
    assert!(catalog.load_page(manifest, entry.page_index).is_ok());
}
