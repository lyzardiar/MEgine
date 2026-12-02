//! Resolve production animation assets and the Sprite frames used at runtime.

use super::AuthoredSprites;
use me_asset::{AnimationAssetIndex, ImporterKind, SpriteAssetIndex};
use me_base::AssetGuid;
use me_ecs::World;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D};
use std::{collections::BTreeSet, path::Path};

impl AuthoredSprites {
    pub(super) fn collect_motions(&mut self, project: &Path, sprites: &SpriteAssetIndex, world: &mut World, drivers: &[AnimationDriver2D], for_build: bool) -> Result<(), String> {
        let assets = AnimationAssets2D::load(world, project)?;
        if for_build { self.collect_motion_sources(project, &assets, drivers)?; }
        for reference in assets.sprite_references() {
            let context = |error| format!("2D animation Sprite {:?} #{} ({}): {error}", reference.guid, reference.slice_id, reference.path);
            let source = sprites.resolve(reference.guid, &reference.path).map_err(|error| context(error.to_string()))?;
            self.add(sprites, source, reference.slice_id).map_err(context)?;
            if for_build && self.motions.insert(source.relative.clone()) {
                // Dimensions alone can succeed for a truncated pixel payload.
                validate_pixels(&source.path).map_err(context)?;
            }
        }
        Ok(())
    }

    fn collect_motion_sources(&mut self, project: &Path, assets: &AnimationAssets2D, drivers: &[AnimationDriver2D]) -> Result<(), String> {
        let index = AnimationAssetIndex::scan(project)?;
        let relative = |guid: AssetGuid, hint: &str, importer| {
            let source = index.resolve(guid, hint, importer)?;
            let path = source.strip_prefix(project).map_err(|error| format!("2D motion {}: {error}", source.display()))?;
            Ok::<_, String>(crate::web_manifest::slash(path))
        };
        let mut motions = BTreeSet::new();
        let mut include_clip = |clip: &me_anim::ClipRef| {
            assets.clip(clip).map_err(|error| format!("2D animation clip {} ({}): {error}", clip.guid, clip.path))?;
            motions.insert(relative(clip.guid, &clip.path, ImporterKind::Animation2DClip)?);
            Ok::<_, String>(())
        };
        let mut controllers = BTreeSet::new();
        for driver in drivers {
            match driver {
                AnimationDriver2D::Unassigned => {}
                AnimationDriver2D::Timeline(clip) => include_clip(clip)?,
                AnimationDriver2D::Animator(reference) => {
                    let controller = assets.controller(reference).map_err(|error| format!("2D animation controller {} ({}): {error}", reference.guid, reference.path))?;
                    if !controllers.insert(relative(reference.guid, &reference.path, ImporterKind::AnimatorController)?) { continue; }

                    // Match AnimationAssets2D's default-state and Any State traversal.
                    let mut pending = vec![controller.default_state.as_str()];
                    let mut seen = BTreeSet::new();
                    while let Some(name) = pending.pop() {
                        if !seen.insert(name) { continue; }
                        let Some(state) = controller.states.iter().find(|state| state.name == name) else { continue; };
                        if let Some(clip) = &state.motion_2d { include_clip(clip)?; }
                        pending.extend(controller.transitions.iter().filter(|link| link.from_state == name || link.from_state == "Any State")
                            .map(|link| link.to_state.as_str()));
                    }
                }
            }
        }
        motions.extend(controllers);
        self.motions = motions;
        Ok(())
    }
}

pub(super) fn validate_pixels(path: &Path) -> Result<(), String> {
    image::ImageReader::open(path).and_then(|reader| reader.with_guessed_format()).map_err(|error| error.to_string())?
        .decode().map(|_| ()).map_err(|error| error.to_string())
}
