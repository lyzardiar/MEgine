//! Validate the project's mixer once and stage the same text in the package root.

use crate::web_build::WebBuildError;
use me_project::audio_mixer::{AudioMixerAsset, PROJECT_AUDIO_MIXER_REL_PATH, read_mixer_ron};
use std::{fs, io, path::Path};

pub(crate) struct AudioMixerPack(Option<String>);

impl AudioMixerPack {
    pub(crate) fn preflight(project: &Path) -> Result<Self, WebBuildError> {
        read_mixer_ron(project).map(Self).map_err(|error| WebBuildError::new(
            3, "AudioMixerPreflightFailed", format!("{PROJECT_AUDIO_MIXER_REL_PATH}: {error}"),
            "Check the project mixer RON, schema version, routing graph, low-pass, reverb, echo settings, compressor settings, and processing (high-pass, band-pass, EQ, ducking).",
        ))
    }

    pub(crate) fn stage(&self, root: &Path) -> io::Result<()> {
        let Some(text) = &self.0 else { return Ok(()); };
        let path = root.join(PROJECT_AUDIO_MIXER_REL_PATH);
        fs::create_dir_all(path.parent().expect("mixer package path has a parent"))?;
        fs::write(path, text)
    }

    pub(crate) fn web_asset(&self) -> Result<Option<AudioMixerAsset>, WebBuildError> {
        self.0.as_deref().map(AudioMixerAsset::from_ron).transpose()
            .map_err(|error| WebBuildError::scene("AudioMixerPreflightFailed", error.to_string()))
    }
}
