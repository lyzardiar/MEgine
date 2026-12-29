//! Authoring data for per-instance 3D skin modifiers.

use bevy_ecs::prelude::*;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[cfg(test)]
#[path = "rig_3d_tests.rs"]
mod tests;

pub const RIG_LAYERS_FIELD: &str = "rig_3d.layers";
pub const RIG_ROOT_MOTION_FIELD: &str = "rig_3d.root_motion";
pub const RIG_TWO_BONE_IK_FIELD: &str = "rig_3d.two_bone_ik";

/// A joint's path in its owning skinned mesh, independent of runtime joint indices.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RigJointRef3D {
    pub path: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct RigAvatarMask3D {
    pub roots: Vec<RigJointRef3D>,
    pub inverted: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct RigLayer3D {
    pub clip_key: String,
    pub mask: RigAvatarMask3D,
    pub weight: f32,
    pub speed: f32,
    pub playing: bool,
    pub looping: Option<bool>,
}

impl Default for RigLayer3D {
    fn default() -> Self { Self { clip_key: String::new(), mask: RigAvatarMask3D::default(), weight: 1.0, speed: 1.0, playing: true, looping: None } }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RigRootMotion3D {
    pub enabled: bool,
    pub joint: RigJointRef3D,
    pub apply_to_transform: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RigTwoBoneIk3D {
    pub enabled: bool,
    pub root: RigJointRef3D,
    pub mid: RigJointRef3D,
    pub tip: RigJointRef3D,
    /// Target and pole are both points in model space.
    pub target: [f32; 3],
    pub pole: [f32; 3],
    pub weight: f32,
}

#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedRig3D {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<RigLayer3D>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_motion: Option<RigRootMotion3D>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub two_bone_ik: Option<RigTwoBoneIk3D>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RigEditError3D {
    #[error("3D rig owner is missing")]
    MissingEntity,
    #[error("3D rig authoring requires a Skinned Mesh 3D")]
    MissingSkinnedMesh,
    #[error("invalid 3D rig {0}")]
    InvalidValue(&'static str),
    #[error("{0}")]
    InvalidBinding(String),
}

/// Check an authoring edit using the available rig. Unloaded bindings stay intact.
pub fn validate_rig_edit_3d(world: &World, entity: Entity, next: Option<&SerializedRig3D>) -> Result<(), RigEditError3D> {
    if world.get_entity(entity).is_err() { return Err(RigEditError3D::MissingEntity); }
    let before = world.get::<SerializedRig3D>(entity);
    validate_rig_changes(world, entity, before, next, world.get::<me_render::SkinnedMesh3D>(entity))
}

pub(crate) fn validate_rig_changes(world: &World, entity: Entity, before: Option<&SerializedRig3D>, next: Option<&SerializedRig3D>, skin: Option<&me_render::SkinnedMesh3D>) -> Result<(), RigEditError3D> {
    validate_rig_value(before, next, skin.is_some())?;
    if let (Some(skin), Some(next)) = (skin, next.filter(|next| Some(*next) != before)) {
        crate::skinning_3d::validate_rig_bindings_for_skin_3d(world, entity, skin, before, next)?;
    }
    Ok(())
}

pub(crate) fn validate_rig_value(before: Option<&SerializedRig3D>, next: Option<&SerializedRig3D>, has_skin: bool) -> Result<(), RigEditError3D> {
    use RigEditError3D::{InvalidValue, MissingSkinnedMesh};
    if next == before { return Ok(()); }
    let Some(next) = next else { return Ok(()); };
    if !has_skin { return Err(MissingSkinnedMesh); }
    let joint = |joint: &RigJointRef3D| !joint.path.is_empty();
    let weight = |weight| (0.0..=1.0).contains(&weight);
    if before.is_none_or(|before| before.layers != next.layers) {
        for layer in &next.layers {
            if layer.clip_key.strip_prefix("animation#").is_none_or(|index| !index.parse::<u64>().is_ok_and(|value| value.to_string() == index)) { return Err(InvalidValue("layer clip key")); }
            if !weight(layer.weight) { return Err(InvalidValue("layer weight")); }
            if !layer.speed.is_finite() { return Err(InvalidValue("layer speed")); }
            if !layer.mask.roots.iter().all(joint) { return Err(InvalidValue("mask root path")); }
        }
    }
    if let Some(root) = next.root_motion.as_ref().filter(|root| before.and_then(|before| before.root_motion.as_ref()) != Some(*root)) {
        if root.joint.path.len() != 1 { return Err(InvalidValue("root motion joint path")); }
    }
    if let Some(ik) = next.two_bone_ik.as_ref().filter(|ik| before.and_then(|before| before.two_bone_ik.as_ref()) != Some(*ik)) {
        if !joint(&ik.root) || ik.mid.path.len() != ik.root.path.len() + 1 || !ik.mid.path.starts_with(&ik.root.path)
            || ik.tip.path.len() != ik.mid.path.len() + 1 || !ik.tip.path.starts_with(&ik.mid.path) { return Err(InvalidValue("IK joint paths")); }
        if !weight(ik.weight) { return Err(InvalidValue("IK weight")); }
        if !ik.target.into_iter().chain(ik.pole).all(f32::is_finite) { return Err(InvalidValue("IK target or pole")); }
    }
    Ok(())
}
