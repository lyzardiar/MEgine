//! Resolve and validate navigation dependencies before publishing any platform payload.

use me_asset::navmesh::{NavMeshAssetIndex, NavMeshAssetSource};
use me_project::ProjectError;
use me_scene::SceneAsset;
use std::{collections::{BTreeMap, HashMap}, fs, path::Path};

#[derive(Default)]
pub(crate) struct NavMeshPack {
    sources: BTreeMap<String, NavMeshAssetSource>,
}

impl NavMeshPack {
    pub(crate) fn bind_scene(&mut self, root: &Path, path: &Path, scene: &mut SceneAsset, index: &mut Option<NavMeshAssetIndex>) -> Result<bool, ProjectError> {
        if !scene.entities.iter().any(|row| row.navmesh_surface_3d.as_ref().is_some_and(|surface| surface.enabled)) { return Ok(false); }
        let hierarchy: HashMap<_, _> = scene.entities.iter().map(|row| (row.stable_id, (row.active, row.parent_id))).collect();
        let active = |mut id| {
            for _ in 0..hierarchy.len() {
                match hierarchy.get(&id) {
                    Some((true, Some(parent))) if hierarchy.contains_key(parent) => id = *parent,
                    Some((true, Some(_))) => return true,
                    Some((true, None)) => return true,
                    _ => return false,
                }
            }
            false
        };
        let mut changed = false;
        for row in &mut scene.entities {
            let Some(surface) = row.navmesh_surface_3d.as_mut().filter(|surface| surface.enabled && active(row.stable_id)) else { continue; };
            if surface.asset_guid.is_none_or(|guid| guid.is_zero()) && surface.asset_path.is_empty() { continue; }
            let error = |detail: &dyn std::fmt::Display| {
                let guid = surface.asset_guid.map_or_else(|| "unassigned".into(), |guid| guid.to_string());
                ProjectError::at("NavMeshPreflightFailed", path, format!("entity stable_id={} GUID={} asset={:?}: {detail}", row.stable_id, guid, surface.asset_path))
            };
            if index.is_none() { *index = Some(NavMeshAssetIndex::scan(root).map_err(|err| error(&err))?); }
            let source = index.as_ref().expect("navigation index initialized").resolve(surface.asset_guid, &surface.asset_path)
                .map_err(|err| error(&err))?.expect("navigation reference is assigned");
            if !self.sources.contains_key(&source.path) {
                source.decode().map_err(|err| error(&format_args!("resolved GUID={}: {err}", source.guid)))?;
            }
            changed |= surface.asset_guid != Some(source.guid) || surface.asset_path != source.path;
            surface.asset_guid = Some(source.guid);
            surface.asset_path.clone_from(&source.path);
            self.sources.entry(source.path.clone()).or_insert(source);
        }
        Ok(changed)
    }

    pub(crate) fn stage(&self, output: &Path) -> Result<(), String> {
        for (relative, bytes) in self.files() {
            let target = output.join(relative);
            fs::create_dir_all(target.parent().expect("navigation asset has a parent")).map_err(|error| error.to_string())?;
            fs::write(&target, bytes).map_err(|error| format!("{}: {error}", target.display()))?;
        }
        Ok(())
    }

    pub(crate) fn hashes(&self) -> BTreeMap<String, String> {
        self.files().map(|(path, bytes)| (path, blake3::hash(bytes).to_hex().to_string())).collect()
    }

    fn files(&self) -> impl Iterator<Item = (String, &[u8])> {
        self.sources.iter().flat_map(|(path, source)| [(path.clone(), source.binary.as_ref()), (format!("{path}.meta"), source.sidecar.as_ref())])
    }
}

pub(crate) fn is_navmesh_payload(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    name.ends_with(".navmesh.bin") || name.ends_with(".navmesh.bin.meta")
}

#[cfg(test)]
mod tests;
