//! Read-only project and packaged icons shared by the desktop tools.
use crate::{AssetMeta, ImporterKind, color_texture::ColorTextureIndex, meta::ASSET_META_SCHEMA_VERSION, source_image};
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits, RgbaImage, codecs::png::PngEncoder, imageops::{self, FilterType}};
use me_base::AssetGuid;
use std::{fmt::Display, io::{Cursor, Read}, path::Path};

pub const PACKAGE_PATH: &str = "Library/Player/WindowIcon.png";
const MAX_SOURCE_BYTES: usize = 16 << 20;
const MAX_PACKAGE_BYTES: usize = 1 << 20;
const MAX_SIDECAR_BYTES: usize = 1 << 20;
const MAX_SOURCE_EDGE: u32 = 4096;
const MAX_ICON_EDGE: u32 = 256;

/// Resolve a TextureColor by stable GUID and load a square RGBA8 icon.
pub fn from_project(root: &Path, guid: AssetGuid) -> Result<RgbaImage, String> {
    let root = root.canonicalize().map_err(|error| at(root, error))?;
    let index = ColorTextureIndex::scan(&root)?;
    let source = index.resolve(Some(guid), "")?;
    if read_identity(&source.path)? != guid { return Err(at(&source.path, "window icon identity changed during import")); }
    let pixels = decode_source(&source.path)?.into_rgba8();
    Ok(if pixels.width() > MAX_ICON_EDGE { downscale(pixels) } else { pixels })
}

/// Validate the chosen asset and return its GUID for the caller's uniqueness check.
pub fn validate_selected(root: &Path, relative: &Path) -> Result<AssetGuid, String> {
    let root = root.canonicalize().map_err(|error| at(root, error))?;
    let relative = me_project::relative_path(relative).map_err(|error| error.to_string())?;
    let path = root.join(relative);
    if !path.starts_with(me_project::asset_mount(&root)) { return Err(at(&path, "window icon must be in the project asset mount")); }
    // Match the supported source extensions in ColorTextureIndex.
    let is_image = path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "tga" | "bmp"));
    if !is_image { return Err(at(&path, "expected a supported 2D image")); }
    let guid = read_identity(&path)?;
    decode_source(&path)?;
    Ok(guid)
}

fn read_identity(path: &Path) -> Result<AssetGuid, String> {
    let sidecar = AssetMeta::sidecar_path(path);
    let bytes = read_limited(&sidecar, MAX_SIDECAR_BYTES)?;
    let meta = AssetMeta::parse_bytes(&bytes).map_err(|error| at(&sidecar, error))?;
    if meta.guid.is_zero() || !(1..=ASSET_META_SCHEMA_VERSION).contains(&meta.schema_version) {
        return Err(at(&sidecar, "expected a nonzero asset GUID and supported metadata schema"));
    }
    if meta.importer != ImporterKind::TextureColor || meta.texture.normal_map {
        return Err(at(&sidecar, "window icon requires a TextureColor image without normal mapping"));
    }
    meta.texture.validate().map_err(|error| at(&sidecar, error))?;
    Ok(meta.guid)
}

/// Encode an already sized icon as the desktop package PNG.
pub fn packaged_png(pixels: &RgbaImage) -> Result<Vec<u8>, String> {
    let (width, height) = pixels.dimensions();
    check_square(width, height, MAX_ICON_EDGE)?;
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes).write_image(pixels.as_raw(), width, height, image::ExtendedColorType::Rgba8).map_err(|error| error.to_string())?;
    Ok(bytes)
}

/// Read a bounded PNG from the fixed location in a desktop player bundle.
pub fn from_package(root: &Path) -> Result<RgbaImage, String> {
    let root = root.canonicalize().map_err(|error| at(root, error))?;
    let relative = Path::new(PACKAGE_PATH);
    me_project::contained_file(&root, relative, "WindowIconMissing").map_err(|error| error.to_string())?;
    // Open the original path so a link within the package also fails validation.
    let path = root.join(relative);
    let bytes = read_limited(&path, MAX_PACKAGE_BYTES)?;
    if image::guess_format(&bytes).ok() != Some(ImageFormat::Png) { return Err(at(&path, "expected a PNG icon")); }
    Ok(decode(&path, ImageReader::with_format(Cursor::new(bytes.as_slice()), ImageFormat::Png), MAX_ICON_EDGE)?.into_rgba8())
}

fn at(path: &Path, error: impl Display) -> String { format!("{}: {error}", path.display()) }

fn read_limited(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let file = me_project::open_plain_single_link_file(path).map_err(|error| at(path, error))?;
    let size = file.metadata().map_err(|error| at(path, error))?.len();
    let too_large = || at(path, format_args!("window icon exceeds {} MiB", limit >> 20));
    if size > limit as u64 { return Err(too_large()); }
    let mut bytes = Vec::with_capacity(size as usize + 1);
    file.take(limit as u64 + 1).read_to_end(&mut bytes).map_err(|error| at(path, error))?;
    if bytes.len() > limit { return Err(too_large()); }
    Ok(bytes)
}

fn decode_source(path: &Path) -> Result<DynamicImage, String> {
    let bytes = read_limited(path, MAX_SOURCE_BYTES)?;
    let input = source_image::reader(path, &bytes).map_err(|error| at(path, error))?;
    decode(path, input, MAX_SOURCE_EDGE)
}

fn check_square(width: u32, height: u32, max_edge: u32) -> Result<(), String> {
    if width == height && (1..=max_edge).contains(&width) { return Ok(()); }
    Err(format!("expected a square window icon with sides from 1 to {max_edge} pixels, found {width}x{height}"))
}

fn decode(path: &Path, mut input: ImageReader<Cursor<&[u8]>>, max_edge: u32) -> Result<DynamicImage, String> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(max_edge);
    limits.max_image_height = Some(max_edge);
    limits.max_alloc = Some(u64::from(max_edge).pow(2) * 16);
    input.limits(limits);
    let decoder = input.into_decoder().map_err(|error| at(path, error))?;
    let (width, height) = decoder.dimensions();
    check_square(width, height, max_edge).map_err(|error| at(path, error))?;
    DynamicImage::from_decoder(decoder).map_err(|error| at(path, error))
}

fn downscale(mut pixels: RgbaImage) -> RgbaImage {
    // Filter premultiplied RGB so invisible colors do not bleed into icon edges.
    for pixel in pixels.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for component in &mut pixel.0[..3] { *component = ((u16::from(*component) * alpha + 127) / 255) as u8; }
    }
    let mut pixels = imageops::resize(&pixels, MAX_ICON_EDGE, MAX_ICON_EDGE, FilterType::Triangle);
    for pixel in pixels.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        if alpha == 0 { continue; }
        for component in &mut pixel.0[..3] { *component = ((u16::from(*component) * 255 + alpha / 2) / alpha).min(255) as u8; }
    }
    pixels
}

#[cfg(test)]
mod tests;
