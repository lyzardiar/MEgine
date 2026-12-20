use super::{Invocation, StagedOp, dispatch::{canvas_target, valid_invocation}};
use crate::{ScriptAudioCommand, ScriptAudioCurve, ScriptVoice, ScriptVoiceAction as Action, ScriptVoiceState as State, physics_3d::RaycastScope};
use rquickjs::{Ctx, Exception, IntoJs, Value};
use std::cell::RefCell;

pub(super) fn dispatch<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, scope: &RaycastScope, token: u32, op: &str, args: [Option<Value<'js>>; 3]) -> rquickjs::Result<Value<'js>> {
    let owner = valid_invocation(current.borrow().as_ref(), token)
        .ok_or_else(|| Exception::throw_type(ctx, "script host API requires an active callback"))?.entity;
    let [a, b, c] = args.map(|value| value.unwrap_or_else(|| Value::new_undefined(ctx.clone())));
    let nullable = || Value::new_null(ctx.clone());
    let key = |value: &Value<'js>| value.as_string().map(|key| key.to_string()).transpose();
    let resolve_group = |value: &Value<'js>| Ok::<_, rquickjs::Error>(key(value)?.and_then(|key| scope.read(|world, adapter| adapter.resolve_audio_group(world, &key)).flatten()));
    let target = |value| canvas_target(ctx, value, owner, false, false, "AudioSource");
    let source_group = |entity| scope.read(|world, adapter| adapter.audio_source_group(world, entity)).flatten();

    let voice_key = |value: &Value<'js>| {
        let slot = value.as_number().filter(|n| n.fract() == 0.0 && (1.0..=u32::MAX as f64).contains(n))?;
        Some(ScriptVoice { owner: current.borrow().as_ref()?.audio_owner.clone(), slot: slot as u32 })
    };
    let gain = |value: &Value<'js>| value.as_number().filter(|n| (0.0..=1.0).contains(n)).map(|n| n as f32);

    let command = match op {
        "getGroupVolume" | "isGroupMuted" => {
            let state = resolve_group(&a)?.and_then(|group| scope.read(|world, adapter| adapter.audio_group_state(world, group.id)).flatten());
            let Some((volume, muted)) = state else { return Ok(nullable()); };
            return if op == "getGroupVolume" { volume.into_js(ctx) } else { muted.into_js(ctx) };
        }
        "getActiveSnapshot" | "getActiveSnapshotId" | "isSnapshotTransitioning" => {
            let state = scope.read(|world, adapter| adapter.active_audio_snapshot(world)).flatten();
            return match op {
                "getActiveSnapshot" => state.map(|(name, _, _)| name).unwrap_or_default().into_js(ctx),
                "getActiveSnapshotId" => state.map(|(_, id, _)| id.to_string()).unwrap_or_default().into_js(ctx),
                _ => state.is_some_and(|(_, _, transitioning)| transitioning).into_js(ctx),
            };
        }
        "getSourceOutputGroup" => {
            let id = target(a)?.and_then(source_group).flatten();
            return id.map_or_else(|| Ok(nullable()), |id| id.to_string().into_js(ctx));
        }
        "getClipDuration2D" => {
            let seconds = target(a)?.and_then(|e| scope.read(|world, adapter| adapter.audio_clip_duration_2d(world, e)).flatten());
            return seconds.map_or_else(|| Ok(nullable()), |value| value.into_js(ctx));
        }
        "playOneShot2D" => {
            let Some(entity) = target(a)? else { return false.into_js(ctx); };
            let Some(gain) = (if b.is_undefined() { Some(1.0) } else { b.as_number() })
                .filter(|n| (0.0..=1.0).contains(n)) else { return false.into_js(ctx); };
            if scope.read(|world, adapter| adapter.audio_clip_duration_2d(world, entity)).flatten().is_none() {
                return false.into_js(ctx);
            }
            ScriptAudioCommand::PlayOneShot2D(entity, gain as f32)
        }
        "playVoice2D" | "loopVoice2D" => {
            let (Some(entity), Some(key), Some(volume)) = (target(a)?, voice_key(&b), gain(&c))
                else { return false.into_js(ctx); };
            if scope.read(|world, adapter| adapter.audio_clip_duration_2d(world, entity)).flatten().is_none() {
                return false.into_js(ctx);
            }
            ScriptAudioCommand::Voice2D(key, Action::Play(entity, volume, op == "loopVoice2D"))
        }
        "updateVoice2D" | "pauseVoice2D" | "resumeVoice2D" | "stopVoice2D" => {
            let Some(key) = voice_key(&a) else { return false.into_js(ctx); };
            let action = match op {
                "pauseVoice2D" => Action::Pause,
                "resumeVoice2D" => Action::Resume,
                "stopVoice2D" => Action::Stop,
                _ => {
                    let (Some(volume), Some(looping)) = (gain(&b), c.as_bool()) else { return false.into_js(ctx); };
                    Action::Update(volume, looping)
                }
            };
            ScriptAudioCommand::Voice2D(key, action)
        }
        "getVoiceState2D" => {
            let Some(key) = voice_key(&a) else { return Ok(nullable()); };
            let mut state = scope.read(|world, adapter| adapter.audio_voice_state(world, &key)).unwrap_or_default();
            // Calls in the current callback commit together. Expose their
            // state in order without actually touching the mixer until commit.
            if let Some(invocation) = current.borrow().as_ref() {
                for op in &invocation.ops {
                    if let StagedOp::Audio(ScriptAudioCommand::Voice2D(other, action)) = op && *other == key {
                        state = match action {
                            Action::Play(..) => State::Playing,
                            Action::Pause if state == State::Playing => State::Paused,
                            Action::Resume if state == State::Paused => State::Playing,
                            Action::Stop => State::Stopped,
                            _ => state,
                        };
                    }
                }
            }
            return (match state {
                State::Playing => "playing", State::Paused => "paused", State::Stopped => "stopped"
            }).into_js(ctx);
        }
        "setSourceOutputGroup" => {
            let Some(entity) = target(a)?.filter(|entity| source_group(*entity).is_some()) else { return false.into_js(ctx); };
            let group = if b.is_null() { None } else {
                let Some(group) = resolve_group(&b)? else { return false.into_js(ctx); };
                Some(group)
            };
            ScriptAudioCommand::SetSourceGroup(entity, group)
        }
        "setGroupVolume" | "setGroupMuted" => {
            let Some(seconds) = seconds(&c, 0.005) else { return false.into_js(ctx); };
            let Some(group) = resolve_group(&a)? else { return false.into_js(ctx); };
            if op == "setGroupVolume" {
                let Some(volume) = b.as_number().filter(|value| (0.0..=2.0).contains(value)) else { return false.into_js(ctx); };
                ScriptAudioCommand::SetVolume(group.id, volume as f32, seconds)
            } else {
                let Some(muted) = b.as_bool() else { return false.into_js(ctx); };
                ScriptAudioCommand::SetMute(group.id, muted, seconds)
            }
        }
        "transitionToSnapshot" => {
            let Some(seconds) = seconds(&b, 0.0) else { return false.into_js(ctx); };
            let curve = if c.is_undefined() { ScriptAudioCurve::Linear } else {
                match key(&c)?.as_deref() {
                    Some("linear") => ScriptAudioCurve::Linear,
                    Some("smoothstep") => ScriptAudioCurve::SmoothStep,
                    Some("equalpower") => ScriptAudioCurve::EqualPower,
                    _ => return false.into_js(ctx),
                }
            };
            let Some(id) = key(&a)?.and_then(|key| scope.read(|world, adapter| adapter.resolve_audio_snapshot(world, &key)).flatten()) else { return false.into_js(ctx); };
            ScriptAudioCommand::Transition(id, seconds, curve)
        }
        _ => return Err(Exception::throw_type(ctx, "unknown script audio operation")),
    };
    current.borrow_mut().as_mut().expect("active audio invocation").ops.push(StagedOp::Audio(command));
    true.into_js(ctx)
}

fn seconds(value: &Value<'_>, default: f64) -> Option<f64> {
    if value.is_undefined() { return Some(default); }
    value.as_number().filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
}
