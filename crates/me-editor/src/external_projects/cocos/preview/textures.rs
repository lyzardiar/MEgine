mod atlas;

use std::{collections::HashMap, io::Cursor, sync::Arc};

use glam::Vec2;
use image::{ImageFormat, ImageReader, Limits, RgbaImage};

use super::super::assets::AssetCandidate;
use super::{AssetIndex, Source, flag, number, positive, unsigned};

const MAX_DECODED_TEXTURE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DECODED_GENERATION_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub(in crate::external_projects::cocos) enum TextureError {
    Unsupported,
    InvalidAtlas,
    InvalidFrame,
    InvalidImage,
    TooLarge,
}

impl TextureError {
    pub(in crate::external_projects::cocos) fn code(self) -> &'static str {
        match self {
            Self::Unsupported => "SPRITE_FRAME_UNSUPPORTED",
            Self::InvalidFrame | Self::InvalidImage | Self::InvalidAtlas => "INVALID_SPRITE_FRAME",
            Self::TooLarge => "LIMIT_EXCEEDED",
        }
    }

    pub(in crate::external_projects::cocos) fn message(self) -> &'static str {
        match self {
            Self::Unsupported => "Preview supports independent PNG, JPEG or WebP SpriteFrames without rotated or packed regions",
            Self::InvalidAtlas => "Expected a Creator format-3 plist SpriteFrame linked by UUID to its atlas and sibling texture",
            Self::InvalidFrame => "SpriteFrame crop or original size is invalid",
            Self::InvalidImage => "SpriteFrame source image is unreadable",
            Self::TooLarge => "Decoded texture exceeds 64 MiB per image or 128 MiB per generation",
        }
    }
}

#[derive(Clone, Debug)]
pub(in crate::external_projects::cocos) struct Frame {
    pub(in crate::external_projects::cocos) image: Arc<RgbaImage>,
    pub(in crate::external_projects::cocos) crop: [u32; 4],
    pub(in crate::external_projects::cocos) original_size: Vec2,
    pub(in crate::external_projects::cocos) offset: Vec2,
    pub(in crate::external_projects::cocos) nearest: [bool; 2],
}

impl Frame {
    pub(in crate::external_projects::cocos) fn size(&self) -> Vec2 { Vec2::new(self.crop[2] as f32, self.crop[3] as f32) }

    pub(in crate::external_projects::cocos) fn bounds(&self, size: Vec2, anchor: Vec2, trimmed: bool) -> (Vec2, Vec2) {
        let min = -size * anchor;
        if trimmed { return (min, min + size); }
        let trimmed_size = self.size();
        let margin = (self.original_size - trimmed_size) * 0.5;
        let scale = size / self.original_size;
        let min = min + (margin + self.offset) * scale;
        (min, min + trimmed_size * scale)
    }
}

#[derive(Default)]
pub(crate) struct TextureCache {
    images: HashMap<String, Result<Arc<RgbaImage>, TextureError>>,
    decoded_bytes: u64,
}

impl TextureCache {
    pub(in crate::external_projects::cocos) fn frame(&mut self, assets: &AssetIndex, source: &Source, asset: &AssetCandidate) -> Result<Frame, TextureError> {
        let metadata = &asset.meta["userData"];
        if asset.importer != "sprite-frame" || flag(metadata, "rotated", false) || !flag(metadata, "isUuid", true)
            || metadata["atlasUuid"].as_str().is_some_and(|atlas| !atlas.is_empty()) || unsigned(metadata, "meshType", 0) != 0 {
            return Err(TextureError::Unsupported);
        }
        let mut nearest = [false; 2];
        if let Some(token) = metadata["imageUuidOrDatabaseUri"].as_str().filter(|token| !token.is_empty()) {
            let texture = assets.resolve(token).ok_or(TextureError::Unsupported)?;
            if texture.path != asset.path || texture.importer != "texture" { return Err(TextureError::Unsupported); }
            let sampler = &texture.meta["userData"];
            if !flag(sampler, "isUuid", true) { return Err(TextureError::Unsupported); }
            if let Some(image_token) = sampler["imageUuidOrDatabaseUri"].as_str().filter(|token| !token.is_empty()) {
                let image = assets.resolve(image_token).ok_or(TextureError::Unsupported)?;
                if image.path != asset.path || image.importer != "image" { return Err(TextureError::Unsupported); }
            }
            nearest = [sampler["minfilter"] == "nearest", sampler["magfilter"] == "nearest"];
        }
        let image = self.image(source, &asset.path)?;
        let crop = [
            crop_field(metadata, "trimX", 0)?, crop_field(metadata, "trimY", 0)?,
            crop_field(metadata, "width", image.width())?, crop_field(metadata, "height", image.height())?,
        ];
        let [x, y, width, height] = crop;
        if width == 0 || height == 0 || x.checked_add(width).is_none_or(|end| end > image.width()) || y.checked_add(height).is_none_or(|end| end > image.height()) {
            return Err(TextureError::InvalidFrame);
        }
        let original_size = Vec2::new(number(metadata, "rawWidth", width as f32), number(metadata, "rawHeight", height as f32));
        let offset = Vec2::new(number(metadata, "offsetX", 0.0), number(metadata, "offsetY", 0.0));
        if !positive(original_size) || !offset.is_finite() { return Err(TextureError::InvalidFrame); }
        Ok(Frame { image, crop, original_size, offset, nearest })
    }

    pub(in crate::external_projects::cocos) fn image(&mut self, source: &Source, path: &str) -> Result<Arc<RgbaImage>, TextureError> {
        if let Some(cached) = self.images.get(path) { return cached.clone(); }
        let image = self.load(source, path);
        self.images.insert(path.to_owned(), image.clone());
        image
    }

    fn load(&mut self, source: &Source, path: &str) -> Result<Arc<RgbaImage>, TextureError> {
        let format = match ImageFormat::from_path(path) {
            Ok(format @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP)) => format,
            _ => return Err(TextureError::Unsupported),
        };
        let bytes = source.file(path).map_err(|_| TextureError::InvalidImage)?.ok_or(TextureError::InvalidImage)?;
        self.decode(&bytes, format)
    }

    fn rgba_size(&self, width: u32, height: u32) -> Result<u64, TextureError> {
        let size = u64::from(width).checked_mul(u64::from(height)).and_then(|pixels| pixels.checked_mul(4)).ok_or(TextureError::TooLarge)?;
        if size == 0 || size > MAX_DECODED_TEXTURE_BYTES || size > MAX_DECODED_GENERATION_BYTES.saturating_sub(self.decoded_bytes) {
            return Err(TextureError::TooLarge);
        }
        Ok(size)
    }

    pub(in crate::external_projects::cocos) fn reserve_rgba(&mut self, width: u32, height: u32) -> Result<(), TextureError> {
        self.decoded_bytes += self.rgba_size(width, height)?;
        Ok(())
    }

    fn decode(&mut self, bytes: &[u8], format: ImageFormat) -> Result<Arc<RgbaImage>, TextureError> {
        let reader = || {
            let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
            let mut limits = Limits::default();
            limits.max_alloc = Some(MAX_DECODED_TEXTURE_BYTES * 2);
            reader.limits(limits);
            reader
        };
        let (width, height) = reader().into_dimensions().map_err(image_error)?;
        let size = self.rgba_size(width, height)?;
        let image = reader().decode().map_err(image_error)?;
        self.decoded_bytes += size;
        Ok(Arc::new(image.into_rgba8()))
    }
}

fn image_error(error: image::ImageError) -> TextureError {
    if matches!(error, image::ImageError::Limits(_)) { TextureError::TooLarge } else { TextureError::InvalidImage }
}

fn crop_field(metadata: &serde_json::Value, key: &str, default: u32) -> Result<u32, TextureError> {
    let Some(value) = metadata.get(key) else { return Ok(default); };
    value.as_f64().filter(|value| *value >= 0.0 && *value <= f64::from(u32::MAX) && value.fract() == 0.0).map(|value| value as u32).ok_or(TextureError::InvalidFrame)
}

#[cfg(test)]
#[test]
fn external_preview_decodes_independent_images_with_shared_budget() {
    let mut cache = TextureCache::default();
    let image = image::DynamicImage::new_rgb8(3, 2);
    for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP] {
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).unwrap();
        let decoded = cache.decode(bytes.get_ref(), format).unwrap();
        assert_eq!(decoded.dimensions(), (3, 2));
        assert_eq!(decoded.get_pixel(0, 0)[3], 255);
    }
    assert_eq!(cache.decoded_bytes, 3 * 3 * 2 * 4);
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).unwrap();
    cache.decoded_bytes = MAX_DECODED_GENERATION_BYTES;
    assert!(matches!(cache.decode(bytes.get_ref(), ImageFormat::Png), Err(TextureError::TooLarge)));
}
