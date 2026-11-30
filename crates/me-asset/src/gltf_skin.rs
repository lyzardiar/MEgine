//! CPU-only glTF skinning data. Slot 0 remains the existing static mesh.

use crate::CookedMesh;
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Quat};
use rkyv::{Archive, Deserialize, Serialize};

mod animation;
mod skeleton;
mod weights;
pub(crate) use animation::{cook_clips, valid_clips};
pub(crate) use skeleton::cook_skeleton;
pub(crate) use weights::{cook_primitive_weights, validate_cooked_weights};

pub const MAX_SKIN_JOINTS: usize = 256;

/// Slot 1: Uint16x4 at byte 0, Float32x4 at byte 8. Indices address the cooked topology.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct SkinVertexData {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<SkinVertexData>() == 24);

#[derive(Clone, Debug)]
pub struct CookedGltfMesh {
    pub mesh: CookedMesh,
    pub skin: Option<CookedSkin>,
    pub diagnostics: Vec<GltfSkinDiagnostic>,
}

impl CookedGltfMesh {
    /// Fatal diagnostic shared by the Editor static fallback and Player preflight.
    pub fn skin_error(&self) -> Option<&GltfSkinDiagnostic> {
        self.diagnostics.iter().find(|diagnostic| diagnostic.code.is_error())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CookedSkin {
    /// One entry per Slot 0 vertex, in identical primitive and vertex order.
    pub vertices: Vec<SkinVertexData>,
    pub skeleton: CookedSkeleton,
    pub clips: Vec<CookedAnimClip>,
}

#[derive(Clone, Debug, PartialEq, Archive, Serialize, Deserialize)]
pub struct CookedSkeleton {
    pub skin_index: u32,
    /// Every parent precedes its children.
    pub joints: Vec<CookedJoint>,
    /// Index in the source skin's joints array -> index in joints above.
    pub gltf_joint_to_topo: Vec<u16>,
}

#[derive(Clone, Debug, PartialEq, Archive, Serialize, Deserialize)]
pub struct CookedJoint {
    pub name: String,
    pub node_index: usize,
    pub parent: Option<usize>,
    pub inverse_bind_matrix: [[f32; 4]; 4],
    /// Authored local TRS and the defaults for unanimated channels.
    pub rest_pose: CookedJointPose,
    /// Static non-joint ancestors, in parent-to-child order, up to the nearest joint.
    pub parent_transform: [[f32; 4]; 4],
}

impl CookedJoint {
    /// Evaluate the joint local matrix after sampling this joint's authored TRS channels.
    pub fn local_matrix(&self, pose: CookedJointPose) -> Mat4 {
        Mat4::from_cols_array_2d(&self.parent_transform) * pose.to_mat4()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Archive, Serialize, Deserialize)]
pub struct CookedJointPose {
    pub translation: [f32; 3],
    /// XYZW, normalized.
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl CookedJointPose {
    pub fn to_mat4(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale.into(), Quat::from_array(self.rotation), self.translation.into())
    }
}

impl Default for CookedJointPose {
    fn default() -> Self {
        Self { translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] }
    }
}

#[derive(Clone, Debug, PartialEq, Archive, Serialize, Deserialize)]
pub struct CookedAnimClip {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<CookedJointTrack>,
}

#[derive(Clone, Debug, PartialEq, Archive, Serialize, Deserialize)]
pub struct CookedJointTrack {
    pub joint_index: usize,
    pub translation: Option<CookedAnimChannel<3>>,
    pub rotation: Option<CookedAnimChannel<4>>,
    pub scale: Option<CookedAnimChannel<3>>,
}

/// Each channel keeps its own timeline and interpolation.
#[derive(Clone, Debug, PartialEq, Archive, Serialize, Deserialize)]
pub struct CookedAnimChannel<const N: usize> {
    pub interpolation: CurveInterpMode,
    pub times: Vec<f32>,
    pub values: Vec<[f32; N]>,
    pub cubic_spline_downgraded: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Archive, Serialize, Deserialize)]
pub enum CurveInterpMode {
    Stepped,
    Linear,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Archive, Serialize, Deserialize)]
pub enum GltfSkinDiagnosticCode {
    InvalidWeights,
    JointIndexOutOfRange,
    ZeroWeightSum,
    UnnormalizedWeights,
    InvalidSkeleton,
    JointLimitExceeded,
    InvalidInverseBindMatrix,
    InvalidAnimation,
    ExtraInfluencesTruncated,
    CubicSplineDowngraded,
}

impl GltfSkinDiagnosticCode {
    pub const fn is_error(self) -> bool {
        !matches!(self, Self::ExtraInfluencesTruncated | Self::CubicSplineDowngraded)
    }
}

#[derive(Clone, Debug, PartialEq, Archive, Serialize, Deserialize)]
pub struct GltfSkinDiagnostic {
    pub code: GltfSkinDiagnosticCode,
    pub skin_index: u32,
    pub mesh_index: Option<u32>,
    pub primitive_index: Option<u32>,
    /// Index into the concatenated Slot 0 stream.
    pub vertex_index: Option<u32>,
    /// Index into the original glTF skin's joints array.
    pub joint_index: Option<u32>,
    pub animation_index: Option<u32>,
    pub channel_index: Option<u32>,
    pub weight_sum: Option<f32>,
    pub message: String,
}

impl GltfSkinDiagnostic {
    pub(crate) fn new(code: GltfSkinDiagnosticCode, skin_index: u32, message: impl Into<String>) -> Self {
        Self { code, skin_index, message: message.into(), mesh_index: None, primitive_index: None, vertex_index: None, joint_index: None, animation_index: None, channel_index: None, weight_sum: None }
    }
}

impl std::fmt::Display for GltfSkinDiagnostic {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}: skin #{}", self.code, self.skin_index)?;
        for (label, index) in [("mesh", self.mesh_index), ("primitive", self.primitive_index), ("vertex", self.vertex_index), ("joint", self.joint_index), ("animation", self.animation_index), ("channel", self.channel_index)] {
            if let Some(index) = index { write!(formatter, ", {label} #{index}")?; }
        }
        if let Some(sum) = self.weight_sum { write!(formatter, ", weight sum {sum:.3}")?; }
        write!(formatter, " ({})", self.message)
    }
}

fn normalize_rotation(value: [f32; 4]) -> Option<[f32; 4]> {
    let magnitude = value.iter().map(|item| item.abs()).fold(0.0, f32::max);
    if magnitude == 0.0 || !value.iter().all(|item| item.is_finite()) { return None; }
    Some(Quat::from_array(value.map(|item| item / magnitude)).normalize().to_array())
}

fn finite<const N: usize>(value: &[f32; N]) -> bool {
    value.iter().all(|item| item.is_finite())
}

fn normalized(value: &[f32; 4]) -> bool {
    finite(value) && (Quat::from_array(*value).length_squared() - 1.0).abs() <= 1.0e-4
}

pub(crate) fn valid_skeleton(skeleton: &CookedSkeleton) -> bool {
    let count = skeleton.joints.len();
    if !(1..=MAX_SKIN_JOINTS).contains(&count) || skeleton.gltf_joint_to_topo.len() != count { return false; }
    let mut seen = [false; MAX_SKIN_JOINTS];
    for &joint in &skeleton.gltf_joint_to_topo {
        if usize::from(joint) >= count || std::mem::replace(&mut seen[usize::from(joint)], true) { return false; }
    }
    skeleton.joints.iter().enumerate().all(|(index, joint)| {
        joint.parent.is_none_or(|parent| parent < index)
            && joint.inverse_bind_matrix.iter().all(finite) && joint.parent_transform.iter().all(finite)
            && finite(&joint.rest_pose.translation) && finite(&joint.rest_pose.scale) && normalized(&joint.rest_pose.rotation)
            && joint.local_matrix(joint.rest_pose).is_finite()
    })
}
