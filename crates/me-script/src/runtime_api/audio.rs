use me_ecs::Entity;

/// The namespace is owned by exactly one script VM. A slot number supplied
/// by JavaScript cannot address an identically numbered slot in another VM.
#[derive(Clone, Debug)]
pub struct ScriptVoice {
    pub owner: std::sync::Weak<()>,
    pub slot: u32,
}

impl PartialEq for ScriptVoice {
    fn eq(&self, other: &Self) -> bool {
        self.slot == other.slot && self.owner.ptr_eq(&other.owner)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ScriptVoiceState { #[default] Stopped, Playing, Paused }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptVoiceSpatial {
    pub position: [f32; 3],
    pub min_distance: f32,
    pub max_distance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptVoiceOcclusion {
    pub layer_mask: u32,
    pub blocked_gain: f32,
    pub cutoff_hz: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScriptVoiceAction {
    Play(Entity, f32, bool),
    Play3D(Entity, f32, bool, ScriptVoiceSpatial, bool, Option<ScriptVoiceOcclusion>),
    Update(f32, bool),
    Pitch(f64),
    Fade(Option<f32>, f32, f64),
    Seek(f64),
    Spatial(Option<ScriptVoiceSpatial>, bool),
    Pause,
    Resume,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScriptMixerEffect {
    LowPass(me_project::audio_mixer::MixerLowPassDef),
    Reverb(me_project::audio_mixer::MixerReverbDef),
    Compressor(me_project::audio_mixer::MixerCompressorDef),
    Echo(me_project::audio_mixer::MixerEchoDef),
}

impl ScriptMixerEffect {
    pub(crate) fn kind(self) -> me_project::audio_mixer::MixerInsert {
        use me_project::audio_mixer::MixerInsert;
        match self {
            Self::LowPass(_) => MixerInsert::LowPass,
            Self::Reverb(_) => MixerInsert::Reverb,
            Self::Compressor(_) => MixerInsert::Compressor,
            Self::Echo(_) => MixerInsert::Echo,
        }
    }
}
