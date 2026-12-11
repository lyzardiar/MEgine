//! Strict package preflight for the motions and Sprite sources loaded by Anim2D.

use super::AuthoredSprites;
use me_asset::{AnimationAssetIndex, ImporterKind, SpriteAssetIndex};
use me_base::AssetGuid;
use me_ecs::World;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D, reachable_clips};
use std::{collections::BTreeSet, path::Path};

impl AuthoredSprites {
    pub(super) fn collect_strict_motions(&mut self, project: &Path, sprites: &SpriteAssetIndex, world: &mut World, drivers: &[AnimationDriver2D]) -> Result<(), String> {
        let assets = AnimationAssets2D::load(world, project)?;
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

                    assets.validate_controller_blend_trees(reference.guid, controller)?;
                    assets.validate_override_layer(reference.guid, controller)?;
                    for clip in reachable_clips(controller) { include_clip(&clip)?; }
                }
            }
        }
        motions.extend(controllers);
        self.animation_sources = motions.clone();
        self.motions = motions;

        self.collect_motion_sprites(sprites, &assets)
    }

    pub(super) fn collect_motion_sprites(&mut self, sprites: &SpriteAssetIndex, assets: &AnimationAssets2D) -> Result<(), String> {
        for reference in assets.sprite_references() {
            let context = |error| assets.sprite_preflight_error(reference, error);
            let source = sprites.resolve(reference.guid, &reference.path).map_err(|error| context(error.to_string()))?;
            self.add(sprites, source, reference.slice_id).map_err(context)?;
            if self.animation_sources.insert(source.relative.clone()) {
                // Dimensions alone can succeed for a truncated pixel payload.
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
