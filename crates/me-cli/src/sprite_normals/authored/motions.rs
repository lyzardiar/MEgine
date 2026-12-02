//! Strict build closure for the motions loaded by the 2D runtime.

use super::AuthoredSprites;
use me_anim::{anim2d::ClipRef, controller::AnimatorController};
use me_asset::{AnimationAssetIndex, ImporterKind, SpriteAssetIndex};
use me_ecs::World;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D};
use serde::Deserialize;
use std::{collections::BTreeSet, path::Path};

pub(crate) const ANIMATION_ERROR: &str = "AnimationAssetPreflightFailed";

impl AuthoredSprites {
    pub(super) fn collect_motions(&mut self, project: &Path, sprites: &SpriteAssetIndex, world: &mut World, drivers: &[AnimationDriver2D], for_build: bool) -> Result<(), String> {
        let failure = |error| format!("{ANIMATION_ERROR}: {error}");
        let animations = AnimationAssets2D::load(world, project).map_err(failure)?;
        if for_build {
            let index = AnimationAssetIndex::scan(project).map_err(failure)?;
            let mut include_clip = |clip: &ClipRef| {
                let path = index.resolve(clip.guid, &clip.path, ImporterKind::Animation2DClip).map_err(failure)?;
                animations.clip(clip).map_err(|error| failure(format!("{}: {error}", path.display())))?;
                let relative = crate::web_manifest::slash(path.strip_prefix(project).map_err(|error| failure(error.to_string()))?);
                if self.motions.insert(relative) {
                    validate_event_shape(path).map_err(failure)?;
                }
                Ok::<_, String>(())
            };
            let mut controllers = BTreeSet::new();
            for driver in drivers {
                match driver {
                    AnimationDriver2D::Unassigned => {}
                    AnimationDriver2D::Timeline(clip) => include_clip(clip)?,
                    AnimationDriver2D::Animator(reference) => {
                        let path = index.resolve(reference.guid, &reference.path, ImporterKind::AnimatorController).map_err(failure)?;
                        let controller = animations.controller(reference).map_err(|error| failure(format!("{}: {error}", path.display())))?;
                        controllers.insert(crate::web_manifest::slash(path.strip_prefix(project).map_err(|error| failure(error.to_string()))?));
                        for clip in reachable_clips(controller) { include_clip(clip)?; }
                    }
                }
            }
            self.motions.extend(controllers);
        }
        for reference in animations.sprite_references() {
            let context = |error| failure(format!("2D animation Sprite {:?} #{} ({}): {error}", reference.guid, reference.slice_id, reference.path));
            let source = sprites.resolve(reference.guid, &reference.path).map_err(|error| context(error.to_string()))?;
            self.add(sprites, source, reference.slice_id).map_err(context)?;
            if for_build && self.motions.insert(source.relative.clone()) {
                validate_pixels(&source.path).map_err(context)?;
            }
        }
        Ok(())
    }
}

pub(super) fn validate_pixels(path: &Path) -> Result<(), String> {
    image::ImageReader::open(path).and_then(|reader| reader.with_guessed_format()).map_err(|error| error.to_string())?
        .decode().map(|_| ()).map_err(|error| error.to_string())
}

// Keep reachability identical to AnimationAssets2D while the runtime's traversal is private.
fn reachable_clips(controller: &AnimatorController) -> Vec<&ClipRef> {
    let mut pending = vec![controller.default_state.as_str()];
    let mut seen = BTreeSet::new();
    let mut clips = Vec::new();
    while let Some(name) = pending.pop() {
        if !seen.insert(name) { continue; }
        let Some(state) = controller.states.iter().find(|state| state.name == name) else { continue; };
        clips.extend(state.motion_2d.as_ref());
        pending.extend(controller.transitions.iter().filter(|link| link.from_state == name || link.from_state == "Any State").map(|link| link.to_state.as_str()));
    }
    clips
}

// The baseline runtime predates clip event decoding. Check the event wire types
// without rejecting recoverable values or rewriting the serialized asset.
#[allow(dead_code)]
#[derive(Deserialize)]
struct Event {
    tick: u32,
    #[serde(default)]
    slot: u32,
    function: String,
    #[serde(default)]
    param: Param,
}

#[allow(dead_code)]
#[derive(Default, Deserialize)]
enum Param { #[default] None, Int(i32), Float(f32), Bool(bool), String(String) }

#[derive(Deserialize)]
struct EventSection { #[serde(default, rename = "events")] _events: Vec<Event> }

fn validate_event_shape(path: &Path) -> Result<(), String> {
    let error = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let source = std::fs::read_to_string(path).map_err(|err| error(&err))?;
    ron::from_str::<EventSection>(source.trim_start_matches('\u{feff}')).map_err(|err| error(&err))?;
    Ok(())
}
