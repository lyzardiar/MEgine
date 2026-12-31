use super::{audio_dsp, audio_voice, set_source_output_group};
use me_audio::{AudioEngine, AudioSource, MixerCurve, MixerGroupId, VoiceSpatial};
use me_ecs::World;
use me_script::{ScriptAudioCommand, ScriptAudioCurve, ScriptVoiceAction, ScriptVoiceSpatial};

pub(super) fn apply(world: &mut World, command: ScriptAudioCommand) {
    if let ScriptAudioCommand::SetSourceGroup(entity, group) = command {
        set_source_output_group(world, entity, group);
        return;
    }
    let shot = match &command {
        ScriptAudioCommand::PlayOneShot2D(entity, _)
        | ScriptAudioCommand::Voice2D(_, ScriptVoiceAction::Play(entity, ..))
        | ScriptAudioCommand::Voice(_, ScriptVoiceAction::Play(entity, ..)) => {
            if audio_voice::clip_duration_2d(world, *entity).is_none() { return; }
            world.get::<AudioSource>(*entity).cloned()
        }
        ScriptAudioCommand::Voice2D(_, ScriptVoiceAction::Play3D(entity, ..))
        | ScriptAudioCommand::Voice(_, ScriptVoiceAction::Play3D(entity, ..)) => {
            if !audio_voice::can_play_3d(world, *entity) { return; }
            world.get::<AudioSource>(*entity).cloned()
        }
        _ => None,
    };
    let Some(mut engine) = world.get_non_send_mut::<AudioEngine>() else { return; };
    let result = match command {
        ScriptAudioCommand::PlayOneShot2D(_, gain) => {
            let Some(source) = shot else { return; };
            if gain == 0.0 || source.volume == 0.0 { return; }
            engine.play_one_shot_2d(&source, gain).map(|_| ())
        }
        ScriptAudioCommand::Voice2D(key, action) | ScriptAudioCommand::Voice(key, action) => match action {
            ScriptVoiceAction::Play(_, volume, looping) => {
                let Some(source) = shot else { return; };
                engine.play_controlled_2d(&key.owner, key.slot, &source, volume, looping)
            }
            ScriptVoiceAction::Play3D(entity, volume, looping, spatial, doppler, occlusion) => {
                let Some(source) = shot else { return; };
                engine.play_controlled(&key.owner, key.slot, &source, volume, looping, Some(native_voice_spatial(spatial))).and_then(|id| {
                    if doppler { engine.set_voice_doppler(id, true)?; }
                    audio_voice::set_occlusion(&mut engine, id, entity, occlusion)
                })
            }
            _ => {
                let Some((id, _)) = engine.controlled_voice(&key.owner, key.slot) else { return; };
                match action {
                    ScriptVoiceAction::Update(volume, looping) => engine.update_controlled_2d(id, volume, looping),
                    ScriptVoiceAction::Pitch(pitch) => engine.set_voice_pitch(id, pitch),
                    ScriptVoiceAction::Fade(from, to, seconds) => engine.fade_voice(id, from, to, seconds),
                    ScriptVoiceAction::Seek(seconds) => engine.seek_voice_seconds(id, seconds),
                    ScriptVoiceAction::Spatial(spatial, reset_motion) => engine.set_voice_spatial_with_motion_reset(id, spatial.map(native_voice_spatial), reset_motion),
                    ScriptVoiceAction::Pause => { engine.pause_voice(id); Ok(()) }
                    ScriptVoiceAction::Resume => { engine.resume_voice(id); Ok(()) }
                    ScriptVoiceAction::Stop => { engine.stop_voice(id); Ok(()) }
                    ScriptVoiceAction::Play(..) | ScriptVoiceAction::Play3D(..) => unreachable!(),
                }
            }
        },
        ScriptAudioCommand::SetGroupEffect(id, effect) => audio_dsp::set(&mut engine, MixerGroupId(id), effect),
        ScriptAudioCommand::SetVolume(id, volume, fade) => engine.set_mixer_group_volume(MixerGroupId(id), volume, fade),
        ScriptAudioCommand::SetMute(id, muted, fade) => engine.set_mixer_group_muted(MixerGroupId(id), muted, fade),
        ScriptAudioCommand::Transition(id, duration, curve) => {
            let curve = match curve { ScriptAudioCurve::Linear => MixerCurve::LinearAmplitude, ScriptAudioCurve::SmoothStep => MixerCurve::SmoothStep, ScriptAudioCurve::EqualPower => MixerCurve::EqualPower };
            engine.transition_to_snapshot(&id.to_string(), duration, curve)
        }
        ScriptAudioCommand::SetSourceGroup(..) => unreachable!("source group handled before borrowing AudioEngine"),
    };
    if let Err(error) = result { tracing::warn!(%error, "validated script audio command failed to commit"); }
}

fn native_voice_spatial(spatial: ScriptVoiceSpatial) -> VoiceSpatial {
    VoiceSpatial { position: me_base::Vec3::from_array(spatial.position), min_distance: spatial.min_distance, max_distance: spatial.max_distance }
}
