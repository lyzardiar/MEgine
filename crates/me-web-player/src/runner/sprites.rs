use std::{collections::{BTreeSet, HashMap}, sync::Arc};

use me_asset::{AssetError, AssetMeta, CookedTexture, CookedTextureFormat, ImporterKind, MipSlice};
use me_base::AssetGuid;
use me_ecs::World;
use me_platform::Vfs;
use me_render::{SceneRenderer, SpriteRenderer, SpriteTexture, sprite_assets::{SpriteReference, VfsSpriteAssets}};
use me_scene::{UiImage, animation_2d::AnimationAssets2D};
use me_vfx::ParticleSystem3D;

use super::BootFailure;

#[derive(Default)]
pub(super) struct SpriteSamples(HashMap<(Option<AssetGuid>, u32), HashMap<String, SpriteTexture>>);

impl SpriteSamples {
    pub fn get(&self, guid: Option<AssetGuid>, path: &str, slice: u32) -> Option<SpriteTexture> {
        self.0.get(&(guid, slice))?.get(path).copied()
    }
}

pub(super) fn load(world: &mut World, renderer: &mut SceneRenderer, vfs: Arc<Vfs>, paths: &[String], animations: &AnimationAssets2D) -> Result<SpriteSamples, BootFailure> {
    let mut references: BTreeSet<_> = world.query::<&UiImage>().iter(world)
        .map(|image| SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id }).collect();
    references.extend(world.query::<&SpriteRenderer>().iter(world).filter(|sprite| sprite.enabled)
        .map(|sprite| SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id }));
    references.extend(world.query::<&ParticleSystem3D>().iter(world)
        .map(|particle| SpriteReference { guid: particle.sprite_guid, path: particle.sprite_path.clone(), slice_id: particle.sprite_slice_id }));
    references.extend(animations.sprite_references().iter().cloned());
    references.retain(|reference| !reference.is_empty());
    if references.is_empty() && me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::references(world).is_empty() { return Ok(SpriteSamples::default()); }

    let textures = paths.iter().filter_map(|path| {
        let sidecar = format!("{path}.meta");
        let bytes = vfs.read_bytes(&sidecar).ok()?;
        let text = std::str::from_utf8(&bytes).ok()?;
        let meta: AssetMeta = ron::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        (meta.importer == ImporterKind::Sprite).then_some((path, path))
    });
    // A loose source in the package can serve as the RGBA8 fallback. Residency and slicing still use the shared renderer.
    let mut assets = VfsSpriteAssets::from_vfs(Arc::clone(&vfs), textures, decode)
        .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error))?;
    let mut samples = SpriteSamples::default();
    for reference in references {
        let sprite = assets.resolve(renderer, &reference).map_err(|error| {
            let message = if animations.sprite_references().contains(&reference) { animations.sprite_preflight_error(&reference, error) } else { error.to_string() };
            BootFailure::new("SceneLoadFailed", "scene_restore", message).asset(&reference.path)
        })?;
        renderer.bind_sprite_asset(sprite);
        samples.0.entry((reference.guid, reference.slice_id)).or_default().insert(reference.path, sprite.texture);
    }
    me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::sync_with(world, |reference| {
        let sprite = assets.resolve(renderer, reference)?;
        renderer.bind_sprite_asset(sprite);
        Ok(sprite)
    });
    Ok(samples)
}

fn decode(bytes: &[u8]) -> Result<CookedTexture, AssetError> {
    if bytes.starts_with(b"MECOOK2R") { return me_asset::decode_cooked_texture_bytes(bytes); }
    let image = image::load_from_memory(bytes)?.into_rgba8();
    let (width, height) = image.dimensions();
    let data = image.into_raw();
    let byte_len = u32::try_from(data.len()).map_err(|_| AssetError::InvalidSprite("Sprite exceeds RGBA8 buffer length".into()))?;
    Ok(CookedTexture { width, height, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width, height, offset: 0, byte_len }], data })
}
