//! Explicit, prefab-independent Spine clips for resources.load. The recipe key
//! identifies the source skeleton and animation; no recipe string is opened.
use super::{Converter, ScriptSprite, canonical_uuid, error};
use crate::external_projects::cocos::{
    native::sprites::write_texture, preview::native_spine::script::{Playback, Poses},
};
use image::RgbaImage;
use me_asset::{AssetMeta, ImporterKind, SpriteMode};
use me_base::AssetGuid;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

#[cfg(test)]
mod tests;

const MAX_CLIPS: usize = 64;
const MAX_FRAMES: usize = 1024;
const MAX_OUTPUT_BYTES: u64 = 128 * 1024 * 1024;
const PAGE_EDGE: u32 = 2048;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::external_projects::cocos::native) struct ScriptSpineClip {
    path: String,
    #[serde(default)]
    alias: Option<String>,
    #[serde(default)]
    pose_only: bool,
    uuid: String,
    animation: String,
    fps: u32,
    size: [u32; 2],
    center: [f32; 2],
    pixels_per_unit: f32,
    #[serde(default = "default_skin")]
    skin: String,
    #[serde(rename = "loop", default = "default_loop")]
    looping: bool,
}

impl ScriptSpineClip {
    fn resource(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.path)
    }

    fn diagnostic(&self, reason: String) -> String {
        format!("Spine {} (skin {}, resource {}): {reason}", self.path, self.skin, self.resource())
    }

    // A component can serialize a reference to a skeleton outside resources/.
    // Require an explicit lookup alias for such clips. The full source path
    // must still match the UUID-resolved catalog entry, never a disk lookup.
    fn matches_source(&self, asset_path: &str) -> bool {
        let Some(root) = asset_path.strip_suffix(".json") else {
            return false;
        };
        let Some((source, _)) = self.path.rsplit_once('/') else {
            return false;
        };
        if let Some(relative) = root.strip_prefix("assets/resources/") {
            return source == relative;
        }
        self.alias.is_some() && root.starts_with("assets/") && source == root
    }

    fn sample<'a>(
        &self,
        catalog: &'a super::super::catalog::Catalog,
    ) -> Result<(&'a str, Poses), String> {
        let asset = catalog
            .assets
            .resolve(&self.uuid)
            .filter(|asset| asset.importer == "spine-data" && asset.metadata_field == "uuid")
            .ok_or_else(|| format!("Missing or ambiguous Spine data for {}", self.path))?;
        if !self.matches_source(&asset.path) {
            return Err(format!(
                "Spine UUID and resource path disagree: {}",
                self.path
            ));
        }
        let raw = json!({"_skeletonData":{"__uuid__":asset.id},"defaultSkin":self.skin});
        let poses = Poses::sample(
            &catalog.source,
            &catalog.assets,
            &raw,
            &self.animation,
            self.fps,
            self.playback(),
            self.pixels_per_unit,
        )
        .map_err(|err| self.diagnostic(err))?;
        Ok((&asset.id, poses))
    }

    fn playback(&self) -> Playback {
        if self.pose_only { Playback::Portrait } else if self.looping { Playback::Loop } else { Playback::Once }
    }
}

fn valid_root(path: &str, suffix_bytes: usize) -> bool {
    path.len() + suffix_bytes <= 512
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && !path.split('/').any(|part| part.is_empty() || part == ".")
        && me_project::relative_path(Path::new(path)).is_ok()
}

fn default_skin() -> String {
    "default".into()
}
fn default_loop() -> bool {
    true
}

pub(in crate::external_projects::cocos::native) fn validate_spine(
    clips: &[ScriptSpineClip],
    sprites: &[ScriptSprite],
) -> Result<(), String> {
    if clips.len() > MAX_CLIPS {
        return Err(format!("scriptSpineClips exceeds {MAX_CLIPS} clips"));
    }
    let mut roots = HashSet::new();
    for clip in clips {
        if !valid_root(&clip.path, 4)
            || !valid_root(clip.resource(), if clip.pose_only { "/spriteFrame".len() } else { 4 })
            || (!clip.pose_only && !clip.resource().contains('/'))
            || clip.path.rsplit_once('/').map(|(_, name)| name) != Some(clip.animation.as_str())
            || clip.animation.trim().is_empty()
            || clip.animation.len() > 256
            || clip.skin.trim().is_empty()
            || clip.skin.len() > 256
            || clip.uuid.contains('@')
            || canonical_uuid(&clip.uuid).is_none()
            || !(1..=60).contains(&clip.fps)
            || clip.size.iter().any(|edge| !(1..=1024).contains(edge))
            || clip
                .center
                .iter()
                .any(|n| !n.is_finite() || n.abs() > 1_000_000.)
            || !(0.001..=16.).contains(&clip.pixels_per_unit)
            || !roots.insert(clip.resource().to_lowercase())
        {
            return Err(format!(
                "Invalid or duplicate scriptSpineClips selection: {}",
                clip.path
            ));
        }
    }
    for sprite in sprites {
        if let Some((root, _)) = sprite.path.rsplit_once('/')
            && roots.contains(&root.to_lowercase())
        {
            return Err(format!(
                "Conflicting scriptSpineClips resource: {}",
                sprite.path
            ));
        }
    }
    Ok(())
}

// A single page has at most 16 MiB of RGBA storage. Use one transparent
// pixel of padding per side and minimize unused cells on the last page.
fn pages([width, height]: [u32; 2], count: usize) -> Vec<([u32; 2], u32, usize)> {
    let [w, h] = [width + 2, height + 2];
    let cols = PAGE_EDGE / w;
    let rows = PAGE_EDGE / h;
    let capacity = (cols * rows) as usize;
    (0..count)
        .step_by(capacity)
        .map(|start| {
            let n = (count - start).min(capacity) as u32;
            let columns = (n.div_ceil(rows)..=cols.min(n))
                .min_by_key(|&c| {
                    let r = n.div_ceil(c);
                    (c * r, (c * w).max(r * h))
                })
                .unwrap_or(cols);
            ([columns * w, n.div_ceil(columns) * h], columns, n as usize)
        })
        .collect()
}

pub(super) fn import(
    converter: &Converter<'_>,
    clips: &[ScriptSpineClip],
    by_path: &mut BTreeMap<String, Value>,
    atlas_keys: &mut Vec<String>,
) -> Result<BTreeMap<String, Value>, String> {
    let mut timing = BTreeMap::new();
    let catalog = converter.catalog;
    let mut bytes_left = MAX_OUTPUT_BYTES;
    let mut frames_left = MAX_FRAMES;
    for clip in clips {
        let (asset_id, poses) = clip.sample(catalog)?;
        let resource = clip.resource();
        if !clip.pose_only {
            timing.insert(
                resource.to_owned(),
                json!({
                    "fps":clip.fps,"loop":clip.looping,"duration":poses.duration()
                }),
            );
        }
        frames_left = frames_left
            .checked_sub(poses.len())
            .ok_or("scriptSpineClips exceeds 1024 frames")?;
        let layout = pages(clip.size, poses.len());
        for &([w, h], _, _) in &layout {
            bytes_left = bytes_left
                .checked_sub(u64::from(w) * u64::from(h) * 4)
                .ok_or("scriptSpineClips sheets exceed 128 MiB")?;
        }
        let hash =
            AssetGuid::from_hash(format!("cocos-spine:{}:{}", asset_id, resource).as_bytes());
        let [width, height] = clip.size;
        let mut index = 0;
        let mut visible = false;
        for (page, (size, cols, count)) in layout.into_iter().enumerate() {
            let path = format!("assets/spine/Script_{hash}_{page:02}.png");
            let mut meta = AssetMeta::for_path(&path, ImporterKind::Sprite);
            meta.sprite.mode = SpriteMode::Multiple;
            let mut sheet = RgbaImage::new(size[0], size[1]);
            for local in 0..count as u32 {
                catalog
                    .source
                    .check_cancelled()
                    .map_err(|e| format!("Spine import cancelled: {e:?}"))?;
                let frame = poses
                    .render(index, clip.size, clip.center, clip.pixels_per_unit)
                    .map_err(|err| clip.diagnostic(format!("frame {index}: {err}")))?;
                visible |= frame.pixels().any(|pixel| pixel[3] != 0);
                let x = local % cols * (width + 2) + 1;
                let y = local / cols * (height + 2) + 1;
                image::imageops::replace(&mut sheet, &frame, i64::from(x), i64::from(y));
                let slice = meta
                    .sprite
                    .add_slice(format!("Pose {index:03}"), [x, y, width, height])
                    .map_err(error)?;
                let key = if clip.pose_only {
                    format!("{resource}/spriteFrame")
                } else {
                    format!("{resource}/{index:03}")
                };
                let row = json!({"spritePath":path,"spriteGuid":meta.guid.to_string(),"spriteSliceId":slice});
                if by_path.insert(key.clone(), row).is_some() {
                    return Err(format!("Duplicate Spine frame key: {key}"));
                }
                if !clip.pose_only { atlas_keys.push(key); }
                index += 1;
            }
            meta.sprite.validate(size).map_err(error)?;
            write_texture(converter.project, &path, &sheet, &meta)?;
        }
        if !visible {
            return Err(format!(
                "No visible pixels on the selected Spine canvas: {}",
                clip.path
            ));
        }
    }
    Ok(timing)
}
