use super::AuthoredSprites;
use me_asset::{SpriteAssetIndex, SpriteKey, SpriteParts2DAsset, SpritePartsAssetIndex};
use me_base::{AssetGuid, SpriteDrawMode};
use me_scene::EntityRecord;
use std::{collections::{BTreeMap, BTreeSet, btree_map::Entry}, path::Path};

#[derive(Default)]
pub(super) struct SharedParts {
    index: Option<SpritePartsAssetIndex>,
    libraries: BTreeMap<AssetGuid, SpriteParts2DAsset>,
    decoded_sprites: BTreeSet<AssetGuid>,
}

impl SharedParts {
    pub(super) fn collect(&mut self, project: &Path, sprites: &SpriteAssetIndex, scene: &Path, records: &[EntityRecord], authored: &mut AuthoredSprites) -> Result<(), String> {
        if !records.iter().any(|row| row.shared_sprite_skeleton_2d.is_some() || row.sprite_skin_2d.as_ref().is_some_and(|skin| skin.shared_member.is_some())) {
            return Ok(());
        }
        if self.index.is_none() {
            self.index = Some(SpritePartsAssetIndex::scan(project).map_err(|error| error.to_string())?);
        }
        let index = self.index.as_ref().expect("indexed shared assets");
        let rows: BTreeMap<_, _> = records.iter().map(|row| (row.stable_id, row)).collect();
        for root in records.iter().filter(|row| row.shared_sprite_skeleton_2d.is_some()) {
            let binding = root.shared_sprite_skeleton_2d.as_ref().expect("filtered roots");
            if root.sprite_skin_2d.as_ref().is_some_and(|skin| skin.rig_guid.is_some() || !skin.rig_path.is_empty()) {
                return Err(at(scene, root, "shared group root also has an independent Rig"));
            }
            if let Entry::Vacant(entry) = self.libraries.entry(binding.library_guid) {
                let (source, library) = index.load_library(binding.library_guid, &binding.library_path)
                    .map_err(|error| at(scene, root, error))?;
                let (skeleton_source, skeleton) = index.load_skeleton(library.skeleton_guid, &library.skeleton_path)
                    .map_err(|error| at(scene, root, format!("{}: {error}", source.relative)))?;
                for category in &library.categories {
                    for part in &category.parts {
                        let context = |error| at(scene, root, format!("{} category #{} part #{} ({}): {error}", source.relative, category.id, part.id, part.name));
                        let sprite = part.validate(library.skeleton_guid, &skeleton.skeleton, sprites).map_err(|error| context(error.to_string()))?;
                        if self.decoded_sprites.insert(sprite.meta.guid) {
                            super::motions::validate_pixels(&sprite.path).map_err(|error| context(format!("{}: {error}", sprite.relative)))?;
                        }
                        authored.keys.insert(SpriteKey { guid: sprite.meta.guid, slice_id: part.mesh.source_sprite_slice_id });
                        authored.required.insert(sprite.meta.guid);
                        authored.shared_sprite_assets.insert(sprite.relative.clone());
                    }
                }
                authored.shared_sprite_assets.extend([source.relative.clone(), skeleton_source.relative.clone()]);
                entry.insert(library);
            }
        }

        let mut occupied = BTreeSet::new();
        for row in records {
            let Some(skin) = &row.sprite_skin_2d else { continue; };
            let Some(member) = skin.shared_member else { continue; };
            let fault = |reason| at(scene, row, reason);
            if skin.rig_guid.is_some() || !skin.rig_path.is_empty() {
                return Err(fault("shared member also has an independent Rig"));
            }
            if !row.sprite.as_ref().is_some_and(|sprite| sprite.draw_mode == SpriteDrawMode::Simple) {
                return Err(fault("shared member requires a Simple SpriteRenderer"));
            }
            let root = rows.get(&member.group_root_id).and_then(|root| root.shared_sprite_skeleton_2d.as_ref())
                .ok_or_else(|| at(scene, row, format!("missing shared group root #{}", member.group_root_id)))?;
            if !is_descendant(row, member.group_root_id, &rows) {
                return Err(at(scene, row, format!("shared member must be a descendant of group root #{}", member.group_root_id)));
            }
            let library = &self.libraries[&root.library_guid];
            let category = library.category(member.category_id)
                .ok_or_else(|| at(scene, row, format!("unknown category #{}", member.category_id)))?;
            if category.part(member.part_id).is_none() {
                return Err(at(scene, row, format!("unknown part #{} in category #{}", member.part_id, member.category_id)));
            }
            if !occupied.insert((member.group_root_id, member.category_id)) {
                return Err(at(scene, row, format!("duplicate member category #{} under root #{}", member.category_id, member.group_root_id)));
            }
        }
        Ok(())
    }
}

fn is_descendant(row: &EntityRecord, root: u64, rows: &BTreeMap<u64, &EntityRecord>) -> bool {
    if row.stable_id == root { return false; }
    let mut ancestor = row.parent_id;
    for _ in 0..rows.len() {
        let Some(id) = ancestor else { return false; };
        if id == root { return true; }
        ancestor = rows.get(&id).and_then(|row| row.parent_id);
    }
    false
}

fn at(scene: &Path, row: &EntityRecord, error: impl std::fmt::Display) -> String {
    format!("{}: entity {} ({}) shared Sprite skeleton: {error}", scene.display(), row.stable_id, row.name)
}

#[cfg(test)]
mod tests;
