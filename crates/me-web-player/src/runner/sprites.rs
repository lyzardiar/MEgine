use std::{collections::{BTreeSet, HashMap}, sync::Arc};

use me_asset::{AssetError, AssetMeta, CookedTexture, ImporterKind};
#[cfg(any(feature = "image-png", feature = "image-jpeg", feature = "image-webp", feature = "image-hdr"))]
use me_asset::{CookedTextureFormat, MipSlice};
use me_base::AssetGuid;
use me_ecs::World;
#[cfg(feature = "vfx")]
use me_ecs::bevy_ecs::{entity_disabling::Disabled, query::Allow};
use me_platform::Vfs;
use me_render::{SceneRenderer, SpriteRenderer, SpriteTexture, sprite_assets::{SpriteReference, VfsSpriteAssets}};
#[cfg(feature = "animation")]
use me_scene::animation_2d::AnimationAssets2D;
use me_scene::UiImage;
#[cfg(feature = "vfx")]
use me_vfx::{ParticleSystem3D, SerializedParticleModules3D};

use super::BootFailure;

#[derive(Default)]
pub(super) struct SpriteSamples(HashMap<(Option<AssetGuid>, u32), HashMap<String, SpriteTexture>>);

impl SpriteSamples {
    pub fn get(&self, guid: Option<AssetGuid>, path: &str, slice: u32) -> Option<SpriteTexture> {
        self.0.get(&(guid, slice))?.get(path).copied()
    }
}

pub(super) fn load(
    world: &mut World,
    renderer: &mut SceneRenderer,
    vfs: Arc<Vfs>,
    paths: &[String],
    payloads: &std::collections::BTreeMap<String, String>,
    #[cfg(feature = "animation")] animations: &AnimationAssets2D,
) -> Result<SpriteSamples, BootFailure> {
    let mut references: BTreeSet<_> = world.query::<&UiImage>().iter(world)
        .map(|image| SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id }).collect();
    references.extend(world.query::<&SpriteRenderer>().iter(world).filter(|sprite| sprite.enabled)
        .map(|sprite| SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id }));
    #[cfg(feature = "vfx")]
    references.extend(world.query_filtered::<&ParticleSystem3D, Allow<Disabled>>().iter(world)
        .map(|particle| SpriteReference { guid: particle.sprite_guid, path: particle.sprite_path.clone(), slice_id: particle.sprite_slice_id }));
    #[cfg(feature = "vfx")]
    references.extend(world.query_filtered::<(&ParticleSystem3D, &SerializedParticleModules3D), Allow<Disabled>>().iter(world)
        .filter(|(_, modules)| modules.flipbook.is_active()).flat_map(|(_, modules)| &modules.flipbook.frames)
        .map(|frame| SpriteReference { guid: frame.sprite_guid, path: frame.sprite_path.clone(), slice_id: frame.sprite_slice_id }));
    #[cfg(feature = "animation")]
    references.extend(animations.sprite_references().iter().cloned());
    references.retain(|reference| !reference.is_empty());
    #[cfg(feature = "ui")]
    let has_swaps = !me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::references(world).is_empty();
    #[cfg(not(feature = "ui"))]
    let has_swaps = false;
    if references.is_empty() && !has_swaps { return Ok(SpriteSamples::default()); }

    let textures = paths.iter().filter_map(|path| {
        let sidecar = format!("{path}.meta");
        let bytes = vfs.read_bytes(&sidecar).ok()?;
        let meta = AssetMeta::parse_bytes(&bytes).ok()?;
        (meta.importer == ImporterKind::Sprite).then_some((path, payloads.get(path).unwrap_or(path)))
    });
    // A loose source in the package can serve as the RGBA8 fallback. Residency and slicing still use the shared renderer.
    let mut assets = VfsSpriteAssets::from_vfs(Arc::clone(&vfs), textures, decode)
        .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error))?;
    let mut samples = SpriteSamples::default();
    for reference in references {
        let sprite = assets.resolve(renderer, &reference).map_err(|error| {
            #[cfg(feature = "animation")]
            let message = if animations.sprite_references().contains(&reference) { animations.sprite_preflight_error(&reference, error) } else { error.to_string() };
            #[cfg(not(feature = "animation"))]
            let message = error.to_string();
            BootFailure::new("SceneLoadFailed", "scene_restore", message).asset(&reference.path)
        })?;
        renderer.bind_sprite_asset(sprite);
        samples.0.entry((reference.guid, reference.slice_id)).or_default().insert(reference.path, sprite.texture);
    }
    #[cfg(feature = "ui")]
    me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::sync_with(world, |reference| {
        let sprite = assets.resolve(renderer, reference)?;
        renderer.bind_sprite_asset(sprite);
        Ok(sprite)
    });
    Ok(samples)
}

fn decode(bytes: &[u8]) -> Result<CookedTexture, AssetError> {
    if bytes.starts_with(b"MECOOK2R") { return me_asset::decode_cooked_texture_bytes(bytes); }
    #[cfg(any(feature = "image-png", feature = "image-jpeg", feature = "image-webp", feature = "image-hdr"))]
    {
        let image = image::load_from_memory(bytes)?.into_rgba8();
        let (width, height) = image.dimensions();
        let data = image.into_raw();
        let byte_len = u32::try_from(data.len()).map_err(|_| AssetError::InvalidSprite("Sprite exceeds RGBA8 buffer length".into()))?;
        Ok(CookedTexture { width, height, format: CookedTextureFormat::Rgba8Srgb,
            mips: vec![MipSlice { width, height, offset: 0, byte_len }], data })
    }
    #[cfg(not(any(feature = "image-png", feature = "image-jpeg", feature = "image-webp", feature = "image-hdr")))]
    {
        let _ = bytes;
        Err(AssetError::InvalidSprite("No image decoder feature enabled for raw sprite payload".into()))
    }
}
