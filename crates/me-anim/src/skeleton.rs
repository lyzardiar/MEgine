//! Skeletal hierarchy, joint poses, and GPU-ready skinning matrix palette evaluation.

use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{bevy_ecs, Component};

#[derive(Clone, Debug)]
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub inverse_bind_matrix: Mat4,
    pub rest_pose: JointPose,
    /// Static non-joint ancestors between this joint and its nearest parent joint.
    pub parent_transform: Mat4,
}

impl Joint {
    /// Convert a validated cooked glTF joint, preserving authored TRS and static ancestors.
    pub fn from_gltf(name: impl Into<String>, parent: Option<usize>, inverse_bind_matrix: &[[f32; 4]; 4], rest_pose: JointPose, parent_transform: &[[f32; 4]; 4]) -> Self {
        Self { name: name.into(), parent, inverse_bind_matrix: Mat4::from_cols_array_2d(inverse_bind_matrix), rest_pose, parent_transform: Mat4::from_cols_array_2d(parent_transform) }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct JointPose {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for JointPose {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl JointPose {
    pub fn from_gltf(translation: [f32; 3], rotation: [f32; 4], scale: [f32; 3]) -> Self {
        Self { translation: translation.into(), rotation: normalized_rotation(Quat::from_array(rotation)), scale: scale.into() }
    }

    #[inline]
    pub fn to_mat4(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            translation: self.translation.lerp(other.translation, t),
            rotation: slerp_normalized(self.rotation, other.rotation, t),
            scale: self.scale.lerp(other.scale, t),
        }
    }
}

pub(crate) fn normalized_rotation(rotation: Quat) -> Quat {
    let length_sq = rotation.length_squared();
    if length_sq.is_finite() && length_sq > 0.0 {
        rotation.normalize()
    } else {
        Quat::IDENTITY
    }
}

pub(crate) fn slerp_normalized(from: Quat, to: Quat, weight: f32) -> Quat {
    normalized_rotation(normalized_rotation(from).slerp(normalized_rotation(to), weight))
}

/// Topologically ordered skeleton (every `parent` index strictly `< joint_index`).
#[derive(Component, Clone, Debug, Default)]
pub struct Skeleton {
    pub joints: Vec<Joint>,
}

/// Strictly 64-byte POD matrix entry for direct GPU StorageBuffer skinning palette upload.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SkinMatrixGpu {
    pub cols: [[f32; 4]; 4],
}

impl SkinMatrixGpu {
    pub const IDENTITY: Self = Self {
        cols: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    #[inline]
    pub fn from_mat4(m: Mat4) -> Self {
        Self {
            cols: m.to_cols_array_2d(),
        }
    }
}

/// Per-entity GPU skinning matrix palette updated during `Stage::Animation`.
#[derive(Component, Clone, Debug, Default)]
pub struct SkinMatrices {
    pub model_space: Vec<Mat4>,
    pub palette: Vec<SkinMatrixGpu>,
}

impl SkinMatrices {
    pub fn evaluate(&mut self, skeleton: &Skeleton, poses: &[JointPose]) {
        let n = skeleton.joints.len();
        self.model_space.resize(n, Mat4::IDENTITY);
        self.palette.resize(n, SkinMatrixGpu::IDENTITY);

        for i in 0..n {
            let joint = &skeleton.joints[i];
            let local = poses.get(i).copied().unwrap_or(joint.rest_pose).to_mat4();
            let local = joint.parent_transform * local;
            let model = match joint.parent {
                Some(p) if p < i => self.model_space[p] * local,
                _ => local,
            };
            self.model_space[i] = model;
            self.palette[i] = SkinMatrixGpu::from_mat4(model * joint.inverse_bind_matrix);
        }
    }

    /// Keep rest joint matrices for inspection and use identity skinning for the mesh bind pose.
    pub fn evaluate_bind_pose(&mut self, skeleton: &Skeleton) {
        self.evaluate(skeleton, &[]);
        self.palette.fill(SkinMatrixGpu::IDENTITY);
    }

    pub fn as_gpu_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.palette)
    }
}
