//! Package the original, self-contained GLB for mounted 3D skinning.

use crate::{font_pack::{regular_source, reparse}, web_manifest::slash};
use me_asset::{AssetMeta, ImporterKind, ModelAssetIndex, ModelSource, gltf_skin::{PrecompiledGltfModel, cook_glb_model_bytes}};
use me_base::AssetGuid;
use me_scene::SceneAsset;
use serde_json::Value;
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{Read, Write}, path::{Path, PathBuf}};

#[derive(Default)]
pub(super) struct SkinnedMeshes {
    models: BTreeMap<String, Model>,
}

struct Model {
    context: String,
    fingerprint: (blake3::Hash, Option<blake3::Hash>),
    skins: BTreeMap<u32, BTreeSet<String>>,
    precompiled: BTreeMap<u32, Vec<u8>>,
}

impl SkinnedMeshes {
    pub(super) fn collect<'a>(root: &Path, scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>) -> Result<Self, String> {
        let mut pack = Self::default();
        let mut project = None;
        for (scene_path, scene) in scenes {
            for row in &scene.entities {
                let Some(binding) = &row.skinned_mesh_3d else { continue };
                let guid = binding.model_guid.filter(|guid| !guid.is_zero());
                let context = format!("{}: entity {} ({}) skinned model {:?} ({guid:?}), skin {}",
                    scene_path.display(), row.stable_id, row.name, binding.model_path, binding.skin_index);
                let failure = |detail: String| format!("{context}: {detail}");
                let hint = if binding.model_path.is_empty() { String::new() } else {
                    slash(&checked_path(&binding.model_path).map_err(&failure)?)
                };
                if project.is_none() {
                    let root = root.canonicalize().map_err(|error| failure(error.to_string()))?;
                    let flat = me_project::asset_mount(&root) == root;
                    let index = ModelAssetIndex::scan(&root).map_err(|error| failure(error.to_string()))?;
                    project = Some((root, flat, index));
                }
                let (root, flat, index) = project.as_ref().expect("model index initialized");
                let hint = match hint.split_once('/') {
                    Some((mount, path)) if *flat && mount.eq_ignore_ascii_case("assets") => path,
                    _ => &hint,
                };
                let source = index.resolve(guid, hint).map_err(&failure)?;
                let path = checked_path(&source.relative).map_err(&failure)?;
                if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb")) {
                    return Err(failure(format!("expected a self-contained .glb, got {}", path.display())));
                }
                if guid.is_some() && source.guid != guid {
                    return Err(failure("the model sidecar must match the bound GUID".into()));
                }
                let entry = pack.models.entry(source.relative.clone());
                let model = match entry {
                    std::collections::btree_map::Entry::Occupied(entry) if entry.get().skins.contains_key(&binding.skin_index) => entry.into_mut(),
                    entry => {
                        let (bytes, sidecar) = payload(root, &path).map_err(&failure)?;
                        check_sidecar(source, guid, sidecar.is_some()).map_err(&failure)?;
                        let fingerprint = fingerprint(&bytes, sidecar.as_deref());
                        let model = entry.or_insert_with(|| Model { context: context.clone(), fingerprint, skins: BTreeMap::new(), precompiled: BTreeMap::new() });
                        if fingerprint != model.fingerprint { return Err(failure("model changed during preflight".into())); }
                        let cooked = cook_glb_model_bytes(&bytes, binding.skin_index).map_err(|error| failure(error.to_string()))?;
                        validate_features(&bytes, binding.skin_index).map_err(&failure)?;
                        let skin = cooked.skin.as_ref().ok_or_else(|| failure("model has no matching skin".into()))?
                            .as_ref().map_err(|error| failure(error.to_string()))?;
                        if let Some(note) = cooked.material.notes.iter().find(|note| note.starts_with("Base map unavailable:") || note.starts_with("Metallic-roughness map unavailable:")) {
                            return Err(failure(note.clone()));
                        }
                        let albedo_bytes = if let Some(albedo) = cooked.material.albedo.as_ref() {
                            albedo.decode().map_err(&failure)?;
                            Some(albedo.encoded_bytes().to_vec())
                        } else {
                            None
                        };
                        let clip_names = skin.clips.iter().map(|clip| clip.name.clone()).collect();
                        let mebin = PrecompiledGltfModel { model: cooked, albedo_bytes }.encode_bin()
                            .map_err(|error| failure(error.to_string()))?;
                        model.skins.insert(binding.skin_index, clip_names);
                        model.precompiled.insert(binding.skin_index, mebin);
                        model
                    }
                };
                let clips = &model.skins[&binding.skin_index];
                if let Some(controller) = &row.animator_controller {
                    if let Some(field) = controller.resolve().incompatible_3d_extension() {
                        return Err(failure(format!("Animator {field} requires a 2D Animator")));
                    }
                    for state in &controller.states {
                        if !state.motion.is_empty() && !clips.contains(&state.motion) {
                            return Err(failure(format!("Animator state {:?} references missing clip {:?}", state.name, state.motion)));
                        }
                    }
                } else if !binding.clip_name.is_empty() && !clips.contains(&binding.clip_name) {
                    return Err(failure(format!("missing clip {:?}", binding.clip_name)));
                }
            }
        }
        Ok(pack)
    }

    pub(super) fn stage(&self, root: &Path, stage: &Path) -> Result<(), String> {
        if self.models.is_empty() { return Ok(()); }
        let root = root.canonicalize().map_err(|error| error.to_string())?;
        if reparse(&fs::symlink_metadata(stage).map_err(|error| error.to_string())?) {
            return Err(format!("expected a regular staging directory: {}", stage.display()));
        }
        let stage = stage.canonicalize().map_err(|error| error.to_string())?;
        for (relative, model) in &self.models {
            let fail = |error: String| format!("{}: {error}", model.context);
            let path = Path::new(relative);
            let (bytes, sidecar) = payload(&root, path).map_err(&fail)?;
            if fingerprint(&bytes, sidecar.as_deref()) != model.fingerprint {
                return Err(fail(format!("model or sidecar changed after preflight: {relative}")));
            }
            stage_file(&stage, path, &bytes).map_err(&fail)?;
            if let Some(sidecar) = sidecar {
                stage_file(&stage, &AssetMeta::sidecar_path(path), &sidecar).map_err(&fail)?;
            }
            for (skin_index, mebin) in &model.precompiled {
                let precompiled = format!("Library/Cache/web_skinned/{relative}.{skin_index}.mebin");
                stage_file(&stage, Path::new(&precompiled), mebin).map_err(&fail)?;
            }
        }
        Ok(())
    }
}

fn checked_path(value: &str) -> Result<PathBuf, String> {
    let path = me_project::relative_path(Path::new(value)).map_err(|error| error.to_string())?;
    if value.chars().any(char::is_control) || path.iter().next().is_some_and(|part| part.eq_ignore_ascii_case("pkg")) {
        return Err(format!("invalid Web VFS model path {value:?}"));
    }
    Ok(path)
}

fn check_sidecar(source: &ModelSource, guid: Option<AssetGuid>, has_sidecar: bool) -> Result<(), String> {
    if has_sidecar {
        let meta = AssetMeta::read(&source.path, &source.relative, ImporterKind::GltfMesh).map_err(|error| error.to_string())?;
        if meta.importer != ImporterKind::GltfMesh || meta.guid.is_zero() || source.guid != Some(meta.guid) {
            return Err("invalid GLB sidecar identity".into());
        }
    } else if guid.is_some() || source.guid.is_some() {
        return Err("missing GLB sidecar".into());
    }
    Ok(())
}

fn read_file(root: &Path, relative: &Path) -> Result<Option<Vec<u8>>, String> {
    if regular_source(root, relative)?.is_none() { return Ok(None); }
    let file = me_project::contained_file(root, relative, "SkinnedMeshFileMissing").map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    me_project::open_plain_file(&file, false, false).and_then(|mut file| file.read_to_end(&mut bytes))
        .map_err(|error| format!("{}: {error}", file.display()))?;
    Ok(Some(bytes))
}

fn payload(root: &Path, path: &Path) -> Result<(Vec<u8>, Option<Vec<u8>>), String> {
    let file = read_file(root, path)?.ok_or_else(|| format!("missing GLB: {}", path.display()))?;
    Ok((file, read_file(root, &AssetMeta::sidecar_path(path))?))
}

fn fingerprint(bytes: &[u8], sidecar: Option<&[u8]>) -> (blake3::Hash, Option<blake3::Hash>) {
    (blake3::hash(bytes), sidecar.map(blake3::hash))
}

fn stage_file(stage: &Path, relative: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(existing) = read_file(stage, relative)? {
        if existing.as_slice() == bytes { return Ok(()); }
        return Err(format!("conflicting staged GLB payload: {}", relative.display()));
    }
    let target = stage.join(relative);
    let parent = target.parent().expect("GLB payload has a parent");
    let error = |error| format!("{}: {error}", target.display());
    fs::create_dir_all(parent).map_err(error)?;
    if regular_source(stage, relative)?.is_some() { return Err(format!("conflicting staged GLB payload: {}", relative.display())); }
    let parent = parent.canonicalize().map_err(error)?;
    if !parent.starts_with(stage) { return Err(format!("staged model escapes the Web package: {}", relative.display())); }
    fs::File::create_new(parent.join(target.file_name().expect("GLB payload has a name"))).and_then(|mut file| file.write_all(bytes)).map_err(error)
}

fn validate_features(bytes: &[u8], skin_index: u32) -> Result<(), String> {
    // The shared cooker checks the GLB container. Detect features it may silently ignore.
    let invalid = || "invalid GLB JSON chunk".to_string();
    let len = u32::from_le_bytes(bytes.get(12..16).ok_or_else(invalid)?.try_into().map_err(|_| invalid())?) as usize;
    let end = 20usize.checked_add(len).ok_or_else(invalid)?;
    let document: Value = serde_json::from_slice(bytes.get(20..end).ok_or_else(invalid)?).map_err(|error| error.to_string())?;
    if let Some(extension) = document["extensionsRequired"].as_array().and_then(|items| items.first()) {
        return Err(format!("unsupported required glTF extension {extension}"));
    }
    if let Some(nodes) = document["nodes"].as_array() {
        for node in nodes.iter().filter(|node| node["skin"].as_u64() == Some(u64::from(skin_index))) {
            let Some(mesh) = node["mesh"].as_u64().and_then(|index| usize::try_from(index).ok()) else { continue };
            if document["meshes"][mesh]["primitives"].as_array().is_some_and(|items| items.iter().any(|primitive| primitive["targets"].as_array().is_some_and(|targets| !targets.is_empty()))) {
                return Err("morph targets on a skinned mesh are unsupported".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
