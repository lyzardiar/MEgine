//! Authoring values shared by scene documents, Play/Stop snapshots, and undo.

use crate::format::SceneAsset;
use me_asset::AudioAssetIndex;
use bevy_ecs::prelude::Resource;
use me_audio::{AudioBus, AudioClipRef, AudioSource, MixerGroupRef};
use me_project::audio_mixer::{AudioMixerAsset, MixerSnapshotId};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedAudioSource {
    pub clip: AudioClipRef,
    pub bus: AudioBus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_group: Option<MixerGroupRef>,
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
        // Only the two built-in legacy keys are portable across sessions.
        let clip = match (&source.clip, source.clip_id.as_str()) {
            (AudioClipRef::None, "chime" | "beep") => AudioClipRef::BuiltIn(source.clip_id.clone()),
            _ => source.clip.clone(),
        };
        Self {
            clip, bus: source.bus, output_group: source.output_group.clone(), volume: source.volume, pitch: source.pitch as f32,
            looping: source.looping, loop_region: source.loop_region, priority: source.priority,
            play_on_awake: source.play_on_awake, spatial: source.spatial,
            min_distance: source.min_distance, max_distance: source.max_distance,
        }
    }
}

impl From<&SerializedAudioSource> for AudioSource {
    fn from(source: &SerializedAudioSource) -> Self {
        Self {
            clip: source.clip.clone(), bus: source.bus, output_group: source.output_group.clone(), volume: source.volume, pitch: f64::from(source.pitch),
            looping: source.looping, loop_region: source.loop_region, priority: source.priority,
            play_on_awake: source.play_on_awake, spatial: source.spatial,
            min_distance: source.min_distance, max_distance: source.max_distance,
            clip_id: String::new(), play_requested: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedAudioListener {
    pub enabled: bool,
}

impl Default for SerializedAudioListener {
    fn default() -> Self { Self { enabled: true } }
}

impl From<me_audio::AudioListener> for SerializedAudioListener {
    fn from(listener: me_audio::AudioListener) -> Self { Self { enabled: listener.enabled } }
}

impl From<SerializedAudioListener> for me_audio::AudioListener {
    fn from(listener: SerializedAudioListener) -> Self { Self { enabled: listener.enabled } }
}

/// Authored startup override for the current scene. Absence selects the project default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Resource)]
pub struct SceneStartupSnapshot(pub MixerSnapshotId);

impl SceneAsset {
    /// Refresh display hints on the save document using the authored mixer. Unresolved bindings are retained.
    pub fn refresh_audio_group_name_hints(&mut self, mixer: &AudioMixerAsset) -> usize {
        let mut changed = 0;
        for reference in self.entities.iter_mut().filter_map(|row| row.audio_source.as_mut()?.output_group.as_mut()) {
            let Some(group) = mixer.groups.iter().find(|group| group.id == reference.id) else { continue };
            if reference.name_hint != group.name {
                reference.name_hint.clone_from(&group.name);
                changed += 1;
            }
        }
        changed
    }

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
