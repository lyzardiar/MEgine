//! MSCENE57 combined mixer routing and localized text with a unit listener.

use super::{Archive, Deserialize, v56::archived_scene_with_unit_listener};
use crate::format::*;

archived_scene_with_unit_listener!(57, SceneV57, EntityV57, SerializedUiDropdown, SerializedAudioSource, decode,
    |row: &mut EntityV57| row.localized_text.take(),
    [audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>], [localized_text: Option<crate::LocalizedTextBinding>]);

pub(in crate::format) fn decode_bin_v57(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode(payload)
}
