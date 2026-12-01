//! Build preflight for the motions frozen by the 2D animation runtime.

use super::AuthoredSprites;
use crate::build_cmd::BuildError;
use me_anim::anim2d::ClipRef;
use me_asset::{AnimationAssetIndex, ImporterKind, SpriteAssetIndex};
use me_base::AssetGuid;
use me_ecs::World;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D};
use serde::Deserialize;
use std::{collections::BTreeSet, path::Path};

impl AuthoredSprites {
    pub(super) fn collect_motions(&mut self, project: &Path, sprites: &SpriteAssetIndex, world: &mut World, drivers: &[AnimationDriver2D], for_build: bool) -> Result<(), BuildError> {
        let failure = |message| if for_build { BuildError::animation(message) } else { BuildError::from(message) };
        let animations = AnimationAssets2D::load(world, project).map_err(failure)?;
        if for_build {
            self.animation_sources = motion_files(project, &animations, drivers).map_err(failure)?;
        }
        for reference in animations.sprite_references() {
            let context = |error| failure(format!("2D animation Sprite {:?} #{} ({}): {error}", reference.guid, reference.slice_id, reference.path));
            let source = sprites.resolve(reference.guid, &reference.path).map_err(|error| context(error.to_string()))?;
            self.add(sprites, source, reference.slice_id).map_err(context)?;
            if for_build && self.animation_sources.insert(source.relative.clone()) {
                // Runtime source preflight checks dimensions. Packaging must also reject corrupt pixel data.
                let image = image::ImageReader::open(&source.path).and_then(|reader| reader.with_guessed_format())
                    .map_err(|error| context(error.to_string()))?;
                image.decode().map_err(|error| context(error.to_string()))?;
            }
        }
        Ok(())
    }
}

fn motion_files(project: &Path, assets: &AnimationAssets2D, drivers: &[AnimationDriver2D]) -> Result<BTreeSet<String>, String> {
    let index = AnimationAssetIndex::scan(project)?;
    let relative = |guid: AssetGuid, importer| {
        let path = index.resolve(guid, "", importer)?;
        let path = path.strip_prefix(project).map_err(|error| format!("2D motion {}: {error}", path.display()))?;
        Ok::<_, String>(path.to_string_lossy().replace('\\', "/"))
    };
    let mut files = BTreeSet::new();
    let mut clips = BTreeSet::new();
    let mut include_clip = |clip: &ClipRef, direct: bool| {
        match assets.clip(clip) {
            Ok(_) => { clips.insert(relative(clip.guid, ImporterKind::Animation2DClip)?); }
            // AnimationAssets2D loads only reachable controller clips and retains their errors.
            Err("motion is not configured in this session") if !direct => {}
            Err(error) => return Err(format!("2D animation clip {} ({}): {error}", clip.guid, clip.path)),
        }
        Ok(())
    };
    for driver in drivers {
        match driver {
            AnimationDriver2D::Unassigned => {}
            AnimationDriver2D::Timeline(clip) => include_clip(clip, true)?,
            AnimationDriver2D::Animator(reference) => {
                let controller = assets.controller(reference)
                    .map_err(|error| format!("2D animation controller {} ({}): {error}", reference.guid, reference.path))?;
                files.insert(relative(reference.guid, ImporterKind::AnimatorController)?);
                for clip in controller.states.iter().filter_map(|state| state.motion_2d.as_ref()) {
                    include_clip(clip, false)?;
                }
            }
        }
    }
    for clip in clips {
        let source = std::fs::read_to_string(project.join(&clip)).map_err(|error| format!("{clip}: {error}"))?;
        ron::from_str::<ClipEventFields>(&source).map_err(|error| format!("{clip}: invalid 2D clip events: {error}"))?;
        files.insert(clip);
    }
    Ok(files)
}

// The build baseline predates the runtime event field. Check its wire types while leaving
// per-event business validation, diagnostics and slot resolution to the runtime.
#[derive(Deserialize)]
struct ClipEventFields {
    #[serde(default, rename = "events")]
    _events: Vec<ClipEventFieldsEntry>,
}

#[derive(Deserialize)]
struct ClipEventFieldsEntry {
    #[serde(rename = "tick")]
    _tick: u32,
    #[serde(default, rename = "slot")]
    _slot: u32,
    #[serde(rename = "function")]
    _function: String,
    #[serde(default, rename = "param")]
    _param: ClipEventParam,
}

#[derive(Default, Deserialize)]
#[allow(dead_code)]
enum ClipEventParam {
    #[default]
    None,
    Int(i32),
    Float(f32),
    Bool(bool),
    String(String),
}
