//! Sprite cache and VFS package payload shared by Web and Android.
use std::{fs, path::{Path, PathBuf}};

#[cfg(feature = "ktx2")]
mod basis;

pub(crate) enum SpriteCodec {
    Rgba8,
    #[cfg(feature = "ktx2")]
    Ktx2(basis::BasisEncoder),
}

impl SpriteCodec {
    pub(crate) fn configured() -> Result<Self, String> {
        let Some(program) = std::env::var_os("ME_BASISU_BIN") else { return Ok(Self::Rgba8); };
        #[cfg(feature = "ktx2")]
        { basis::BasisEncoder::open(&PathBuf::from(program)).map(Self::Ktx2) }
        #[cfg(not(feature = "ktx2"))]
        {
            let _ = program;
            Err("ME_BASISU_BIN requires me-cli built with --features ktx2".into())
        }
    }

    pub(crate) fn stage(&self, cache: &me_asset::CookCache, output: &Path, source: &Path, srgb: bool) -> Result<String, String> {
        match self {
            Self::Rgba8 => stage_sprite(cache, output, source, srgb),
            #[cfg(feature = "ktx2")]
            Self::Ktx2(encoder) => encoder.stage(output, source, srgb),
        }
    }
}

pub(crate) fn web_cache_root(project: &Path) -> Result<PathBuf, String> {
    raw_cache_root(project, "WebCache")
}

pub(crate) fn raw_cache_root(project: &Path, name: &str) -> Result<PathBuf, String> {
    let cache = project.join("Library").join(name);
    for directory in [project.join("Library"), cache.clone(), cache.join("sprite-atlas")] {
        if fs::symlink_metadata(&directory).is_ok_and(|meta| !meta.is_dir() || crate::font_pack::reparse(&meta)) {
            return Err(format!("{}: expected a regular cache directory", directory.display()));
        }
    }
    Ok(cache)
}

pub(crate) fn stage_sprite(cache: &me_asset::CookCache, output: &Path, source: &Path, srgb: bool) -> Result<String, String> {
    let bytes = fs::read(source).map_err(|error| error.to_string())?;
    let tag: &[u8] = if srgb { b"web_sprite_rgba8_srgb_v1" } else { b"web_sprite_rgba8_unorm_v1" };
    let key = me_asset::CookKey::compute(&bytes, &[], tag);
    let path = cache.path_for(key);
    if cache.contains(key) {
        // Magic-less TGA input must still be legal under the current path.
        if image::guess_format(&bytes).is_err() {
            me_asset::source_image_dimensions(source, &bytes).map_err(|error| error.to_string())?;
        }
    } else {
        let image = me_asset::decode_source_image(source, &bytes).map_err(|error| error.to_string())?.into_rgba8();
        me_asset::cook_texture_rgba8(cache, key, image.width(), image.height(), &image, srgb, false).map_err(|error| error.to_string())?;
    }
    let data = fs::read(&path).map_err(|error| error.to_string())?;
    if !data.starts_with(b"MECOOK2R") { return Err(format!("{}: expected a raw RGBA8 texture", path.display())); }
    me_asset::decode_cooked_texture_bytes(&data).map_err(|error| error.to_string())?;
    let hex = key.hex();
    let relative = format!("Library/Cache/{}/{}.mcook", &hex[..2], hex);
    let destination = output.join(&relative);
    fs::create_dir_all(destination.parent().expect("texture cache shard")).map_err(|error| error.to_string())?;
    fs::write(destination, data).map_err(|error| error.to_string())?;
    Ok(relative)
}
