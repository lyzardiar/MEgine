//! Transcode Creator SpriteFrames into ordinary, editable project Sprite assets.

use super::super::assets::AssetCandidate;
use super::super::preview::textures::{Frame, TextureCache};
use super::super::references::ResolvedAsset;
use crate::external_projects::{Source, cocos::AssetIndex};
use image::{ImageFormat, RgbaImage};
use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode};
use me_base::{AssetGuid, ImageFillConfig, ImageFillMethod, SpriteDrawMode};
use me_scene::UiImage;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::Path;

const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Sprites {
    textures: TextureCache,
    imported: HashMap<(String, bool), Imported>,
    /// Publication failures cannot be downgraded to missing-resource diagnostics.
    pub(super) write_failure: Option<String>,
}

#[derive(Clone)]
struct Imported {
    guid: AssetGuid,
    path: String,
}

impl Sprites {
    pub(super) fn import(
        &mut self,
        project: &Path,
        source: &Source,
        assets: &AssetIndex,
        raw: &Value,
    ) -> Result<UiImage, String> {
        let (mode, fill) = draw_mode(raw)?;
        let token = raw["_spriteFrame"]["__uuid__"]
            .as_str()
            .ok_or("Sprite is missing its SpriteFrame UUID")?;
        let asset = match assets.resolve_typed(token, Some("cc.SpriteFrame")) {
            ResolvedAsset::Found(asset) => asset,
            _ => return Err(format!("Missing, ambiguous or invalid SpriteFrame {token}")),
        };
        let preserve_original =
            mode == SpriteDrawMode::Simple && raw["_isTrimmedMode"].as_bool() == Some(false);
        let key = (asset.id.clone(), preserve_original);

        if let Some(imported) = self.imported.get(&key).cloned() {
            if mode == SpriteDrawMode::Sliced {
                let frame = self.frame(assets, source, asset)?;
                sprite_border(asset, [frame.crop[2], frame.crop[3]])?;
            }
            return Ok(image_component(&imported, mode, fill));
        }

        let frame = self.frame(assets, source, asset)?;
        let border = sprite_border(asset, [frame.crop[2], frame.crop[3]]);
        if mode == SpriteDrawMode::Sliced && border.is_err() {
            return Err(border.unwrap_err());
        }
        let cropped = frame_image(&frame, preserve_original)?;
        let path = texture_path(asset, preserve_original);
        let mut meta = AssetMeta::for_path(&path, ImporterKind::Sprite);
        meta.sprite.filter_mode = if frame.nearest == [true; 2] {
            SpriteFilterMode::Nearest
        } else {
            SpriteFilterMode::Linear
        };
        if !preserve_original {
            meta.sprite.border = border.unwrap_or([0.0; 4]);
        }
        meta.sprite
            .validate([cropped.width(), cropped.height()])
            .map_err(|error| error.to_string())?;
        write_texture(project, &path, &cropped, &meta).inspect_err(|error| {
            self.write_failure = Some(error.clone());
        })?;
        let imported = Imported {
            guid: meta.guid,
            path,
        };
        let image = image_component(&imported, mode, fill);
        self.imported.insert(key, imported);
        Ok(image)
    }

    fn frame(
        &mut self,
        assets: &AssetIndex,
        source: &Source,
        asset: &AssetCandidate,
    ) -> Result<Frame, String> {
        self.textures
            .frame(assets, source, asset)
            .map_err(|error| format!("{} ({}): {}", asset.path, error.code(), error.message()))
    }
}

fn image_component(imported: &Imported, mode: SpriteDrawMode, fill: ImageFillConfig) -> UiImage {
    UiImage {
        sprite_guid: Some(imported.guid),
        sprite_path: imported.path.clone(),
        draw_mode: mode,
        fill,
        ..Default::default()
    }
}

fn draw_mode(raw: &Value) -> Result<(SpriteDrawMode, ImageFillConfig), String> {
    if !raw["_customMaterial"].is_null() || !raw["_atlas"].is_null() {
        return Err("Sprite uses a custom material or SpriteAtlas".into());
    }
    if raw["_useGrayscale"].as_bool() == Some(true) {
        return Err("Sprite uses the grayscale material mode".into());
    }
    if raw["_srcBlendFactor"].as_u64().unwrap_or(2) != 2
        || raw["_dstBlendFactor"].as_u64().unwrap_or(4) != 4
    {
        return Err("Sprite uses non-standard alpha blending".into());
    }

    let default_fill = ImageFillConfig::default();
    match raw["_type"].as_u64().unwrap_or(0) {
        0 => Ok((SpriteDrawMode::Simple, default_fill)),
        1 => Ok((SpriteDrawMode::Sliced, default_fill)),
        3 => Ok((SpriteDrawMode::Filled, edge_fill(raw)?)),
        mode => Err(format!("Unsupported Cocos Sprite type {mode}")),
    }
}

fn edge_fill(raw: &Value) -> Result<ImageFillConfig, String> {
    let method = match raw["_fillType"].as_u64().unwrap_or(0) {
        0 => ImageFillMethod::Horizontal,
        1 => ImageFillMethod::Vertical,
        mode => return Err(format!("Unsupported Cocos Sprite fill type {mode}")),
    };
    let start = raw["_fillStart"].as_f64().unwrap_or(0.0);
    let end = start + raw["_fillRange"].as_f64().unwrap_or(0.0);
    if !start.is_finite() || !end.is_finite() {
        return Err("Sprite fill range is invalid".into());
    }
    let low = start.min(end).clamp(0.0, 1.0);
    let high = start.max(end).clamp(0.0, 1.0);
    let origin = if low == high || low == 0.0 {
        0
    } else if high == 1.0 {
        1
    } else {
        return Err("Sprite fill starts and ends inside the rectangle; native Image fill needs an edge origin".into());
    };
    Ok(ImageFillConfig {
        method,
        origin,
        amount: (high - low) as f32,
        clockwise: true,
    })
}

fn sprite_border(asset: &AssetCandidate, [width, height]: [u32; 2]) -> Result<[f32; 4], String> {
    let metadata = &asset.meta["userData"];
    let border = ["borderLeft", "borderBottom", "borderRight", "borderTop"].map(|key| {
        metadata
            .get(key)
            .map_or(0.0, |value| value.as_f64().unwrap_or(f64::NAN)) as f32
    });
    if border
        .iter()
        .any(|value| !value.is_finite() || *value < 0.0)
        || border[0] + border[2] > width as f32
        || border[1] + border[3] > height as f32
    {
        return Err(format!(
            "Invalid sliced SpriteFrame borders {:?} in {}",
            border, asset.path
        ));
    }
    Ok(border)
}

fn frame_image(frame: &Frame, preserve_original: bool) -> Result<RgbaImage, String> {
    let [x, y, width, height] = frame.crop;
    let cropped = image::imageops::crop_imm(frame.image.as_ref(), x, y, width, height).to_image();
    if !preserve_original {
        return Ok(cropped);
    }
    let original = frame.original_size.to_array().map(f64::from);
    if original
        .iter()
        .any(|size| *size < 1.0 || *size > f64::from(u32::MAX) || size.fract() != 0.0)
    {
        return Err("SpriteFrame original dimensions are invalid".into());
    }
    let [original_width, original_height] = original.map(|size| size as u32);
    let bytes = u64::from(original_width)
        .checked_mul(u64::from(original_height))
        .and_then(|pixels| pixels.checked_mul(4));
    if bytes.is_none_or(|bytes| bytes > MAX_IMAGE_BYTES) {
        return Err("SpriteFrame original dimensions exceed the 64 MiB image limit".into());
    }

    // Creator frame offsets use Y-up coordinates relative to the untrimmed center.
    // Image pixel rows run downward from the top-left.
    let left = (original[0] - f64::from(width)) * 0.5 + f64::from(frame.offset.x);
    let top = (original[1] - f64::from(height)) * 0.5 - f64::from(frame.offset.y);
    let position = [left, top].map(f64::round);
    if position
        .iter()
        .any(|value| !value.is_finite() || *value < 0.0)
        || (left - position[0]).abs() > 0.001
        || (top - position[1]).abs() > 0.001
        || position[0] + f64::from(width) > original[0]
        || position[1] + f64::from(height) > original[1]
    {
        return Err(
            "SpriteFrame trim offset does not describe an integral crop inside the original image"
                .into(),
        );
    }
    let mut image = RgbaImage::new(original_width, original_height);
    image::imageops::replace(&mut image, &cropped, position[0] as i64, position[1] as i64);
    Ok(image)
}

fn texture_path(asset: &AssetCandidate, preserve_original: bool) -> String {
    let stem = Path::new(&asset.path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("sprite");
    let stem: String = stem
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .take(48)
        .collect();
    let variant = if preserve_original {
        "original"
    } else {
        "crop"
    };
    let hash = AssetGuid::from_hash(format!("cocos-sprite:{}:{variant}", asset.id).as_bytes());
    format!("assets/textures/sprite-{stem}-{hash}.png")
}

pub(in crate::external_projects::cocos) fn write_texture(
    project: &Path,
    path: &str,
    image: &RgbaImage,
    meta: &AssetMeta,
) -> Result<(), String> {
    let relative = Path::new(path);
    let folder = match relative.parent() {
        Some(p) if p == Path::new("assets/textures") => "textures",
        Some(p) if p == Path::new("assets/spine") => "spine",
        _ => return Err("Invalid generated texture folder".into()),
    };
    if !path.ends_with(".png") || path.contains([':', '\\']) {
        return Err("Invalid generated texture file name".into());
    }
    let mut directory = project.canonicalize().map_err(|error| error.to_string())?;
    for name in ["assets", folder] {
        directory.push(name);
        match fs::create_dir(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
        if directory
            .canonicalize()
            .map_err(|error| error.to_string())?
            != directory
        {
            return Err("Generated texture directory resolves outside its staging location".into());
        }
    }
    let path = directory.join(
        relative
            .file_name()
            .ok_or("Missing generated texture filename")?,
    );
    let sidecar = AssetMeta::sidecar_path(&path);
    let metadata = ron::ser::to_string_pretty(meta, ron::ser::PrettyConfig::default())
        .map_err(|error| error.to_string())?;
    // Reserve both paths exclusively. If either already exists, preserve it.
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let mut sidecar_file = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&sidecar)
    {
        Ok(file) => file,
        Err(error) => {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(format!("{}: {error}", sidecar.display()));
        }
    };
    let mut writer = BufWriter::new(file);
    let result = image
        .write_to(&mut writer, ImageFormat::Png)
        .map_err(|error| error.to_string())
        .and_then(|_| writer.flush().map_err(|error| error.to_string()))
        .and_then(|_| {
            sidecar_file
                .write_all(metadata.as_bytes())
                .map_err(|error| error.to_string())
        });
    drop(writer);
    drop(sidecar_file);
    if let Err(error) = result {
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&sidecar);
        return Err(format!(
            "Could not write generated Sprite {}: {error}",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use me_base::Vec2;
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn trimmed_frame_uses_crop_and_untrimmed_restores_creator_offset() {
        let mut source = RgbaImage::new(6, 5);
        source.put_pixel(3, 2, Rgba([250, 5, 8, 193]));
        let frame = Frame {
            image: Arc::new(source),
            crop: [2, 1, 2, 2],
            original_size: Vec2::new(6.0, 6.0),
            offset: Vec2::new(1.0, 1.0),
            nearest: [false; 2],
        };
        let crop = frame_image(&frame, false).unwrap();
        assert_eq!(crop.dimensions(), (2, 2));
        assert_eq!(crop.get_pixel(1, 1), &Rgba([250, 5, 8, 193]));
        let original = frame_image(&frame, true).unwrap();
        assert_eq!(original.dimensions(), (6, 6));
        assert_eq!(original.get_pixel(4, 2), &Rgba([250, 5, 8, 193]));
        assert_eq!(original.get_pixel(2, 2), &Rgba([0; 4]));
    }

    #[test]
    fn sprite_references_get_stable_distinct_paths_and_borders() {
        let asset = AssetCandidate {
            id: "sprite-frame-id".into(),
            path: "assets/图集/UI.png".into(),
            importer: "sprite-frame".into(),
            metadata_field: "uuid".into(),
            meta: json!({"userData": {"borderLeft": 2, "borderBottom": 3, "borderRight": 5, "borderTop": 7}}),
        };
        assert_eq!(texture_path(&asset, false), texture_path(&asset, false));
        assert_ne!(texture_path(&asset, false), texture_path(&asset, true));
        assert_eq!(
            sprite_border(&asset, [20, 20]).unwrap(),
            [2.0, 3.0, 5.0, 7.0]
        );
        assert!(sprite_border(&asset, [6, 20]).is_err());
    }

    #[test]
    fn edge_fills_retain_width_and_direction() {
        let fill =
            edge_fill(&json!({"_fillType": 1, "_fillStart": 1.0, "_fillRange": -0.25})).unwrap();
        assert_eq!(fill.method, ImageFillMethod::Vertical);
        assert_eq!(fill.origin, 1);
        assert_eq!(fill.amount, 0.25);
        assert!(edge_fill(&json!({"_fillType": 0, "_fillStart": 0.2, "_fillRange": 0.4})).is_err());
    }

    #[test]
    fn generated_sprite_and_sidecar_are_native_and_cannot_be_replaced() {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts/E499/sprite-import");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
        let relative = "assets/textures/sprite-fixture.png";
        let path = stage.path().join(relative);
        let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
        meta.sprite.border = [1.0; 4];
        let image = RgbaImage::from_pixel(3, 3, Rgba([7, 17, 27, 37]));
        write_texture(stage.path(), relative, &image, &meta).unwrap();
        let restored = AssetMeta::read(&path, relative, ImporterKind::Sprite).unwrap();
        assert_eq!(restored.guid, meta.guid);
        assert_eq!(restored.sprite.border, meta.sprite.border);
        assert_eq!(image::open(&path).unwrap().into_rgba8(), image);
        let replacement = RgbaImage::new(1, 1);
        assert!(write_texture(stage.path(), relative, &replacement, &meta).is_err());
        assert_eq!(image::open(&path).unwrap().into_rgba8(), image);
        assert!(write_texture(stage.path(), "assets/outside.png", &image, &meta).is_err());
        assert!(!stage.path().join("assets/outside.png").exists());
    }
}
