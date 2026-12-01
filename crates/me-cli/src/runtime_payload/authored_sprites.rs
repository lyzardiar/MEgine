//! SpriteRenderer and future animation frames in the Player's authored scene set.

use super::{SceneArchive, is_scene_file};
use me_asset::{SpriteAssetIndex, SpriteAssetSource, SpriteKey};
use me_ecs::World;
use me_render::sprite_assets::SpriteReference;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D};
use std::{collections::BTreeSet, path::Path};

pub(super) fn collect(project: &Path, archive: &SceneArchive, startup: &Path, sprites: &SpriteAssetIndex, keys: &mut BTreeSet<SpriteKey>) -> Result<bool, String> {
    let mut drivers = World::new();
    for (path, scene) in &archive.scenes {
        let is_startup = path == startup || (is_scene_file(path, ".mscene.ron") && path.with_extension("bin") == startup);
        for record in &scene.entities {
            if let Some(sprite) = &record.sprite {
                let reference = SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id };
                if !reference.is_empty() {
                    let context = |err| format!("{}: entity {} ({}) SpriteRenderer: {err}", path.display(), record.stable_id, record.name);
                    // Legacy secondary archives may remain in the package with external Sprite references.
                    match sprites.resolve(reference.guid, &reference.path) {
                        Ok(source) => { keys.insert(validate(sprites, source, reference.slice_id).map_err(context)?); }
                        Err(error) if is_startup => return Err(context(error.to_string())),
                        Err(_) => {}
                    }
                }
            }
            if let Some(player) = &record.animation_player_2d && player.driver != AnimationDriver2D::Unassigned {
                drivers.spawn(player.resolve(|_| None));
            }
        }
    }
    let has_motions = drivers.entities().len() != 0;
    if has_motions {
        let animations = AnimationAssets2D::load(&mut drivers, project)?;
        for reference in animations.sprite_references() {
            let context = |err| format!("2D animation Sprite {:?} #{} ({}): {err}", reference.guid, reference.slice_id, reference.path);
            let source = sprites.resolve(reference.guid, &reference.path).map_err(|err| context(err.to_string()))?;
            keys.insert(validate(sprites, source, reference.slice_id).map_err(context)?);
        }
    }
    Ok(has_motions)
}

fn validate(sprites: &SpriteAssetIndex, source: &SpriteAssetSource, slice_id: u32) -> Result<SpriteKey, String> {
    sprites.resolve(Some(source.meta.guid), "").map_err(|err| err.to_string())?;
    let size = source.dimensions().map_err(|err| format!("{}: {err}", source.relative))?;
    source.meta.sprite.region(size, slice_id).map_err(|err| format!("{}: {err}", source.relative))?;
    Ok(SpriteKey { guid: source.meta.guid, slice_id })
}
