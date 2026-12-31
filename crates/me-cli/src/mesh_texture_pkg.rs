//! Material maps follow the selected, materialized scene records. A preflight
//! keeps fingerprints only; staging reopens the sources one at a time.
use crate::{font_pack::regular_source, package_output::hash_payload_file};
use me_asset::mesh_texture::{Index, Source};
use me_base::AssetGuid;
use me_project::ProjectError;
use me_scene::SceneAsset;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    io::Write,
    path::Path,
};

#[derive(PartialEq)]
struct Fingerprint {
    guid: Option<AssetGuid>,
    image: [u8; 32],
    sidecar: Option<blake3::Hash>,
}

impl Fingerprint {
    fn of(source: &Source) -> Self {
        Self {
            guid: source.guid,
            image: source.digest,
            sidecar: source.meta.as_deref().map(blake3::hash),
        }
    }
}

#[derive(Default)]
pub(crate) struct MeshTexturePack(BTreeMap<String, Fingerprint>);

impl MeshTexturePack {
    pub(crate) fn collect<'a>(
        root: &Path,
        scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>,
    ) -> Result<Self, ProjectError> {
        let mut pack = Self::default();
        let mut index = None;
        let mut seen = HashSet::new();
        let mut decals = BTreeSet::new();
        for (scene_path, scene) in scenes {
            for row in &scene.entities {
                if let Some(decal) = &row.decal_projector && !decal.albedo_path.trim().is_empty() {
                    decals.insert(decal.albedo_path.trim());
                }
                let Some(refs) = &row.mesh_textures else { continue };
                for (channel, reference) in [
                    ("Base Map", &refs.base),
                    ("Normal Map", &refs.normal),
                    ("ORM Map", &refs.orm),
                    ("Emission Map", &refs.emission),
                ] {
                    let Some(reference) = reference else { continue };
                    if !seen.insert(reference) {
                        continue;
                    }
                    let context = |detail: String| {
                        ProjectError::at(
                            "MeshTexturePreflightFailed",
                            scene_path,
                            format!(
                                "entity {} ({}) {channel} {:?}: {detail}",
                                row.stable_id, row.name, reference.path
                            ),
                        )
                    };
                    let db = index
                        .get_or_insert_with(|| Index::scan(root))
                        .as_ref()
                        .map_err(|e| context(e.clone()))?;
                    let source = db.resolve(reference.guid, &reference.path).map_err(&context)?;
                    let stamp = Fingerprint::of(&source);
                    if let Some(old) = pack.0.get(&source.path) {
                        if *old != stamp {
                            return Err(context("texture changed during preflight".into()));
                        }
                        continue;
                    }
                    source.material_settings().map_err(&context)?;
                    source.decode().map_err(&context)?;
                    pack.0.insert(source.path, stamp);
                }
            }
        }
        for path in decals {
            if pack.0.contains_key(path) { continue; }
            let result = index.get_or_insert_with(|| Index::scan(root)).as_ref().map_err(Clone::clone)
                .and_then(|db| db.resolve(None, path))
                .and_then(|source| {
                    if !pack.0.contains_key(&source.path) {
                        source.material_settings()?;
                        source.decode()?;
                        let stamp = Fingerprint::of(&source);
                        pack.0.insert(source.path, stamp);
                    }
                    Ok(())
                });
            if let Err(error) = result { tracing::warn!("Decal albedo '{path}': {error}"); }
        }
        Ok(pack)
    }

    pub(crate) fn stage(&self, root: &Path, stage: &Path) -> Result<BTreeMap<String, String>, String> {
        let mut hashes = BTreeMap::new();
        if self.0.is_empty() {
            return Ok(hashes);
        }
        // A new duplicate GUID or a moved file also invalidates the preflight.
        let db = Index::scan(root)?;
        for (path, expected) in &self.0 {
            let source = db.resolve(expected.guid, path)?;
            if source.path != *path || Fingerprint::of(&source) != *expected {
                return Err(format!("Mesh texture changed after preflight: {path}"));
            }
            let sidecar = format!("{path}.meta");
            if let Some(bytes) = source.meta.as_deref() {
                stage_file(stage, &sidecar, bytes, &mut hashes)?;
            } else if regular_source(stage, Path::new(&sidecar))?.is_some() {
                return Err(format!("Unexpected staged mesh texture sidecar: {sidecar}"));
            }
            stage_file(stage, path, &source.bytes, &mut hashes)?;
        }
        Ok(hashes)
    }
}

fn stage_file(stage: &Path, relative: &str, bytes: &[u8], hashes: &mut BTreeMap<String, String>) -> Result<(), String> {
    let hash = blake3::hash(bytes).to_hex().to_string();
    // A map can also be used by a Sprite. Never replace a different staged payload.
    if let Some(existing) = regular_source(stage, Path::new(relative))? {
        if hash_payload_file(&existing)? != hash {
            return Err(format!("Conflicting staged mesh texture: {relative}"));
        }
    } else {
        let path = stage.join(relative);
        let error = |e: std::io::Error| format!("{relative}: {e}");
        fs::create_dir_all(path.parent().expect("project-relative file")).map_err(error)?;
        fs::File::create_new(&path)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(error)?;
    }
    hashes.insert(relative.into(), hash);
    Ok(())
}

pub(crate) fn is_map(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let file = name.strip_suffix(".meta").unwrap_or(name);
    file.rsplit_once('.').is_some_and(|(_, suffix)| {
        ["png", "jpeg", "jpg", "webp"]
            .iter()
            .any(|ext| suffix.eq_ignore_ascii_case(ext))
    })
}
