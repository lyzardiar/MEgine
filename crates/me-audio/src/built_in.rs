use crate::{MOCK_SAMPLE_RATE, generate_sine_clip};
use kira::sound::static_sound::StaticSoundData;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BuiltInAudioClip {
    Chime,
    Beep,
}

impl BuiltInAudioClip {
    pub(crate) const ALL: [Self; 2] = [Self::Chime, Self::Beep];

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "chime" => Some(Self::Chime),
            "beep" => Some(Self::Beep),
            _ => None,
        }
    }

    pub fn pcm(self) -> StaticSoundData {
        let (frequency, duration) = match self {
            Self::Chime => (523.25, 0.25),
            Self::Beep => (440.0, 0.15),
        };
        generate_sine_clip(frequency, duration, MOCK_SAMPLE_RATE)
    }
}
