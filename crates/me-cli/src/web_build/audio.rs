use super::WebBuildError;
use crate::audio_mixer_pack::AudioMixerPack;
use me_asset::{AudioAssetIndex, cooker::audio::{AudioSourceKind, probe_audio_file}};
use me_audio::AudioClipRef;
use me_project::{audio_mixer::AudioMixerAsset, web_bundle::audio::{WEB_AUDIO_DIR, WEB_AUDIO_PACK, WebAudioClip, WebAudioFormat, WebAudioPack}};
use me_scene::SceneAsset;
use std::{collections::BTreeMap, fs, path::Path};

pub(super) fn stage<'a>(project: &Path, stage: &Path, scenes: impl IntoIterator<Item = &'a SceneAsset>, mixer: &AudioMixerPack) -> Result<(), WebBuildError> {
    let mut references = BTreeMap::new();
    for row in scenes.into_iter().flat_map(|scene| &scene.entities) {
        let Some(AudioClipRef::Asset { guid, path }) = row.audio_source.as_ref().map(|source| &source.clip) else { continue; };
        references.entry(*guid).or_insert(path);
    }
    let mixer = mixer.web_asset()?;
    if references.is_empty() && mixer.is_none() { return Ok(()); }
    fs::create_dir_all(stage.join(WEB_AUDIO_DIR)).map_err(WebBuildError::io)?;
    let mut pack = WebAudioPack { mixer: mixer.unwrap_or_else(AudioMixerAsset::builtin_default), clips: BTreeMap::new() };
    if !references.is_empty() {
        let index = AudioAssetIndex::scan(project).map_err(|error| preflight(error.to_string()))?;
        for (guid, hint) in references {
            let source = index.resolve(guid, hint).map_err(|error| preflight(error.to_string()))?;
            let format = match AudioSourceKind::from_path(&source.path) {
                Some(AudioSourceKind::Wav) => WebAudioFormat::Wav,
                Some(AudioSourceKind::Ogg) => WebAudioFormat::Ogg,
                _ => return Err(preflight(format!("{} ({guid}): Web packages support WAV and Ogg Vorbis audio", source.relative))),
            };
            let mut clip = WebAudioClip { format, sample_rate: 0, frames: 0 };
            let target = stage.join(clip.path(guid));
            fs::copy(&source.path, &target).map_err(WebBuildError::io)?;
            let probe = probe_audio_file(&target).map_err(|error| preflight(format!("{} ({guid}): {error}", source.relative)))?;
            clip.sample_rate = probe.sample_rate_hz;
            clip.frames = probe.total_frames;
            pack.clips.insert(guid, clip);
        }
    }
    pack.validate().map_err(preflight)?;
    let json = serde_json::to_vec(&pack).map_err(WebBuildError::io)?;
    fs::write(stage.join(WEB_AUDIO_PACK), json).map_err(WebBuildError::io)
}

fn preflight(error: String) -> WebBuildError { WebBuildError::scene("WebAudioPreflightFailed", error) }
