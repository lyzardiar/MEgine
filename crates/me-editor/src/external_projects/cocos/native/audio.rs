//! Explicit, GUID-checked 2D audio sources for code-created UI, effects and music.
mod mp3;
mod wav;

use super::{convert::Converter, error};
use crate::external_projects::cocos::assets::canonical_uuid;
use me_asset::{AssetMeta, AudioAssetIndex, AudioLoadType, ImporterKind};
use me_audio::AudioClipRef;
use me_base::AssetGuid;
use me_scene::SerializedAudioSource;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, fs, io::Write, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Clip {
    path: String,
    uuid: String,
    volume: Option<f32>,
}

#[derive(Default)]
pub(super) struct Clips {
    paths: HashMap<AssetGuid, String>,
    bytes: usize,
}

// Retain the short-clip policy for effects. Music is streamed by the same
// native mixer in the editor and the Player, without preloading entire tracks.
fn load_type(frames: u64, hz: u32) -> Option<AudioLoadType> {
    let minute = u64::from(hz) * 60;
    if frames == 0 || frames > minute * 10 {
        return None;
    }
    Some(if frames > minute {
        AudioLoadType::Streaming
    } else {
        AudioLoadType::DecompressOnLoad
    })
}

impl Clips {
    pub(super) fn attach(
        &mut self,
        clip: &Clip,
        converter: &Converter<'_>,
        entry: &mut Value,
    ) -> Result<SerializedAudioSource, String> {
        let volume = clip.volume.unwrap_or(1.0);
        if !(0.0..=1.0).contains(&volume)
            || clip.uuid.len() > 100
            || !clip.path.starts_with("assets/")
            || clip.path.len() > 1024
            || clip.path.contains(['\\', ':'])
            || me_project::relative_path(Path::new(&clip.path)).is_err()
        {
            return Err("Invalid audioClip source, UUID or volume".into());
        }
        let uuid = canonical_uuid(&clip.uuid).ok_or("Invalid audioClip UUID")?;
        let guid: AssetGuid = uuid
            .parse()
            .map_err(|_| "Expected a top-level audioClip UUID")?;
        let src = converter
            .catalog
            .assets
            .resolve(&uuid)
            .filter(|s| s.importer == "audio-clip" && s.path == clip.path)
            .filter(|_| !guid.is_zero() && converter.catalog.assets.unpaired_meta(&uuid).is_empty())
            .ok_or_else(|| format!("Missing, ambiguous or mismatched audioClip: {}", clip.path))?;
        let path = if let Some(path) = self.paths.get(&guid) {
            path.clone()
        } else {
            if self.paths.len() >= 256 {
                return Err("Too many imported audio effects".into());
            }
            let ext = Path::new(&src.path)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "wav" | "ogg" | "mp3") {
                return Err(format!("Unsupported audioClip type: {}", src.path));
            }
            let mut data = converter
                .catalog
                .source
                .file(&src.path)
                .map_err(|e| format!("Could not read {}: {e:?}", src.path))?
                .filter(|bytes| !bytes.is_empty() && bytes.len() <= 16 * 1024 * 1024)
                .ok_or_else(|| format!("Missing, empty or oversized audioClip: {}", src.path))?;
            let (ext, bytes) = if ext == "mp3" {
                (
                    "wav",
                    mp3::decode(data).map_err(|e| format!("{}: {e}", src.path))?,
                )
            } else {
                if ext == "wav" {
                    wav::pad_final_data(&mut data);
                }
                (ext.as_str(), data)
            };
            self.bytes += bytes.len();
            if self.bytes > 64 * 1024 * 1024 {
                return Err("Imported audio exceeds 64 MiB".into());
            }
            // No source path ever becomes a destination. Originals stay read-only.
            let path = format!("assets/audio/creator/{guid}.{ext}");
            let target = converter.project.join(&path);
            fs::create_dir_all(target.parent().ok_or("Invalid audio target")?).map_err(error)?;
            fs::File::create_new(&target)
                .and_then(|mut file| file.write_all(&bytes))
                .map_err(error)?;
            let probe = me_asset::probe_audio_file(&target)
                .map_err(|e| format!("Invalid audioClip {}: {e}", src.path))?;
            let Some(load_type) = load_type(probe.total_frames, probe.sample_rate_hz) else {
                return Err(format!(
                    "Expected a nonempty audio clip up to 10 minutes: {}",
                    src.path
                ));
            };
            let mut meta = AssetMeta::for_path(&path, ImporterKind::Audio);
            meta.guid = guid;
            meta.audio.load_type = load_type;
            meta.audio.preload_audio_data = load_type != AudioLoadType::Streaming;
            meta.write(&target).map_err(error)?;
            self.paths.insert(guid, path.clone());
            path
        };
        entry["audioClip"] =
            json!({"source":src.path,"guid":guid.to_string(),"path":path,"volume":volume});
        Ok(SerializedAudioSource {
            clip: AudioClipRef::Asset { guid, path },
            volume,
            spatial: false,
            play_on_awake: false,
            ..Default::default()
        })
    }

    pub(super) fn validate_index(&self, project: &Path) -> Result<(), String> {
        if self.paths.is_empty() {
            return Ok(());
        }
        let index = AudioAssetIndex::scan(project).map_err(error)?;
        for (&guid, path) in &self.paths {
            if index.resolve(guid, path).map_err(error)?.relative != *path {
                return Err(format!("Unresolved imported audio asset: {path}"));
            }
        }
        Ok(())
    }
}

#[test]
fn long_tracks_have_a_bounded_streaming_policy() {
    use AudioLoadType::{DecompressOnLoad, Streaming};
    let hz = 32_000;
    let minute = u64::from(hz) * 60;
    assert_eq!(load_type(0, hz), None);
    assert_eq!(load_type(1, 0), None);
    assert_eq!(load_type(minute, hz), Some(DecompressOnLoad));
    assert_eq!(load_type(minute + 1, hz), Some(Streaming));
    assert_eq!(load_type(minute * 10, hz), Some(Streaming));
    assert_eq!(load_type(minute * 10 + 1, hz), None);
}
