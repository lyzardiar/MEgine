//! Rapier 3D runtime lifecycle and simulation control for ragdoll instances.

use crate::colliders3d::collision_groups;
use crate::ragdoll3d::{
    RagdollBoneDef, RagdollBonePose, RagdollBoneShape, RagdollBoneVelocity, RagdollBuildError,
    RagdollDefinition, RagdollHandle, RagdollJointDef, RagdollJointKind, RagdollLocalPose,
    RagdollMode, blend_local_poses,
};
use crate::spherical_joint3d::{build_spherical_joint_3d, measure_cone_twist_angles_rad_3d};
use crate::world3d::PhysicsWorld3D;
use crate::{compute_hinge_angle_rad_3d};
use me_base::Vec3;
use rapier3d::prelude::*;
use std::collections::BTreeMap;

struct RagdollInstance {
    definition: RagdollDefinition,
    mode: RagdollMode,
    body_handles: Vec<RigidBodyHandle>,
    collider_handles: Vec<ColliderHandle>,
    joint_handles: Vec<ImpulseJointHandle>,
    blend_start_poses: Vec<RagdollLocalPose>,
    blend_elapsed: f32,
    blend_duration: f32,
}

#[derive(Default)]
pub(crate) struct RagdollState3D {
    next_id: u64,
    instances: BTreeMap<RagdollHandle, RagdollInstance>,
}

impl RagdollState3D {
    fn alloc_handle(&mut self) -> RagdollHandle {
        self.next_id += 1;
        RagdollHandle(self.next_id)
    }
}

impl PhysicsWorld3D {
    pub(crate) fn apply_collision_layer_masks(&mut self, layer_masks: [u32; 32]) {
        if self.collision_layer_masks == layer_masks { return; }
        self.collision_layer_masks = layer_masks;
        for instance in self.ragdolls.instances.values() {
            for (bone, &handle) in instance.definition.bones.iter().zip(&instance.collider_handles) {
                let collider = &mut self.collider_set[handle];
                let groups = ragdoll_collision_groups(bone, &layer_masks);
                if collider.collision_groups() == groups { continue; }
                collider.set_collision_groups(groups);
                if let Some(body) = collider.parent() { self.island_manager.wake_up(&mut self.rigid_body_set, body, true); }
            }
        }
    }

    /// Register a validated ragdoll definition in `Animated` mode (no physics bodies spawned yet).
    pub fn create_ragdoll(
        &mut self,
        definition: RagdollDefinition,
    ) -> Result<RagdollHandle, RagdollBuildError> {
        definition.validate()?;
        let handle = self.ragdolls.alloc_handle();
        self.ragdolls.instances.insert(
            handle,
            RagdollInstance {
                definition,
                mode: RagdollMode::Animated,
                body_handles: Vec::new(),
                collider_handles: Vec::new(),
                joint_handles: Vec::new(),
                blend_start_poses: Vec::new(),
                blend_elapsed: 0.0,
                blend_duration: 0.0,
            },
        );
        Ok(handle)
    }

    pub fn remove_ragdoll(&mut self, handle: RagdollHandle) -> bool {
        let Some(instance) = self.ragdolls.instances.remove(&handle) else {
            return false;
        };
        self.despawn_ragdoll_physics(
            instance.joint_handles,
            instance.collider_handles,
            instance.body_handles,
        );
        true
    }

    pub fn ragdoll_mode(&self, handle: RagdollHandle) -> Option<RagdollMode> {
        self.ragdolls.instances.get(&handle).map(|inst| inst.mode)
    }

    pub fn ragdoll_definition(&self, handle: RagdollHandle) -> Option<&RagdollDefinition> {
        self.ragdolls.instances.get(&handle).map(|inst| &inst.definition)
    }

    pub fn ragdoll_body_count(&self, handle: RagdollHandle) -> usize {
        self.ragdolls.instances.get(&handle).map_or(0, |inst| inst.body_handles.len())
    }

    pub fn ragdoll_joint_count(&self, handle: RagdollHandle) -> usize {
        self.ragdolls.instances.get(&handle).map_or(0, |inst| inst.joint_handles.len())
    }

    pub fn ragdoll_body_handle(
        &self,
        handle: RagdollHandle,
        bone_index: usize,
    ) -> Option<RigidBodyHandle> {
        let inst = self.ragdolls.instances.get(&handle)?;
        let body_idx = inst.definition.body_index_for_bone(bone_index)?;
        inst.body_handles.get(body_idx).copied()
    }

    /// Switch `Animated` (or `BlendingToAnimated`) -> `Ragdoll`.
    ///
    /// Bodies are spawned in deterministic definition order at `bone_world_poses`,
    /// inheriting pivot velocity converted to center-of-mass velocity (`v + omega × r`).
    pub fn enable_ragdoll(
        &mut self,
        handle: RagdollHandle,
        bone_world_poses: &[RagdollBonePose],
        bone_velocities: &[RagdollBoneVelocity],
    ) -> Result<(), RagdollBuildError> {
        let Some(inst) = self.ragdolls.instances.get(&handle) else {
            return Err(RagdollBuildError::UnknownRagdoll);
        };
        let expected = inst.definition.bones.len();
        if bone_world_poses.len() != expected {
            return Err(RagdollBuildError::PoseCountMismatch {
                expected,
                actual: bone_world_poses.len(),
            });
        }
        if !bone_velocities.is_empty() && bone_velocities.len() != expected {
            return Err(RagdollBuildError::VelocityCountMismatch {
                expected,
                actual: bone_velocities.len(),
            });
        }
        for (idx, pose) in bone_world_poses.iter().enumerate() {
            if !pose.is_valid() {
                return Err(RagdollBuildError::InvalidPose {
                    bone_index: inst.definition.bones[idx].bone_index,
                });
            }
        }

        // Clear any previous simulation handles before re-spawning deterministically.
        let (old_joints, old_colliders, old_bodies) = {
            let inst = self.ragdolls.instances.get_mut(&handle).unwrap();
            (
                std::mem::take(&mut inst.joint_handles),
                std::mem::take(&mut inst.collider_handles),
                std::mem::take(&mut inst.body_handles),
            )
        };
        self.despawn_ragdoll_physics(old_joints, old_colliders, old_bodies);

        let definition = self.ragdolls.instances[&handle].definition.clone();
        let mut body_handles = Vec::with_capacity(expected);
        let mut collider_handles = Vec::with_capacity(expected);
        let mut joint_handles = Vec::with_capacity(definition.joints.len());

        for (idx, bone) in definition.bones.iter().enumerate() {
            let pose = bone_world_poses[idx];
            let vel = bone_velocities.get(idx).copied().unwrap_or_default();
            let (rb_handle, col_handle) = self.spawn_ragdoll_bone(bone, pose, vel);
            body_handles.push(rb_handle);
            collider_handles.push(col_handle);
        }

        for joint in &definition.joints {
            let b1 = body_handles[joint.parent_body_index];
            let b2 = body_handles[joint.child_body_index];
            let data = build_ragdoll_joint(joint);
            let jh = self.impulse_joint_set.insert(b1, b2, data, true);
            joint_handles.push(jh);
        }

        let inst = self.ragdolls.instances.get_mut(&handle).unwrap();
        inst.body_handles = body_handles;
        inst.collider_handles = collider_handles;
        inst.joint_handles = joint_handles;
        inst.blend_start_poses.clear();
        inst.blend_elapsed = 0.0;
        inst.blend_duration = 0.0;
        inst.mode = RagdollMode::Ragdoll;
        Ok(())
    }

    /// Switch `Ragdoll` -> `Animated` (or `BlendingToAnimated` when `blend_duration > 0`
    /// and `captured_local_poses` is provided). Removes all Rapier bodies, colliders, and joints.
    pub fn disable_ragdoll(
        &mut self,
        handle: RagdollHandle,
        blend_duration: f32,
        captured_local_poses: Option<Vec<RagdollLocalPose>>,
    ) -> bool {
        let Some(inst) = self.ragdolls.instances.get_mut(&handle) else {
            return false;
        };
        let old_joints = std::mem::take(&mut inst.joint_handles);
        let old_colliders = std::mem::take(&mut inst.collider_handles);
        let old_bodies = std::mem::take(&mut inst.body_handles);
        let duration = if blend_duration.is_finite() { blend_duration.max(0.0) } else { 0.0 };
        if duration > 0.0
            && let Some(poses) = captured_local_poses
        {
            inst.blend_start_poses = poses;
            inst.blend_elapsed = 0.0;
            inst.blend_duration = duration;
            inst.mode = RagdollMode::BlendingToAnimated;
        } else {
            inst.blend_start_poses.clear();
            inst.blend_elapsed = 0.0;
            inst.blend_duration = 0.0;
            inst.mode = RagdollMode::Animated;
        }
        self.despawn_ragdoll_physics(old_joints, old_colliders, old_bodies);
        true
    }

    /// Advance Ragdoll -> Animated blend-back and write blended poses to `out_local_poses`.
    /// Returns the normalized blend weight in `[0, 1]` while blending, or `None` otherwise.
    pub fn advance_ragdoll_blend(
        &mut self,
        handle: RagdollHandle,
        dt: f32,
        animated_local_poses: &[RagdollLocalPose],
        out_local_poses: &mut [RagdollLocalPose],
    ) -> Option<f32> {
        let inst = self.ragdolls.instances.get_mut(&handle)?;
        if inst.mode != RagdollMode::BlendingToAnimated {
            return None;
        }
        let step = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        inst.blend_elapsed += step;
        let weight = if inst.blend_duration > 1e-6 {
            (inst.blend_elapsed / inst.blend_duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        blend_local_poses(&inst.blend_start_poses, animated_local_poses, weight, out_local_poses);
        if weight >= 1.0 {
            inst.blend_start_poses.clear();
            inst.blend_elapsed = 0.0;
            inst.blend_duration = 0.0;
            inst.mode = RagdollMode::Animated;
        }
        Some(weight)
    }

    /// Read current world poses for each ragdoll body in definition order.
    pub fn sample_ragdoll_poses(&self, handle: RagdollHandle) -> Option<Vec<RagdollBonePose>> {
        let inst = self.ragdolls.instances.get(&handle)?;
        if inst.body_handles.is_empty() {
            return None;
        }
        let mut poses = Vec::with_capacity(inst.body_handles.len());
        for &rb_handle in &inst.body_handles {
            let body = self.rigid_body_set.get(rb_handle)?;
            poses.push(RagdollBonePose {
                translation: body.translation(),
                rotation: *body.rotation(),
            });
        }
        Some(poses)
    }

    /// Read current world pivot linear and angular velocities for each ragdoll body.
    pub fn sample_ragdoll_velocities(
        &self,
        handle: RagdollHandle,
    ) -> Option<Vec<RagdollBoneVelocity>> {
        let inst = self.ragdolls.instances.get(&handle)?;
        if inst.body_handles.is_empty() {
            return None;
        }
        let mut out = Vec::with_capacity(inst.body_handles.len());
        for &rb_handle in &inst.body_handles {
            let body = self.rigid_body_set.get(rb_handle)?;
            let r = *body.rotation() * body.mass_properties().local_mprops.local_com;
            let ang = body.angvel();
            let lin = body.linvel() - ang.cross(r);
            out.push(RagdollBoneVelocity { linear: lin, angular: ang });
        }
        Some(out)
    }

    /// Apply a linear impulse (or impulse at `world_point`) to the simulated bone matching `bone_index`.
    pub fn apply_ragdoll_impulse(
        &mut self,
        handle: RagdollHandle,
        bone_index: usize,
        impulse: Vec3,
        world_point: Option<Vec3>,
    ) -> bool {
        if !impulse.is_finite() {
            return false;
        }
        let Some(rb_handle) = self.ragdoll_body_handle(handle, bone_index) else {
            return false;
        };
        let Some(body) = self.rigid_body_set.get_mut(rb_handle) else {
            return false;
        };
        match world_point {
            Some(point) if point.is_finite() => body.apply_impulse_at_point(impulse, point, true),
            Some(_) => return false,
            None => body.apply_impulse(impulse, true),
        }
        true
    }

    /// Return `(cone_deg, twist_deg)` for a cone-twist joint or `(0.0, hinge_deg)` for a hinge joint.
    pub fn ragdoll_joint_angles_deg(
        &self,
        handle: RagdollHandle,
        joint_index: usize,
    ) -> Option<(f32, f32)> {
        let inst = self.ragdolls.instances.get(&handle)?;
        let jh = *inst.joint_handles.get(joint_index)?;
        let def = inst.definition.joints.get(joint_index)?;
        let joint = self.impulse_joint_set.get(jh)?;
        let f1 = *self.rigid_body_set.get(joint.body1())?.position() * joint.data.local_frame1;
        let f2 = *self.rigid_body_set.get(joint.body2())?.position() * joint.data.local_frame2;
        Some(match def.kind {
            RagdollJointKind::ConeTwist => {
                let (cone, twist) = measure_cone_twist_angles_rad_3d(f1.rotation, f2.rotation);
                (cone.to_degrees(), twist.to_degrees())
            }
            RagdollJointKind::Hinge { .. } => {
                (0.0, compute_hinge_angle_rad_3d(f1.rotation, f2.rotation).to_degrees())
            }
        })
    }

    fn spawn_ragdoll_bone(
        &mut self,
        bone: &RagdollBoneDef,
        pose: RagdollBonePose,
        velocity: RagdollBoneVelocity,
    ) -> (RigidBodyHandle, ColliderHandle) {
        let mut body = RigidBodyBuilder::dynamic()
            .pose(Pose::from_parts(pose.translation, pose.rotation.normalize()))
            .linear_damping(bone.linear_damping)
            .angular_damping(bone.angular_damping)
            .can_sleep(bone.can_sleep)
            .build();
        if !bone.can_sleep {
            *body.activation_mut() = RigidBodyActivation::cannot_sleep();
        }
        let rb_handle = self.rigid_body_set.insert(body);

        let shape = match bone.shape {
            RagdollBoneShape::Capsule { half_height, radius } => {
                ColliderBuilder::capsule_y(half_height, radius)
            }
            RagdollBoneShape::Box { half_extents: h } => ColliderBuilder::cuboid(h.x, h.y, h.z),
        };
        let collider = shape
            .position(Pose::from_parts(bone.collider_offset, bone.collider_rotation.normalize()))
            .mass(bone.mass)
            .friction(bone.friction)
            .restitution(bone.restitution)
            .collision_groups(ragdoll_collision_groups(bone, &self.collision_layer_masks))
            .build();
        let col_handle =
            self.collider_set.insert_with_parent(collider, rb_handle, &mut self.rigid_body_set);

        let body = &mut self.rigid_body_set[rb_handle];
        let local_com = body.mass_properties().local_mprops.local_com;
        let world_com_offset = *body.rotation() * local_com;
        let ang = if velocity.angular.is_finite() { velocity.angular } else { Vec3::ZERO };
        let lin_pivot = if velocity.linear.is_finite() { velocity.linear } else { Vec3::ZERO };
        body.set_angvel(ang, true);
        body.set_linvel(lin_pivot + ang.cross(world_com_offset), true);
        body.wake_up(true);
        (rb_handle, col_handle)
    }

    fn despawn_ragdoll_physics(
        &mut self,
        joints: Vec<ImpulseJointHandle>,
        colliders: Vec<ColliderHandle>,
        bodies: Vec<RigidBodyHandle>,
    ) {
        for jh in joints {
            self.impulse_joint_set.remove(jh, true);
        }
        for ch in colliders {
            self.collider_set.remove(
                ch,
                &mut self.island_manager,
                &mut self.rigid_body_set,
                &mut self.soft_body_set,
                true,
            );
            self.removed_colliders = true;
        }
        for bh in bodies {
            self.rigid_body_set.remove(
                bh,
                &mut self.island_manager,
                &mut self.collider_set,
                &mut self.impulse_joint_set,
                &mut self.multibody_joint_set,
                &mut self.soft_body_set,
                true,
            );
        }
    }
}

fn ragdoll_collision_groups(bone: &RagdollBoneDef, layer_masks: &[u32; 32]) -> InteractionGroups {
    let mask = bone.collision_mask & layer_masks[usize::from(bone.collision_layer.min(31))];
    collision_groups(bone.collision_layer, mask)
}

fn build_ragdoll_joint(joint: &RagdollJointDef) -> GenericJoint {
    let f1 = Pose::from_parts(joint.local_anchor_parent, joint.local_frame_parent.normalize());
    let f2 = Pose::from_parts(joint.local_anchor_child, joint.local_frame_child.normalize());
    match joint.kind {
        RagdollJointKind::ConeTwist => {
            build_spherical_joint_3d(f1, f2, joint.collide_connected, joint.cone_twist_limits)
        }
        RagdollJointKind::Hinge { limits, .. } => {
            let min = limits.min_angle_deg.clamp(-180.0, 180.0).to_radians();
            let max = limits.max_angle_deg.clamp(-180.0, 180.0).max(limits.min_angle_deg.clamp(-180.0, 180.0)).to_radians();
            GenericJointBuilder::new(JointAxesMask::LOCKED_REVOLUTE_AXES)
                .local_frame1(f1)
                .local_frame2(f2)
                .contacts_enabled(joint.collide_connected)
                .limits(JointAxis::AngX, [min, max])
                .build()
        }
    }
}
