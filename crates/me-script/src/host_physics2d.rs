use super::{Invocation, StagedOp};
use crate::ScriptRuntimeCommand::{AllowOneWayPassThrough2D, ClearOneWayPassThrough2D};
use me_ecs::Entity;

/// Read-only eligibility captured from the host at the callback boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptOneWaySupport2D {
    Unsupported,
    Actor,
    /// Can be used as either the actor or the specific platform.
    Platform,
}

pub(super) fn stage(invocation: &mut Invocation, allow: bool, actor: Option<Entity>, platform: Option<Option<Entity>>, duration: Option<f64>) -> bool {
    let Some(actor) = actor else { return false; };
    let snapshot = &invocation.snapshot;
    let support = |entity| snapshot.entities.get(&entity).filter(|_| snapshot.is_active(entity)).map(|state| state.one_way_support);
    if !matches!(support(actor), Some(ScriptOneWaySupport2D::Actor | ScriptOneWaySupport2D::Platform)) { return false; }
    let command = if allow {
        let Some(duration) = duration.filter(|seconds| seconds.is_finite() && *seconds >= 0.0) else { return false; };
        let Some(platform) = platform else { return false; };
        if let Some(entity) = platform && (entity == actor || support(entity) != Some(ScriptOneWaySupport2D::Platform)) { return false; }
        AllowOneWayPassThrough2D { platform, duration_sec: duration.min(f64::from(f32::MAX)) as f32 }
    } else {
        ClearOneWayPassThrough2D
    };
    invocation.ops.push(StagedOp::Runtime(actor, command));
    true
}
