//! World Sprite Mask dependencies in selected scenes and Prefab templates.

use super::AuthoredSprites;
use me_asset::SpriteAssetIndex;
use me_scene::{EntityRecord, PrefabSourceRef, PrefabSourceRegistry};
use std::{collections::BTreeSet, path::Path};

impl AuthoredSprites {
    pub(super) fn collect_sprite_mask(&mut self, sprites: &SpriteAssetIndex, path: &Path, record: &EntityRecord) -> Result<(), String> {
        if let Some(mask) = &record.sprite_mask_2d {
            self.collect_reference(sprites, mask.sprite_guid, &mask.sprite_path, mask.sprite_slice_id, true)
                .map_err(|error| format!("{}: entity {} ({}) SpriteMask2D: {error}", path.display(), record.stable_id, record.name))?;
        }
        Ok(())
    }

    pub(super) fn collect_prefab_sprite_masks(&mut self, project: &Path, sprites: &SpriteAssetIndex) -> Result<(), String> {
        let mut prefabs = BTreeSet::new();
        crate::font_pack::prefab_files(&me_project::asset_mount(project), &mut prefabs)?;
        if prefabs.is_empty() { return Ok(()); }
        let mut registry = PrefabSourceRegistry::scan(project).map_err(|error| error.to_string())?;
        for path in prefabs {
            let relative = path.strip_prefix(project).expect("Prefab is inside the asset mount");
            let source = PrefabSourceRef { guid: None, path: relative.to_string_lossy().replace('\\', "/") };
            if let Some(template) = &registry.register(&source).template {
                for record in &template.entities { self.collect_sprite_mask(sprites, relative, record)?; }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{package_scenes::PackageScenes, sprite_normals::SpritePayload};
    use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteKey, SpriteMode};
    use me_project::StagingDir;
    use me_render::SpriteMask2D;
    use me_scene::{PrefabAsset, SCENE_SCHEMA_VERSION, SceneAsset, save_scene_ron};
    use std::{fs, path::Path};

    #[test]
    fn world_mask_sprites_stage_scene_and_prefab_atlases_and_source_slices() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&base).unwrap();
        let temp = StagingDir::new(&base).unwrap();
        let project = temp.path().join("project");
        fs::create_dir_all(project.join("assets/scenes")).unwrap();
        let mut scene: SceneAsset = ron::from_str(r#"(schema_version: 12, name: "Mask", entities: [(
            stable_id: 1, name: "Mask", tag: "", parent_id: None, translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        )])"#).unwrap();
        scene.schema_version = SCENE_SCHEMA_VERSION;
        let mut keys = Vec::new();
        for name in ["scene-mask", "prefab-mask"] {
            let relative = format!("assets/{name}.png");
            let path = project.join(&relative);
            image::RgbaImage::from_pixel(2, 2, image::Rgba([255; 4])).save(&path).unwrap();
            let mut meta = AssetMeta::for_path(&relative, ImporterKind::Sprite);
            meta.sprite.mode = SpriteMode::Multiple;
            let slice_id = meta.sprite.add_slice("Mask".into(), [0, 0, 1, 2]).unwrap();
            meta.write(&path).unwrap();
            let atlas = format!("assets/{name}.spriteatlas.ron");
            let atlas_path = project.join(&atlas);
            let entries = vec![SpriteAtlasEntry::Sprite { guid: meta.guid, path: relative.clone(), slice_id }];
            SpriteAtlas { entries, ..Default::default() }.write(&atlas_path).unwrap();
            AssetMeta::for_path(&atlas, ImporterKind::SpriteAtlas).write(&atlas_path).unwrap();
            scene.entities[0].sprite_mask_2d = Some(SpriteMask2D { sprite_guid: Some(meta.guid), sprite_path: "assets/stale.png".into(),
                sprite_slice_id: slice_id, ..Default::default() });
            if name == "scene-mask" { save_scene_ron(&project.join("assets/scenes/Main.mscene.ron"), &scene).unwrap(); }
            else {
                let path = "assets/Mask.prefab.ron";
                let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Loose Mask".into(), entities: scene.entities.clone() };
                fs::write(project.join(path), ron::to_string(&prefab).unwrap()).unwrap();
                AssetMeta::for_path(path, ImporterKind::Prefab).write(&project.join(path)).unwrap();
            }
            keys.push((SpriteKey { guid: meta.guid, slice_id }, relative));
        }

        let scenes = PackageScenes::read(&project, true).unwrap();
        let (summary, sprites) = SpritePayload::cook_for_windows(&project, &scenes).unwrap();
        let output = temp.path().join("staged");
        sprites.stage(&project, &output, &summary).unwrap();
        let index = SpriteAssetIndex::scan(&output).unwrap();
        let catalog = SpriteAtlasCatalog::open(&output, &index).unwrap();
        for (key, relative) in keys {
            let source = index.resolve(Some(key.guid), "").unwrap();
            assert_eq!(source.relative, relative);
            assert_eq!(source.meta.sprite.region(source.dimensions().unwrap(), key.slice_id).unwrap().rect_px, [0, 0, 1, 2]);
            let (manifest, region) = catalog.lookup(key).unwrap();
            assert!(catalog.page_path(manifest, region.page_index).unwrap().is_file());
            assert!(catalog.load_page(manifest, region.page_index).is_ok());
        }
    }
}
