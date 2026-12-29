//! Runtime audio metadata shared by the Web exporter and browser player.

use crate::audio_mixer::{AudioMixerAsset, MixerGroupDef, MixerGroupId, MixerGroupOverride, MixerSnapshotDef, MixerSnapshotId, SceneLoadMixerPolicy, validate_mixer_graph};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const WEB_AUDIO_DIR: &str = "Library/Cache/web_audio";
pub const WEB_AUDIO_PACK: &str = "Library/Cache/web_audio/index.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WebAudioFormat { Wav, Ogg }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebAudioClip {
    pub format: WebAudioFormat,
    pub sample_rate: u32,
    pub frames: u64,
}

impl WebAudioClip {
    pub fn path(self, guid: AssetGuid) -> String {
        let extension = match self.format { WebAudioFormat::Wav => "wav", WebAudioFormat::Ogg => "ogg" };
        format!("{WEB_AUDIO_DIR}/{guid}.{extension}")
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WebAudioPack {
    #[serde(with = "mixer_wire")]
    pub mixer: AudioMixerAsset,
    #[serde(with = "pair_map")]
    pub clips: BTreeMap<AssetGuid, WebAudioClip>,
}

impl WebAudioPack {
    pub fn validate(&self) -> Result<(), String> {
        validate_mixer_graph(&self.mixer).map_err(|error| error.to_string())?;
        for (guid, clip) in &self.clips {
            if guid.is_zero() || clip.sample_rate == 0 || clip.frames == 0 {
                return Err(format!("invalid Web audio clip metadata for {guid}"));
            }
        }
        Ok(())
    }
}

mod mixer_wire {
    use super::*;

    #[derive(Deserialize, Serialize)]
    struct Mixer {
        schema_version: u32,
        default_snapshot: MixerSnapshotId,
        scene_load_policy: SceneLoadMixerPolicy,
        groups: Vec<MixerGroupDef>,
        snapshots: Vec<Snapshot>,
    }

    #[derive(Deserialize, Serialize)]
    struct Snapshot {
        id: MixerSnapshotId,
        name: String,
        #[serde(with = "pair_map")]
        overrides: BTreeMap<MixerGroupId, MixerGroupOverride>,
    }

    pub(super) fn serialize<S: serde::Serializer>(value: &AudioMixerAsset, serializer: S) -> Result<S::Ok, S::Error> {
        Mixer { schema_version: value.schema_version, default_snapshot: value.default_snapshot, scene_load_policy: value.scene_load_policy,
            groups: value.groups.clone(), snapshots: value.snapshots.iter().map(|snapshot| Snapshot {
                id: snapshot.id, name: snapshot.name.clone(), overrides: snapshot.overrides.clone(),
            }).collect() }.serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<AudioMixerAsset, D::Error> {
        let Mixer { schema_version, default_snapshot, scene_load_policy, groups, snapshots } = Mixer::deserialize(deserializer)?;
        Ok(AudioMixerAsset { schema_version, default_snapshot, scene_load_policy, groups,
            snapshots: snapshots.into_iter().map(|snapshot| MixerSnapshotDef { id: snapshot.id, name: snapshot.name, overrides: snapshot.overrides }).collect() })
    }
}

mod pair_map {
    use super::*;

    pub(super) fn serialize<K: Serialize, V: Serialize, S: serde::Serializer>(value: &BTreeMap<K, V>, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(value.iter())
    }

    pub(super) fn deserialize<'de, K: Deserialize<'de> + Ord, V: Deserialize<'de>, D: serde::Deserializer<'de>>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error> {
        let mut items = BTreeMap::new();
        for (key, value) in Vec::<(K, V)>::deserialize(deserializer)? {
            if items.insert(key, value).is_some() { return Err(serde::de::Error::custom("duplicate Web audio GUID")); }
        }
        Ok(items)
    }
}
