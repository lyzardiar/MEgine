//! Inline Sprite dependencies include future translated markup and inactive author records.

use super::AuthoredSprites;
use me_asset::{SpriteAssetIndex, SpriteKey};
use me_scene::EntityRecord;
use std::path::Path;

#[cfg(test)]
mod tests;

impl AuthoredSprites {
    pub(super) fn collect_inline_sprites(&mut self, sprites: &SpriteAssetIndex, path: &Path, record: &EntityRecord) -> Result<(), String> {
        let Some(text) = record.ui_text.as_ref().filter(|text| text.inline_sprites_enabled) else { return Ok(()); };
        for binding in &text.inline_sprite_bindings {
            let reference = &binding.sprite;
            let context = |error| format!("CanvasInlineSpriteInvalid: {}: entity {} ({}) key {:?}, Sprite {:?} at {:?}, slice {}: {error}",
                path.display(), record.stable_id, record.name, binding.key, reference.guid, reference.path, reference.slice_id);
            let source = sprites.resolve(reference.guid, &reference.path).map_err(|error| context(error.to_string()))?;
            if !self.keys.contains(&SpriteKey { guid: source.meta.guid, slice_id: reference.slice_id }) {
                self.add(sprites, source, reference.slice_id).map_err(context)?;
            }
        }
        Ok(())
    }
}
