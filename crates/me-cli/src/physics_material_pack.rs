//! Resolve material references on the effective scene records shared by cooking and packaging.

use me_asset::physics_material_2d::{MaterialIndex, cook::{TABLE_PATH, encode_table}, is_material_path};
use me_base::{AssetGuid, PhysicsMaterial2DData, normalize_material_guid};
use me_project::ProjectError;
use me_scene::SceneAsset;
use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};

#[derive(Default)]
pub(crate) struct PhysicsMaterialPack {
    entries: BTreeMap<AssetGuid, PhysicsMaterial2DData>,
    runtime_prefab_aliases: me_scene::physics_material_2d::RuntimePrefabAliases,
}

impl PhysicsMaterialPack {
    pub(crate) fn bind_scene(&mut self, root: &Path, scene_path: &Path, scene: &mut SceneAsset,
        index: &mut Option<MaterialIndex>) -> Result<bool, ProjectError> {
        let mut changed = false;
        for record in &mut scene.entities {
            let id = record.stable_id;
            let source = record.prefab_link.as_ref().map(|link| &link.source.path);
            let mut bind = |slot: &str, guid: &mut Option<AssetGuid>, hint: &mut String, script: bool| -> Result<(), ProjectError> {
                let previous = normalize_material_guid(*guid);
                if previous.is_none() && (hint.is_empty() || (script && !is_material_path(Path::new(hint)))) { return Ok(()); }
                let error = |message: String| {
                    let prefab = source.map_or(String::new(), |path| format!(" (Prefab {path})"));
                    ProjectError::at("PhysicsMaterial2DPreflightFailed", scene_path,
                        format!("entity {id}{prefab} {slot} GUID={previous:?} path={hint:?}: {message}"))
                };
                if index.is_none() { *index = Some(MaterialIndex::scan(root).map_err(&error)?); }
                let index = index.as_ref().expect("material index initialized");
                if script && !is_material_path(Path::new(hint)) && !previous.is_some_and(|g| index.contains_guid(g)) { return Ok(()); }
                let (resolved, relative, asset) = index.resolve(previous, hint).map_err(error)?;
                if previous != Some(resolved) && crate::package_scenes::is_scene(scene_path, ".prefab.ron") {
                    self.runtime_prefab_aliases.insert((previous, hint.clone()), resolved);
                }
                // Packaged RON scenes have no source Prefab to supply inherited bindings on reload.
                changed |= Some(resolved) != *guid || relative != *hint || (source.is_some() && crate::package_scenes::is_scene(scene_path, ".mscene.ron"));
                self.entries.insert(resolved, asset.data());
                *guid = Some(resolved);
                *hint = relative;
                Ok(())
            };
            if let Some(collider) = &mut record.collider_2d {
                bind("Collider2D.material", &mut collider.material, &mut record.collider_2d_material_path, false)?;
            }
            if let Some(tilemap) = &mut record.tilemap_collider_2d {
                bind("TilemapCollider2D.material", &mut tilemap.material, &mut record.tilemap_collider_2d_material_path, false)?;
            }
            for slot in &mut record.scripts {
                for field in &mut slot.fields {
                    let list = field.value.list_len().is_some();
                    for (index, (guid, path)) in field.value.asset_refs_mut().enumerate() {
                        let label = if list { format!("script[{}].{}[{index}]", slot.slot_id, field.name) } else { format!("script[{}].{}", slot.slot_id, field.name) };
                        bind(&label, guid, path, true)?;
                    }
                }
            }
        }
        Ok(changed)
    }

    pub(crate) fn publish(&self, cache: &Path) -> Result<(), String> {
        let bytes = encode_table(&self.entries)?;
        let table = cache.join(TABLE_PATH);
        let directory = table.parent().expect("material table has a parent");
        // An existing target cache can be shared by concurrent cook and build jobs.
        for parent in [cache.parent(), Some(cache), Some(directory)].into_iter().flatten() {
            match fs::symlink_metadata(parent) {
                Ok(metadata) if !metadata.is_dir() || crate::font_pack::reparse(&metadata) =>
                    return Err(format!("{}: expected a regular cache directory", parent.display())),
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(format!("{}: {error}", parent.display())),
                _ => {}
            }
        }
        fs::create_dir_all(directory).map_err(|error| format!("{}: {error}", directory.display()))?;
        me_project::atomic_bytes_checked(&table, directory, &bytes, true, || Ok(())).map_err(|error| error.to_string())
    }

    pub(crate) fn publish_runtime_prefab_aliases(&self, cache: &Path) -> Result<(), String> {
        if self.runtime_prefab_aliases.is_empty() { return Ok(()); }
        let file = cache.join(me_scene::physics_material_2d::RUNTIME_PREFAB_ALIASES);
        let bytes = ron::to_string(&self.runtime_prefab_aliases).map_err(|error| error.to_string())?;
        me_project::atomic_bytes_checked(&file, file.parent().expect("material aliases directory"), bytes.as_bytes(), true, || Ok(())).map_err(|error| error.to_string())
    }
}

pub(crate) fn loose_source(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    name.ends_with(".pmat2d.ron") || name.ends_with(".pmat2d.ron.meta")
}

/// Report preserved user files before publishing an output that would contain material source.
pub(crate) fn reject_loose_sources(directory: &Path) -> Result<(), String> {
    for entry in fs::read_dir(directory).map_err(|error| format!("{}: {error}", directory.display()))? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        if loose_source(&path) {
            return Err(format!("PhysicsMaterial2DSourceInPackage: {}", path.display()));
        }
        if metadata.is_dir() && !crate::font_pack::reparse(&metadata) { reject_loose_sources(&path)?; }
    }
    Ok(())
}
