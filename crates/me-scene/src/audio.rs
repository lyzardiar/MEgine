//! Authoring values shared by scene documents, Play/Stop snapshots, and undo.

use crate::format::SceneAsset;
use me_asset::AudioAssetIndex;
use me_audio::{AudioBus, AudioClipRef, AudioSource};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedAudioSource {
    pub clip: AudioClipRef,
    pub bus: AudioBus,
    pub volume: f32,
    pub pitch: f32,
    pub looping: bool,
    pub loop_region: Option<[u64; 2]>,
    pub priority: u8,
    pub play_on_awake: bool,
    pub spatial: bool,
    pub min_distance: f32,
    pub max_distance: f32,
}

impl Default for SerializedAudioSource {
    fn default() -> Self { Self { play_on_awake: true, ..Self::from(&AudioSource::default()) } }
}

impl From<&AudioSource> for SerializedAudioSource {
    fn from(source: &AudioSource) -> Self {
        Self {
            clip: source.clip.clone(), bus: source.bus, volume: source.volume, pitch: source.pitch as f32,
            looping: source.looping, loop_region: source.loop_region, priority: source.priority,
            play_on_awake: source.play_on_awake, spatial: source.spatial,
            min_distance: source.min_distance, max_distance: source.max_distance,
        }
    }
}

impl From<&SerializedAudioSource> for AudioSource {
    fn from(source: &SerializedAudioSource) -> Self {
        Self {
            clip: source.clip.clone(), bus: source.bus, volume: source.volume, pitch: f64::from(source.pitch),
            looping: source.looping, loop_region: source.loop_region, priority: source.priority,
            play_on_awake: source.play_on_awake, spatial: source.spatial,
            min_distance: source.min_distance, max_distance: source.max_distance,
            clip_id: String::new(), play_requested: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedAudioListener;

impl SceneAsset {
    /// Refresh path hints before saving with the project's audio asset index. Keep unresolved references intact.
    pub fn refresh_audio_clip_paths(&mut self, assets: &AudioAssetIndex) -> usize {
        let mut changed = 0;
        for source in self.entities.iter_mut().filter_map(|record| record.audio_source.as_mut()) {
            let AudioClipRef::Asset { guid, path } = &mut source.clip else { continue };
            let Ok(current) = assets.resolve(*guid, path) else { continue };
            if current.relative != *path {
                path.clone_from(&current.relative);
                changed += 1;
            }
        }
        changed
    }
}
