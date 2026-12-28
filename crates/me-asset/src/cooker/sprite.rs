use super::{CookCache, CookKey, CookedTexture, CookedTextureFormat, CookedTextureHeader, MipSlice, load_cooked_texture, write_mcook};
use crate::{AssetError, AssetMeta, ImporterKind, SpriteImportSettings};
use std::path::Path;

/// Decode a Sprite source and cache one original-size, lossless RGBA8 mip.
pub fn cook_sprite(cache: &CookCache, source: &[u8], settings: &SpriteImportSettings) -> Result<CookedTexture, AssetError> {
    cook_sprite_with_key(cache, source, settings).map(|(_, cooked)| cooked)
}

/// Return the same identity used by the disk cache so residency can compare uploads.
pub fn cook_sprite_with_key(cache: &CookCache, source: &[u8], settings: &SpriteImportSettings) -> Result<(CookKey, CookedTexture), AssetError> {
    cook_sprite_with_key_at(Path::new(""), cache, source, settings)
}

/// Resolve the source format before consulting the path-independent cache.
pub fn cook_sprite_with_key_at(path: &Path, cache: &CookCache, source: &[u8], settings: &SpriteImportSettings) -> Result<(CookKey, CookedTexture), AssetError> {
    let input = crate::source_image::reader(path, source)?;
    let tag: &[u8] = if settings.srgb { b"sprite_rgba8_srgb" } else { b"sprite_rgba8_unorm" };
    let key = CookKey::compute(source, &[], tag);
    if cache.contains(key) {
        return Ok((key, load_cooked_texture(&cache.path_for(key))?));
    }
    let cooked = sprite_texture(input.decode()?.into_rgba8(), settings.srgb)?;
    let header = CookedTextureHeader { width: cooked.width, height: cooked.height, format: cooked.format, mips: cooked.mips.clone() };
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&header).map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    cache.write_mcook(key, &bytes, &cooked.data)?;
    Ok((key, cooked))
}

/// Original-size, lossless GPU upload without creating a disk cache entry.
pub fn decode_sprite_texture(source: &[u8], srgb: bool) -> Result<CookedTexture, AssetError> {
    decode_sprite_texture_at(Path::new(""), source, srgb)
}

/// Decode a named Sprite, including TGA sources without a format signature.
pub fn decode_sprite_texture_at(path: &Path, source: &[u8], srgb: bool) -> Result<CookedTexture, AssetError> {
    sprite_texture(crate::decode_source_image(path, source)?.into_rgba8(), srgb)
}

fn sprite_texture(image: image::RgbaImage, srgb: bool) -> Result<CookedTexture, AssetError> {
    let (width, height) = image.dimensions();
    let data = image.into_raw();
    let byte_len = u32::try_from(data.len()).map_err(|_| AssetError::InvalidSprite("RGBA8 payload exceeds the cooked mip size limit".into()))?;
    let format = if srgb { CookedTextureFormat::Rgba8Srgb } else { CookedTextureFormat::Rgba8Unorm };
    let mips = vec![MipSlice { width, height, offset: 0, byte_len }];
    Ok(CookedTexture { width, height, format, mips, data })
}

/// Import a Sprite from disk using its adjacent `.meta` for identity and import settings.
#[cfg(feature = "ron-format")]
pub fn import_sprite(cache: &CookCache, source_path: &Path, rel_path: &str) -> Result<(AssetMeta, CookedTexture), AssetError> {
    let source = std::fs::read(source_path)?;
    let meta = AssetMeta::load_or_create(source_path, rel_path, ImporterKind::Sprite)?;
    cook_imported_sprite(source_path, cache, &source, meta, rel_path).map(|(meta, texture, _)| (meta, texture))
}

/// Cook a Sprite using its authored sidecar without creating or updating source files.
pub fn import_sprite_readonly(cache: &CookCache, source_path: &Path, rel_path: &str) -> Result<(AssetMeta, CookedTexture, CookKey), AssetError> {
    let source = std::fs::read(source_path)?;
    let meta = AssetMeta::read(source_path, rel_path, ImporterKind::Sprite)?;
    cook_imported_sprite(source_path, cache, &source, meta, rel_path)
}

fn cook_imported_sprite(path: &Path, cache: &CookCache, source: &[u8], meta: AssetMeta, rel_path: &str) -> Result<(AssetMeta, CookedTexture, CookKey), AssetError> {
    let settings = meta.sprite_settings().ok_or_else(|| AssetError::InvalidSprite(format!("{rel_path} does not use the Sprite importer")))?;
    let (key, texture) = cook_sprite_with_key_at(path, cache, source, &settings)?;
    settings.validate_slices([texture.width, texture.height])?;
    Ok((meta, texture, key))
}

pub(crate) fn write_atlas_page(path: &Path, [width, height]: [u32; 2], srgb: bool, data: &[u8], raw: bool) -> Result<(), AssetError> {
    let byte_len = width.checked_mul(height).and_then(|pixels| pixels.checked_mul(4))
        .filter(|&len| len as usize == data.len()).ok_or_else(|| AssetError::InvalidSpriteAtlas("invalid page payload size".into()))?;
    let format = if srgb { CookedTextureFormat::Rgba8Srgb } else { CookedTextureFormat::Rgba8Unorm };
    let header = CookedTextureHeader { width, height, format, mips: vec![MipSlice { width, height, offset: 0, byte_len }] };
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&header).map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    if raw {
        let encoded = super::envelope::encode_raw(&bytes, data)?;
        crate::file::atomic_write(path, &encoded)
    } else {
        write_mcook(path, &bytes, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AssetDatabase, SpriteFilterMode};
    use image::ImageEncoder;
    use me_base::AssetGuid;

    #[test]
    fn tga_sprite_requires_a_matching_extension_even_on_cache_hits() {
        let temp = std::env::temp_dir().join(format!("mengine-tga-{}", crate::file::unique_name()));
        let cache = CookCache::new(temp.join("cache"), 1024 * 1024).unwrap();
        let path = temp.join("hero.TGA");
        let bytes = [0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 32, 0x28, 3, 2, 1, 72];
        let settings = SpriteImportSettings::default();
        let linear = decode_sprite_texture_at(&path, &bytes, false).unwrap();
        assert_eq!(linear.format, CookedTextureFormat::Rgba8Unorm);
        assert_eq!(linear.data, [1, 2, 3, 72]);
        assert!(decode_sprite_texture(&bytes, false).is_err());
        let wrong = Path::new("hero.jpg");
        assert!(cook_sprite_with_key_at(wrong, &cache, &bytes, &settings).is_err());
        std::fs::write(&path, bytes).unwrap();
        let (meta, cold) = import_sprite(&cache, &path, "hero.TGA").unwrap();
        let expected = CookKey::compute(&bytes, &[], b"sprite_rgba8_srgb");
        assert!(cache.contains(expected));
        assert_eq!(cold.format, CookedTextureFormat::Rgba8Srgb);
        assert_eq!(cold.data, linear.data);
        let (again, warm, key) = import_sprite_readonly(&cache, &path, "hero.TGA").unwrap();
        assert_eq!(meta.guid, again.guid);
        assert_eq!(key, expected);
        assert_eq!(warm.data, cold.data);
        assert_eq!(crate::source_image::file_dimensions(&path).unwrap(), (1, 1));
        assert!(cook_sprite_with_key_at(wrong, &cache, &bytes, &settings).is_err());
        assert!(cook_sprite(&cache, &bytes, &settings).is_err());
        std::fs::remove_dir_all(temp).unwrap();
    }

    #[cfg(feature = "ron-format")]
    #[test]
    fn sprite_sidecar_preserves_guid_and_rgba_pixels_across_imports() {
        let temp = std::env::temp_dir().join(format!("mengine-sprite-import-{}", std::process::id()));
        let source = temp.join("original.png");
        let cache = CookCache::new(temp.join("cache"), 1024 * 1024).unwrap();
        let mut png = Vec::new();
        let rgba = [1, 2, 3, 0, 90, 100, 110, 37, 250, 25, 128, 255, 4, 8, 15, 42, 0, 128, 255, 92, 12, 19, 23, 255];
        image::codecs::png::PngEncoder::new(&mut png).write_image(&rgba, 3, 2, image::ExtendedColorType::Rgba8).unwrap();
        std::fs::write(&source, &png).unwrap();

        let mut meta = AssetMeta::for_path("original.png", ImporterKind::Sprite);
        meta.guid = AssetGuid::from_hash(b"existing authored identity");
        meta.sprite = SpriteImportSettings { pixels_per_unit: 32.0, pivot: [0.25, 0.75], border: [1.0, 2.0, 3.0, 4.0], filter_mode: SpriteFilterMode::Nearest, srgb: true, ..Default::default() };
        let authored = ron::to_string(&meta).unwrap();
        std::fs::write(AssetMeta::sidecar_path(&source), &authored).unwrap();
        let (first_meta, first) = import_sprite(&cache, &source, "original.png").unwrap();
        assert_eq!(first_meta.guid, meta.guid);
        assert_eq!(first_meta.sprite_settings(), Some(meta.sprite.clone()));
        assert_eq!(first.format, CookedTextureFormat::Rgba8Srgb);
        assert_eq!((first.width, first.height, first.mips.len()), (3, 2, 1));
        assert_eq!((first.mips[0].offset, first.mips[0].byte_len), (0, 24));
        assert_eq!(first.data, rgba);

        let moved = temp.join("moved.png");
        std::fs::rename(&source, &moved).unwrap();
        std::fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&moved)).unwrap();
        let (moved_meta, warm) = import_sprite(&cache, &moved, "moved.png").unwrap();
        assert_eq!(moved_meta.guid, meta.guid);
        assert_eq!(warm.data, rgba);
        assert_eq!(std::fs::read_to_string(AssetMeta::sidecar_path(&moved)).unwrap(), authored);
        let mut database = AssetDatabase::new();
        database.register("moved.png", moved_meta);
        assert_eq!(database.path_of(meta.guid), Some("moved.png"));

        let linear = cook_sprite(&cache, &png, &SpriteImportSettings { srgb: false, ..meta.sprite }).unwrap();
        assert_eq!(linear.format, CookedTextureFormat::Rgba8Unorm);
        assert_eq!(linear.data, rgba);
        std::fs::remove_dir_all(&temp).unwrap();
    }
}
