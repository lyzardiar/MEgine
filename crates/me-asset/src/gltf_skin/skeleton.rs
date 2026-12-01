use super::{CookedJoint, CookedJointPose, CookedSkeleton, MAX_SKIN_JOINTS, SkinDiagnostic, SkinDiagnosticCode::*, SkinDiagnosticLocation, Source};
use gltf::accessor::{DataType::F32, Dimensions::Mat4 as Mat4Dimensions};
use gltf::json::scene::Node;
use me_base::{Mat3, Mat4, Quat, Vec3};
use std::collections::HashSet;

pub(super) struct Rig {
    pub joints: CookedSkeleton,
    pub to_topo: Vec<u16>,
    pub by_node: Vec<Option<usize>>,
    pub prefixes: Vec<JointPrefix>,
}

#[derive(Clone, Copy)]
pub(super) struct JointPrefix {
    pub matrix: Mat4,
    pub scale: Vec3,
}

impl JointPrefix {
    pub fn rotation(self, rotation: Quat) -> Option<Quat> {
        let (scale, folded, _) = decompose(self.matrix * Mat4::from_quat(rotation))?;
        // Independent scale and rotation channels must retain the same basis scale.
        let tolerance = self.scale.abs() * 1e-4;
        (scale - self.scale).abs().cmple(tolerance).all().then_some(folded)
    }
}

#[derive(Clone, Copy, Default)]
struct Parent {
    node: Option<usize>,
    invalid: bool,
}

pub(super) fn cook(source: &Source, location: SkinDiagnosticLocation) -> Result<Rig, SkinDiagnostic> {
    let json = source.document.as_json();
    let skin = &json.skins[location.skin_index as usize];
    let count = skin.joints.len();
    if count > MAX_SKIN_JOINTS {
        return Err(location.diagnostic(JointLimitExceeded, format!("{count} joints exceed the limit of {MAX_SKIN_JOINTS}")));
    }
    if count == 0 {
        return Err(location.diagnostic(InvalidSkeleton, "skin has no joints"));
    }
    let mut by_node = vec![None; json.nodes.len()];
    for (joint_index, node) in skin.joints.iter().enumerate() {
        let node_index = node.value();
        let location = SkinDiagnosticLocation { joint_index: Some(joint_index), node_index: Some(node_index), ..location };
        let index = by_node.get_mut(node_index).ok_or_else(|| location.diagnostic(InvalidSkeleton, "joint references a missing node"))?;
        if index.replace(joint_index).is_some() {
            return Err(location.diagnostic(InvalidSkeleton, "duplicate joint node"));
        }
    }

    let mut node_parents = vec![Parent::default(); json.nodes.len()];
    let mut bad_children = vec![false; json.nodes.len()];
    for (index, node) in json.nodes.iter().enumerate() {
        for child in node.children.iter().flatten() {
            if let Some(parent) = node_parents.get_mut(child.value()) {
                parent.invalid |= parent.node.replace(index).is_some();
            } else {
                bad_children[index] = true;
            }
        }
    }
    let mut parents = Vec::with_capacity(count);
    let mut prefixes = Vec::with_capacity(count);
    let mut children = vec![Vec::new(); count];
    let mut roots = Vec::new();
    for (joint_index, node) in skin.joints.iter().enumerate() {
        let node_index = node.value();
        let location = SkinDiagnosticLocation { joint_index: Some(joint_index), node_index: Some(node_index), ..location };
        let mut nearest = None;
        let mut prefix = Mat4::IDENTITY;
        let mut seen = HashSet::new();
        let mut ancestor = Some(node_index);
        while let Some(index) = ancestor {
            if !seen.insert(index) || node_parents[index].invalid || bad_children[index] {
                return Err(location.diagnostic(InvalidSkeleton, format!("invalid hierarchy at node {index}")));
            }
            if index != node_index && nearest.is_none() {
                if let Some(parent) = by_node[index] {
                    nearest = Some(parent);
                } else {
                    let transform = node_pose(&json.nodes[index]).ok_or_else(|| location.diagnostic(InvalidSkeleton, format!("invalid ancestor TRS at node {index}")))?;
                    prefix = pose_matrix(transform) * prefix;
                }
            }
            ancestor = node_parents[index].node;
        }
        if skin.skeleton.is_some_and(|root| !seen.contains(&root.value())) {
            return Err(location.diagnostic(InvalidSkeleton, "declared skeleton root is outside the joint ancestry"));
        }
        if let Some(parent) = nearest {
            children[parent].push(joint_index);
        } else {
            roots.push(joint_index);
        }
        parents.push(nearest);
        prefixes.push(prefix);
    }

    let inverse_bind_matrices = read_inverse_binds(source, location, count)?;
    let mut order = Vec::with_capacity(count);
    let mut level = roots;
    while !level.is_empty() {
        level.sort_unstable();
        order.extend_from_slice(&level);
        level = level.into_iter().flat_map(|joint| children[joint].iter().copied()).collect();
    }
    let mut to_topo = vec![0; count];
    for (topo, &old) in order.iter().enumerate() {
        to_topo[old] = topo as u16;
    }
    let mut joints = Vec::with_capacity(count);
    let mut topo_prefixes = Vec::with_capacity(count);
    for old in order {
        let node_index = skin.joints[old].value();
        let node = &json.nodes[node_index];
        let location = SkinDiagnosticLocation { joint_index: Some(old), node_index: Some(node_index), ..location };
        let pose = node_pose(node).ok_or_else(|| location.diagnostic(InvalidSkeleton, "invalid joint TRS"))?;
        let matrix = prefixes[old];
        let (scale, rotation, _) = decompose(matrix * Mat4::from_quat(Quat::from_array(pose.rotation)))
            .ok_or_else(|| location.diagnostic(InvalidSkeleton, "joint ancestor chain cannot be represented by TRS"))?;
        let translation = matrix.transform_point3(Vec3::from_array(pose.translation));
        let rest_scale = scale * Vec3::from_array(pose.scale);
        if !translation.is_finite() || !rest_scale.is_finite() {
            return Err(location.diagnostic(InvalidSkeleton, "non-finite folded joint TRS"));
        }
        joints.push(CookedJoint {
            name: node.name.clone().unwrap_or_else(|| format!("Joint_{node_index}")),
            parent: parents[old].map(|parent| usize::from(to_topo[parent])),
            rest_pose: CookedJointPose { translation: translation.to_array(), rotation: rotation.to_array(), scale: rest_scale.to_array() },
            inverse_bind_matrix: inverse_bind_matrices[old],
        });
        topo_prefixes.push(JointPrefix { matrix, scale });
    }
    for slot in by_node.iter_mut().flatten() {
        *slot = usize::from(to_topo[*slot]);
    }
    Ok(Rig { joints, to_topo, by_node, prefixes: topo_prefixes })
}

fn read_inverse_binds(source: &Source, location: SkinDiagnosticLocation, count: usize) -> Result<Vec<[[f32; 4]; 4]>, SkinDiagnostic> {
    let skin = &source.document.as_json().skins[location.skin_index as usize];
    let Some(index) = skin.inverse_bind_matrices else {
        return Ok(vec![Mat4::IDENTITY.to_cols_array_2d(); count]);
    };
    let error = || location.diagnostic(InvalidInverseBindMatrix, format!("expected at least {count} MAT4 inverse bind matrices"));
    let accessor = source.checked_accessor(index, Mat4Dimensions, &[F32]).ok_or_else(error)?;
    if accessor.count() < count || accessor.normalized() {
        return Err(error());
    }
    let iter = gltf::accessor::Iter::new(accessor, |buffer| Some(&source.buffers[buffer.index()][..])).ok_or_else(error)?;
    let mut matrices = Vec::with_capacity(count);
    for (joint_index, matrix) in iter.enumerate() {
        let matrix: [[f32; 4]; 4] = matrix;
        if matrix.iter().flatten().any(|value| !value.is_finite()) {
            let location = SkinDiagnosticLocation { joint_index: Some(joint_index), node_index: skin.joints.get(joint_index).map(|index| index.value()), ..location };
            return Err(location.diagnostic(InvalidInverseBindMatrix, "non-finite inverse bind matrix"));
        }
        if joint_index < count {
            matrices.push(matrix);
        }
    }
    Ok(matrices)
}

fn node_pose(node: &Node) -> Option<CookedJointPose> {
    if let Some(matrix) = node.matrix {
        if node.translation.is_some() || node.rotation.is_some() || node.scale.is_some() {
            return None;
        }
        let (scale, rotation, translation) = decompose(Mat4::from_cols_array(&matrix))?;
        return Some(CookedJointPose { translation: translation.to_array(), rotation: rotation.to_array(), scale: scale.to_array() });
    }
    let translation = node.translation.unwrap_or([0.0; 3]);
    let scale = node.scale.unwrap_or([1.0; 3]);
    if translation.iter().chain(&scale).any(|value| !value.is_finite()) {
        return None;
    }
    let rotation = normalized_rotation(node.rotation.map_or([0.0, 0.0, 0.0, 1.0], |rotation| rotation.0))?.to_array();
    Some(CookedJointPose { translation, rotation, scale })
}

fn pose_matrix(pose: CookedJointPose) -> Mat4 {
    Mat4::from_scale_rotation_translation(Vec3::from_array(pose.scale), Quat::from_array(pose.rotation), Vec3::from_array(pose.translation))
}

pub(super) fn normalized_rotation(value: [f32; 4]) -> Option<Quat> {
    let max = value.iter().map(|value| value.abs()).fold(0.0, f32::max);
    if max == 0.0 || value.iter().any(|value| !value.is_finite()) {
        return None;
    }
    Some(Quat::from_array(value.map(|value| value / max)).normalize())
}

fn decompose(matrix: Mat4) -> Option<(Vec3, Quat, Vec3)> {
    if !matrix.is_finite() || [matrix.x_axis.w, matrix.y_axis.w, matrix.z_axis.w, matrix.w_axis.w] != [0.0, 0.0, 0.0, 1.0] {
        return None;
    }
    let (x, y, z) = (matrix.x_axis.truncate(), matrix.y_axis.truncate(), matrix.z_axis.truncate());
    let mut scale = Vec3::new(x.length(), y.length(), z.length());
    if !scale.is_finite() || scale.min_element() == 0.0 {
        return None;
    }
    let (mut x, y, z) = (x / scale.x, y / scale.y, z / scale.z);
    if x.dot(y).abs().max(x.dot(z).abs()).max(y.dot(z).abs()) > 1e-4 {
        return None;
    }
    if x.cross(y).dot(z) < 0.0 {
        x = -x;
        scale.x = -scale.x;
    }
    Some((scale, Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize(), matrix.w_axis.truncate()))
}
