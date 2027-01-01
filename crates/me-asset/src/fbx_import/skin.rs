//! FBX skeleton, skin weight normalization, and animation curve extraction.

use super::model::FbxIndex;
use crate::gltf_skin::{
    CookedAnimChannel, CookedAnimClip, CookedAnimInterpolation, CookedJoint, CookedJointPose,
    CookedJointTrack, CookedSkin, MAX_SKIN_JOINTS, SkinDiagnostic, SkinVertexData,
};
use me_base::{EulerRot, Mat4, Quat};
use std::collections::{BTreeMap, HashMap, HashSet};

const FBX_TICKS_PER_SEC: f64 = 46_186_158_000.0;

pub(super) fn build_skin(
    idx: &FbxIndex<'_>,
    ctrl_of_vert: &[(i64, usize)],
) -> Option<Result<CookedSkin, SkinDiagnostic>> {
    if idx.clusters.is_empty() {
        return None;
    }
    let mut joint_ids: Vec<i64> = idx
        .clusters
        .keys()
        .filter_map(|cid| {
            idx.oo_children
                .get(cid)
                .and_then(|kids| kids.iter().copied().find(|k| idx.models.contains_key(k)))
        })
        .collect();
    joint_ids.sort_unstable();
    joint_ids.dedup();
    if joint_ids.is_empty() || joint_ids.len() > MAX_SKIN_JOINTS {
        return None;
    }
    let mut ordered = Vec::with_capacity(joint_ids.len());
    let mut remaining = joint_ids.clone();
    while !remaining.is_empty() {
        let prev_len = remaining.len();
        remaining.retain(|&jid| {
            let parent = idx
                .oo_parents
                .get(&jid)
                .and_then(|ps| ps.iter().copied().find(|p| joint_ids.contains(p)));
            if parent.is_none_or(|p| ordered.contains(&p)) {
                ordered.push(jid);
                false
            } else {
                true
            }
        });
        if remaining.len() == prev_len {
            ordered.extend(remaining);
            break;
        }
    }
    let topo_by_id: HashMap<i64, usize> = ordered.iter().enumerate().map(|(i, &id)| (id, i)).collect();
    let geom_ids: HashSet<i64> = ctrl_of_vert.iter().map(|&(g, _)| g).collect();
    let single_geom = (geom_ids.len() == 1).then(|| *geom_ids.iter().next().unwrap());
    let mut ibm_by_joint = vec![Mat4::IDENTITY; ordered.len()];
    let mut weights_by_ctrl: HashMap<(i64, usize), Vec<(u16, f32)>> = HashMap::new();
    for (&cid, cluster) in &idx.clusters {
        let Some(jid) = idx
            .oo_children
            .get(&cid)
            .and_then(|kids| kids.iter().copied().find(|k| topo_by_id.contains_key(k)))
        else {
            continue;
        };
        let topo = topo_by_id[&jid];
        ibm_by_joint[topo] = cluster.transform_link.inverse();
        let Some(geom_id) = idx
            .oo_parents
            .get(&cid)
            .and_then(|ps| {
                ps.iter()
                    .copied()
                    .find(|p| geom_ids.contains(p))
                    .or_else(|| {
                        ps.iter().copied().find_map(|skin_id| {
                            idx.oo_parents
                                .get(&skin_id)?
                                .iter()
                                .copied()
                                .find(|g| geom_ids.contains(g))
                        })
                    })
            })
            .or(single_geom)
        else {
            continue;
        };
        for (&ctrl_i, &w) in cluster.indexes.iter().zip(&cluster.weights) {
            if let Ok(ctrl_u) = usize::try_from(ctrl_i)
                && w.is_finite()
                && w > 0.0
            {
                weights_by_ctrl
                    .entry((geom_id, ctrl_u))
                    .or_default()
                    .push((topo as u16, w as f32));
            }
        }
    }
    let joints: Vec<CookedJoint> = ordered
        .iter()
        .enumerate()
        .map(|(i, &jid)| {
            let m = &idx.models[&jid];
            let parent = idx
                .oo_parents
                .get(&jid)
                .and_then(|ps| ps.iter().copied().find_map(|p| topo_by_id.get(&p).copied()));
            let rot = euler_deg_to_quat(m.rotation_deg);
            CookedJoint {
                name: m.name.clone(),
                parent,
                rest_pose: CookedJointPose {
                    translation: m.translation,
                    rotation: rot.to_array(),
                    scale: m.scale,
                },
                inverse_bind_matrix: ibm_by_joint[i].to_cols_array_2d(),
            }
        })
        .collect();

    let vertices: Vec<SkinVertexData> = ctrl_of_vert
        .iter()
        .map(|&(geom_id, ctrl)| {
            let mut inf = weights_by_ctrl.get(&(geom_id, ctrl)).cloned().unwrap_or_default();
            inf.sort_by(|a, b| b.1.total_cmp(&a.1));
            inf.truncate(4);
            let sum: f32 = inf.iter().map(|(_, w)| *w).sum();
            let (mut j, mut w) = ([0u16; 4], [0.0f32; 4]);
            if sum > 1e-4 {
                for (slot, (ji, wi)) in inf.into_iter().enumerate() {
                    j[slot] = ji;
                    w[slot] = wi / sum;
                }
            } else {
                w[0] = 1.0;
            }
            SkinVertexData { joints: j, weights: w }
        })
        .collect();

    let clips = build_clips(idx, &topo_by_id);
    Some(Ok(CookedSkin { vertices, joints, clips }))
}

fn build_clips(idx: &FbxIndex<'_>, topo_by_id: &HashMap<i64, usize>) -> Vec<CookedAnimClip> {
    let mut clips = Vec::new();
    for (anim_i, &(stack_id, ref name)) in idx.anim_stacks.iter().enumerate() {
        let mut tracks_map: BTreeMap<usize, CookedJointTrack> = BTreeMap::new();
        let mut duration = 0.0f32;
        let layers = idx.oo_children.get(&stack_id).cloned().unwrap_or_default();
        for layer_id in layers {
            let cnodes = idx.oo_children.get(&layer_id).cloned().unwrap_or_default();
            for cnode_id in cnodes {
                let Some(&(_, model_id, ref prop_name)) = idx
                    .op_links
                    .iter()
                    .find(|(c, p, _)| *c == cnode_id && topo_by_id.contains_key(p))
                else {
                    continue;
                };
                let j_idx = topo_by_id[&model_id];
                let model = &idx.models[&model_id];
                let mut axis_curves: [Option<&(Vec<i64>, Vec<f64>)>; 3] = [None, None, None];
                for &(cid, pid, ref ax) in &idx.op_links {
                    if pid != cnode_id {
                        continue;
                    }
                    let Some(curve) = idx.anim_curves.get(&cid) else { continue };
                    match ax.as_str() {
                        "d|X" => axis_curves[0] = Some(curve),
                        "d|Y" => axis_curves[1] = Some(curve),
                        "d|Z" => axis_curves[2] = Some(curve),
                        _ => {}
                    }
                }
                let Some((times, vals)) = merge_xyz_curves(
                    axis_curves,
                    match prop_name.as_str() {
                        "Lcl Translation" => model.translation,
                        "Lcl Rotation" => model.rotation_deg,
                        "Lcl Scaling" => model.scale,
                        _ => continue,
                    },
                ) else {
                    continue;
                };
                if let Some(&last) = times.last() {
                    duration = duration.max(last);
                }
                let track = tracks_map
                    .entry(j_idx)
                    .or_insert_with(|| CookedJointTrack { joint_index: j_idx, ..Default::default() });
                match prop_name.as_str() {
                    "Lcl Translation" => {
                        track.translation = Some(CookedAnimChannel {
                            times,
                            values: vals,
                            interpolation: CookedAnimInterpolation::Linear,
                        });
                    }
                    "Lcl Scaling" => {
                        track.scale = Some(CookedAnimChannel {
                            times,
                            values: vals,
                            interpolation: CookedAnimInterpolation::Linear,
                        });
                    }
                    "Lcl Rotation" => {
                        let quats = vals.into_iter().map(|e| euler_deg_to_quat(e).to_array()).collect();
                        track.rotation = Some(CookedAnimChannel {
                            times,
                            values: quats,
                            interpolation: CookedAnimInterpolation::Linear,
                        });
                    }
                    _ => {}
                }
            }
        }
        let tracks: Vec<CookedJointTrack> = tracks_map.into_values().collect();
        if !tracks.is_empty() {
            clips.push(CookedAnimClip {
                name: name.clone(),
                duration,
                tracks,
                source_animation_index: anim_i,
                cubic_spline_downgraded: false,
                morph_tracks: Vec::new(),
            });
        }
    }
    clips
}

fn merge_xyz_curves(
    curves: [Option<&(Vec<i64>, Vec<f64>)>; 3],
    fallback: [f32; 3],
) -> Option<(Vec<f32>, Vec<[f32; 3]>)> {
    let mut ticks: Vec<i64> = curves.into_iter().flatten().flat_map(|(t, _)| t.iter().copied()).collect();
    if ticks.is_empty() {
        return None;
    }
    ticks.sort_unstable();
    ticks.dedup();
    let base = ticks[0].min(0);
    let times: Vec<f32> = ticks.iter().map(|&t| ((t - base) as f64 / FBX_TICKS_PER_SEC) as f32).collect();
    let vals = ticks
        .iter()
        .map(|&t| {
            std::array::from_fn(|axis| {
                curves[axis].and_then(|(ct, cv)| sample_curve(ct, cv, t)).unwrap_or(fallback[axis])
            })
        })
        .collect();
    Some((times, vals))
}

fn sample_curve(times: &[i64], values: &[f64], t: i64) -> Option<f32> {
    if times.is_empty() || values.is_empty() {
        return None;
    }
    let n = times.len().min(values.len());
    if t <= times[0] {
        return Some(values[0] as f32);
    }
    if t >= times[n - 1] {
        return Some(values[n - 1] as f32);
    }
    for w in 0..n - 1 {
        if t >= times[w] && t <= times[w + 1] {
            let span = (times[w + 1] - times[w]) as f64;
            let a = if span > 0.0 { (t - times[w]) as f64 / span } else { 0.0 };
            return Some((values[w] + (values[w + 1] - values[w]) * a) as f32);
        }
    }
    Some(values[n - 1] as f32)
}

fn euler_deg_to_quat(deg: [f32; 3]) -> Quat {
    Quat::from_euler(EulerRot::XYZ, deg[0].to_radians(), deg[1].to_radians(), deg[2].to_radians()).normalize()
}
