//! Inline Sprite dependencies include future translated markup and inactive author records.

use super::AuthoredSprites;
use me_asset::{SpriteAssetIndex, SpriteKey};
use me_scene::{EntityRecord, PrefabSourceRef, PrefabSourceRegistry};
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

    pub(super) fn collect_prefab_inline_sprites(&mut self, project: &Path, sprites: &SpriteAssetIndex) -> Result<(), String> {
        let files = crate::package_scenes::prefab_files(&me_project::asset_mount(project))?;
        if files.is_empty() { return Ok(()); }
        let mut registry = PrefabSourceRegistry::scan(project).map_err(|error| error.to_string())?;
        for file in files {
            let relative = file.strip_prefix(project).expect("Prefab is inside the project");
            let source = PrefabSourceRef { guid: None, path: relative.to_string_lossy().replace('\\', "/") };
            // Selected scene variants are preflighted when materializing those scenes.
            if let Some(template) = &registry.register(&source).template {
                for record in &template.entities { self.collect_inline_sprites(sprites, relative, record)?; }
            }
        }
        Ok(())
    }
}
