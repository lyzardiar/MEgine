use super::{Materials, publish, refresh_world};
use crate::SceneAsset;
use me_asset::physics_material_2d::{cook::{TABLE_PATH, decode_table}, is_material_path};
use me_base::{AssetGuid, normalize_material_guid};
use me_ecs::World;
use me_platform::Vfs;
use me_script::ScriptFieldValue;
use std::{collections::BTreeSet, path::Path};

fn table_path() -> String { format!("Library/Cache/{TABLE_PATH}") }

fn checked(bytes: Option<&[u8]>, scene: Option<&SceneAsset>) -> Result<Materials, String> {
    // Packages produced before 2D materials do not contain the table.
    let entries = bytes.map(decode_table).transpose()?.unwrap_or_default();
    if let Some(scene) = scene {
        for entity in &scene.entities {
            let check = |guid: Option<AssetGuid>, hint: &str| -> Result<(), String> {
                let guid = normalize_material_guid(guid);
                if guid.is_none() && hint.is_empty() { return Ok(()); }
                if !guid.is_some_and(|guid| entries.contains_key(&guid)) {
                    return Err(format!("entity {} has no cooked PhysicsMaterial2D entry for {guid:?} ({hint})", entity.stable_id));
                }
                Ok(())
            };
            if let Some(collider) = &entity.collider_2d { check(collider.material, &entity.collider_2d_material_path)?; }
            if let Some(tilemap) = &entity.tilemap_collider_2d { check(tilemap.material, &entity.tilemap_collider_2d_material_path)?; }
            for field in entity.scripts.iter().flat_map(|slot| &slot.fields) {
                if let ScriptFieldValue::AssetRef { guid, path } = &field.value && is_material_path(Path::new(path)) {
                    check(*guid, path)?;
                }
            }
        }
    }
    Ok(entries)
}

/// Prepared before replacing a live scene so an invalid package leaves the current world intact.
pub struct RuntimeSource {
    table: Option<CookedTable>,
}

pub(crate) struct CookedTable(Materials);

impl CookedTable {
    pub(crate) fn install(self, world: &mut World) { publish(world, self.0, BTreeSet::new()); }
}

impl RuntimeSource {
    pub(crate) fn prepare_switch(world: &World, project: &Path, scene: Option<&SceneAsset>) -> Result<Self, String> {
        if super::editor_play_active(world) { return Ok(Self { table: None }); }
        Self::prepare(project, scene)
    }

    pub fn prepare(project: &Path, scene: Option<&SceneAsset>) -> Result<Self, String> {
        if !project.join("build-manifest.ron").is_file() { return Ok(Self { table: None }); }
        let rel = table_path();
        let bytes = match std::fs::symlink_metadata(project.join(&rel)) {
            Ok(_) => {
                let root = project.canonicalize().map_err(|e| format!("{}: {e}", project.display()))?;
                let path = me_project::contained_file(&root, Path::new(&rel), "PhysicsMaterial2DTableMissing").map_err(|e| e.to_string())?;
                Some(std::fs::read(path).map_err(|e| format!("{rel}: {e}"))?)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{rel}: {e}")),
        };
        let table = checked(bytes.as_deref(), scene).map_err(|e| format!("{rel}: {e}"))?;
        Ok(Self { table: Some(CookedTable(table)) })
    }

    pub fn apply(self, world: &mut World, project: &Path) {
        match self.table {
            Some(table) => table.install(world),
            None => { refresh_world(world, project); }
        }
    }
}

pub(crate) fn prepare_vfs(vfs: &Vfs, scene: &SceneAsset) -> Result<CookedTable, String> {
    use me_platform::vfs::VfsError;
    let rel = table_path();
    let bytes = match vfs.read_shared_bytes(&rel) {
        Ok(bytes) => Some(bytes),
        Err(VfsError::NotFound(_)) => None,
        Err(error) => return Err(format!("{rel}: {error}")),
    };
    let table = checked(bytes.as_deref(), Some(scene)).map_err(|e| format!("{rel}: {e}"))?;
    Ok(CookedTable(table))
}
