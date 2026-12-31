use crate::{ScriptAudioCommand, ScriptAudioCurve, physics_3d::RaycastScope};
use me_ecs::Entity;

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use native::dispatch;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub(super) use web::dispatch as dispatch_web;

trait MixerValue {
    type Error;
    fn is_undefined(&self) -> bool;
    fn is_null(&self) -> bool;
    fn as_number(&self) -> Option<f64>;
    fn as_bool(&self) -> Option<bool>;
    fn string(&self) -> Result<Option<String>, Self::Error>;
}

enum MixerOutcome {
    Null,
    Number(f32),
    Boolean(bool),
    Text(String),
    Command(ScriptAudioCommand),
}

fn resolve_group<V: MixerValue>(scope: &RaycastScope, value: &V) -> Result<Option<crate::ScriptAudioGroup>, V::Error> {
    Ok(value.string()?.and_then(|key| scope.read(|world, adapter| adapter.resolve_audio_group(world, &key)).flatten()))
}

fn dispatch_mixer<V: MixerValue>(scope: &RaycastScope, op: &str, [a, b, c]: [&V; 3], target: impl Fn(&V) -> Result<Option<Entity>, V::Error>) -> Result<Option<MixerOutcome>, V::Error> {
    use MixerOutcome::*;
    let source_group = |entity| scope.read(|world, adapter| adapter.audio_source_group(world, entity)).flatten();
    let rejected = Ok(Some(Boolean(false)));

    let command = match op {
        "getGroupVolume" | "isGroupMuted" => {
            let state = resolve_group(scope, a)?.and_then(|group| scope.read(|world, adapter| adapter.audio_group_state(world, group.id)).flatten());
            let Some((volume, muted)) = state else { return Ok(Some(Null)); };
            return Ok(Some(if op == "getGroupVolume" { Number(volume) } else { Boolean(muted) }));
        }
        "getActiveSnapshot" | "getActiveSnapshotId" | "isSnapshotTransitioning" => {
            let state = scope.read(|world, adapter| adapter.active_audio_snapshot(world)).flatten();
            return Ok(Some(match op {
                "getActiveSnapshot" => Text(state.map(|(name, _, _)| name).unwrap_or_default()),
                "getActiveSnapshotId" => Text(state.map(|(_, id, _)| id.to_string()).unwrap_or_default()),
                _ => Boolean(state.is_some_and(|(_, _, transitioning)| transitioning)),
            }));
        }
        "getSourceOutputGroup" => {
            let id = target(a)?.and_then(source_group).flatten();
            return Ok(Some(id.map_or(Null, |id| Text(id.to_string()))));
        }
        "setSourceOutputGroup" => {
            let Some(entity) = target(a)?.filter(|entity| source_group(*entity).is_some()) else { return rejected; };
            let group = if b.is_null() { None } else {
                let Some(group) = resolve_group(scope, b)? else { return rejected; };
                Some(group)
            };
            ScriptAudioCommand::SetSourceGroup(entity, group)
        }
        "setGroupVolume" | "setGroupMuted" => {
            let Some(seconds) = seconds(c, 0.005) else { return rejected; };
            let Some(group) = resolve_group(scope, a)? else { return rejected; };
            if op == "setGroupVolume" {
                let Some(volume) = b.as_number().filter(|value| (0.0..=2.0).contains(value)) else { return rejected; };
                ScriptAudioCommand::SetVolume(group.id, volume as f32, seconds)
            } else {
                let Some(muted) = b.as_bool() else { return rejected; };
                ScriptAudioCommand::SetMute(group.id, muted, seconds)
            }
        }
        "transitionToSnapshot" => {
            let Some(seconds) = seconds(b, 0.0) else { return rejected; };
            let curve = if c.is_undefined() { ScriptAudioCurve::Linear } else {
                match c.string()?.as_deref() {
                    Some("linear") => ScriptAudioCurve::Linear,
                    Some("smoothstep") => ScriptAudioCurve::SmoothStep,
                    Some("equalpower") => ScriptAudioCurve::EqualPower,
                    _ => return rejected,
                }
            };
            let Some(id) = a.string()?.and_then(|key| scope.read(|world, adapter| adapter.resolve_audio_snapshot(world, &key)).flatten()) else { return rejected; };
            ScriptAudioCommand::Transition(id, seconds, curve)
        }
        _ => return Ok(None),
    };
    Ok(Some(Command(command)))
}

fn seconds(value: &impl MixerValue, default: f64) -> Option<f64> {
    if value.is_undefined() { return Some(default); }
    value.as_number().filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
}
