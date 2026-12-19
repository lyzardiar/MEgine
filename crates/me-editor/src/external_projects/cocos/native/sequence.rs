//! Optional baked material ports. A new child and an ordinary editable
//! Animation2D clip replace a dynamically-created sprite. Runtime and Cook
//! only need the native sprite, metadata, clip and its scene-local binding.
use super::{
    convert::{blank_record, entity_id},
    error, ports, sprites,
};
use crate::external_projects::cocos::Scene;
use image::{ImageFormat, ImageReader, Limits};
use me_anim::{AnimationClip2D, Key2D, SpriteFrameRef, Track2D, TrackKind2D, WrapMode2D};
use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode};
use me_scene::{
    AnimationDriver2D, AnimationTarget2D, RectTransform, SceneAsset, SerializedAnimationBinding2D,
    SerializedAnimationPlayer2D, UiImage,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ImageSequence {
    owner_component: usize,
    name: String,
    timing: String,
    #[serde(default)]
    poster_frame: usize,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Clock {
    schema_version: u32,
    fps: u32,
    duration_seconds: f64,
    width: u32,
    height: u32,
    #[serde(rename = "loop")]
    looping: bool,
    logical_size: [f32; 2],
    pivot: [f32; 2],
    interpolation: String,
    alpha_mode: String,
    keys: Vec<Frame>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Frame {
    frame: usize,
    time_seconds: f64,
    path: String,
}

fn local_path(path: &str, suffix: &str) -> Result<PathBuf, String> {
    if !path.ends_with(suffix)
        || path.contains([':', '\\'])
        || path
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(format!(
            "Expected a relative sequence {suffix} file: {path}"
        ));
    }
    me_project::relative_path(Path::new(path)).map_err(error)
}

impl Clock {
    fn validate(&self, poster: usize) -> Result<u64, String> {
        let n = self.keys.len();
        if self.schema_version != 1
            || self.alpha_mode != "straight"
            || self.interpolation != "step"
            || !(1..=240).contains(&self.fps)
            || n > 4096
            || poster >= n
            || !(1..=4096).contains(&self.width)
            || !(1..=4096).contains(&self.height)
            || self.logical_size.iter().any(|&v| !v.is_finite() || v <= 0.)
            || self.pivot.iter().any(|v| !(0.0..=1.0).contains(v))
            || !self.duration_seconds.is_finite()
            || (self.duration_seconds * f64::from(self.fps) - n as f64).abs() > 1e-5
        {
            return Err("Invalid frame sequence layout, sampling or duration".into());
        }
        for (i, k) in self.keys.iter().enumerate() {
            if k.frame != i
                || !k.time_seconds.is_finite()
                || (k.time_seconds * f64::from(self.fps) - i as f64).abs() > 1e-5
            {
                return Err(format!("Missing or mistimed frame {i}"));
            }
            local_path(&k.path, ".png")?;
        }
        Ok(u64::from(self.width) * u64::from(self.height) * 4 * n as u64)
    }

    fn image(&self, input: &Path) -> Result<image::RgbaImage, String> {
        let bytes = ports::read_bytes(input, 32 * 1024 * 1024)?;
        let reader = || {
            let mut reader = ImageReader::with_format(Cursor::new(&bytes), ImageFormat::Png);
            let mut limits = Limits::default();
            limits.max_image_width = Some(self.width);
            limits.max_image_height = Some(self.height);
            limits.max_alloc = Some(128 * 1024 * 1024);
            reader.limits(limits);
            reader
        };
        if reader().into_dimensions().map_err(error)? != (self.width, self.height) {
            return Err(format!("Incorrect dimensions for {}", input.display()));
        }
        Ok(reader().decode().map_err(error)?.into_rgba8())
    }
}

pub(super) fn attach(
    project: &Path,
    folder: &Path,
    src: &Scene,
    scene: &mut SceneAsset,
    sequence: &ImageSequence,
    bytes_total: &mut u64,
) -> Result<Value, String> {
    let invalid = || {
        format!(
            "Invalid frame sequence owner {} in {}",
            sequence.owner_component, src.path
        )
    };
    let owner = src
        .component(sequence.owner_component)
        .filter(|v| v.enabled)
        .ok_or_else(invalid)?;
    let parent = entity_id(owner.node_index);
    let host = scene
        .entities
        .iter()
        .find(|e| e.stable_id == parent)
        .ok_or_else(invalid)?;
    let pivot = host.rect_transform.ok_or_else(invalid)?.pivot;
    let child_id =
        (1u64 << 50) | u64::from(u32::try_from(sequence.owner_component).map_err(|_| invalid())?);
    if scene.entities.iter().any(|e| e.stable_id == child_id)
        || sequence.name.trim().is_empty()
        || sequence.name.chars().any(char::is_control)
        || sequence.name.len() > 256
    {
        return Err(invalid());
    }
    let timing = folder.join(local_path(&sequence.timing, ".json")?);
    let clock: Clock =
        serde_json::from_slice(&ports::read_bytes(&timing, 2 * 1024 * 1024)?).map_err(error)?;
    *bytes_total = bytes_total
        .checked_add(clock.validate(sequence.poster_frame)?)
        .filter(|v| *v <= 512 * 1024 * 1024)
        .ok_or("Combined decoded frame sequences exceed 512 MiB")?;
    let root = timing.parent().ok_or_else(invalid)?;
    // Stable asset references across re-bakes. Duplicate images share a single
    // sprite; identical adjacent frames hold the previous stepped key.
    let mut hasher = blake3::Hasher::new();
    hasher.update(src.path.as_bytes());
    hasher.update(&child_id.to_le_bytes());
    let uid = hasher.finalize().to_hex();
    let mut sprites: HashMap<_, SpriteFrameRef> = HashMap::new();
    let mut keys: Vec<Key2D<SpriteFrameRef>> = Vec::new();
    let mut poster = None;
    for frame in &clock.keys {
        let rgba = clock.image(&root.join(local_path(&frame.path, ".png")?))?;
        let digest = blake3::hash(rgba.as_raw());
        let sprite = sprites.entry(digest);
        let value = match sprite {
            std::collections::hash_map::Entry::Occupied(e) => e.get().clone(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let relative = format!("assets/textures/Sequence_{uid}_{:04}.png", frame.frame);
                let mut meta = AssetMeta::for_path(&relative, ImporterKind::Sprite);
                meta.sprite.filter_mode = SpriteFilterMode::Linear;
                meta.sprite
                    .validate([clock.width, clock.height])
                    .map_err(error)?;
                sprites::write_texture(project, &relative, &rgba, &meta)?;
                e.insert(SpriteFrameRef {
                    sprite_guid: meta.guid,
                    sprite_path: relative,
                    sprite_slice_id: 0,
                })
                .clone()
            }
        };
        if frame.frame == sequence.poster_frame {
            poster = Some(value.clone());
        }
        if keys.last().is_none_or(|prev| prev.value != value) {
            keys.push(Key2D {
                tick: frame.frame as u32,
                value,
            });
        }
    }
    let key_count = keys.len();
    let clip = AnimationClip2D {
        name: sequence.name.clone(),
        ticks_per_second: clock.fps,
        duration_ticks: clock.keys.len() as u32,
        wrap_mode: if clock.looping {
            WrapMode2D::Loop
        } else {
            WrapMode2D::Once
        },
        tracks: vec![Track2D {
            slot: 1,
            kind: TrackKind2D::ImageFrame { keys },
        }],
        ..Default::default()
    };
    let relative = format!("assets/animations/Sequence_{uid}.anim2d.ron");
    let clip_ref = super::motion::save_clip(project, &clip.to_ron().map_err(error)?, &relative)?;
    let sprite = poster.ok_or_else(invalid)?;
    let mut child = blank_record();
    child.stable_id = child_id;
    child.name = sequence.name.clone();
    child.layer = host.layer;
    child.parent_id = Some(parent);
    child.sibling_index = scene
        .entities
        .iter()
        .filter(|e| e.parent_id == Some(parent))
        .map(|e| e.sibling_index)
        .max()
        .map_or(Some(0), |i| i.checked_add(1))
        .ok_or_else(invalid)?;
    child.rect_transform = Some(RectTransform {
        anchor_min: pivot,
        anchor_max: pivot,
        pivot: clock.pivot,
        size_delta: clock.logical_size,
        ..Default::default()
    });
    child.ui_image = Some(UiImage {
        sprite_guid: Some(sprite.sprite_guid),
        sprite_path: sprite.sprite_path,
        ..Default::default()
    });
    child.animation_player_2d = Some(SerializedAnimationPlayer2D {
        driver: AnimationDriver2D::Timeline(clip_ref),
        bindings: vec![SerializedAnimationBinding2D {
            slot: 1,
            target: AnimationTarget2D::Entity(child_id),
        }],
        ..Default::default()
    });
    scene.entities.push(child);
    Ok(
        json!({"type":"imageSequence","ownerComponent":sequence.owner_component,"sourceNode":owner.node_index,
        "entity":child_id,"clip":relative,"frames":clock.keys.len(),"fps":clock.fps,
        "spriteCount":sprites.len(),"keyCount":key_count,"posterFrame":sequence.poster_frame}),
    )
}
