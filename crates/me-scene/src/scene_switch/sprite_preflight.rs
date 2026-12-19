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
    frames: Option<BTreeSet<SpriteReference>>,
    assets: Option<SpriteAssets>,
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
    let assets = if !frames.is_empty() || !sprites.is_empty() {
        let mut assets = SpriteAssets::open(project)?;
        for reference in frames.union(&sprites) {
            assets.validate_source(reference)?;
        }
        Some(assets)
    } else {
        None
    };
    // Additive transitions append surviving entities after validation. Their
    // combined world needs its own pass, including the original scene's tracks.
    if single {
        world.insert_non_send(CheckedSprites {
            project: project.to_owned(),
            frames: Some(frames),
            assets,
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
    checked(world, project)?.frames.take()
}

/// Move this transaction's CPU-only source resolver to the staged renderer.
/// No GPU slot or texture from the live scene is stored in the scratch world.
pub fn take_checked_sprite_assets(world: &mut World, project: &Path) -> Option<SpriteAssets> {
    checked(world, project)?.assets.take()
}

fn checked<'a>(world: &'a mut World, project: &Path) -> Option<me_ecs::Mut<'a, CheckedSprites>> {
    world
        .get_non_send_mut::<CheckedSprites>()
        .filter(|value| value.project == project)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn checked_sources_are_transaction_local_and_revalidate_next_switch() {
    use me_asset::{AssetMeta, ImporterKind};
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E534");
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let project = base.join(format!("sources-{}-{stamp}", std::process::id()));
    fs::create_dir_all(project.join("assets")).unwrap();
    let relative = "assets/source.png";
    let image = project.join(relative);
    image::RgbaImage::new(4, 4).save(&image).unwrap();
    let meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
    meta.write(&image).unwrap();
    let frame = SpriteReference {
        guid: Some(meta.guid),
        path: relative.into(),
        slice_id: 0,
    };
    let frames = BTreeSet::from([frame.clone()]);

    let mut scratch = World::new();
    validate(&mut scratch, &project, frames.clone(), true).unwrap();
    assert!(take_checked_sprite_assets(&mut scratch, &base).is_none());
    let mut sources = take_checked_sprite_assets(&mut scratch, &project).unwrap();
    assert!(take_checked_sprite_assets(&mut scratch, &project).is_none());
    assert_eq!(
        take_checked_animation_sprites(&mut scratch, &project).as_ref(),
        Some(&frames)
    );
    assert!(sources.validate_source(&frame).is_ok());

    let mut additive = World::new();
    validate(&mut additive, &project, frames.clone(), false).unwrap();
    assert!(take_checked_sprite_assets(&mut additive, &project).is_none());
    assert!(take_checked_animation_sprites(&mut additive, &project).is_none());

    fs::write(AssetMeta::sidecar_path(&image), b"invalid").unwrap();
    let mut retry = World::new();
    assert!(validate(&mut retry, &project, frames, true).is_err());
    assert!(take_checked_sprite_assets(&mut retry, &project).is_none());
    assert!(take_checked_animation_sprites(&mut retry, &project).is_none());
}
