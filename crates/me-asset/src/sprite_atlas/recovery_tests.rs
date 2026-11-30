//! Atlas publishing failure and stale work recovery with real project files.

use super::{tests::Fixture, *};
use crate::SpriteImportSettings;

#[test]
fn sprite_atlas_recovery_stale_work_cannot_publish_and_pack_is_exclusive() {
    let fixture = Fixture::new();
    let relative = "assets/Sprites/Source.png";
    let source = fixture.0.join(relative);
    let mut image = image::RgbaImage::from_pixel(24, 24, image::Rgba([34, 56, 78, 255]));
    let key = fixture.sprite(relative, 7, &image, SpriteImportSettings::default());
    let author = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: key.guid, path: relative.into(), slice_id: 0 }], ..Default::default() };
    let guid = fixture.atlas("assets/Pack.spriteatlas.ron", &author);
    let published = bake_sprite_atlases(&fixture.0, false).unwrap();
    let catalog = fixture.catalog();
    let page = catalog.page_path(&published[0], 0).unwrap();
    let index = SpriteAtlasCatalog::index_path(&fixture.0);
    let before = [&index, &page].map(|path| std::fs::read(path).unwrap());
    let count = || std::fs::read_dir(fixture.0.join(CACHE_PATH).join("generations")).unwrap().count();
    assert_eq!(count(), 1);

    image.put_pixel(0, 0, image::Rgba([111, 22, 33, 255]));
    image.save(&source).unwrap();
    let error = bake(&fixture.0, false, || {
        assert!(bake_sprite_atlases(&fixture.0, false).unwrap_err().to_string().contains("publication is busy"));
        image.put_pixel(0, 0, image::Rgba([41, 2, 3, 255]));
        image.save(&source).unwrap();
    }).unwrap_err().to_string();
    assert!(error.contains("Out of date") && error.contains("Previous catalog retained"));
    assert_eq!([&index, &page].map(|path| std::fs::read(path).unwrap()), before);
    assert_eq!(count(), 1);
    let stale = fixture.catalog();
    assert!(stale.stale_reason(guid).unwrap().contains("stale"));
    assert!(stale.load_page(stale.manifest(guid).unwrap(), 0).is_ok());

    let current = bake_sprite_atlases(&fixture.0, false).unwrap();
    let after = std::fs::read(&index).unwrap();
    assert_ne!(after, before[0]);
    assert_ne!(current[0].content_key, published[0].content_key);
    assert_eq!(bake_sprite_atlases(&fixture.0, false).unwrap(), current);
    assert_eq!(std::fs::read(&index).unwrap(), after);
    assert_eq!(count(), 2);
    println!("A3 stale task: competing publisher rejected, prior catalog/page byte-identical, staging removed, warm retry reused one successful generation");
}

#[test]
fn sprite_atlas_recovery_size_and_page_limits_are_read_only() {
    let fixture = Fixture::new();
    let relative = "assets/Sprites/Source.png";
    let mut settings = SpriteImportSettings { mode: SpriteMode::Multiple, ..Default::default() };
    for id in 1..=65 { settings.add_slice(format!("Slice {id}"), [0, 0, 2044, 2044]).unwrap(); }
    let key = fixture.sprite(relative, 7, &image::RgbaImage::new(2044, 2044), settings);
    let author = SpriteAtlas { entries: (1..=65).map(|slice_id| SpriteAtlasEntry::Sprite { guid: key.guid, path: relative.into(), slice_id }).collect(), ..Default::default() };
    let file = "assets/Pack.spriteatlas.ron";
    fixture.atlas(file, &SpriteAtlas::default());
    let path = fixture.0.join(file);
    let original = std::fs::read(&path).unwrap();

    let mut oversized = author.clone();
    oversized.padding_px = 3;
    assert!(validate_atlas_draft(&fixture.0, &path, &oversized, true).unwrap_err().to_string().contains("exceeds maximum 2048×2048 px"));
    assert!(validate_atlas_draft(&fixture.0, &path, &author, true).unwrap_err().to_string().contains("64-page limit"));
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert!(!SpriteAtlasCatalog::index_path(&fixture.0).exists());
    println!("A3 limits: oversize entry and page 65 rejected without author/catalog writes");
}

#[cfg(windows)]
#[test]
fn sprite_atlas_recovery_locked_index_preserves_published_files() {
    use std::os::windows::fs::OpenOptionsExt;
    let fixture = Fixture::new();
    let relative = "assets/Sprites/Source.png";
    let source = fixture.0.join(relative);
    let mut image = image::RgbaImage::from_pixel(16, 16, image::Rgba([5, 12, 93, 255]));
    let key = fixture.sprite(relative, 7, &image, SpriteImportSettings::default());
    let author = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: key.guid, path: relative.into(), slice_id: 0 }], ..Default::default() };
    let author_path = "assets/Pack.spriteatlas.ron";
    fixture.atlas(author_path, &author);
    let published = bake_sprite_atlases(&fixture.0, false).unwrap();
    let catalog = fixture.catalog();
    let page = catalog.page_path(&published[0], 0).unwrap();
    let index = SpriteAtlasCatalog::index_path(&fixture.0);
    let author_path = fixture.0.join(author_path);
    let sidecar_path = AssetMeta::sidecar_path(&author_path);
    let files = [&index, &page, &author_path, &sidecar_path];
    let before = files.map(|path| std::fs::read(path).unwrap());

    image.put_pixel(0, 0, image::Rgba([45, 88, 22, 255]));
    image.save(&source).unwrap();
    const FILE_SHARE_READ: u32 = 1;
    let locked = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&index).unwrap();
    let error = bake_sprite_atlases(&fixture.0, false).unwrap_err().to_string();
    assert!(error.contains("Publish atlas index"), "{error}");
    drop(locked);
    assert_eq!(files.map(|path| std::fs::read(path).unwrap()), before);
    assert_eq!(std::fs::read_dir(fixture.0.join(CACHE_PATH).join("generations")).unwrap().count(), 1);

    let fixed = bake_sprite_atlases(&fixture.0, false).unwrap();
    assert_ne!(fixed[0].content_key, published[0].content_key);
    println!("A3 index write fault: Publish atlas index reported, discarded unpublished generation, 4 files byte-identical; retry succeeded");
}
