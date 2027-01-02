//! Native generic texture import shared by the editor, Cook and AssetServer.

use crate::{AssetError, CookCache, CookKey, CookedTexture, DesktopTextureFormat, TextureImportSettings, cook_texture_bc5_normal, cook_texture_bc7, cook_texture_rgba8, load_cooked_texture};
use std::path::Path;

pub fn cook_native_texture(cache: &CookCache, path: &Path, source: &[u8], settings: TextureImportSettings) -> Result<(CookKey, CookedTexture), AssetError> {
    settings.validate()?;
    let settings = settings.effective();
    let input = crate::source_image::reader(path, source)?;
    let key = settings.native_cook_key(source);
    let target = cache.path_for(key);
    if target.is_file() { return Ok((key, load_cooked_texture(&target)?)); }

    let mut image = input.decode()?.into_rgba8();
    let (width, height) = settings.limited_dimensions(image.width(), image.height());
    if (width, height) != image.dimensions() {
        image = image::imageops::resize(&image, width, height, image::imageops::FilterType::Triangle);
    }
    let texture = if settings.desktop_format == DesktopTextureFormat::Rgba8 {
        cook_texture_rgba8(cache, key, width, height, image.as_raw(), settings.srgb, settings.generate_mips)?
    } else if settings.normal_map {
        cook_texture_bc5_normal(cache, key, width, height, image.as_raw(), settings.generate_mips)?
    } else {
        cook_texture_bc7(cache, key, width, height, image.as_raw(), settings.srgb, settings.generate_mips)?
    };
    Ok((key, texture))
}

/// Classify cache entries without loading or decompressing their payloads.
pub fn is_cached_texture(path: &Path) -> bool { crate::cooker::is_cached_texture(path) }

#[cfg(all(test, feature = "image-png", feature = "ron-format"))]
mod tests;
