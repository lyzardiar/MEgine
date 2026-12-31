//! Frozen inline Timeline Player layout through MSCEN103.

use crate::format::SerializedTimelinePlayer;
use me_anim::CurveInterpMode;
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(super) struct SerializedTimelinePlayerV103 {
    pub(super) duration: f32,
    pub(super) looping: bool,
    pub(super) curve_mode: CurveInterpMode,
    pub(super) translation_keys: Vec<(f32, [f32; 3])>,
    pub(super) rotation_keys: Vec<(f32, [f32; 4])>,
    pub(super) scale_keys: Vec<(f32, [f32; 3])>,
}

impl From<SerializedTimelinePlayerV103> for SerializedTimelinePlayer {
    fn from(player: SerializedTimelinePlayerV103) -> Self {
        Self { duration: player.duration, looping: player.looping, curve_mode: player.curve_mode,
            translation_keys: player.translation_keys, rotation_keys: player.rotation_keys, scale_keys: player.scale_keys,
            key_curves: Default::default() }
    }
}
