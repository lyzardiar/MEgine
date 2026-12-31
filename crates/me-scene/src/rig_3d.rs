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
pub const RIG_CONSTRAINTS_FIELD: &str = "rig_3d.constraints";
pub const RIG_FOOT_IK_FIELD: &str = "rig_3d.foot_ik";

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RigAimConstraint3D {
    pub enabled: bool,
    pub joint: RigJointRef3D,
    pub local_axis: [f32; 3],
    pub target: [f32; 3],
    pub weight: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RigParentConstraint3D {
    pub enabled: bool,
    pub joint: RigJointRef3D,
    pub source_joint: RigJointRef3D,
    pub affect_translation: bool,
    pub affect_rotation: bool,
    pub translation_offset: [f32; 3],
    pub rotation_offset_deg: [f32; 3],
    pub weight: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RigRotationConstraint3D {
    pub enabled: bool,
    pub joint: RigJointRef3D,
    pub source_joint: RigJointRef3D,
    pub offset_deg: [f32; 3],
    pub weight: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RigPositionConstraint3D {
    pub enabled: bool,
    pub joint: RigJointRef3D,
    pub source_joint: RigJointRef3D,
    pub offset: [f32; 3],
    pub weight: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum RigConstraint3D {
    TwoBoneIk(RigTwoBoneIk3D),
    Aim(RigAimConstraint3D),
    Parent(RigParentConstraint3D),
    Rotation(RigRotationConstraint3D),
    Position(RigPositionConstraint3D),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct RigFootChain3D {
    pub name: String,
    pub hip: RigJointRef3D,
    pub knee: RigJointRef3D,
    pub ankle: RigJointRef3D,
    pub toe: Option<RigJointRef3D>,
    pub pole_offset: [f32; 3],
    pub foot_height: f32,
    pub foot_up_axis: [f32; 3],
    pub weight: f32,
}

impl Default for RigFootChain3D {
    fn default() -> Self {
        Self {
            name: String::new(),
            hip: RigJointRef3D::default(),
            knee: RigJointRef3D::default(),
            ankle: RigJointRef3D::default(),
            toe: None,
            pole_offset: [0.0, 0.0, 1.0],
            foot_height: 0.08,
            foot_up_axis: [0.0, 1.0, 0.0],
            weight: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct RigFootGroundingIk3D {
    pub enabled: bool,
    pub pelvis: RigJointRef3D,
    pub ray_origin_offset_y: f32,
    pub ray_distance: f32,
    pub layer_mask: u32,
    pub max_pelvis_drop: f32,
    pub pelvis_smooth_speed: f32,
    pub foot_smooth_speed: f32,
    pub align_foot_rotation: bool,
    pub max_foot_tilt_deg: f32,
    pub weight: f32,
    pub feet: Vec<RigFootChain3D>,
}

impl Default for RigFootGroundingIk3D {
    fn default() -> Self {
        Self {
            enabled: true,
            pelvis: RigJointRef3D::default(),
            ray_origin_offset_y: 0.5,
            ray_distance: 1.2,
            layer_mask: u32::MAX,
            max_pelvis_drop: 0.45,
            pelvis_smooth_speed: 12.0,
            foot_smooth_speed: 16.0,
            align_foot_rotation: true,
            max_foot_tilt_deg: 45.0,
            weight: 1.0,
            feet: Vec::new(),
        }
    }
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<RigConstraint3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foot_ik: Option<RigFootGroundingIk3D>,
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
    let finite_vec3 = |v: [f32; 3]| v.into_iter().all(f32::is_finite);
    let non_zero_axis = |v: [f32; 3]| {
        finite_vec3(v) && v.into_iter().map(|x| f64::from(x).powi(2)).sum::<f64>() >= 1.0e-12
    };
    let valid_chain = |root: &RigJointRef3D, mid: &RigJointRef3D, tip: &RigJointRef3D| {
        joint(root)
            && mid.path.len() == root.path.len() + 1
            && mid.path.starts_with(&root.path)
            && tip.path.len() == mid.path.len() + 1
            && tip.path.starts_with(&mid.path)
    };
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
        if !valid_chain(&ik.root, &ik.mid, &ik.tip) { return Err(InvalidValue("IK joint paths")); }
        if !weight(ik.weight) { return Err(InvalidValue("IK weight")); }
        if !finite_vec3(ik.target) || !finite_vec3(ik.pole) { return Err(InvalidValue("IK target or pole")); }
    }
    if before.is_none_or(|before| before.constraints != next.constraints) {
        for constraint in &next.constraints {
            match constraint {
                RigConstraint3D::TwoBoneIk(ik) => {
                    if !valid_chain(&ik.root, &ik.mid, &ik.tip) { return Err(InvalidValue("constraint IK joint paths")); }
                    if !weight(ik.weight) { return Err(InvalidValue("constraint IK weight")); }
                    if !finite_vec3(ik.target) || !finite_vec3(ik.pole) { return Err(InvalidValue("constraint IK target or pole")); }
                }
                RigConstraint3D::Aim(aim) => {
                    if !joint(&aim.joint) { return Err(InvalidValue("aim constraint joint path")); }
                    if !non_zero_axis(aim.local_axis) { return Err(InvalidValue("aim constraint local axis")); }
                    if !finite_vec3(aim.target) { return Err(InvalidValue("aim constraint target")); }
                    if !weight(aim.weight) { return Err(InvalidValue("aim constraint weight")); }
                }
                RigConstraint3D::Parent(p) => {
                    if !joint(&p.joint) || !joint(&p.source_joint) || p.joint == p.source_joint {
                        return Err(InvalidValue("parent constraint joint paths"));
                    }
                    if !finite_vec3(p.translation_offset) || !finite_vec3(p.rotation_offset_deg) {
                        return Err(InvalidValue("parent constraint offset"));
                    }
                    if !weight(p.weight) { return Err(InvalidValue("parent constraint weight")); }
                }
                RigConstraint3D::Rotation(r) => {
                    if !joint(&r.joint) || !joint(&r.source_joint) || r.joint == r.source_joint {
                        return Err(InvalidValue("rotation constraint joint paths"));
                    }
                    if !finite_vec3(r.offset_deg) { return Err(InvalidValue("rotation constraint offset")); }
                    if !weight(r.weight) { return Err(InvalidValue("rotation constraint weight")); }
                }
                RigConstraint3D::Position(p) => {
                    if !joint(&p.joint) || !joint(&p.source_joint) || p.joint == p.source_joint {
                        return Err(InvalidValue("position constraint joint paths"));
                    }
                    if !finite_vec3(p.offset) { return Err(InvalidValue("position constraint offset")); }
                    if !weight(p.weight) { return Err(InvalidValue("position constraint weight")); }
                }
            }
        }
    }
    if let Some(foot_ik) = next.foot_ik.as_ref().filter(|f| before.and_then(|b| b.foot_ik.as_ref()) != Some(*f)) {
        if !joint(&foot_ik.pelvis) { return Err(InvalidValue("foot IK pelvis path")); }
        if !foot_ik.ray_origin_offset_y.is_finite() { return Err(InvalidValue("foot IK ray origin offset")); }
        if !foot_ik.ray_distance.is_finite() || foot_ik.ray_distance <= 0.0 { return Err(InvalidValue("foot IK ray distance")); }
        if !foot_ik.max_pelvis_drop.is_finite() || foot_ik.max_pelvis_drop < 0.0 { return Err(InvalidValue("foot IK max pelvis drop")); }
        if !foot_ik.pelvis_smooth_speed.is_finite() || foot_ik.pelvis_smooth_speed < 0.0 { return Err(InvalidValue("foot IK pelvis smooth speed")); }
        if !foot_ik.foot_smooth_speed.is_finite() || foot_ik.foot_smooth_speed < 0.0 { return Err(InvalidValue("foot IK foot smooth speed")); }
        if !foot_ik.max_foot_tilt_deg.is_finite() || !(0.0..=89.0).contains(&foot_ik.max_foot_tilt_deg) { return Err(InvalidValue("foot IK max foot tilt")); }
        if !weight(foot_ik.weight) { return Err(InvalidValue("foot IK weight")); }
        for foot in &foot_ik.feet {
            if !valid_chain(&foot.hip, &foot.knee, &foot.ankle) { return Err(InvalidValue("foot IK chain joint paths")); }
            if foot.toe.as_ref().is_some_and(|toe| !joint(toe)) { return Err(InvalidValue("foot IK toe path")); }
            if !finite_vec3(foot.pole_offset) { return Err(InvalidValue("foot IK pole offset")); }
            if !foot.foot_height.is_finite() || foot.foot_height < 0.0 { return Err(InvalidValue("foot IK foot height")); }
            if !non_zero_axis(foot.foot_up_axis) { return Err(InvalidValue("foot IK foot up axis")); }
            if !weight(foot.weight) { return Err(InvalidValue("foot IK foot weight")); }
        }
    }
    Ok(())
}
