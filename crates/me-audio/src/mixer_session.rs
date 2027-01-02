use crate::{AudioBus, AudioDeviceStatus, AudioEngine, AudioError, BusState, MixerCurve, MixerCompressorDef, MixerEchoDef, MixerGroupId, MixerGroupRef, MixerLowPassDef, MixerReverbDef, MixerSendDef, MixerSnapshotId, mixer_graph::Mixer};
use me_project::audio_mixer::{AudioMixerAsset, AudioMixerLoadState, MAX_MIXER_GROUPS, SceneLoadMixerPolicy, validate_mixer_graph};
use std::{collections::BTreeSet, path::{Path, PathBuf}};

#[derive(Default)]
pub(crate) struct MixerDiagnostics {
    pub orphans: BTreeSet<(MixerGroupId, String)>,
    pub snapshots: BTreeSet<String>,
    files: BTreeSet<(PathBuf, String)>,
}

pub(crate) struct MixerBackup {
    asset: AudioMixerAsset,
    states: [BusState; MAX_MIXER_GROUPS],
    snapshot: usize,
    solo: BTreeSet<MixerGroupId>,
}

impl AudioEngine {
    /// Load the project-root mixer. Missing or blocked files use the built-in graph without writing to disk.
    pub fn load_project_mixer(&mut self, project: &Path) -> Result<(), AudioError> {
        self.apply_mixer_load_state(AudioMixerAsset::load_state(project))
    }

    /// Shared entry for loose projects and a Player's mounted package.
    pub fn apply_mixer_load_state(&mut self, source: AudioMixerLoadState) -> Result<(), AudioError> {
        let newer = match &source { AudioMixerLoadState::BlockedNewerSchema { version, .. } => Some(*version), _ => None };
        let (asset, error) = source.for_runtime();
        if let Some(error) = error {
            let key = newer.map_or_else(|| error.code.clone(), |version| format!("schema {version}"));
            if self.mixer_diagnostics.files.insert((error.path.unwrap_or_default(), key)) {
                if let Some(version) = newer { tracing::warn!(version, detail = %error.message, "audio mixer uses a newer schema; using built-in mixer"); }
                else { tracing::error!(code = %error.code, detail = %error.message, "invalid audio mixer file; using built-in mixer"); }
            }
        }
        self.apply_mixer_asset(asset)
    }

    /// Apply a validated authoring graph without mutating loose or packaged assets.
    pub fn apply_mixer_asset(&mut self, asset: AudioMixerAsset) -> Result<(), AudioError> {
        validate_mixer_graph(&asset).map_err(|error| AudioError::InvalidMixer(error.message))?;
        if self.mixer.asset == asset { return Ok(()); }
        let status = self.device_status();
        let mut mixer = match Mixer::new(status, asset.clone(), self.editor_mute, None) {
            Ok(mixer) => mixer,
            Err(error) => {
                tracing::warn!(%error, "audio device unavailable while applying mixer graph; using headless output");
                self.totals.device_fallback_count += 1;
                Mixer::new(AudioDeviceStatus::NoDevice, asset, self.editor_mute, None)
                    .map_err(AudioError::InvalidMixer)?
            }
        };
        mixer.solo = self.mixer.solo.iter().copied().filter(|id| mixer.slot(*id).is_some()).collect();
        mixer.apply_solo();
        mixer.set_paused(self.session_paused && !self.session_stepping);
        self.switch_mixer(mixer);
        self.start_audio_worker_if_needed()?;
        Ok(())
    }

    pub fn reset_mixer_for_scene(&mut self, startup: Option<MixerSnapshotId>) -> Result<(), AudioError> {
        self.stop_all_scene_voices();
        self.mixer.clear_steps();
        self.mixer.clear_insert_history();
        if startup.is_none() && self.mixer.asset.scene_load_policy == SceneLoadMixerPolicy::KeepCurrentSnapshot { return Ok(()); }
        self.mixer.solo.clear();
        self.mixer.apply_solo();
        let asset = &self.mixer.asset;
        let target = startup.filter(|id| asset.snapshots.iter().any(|snapshot| snapshot.id == *id)).unwrap_or(asset.default_snapshot);
        self.mixer.snapshot = asset.snapshots.iter().position(|snapshot| snapshot.id == target).unwrap();
        self.mixer.queue_snapshot(0, MixerCurve::LinearAmplitude);
        self.mixer.flush();
        Ok(())
    }

    /// Resolve a stable ID, a slash-delimited path, or an unambiguous leaf name.
    pub fn mixer_group(&self, name: &str) -> Option<MixerGroupRef> {
        let groups = &self.mixer.asset.groups;
        if matches!(name.len(), 32 | 36) && let Ok(guid) = name.parse::<me_base::AssetGuid>() && let Some(slot) = self.mixer.slot(MixerGroupId(guid)) {
            let group = &groups[slot];
            return Some(MixerGroupRef { id: group.id, name_hint: group.name.clone() });
        }
        let mut matches = groups.iter().filter(|group| {
            if !name.contains('/') { return group.name.eq_ignore_ascii_case(name); }
            let mut cursor = Some(group.id);
            for part in name.rsplit('/') {
                let Some(id) = cursor else { return false; };
                let parent = &groups[self.mixer.slot(id).unwrap()];
                if !parent.name.eq_ignore_ascii_case(part) { return false; }
                cursor = parent.output;
            }
            cursor.is_none() || cursor == Some(MixerGroupId::MASTER)
        });
        let group = matches.next()?;
        if matches.next().is_some() { return None; }
        Some(MixerGroupRef { id: group.id, name_hint: group.name.clone() })
    }

    pub fn mixer_group_solo(&self, id: MixerGroupId) -> Option<bool> { self.mixer.slot(id).map(|_| self.mixer.solo.contains(&id)) }

    pub fn set_mixer_group_solo(&mut self, id: MixerGroupId, solo: bool) -> Result<(), AudioError> { self.mixer.set_solo(id, solo) }

    /// Returns the last accepted insert parameters, including changes waiting for a render boundary.
    pub fn mixer_group_low_pass(&self, id: MixerGroupId) -> Option<MixerLowPassDef> {
        self.mixer.asset.groups[self.mixer.slot(id)?].low_pass
    }

    /// Edits an existing insert in place. Adding or removing an insert requires applying a mixer asset.
    pub fn set_mixer_group_low_pass(&mut self, id: MixerGroupId, low_pass: MixerLowPassDef) -> Result<(), AudioError> {
        let slot = self.mixer.slot(id).ok_or(AudioError::MixerGroupNotFound(id))?;
        let Some(current) = self.mixer.asset.groups[slot].low_pass else {
            return Err(AudioError::InvalidMixer("mixer group has no low-pass insert".into()));
        };
        if !low_pass.is_valid() {
            return Err(AudioError::InvalidMixer("low-pass cutoff_hz must be in 20..=20000".into()));
        }
        if current != low_pass { self.mixer.queue_low_pass(slot, low_pass); }
        Ok(())
    }

    /// Returns the last accepted insert parameters, including changes waiting for a render boundary.
    pub fn mixer_group_reverb(&self, id: MixerGroupId) -> Option<MixerReverbDef> {
        self.mixer.asset.groups[self.mixer.slot(id)?].reverb
    }

    /// Edits an existing insert in place. Adding or removing an insert requires applying a mixer asset.
    pub fn set_mixer_group_reverb(&mut self, id: MixerGroupId, reverb: MixerReverbDef) -> Result<(), AudioError> {
        let slot = self.mixer.slot(id).ok_or(AudioError::MixerGroupNotFound(id))?;
        let Some(current) = self.mixer.asset.groups[slot].reverb else {
            return Err(AudioError::InvalidMixer("mixer group has no reverb insert".into()));
        };
        if !reverb.is_valid() {
            return Err(AudioError::InvalidMixer("reverb wet must be in 0..=1 and decay_seconds in 0.2..=5".into()));
        }
        if current != reverb { self.mixer.queue_reverb(slot, reverb); }
        Ok(())
    }

    /// Returns the last accepted parameters, including a pending render command.
    pub fn mixer_group_compressor(&self, id: MixerGroupId) -> Option<MixerCompressorDef> {
        self.mixer.asset.groups[self.mixer.slot(id)?].compressor
    }

    /// Updates an existing compressor. Inserting or removing one requires applying a mixer asset.
    pub fn set_mixer_group_compressor(&mut self, id: MixerGroupId, compressor: MixerCompressorDef) -> Result<(), AudioError> {
        let slot = self.mixer.slot(id).ok_or(AudioError::MixerGroupNotFound(id))?;
        let Some(current) = self.mixer.asset.groups[slot].compressor else {
            return Err(AudioError::InvalidMixer("mixer group has no compressor insert".into()));
        };
        if !compressor.is_valid() { return Err(AudioError::InvalidMixer("compressor parameter outside its valid range".into())); }
        if current != compressor { self.mixer.queue_compressor(slot, compressor); }
        Ok(())
    }

    /// Returns the last accepted insert parameters, including changes waiting for a render boundary.
    pub fn mixer_group_echo(&self, id: MixerGroupId) -> Option<MixerEchoDef> {
        self.mixer.asset.groups[self.mixer.slot(id)?].echo
    }

    /// Edits an existing insert in place. Adding or removing an insert requires applying a mixer asset.
    pub fn set_mixer_group_echo(&mut self, id: MixerGroupId, echo: MixerEchoDef) -> Result<(), AudioError> {
        let slot = self.mixer.slot(id).ok_or(AudioError::MixerGroupNotFound(id))?;
        let Some(current) = self.mixer.asset.groups[slot].echo else {
            return Err(AudioError::InvalidMixer("mixer group has no echo insert".into()));
        };
        if !echo.is_valid() {
            return Err(AudioError::InvalidMixer("echo delay_ms must be in 1..=2000, feedback in 0..=0.95 and wet in 0..=1".into()));
        }
        if current != echo { self.mixer.queue_echo(slot, echo); }
        Ok(())
    }

    /// Returns the authored sends for a group, including pending live level updates.
    pub fn mixer_group_sends(&self, id: MixerGroupId) -> Option<&[MixerSendDef]> {
        Some(&self.mixer.asset.groups[self.mixer.slot(id)?].sends)
    }

    /// Smoothly updates an existing send's level. Adding or removing sends requires applying a mixer asset.
    pub fn set_mixer_group_send_level(&mut self, id: MixerGroupId, target: MixerGroupId, level: f32) -> Result<(), AudioError> {
        let slot = self.mixer.slot(id).ok_or(AudioError::MixerGroupNotFound(id))?;
        let Some(index) = self.mixer.asset.groups[slot].sends.iter().position(|send| send.target == target) else {
            return Err(AudioError::InvalidMixer("mixer group has no send to the specified target".into()));
        };
        if !level.is_finite() || !(MixerSendDef::LEVEL.0..=MixerSendDef::LEVEL.1).contains(&level) {
            return Err(AudioError::InvalidMixer("send level must be in 0..=2".into()));
        }
        if self.mixer.asset.groups[slot].sends[index].level != level {
            self.mixer.queue_send_level(slot, index, level);
        }
        Ok(())
    }

    pub(crate) fn resolve_source_group(&mut self, bus: AudioBus, reference: Option<&MixerGroupRef>) -> MixerGroupId {
        let Some(reference) = reference.filter(|reference| !reference.id.0.is_zero()) else { return bus.into(); };
        if self.mixer.slot(reference.id).is_some() { return reference.id; }
        if self.mixer_diagnostics.orphans.insert((reference.id, reference.name_hint.clone())) {
            tracing::warn!(group = ?reference.id, name = %reference.name_hint, "missing audio mixer group; routing to Master");
        }
        MixerGroupId::MASTER
    }

    pub(crate) fn backup_author_mixer(&mut self) {
        if self.mixer_backup.is_some() { return; }
        self.mixer_backup = Some(MixerBackup {
            asset: self.mixer.asset.clone(), states: self.mixer.author_states(),
            snapshot: self.mixer.snapshot, solo: self.mixer.solo.clone(),
        });
    }

    pub(crate) fn restore_author_mixer(&mut self) {
        let Some(backup) = self.mixer_backup.take() else { return; };
        if let Err(error) = self.apply_mixer_asset(backup.asset) { tracing::error!(%error, "could not restore the authoring audio mixer"); }
        self.mixer.snapshot = backup.snapshot;
        self.mixer.solo = backup.solo;
        self.mixer.apply_solo();
        self.mixer.queue_states(backup.states, 0, MixerCurve::LinearAmplitude);
        self.mixer.flush();
    }
}
