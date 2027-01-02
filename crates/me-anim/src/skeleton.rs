//! Skeletal hierarchy, joint poses, and GPU-ready skinning matrix palette evaluation.

use bytemuck::{Pod, Zeroable};
use me_base::{JointPose2D, Mat4, Quat, Vec3};
use me_ecs::{bevy_ecs, Component};

#[derive(Clone, Debug)]
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub inverse_bind_matrix: Mat4,
    pub rest_pose: JointPose,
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

impl From<JointPose2D> for JointPose {
    fn from(pose: JointPose2D) -> Self {
        let [x, y] = pose.translation;
        let [sx, sy] = pose.scale;
        let angle_deg = if pose.rotation_deg.is_finite() { pose.rotation_deg.rem_euclid(360.0) } else { 0.0 };
        Self { translation: Vec3::new(x, y, 0.0), rotation: Quat::from_rotation_z(angle_deg.to_radians()), scale: Vec3::new(sx, sy, 1.0) }
    }
}

impl JointPose {
    #[inline]
    pub fn to_mat4(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, normalize_joint_rotation(self.rotation), self.translation)
    }

    /// Fast path when `self.rotation` is already unit length.
    #[inline]
    pub fn to_mat4_normalized(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            translation: self.translation.lerp(other.translation, t),
            rotation: slerp_joint_rotation(self.rotation, other.rotation, t),
            scale: self.scale.lerp(other.scale, t),
        }
    }
}

#[inline]
pub(crate) fn normalize_joint_rotation(rotation: Quat) -> Quat {
    let length_squared = rotation.length_squared();
    // Skip sqrt when already unit length within 1e-6 (|len - 1| <= 5e-7).
    if (length_squared - 1.0).abs() <= 1e-6 { rotation }
    else if length_squared.is_finite() && length_squared > 0.0 { rotation * length_squared.sqrt().recip() }
    else { Quat::IDENTITY }
}

#[inline]
pub(crate) fn slerp_joint_rotation(from: Quat, to: Quat, weight: f32) -> Quat {
    // glam's slerp chooses the shortest arc for unit quaternions.
    normalize_joint_rotation(normalize_joint_rotation(from).slerp(normalize_joint_rotation(to), weight))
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

const _: () = assert!(size_of::<SkinMatrixGpu>() == 64);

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

/// Per-entity GPU skinning matrix palette in mesh space.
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

        let joints = &skeleton.joints[..n];
        let model_space = &mut self.model_space[..n];
        let palette = &mut self.palette[..n];

        if poses.len() == n {
            let poses = &poses[..n];
            for i in 0..n {
                let joint = &joints[i];
                let pose = poses[i];
                let len_sq = pose.rotation.length_squared();
                let local = if (len_sq - 1.0).abs() < 1e-4 {
                    pose.to_mat4_normalized()
                } else {
                    pose.to_mat4()
                };
                let model = match joint.parent {
                    Some(p) if p < i => model_space[p] * local,
                    _ => local,
                };
                model_space[i] = model;
                palette[i] = SkinMatrixGpu::from_mat4(model * joint.inverse_bind_matrix);
            }
            return;
        }

        for i in 0..n {
            let joint = &joints[i];
            let pose = poses.get(i).copied().unwrap_or(joint.rest_pose);
            let len_sq = pose.rotation.length_squared();
            let local = if (len_sq - 1.0).abs() < 1e-4 {
                pose.to_mat4_normalized()
            } else {
                pose.to_mat4()
            };
            let model = match joint.parent {
                Some(p) if p < i => model_space[p] * local,
                _ => local,
            };
            model_space[i] = model;
            palette[i] = SkinMatrixGpu::from_mat4(model * joint.inverse_bind_matrix);
        }
    }

    pub fn as_gpu_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.palette)
    }
}
