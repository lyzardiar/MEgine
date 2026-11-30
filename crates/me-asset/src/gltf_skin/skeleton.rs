use super::{CookedJoint, CookedJointPose, CookedSkeleton, GltfSkinDiagnostic, GltfSkinDiagnosticCode as Code, MAX_SKIN_JOINTS, finite, normalize_rotation};
use me_base::Mat4;

pub(crate) fn cook_skeleton(doc: &gltf::Document, skin: gltf::Skin<'_>, buffers: &[gltf::buffer::Data]) -> Result<CookedSkeleton, GltfSkinDiagnostic> {
    let skin_index = skin.index() as u32;
    let nodes: Vec<_> = doc.nodes().collect();
    let joints: Vec<_> = skin.joints().map(|node| node.index()).collect();
    let fault = |code, joint_index: Option<usize>, message| {
        let mut diagnostic = GltfSkinDiagnostic::new(code, skin_index, message);
        diagnostic.joint_index = joint_index.map(|index| index as u32);
        diagnostic
    };
    if joints.is_empty() { return Err(fault(Code::InvalidSkeleton, None, "skin has no joints")); }
    if joints.len() > MAX_SKIN_JOINTS { return Err(fault(Code::JointLimitExceeded, None, "skin exceeds the 256 joint limit")); }

    let mut node_to_joint = vec![None; nodes.len()];
    for (index, &node) in joints.iter().enumerate() {
        if node_to_joint[node].replace(index).is_some() { return Err(fault(Code::InvalidSkeleton, Some(index), "duplicate joint node")); }
    }

    let inverse_bind = if let Some(accessor) = skin.inverse_bind_matrices() {
        use gltf::accessor::{DataType, Dimensions};
        if accessor.data_type() != DataType::F32 || accessor.dimensions() != Dimensions::Mat4 || accessor.normalized() || accessor.count() != joints.len() {
            return Err(fault(Code::InvalidInverseBindMatrix, None, "expected one FLOAT MAT4 inverse bind matrix per joint"));
        }
        let reader = skin.reader(|buffer| Some(&buffers[buffer.index()]));
        let matrices = reader.read_inverse_bind_matrices().ok_or_else(|| fault(Code::InvalidInverseBindMatrix, None, "unreadable inverse bind accessor"))?;
        let matrices: Vec<_> = matrices.collect();
        if matrices.len() != joints.len() { return Err(fault(Code::InvalidInverseBindMatrix, None, "inverse bind accessor count mismatch")); }
        if let Some(index) = matrices.iter().position(|matrix| !matrix.iter().all(finite)) {
            return Err(fault(Code::InvalidInverseBindMatrix, Some(index), "non-finite inverse bind matrix"));
        }
        matrices
    } else {
        vec![Mat4::IDENTITY.to_cols_array_2d(); joints.len()]
    };

    let mut parents = vec![Vec::new(); nodes.len()];
    for node in &nodes {
        for child in node.children() { parents[child.index()].push(node.index()); }
    }

    let mut source_joints = Vec::with_capacity(joints.len());
    for (index, &node_index) in joints.iter().enumerate() {
        let node = &nodes[node_index];
        let invalid_transform = || fault(Code::InvalidSkeleton, Some(index), "invalid joint or ancestor transform");
        let mut prefix = Mat4::IDENTITY;
        let mut current = node_index;
        let mut hops = 0;
        let parent = loop {
            match parents[current].as_slice() {
                [] => break None,
                [ancestor] => {
                    if let Some(parent) = node_to_joint[*ancestor] { break Some(parent); }
                    hops += 1;
                    if hops >= nodes.len() { return Err(fault(Code::InvalidSkeleton, Some(index), "cycle in joint ancestry")); }
                    prefix = node_matrix(&nodes[*ancestor]).ok_or_else(&invalid_transform)? * prefix;
                    current = *ancestor;
                }
                _ => return Err(fault(Code::InvalidSkeleton, Some(index), "joint ancestry has multiple parents")),
            }
        };
        let (rest_pose, local_prefix) = rest_pose(node).ok_or_else(&invalid_transform)?;
        prefix *= local_prefix;
        if !prefix.is_finite() || !(prefix * rest_pose.to_mat4()).is_finite() { return Err(invalid_transform()); }
        source_joints.push(Some(CookedJoint {
            name: node.name().map(str::to_owned).unwrap_or_else(|| format!("Joint {node_index}")),
            node_index, parent, inverse_bind_matrix: inverse_bind[index], rest_pose, parent_transform: prefix.to_cols_array_2d(),
        }));
    }

    let mut sorted = Vec::with_capacity(joints.len());
    let mut remap = vec![None; joints.len()];
    while sorted.len() < joints.len() {
        // Select an entire depth before updating the mapping, so siblings retain source order.
        let next: Vec<_> = source_joints.iter().enumerate().filter_map(|(index, pending)| {
            let joint = pending.as_ref()?;
            joint.parent.is_none_or(|parent| remap[parent].is_some()).then_some(index)
        }).collect();
        if next.is_empty() {
            let index = source_joints.iter().position(Option::is_some);
            return Err(fault(Code::InvalidSkeleton, index, "cycle in joint hierarchy"));
        }
        for index in next {
            let mut joint = source_joints[index].take().expect("pending joint selected above");
            joint.parent = joint.parent.and_then(|parent| remap[parent]);
            remap[index] = Some(sorted.len());
            sorted.push(joint);
        }
    }
    let gltf_joint_to_topo = remap.into_iter().map(|index| index.expect("all joints sorted") as u16).collect();
    Ok(CookedSkeleton { skin_index, joints: sorted, gltf_joint_to_topo })
}

fn rest_pose(node: &gltf::Node<'_>) -> Option<(CookedJointPose, Mat4)> {
    match node.transform() {
        gltf::scene::Transform::Decomposed { translation, rotation, scale } => {
            if !finite(&translation) || !finite(&scale) { return None; }
            Some((CookedJointPose { translation, rotation: normalize_rotation(rotation)?, scale }, Mat4::IDENTITY))
        }
        gltf::scene::Transform::Matrix { matrix } => {
            let local = Mat4::from_cols_array_2d(&matrix);
            if !local.is_finite() { return None; }
            // glTF matrix nodes cannot be animated. Retain the exact matrix even with zero scale.
            Some((CookedJointPose::default(), local))
        }
    }
}

fn node_matrix(node: &gltf::Node<'_>) -> Option<Mat4> {
    let (pose, prefix) = rest_pose(node)?;
    let matrix = prefix * pose.to_mat4();
    matrix.is_finite().then_some(matrix)
}
