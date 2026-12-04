//! SpriteRig2D authoring data, topology, inverse binds, and mesh validation.

use me_base::{AssetGuid, Mat4};
pub use me_base::JointPose2D;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod io;
pub use io::{SpriteRigAssetIndex, SpriteRigAssetSource};

#[cfg(test)]
mod tests;

const MIN_BIND_SCALE: f32 = 1e-5;
const MIN_BIND_DETERMINANT: f32 = 1e-8;
const MIN_WEIGHT_SUM: f64 = 1e-4;
const WEIGHT_SUM_TOLERANCE: f64 = 1e-2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpriteRig2DAsset {
    pub schema_version: u32,
    pub skeleton: Skeleton2DAsset,
    pub mesh: SpriteSkinMesh2D,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skeleton2DAsset {
    pub next_joint_id: u32,
    pub joints: Vec<Joint2DDef>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Joint2DDef {
    pub id: u32,
    pub name: String,
    pub parent_id: Option<u32>,
    pub bind_pose: JointPose2D,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpriteSkinMesh2D {
    pub source_sprite_guid: AssetGuid,
    #[serde(default)]
    pub source_sprite_path: String,
    pub source_sprite_slice_id: u32,
    pub reference_size_px: [u32; 2],
    pub vertices: Vec<SkinVertex2D>,
    pub indices: Vec<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkinVertex2D {
    pub pos_px: [f32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uv_norm: Option<[f32; 2]>,
    #[serde(with = "influence_slots")]
    pub influences: [BoneWeight2D; 4],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoneWeight2D {
    pub joint_id: u32,
    pub weight: f32,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SpriteRigFaultCode {
    RigMissing,
    RigInvalid,
    InvalidWeights,
    SingularBindPose,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum SpriteRigError {
    #[error("RigMissing (GUID {guid:?}, path hint {hint:?}): asset or sidecar is missing")]
    RigMissing { guid: Option<AssetGuid>, hint: String },
    #[error("RigInvalid (joint {joint_id:?}, vertex {vertex_index:?}): {reason}")]
    RigInvalid { joint_id: Option<u32>, vertex_index: Option<usize>, reason: String },
    #[error("InvalidWeights at vertex {vertex_index} (joint {joint_id:?}): {reason}")]
    InvalidWeights { vertex_index: usize, joint_id: Option<u32>, reason: String },
    #[error("SingularBindPose at joint #{joint_id}: bind matrix is singular or non-finite")]
    SingularBindPose { joint_id: u32 },
}

impl SpriteRigError {
    pub fn code(&self) -> SpriteRigFaultCode {
        match self {
            Self::RigMissing { .. } => SpriteRigFaultCode::RigMissing,
            Self::RigInvalid { .. } => SpriteRigFaultCode::RigInvalid,
            Self::InvalidWeights { .. } => SpriteRigFaultCode::InvalidWeights,
            Self::SingularBindPose { .. } => SpriteRigFaultCode::SingularBindPose,
        }
    }

    pub fn joint_id(&self) -> Option<u32> {
        match self {
            Self::RigMissing { .. } => None,
            Self::RigInvalid { joint_id, .. } | Self::InvalidWeights { joint_id, .. } => *joint_id,
            Self::SingularBindPose { joint_id } => Some(*joint_id),
        }
    }

    pub fn vertex_index(&self) -> Option<usize> {
        match self {
            Self::RigInvalid { vertex_index, .. } => *vertex_index,
            Self::InvalidWeights { vertex_index, .. } => Some(*vertex_index),
            _ => None,
        }
    }
}

impl Default for SpriteRig2DAsset {
    fn default() -> Self {
        let root = Joint2DDef { id: 1, name: "Root".into(), parent_id: None, bind_pose: JointPose2D::default() };
        let forearm = Joint2DDef { id: 2, name: "Forearm".into(), parent_id: Some(1), bind_pose: JointPose2D { translation: [1.0, 0.0], ..JointPose2D::default() } };
        let mut vertices = Vec::with_capacity(6);
        for y in [0.0, 8.0] {
            for (column, x) in [0.0, 8.0, 16.0].into_iter().enumerate() {
                let mut influences = [BoneWeight2D::default(); 4];
                match column {
                    0 => influences[0] = BoneWeight2D { joint_id: 1, weight: 1.0 },
                    1 => {
                        influences[0] = BoneWeight2D { joint_id: 1, weight: 0.5 };
                        influences[1] = BoneWeight2D { joint_id: 2, weight: 0.5 };
                    }
                    _ => influences[0] = BoneWeight2D { joint_id: 2, weight: 1.0 },
                }
                vertices.push(SkinVertex2D { pos_px: [x, y], uv_norm: None, influences });
            }
        }
        Self {
            schema_version: Self::SCHEMA_VERSION,
            skeleton: Skeleton2DAsset { next_joint_id: 3, joints: vec![root, forearm] },
            mesh: SpriteSkinMesh2D {
                source_sprite_guid: AssetGuid::ZERO, source_sprite_path: String::new(), source_sprite_slice_id: 0,
                reference_size_px: [16, 8], vertices, indices: vec![0, 3, 4, 0, 4, 1, 1, 4, 5, 1, 5, 2],
            },
        }
    }
}

impl SpriteRig2DAsset {
    pub const SCHEMA_VERSION: u32 = 1;
    pub const EXTENSION: &str = ".spriterig.ron";

    pub fn is_asset_path(path: &std::path::Path) -> bool {
        path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.to_ascii_lowercase().ends_with(Self::EXTENSION))
    }

    /// Strict save gate. Zero-weight slots must have ID 0.
    pub fn validate(&self) -> Result<(), SpriteRigError> {
        self.validate_structure()?;
        self.mesh.checked_weight_sums(&self.skeleton, true, false)?;
        Ok(())
    }

    /// Normalize all vertices as one authoring operation, including drafts outside the save tolerance.
    /// A rejected vertex leaves the entire draft untouched.
    pub fn normalize_weights(&mut self) -> Result<(), SpriteRigError> {
        let sums = self.mesh.checked_weight_sums(&self.skeleton, false, true)?;
        self.mesh.apply_weight_sums(sums);
        Ok(())
    }

    /// Remove an unused joint without changing the allocation cursor.
    pub fn remove_joint(&mut self, id: u32) -> Result<(), SpriteRigError> {
        let index = self.skeleton.joints.iter().position(|joint| joint.id == id).ok_or_else(|| invalid(Some(id), None, "joint does not exist"))?;
        if self.skeleton.joints.len() == 1 {
            return Err(invalid(Some(id), None, "the skeleton must retain at least one joint"));
        }
        if let Some(child) = self.skeleton.joints.iter().find(|joint| joint.parent_id == Some(id)) {
            return Err(invalid(Some(id), None, format!("is the parent of joint #{}", child.id)));
        }
        if let Some(vertex) = self.mesh.vertices.iter().position(|vertex| vertex.influences.iter().any(|slot| slot.joint_id == id && slot.weight > 0.0)) {
            return Err(invalid(Some(id), Some(vertex), "joint is used by a vertex influence"));
        }
        self.skeleton.joints.remove(index);
        Ok(())
    }

    fn validate_structure(&self) -> Result<(), SpriteRigError> {
        if self.schema_version != Self::SCHEMA_VERSION {
            return Err(invalid(None, None, format!("unsupported schema version {}", self.schema_version)));
        }
        self.skeleton.inverse_bind_matrices()?;
        self.mesh.validate_geometry()
    }
}

impl SpriteSkinMesh2D {
    /// Validate geometry and weights against an already validated skeleton.
    pub fn validate_for_skeleton(&self, skeleton: &Skeleton2DAsset) -> Result<(), SpriteRigError> {
        self.validate_geometry()?;
        self.checked_weight_sums(skeleton, true, false)?;
        Ok(())
    }

    fn checked_weight_sums(&self, skeleton: &Skeleton2DAsset, strict_sum: bool, clear_empty_ids: bool) -> Result<Vec<f64>, SpriteRigError> {
        let ids = skeleton.joints.iter().map(|joint| joint.id).collect::<BTreeSet<_>>();
        self.vertices.iter().enumerate().map(|(index, vertex)| {
            let mut used = [0; 4];
            let mut sum = 0.0;
            for (slot_index, slot) in vertex.influences.iter().enumerate() {
                let id = slot.joint_id;
                let fault = |reason| SpriteRigError::InvalidWeights { vertex_index: index, joint_id: (id != 0).then_some(id), reason };
                if !slot.weight.is_finite() || slot.weight < 0.0 {
                    return Err(fault(format!("slot {slot_index} must have a finite nonnegative weight")));
                }
                if slot.weight == 0.0 {
                    if !clear_empty_ids && id != 0 {
                        return Err(fault(format!("empty slot {slot_index} must use joint ID 0")));
                    }
                    continue;
                }
                if id == 0 || !ids.contains(&id) || used[..slot_index].contains(&id) {
                    return Err(fault(format!("slot {slot_index} references an unknown or repeated joint #{id}")));
                }
                used[slot_index] = id;
                sum += f64::from(slot.weight);
            }
            if sum <= MIN_WEIGHT_SUM || (strict_sum && (sum - 1.0).abs() > WEIGHT_SUM_TOLERANCE) {
                return Err(SpriteRigError::InvalidWeights { vertex_index: index, joint_id: None, reason: format!("weight sum is {sum:.6}") });
            }
            Ok(sum)
        }).collect()
    }

    fn apply_weight_sums(&mut self, sums: Vec<f64>) {
        for (vertex, sum) in self.vertices.iter_mut().zip(sums) {
            let slots = &mut vertex.influences;
            for slot in slots.iter_mut() {
                slot.weight = (f64::from(slot.weight) / sum) as f32;
            }
            vertex.canonicalize_influences();
        }
    }
}

impl Skeleton2DAsset {
    pub const MAX_JOINTS: usize = 64;

    /// Allocate the next ID. Editors restoring undo snapshots must retain the allocation high-water mark.
    pub fn add_joint(&mut self, name: String, parent_id: Option<u32>, bind_pose: JointPose2D) -> Result<u32, SpriteRigError> {
        let id = self.next_joint_id;
        if id == 0 || self.joints.iter().any(|joint| joint.id >= id) || self.joints.len() >= Self::MAX_JOINTS {
            return Err(invalid(Some(id), None, "invalid allocation cursor or joint limit reached"));
        }
        let next_id = id.checked_add(1).ok_or_else(|| invalid(Some(id), None, "joint ID space exhausted"))?;
        let name = name.trim();
        if name.is_empty() || self.joints.iter().any(|joint| joint.name.trim() == name) {
            return Err(invalid(Some(id), None, "joint name must be nonempty and unique"));
        }
        if parent_id.is_some_and(|parent| parent == 0 || !self.joints.iter().any(|joint| joint.id == parent)) {
            return Err(invalid(Some(id), None, "parent must be an existing joint"));
        }
        self.joints.push(Joint2DDef { id, name: name.into(), parent_id, bind_pose });
        self.next_joint_id = next_id;
        Ok(id)
    }

    /// Topology-ordered inverse model-space binds for animation consumers.
    pub fn inverse_bind_matrices(&self) -> Result<Vec<Mat4>, SpriteRigError> {
        if !(1..=Self::MAX_JOINTS).contains(&self.joints.len()) || self.next_joint_id == 0 {
            return Err(invalid(None, None, "expected 1 to 64 joints and a nonzero next_joint_id"));
        }
        let mut names = BTreeSet::new();
        let mut models = BTreeMap::new();
        let mut inverses = Vec::with_capacity(self.joints.len());
        for joint in &self.joints {
            let id = joint.id;
            if id == 0 || id >= self.next_joint_id || models.contains_key(&id) {
                return Err(invalid(Some(id), None, format!("invalid or repeated ID (next_joint_id {})", self.next_joint_id)));
            }
            if joint.name.trim().is_empty() || !names.insert(joint.name.trim()) {
                return Err(invalid(Some(id), None, "joint name must be nonempty and unique"));
            }
            let parent = match joint.parent_id {
                Some(parent) => *models.get(&parent).ok_or_else(|| invalid(Some(id), None, format!("parent #{parent} must precede this joint")))?,
                None => Mat4::IDENTITY,
            };
            let pose = joint.bind_pose;
            if !pose.is_finite() {
                return Err(invalid(Some(id), None, "bind pose contains a non-finite value"));
            }
            let model = parent * pose.to_mat4();
            let det = model.x_axis.x * model.y_axis.y - model.x_axis.y * model.y_axis.x;
            if pose.scale.into_iter().any(|scale| scale.abs() < MIN_BIND_SCALE) || !model.is_finite() || !det.is_finite() || det.abs() < MIN_BIND_DETERMINANT {
                return Err(SpriteRigError::SingularBindPose { joint_id: id });
            }
            let inverse = model.inverse();
            if !inverse.is_finite() {
                return Err(SpriteRigError::SingularBindPose { joint_id: id });
            }
            models.insert(id, model);
            inverses.push(inverse);
        }
        Ok(inverses)
    }
}

impl SpriteSkinMesh2D {
    pub const MAX_VERTICES: usize = 4096;
    pub const MAX_INDICES: usize = 24576;

    fn validate_geometry(&self) -> Result<(), SpriteRigError> {
        if self.reference_size_px.contains(&0) {
            return Err(invalid(None, None, "reference size must be positive on both axes"));
        }
        if !(3..=Self::MAX_VERTICES).contains(&self.vertices.len()) {
            return Err(invalid(None, None, "expected 3 to 4096 vertices"));
        }
        if !(3..=Self::MAX_INDICES).contains(&self.indices.len()) || !self.indices.len().is_multiple_of(3) {
            return Err(invalid(None, None, "expected 1 to 8192 triangles"));
        }
        for (index, vertex) in self.vertices.iter().enumerate() {
            if !vertex.pos_px.into_iter().zip(self.reference_size_px).all(|(position, limit)| f64::from(position) >= 0.0 && f64::from(position) <= f64::from(limit)) {
                return Err(invalid(None, Some(index), "pixel position is outside the reference rectangle or non-finite"));
            }
            if vertex.uv_norm.is_some_and(|uv| !uv.into_iter().all(|value| (0.0..=1.0).contains(&value))) {
                return Err(invalid(None, Some(index), "local UV must be finite and within [0, 1]"));
            }
        }
        for (triangle, indices) in self.indices.chunks_exact(3).enumerate() {
            for (corner, &index) in indices.iter().enumerate() {
                let index_usize = usize::from(index);
                if index_usize >= self.vertices.len() || indices[..corner].contains(&index) {
                    return Err(invalid(None, Some(index_usize), format!("triangle {triangle} has an out-of-range or repeated index")));
                }
            }
        }
        Ok(())
    }
}

impl SkinVertex2D {

    /// Close the f32 rounding remainder in the slot order used by skinning.
    pub fn canonicalize_influences(&mut self) {
        let slots = &mut self.influences;
        if slots.iter().map(|slot| slot.weight).sum::<f32>() != 1.0
            && let Some(last) = slots.iter().rposition(|slot| slot.weight > 0.0)
        {
            let mut prefix = 0.0;
            for slot in &mut slots[..last] {
                slot.weight = slot.weight.min(1.0 - prefix);
                prefix += slot.weight;
            }
            slots[last].weight = 1.0 - prefix;
        }
        for slot in slots.iter_mut().filter(|slot| slot.weight == 0.0) {
            *slot = BoneWeight2D::default();
        }
    }

    /// Resolve a validated vertex UV relative to its reference Sprite slice.
    pub fn local_uv(&self, reference_size_px: [u32; 2]) -> [f32; 2] {
        self.uv_norm.unwrap_or_else(|| [self.pos_px[0] / reference_size_px[0] as f32, self.pos_px[1] / reference_size_px[1] as f32])
    }
}

fn invalid(joint_id: Option<u32>, vertex_index: Option<usize>, reason: impl Into<String>) -> SpriteRigError {
    SpriteRigError::RigInvalid { joint_id, vertex_index, reason: reason.into() }
}

mod influence_slots {
    use super::BoneWeight2D;
    use serde::de::{Error, SeqAccess, Visitor};
    use serde::{Deserializer, Serialize, Serializer};
    use std::fmt;

    pub fn serialize<S: Serializer>(slots: &[BoneWeight2D; 4], serializer: S) -> Result<S::Ok, S::Error> {
        slots.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[BoneWeight2D; 4], D::Error> {
        struct Slots;
        impl<'de> Visitor<'de> for Slots {
            type Value = [BoneWeight2D; 4];

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("exactly four influence slots")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut slots = [BoneWeight2D::default(); 4];
                for (index, slot) in slots.iter_mut().enumerate() {
                    *slot = seq.next_element()?.ok_or_else(|| A::Error::invalid_length(index, &self))?;
                }
                if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(A::Error::invalid_length(5, &self));
                }
                Ok(slots)
            }
        }
        deserializer.deserialize_any(Slots)
    }
}
