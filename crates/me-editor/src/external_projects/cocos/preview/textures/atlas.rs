//! Creator stores the atlas layout in the indexed .plist.meta. Never interpret
//! plist XML or use a filename from the metadata to open the texture.
use super::{
    Arc, AssetCandidate, AssetIndex, Frame, MAX_DECODED_TEXTURE_BYTES, Source, TextureCache,
    TextureError::{self, InvalidAtlas, InvalidFrame},
    Vec2, crop_field,
};
use image::imageops;
use serde_json::Value;
use std::path::Path;

fn resolve<'a>(assets: &'a AssetIndex, token: &Value) -> Result<&'a AssetCandidate, TextureError> {
    token
        .as_str()
        .and_then(|id| assets.resolve(id))
        .ok_or(InvalidAtlas)
}

fn child_of(child: &AssetCandidate, parent: &AssetCandidate) -> bool {
    let Some((base, suffix)) = child.id.split_once('@') else {
        return false;
    };
    base == parent.id
        && child.path == parent.path
        && parent.metadata_field == "uuid"
        && child.metadata_field == format!("subMetas.{suffix}.uuid")
        && child.meta.get("id").is_none_or(|id| id == suffix)
}

fn atlas_texture<'a>(
    assets: &'a AssetIndex,
    frame: &AssetCandidate,
) -> Result<&'a AssetCandidate, TextureError> {
    let data = &frame.meta["userData"];
    let atlas = resolve(assets, &data["atlasUuid"])?;
    let sheet = &atlas.meta["userData"];
    if atlas.importer != "sprite-atlas"
        || frame.importer != "sprite-frame"
        || !child_of(frame, atlas)
        || sheet["format"] != 3
        || sheet
            .get("uuid")
            .is_some_and(|id| id != &atlas.meta["uuid"])
        || data["isUuid"] != true
        || data.get("meshType").is_some_and(|kind| kind != 0)
        || ["flipUVX", "flipUVY", "isFlipUVX", "isFlipUVY"]
            .iter()
            .any(|key| data.get(*key).is_some_and(|flag| flag != false))
    {
        return Err(InvalidAtlas);
    }

    let texture = resolve(assets, &sheet["textureUuid"])?;
    let sampler = &texture.meta["userData"];
    let image = resolve(assets, &sampler["imageUuidOrDatabaseUri"])?;
    let path = Path::new(&image.path);
    if texture.importer != "texture"
        || image.importer != "image"
        || !child_of(texture, image)
        || sampler["isUuid"] != true
        || resolve(assets, &data["imageUuidOrDatabaseUri"])?.id != texture.id
        || path.parent() != Path::new(&atlas.path).parent()
        || path.file_name().and_then(|name| name.to_str()) != sheet["atlasTextureName"].as_str()
    {
        return Err(InvalidAtlas);
    }
    Ok(texture)
}

impl TextureCache {
    pub(in crate::external_projects::cocos) fn atlas_frame(
        &mut self,
        assets: &AssetIndex,
        source: &Source,
        asset: &AssetCandidate,
    ) -> Result<Frame, TextureError> {
        let texture = atlas_texture(assets, asset)?;
        let sampler = &texture.meta["userData"];
        let data = &asset.meta["userData"];
        let rotated = data["rotated"].as_bool().ok_or(InvalidFrame)?;
        let x = crop_field(data, "trimX", u32::MAX)?;
        let y = crop_field(data, "trimY", u32::MAX)?;
        let width = crop_field(data, "width", 0)?;
        let height = crop_field(data, "height", 0)?;
        let raw_width = crop_field(data, "rawWidth", 0)?;
        let raw_height = crop_field(data, "rawHeight", 0)?;
        if width == 0 || height == 0 || raw_width < width || raw_height < height {
            return Err(InvalidFrame);
        }
        if u64::from(raw_width) * u64::from(raw_height) > MAX_DECODED_TEXTURE_BYTES / 4 {
            return Err(TextureError::TooLarge);
        }
        let dx = data["offsetX"].as_f64().ok_or(InvalidFrame)?;
        let dy = data["offsetY"].as_f64().ok_or(InvalidFrame)?;
        // Offsets refer to the upright sprite's center, including half pixels
        // when trimming changes parity. The resulting pixel origin must be exact.
        for (margin, shift) in [(raw_width - width, dx), (raw_height - height, -dy)] {
            let start = f64::from(margin) * 0.5 + shift;
            if start.fract() != 0.0 || !(0.0..=f64::from(margin)).contains(&start) {
                return Err(InvalidFrame);
            }
        }

        let image = self.image(source, &texture.path)?;
        let (packed_w, packed_h) = if rotated {
            (height, width)
        } else {
            (width, height)
        };
        if x.checked_add(packed_w)
            .is_none_or(|end| end > image.width())
            || y.checked_add(packed_h)
                .is_none_or(|end| end > image.height())
        {
            return Err(InvalidFrame);
        }
        // Creator maps the sprite's bottom-left to the packed top-left.
        // Undo clockwise packing once, leaving trim and borders in logical axes.
        let (image, crop) = if rotated {
            let rect = imageops::crop_imm(image.as_ref(), x, y, packed_w, packed_h);
            (Arc::new(imageops::rotate270(&*rect)), [0, 0, width, height])
        } else {
            (image, [x, y, width, height])
        };
        Ok(Frame {
            image,
            crop,
            original_size: Vec2::new(raw_width as f32, raw_height as f32),
            offset: Vec2::new(dx as f32, dy as f32),
            nearest: [
                sampler["minfilter"] == "nearest",
                sampler["magfilter"] == "nearest",
            ],
        })
    }
}
