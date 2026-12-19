//! Data shared between validation and presentation for one scene transition.
use me_ecs::World;
use me_render::{
    SpriteRenderer,
    sprite_assets::{SpriteAssets, SpriteReference},
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

struct CheckedSprites {
    project: PathBuf,
    frames: BTreeSet<SpriteReference>,
}

pub(super) fn validate(
    world: &mut World,
    project: &Path,
    frames: BTreeSet<SpriteReference>,
    single: bool,
) -> Result<(), String> {
    let sprites: BTreeSet<_> = world
        .query::<&SpriteRenderer>()
        .iter(world)
        .map(|sprite| SpriteReference {
            guid: sprite.sprite_guid,
            path: sprite.sprite_path.clone(),
            slice_id: sprite.sprite_slice_id,
        })
        .filter(|reference| !reference.is_empty())
        .collect();
    if !frames.is_empty() || !sprites.is_empty() {
        let mut assets = SpriteAssets::open(project)?;
        for reference in frames.union(&sprites) {
            assets.validate_source(reference)?;
        }
    }
    // Additive transitions append surviving entities after validation. Their
    // combined world needs its own pass, including the original scene's tracks.
    if single {
        world.insert_non_send(CheckedSprites {
            project: project.to_owned(),
            frames,
        });
    }
    Ok(())
}

/// Consume the animation bindings of a validated Single transition. The
/// scratch world is discarded on failure. The committed runtime uses the
/// matching AnimationAssets2D already held by the scene transaction.
pub fn take_checked_animation_sprites(
    world: &mut World,
    project: &Path,
) -> Option<BTreeSet<SpriteReference>> {
    let checked = world.get_non_send::<CheckedSprites>()?;
    if checked.project != project {
        return None;
    }
    world
        .remove_non_send::<CheckedSprites>()
        .map(|value| value.frames)
}
