use me_audio::{AudioEngine, AudioError, MixerGroupId};
use me_project::audio_mixer::MixerInsert;
use me_script::ScriptMixerEffect;

pub(super) fn get(engine: &AudioEngine, group: MixerGroupId, effect: MixerInsert) -> Option<ScriptMixerEffect> {
    match effect {
        MixerInsert::LowPass => engine.mixer_group_low_pass(group).map(ScriptMixerEffect::LowPass),
        MixerInsert::Reverb => engine.mixer_group_reverb(group).map(ScriptMixerEffect::Reverb),
        MixerInsert::Compressor => engine.mixer_group_compressor(group).map(ScriptMixerEffect::Compressor),
        MixerInsert::Echo => engine.mixer_group_echo(group).map(ScriptMixerEffect::Echo),
        _ => None,
    }
}

pub(super) fn set(engine: &mut AudioEngine, group: MixerGroupId, effect: ScriptMixerEffect) -> Result<(), AudioError> {
    match effect {
        ScriptMixerEffect::LowPass(params) => engine.set_mixer_group_low_pass(group, params),
        ScriptMixerEffect::Reverb(params) => engine.set_mixer_group_reverb(group, params),
        ScriptMixerEffect::Compressor(params) => engine.set_mixer_group_compressor(group, params),
        ScriptMixerEffect::Echo(params) => engine.set_mixer_group_echo(group, params),
    }
}
