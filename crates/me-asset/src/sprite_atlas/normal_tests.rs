use super::{tests::Fixture, *};
use crate::{CookCache, SpriteImportSettings, SpriteNormalIssue, SpriteNormalMissingReason, TileAsset, cook_sprite};

const ALBEDO: &str = "assets/Albedo.png";
const NORMAL: &str = "assets/Sprites/Normal.png";

fn image() -> image::RgbaImage {
    image::RgbaImage::from_fn(20, 15, |x, y| image::Rgba([x as u8, y as u8, 231, (x + y) as u8]))
}

fn folder_atlas() -> SpriteAtlas {
    SpriteAtlas { entries: vec![SpriteAtlasEntry::Folder { path: "assets/Sprites".into() }], ..Default::default() }
}

fn write_normal(fixture: &Fixture) -> SpriteKey {
    fixture.sprite(NORMAL, 11, &image(), SpriteImportSettings { srgb: false, ..Default::default() })
}

fn paired(normal: SpriteKey) -> SpriteImportSettings {
    SpriteImportSettings { normal_map_guid: Some(normal.guid), normal_map_path: NORMAL.into(), ..Default::default() }
}

fn multiple(normal: SpriteKey) -> SpriteImportSettings {
    let mut settings = SpriteImportSettings { mode: SpriteMode::Multiple, filter_mode: SpriteFilterMode::Nearest, pixels_per_unit: 32.0, ..paired(normal) };
    settings.add_slice("Upper".into(), [3, 2, 7, 6]).unwrap();
    settings.add_slice("Lower".into(), [1, 7, 11, 4]).unwrap();
    settings.slices[0].pivot = Some([0.25, 0.75]);
    settings.slices[0].border = Some([1.0; 4]);
    settings
}

fn edit_meta(fixture: &Fixture, relative: &str, edit: impl FnOnce(&mut AssetMeta)) {
    let path = fixture.0.join(relative);
    let mut meta = AssetMeta::read(&path, relative, ImporterKind::Sprite).unwrap();
    edit(&mut meta);
    meta.write(&path).unwrap();
}

fn index(fixture: &Fixture) -> SpriteAssetIndex { SpriteAssetIndex::scan(&fixture.0).unwrap() }

#[test]
fn sprite_normal_legacy_sidecar_and_tile_keep_serialized_defaults() {
    let fixture = Fixture::new();
    let albedo = fixture.sprite(ALBEDO, 12, &image(), SpriteImportSettings::default());
    let guid = ron::to_string(&albedo.guid).unwrap();
    let sidecar = format!("(schema_version:2,guid:{guid},importer:Sprite,texture:(srgb:true,normal_map:false,generate_mips:true,max_size:4096),sprite:(pixels_per_unit:32.0,pivot:(0.5,0.5),border:(0.0,0.0,0.0,0.0),filter_mode:Nearest,srgb:true,mode:Single,next_slice_id:1,slices:[]))");
    let meta: AssetMeta = ron::from_str(&sidecar).unwrap();
    assert!(meta.sprite.is_normal_unpaired());
    assert_eq!(ron::to_string(&meta).unwrap(), sidecar);
    let old_tile = format!("(version:1,sprite_guid:{guid},sprite_slice_id:0,sprite_path:\"{ALBEDO}\",tint:(1.0,1.0,1.0,1.0),collision:r#None)");
    let mut tile: TileAsset = ron::from_str(&old_tile).unwrap();
    assert_eq!(tile.normal_scale, TileAsset::new(albedo, ALBEDO).normal_scale);
    assert_eq!(tile.normal_scale, 1.0);
    assert_eq!(ron::to_string(&tile).unwrap(), old_tile);
    tile.normal_scale = 1.75;
    assert_eq!(ron::from_str::<TileAsset>(&ron::to_string(&tile).unwrap()).unwrap().normal_scale, 1.75);
    use crate::SpriteNormalScaleIssue::{NonFinite, OutOfRange};
    for (authored, effective, issue) in [
        (0.0, 0.0, None), (1.75, 1.75, None), (2.0, 2.0, None),
        (-1.0, 0.0, Some(OutOfRange)), (2.5, 2.0, Some(OutOfRange)),
        (f32::NAN, 0.0, Some(NonFinite)), (f32::INFINITY, 0.0, Some(NonFinite)), (f32::NEG_INFINITY, 0.0, Some(NonFinite)),
    ] {
        tile.normal_scale = authored;
        assert_eq!(tile.effective_normal_scale(), (effective, issue));
        assert_eq!(tile.normal_scale.to_bits(), authored.to_bits());
    }

    edit_meta(&fixture, ALBEDO, |meta| meta.sprite.normal_map_path = " \t ".into());
    std::fs::write(fixture.0.join(ALBEDO), b"unreadable image").unwrap();
    assert!(index(&fixture).resolve_normal_pair(albedo).unwrap().is_none());
}

#[test]
fn sprite_normal_resolves_guid_rename_or_path_and_preserves_source_geometry() {
    let fixture = Fixture::new();
    let normal = write_normal(&fixture);
    let albedo = fixture.sprite(ALBEDO, 12, &image(), multiple(normal));
    let slice = SpriteKey { slice_id: 1, ..albedo };
    let moved = "assets/Sprites/Renamed.png";
    std::fs::rename(fixture.0.join(NORMAL), fixture.0.join(moved)).unwrap();
    std::fs::rename(AssetMeta::sidecar_path(&fixture.0.join(NORMAL)), AssetMeta::sidecar_path(&fixture.0.join(moved))).unwrap();
    fixture.sprite(NORMAL, 99, &image(), SpriteImportSettings::default());

    let sprites = index(&fixture);
    let pair = sprites.resolve_normal_pair(slice).unwrap().unwrap();
    assert_eq!(pair.key, SpriteKey { slice_id: 1, ..normal });
    assert_eq!(pair.atlas_key(), Some(pair.key));
    assert_eq!(pair.source.relative, moved);
    assert_eq!(pair.source.path, fixture.0.join(moved));
    assert_eq!((pair.albedo_size_px, pair.normal_size_px), ([20, 15], [20, 15]));
    assert_eq!(pair.region.rect_px, [3, 2, 7, 6]);
    assert_eq!((pair.region.pixels_per_unit, pair.region.pivot, pair.region.border), (32.0, [0.25, 0.75], [1.0; 4]));
    assert_eq!(pair.region.filter_mode, SpriteFilterMode::Nearest);
    assert_eq!(pair.normal_filter_mode, SpriteFilterMode::Linear);
    assert_eq!(sprites.resolve_normal_pair(albedo).unwrap().unwrap().region.rect_px, [0, 0, 20, 15]);

    let mut draft = multiple(normal);
    draft.normal_map_path = "Z:/stale/outside.png".into();
    assert_eq!(sprites.resolve_normal_pair_with_settings(slice, &draft).unwrap().unwrap().source.relative, moved);
    draft.normal_map_guid = None;
    draft.normal_map_path = r" assets\Sprites\.\Renamed.png ".into();
    assert_eq!(sprites.resolve_normal_pair_with_settings(slice, &draft).unwrap().unwrap().key.guid, normal.guid);
    edit_meta(&fixture, ALBEDO, |meta| meta.sprite = draft);
    assert_eq!(index(&fixture).resolve_normal_pair(slice).unwrap().unwrap().source.relative, moved);

    let cache = CookCache::new(fixture.0.join("cook"), 1024 * 1024).unwrap();
    let cooked = cook_sprite(&cache, &std::fs::read(&pair.source.path).unwrap(), &pair.source.meta.sprite).unwrap();
    assert_eq!(cooked.format, CookedTextureFormat::Rgba8Unorm);
    assert_eq!(cooked.mips.len(), 1);
    assert_eq!(cooked.data, image().into_raw());
}

#[test]
fn sprite_normal_classifies_invalid_identity_importer_decode_and_dimensions() {
    use SpriteNormalMissingReason::{Decode, Importer, InvalidIdentity, Source};
    let fixture = Fixture::new();
    let normal = write_normal(&fixture);
    let albedo = fixture.sprite(ALBEDO, 12, &image(), paired(normal));
    let sprites = index(&fixture);
    let missing_identity = |guid, path: &str| {
        let draft = SpriteImportSettings { normal_map_guid: guid, normal_map_path: path.into(), ..Default::default() };
        let issue = sprites.resolve_normal_pair_with_settings(albedo, &draft).unwrap_err();
        assert!(matches!(issue, SpriteNormalIssue::Missing { reason: InvalidIdentity(_), .. }), "{issue}");
    };
    missing_identity(Some(AssetGuid::ZERO), NORMAL);
    missing_identity(Some(albedo.guid), NORMAL);
    missing_identity(None, ALBEDO);
    missing_identity(None, "assets/../Outside.png");
    missing_identity(Some(AssetGuid::from_bytes([88; 16])), NORMAL);

    let other = "assets/Sprites/Duplicate.png";
    fixture.sprite(other, 11, &image(), SpriteImportSettings::default());
    edit_meta(&fixture, other, |meta| meta.importer = ImporterKind::TextureColor);
    let issue = index(&fixture).resolve_normal_pair(albedo).unwrap_err();
    assert!(matches!(&issue, SpriteNormalIssue::Missing { reason: InvalidIdentity(message), .. } if message.contains(other) && message.contains(NORMAL)));
    std::fs::remove_file(fixture.0.join(other)).unwrap();

    edit_meta(&fixture, NORMAL, |meta| meta.importer = ImporterKind::TextureNormal);
    let issue = index(&fixture).resolve_normal_pair(albedo).unwrap_err();
    assert!(matches!(&issue, SpriteNormalIssue::Missing { reason: Importer(ImporterKind::TextureNormal), .. }));
    assert_eq!((issue.normal_guid(), issue.normal_path()), (Some(normal.guid), NORMAL));
    edit_meta(&fixture, NORMAL, |meta| { meta.importer = ImporterKind::Sprite; meta.sprite.srgb = true; });
    let issue = index(&fixture).resolve_normal_pair(albedo).unwrap_err();
    assert!(matches!(issue, SpriteNormalIssue::ColorSpaceMismatch { normal_guid, .. } if normal_guid == normal.guid));
    edit_meta(&fixture, NORMAL, |meta| meta.sprite.srgb = false);

    let path = fixture.0.join(NORMAL);
    image::RgbaImage::new(19, 15).save(&path).unwrap();
    assert!(matches!(index(&fixture).resolve_normal_pair(albedo).unwrap_err(),
        SpriteNormalIssue::SizeMismatch { albedo_size_px: [20, 15], normal_size_px: [19, 15], .. }));
    image().save(&path).unwrap();
    let mut broken = std::fs::read(&path).unwrap();
    let idat = broken.windows(4).position(|bytes| bytes == b"IDAT").unwrap();
    broken[idat + 4] ^= 0xff;
    std::fs::write(&path, broken).unwrap();
    let sprites = index(&fixture);
    assert_eq!(sprites.resolve(Some(normal.guid), "").unwrap().dimensions().unwrap(), [20, 15]);
    assert!(matches!(sprites.resolve_normal_pair(albedo).unwrap_err(), SpriteNormalIssue::Missing { reason: Decode(_), .. }));

    let sidecar = AssetMeta::sidecar_path(&path);
    std::fs::write(&sidecar, "invalid sidecar").unwrap();
    let issue = index(&fixture).resolve_normal_pair(albedo).unwrap_err();
    assert!(matches!(issue, SpriteNormalIssue::Missing { reason: Source(message), .. } if message.contains("invalid Sprite sidecar")));
    std::fs::remove_file(sidecar).unwrap();
    assert!(matches!(index(&fixture).resolve_normal_pair(albedo).unwrap_err(), SpriteNormalIssue::Missing { reason: Source(_), .. }));
}

#[test]
fn sprite_atlas_derives_and_extrudes_linear_crops_and_shares_matching_rectangles() {
    let fixture = Fixture::new();
    let normal = write_normal(&fixture);
    let a = fixture.sprite("assets/Sprites/Albedo.png", 12, &image(), multiple(normal));
    fixture.sprite("assets/Skin.png", 13, &image(), multiple(normal));
    let atlas_guid = fixture.atlas("assets/Normal.spriteatlas.ron", &folder_atlas());
    let manifest = &bake_sprite_atlases(&fixture.0, false).unwrap()[0];
    assert_eq!(manifest.normal_summary, SpriteAtlasNormalSummary { paired_normal_textures: 1, derived_slices: 2 });
    let catalog = fixture.catalog();
    assert!(catalog.is_current(atlas_guid));
    let key = SpriteKey { slice_id: 1, ..normal };
    let (_, region) = catalog.lookup(key).unwrap();
    let (_, albedo_region) = catalog.lookup(SpriteKey { slice_id: 1, ..a }).unwrap();
    assert_ne!(region.page_index, albedo_region.page_index);
    assert_eq!(manifest.entries.iter().filter(|item| item.key == key).count(), 1);
    let linear = catalog.load_page(manifest, region.page_index).unwrap();
    assert_eq!(linear.format, CookedTextureFormat::Rgba8Unorm);
    assert!(!manifest.pages[region.page_index as usize].srgb);
    let [x, y, w, h] = region.content_rect_px;
    assert_eq!([w, h], [7, 6]);
    let original = image();
    for dy in 0_u32..h + 4 {
        for dx in 0_u32..w + 4 {
            let expected = original.get_pixel(3 + dx.saturating_sub(2).min(w - 1), 2 + dy.saturating_sub(2).min(h - 1)).0;
            assert_eq!(pixel(&linear, x + dx - 2, y + dy - 2), expected);
        }
    }
    let unused = assert_background(manifest, region.page_index, &linear, [128, 128, 255, 255]);
    assert!(unused > 0);
    let srgb = catalog.load_page(manifest, albedo_region.page_index).unwrap();
    assert_eq!(srgb.format, CookedTextureFormat::Rgba8Srgb);
    assert!(assert_background(manifest, albedo_region.page_index, &srgb, [0; 4]) > 0);
}

#[test]
fn sprite_atlas_normal_conflicting_crops_keep_previous_publication() {
    let fixture = Fixture::new();
    let normal = write_normal(&fixture);
    fixture.sprite(ALBEDO, 12, &image(), multiple(normal));
    let second = "assets/Second.png";
    fixture.sprite(second, 13, &image(), multiple(normal));
    let atlas_guid = fixture.atlas("assets/Normal.spriteatlas.ron", &folder_atlas());
    bake_sprite_atlases(&fixture.0, false).unwrap();
    let index_path = SpriteAtlasCatalog::index_path(&fixture.0);
    let previous = std::fs::read(&index_path).unwrap();

    edit_meta(&fixture, second, |meta| meta.sprite.slices[0].rect_px[0] += 1);
    let error = bake_sprite_atlases(&fixture.0, false).unwrap_err();
    let AssetError::InvalidSpriteAtlas(details) = error else { panic!("{error}") };
    for value in [ALBEDO, second, NORMAL, "slice #1"] { assert!(details.contains(value), "{details}"); }
    assert_eq!(std::fs::read(index_path).unwrap(), previous);
    assert!(fixture.catalog().stale_reason(atlas_guid).unwrap().contains(second));
}

#[test]
fn sprite_atlas_normal_rename_is_stable_and_crop_or_pixel_changes_rebake() {
    let fixture = Fixture::new();
    let normal = write_normal(&fixture);
    fixture.sprite(ALBEDO, 12, &image(), multiple(normal));
    let atlas_guid = fixture.atlas("assets/Normal.spriteatlas.ron", &folder_atlas());
    let first = bake_sprite_atlases(&fixture.0, false).unwrap().remove(0);
    let moved = "assets/Sprites/Renamed.png";
    std::fs::rename(fixture.0.join(NORMAL), fixture.0.join(moved)).unwrap();
    std::fs::rename(AssetMeta::sidecar_path(&fixture.0.join(NORMAL)), AssetMeta::sidecar_path(&fixture.0.join(moved))).unwrap();
    assert!(fixture.catalog().is_current(atlas_guid));
    edit_meta(&fixture, ALBEDO, |meta| meta.sprite.normal_map_path = moved.into());
    assert_eq!(bake_sprite_atlases(&fixture.0, false).unwrap()[0], first);

    let derived_key = SpriteKey { slice_id: 1, ..normal };
    edit_meta(&fixture, ALBEDO, |meta| meta.sprite.slices[0].rect_px[0] += 1);
    let catalog = fixture.catalog();
    assert!(catalog.lookup(derived_key).is_none());
    assert!(catalog.stale_entry(derived_key).unwrap().2.contains("published inputs are stale"));
    let second = bake_sprite_atlases(&fixture.0, false).unwrap().remove(0);
    assert_ne!(second.content_key, first.content_key);

    let mut changed = image();
    changed.put_pixel(4, 2, image::Rgba([31, 61, 151, 71]));
    changed.save(fixture.0.join(moved)).unwrap();
    assert!(!fixture.catalog().is_current(atlas_guid));
    let third = bake_sprite_atlases(&fixture.0, false).unwrap().remove(0);
    assert_ne!(third.content_key, second.content_key);
    let catalog = fixture.catalog();
    let (_, entry) = catalog.lookup(derived_key).unwrap();
    let [x, y, ..] = entry.content_rect_px;
    assert_eq!(pixel(&catalog.load_page(&third, entry.page_index).unwrap(), x, y), [31, 61, 151, 71]);
}

#[test]
fn sprite_atlas_derives_only_collected_linear_guids_without_manual_slices() {
    let fixture = Fixture::new();
    let normal = write_normal(&fixture);
    let albedo = fixture.sprite(ALBEDO, 12, &image(), multiple(normal));
    let atlas_name = "assets/Normal.spriteatlas.ron";
    fixture.atlas(atlas_name, &folder_atlas());
    let key = SpriteKey { slice_id: 2, ..normal };

    let assert_no_derived = |paired_normal_textures| {
        let manifest = bake_sprite_atlases(&fixture.0, false).unwrap().remove(0);
        assert_eq!(manifest.normal_summary, SpriteAtlasNormalSummary { paired_normal_textures, derived_slices: 0 });
        assert!(fixture.catalog().lookup(key).is_none());
    };
    edit_meta(&fixture, ALBEDO, |meta| meta.sprite.normal_map_guid = None);
    assert_no_derived(1);
    edit_meta(&fixture, ALBEDO, |meta| meta.sprite.normal_map_guid = Some(normal.guid));
    edit_meta(&fixture, NORMAL, |meta| {
        meta.sprite.mode = SpriteMode::Multiple;
        meta.sprite.add_slice("Manual".into(), [10, 4, 7, 6]).unwrap();
    });
    assert_no_derived(1);
    let sprites = index(&fixture);
    let pair = sprites.resolve_normal_pair(SpriteKey { slice_id: 1, ..albedo }).unwrap().unwrap();
    assert_eq!(pair.region.rect_px, [3, 2, 7, 6]);
    assert!(pair.atlas_key().is_none());
    edit_meta(&fixture, NORMAL, |meta| { meta.sprite.slices.clear(); meta.sprite.mode = SpriteMode::Single; meta.sprite.srgb = true; });
    assert_no_derived(0);
    edit_meta(&fixture, NORMAL, |meta| meta.sprite.srgb = false);
    image::RgbaImage::new(19, 15).save(fixture.0.join(NORMAL)).unwrap();
    assert_no_derived(0);
    image().save(fixture.0.join(NORMAL)).unwrap();
    let atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: AssetGuid::from_bytes([12; 16]), path: ALBEDO.into(), slice_id: 1 }], ..Default::default() };
    atlas.write(&fixture.0.join(atlas_name)).unwrap();
    assert_no_derived(0);
}

#[test]
fn sprite_atlas_normal_binding_stales_member_without_changing_srgb_pixels() {
    let fixture = Fixture::new();
    let normal = write_normal(&fixture);
    let path = "assets/Sprites/Albedo.png";
    let albedo = fixture.sprite(path, 12, &image(), SpriteImportSettings::default());
    let atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: albedo.guid, path: path.into(), slice_id: 0 }], ..Default::default() };
    let atlas_guid = fixture.atlas("assets/Normal.spriteatlas.ron", &atlas);
    let before = bake_sprite_atlases(&fixture.0, false).unwrap().remove(0);
    edit_meta(&fixture, path, |meta| meta.sprite = paired(normal));
    assert!(fixture.catalog().stale_reason(atlas_guid).unwrap().contains("published inputs are stale"));
    let after = bake_sprite_atlases(&fixture.0, false).unwrap().remove(0);
    assert_ne!(before.content_key, after.content_key);
    assert_eq!(before.pages, after.pages);
    assert_eq!(before.entries, after.entries);
}

#[test]
fn sprite_atlas_preserves_legacy_srgb_keys_and_expires_legacy_linear_pages() {
    let fixture = Fixture::new();
    let path = "assets/Sprites/One.png";
    let sprite = fixture.sprite(path, 13, &image(), SpriteImportSettings::default());
    let atlas_guid = fixture.atlas("assets/Legacy.spriteatlas.ron", &folder_atlas());
    let first = bake_sprite_atlases(&fixture.0, false).unwrap().remove(0);
    let source = std::fs::read(fixture.0.join(path)).unwrap();
    assert_eq!(first.content_key, legacy_single_key(atlas_guid, sprite, &source, true));
    let manifest_text = ron::to_string(&first).unwrap();
    assert!(!manifest_text.contains("normal_summary"));
    assert!(!manifest_text.contains("linear_page_version"));
    let page = fixture.catalog().load_page(&first, 0).unwrap();
    let original = image();
    let [x, y, w, h] = first.entries[0].content_rect_px;
    assert_eq!((page.width, page.height, x, y), (w + 4, h + 4, 2, 2));
    for dy in 0_u32..page.height {
        for dx in 0_u32..page.width {
            assert_eq!(pixel(&page, dx, dy), original.get_pixel(dx.saturating_sub(2).min(w - 1), dy.saturating_sub(2).min(h - 1)).0);
        }
    }

    edit_meta(&fixture, path, |meta| meta.sprite.srgb = false);
    let mut legacy = bake_sprite_atlases(&fixture.0, false).unwrap().remove(0);
    let current_key = legacy.content_key.clone();
    legacy.content_key = legacy_single_key(atlas_guid, sprite, &source, false);
    legacy.linear_page_version = 0;
    assert_ne!(legacy.content_key, current_key);
    let root = fixture.0.join(CACHE_PATH);
    let index_path = SpriteAtlasCatalog::index_path(&fixture.0);
    let mut published = load_published(&index_path).unwrap();
    let record = &mut published.atlases[0];
    record.content_key = legacy.content_key.clone();
    write_ron(&generation_dir(&root, record).join("manifest.ron"), &legacy).unwrap();
    write_ron(&index_path, &published).unwrap();
    let catalog = fixture.catalog();
    assert!(catalog.lookup(sprite).is_none());
    assert!(catalog.stale_reason(atlas_guid).unwrap().contains("linear page background is stale"));
    assert_eq!(bake_sprite_atlases(&fixture.0, false).unwrap()[0].content_key, current_key);
    assert!(fixture.catalog().is_current(atlas_guid));
}

fn legacy_single_key(atlas: AssetGuid, key: SpriteKey, source: &[u8], srgb: bool) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"ME-SpriteAtlas-1/etagere-0.3.0");
    hasher.update(atlas.as_bytes());
    for value in [2048_u32, 2] { hasher.update(&value.to_le_bytes()); }
    hasher.update(key.guid.as_bytes());
    hasher.update(&key.slice_id.to_le_bytes());
    hasher.update(blake3::hash(source).as_bytes());
    hasher.update(&[srgb as u8, SpriteFilterMode::Linear as u8]);
    for value in [0_u32, 0, 20, 15] { hasher.update(&value.to_le_bytes()); }
    for value in [100.0_f32, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0] { hasher.update(&value.to_bits().to_le_bytes()); }
    hasher.finalize().to_hex().to_string()
}

fn assert_background(manifest: &SpriteAtlasManifest, page_index: u32, page: &CookedTexture, background: [u8; 4]) -> usize {
    let rects: Vec<_> = manifest.entries.iter().filter(|entry| entry.page_index == page_index).map(|entry| entry.content_rect_px).collect();
    let mut unused = 0;
    for y in 0..page.height {
        for x in 0..page.width {
            if rects.iter().any(|&[rx, ry, w, h]| (rx - 2..rx + w + 2).contains(&x) && (ry - 2..ry + h + 2).contains(&y)) { continue; }
            assert_eq!(pixel(page, x, y), background);
            unused += 1;
        }
    }
    unused
}

fn pixel(page: &CookedTexture, x: u32, y: u32) -> [u8; 4] {
    let start = ((y * page.width + x) * 4) as usize;
    page.data[start..start + 4].try_into().unwrap()
}
