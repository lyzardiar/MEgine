//! Shared post-animation IK for regular SpriteSkin2D hosts.
use crate::{SpriteRenderer, sprite_skin::{ResolvedSpriteRig2D, SpriteRigAssets2D, SpriteSkin2D, SpriteSkinPose2D}};
use me_anim::ik2d::{Plane2D, SolveError, blend_angle, solve_two_bone, wrap_180};
use me_base::{AssetGuid, JointPose2D, Mat4, SpriteDrawMode, Vec3};
use me_ecs::{Component, Entity, LocalTransform, SceneHierarchy, SceneRecordId, WorldTransform};
use bevy_ecs::prelude::*;
use std::collections::BTreeSet;

#[path = "sprite_ik_evidence.rs"]
mod evidence;
pub use evidence::SpriteIkGeometry2D;
#[cfg(test)]
#[path = "sprite_ik_tests.rs"]
mod tests;

pub const MAX_IK_SOLVERS_PER_SKIN: usize = 16;
const MAX_JOINTS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum IkEffector2D { Joint { tip_joint_id: u32 }, LocalOffset { offset: [f32; 2] } }

impl Default for IkEffector2D {
    fn default() -> Self { Self::LocalOffset { offset: [1.0, 0.0] } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum BendDirection2D { #[default] CounterClockwise, Clockwise }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum IkMirrorMode { #[default] PreserveAnatomy, WorldChirality }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SerializedIkTargetBinding { #[default] Unassigned, Entity(u64), Missing(u64) }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RuntimeIkTargetBinding { #[default] Unassigned, Entity { entity: Entity, stable_id: u64 }, Missing(u64) }

impl RuntimeIkTargetBinding {
    pub fn resolve_target(self, world: &World) -> Option<Entity> {
        let Self::Entity { entity, .. } = self else { return None; };
        world.get::<WorldTransform>(entity)?;
        // Same active ancestry rules as SceneHierarchy, usable with an immutable authoring World.
        let mut current = entity;
        for _ in 0..world.entities().len() {
            if world.get::<me_ecs::SceneActive>(current).is_some_and(|flag| !flag.0) { return None; }
            let Some(parent) = world.get::<me_ecs::ParentEntity>(current) else { return Some(entity); };
            if world.get_entity(parent.0).is_err() { return Some(entity); }
            current = parent.0;
        }
        None
    }

    pub fn mark_removed(&mut self, removed: Entity) {
        if let Self::Entity { entity, stable_id } = *self && entity == removed { *self = Self::Missing(stable_id); }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TwoBoneIkChain2D {
    pub id: u32,
    pub name: String,
    pub enabled: bool,
    pub root_joint_id: u32,
    pub mid_joint_id: u32,
    pub effector: IkEffector2D,
    pub target: RuntimeIkTargetBinding,
    pub bend_direction: BendDirection2D,
    pub mirror_mode: IkMirrorMode,
    pub constrain_effector_rotation: bool,
    pub weight: f32,
}

impl Default for TwoBoneIkChain2D {
    fn default() -> Self {
        Self { id: 0, name: String::new(), enabled: true, root_joint_id: 0, mid_joint_id: 0, effector: IkEffector2D::default(), target: RuntimeIkTargetBinding::Unassigned,
            bend_direction: BendDirection2D::default(), mirror_mode: IkMirrorMode::default(), constrain_effector_rotation: false, weight: 1.0 }
    }
}

#[derive(Component, Clone, Debug, PartialEq)]
#[require(LocalTransform, WorldTransform)]
pub struct SpriteIk2D {
    pub enabled: bool,
    pub weight: f32,
    pub next_solver_id: u32,
    pub solvers: Vec<TwoBoneIkChain2D>,
}

impl Default for SpriteIk2D {
    fn default() -> Self { Self { enabled: true, weight: 1.0, next_solver_id: 1, solvers: Vec::new() } }
}

impl SpriteIk2D {
    pub fn normalize_next_solver_id(&mut self) {
        let max = self.solvers.iter().map(|chain| chain.id).max().unwrap_or(0);
        self.next_solver_id = self.next_solver_id.max(max.saturating_add(1));
    }

    pub fn add_chain(&mut self) -> Option<u32> {
        if self.solvers.len() >= MAX_IK_SOLVERS_PER_SKIN { return None; }
        self.normalize_next_solver_id();
        let id = self.next_solver_id;
        self.next_solver_id = id.checked_add(1)?;
        self.solvers.push(TwoBoneIkChain2D { id, name: format!("IK Chain {id}"), ..Default::default() });
        Some(id)
    }

    pub fn chain_mut(&mut self, id: u32) -> Option<&mut TwoBoneIkChain2D> { self.solvers.iter_mut().find(|chain| chain.id == id) }

    pub fn remove_chain(&mut self, id: u32) -> Option<TwoBoneIkChain2D> {
        let index = self.solvers.iter().position(|chain| chain.id == id)?;
        Some(self.solvers.remove(index))
    }

    pub fn move_chain(&mut self, id: u32, destination: usize) -> bool {
        if destination >= self.solvers.len() { return false; }
        let Some(chain) = self.remove_chain(id) else { return false; };
        self.solvers.insert(destination, chain);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IkFault2D {
    TargetMissing, InvalidJointId, BrokenBoneChain, ZeroLengthBone, DegenerateTransform, OverlappingJointChain,
    EffectorRotationIgnoredForLocalOffset, NonFiniteWeight, TooManySolvers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct IkDiagnostic2D {
    pub fault: IkFault2D,
    pub chain_id: Option<u32>,
    pub joint_id: Option<u32>,
}

#[derive(Component, Default)]
pub struct SpriteIkReadout2D {
    pub rig_guid: Option<AssetGuid>,
    pub diagnostics: BTreeSet<IkDiagnostic2D>,
    pub final_pose: Option<FinalPose2D>,
}

/// Transient post-animation overrides. An absent result uses the original animation pose.
#[derive(Clone)]
pub struct FinalPose2D(pub SpriteSkinPose2D);

impl SpriteIkReadout2D {
    pub fn pose(&self) -> Option<&SpriteSkinPose2D> { self.final_pose.as_ref().map(|final_pose| &final_pose.0) }
}

#[derive(Clone, Copy)]
struct ChainIndices { root: usize, mid: usize, tip: Option<usize> }

impl ChainIndices {
    fn resolve(rig: &ResolvedSpriteRig2D, chain: &TwoBoneIkChain2D) -> Result<Self, IkFault2D> {
        let index = |id| rig.joint_index(id).filter(|_| id != 0).ok_or(IkFault2D::InvalidJointId);
        let root = index(chain.root_joint_id)?;
        let mid = index(chain.mid_joint_id)?;
        let tip = match chain.effector {
            IkEffector2D::Joint { tip_joint_id } => Some(index(tip_joint_id)?),
            IkEffector2D::LocalOffset { .. } => None,
        };
        let joints = &rig.asset().skeleton.joints;
        if joints[mid].parent_id != Some(chain.root_joint_id) || tip.is_some_and(|tip| joints[tip].parent_id != Some(chain.mid_joint_id)) {
            return Err(IkFault2D::BrokenBoneChain);
        }
        Ok(Self { root, mid, tip })
    }
}

pub fn validate_ik_chain(rig: &ResolvedSpriteRig2D, chain: &TwoBoneIkChain2D) -> Result<(), IkFault2D> {
    ChainIndices::resolve(rig, chain).map(|_| ())
}

struct WorkingPose {
    count: usize,
    local: [JointPose2D; MAX_JOINTS],
    model: [Mat4; MAX_JOINTS],
    parents: [Option<usize>; MAX_JOINTS],
    modified: u64,
}

impl WorkingPose {
    fn new(rig: &ResolvedSpriteRig2D, animated: Option<&SpriteSkinPose2D>) -> Self {
        let joints = &rig.asset().skeleton.joints;
        let mut pose = Self { count: joints.len(), local: [JointPose2D::default(); MAX_JOINTS], model: [Mat4::IDENTITY; MAX_JOINTS], parents: [None; MAX_JOINTS], modified: 0 };
        for (index, joint) in joints.iter().enumerate() {
            pose.local[index] = animated.and_then(|pose| pose.overrides.get(&joint.id)).copied().filter(|pose| pose.is_finite()).unwrap_or(joint.bind_pose);
            pose.parents[index] = joint.parent_id.and_then(|id| rig.joint_index(id));
        }
        pose.refresh(u64::MAX);
        pose
    }

    fn parent_model(&self, index: usize) -> Mat4 { self.parents[index].map_or(Mat4::IDENTITY, |parent| self.model[parent]) }

    fn refresh(&mut self, mut dirty: u64) {
        for index in dirty.trailing_zeros() as usize..self.count {
            let bit = 1u64 << index;
            if dirty & bit != 0 || self.parents[index].is_some_and(|parent| dirty & (1u64 << parent) != 0) {
                self.model[index] = self.parent_model(index) * self.local[index].to_mat4();
                dirty |= bit;
            }
        }
    }

    fn solve(&mut self, indices: ChainIndices, chain: &TwoBoneIkChain2D, host: Mat4, target: Mat4, weight: f32) -> Result<(), IkFault2D> {
        let host_plane = Plane2D::from(host);
        let target_position = host_plane.inverse_point(Plane2D::from(target).origin).ok_or(IkFault2D::DegenerateTransform)?;
        let ChainIndices { root, mid, tip } = indices;
        let position = |index: usize| Plane2D::from(self.model[index]).origin;
        let bend = if chain.bend_direction == BendDirection2D::CounterClockwise { 1.0 } else { -1.0 };
        let bend = if chain.mirror_mode == IkMirrorMode::WorldChirality { bend * host_plane.determinant().signum() } else { bend };
        let tip_position = match chain.effector {
            IkEffector2D::Joint { .. } => position(tip.expect("validated effector joint")),
            IkEffector2D::LocalOffset { offset: [x, y] } => self.model[mid].transform_point3(Vec3::new(x, y, 0.0)).truncate(),
        };
        let [root_delta, mid_delta] = solve_two_bone(position(root), position(mid), tip_position, target_position, bend)
            .map_err(|error| match error { SolveError::ZeroLengthBone => IkFault2D::ZeroLengthBone, SolveError::NonFinite => IkFault2D::DegenerateTransform })?;
        for (index, delta) in [(root, root_delta), (mid, mid_delta)] {
            let handedness = Plane2D::from(self.parent_model(index)).determinant().signum();
            self.local[index].rotation_deg = blend_angle(self.local[index].rotation_deg, handedness * delta, weight);
        }
        let dirty = (1 << root) | (1 << mid);
        self.modified |= dirty;
        self.refresh(dirty);
        if let Some(tip) = tip.filter(|_| chain.constrain_effector_rotation) {
            let parent = Plane2D::from(host * self.parent_model(tip));
            let target_x = Plane2D::from(target).x;
            let scale = self.local[tip].scale[0];
            if target_x.length_squared() >= 1e-12 && scale.abs() >= 1e-6
                && let Some(axis) = parent.inverse_vector(target_x)
            {
                let axis = axis * scale.signum();
                let desired = axis.y.atan2(axis.x).to_degrees();
                let angle = self.local[tip].rotation_deg;
                self.local[tip].rotation_deg = blend_angle(angle, desired - wrap_180(angle), weight);
                self.modified |= 1 << tip;
                self.refresh(1 << tip);
            }
        }
        Ok(())
    }
}

fn weight(value: f32, warn: &mut impl FnMut(IkFault2D)) -> f32 {
    if value.is_finite() { return value.clamp(0.0, 1.0); }
    warn(IkFault2D::NonFiniteWeight);
    1.0
}

/// The same evaluator is available for Scene previews with a separately sampled animated pose.
pub fn evaluate_sprite_ik_2d(rig: &ResolvedSpriteRig2D, ik: &SpriteIk2D, sprite: &SpriteRenderer, host: Mat4, animated: Option<&SpriteSkinPose2D>,
    mut resolve: impl FnMut(RuntimeIkTargetBinding) -> Result<Option<Mat4>, IkFault2D>,
) -> SpriteIkReadout2D {
    let mut result = SpriteIkReadout2D::default();
    if !ik.enabled { return result; }
    let mut warn = |fault| { result.diagnostics.insert(IkDiagnostic2D { fault, chain_id: None, joint_id: None }); };
    let global = weight(ik.weight, &mut warn);
    if ik.solvers.len() > MAX_IK_SOLVERS_PER_SKIN { warn(IkFault2D::TooManySolvers); }
    let host = host * Mat4::from_scale(Vec3::new(if sprite.flip_x { -1.0 } else { 1.0 }, if sprite.flip_y { -1.0 } else { 1.0 }, 1.0));
    let joints = &rig.asset().skeleton.joints;
    let mut working = None;
    let mut owners = [None; MAX_JOINTS];
    for (slot, chain) in ik.solvers.iter().take(MAX_IK_SOLVERS_PER_SKIN).enumerate().filter(|(_, chain)| chain.enabled) {
        let mut warn = |fault| { result.diagnostics.insert(IkDiagnostic2D { fault, chain_id: Some(chain.id), joint_id: None }); };
        let amount = global * weight(chain.weight, &mut warn);
        if chain.constrain_effector_rotation && matches!(chain.effector, IkEffector2D::LocalOffset { .. }) {
            warn(IkFault2D::EffectorRotationIgnoredForLocalOffset);
        }
        let target = match resolve(chain.target) {
            Ok(Some(target)) if amount > 0.0 => target,
            Ok(_) => continue,
            Err(fault) => { warn(fault); continue; }
        };
        let indices = match ChainIndices::resolve(rig, chain) {
            Ok(indices) => indices,
            Err(fault) => { warn(fault); continue; }
        };
        let pose = working.get_or_insert_with(|| WorkingPose::new(rig, animated));
        if let Err(fault) = pose.solve(indices, chain, host, target, amount) { warn(fault); continue; }
        for index in [Some(indices.root), Some(indices.mid), indices.tip.filter(|_| chain.constrain_effector_rotation)].into_iter().flatten() {
            if owners[index].replace(slot).is_some() {
                result.diagnostics.insert(IkDiagnostic2D { fault: IkFault2D::OverlappingJointChain, chain_id: None, joint_id: Some(joints[index].id) });
            }
        }
    }
    if let Some(pose) = working.filter(|pose| pose.modified != 0) {
        let mut output = animated.cloned().unwrap_or_default();
        for (index, joint) in joints.iter().enumerate().filter(|(index, _)| pose.modified & (1 << index) != 0) {
            output.overrides.insert(joint.id, pose.local[index]);
        }
        result.final_pose = Some(FinalPose2D(output));
    }
    result
}

/// Register on PostUpdate after the core transform propagation system.
type IkHosts<'w, 's> = Query<'w, 's, (Entity, &'static SpriteIk2D, Option<&'static SpriteSkin2D>, Option<&'static SpriteRenderer>, &'static WorldTransform,
    Option<&'static SpriteSkinPose2D>, Option<&'static SceneRecordId>, Option<&'static SpriteIkReadout2D>)>;

pub fn solve_sprite_ik_2d_system(mut commands: Commands, hierarchy: SceneHierarchy, hosts: IkHosts, targets: Query<&WorldTransform>,
    stale: Query<Entity, (With<SpriteIkReadout2D>, Without<SpriteIk2D>)>, rigs: Option<Res<SpriteRigAssets2D>>,
) {
    for entity in &stale { commands.entity(entity).remove::<SpriteIkReadout2D>(); }
    for (entity, ik, skin, sprite, host, animated, stable_id, previous) in &hosts {
        let binding = skin.filter(|skin| skin.enabled && skin.shared_member.is_none());
        let Some((skin, sprite, rig)) = binding.and_then(|skin| Some((skin, sprite.filter(|sprite| sprite.enabled && sprite.draw_mode == SpriteDrawMode::Simple)?, rigs.as_ref()?.resolve(skin).ok()?)))
            .filter(|_| hierarchy.is_active(entity)) else {
            if previous.is_some() { commands.entity(entity).remove::<SpriteIkReadout2D>(); }
            continue;
        };
        let mut readout = evaluate_sprite_ik_2d(rig, ik, sprite, host.to_mat4(), animated, |target| match target {
            RuntimeIkTargetBinding::Unassigned => Ok(None),
            RuntimeIkTargetBinding::Missing(_) => Err(IkFault2D::TargetMissing),
            RuntimeIkTargetBinding::Entity { entity, .. } => {
                let transform = targets.get(entity).map_err(|_| IkFault2D::TargetMissing)?;
                Ok(hierarchy.is_active(entity).then(|| transform.to_mat4()))
            }
        });
        readout.rig_guid = skin.rig_guid;
        for diagnostic in &readout.diagnostics {
            if previous.is_none_or(|old| old.rig_guid != readout.rig_guid || !old.diagnostics.contains(diagnostic)) {
                tracing::warn!(entity_stable_id = stable_id.map_or(entity.to_bits(), |id| id.0), rig_guid = ?readout.rig_guid.or(skin.rig_guid), ?diagnostic, "Sprite IK 2D");
            }
        }
        commands.entity(entity).insert(readout);
    }
}
