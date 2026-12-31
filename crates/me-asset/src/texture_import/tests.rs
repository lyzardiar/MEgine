use super::*;
use crate::{AssetMeta, CookedMesh, CookedTextureFormat, ImporterKind, SpriteFilterMode, encode_cooked_mesh_bytes, meta::texture_meta_from_bytes};
use image::ImageEncoder;

const PATH: &str = "assets/brick_orm.png";

fn brick_png() -> Vec<u8> {
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes).write_image(&[120; 64 * 32 * 4], 64, 32, image::ExtendedColorType::Rgba8).unwrap();
    bytes
}

#[test]
fn texture_import_uses_explicit_settings_and_reuses_only_the_current_key() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let cache = CookCache::new(stage.path(), 1 << 20).unwrap();
    let bytes = brick_png();
    let source = Path::new(PATH);
    let defaults = texture_meta_from_bytes(None, PATH, true).unwrap().texture;
    let (old_key, old) = cook_native_texture(&cache, source, &bytes, defaults).unwrap();
    assert_eq!((old.width, old.height, old.format), (64, 32, CookedTextureFormat::Bc7RgbaSrgb));
    assert!(old.mips.len() > 1);

    let settings = TextureImportSettings { srgb: false, normal_map: false, generate_mips: false, max_size: 32, ..Default::default() };
    let (key, current) = cook_native_texture(&cache, source, &bytes, settings).unwrap();
    for changed in [TextureImportSettings { srgb: true, ..settings }, TextureImportSettings { normal_map: true, ..settings },
        TextureImportSettings { generate_mips: true, ..settings }, TextureImportSettings { max_size: 64, ..settings }]
    { assert_ne!(changed.native_cook_key(&bytes), key); }
    let bilinear = TextureImportSettings { raw_image_filter: SpriteFilterMode::Linear, ..settings };
    let (warm_key, warm) = cook_native_texture(&cache, source, &bytes, bilinear).unwrap();
    assert_ne!(key, old_key);
    assert_eq!(key, warm_key);
    assert_eq!((warm.width, warm.height, warm.format, warm.mips.len()), (32, 16, CookedTextureFormat::Bc7RgbaUnorm, 1));
    assert_eq!(warm.data, current.data);
    assert!(is_cached_texture(&cache.path_for(old_key)) && is_cached_texture(&cache.path_for(key)));
    let mesh = CookedMesh { vertices: Vec::new(), indices: vec![0], aabb_min: [0.0; 3], aabb_max: [0.0; 3], sphere_center: [0.0; 3], sphere_radius: 0.0 };
    let non_texture = stage.path().join("mesh.mcook");
    std::fs::write(&non_texture, encode_cooked_mesh_bytes(&mesh).unwrap()).unwrap();
    assert!(!is_cached_texture(&non_texture));

    let (_, normal) = cook_native_texture(&cache, source, &bytes, TextureImportSettings { normal_map: true, srgb: true, ..settings }).unwrap();
    assert_eq!((normal.width, normal.height, normal.format, normal.mips.len()), (32, 16, CookedTextureFormat::Bc5RgUnorm, 1));
}

#[test]
fn texture_import_desktop_rgba8_uses_independent_cache_and_linear_normals() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let cache = CookCache::new(stage.path(), 1 << 20).unwrap();
    let bytes = brick_png();
    let cook = |settings| cook_native_texture(&cache, Path::new(PATH), &bytes, settings).unwrap();
    let base = TextureImportSettings { max_size: 31, ..Default::default() };
    let (auto, original) = cook(base);
    assert_eq!((original.width, original.mips[0].width), (31, 32));
    assert!(is_cached_texture(&cache.path_for(auto)));
    assert_eq!(auto, CookKey::compute(&bytes, &[], b"native-texture-v1\x01\x00\x01\x1f\x00\x00\x00"));
    let settings = TextureImportSettings { desktop_format: DesktopTextureFormat::Rgba8, ..base };
    let (key, texture) = cook(settings);
    assert_ne!(key, auto);
    assert!(is_cached_texture(&cache.path_for(key)));
    assert_eq!((texture.width, texture.height, texture.format), (31, 16, CookedTextureFormat::Rgba8Srgb));
    assert_eq!(texture.mips.iter().map(|m| (m.width, m.height)).collect::<Vec<_>>(), [(31, 16), (15, 8), (7, 4), (3, 2), (1, 1)]);
    assert_eq!(&texture.data[..31 * 16 * 4], &[120; 31 * 16 * 4]);
    let (warm, reused) = cook(settings);
    assert_eq!((key, &texture.data), (warm, &reused.data));
    let (restored, compressed) = cook(base);
    assert_eq!((restored, compressed.data), (auto, original.data));
    let linear = TextureImportSettings { srgb: false, generate_mips: false, ..settings };
    let (color_key, color) = cook(linear);
    let normal = TextureImportSettings { normal_map: true, srgb: true, ..linear };
    let (normal_key, normal_map) = cook(normal);
    assert_ne!(color_key, normal_key);
    assert_eq!(normal_key, TextureImportSettings { srgb: false, ..normal }.native_cook_key(&bytes));
    for decoded in [color, normal_map] {
        assert_eq!((decoded.format, decoded.mips.len(), decoded.data.len()), (CookedTextureFormat::Rgba8Unorm, 1, 31 * 16 * 4));
    }
}

#[test]
fn raw_image_filter_round_trips_ron_and_binary_sidecars() {
    let mut meta = AssetMeta::for_path(PATH, ImporterKind::TextureColor);
    let original_ron = ron::to_string(&meta).unwrap();
    let original_bin = meta.encode_bin().unwrap();
    assert!(!original_ron.contains("raw_image_filter"));
    assert!(!original_ron.contains("desktop_format"));
    assert!(!original_bin[me_base::MEBIN_MAGIC.len()..].starts_with(b"\xffAssetMeta"));
    for bytes in [original_ron.as_bytes(), &original_bin] {
        let old = AssetMeta::parse_bytes(bytes).unwrap();
        assert_eq!(old.texture.raw_image_filter, SpriteFilterMode::Nearest);
    }

    meta.texture.raw_image_filter = SpriteFilterMode::Linear;
    let edited_ron = ron::to_string(&meta).unwrap();
    let edited_bin = meta.encode_bin().unwrap();
    assert!(edited_bin[me_base::MEBIN_MAGIC.len()..].starts_with(b"\xffAssetMetaFilter\x01"));
    for bytes in [edited_ron.as_bytes(), &edited_bin] {
        let current = AssetMeta::parse_bytes(bytes).unwrap();
        assert_eq!(current.guid, meta.guid);
        assert_eq!(current.texture, meta.texture);
    }
    for filter in [SpriteFilterMode::Nearest, SpriteFilterMode::Linear] {
        meta.texture.raw_image_filter = filter;
        meta.texture.desktop_format = DesktopTextureFormat::Rgba8;
        let ron = ron::to_string(&meta).unwrap();
        let bin = meta.encode_bin().unwrap();
        assert!(bin[me_base::MEBIN_MAGIC.len()..].starts_with(b"\xffAssetMetaTexture\x02"));
        for bytes in [ron.as_bytes(), &bin] {
            let restored = AssetMeta::parse_bytes(bytes).unwrap();
            assert_eq!((restored.guid, restored.texture), (meta.guid, meta.texture));
        }
        meta.texture.desktop_format = DesktopTextureFormat::Auto;
        assert_eq!(&meta.encode_bin().unwrap(), if filter == SpriteFilterMode::Nearest { &original_bin } else { &edited_bin });
    }
    meta.texture.raw_image_filter = SpriteFilterMode::Nearest;
    assert_eq!(meta.encode_bin().unwrap(), original_bin);
}

#[test]
fn texture_import_preserves_legacy_guid_and_rejects_malformed_current_sidecar() {
    let path = "assets/brick_normal.png";
    let mut meta = AssetMeta::for_path(path, ImporterKind::TextureNormal);
    let legacy = format!("guid: {}\n", meta.guid);
    let fallback = texture_meta_from_bytes(Some(legacy.as_bytes()), path, true).unwrap();
    assert_eq!(fallback.guid, meta.guid);
    assert_eq!(fallback.texture, TextureImportSettings { srgb: false, normal_map: true, generate_mips: true, max_size: u32::MAX, ..Default::default() });

    meta.texture = TextureImportSettings { max_size: 32, ..Default::default() };
    let text = ron::to_string(&meta).unwrap();
    assert_eq!(texture_meta_from_bytes(Some(text.as_bytes()), path, false).unwrap().texture, meta.texture);
    let malformed = format!("(\nschema_version: 2,\nguid: {}\nimporter: TextureColor,\ntexture: (srgb: false)\n)", meta.guid);
    let zero = ron::to_string(&AssetMeta { texture: TextureImportSettings { max_size: 0, ..meta.texture }, ..meta }).unwrap();
    for contents in [malformed, zero] {
        let error = texture_meta_from_bytes(Some(contents.as_bytes()), path, true).unwrap_err();
        assert!(error.to_string().contains("assets/brick_normal.png.meta"));
    }
}

#[test]
fn texture_import_defaults_to_linear_bc5_when_normal_sidecar_omits_settings() {
    let path = "assets/brick.png";
    let meta = AssetMeta::for_path(path, ImporterKind::TextureNormal);
    let guid = ron::to_string(&meta.guid).unwrap();
    let contents = format!("(schema_version: 2, guid: {guid}, importer: TextureNormal)");
    let normal = texture_meta_from_bytes(Some(contents.as_bytes()), path, true).unwrap();
    assert_eq!(normal.guid, meta.guid);
    assert_eq!(normal.texture, meta.texture);
    let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let cache = CookCache::new(dir.path(), 1 << 20).unwrap();
    let bytes = brick_png();
    let (_, cooked) = cook_native_texture(&cache, Path::new(path), &bytes, normal.texture).unwrap();
    assert_eq!(cooked.format, CookedTextureFormat::Bc5RgUnorm);

    let path = "assets/brick_normal.png";
    let inferred = texture_meta_from_bytes(None, path, true).unwrap();
    assert!(inferred.texture.normal_map);
    let guid_only = format!("(guid: {guid})");
    let legacy = texture_meta_from_bytes(Some(guid_only.as_bytes()), path, true).unwrap();
    assert_eq!(legacy.guid, meta.guid);
    assert_eq!(legacy.texture, inferred.texture);

    for importer in [ImporterKind::TextureColor, ImporterKind::TextureNormal] {
        let explicit = AssetMeta { importer, texture: TextureImportSettings::default(), ..meta.clone() };
        let contents = ron::to_string(&explicit).unwrap();
        let color = texture_meta_from_bytes(Some(contents.as_bytes()), path, true).unwrap();
        assert_eq!(color.texture, explicit.texture);
        let (_, cooked) = cook_native_texture(&cache, Path::new(path), &bytes, color.texture).unwrap();
        assert_eq!(cooked.format, CookedTextureFormat::Bc7RgbaSrgb);
    }
}

#[test]
fn sampler_wrap_and_anisotropy_round_trip_without_invalidating_cook_key() {
    use crate::meta::TextureWrapMode;

    let mut meta = AssetMeta::for_path(PATH, ImporterKind::TextureColor);
    let source = brick_png();
    let base_key = meta.texture.native_cook_key(&source);
    let default_ron = ron::to_string(&meta).unwrap();
    let default_bin = meta.encode_bin().unwrap();
    for omitted in ["wrap_u", "wrap_v", "anisotropy"] {
        assert!(!default_ron.contains(omitted), "default RON should omit {omitted}");
    }
    assert!(!default_bin[me_base::MEBIN_MAGIC.len()..].starts_with(b"\xffAssetMeta"));

    meta.texture.wrap_u = TextureWrapMode::Clamp;
    meta.texture.wrap_v = TextureWrapMode::Mirror;
    meta.texture.anisotropy = 8;
    assert!(meta.texture.validate().is_ok());
    assert_eq!(meta.texture.effective_anisotropy(4), 8);
    assert_eq!(meta.texture.native_cook_key(&source), base_key);

    let edited_ron = ron::to_string(&meta).unwrap();
    let edited_bin = meta.encode_bin().unwrap();
    assert!(edited_bin[me_base::MEBIN_MAGIC.len()..].starts_with(b"\xffAssetMetaTexture\x03"));
    for bytes in [edited_ron.as_bytes(), &edited_bin] {
        let loaded = AssetMeta::parse_bytes(bytes).unwrap();
        assert_eq!(loaded.guid, meta.guid);
        assert_eq!(loaded.texture, meta.texture);
    }

    let auto = TextureImportSettings { anisotropy: 0, ..meta.texture };
    assert_eq!(auto.effective_anisotropy(8), 8);
    assert_eq!(auto.effective_anisotropy(0), 1);
    assert_eq!(auto.effective_anisotropy(32), 16);
    for valid in [0u8, 1, 2, 4, 8, 16] {
        assert!((TextureImportSettings { anisotropy: valid, ..auto }).validate().is_ok());
    }
    for invalid in [3u8, 5, 6, 7, 12, 32, 255] {
        assert!((TextureImportSettings { anisotropy: invalid, ..auto }).validate().is_err());
    }
}
