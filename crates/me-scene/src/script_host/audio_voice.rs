use me_audio::{AudioEngine, AudioError, AudioSource, VoiceId, VoiceOcclusion};
use me_ecs::{Entity, World};
use me_script::{ScriptVoice, ScriptVoiceOcclusion, ScriptVoiceState};

pub(super) fn set_occlusion(engine: &mut AudioEngine, voice: VoiceId, source: Entity, options: Option<ScriptVoiceOcclusion>) -> Result<(), AudioError> {
    if let Some(options) = options {
        engine.set_voice_occlusion(voice, Some(VoiceOcclusion { source, layer_mask: options.layer_mask, blocked_gain: options.blocked_gain, cutoff_hz: options.cutoff_hz }))?;
    }
    Ok(())
}

pub(super) fn clip_duration_2d(world: &World, entity: Entity) -> Option<f64> {
    let source = world.get::<AudioSource>(entity)?;
    if source.spatial || !crate::audio_listener::listener_hierarchy_active(world, entity) { return None; }
    world.get_non_send::<AudioEngine>()?.source_clip_duration(source)
}

pub(super) fn can_play_3d(world: &World, entity: Entity) -> bool {
    let Some(source) = world.get::<AudioSource>(entity) else { return false; };
    crate::audio_listener::listener_hierarchy_active(world, entity) && world.get_non_send::<AudioEngine>()
        .is_some_and(|engine| engine.source_clip_duration(source).is_some())
}

pub(super) fn state(world: &World, key: &ScriptVoice) -> ScriptVoiceState {
    let state = world.get_non_send::<AudioEngine>()
        .and_then(|engine| engine.controlled_voice(&key.owner, key.slot));
    match state {
        Some((_, me_audio::PlaybackState::Playing)) => ScriptVoiceState::Playing,
        Some((_, me_audio::PlaybackState::Paused)) => ScriptVoiceState::Paused,
        _ => ScriptVoiceState::Stopped,
    }
}

pub(super) fn position_seconds(world: &World, key: &ScriptVoice) -> Option<f64> {
    let engine = world.get_non_send::<AudioEngine>()?;
    let (id, _) = engine.controlled_voice(&key.owner, key.slot)?;
    engine.voice_position_seconds(id).ok()
}
