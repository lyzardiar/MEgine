use super::{CookedSkeleton, GltfSkinDiagnostic, GltfSkinDiagnosticCode as Code, SkinVertexData};

const WEIGHT_SUM_MIN: f32 = 1.0e-4;
const WEIGHT_SUM_TOLERANCE: f32 = 1.0e-2;

pub(crate) fn cook_primitive_weights(
    primitive: &gltf::Primitive<'_>, buffers: &[gltf::buffer::Data], skeleton: &CookedSkeleton,
    mesh_index: usize, vertex_base: usize, vertex_count: usize, vertices: &mut Vec<SkinVertexData>,
) -> Result<bool, GltfSkinDiagnostic> {
    use gltf::accessor::{DataType, Dimensions};
    use gltf::Semantic;
    let diagnostic = |code, message| {
        let mut diagnostic = GltfSkinDiagnostic::new(code, skeleton.skin_index, message);
        diagnostic.mesh_index = Some(mesh_index as u32);
        diagnostic.primitive_index = Some(primitive.index() as u32);
        diagnostic
    };
    let extra = primitive.attributes().any(|(semantic, _)| matches!(semantic, Semantic::Joints(1..) | Semantic::Weights(1..)));
    let valid_streams = primitive.get(&Semantic::Joints(0)).is_some_and(|accessor| {
        accessor.count() == vertex_count && accessor.dimensions() == Dimensions::Vec4
            && matches!(accessor.data_type(), DataType::U8 | DataType::U16) && !accessor.normalized()
    }) && primitive.get(&Semantic::Weights(0)).is_some_and(|accessor| {
        accessor.count() == vertex_count && accessor.dimensions() == Dimensions::Vec4
            && (matches!(accessor.data_type(), DataType::U8 | DataType::U16) && accessor.normalized()
                || accessor.data_type() == DataType::F32 && !accessor.normalized())
    });
    let invalid_streams = || diagnostic(Code::InvalidWeights, "expected readable JOINTS_0 and WEIGHTS_0 for every primitive vertex");
    if !valid_streams { return Err(invalid_streams()); }

    let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
    let joints = reader.read_joints(0).ok_or_else(invalid_streams)?.into_u16();
    let weights = reader.read_weights(0).ok_or_else(invalid_streams)?.into_f32();
    let remap = &skeleton.gltf_joint_to_topo;
    for (index, (mut joints, mut weights)) in joints.zip(weights).enumerate() {
        let sum = weights.iter().sum::<f32>();
        let at_vertex = |code, message| {
            let mut fault = diagnostic(code, message);
            fault.vertex_index = Some((vertex_base + index) as u32);
            fault.weight_sum = sum.is_finite().then_some(sum);
            fault
        };
        if weights.iter().any(|&weight| !weight.is_finite() || weight < 0.0) || !sum.is_finite() {
            return Err(at_vertex(Code::InvalidWeights, "weights must be finite and nonnegative"));
        }
        for (joint, &weight) in joints.iter_mut().zip(&weights) {
            if weight == 0.0 {
                *joint = 0;
            } else if let Some(&mapped) = remap.get(usize::from(*joint)) {
                *joint = mapped;
            } else {
                let mut fault = at_vertex(Code::JointIndexOutOfRange, "positive weight references a joint outside this skin");
                fault.joint_index = Some(u32::from(*joint));
                return Err(fault);
            }
        }
        if sum <= WEIGHT_SUM_MIN {
            return Err(at_vertex(Code::ZeroWeightSum, "retained weight sum must exceed 0.0001"));
        }
        if sum > 1.0 + WEIGHT_SUM_TOLERANCE || (!extra && sum < 1.0 - WEIGHT_SUM_TOLERANCE) {
            return Err(at_vertex(Code::UnnormalizedWeights, "weight sum differs from 1.0 by more than 0.01"));
        }
        for weight in &mut weights { *weight /= sum; }
        vertices.push(SkinVertexData { joints, weights });
    }
    if vertices.len() != vertex_base + vertex_count { return Err(invalid_streams()); }
    Ok(extra)
}

pub(crate) fn validate_cooked_weights(vertices: &[SkinVertexData], joint_count: usize) -> bool {
    vertices.iter().all(|vertex| {
        vertex.joints.iter().zip(vertex.weights).all(|(&joint, weight)| usize::from(joint) < joint_count && weight.is_finite() && weight >= 0.0)
            && (vertex.weights.iter().sum::<f32>() - 1.0).abs() <= 1.0e-5
    })
}
