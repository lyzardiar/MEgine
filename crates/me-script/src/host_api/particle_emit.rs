use super::{Invocation, StagedOp};
use crate::physics_3d::RaycastScope;
use me_ecs::Entity;
use me_vfx::ParticleScriptEmitResult2D as ResultCode;

pub(super) fn unsigned_integer(number: f64) -> Option<u32> {
    ((0.0..=f64::from(u32::MAX)).contains(&number) && number.fract() == 0.0).then_some(number as u32)
}

pub(super) fn entity_reference(lo: Option<f64>, hi: Option<f64>) -> Option<Entity> {
    let lo = u64::from(unsigned_integer(lo?)?);
    let hi = u64::from(unsigned_integer(hi?)?);
    Entity::try_from_bits(lo | (hi << 32))
}

pub(super) fn read_state(scope: &RaycastScope, entity: Entity) -> Option<me_vfx::ParticleState2D> {
    scope.read(|world, _| me_vfx::get_particle_state_2d(world, entity)).flatten()
}

pub(super) fn playback_command(op: &str) -> Option<me_vfx::ParticlePlayback3D> {
    match op {
        "playParticles3D" => Some(me_vfx::ParticlePlayback3D::Restart),
        "stopParticles3D" => Some(me_vfx::ParticlePlayback3D::Stop),
        _ => None,
    }
}

pub(super) fn stage_playback(scope: &RaycastScope, invocation: Option<&mut Invocation>, entity: Entity, command: me_vfx::ParticlePlayback3D) -> &'static str {
    use me_vfx::ParticlePlaybackResult3D::*;
    let Some(invocation) = invocation else { return "Unavailable"; };
    match scope.read(|world, _| me_vfx::check_particle_playback_3d(world, entity)).unwrap_or(Unavailable) {
        Queued => {
            invocation.ops.push(StagedOp::ParticlePlayback3D(entity, command));
            "Queued"
        }
        Unavailable => "Unavailable",
        TargetMissing => "TargetMissing",
        Inactive => "Inactive",
    }
}

pub(super) fn stage_emit(scope: &RaycastScope, invocation: Option<&mut Invocation>, entity: Entity, count: u32) -> &'static str {
    use ResultCode::*;
    let result = if count == 0 { NoOp } else if let Some(invocation) = invocation {
        #[cfg(not(target_arch = "wasm32"))]
        let reload = invocation.reload.as_ref().and_then(super::reload::ReloadAccess::overlay);
        let staged = invocation.staged_particle_emits;
        #[cfg(not(target_arch = "wasm32"))]
        let staged = reload.map_or(staged, |overlay| overlay.borrow().particle_emits);
        match scope.read(|world, adapter| adapter.check_particle_emit_2d(world, entity, staged)).unwrap_or(Err(Unavailable)) {
            Ok(target) => {
                invocation.ops.push(StagedOp::EmitParticles2D(entity, target, count));
                invocation.staged_particle_emits += 1;
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(overlay) = reload { overlay.borrow_mut().particle_emits += 1; }
                Queued
            }
            Err(result) => result,
        }
    } else { Unavailable };
    match result {
        NoOp => "NoOp",
        Unavailable => "Unavailable",
        TargetMissing => "TargetMissing",
        UnsupportedBackend => "UnsupportedBackend",
        Inactive => "Inactive",
        QueueFull => "QueueFull",
        Queued => "Queued",
    }
}
