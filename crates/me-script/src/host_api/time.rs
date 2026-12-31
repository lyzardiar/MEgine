use super::{Invocation, StagedOp};
use crate::physics_3d::RaycastScope;
use me_app::Time;

pub(super) fn get_scale(invocation: &Invocation, scope: &RaycastScope) -> f32 {
    invocation.ops.iter().rev().find_map(|op| match op {
        StagedOp::TimeScale(scale) => Some(*scale),
        _ => None,
    }).or_else(|| scope.read(|world, _| world.get_resource::<Time>().map(Time::time_scale)).flatten()).unwrap_or(1.0)
}

pub(super) fn set_scale(invocation: &mut Invocation, value: Option<f64>) -> bool {
    let Some(value) = value.filter(|value| (0.0..=f64::from(f32::MAX)).contains(value)) else { return false; };
    if let Some(StagedOp::TimeScale(scale)) = invocation.ops.iter_mut().find(|op| matches!(op, StagedOp::TimeScale(_))) {
        *scale = value as f32;
    } else {
        invocation.ops.push(StagedOp::TimeScale(value as f32));
    }
    true
}
