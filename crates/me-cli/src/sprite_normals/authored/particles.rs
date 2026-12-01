//! Particle Flipbook dependencies selected before Cook publishes runtime assets.

use super::AuthoredSprites;
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAssetSource};
use me_base::AssetGuid;
use me_render::particle_2d_assets::particle_sprite_reference;
use me_scene::format::EntityRecord;
use std::path::Path;

impl AuthoredSprites {
    pub(super) fn collect_particle(&mut self, project: &Path, sprites: &SpriteAssetIndex, scene: &Path, record: &EntityRecord) -> Result<(), String> {
        let Some(particle) = &record.particle_system_2d else { return Ok(()); };
        let context = |detail| format!("{}: entity {} ({}) ParticleSystem2D: {detail}", scene.display(), record.stable_id, record.name);
        particle.validate().map_err(|error| context(error.to_string()))?;
        if particle.flipbook.is_active() {
            for (slot, frame) in particle.flipbook.frames.iter().enumerate().filter(|(_, frame)| !frame.is_empty()) {
                let location = |error| context(format!("frames[{slot}] Sprite {:?}, path {:?}, slice {}: {error}",
                    frame.sprite_guid, frame.sprite_path, frame.sprite_slice_id));
                let source = resolve_frame(project, sprites, frame.sprite_guid, &frame.sprite_path).map_err(location)?;
                self.add(sprites, source, frame.sprite_slice_id).map_err(location)?;
            }
        } else {
            let reference = particle_sprite_reference(particle);
            if !reference.is_empty() {
                let location = |error| context(format!("Sprite {:?} #{}: {error}", reference.path, reference.slice_id));
                let source = sprites.resolve(reference.guid, &reference.path).map_err(|error| location(error.to_string()))?;
                self.add(sprites, source, reference.slice_id).map_err(location)?;
            }
        }
        Ok(())
    }
}

fn resolve_frame<'a>(project: &Path, sprites: &'a SpriteAssetIndex, guid: Option<AssetGuid>, path: &str) -> Result<&'a SpriteAssetSource, String> {
    let source = sprites.resolve(guid, path).map_err(|error| error.to_string())?;
    // A stale hint can follow a moved GUID. A live hint for another asset is a conflict.
    if let Some(expected) = guid && !path.is_empty() && path != source.relative
        && let Some(actual) = hinted_guid(project, sprites, path) && actual != expected
    {
        return Err(format!("identity conflict: {path} has GUID {actual}, reference requires {expected}"));
    }
    Ok(source)
}

fn hinted_guid(project: &Path, sprites: &SpriteAssetIndex, path: &str) -> Option<AssetGuid> {
    if let Ok(source) = sprites.resolve(None, path) { return Some(source.meta.guid); }
    // A live hint may now belong to an image using another importer.
    let root = project.canonicalize().ok()?;
    let asset = me_project::contained_file(&root, Path::new(path), "SpriteMissing").ok()?;
    let sidecar = AssetMeta::sidecar_path(&asset);
    me_project::contained_file(&root, sidecar.strip_prefix(&root).ok()?, "SpriteSidecarMissing").ok()?;
    AssetMeta::read(&asset, path, ImporterKind::Sprite).ok().map(|meta| meta.guid)
}
