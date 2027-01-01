//! glTF morph target geometry cooking, animation track unpacking, and unit tests.

use super::{
    CookedAnimInterpolation, CookedMorphTarget, CookedMorphTrack, SkinDiagnostic,
    SkinDiagnosticCode::*, SkinDiagnosticLocation, Source, animation, warn_once,
};
use gltf::accessor::{DataType::*, Dimensions::*};
use gltf::animation::{Interpolation, util::ReadOutputs};
use gltf::json::validation::Checked::Valid;
use std::collections::HashMap;

pub const MAX_MORPH_TARGETS: usize = 32;

/// Maps `mesh_index -> (first_target_index, gltf_target_count)`.
pub(super) type MorphLayout = HashMap<usize, (usize, usize)>;

/// Maps `mesh_index -> targetNames` parsed from raw glTF/GLB JSON `extras`.
pub(super) type MorphTargetNames = HashMap<usize, Vec<String>>;

pub(super) fn extract_target_names(bytes: &[u8]) -> MorphTargetNames {
    let json_slice = if bytes.starts_with(b"glTF") {
        let Some(len_bytes) = bytes.get(12..16) else { return MorphTargetNames::new() };
        let len = u32::from_le_bytes(len_bytes.try_into().unwrap()) as usize;
        if bytes.get(16..20) != Some(b"JSON") {
            return MorphTargetNames::new();
        }
        let Some(slice) = bytes.get(20..20 + len) else { return MorphTargetNames::new() };
        slice
    } else {
        bytes
    };
    let Ok(root) = serde_json::from_slice::<serde_json::Value>(json_slice) else {
        return MorphTargetNames::new();
    };
    let mut out = MorphTargetNames::new();
    if let Some(meshes) = root.get("meshes").and_then(|v| v.as_array()) {
        for (idx, mesh) in meshes.iter().enumerate() {
            let Some(arr) = mesh.get("extras").and_then(|e| e.get("targetNames")).and_then(|v| v.as_array()) else {
                continue;
            };
            let names: Vec<String> = arr.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
            if !names.is_empty() {
                out.insert(idx, names);
            }
        }
    }
    out
}

pub(super) fn cook_morph_targets<'a>(
    meshes: impl Iterator<Item = gltf::Mesh<'a>>,
    buffers: &[gltf::buffer::Data],
    spans: &[(usize, usize)],
    total_vertices: usize,
    target_names: &MorphTargetNames,
) -> (Vec<CookedMorphTarget>, Vec<f32>, MorphLayout) {
    let mut targets: Vec<CookedMorphTarget> = Vec::new();
    let mut default_weights: Vec<f32> = Vec::new();
    let mut layout = MorphLayout::new();
    let mut prim_cursor = 0usize;

    for mesh in meshes {
        let mesh_index = mesh.index();
        let primitives: Vec<_> = mesh.primitives().collect();
        let mesh_target_count = primitives
            .iter()
            .map(|p| p.morph_targets().len())
            .max()
            .unwrap_or(0);
        if mesh_target_count == 0 {
            prim_cursor += primitives.len();
            continue;
        }
        let base_target = targets.len();
        let allowed = MAX_MORPH_TARGETS.saturating_sub(base_target);
        let cooked_count = mesh_target_count.min(allowed);
        layout.insert(mesh_index, (base_target, mesh_target_count));

        if cooked_count > 0 {
            let names = target_names.get(&mesh_index).map(Vec::as_slice).unwrap_or(&[]);
            let weights = mesh.weights().unwrap_or(&[]);
            for local_t in 0..cooked_count {
                let name = names
                    .get(local_t)
                    .cloned()
                    .unwrap_or_else(|| format!("Morph_{}", base_target + local_t));
                targets.push(CookedMorphTarget {
                    name,
                    position_deltas: vec![[0.0; 3]; total_vertices],
                    normal_deltas: vec![[0.0; 3]; total_vertices],
                });
                let w = weights.get(local_t).copied().unwrap_or(0.0);
                default_weights.push(if w.is_finite() { w } else { 0.0 });
            }
        }

        for prim in primitives {
            let (first, count) = spans.get(prim_cursor).copied().unwrap_or((0, 0));
            prim_cursor += 1;
            if cooked_count == 0 || count == 0 || first + count > total_vertices {
                continue;
            }
            let reader = prim.reader(|b| Some(&buffers[b.index()]));
            for (local_t, (positions, normals, _tangents)) in
                reader.read_morph_targets().take(cooked_count).enumerate()
            {
                let target = &mut targets[base_target + local_t];
                if let Some(positions) = positions {
                    for (i, delta) in positions.take(count).enumerate() {
                        if delta.iter().all(|v| v.is_finite()) {
                            target.position_deltas[first + i] = delta;
                        }
                    }
                }
                if let Some(normals) = normals {
                    for (i, delta) in normals.take(count).enumerate() {
                        if delta.iter().all(|v| v.is_finite()) {
                            target.normal_deltas[first + i] = delta;
                        }
                    }
                }
            }
        }
    }

    (targets, default_weights, layout)
}

pub(super) fn cook_morph_channel(
    source: &Source,
    channel: &gltf::animation::Channel<'_>,
    raw: &gltf::json::animation::Animation,
    raw_channel: &gltf::json::animation::Channel,
    morph_layout: &MorphLayout,
    location: SkinDiagnosticLocation,
    warnings: &mut Vec<SkinDiagnostic>,
    out_tracks: &mut Vec<CookedMorphTrack>,
) -> Result<Option<(f32, bool)>, SkinDiagnostic> {
    let node_index = raw_channel.target.node.value();
    let json = source.document.as_json();
    let node = json
        .nodes
        .get(node_index)
        .ok_or_else(|| location.diagnostic(InvalidAnimation, "morph animation targets a missing node"))?;
    let Some(mesh_idx) = node.mesh.map(|m| m.value()) else {
        return Ok(None);
    };
    let Some(&(base_target, raw_target_count)) = morph_layout.get(&mesh_idx) else {
        return Ok(None);
    };
    if raw_target_count == 0 {
        return Ok(None);
    }

    let error = || location.diagnostic(InvalidAnimation, "invalid morph animation sampler, times or weights");
    let sampler = raw.samplers.get(raw_channel.sampler.value()).ok_or_else(error)?;
    let Valid(interpolation) = sampler.interpolation else {
        return Err(error());
    };
    let cubic = interpolation == Interpolation::CubicSpline;
    let input = source.checked_accessor(sampler.input, Scalar, &[F32]).ok_or_else(error)?;
    let output = source
        .checked_accessor(sampler.output, Scalar, &[F32, I8, U8, I16, U16])
        .ok_or_else(error)?;
    let expected_outputs = input
        .count()
        .checked_mul(raw_target_count)
        .and_then(|n| n.checked_mul(if cubic { 3 } else { 1 }));
    if input.normalized()
        || output.normalized() != (output.data_type() != F32)
        || expected_outputs != Some(output.count())
    {
        return Err(error());
    }
    let reader = channel.reader(|buffer| Some(&source.buffers[buffer.index()]));
    let times: Vec<f32> = reader.read_inputs().ok_or_else(error)?.collect();
    if !animation::valid_times(&times) {
        return Err(error());
    }
    let end_time = *times.last().unwrap();
    let cooked_interp = if interpolation == Interpolation::Step {
        CookedAnimInterpolation::Step
    } else {
        CookedAnimInterpolation::Linear
    };
    if cubic {
        warn_once(
            warnings,
            location.diagnostic(
                CubicSplineDowngraded,
                "cubic spline morph weights were converted to linear interpolation",
            ),
        );
    }
    let ReadOutputs::MorphTargetWeights(raw_weights) = reader.read_outputs().ok_or_else(error)? else {
        return Err(error());
    };
    let flat: Vec<f32> = raw_weights.into_f32().collect();
    if flat.len() != output.count() || flat.iter().any(|w| !w.is_finite()) {
        return Err(error());
    }
    let key_count = times.len();
    for local_t in 0..raw_target_count {
        let target_index = base_target + local_t;
        if target_index >= MAX_MORPH_TARGETS {
            break;
        }
        let mut weights = Vec::with_capacity(key_count);
        for k in 0..key_count {
            let idx = if cubic {
                k * 3 * raw_target_count + raw_target_count + local_t
            } else {
                k * raw_target_count + local_t
            };
            weights.push(flat[idx]);
        }
        out_tracks.push(CookedMorphTrack {
            target_index,
            interpolation: cooked_interp,
            times: times.clone(),
            weights,
        });
    }
    Ok(Some((end_time, cubic)))
}

#[cfg(test)]
mod tests;
