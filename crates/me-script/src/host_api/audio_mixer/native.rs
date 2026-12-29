use super::{MixerOutcome, MixerValue, dispatch_mixer};
use super::super::{Invocation, StagedOp, dispatch::{canvas_target, valid_invocation}};
use crate::{ScriptAudioCommand, ScriptVoice, ScriptVoiceAction as Action, ScriptVoiceState as State, physics_3d::RaycastScope};
use rquickjs::{Ctx, Exception, IntoJs, Value};
use std::cell::RefCell;

pub(in crate::host_api) fn dispatch<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, scope: &RaycastScope, token: u32, op: &str, args: [Option<Value<'js>>; 3]) -> rquickjs::Result<Value<'js>> {
    let owner = valid_invocation(current.borrow().as_ref(), token)
        .ok_or_else(|| Exception::throw_type(ctx, "script host API requires an active callback"))?.entity;
    let [a, b, c] = args.map(|value| value.unwrap_or_else(|| Value::new_undefined(ctx.clone())));
    let nullable = || Value::new_null(ctx.clone());
    let target = |value| canvas_target(ctx, value, owner, false, false, "AudioSource");

    let voice_key = |value: &Value<'js>| {
        let slot = value.as_number().filter(|n| n.fract() == 0.0 && (1.0..=u32::MAX as f64).contains(n))?;
        Some(ScriptVoice { owner: current.borrow().as_ref()?.audio_owner.clone(), slot: slot as u32 })
    };
    let gain = |value: &Value<'js>| value.as_number().filter(|n| (0.0..=1.0).contains(n)).map(|n| n as f32);

    let command = match op {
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
        _ => match dispatch_mixer(scope, op, [&a, &b, &c], |value| target(value.clone()))? {
            Some(MixerOutcome::Null) => return Ok(nullable()),
            Some(MixerOutcome::Number(value)) => return value.into_js(ctx),
            Some(MixerOutcome::Boolean(value)) => return value.into_js(ctx),
            Some(MixerOutcome::Text(value)) => return value.into_js(ctx),
            Some(MixerOutcome::Command(command)) => command,
            None => return Err(Exception::throw_type(ctx, "unknown script audio operation")),
        },
    };
    current.borrow_mut().as_mut().expect("active audio invocation").ops.push(StagedOp::Audio(command));
    true.into_js(ctx)
}

impl MixerValue for Value<'_> {
    type Error = rquickjs::Error;
    fn is_undefined(&self) -> bool { Value::is_undefined(self) }
    fn is_null(&self) -> bool { Value::is_null(self) }
    fn as_number(&self) -> Option<f64> { Value::as_number(self) }
    fn as_bool(&self) -> Option<bool> { Value::as_bool(self) }
    fn string(&self) -> rquickjs::Result<Option<String>> { self.as_string().map(|key| key.to_string()).transpose() }
}
