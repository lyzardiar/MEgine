use super::{CookedGltfModel, CookedJointTrack, CookedSkin, MAX_SKIN_JOINTS, SkinDiagnosticCode, Source, animation, valid_mesh};
use crate::AssetError;
use crate::cooker::{CookCache, CookKey, read_mcook_parts};
use std::path::Path;

#[cfg(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub(super) mod cold;

/// Read the content-addressed entry or replace a missing or invalid entry.
pub fn cached_cook_gltf_model(cache: &CookCache, path: &Path, skin_index: u32) -> Result<CookedGltfModel, AssetError> {
    if crate::cooker::is_obj_path(path) {
        let key = external_key(path, b"obj_mesh_v1\0\0\0\0\0", &crate::obj_import::obj_companion_files(path))?;
        if let Ok(mut model) = load(cache, key, 0) {
            crate::obj_import::reload_obj_materials(path, &mut model);
            return Ok(model);
        }
        let model = crate::obj_import::cook_obj_model(path)?;
        write_model(cache, key, &model);
        return Ok(model);
    }
    if crate::cooker::is_fbx_path(path) {
        let key = external_key(path, b"fbx_mesh_v1\0\0\0\0\0", &[])?;
        if let Ok(model) = load(cache, key, 0) {
            return Ok(model);
        }
        let model = crate::fbx_import::cook_fbx_model(path)?;
        write_model(cache, key, &model);
        return Ok(model);
    }
    let (bytes, source) = Source::read(path)?;
    let key = key_for(&bytes, &source, skin_index);
    if let Ok(mut model) = load(cache, key, skin_index) && model.restore_materials(&source, skin_index) {
        return Ok(model);
    }
    cook_and_write(cache, source, key, skin_index)
}

/// Revalidate the source and atomically replace the current content key's entry.
/// Older content keys can age out through the regular cache GC.
pub fn reimport_gltf_model(cache: &CookCache, path: &Path, skin_index: u32) -> Result<CookedGltfModel, AssetError> {
    if crate::cooker::is_obj_path(path) {
        let key = external_key(path, b"obj_mesh_v1\0\0\0\0\0", &crate::obj_import::obj_companion_files(path))?;
        let model = crate::obj_import::cook_obj_model(path)?;
        write_model(cache, key, &model);
        return Ok(model);
    }
    if crate::cooker::is_fbx_path(path) {
        let key = external_key(path, b"fbx_mesh_v1\0\0\0\0\0", &[])?;
        let model = crate::fbx_import::cook_fbx_model(path)?;
        write_model(cache, key, &model);
        return Ok(model);
    }
    let (bytes, source) = Source::read(path)?;
    let key = key_for(&bytes, &source, skin_index);
    cook_and_write(cache, source, key, skin_index)
}

fn external_key(path: &Path, tag: &[u8; 16], companions: &[std::path::PathBuf]) -> Result<CookKey, AssetError> {
    let bytes = std::fs::read(path)?;
    let mut deps = Vec::with_capacity(companions.len());
    for (index, dep_path) in companions.iter().enumerate() {
        let Ok(data) = std::fs::read(dep_path) else { continue };
        let mut hasher = blake3::Hasher::new();
        hasher.update(&(index as u64).to_le_bytes());
        hasher.update(dep_path.to_string_lossy().as_bytes());
        hasher.update(&data);
        deps.push(*hasher.finalize().as_bytes());
    }
    Ok(CookKey::compute(&bytes, &deps, tag))
}

fn write_model(cache: &CookCache, key: CookKey, model: &CookedGltfModel) {
    let result = rkyv::to_bytes::<rkyv::rancor::Error>(model).map_err(corrupt)
        .and_then(|bytes| cache.write_mcook(key, &key.0, &bytes));
    if let Err(error) = result {
        tracing::warn!(cache_key = %key.hex(), %error, "could not store cooked model");
    }
}

fn key_for(bytes: &[u8], source: &Source, skin_index: u32) -> CookKey {
    let mut settings = *b"gltf_mesh_v9\0\0\0\0";
    settings[12..].copy_from_slice(&skin_index.to_le_bytes());
    let dependencies: Vec<_> = source.buffers.iter().enumerate().map(|(index, data)| {
        let mut hasher = blake3::Hasher::new();
        // CookKey sorts dependencies. Embed buffer order so swapping two external
        // files referenced by the same document changes the key.
        hasher.update(&(index as u64).to_le_bytes());
        hasher.update(data);
        *hasher.finalize().as_bytes()
    }).collect();
    CookKey::compute(bytes, &dependencies, &settings)
}

fn cook_and_write(cache: &CookCache, source: Source, key: CookKey, skin_index: u32) -> Result<CookedGltfModel, AssetError> {
    let model = source.cook(skin_index)?;
    let result = rkyv::to_bytes::<rkyv::rancor::Error>(&model).map_err(corrupt)
        .and_then(|bytes| cache.write_mcook(key, &key.0, &bytes));
    if let Err(error) = result {
        tracing::warn!(cache_key = %key.hex(), %error, "could not store cooked glTF model");
    }
    Ok(model)
}

fn load(cache: &CookCache, key: CookKey, skin_index: u32) -> Result<CookedGltfModel, AssetError> {
    let (header, payload) = read_mcook_parts(&cache.path_for(key))?;
    if header != key.0 {
        return Err(corrupt("glTF cache key mismatch"));
    }
    let mut aligned = rkyv::util::AlignedVec::<16>::with_capacity(payload.len());
    aligned.extend_from_slice(&payload);
    let model: CookedGltfModel = rkyv::from_bytes::<_, rkyv::rancor::Error>(&aligned).map_err(corrupt)?;
    if !valid_mesh(&model.mesh) || !valid_model_skin(&model, skin_index) || !valid_morph(&model) {
        return Err(corrupt("glTF cache contains invalid geometry, rig, morph or animation"));
    }
    Ok(model)
}

fn corrupt(error: impl ToString) -> AssetError {
    AssetError::CorruptCooked(error.to_string())
}

fn valid_morph(model: &CookedGltfModel) -> bool {
    let vcount = model.mesh.vertices.len();
    model.morph_targets.len() <= super::MAX_MORPH_TARGETS
        && model.morph_default_weights.len() == model.morph_targets.len()
        && model.morph_default_weights.iter().all(|w| w.is_finite())
        && model.morph_targets.iter().all(|t| {
            t.position_deltas.len() == vcount
                && t.normal_deltas.len() == vcount
                && t.position_deltas.iter().chain(&t.normal_deltas).flatten().all(|v| v.is_finite())
        })
}

fn valid_model_skin(model: &CookedGltfModel, skin_index: u32) -> bool {
    let warning_code = |code| matches!(code, SkinDiagnosticCode::ExtraInfluencesTruncated | SkinDiagnosticCode::CubicSplineDowngraded);
    if model.warnings.iter().enumerate().any(|(index, warning)| {
        warning.location.skin_index != skin_index || !warning_code(warning.code)
            || model.warnings[..index].iter().any(|previous| previous.code == warning.code)
    }) {
        return false;
    }
    match &model.skin {
        None => skin_index == 0 && model.warnings.is_empty(),
        Some(Err(diagnostic)) => diagnostic.location.skin_index == skin_index && !warning_code(diagnostic.code),
        Some(Ok(skin)) => valid_skin(skin, model.mesh.vertices.len()),
    }
}

fn valid_skin(skin: &CookedSkin, vertex_count: usize) -> bool {
    let joint_count = skin.joints.len();
    vertex_count != 0 && skin.vertices.len() == vertex_count && (1..=MAX_SKIN_JOINTS).contains(&joint_count)
        && skin.vertices.iter().all(|vertex| {
            vertex.joints.iter().all(|&index| usize::from(index) < joint_count)
                && vertex.weights.iter().all(|&weight| weight.is_finite() && weight >= 0.0)
                && (vertex.weights.iter().sum::<f32>() - 1.0).abs() <= 1e-5
        })
        && skin.joints.iter().enumerate().all(|(index, joint)| {
            joint.parent.is_none_or(|parent| parent < index)
                && joint.rest_pose.translation.iter().chain(&joint.rest_pose.scale).chain(joint.inverse_bind_matrix.iter().flatten()).all(|value| value.is_finite())
                && unit_rotation(&joint.rest_pose.rotation)
        })
        && skin.clips.windows(2).all(|pair| pair[0].source_animation_index < pair[1].source_animation_index)
        && skin.clips.iter().all(|clip| {
            (!clip.tracks.is_empty() || !clip.morph_tracks.is_empty())
                && clip.tracks.windows(2).all(|pair| pair[0].joint_index < pair[1].joint_index)
                && clip.tracks.iter().all(|track| track.joint_index < joint_count && valid_track(track))
                && clip.morph_tracks.iter().all(|mt| {
                    mt.times.len() == mt.weights.len()
                        && animation::valid_times(&mt.times)
                        && mt.weights.iter().all(|w| w.is_finite())
                })
                && clip.tracks.iter().flat_map(track_end_times)
                    .chain(clip.morph_tracks.iter().filter_map(|mt| mt.times.last().copied()))
                    .reduce(f32::max) == Some(clip.duration)
        })
}

fn track_end_times(track: &CookedJointTrack) -> impl Iterator<Item = f32> + '_ {
    [
        track.translation.as_ref().and_then(|channel| channel.times.last()),
        track.rotation.as_ref().and_then(|channel| channel.times.last()),
        track.scale.as_ref().and_then(|channel| channel.times.last()),
    ].into_iter().flatten().copied()
}

fn valid_track(track: &CookedJointTrack) -> bool {
    track_end_times(track).next().is_some()
        && track.translation.as_ref().is_none_or(animation::valid_channel)
        && track.scale.as_ref().is_none_or(animation::valid_channel)
        && track.rotation.as_ref().is_none_or(|channel| animation::valid_channel(channel) && channel.values.iter().all(unit_rotation))
}

fn unit_rotation(value: &[f32; 4]) -> bool {
    (value.iter().map(|value| value * value).sum::<f32>() - 1.0).abs() <= 1e-4
}
