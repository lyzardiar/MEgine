use super::{MixerOutcome, MixerValue, dispatch_mixer, resolve_group};
mod dsp;
use super::super::{Invocation, StagedOp, dispatch::{canvas_target, valid_invocation}};
use crate::{ScriptAudioCommand, ScriptVoice, ScriptVoiceAction as Action, ScriptVoiceOcclusion, ScriptVoiceSpatial, ScriptVoiceState as State, physics_3d::RaycastScope};
use me_project::audio_mixer::MixerLowPassDef;
use rquickjs::{Ctx, Exception, IntoJs, Object, Value};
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
    let seconds = |value: &Value<'js>| value.as_number().filter(|n| n.is_finite() && *n >= 0.0);
    let voice_state = |key: &ScriptVoice| {
        let mut state = scope.read(|world, adapter| adapter.audio_voice_state(world, key)).unwrap_or_default();
        // Project commands staged earlier in this callback without touching the mixer.
        if let Some(invocation) = current.borrow().as_ref() {
            for op in &invocation.ops {
                if let StagedOp::Audio(ScriptAudioCommand::Voice2D(other, action) | ScriptAudioCommand::Voice(other, action)) = op && other == key {
                    state = match action {
                        Action::Play(..) | Action::Play3D(..) => State::Playing,
                        Action::Pause if state == State::Playing => State::Paused,
                        Action::Resume if state == State::Paused => State::Playing,
                        Action::Stop => State::Stopped,
                        _ => state,
                    };
                }
            }
        }
        state
    };

    let command = match op {
        "getGroupEffect" | "setGroupEffect" => {
            let get = op == "getGroupEffect";
            let rejected = || if get { Ok(nullable()) } else { false.into_js(ctx) };
            let (Some(group), Some(kind)) = (resolve_group(scope, &a)?, dsp::kind(b.string()?.as_deref())) else { return rejected(); };
            let committed = || scope.read(|world, adapter| adapter.audio_group_effect(world, group.id, kind)).flatten();
            if get { return committed().map_or_else(|| Ok(nullable()), |effect| dsp::value(ctx, effect)); }
            let staged = current.borrow().as_ref().and_then(|invocation| invocation.ops.iter().rev().find_map(|op| match op {
                StagedOp::Audio(ScriptAudioCommand::SetGroupEffect(id, effect)) if *id == group.id && effect.kind() == kind => Some(*effect),
                _ => None,
            }));
            let (Some(effect), Some(patch)) = (staged.or_else(committed), c.as_object()) else { return rejected(); };
            let Some(effect) = dsp::apply_patch(effect, patch)? else { return rejected(); };
            ScriptAudioCommand::SetGroupEffect(group.id, effect)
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
        "playVoice3D" => {
            let (Some(entity), Some(key), Some(params)) = (target(a)?, voice_key(&b), c.as_array()) else { return false.into_js(ctx); };
            if !(5..=7).contains(&params.len()) { return false.into_js(ctx); }
            let Some(volume) = gain(&params.get(1)?) else { return false.into_js(ctx); };
            let Some(looping) = params.get::<Value>(2)?.as_bool() else { return false.into_js(ctx); };
            let Some(spatial) = spatial(&params.get(0)?, &params.get(3)?, &params.get(4)?)? else { return false.into_js(ctx); };
            if !scope.read(|world, adapter| adapter.can_play_audio_voice_3d(world, entity)).unwrap_or(false) { return false.into_js(ctx); }
            let doppler = if params.len() == 5 { false } else {
                let Some(enabled) = params.get::<Value>(5)?.as_bool() else { return false.into_js(ctx); };
                enabled
            };
            let occlusion = if params.len() < 7 { None } else {
                let value: Value = params.get(6)?;
                if value.is_undefined() { None } else {
                    let Some(object) = value.as_object() else { return false.into_js(ctx); };
                    let Some(options) = voice_occlusion(object)? else { return false.into_js(ctx); };
                    Some(options)
                }
            };
            ScriptAudioCommand::Voice(key, Action::Play3D(entity, volume, looping, spatial, doppler, occlusion))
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
            return (match voice_state(&key) {
                State::Playing => "playing", State::Paused => "paused", State::Stopped => "stopped"
            }).into_js(ctx);
        }
        "getVoicePosition" => {
            let position = voice_key(&a).and_then(|key| scope.read(|world, adapter| adapter.audio_voice_position_seconds(world, &key)).flatten());
            return position.map_or_else(|| Ok(nullable()), |value| value.into_js(ctx));
        }
        "setVoicePitch" | "fadeVoice" | "seekVoice" | "setVoiceSpatial" => {
            let Some(key) = voice_key(&a).filter(|key| voice_state(key) != State::Stopped) else { return false.into_js(ctx); };
            let action = match op {
                "setVoicePitch" => {
                    let Some(pitch) = b.as_number().filter(|n| (0.05..=4.0).contains(n)) else { return false.into_js(ctx); };
                    Action::Pitch(pitch)
                }
                "fadeVoice" => {
                    let (Some(to), Some(params)) = (gain(&b), c.as_array()) else { return false.into_js(ctx); };
                    if params.len() != 2 { return false.into_js(ctx); }
                    let Some(duration) = seconds(&params.get(0)?) else { return false.into_js(ctx); };
                    let from: Value = params.get(1)?;
                    let from = if from.is_undefined() { None } else {
                        let Some(from) = gain(&from) else { return false.into_js(ctx); };
                        Some(from)
                    };
                    Action::Fade(from, to, duration)
                }
                "seekVoice" => {
                    let Some(position) = seconds(&b).filter(|n| *n < u64::MAX as f64) else { return false.into_js(ctx); };
                    Action::Seek(position)
                }
                _ if b.is_null() => Action::Spatial(None, true),
                _ => {
                    let Some(distances) = c.as_array() else { return false.into_js(ctx); };
                    if !(2..=3).contains(&distances.len()) { return false.into_js(ctx); }
                    let Some(spatial) = spatial(&b, &distances.get(0)?, &distances.get(1)?)? else { return false.into_js(ctx); };
                    let reset_motion = if distances.len() == 2 { false } else {
                        let Some(reset) = distances.get::<Value>(2)?.as_bool() else { return false.into_js(ctx); };
                        reset
                    };
                    Action::Spatial(Some(spatial), reset_motion)
                }
            };
            ScriptAudioCommand::Voice(key, action)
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

fn voice_occlusion(options: &Object<'_>) -> rquickjs::Result<Option<ScriptVoiceOcclusion>> {
    let mut settings = ScriptVoiceOcclusion { layer_mask: u32::MAX, blocked_gain: 0.35, cutoff_hz: 1200.0 };
    for field in options.props::<String, Value>() {
        let (name, value) = field?;
        if value.is_undefined() && matches!(name.as_str(), "layerMask" | "blockedGain" | "cutoffHz") { continue; }
        let Some(value) = value.as_number() else { return Ok(None); };
        let (min_hz, max_hz) = MixerLowPassDef::CUTOFF_HZ;
        match name.as_str() {
            "layerMask" if value.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&value) => settings.layer_mask = value as u32,
            "blockedGain" if (0.0..=1.0).contains(&value) => settings.blocked_gain = value as f32,
            "cutoffHz" if (min_hz..=max_hz).contains(&value) => settings.cutoff_hz = value as f32,
            _ => return Ok(None),
        }
    }
    Ok(Some(settings))
}

fn spatial(position: &Value<'_>, min_distance: &Value<'_>, max_distance: &Value<'_>) -> rquickjs::Result<Option<ScriptVoiceSpatial>> {
    let finite = |value: &Value<'_>| value.as_number().map(|n| n as f32).filter(|n| n.is_finite());
    let (Some(array), Some(min_distance), Some(max_distance)) = (position.as_array(), finite(min_distance), finite(max_distance)) else { return Ok(None); };
    if array.len() != 3 || min_distance <= 0.0 || max_distance <= min_distance { return Ok(None); }
    let mut position = [0.0; 3];
    for (index, component) in position.iter_mut().enumerate() {
        let Some(value) = finite(&array.get(index)?) else { return Ok(None); };
        *component = value;
    }
    Ok(Some(ScriptVoiceSpatial { position, min_distance, max_distance }))
}

impl MixerValue for Value<'_> {
    type Error = rquickjs::Error;
    fn is_undefined(&self) -> bool { Value::is_undefined(self) }
    fn is_null(&self) -> bool { Value::is_null(self) }
    fn as_number(&self) -> Option<f64> { Value::as_number(self) }
    fn as_bool(&self) -> Option<bool> { Value::as_bool(self) }
    fn string(&self) -> rquickjs::Result<Option<String>> { self.as_string().map(|key| key.to_string()).transpose() }
}
