//! Deferred ragdoll runtime command dispatch for `SceneScriptHost`.

use crate::{RagdollImpulseTarget, apply_ragdoll_impulse_3d, disable_ragdoll_3d, enable_ragdoll_3d};
use me_base::Vec3;
use me_ecs::{Entity, World};
use me_script::ScriptRagdollBone;

pub(super) fn enable(world: &mut World, entity: Entity) {
    enable_ragdoll_3d(world, entity);
}

pub(super) fn disable(world: &mut World, entity: Entity, blend_duration: Option<f32>) {
    disable_ragdoll_3d(world, entity, blend_duration);
}

pub(super) fn apply_impulse(
    world: &mut World,
    entity: Entity,
    bone: ScriptRagdollBone,
    impulse: [f32; 3],
    world_point: Option<[f32; 3]>,
) {
    let target = match bone {
        ScriptRagdollBone::Index(idx) => RagdollImpulseTarget::BoneIndex(idx),
        ScriptRagdollBone::Name(name) => RagdollImpulseTarget::BoneName(name),
    };
    apply_ragdoll_impulse_3d(
        world,
        entity,
        target,
        Vec3::from_array(impulse),
        world_point.map(Vec3::from_array),
    );
}
