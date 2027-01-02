//! Project mixer authoring state and transactions.

use me_app::App;
use me_audio::{AudioEngine, MixerCurve, PlaybackState, VoiceId};
use me_project::audio_mixer::*;
use std::{cell::RefCell, collections::BTreeSet, path::Path};

pub(crate) const PANEL: &str = "audio_mixer";

#[derive(Default)]
struct MixerAssetHistory {
    undo: Vec<AudioMixerAsset>,
    redo: Vec<AudioMixerAsset>,
}

struct MixerFaderDragSession {
    original: AudioMixerAsset,
    volume: f32,
    id: MixerGroupId,
}

enum WriteLock {
    Corrupt(String),
    Newer(String),
    External(String),
}

#[derive(Clone, Copy)]
pub(super) enum DraftTarget {
    Gain(MixerGroupId),
    GroupName(MixerGroupId),
    SnapshotName(MixerSnapshotId),
}

pub(crate) struct MixerEditor {
    pub asset: AudioMixerAsset,
    saved: AudioMixerAsset,
    revision: Option<Vec<u8>>,
    legacy: bool,
    lock: Option<WriteLock>,
    history: MixerAssetHistory,
    drag: Option<MixerFaderDragSession>,
    pub compressor_input: crate::audio_mixer_compressor::Input,
    pub reverb_input: crate::audio_mixer_reverb::Input,
    pub low_pass_input: crate::audio_mixer_low_pass::Input,
    pub(super) processing_draft: Option<crate::audio_mixer_number::Draft>,
    pub echo_input: crate::audio_mixer_echo::Input,
    pub send_input: crate::audio_mixer_panel::sends::Input,
    pub selected: MixerSnapshotId,
    pub group: MixerGroupId,
    pub solo: BTreeSet<MixerGroupId>,
    pub duration: usize,
    pub curve: usize,
    pub(super) snapshot_preview: Option<MixerSnapshotId>,
    pub audition: usize,
    pub(super) audition_voice: Option<VoiceId>,
    pub menu: Option<String>,
    pub(super) draft: Option<(DraftTarget, String)>,
    pub(super) reload_confirm: bool,
    pub notice: Option<String>,
    pub leave: Option<MixerLeave>,
    pub focus: Option<String>,
    pub reveal_focus: bool,
    pub focus_order: RefCell<Vec<String>>,
}

impl MixerEditor {
    pub fn load(root: &Path) -> Self {
        let (source, revision) = AudioMixerAsset::load_with_revision(root);
        let legacy = matches!(source, AudioMixerLoadState::Legacy);
        let lock = match &source {
            AudioMixerLoadState::BlockedCorruptFile(error) => Some(WriteLock::Corrupt(error.to_string())),
            AudioMixerLoadState::BlockedNewerSchema { error, .. } => Some(WriteLock::Newer(error.to_string())),
            _ => None,
        };
        let (asset, _) = source.for_runtime();
        Self {
            saved: asset.clone(), selected: asset.default_snapshot, asset, revision, legacy, lock, history: Default::default(), drag: None,
            group: MixerGroupId::MASTER, solo: Default::default(), duration: 2, curve: 0, snapshot_preview: None,
            audition: 0, audition_voice: None, menu: None,
            draft: None, reload_confirm: false, notice: None, leave: None, focus: None, reveal_focus: false, focus_order: Default::default(), reverb_input: Default::default(),
            low_pass_input: Default::default(), compressor_input: Default::default(), echo_input: Default::default(), processing_draft: None, send_input: Default::default(),
        }
    }

    pub(super) fn audition_active(&self, app: &App) -> bool {
        self.audition_voice.and_then(|id| {
            let audio = app.world.get_non_send::<AudioEngine>()?;
            (audio.preview_slot() == Some(id)).then(|| audio.voice_telemetry(id)).flatten()
        }).is_some_and(|voice| voice.state != PlaybackState::Stopped)
    }

    pub(crate) fn stop_audition(&mut self, app: &mut App) {
        let Some(id) = self.audition_voice.take() else { return; };
        if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() && audio.preview_slot() == Some(id) {
            audio.stop_preview();
        }
    }

    pub fn dirty(&self) -> bool { self.asset != self.saved }
    pub fn legacy(&self) -> bool { self.legacy }
    pub fn writable(&self) -> bool { self.lock.is_none() }
    pub fn corrupt(&self) -> bool { matches!(self.lock, Some(WriteLock::Corrupt(_))) }
    pub fn blocked(&self) -> Option<&str> {
        self.lock.as_ref().map(|lock| match lock { WriteLock::Corrupt(text) | WriteLock::Newer(text) | WriteLock::External(text) => text.as_str() })
    }
    pub fn can_undo(&self) -> bool { !self.history.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.history.redo.is_empty() }
    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn history_depths(&self) -> [usize; 2] { [self.history.undo.len(), self.history.redo.len()] }

    pub(super) fn clear_insert_drafts(&mut self) {
        self.compressor_input.clear_draft();
        self.reverb_input.clear_draft();
        self.low_pass_input.clear_draft();
        self.echo_input.clear_draft();
        self.processing_draft = None;
    }

    pub(super) fn focus_control(&mut self, id: &str) {
        self.focus = Some(id.into());
        self.reveal_focus = true;
    }

    pub(super) fn focus_group(&mut self) {
        let selection = if self.focus_order.borrow().iter().any(|id| id.starts_with("MixerSelectGroup_")) { "MixerSelectGroup_" } else { "MixerStripSelect_" };
        self.focus_control(&format!("{selection}{}", self.group.0));
    }

    pub fn save(&mut self, root: &Path) -> Result<(), String> {
        if !self.writable() { return Err("AudioMixer.ron is write-locked".into()); }
        match self.asset.save_if_revision(root, self.revision.as_deref()) {
            Ok(revision) => self.revision = Some(revision),
            Err(error) if error.code == "AudioMixerChangedOnDisk" => {
                let error = "AudioMixer.ron changed on disk. Use Reload from Disk to review the new version.".to_owned();
                self.lock = Some(WriteLock::External(error.clone()));
                self.clear_insert_drafts();
                self.focus_control("MixerReload");
                return Err(error);
            }
            Err(error) => return Err(error.to_string()),
        }
        self.saved = self.asset.clone();
        self.legacy = false;
        Ok(())
    }

    pub fn recover(&mut self, root: &Path) -> Result<(), String> {
        if !self.corrupt() { return Err("Only corrupt mixer files can be reset".into()); }
        let revision = self.revision.as_deref().ok_or("Mixer file could not be read for backup. Reload it before resetting.")?;
        AudioMixerAsset::recover_corrupt(root, revision).map_err(|error| error.to_string())?;
        *self = Self::load(root);
        Ok(())
    }

    pub(super) fn reload(&mut self, root: &Path) -> Result<(), String> {
        let next = Self::load(root);
        if (self.dirty() || self.draft.is_some()) && let Some(error) = next.blocked() {
            let error = format!("Reload failed. Unsaved changes were kept. {error}");
            self.lock = Some(WriteLock::External(error.clone()));
            return Err(error);
        }
        let audition_voice = self.audition_voice;
        *self = next;
        self.audition_voice = audition_voice;
        Ok(())
    }

    pub fn group(&self, id: MixerGroupId) -> Option<&MixerGroupDef> { self.asset.groups.iter().find(|group| group.id == id) }
    pub fn selected_snapshot(&self) -> &MixerSnapshotDef { self.asset.snapshots.iter().find(|snapshot| snapshot.id == self.selected).unwrap_or(&self.asset.snapshots[0]) }

    pub fn path(&self, mut id: MixerGroupId) -> impl Iterator<Item = &MixerGroupDef> {
        std::iter::from_fn(move || {
            let group = self.group(id)?;
            id = group.output.unwrap_or_default();
            Some(group)
        }).take(MAX_MIXER_DEPTH)
    }

    pub fn ordered_groups(&self) -> Vec<(usize, &MixerGroupDef)> {
        fn append<'a>(asset: &'a AudioMixerAsset, group: &'a MixerGroupDef, depth: usize, result: &mut Vec<(usize, &'a MixerGroupDef)>) {
            result.push((depth, group));
            for child in asset.groups.iter().filter(|child| child.output == Some(group.id)) { append(asset, child, depth + 1, result); }
        }
        let mut result = Vec::new();
        if let Some(master) = self.group(MixerGroupId::MASTER) { append(&self.asset, master, 1, &mut result); }
        result
    }

    pub fn values(&self, group: &MixerGroupDef) -> (f32, bool) {
        self.selected_snapshot().overrides.get(&group.id).map_or((group.volume, group.muted), |value| (value.volume, value.muted.unwrap_or(group.muted)))
    }

    pub(super) fn record(&mut self, before: AudioMixerAsset) {
        if before == self.asset { return; }
        self.history.undo.push(before);
        self.history.redo.clear();
    }

    pub fn edit(&mut self, change: impl FnOnce(&mut AudioMixerAsset)) -> Result<bool, String> {
        if !self.writable() { return Ok(false); }
        let mut next = self.asset.clone();
        change(&mut next);
        for group in &mut next.groups {
            if group.insert_order.is_none() { continue; }
            let configured: Vec<_> = group.configured_inserts().collect();
            if self.group(group.id).is_some_and(|old| old.configured_inserts().eq(configured.iter().copied())) { continue; }
            let order = group.insert_order.as_mut().unwrap();
            order.retain(|insert| configured.contains(insert));
            for insert in configured { if !order.contains(&insert) { order.push(insert); } }
        }
        validate_mixer_graph(&next).map_err(|error| error.to_string())?;
        if next == self.asset { return Ok(false); }
        let before = std::mem::replace(&mut self.asset, next);
        self.record(before);
        self.reconcile();
        Ok(true)
    }

    fn reconcile(&mut self) {
        if self.group(self.group).is_none() { self.group = MixerGroupId::MASTER; }
        if !self.asset.snapshots.iter().any(|item| item.id == self.selected) { self.selected = MixerSnapshotId::DEFAULT; }
        self.solo.retain(|id| self.asset.groups.iter().any(|group| group.id == *id));
    }

    pub fn history(&mut self, redo: bool) -> bool {
        let (input, output) = if redo { (&mut self.history.redo, &mut self.history.undo) } else { (&mut self.history.undo, &mut self.history.redo) };
        let Some(next) = input.pop() else { return false; };
        output.push(std::mem::replace(&mut self.asset, next));
        self.reconcile();
        true
    }

    pub fn add_reason(&self, parent: MixerGroupId) -> Option<&'static str> {
        if self.asset.groups.len() >= MAX_MIXER_GROUPS { return Some("Max 64 groups reached"); }
        if self.path(parent).count() >= MAX_MIXER_DEPTH { return Some("Max routing depth (8) reached"); }
        None
    }

    pub fn add_group(&mut self, parent: MixerGroupId) -> Result<bool, String> {
        if let Some(reason) = self.add_reason(parent) { return Err(reason.into()); }
        let id = MixerGroupId::new_v4().map_err(|error| error.to_string())?;
        let name = unique_name("New Group", |name| self.asset.groups.iter().any(|group| group.output == Some(parent) && group.name.eq_ignore_ascii_case(name)));
        let changed = self.edit(|asset| asset.groups.push(MixerGroupDef { id, name, output: Some(parent), volume: 1.0, muted: false, low_pass: None, reverb: None, compressor: None, echo: None, processing: Default::default(), insert_order: None, sends: Vec::new() }))?;
        if changed { self.group = id; }
        Ok(changed)
    }

    pub fn parent_reason(&self, group: MixerGroupId, parent: MixerGroupId) -> Option<&'static str> {
        if self.path(parent).any(|node| node.id == group) { return Some("Cycle"); }
        let depth = self.path(parent).count();
        if self.asset.groups.iter().any(|candidate| {
            self.path(candidate.id).position(|node| node.id == group).is_some_and(|offset| depth + 1 + offset > MAX_MIXER_DEPTH)
        }) { return Some("Exceeds Depth 8"); }
        if let Some(group) = self.group(group) && self.asset.groups.iter().any(|candidate| {
            candidate.id != group.id && candidate.output == Some(parent) && candidate.name.to_lowercase() == group.name.to_lowercase()
        }) { return Some("Duplicate Name"); }
        None
    }

    pub fn reparent(&mut self, group: MixerGroupId, parent: MixerGroupId) -> Result<bool, String> {
        if group == MixerGroupId::MASTER || self.group(parent).is_none() { return Ok(false); }
        if let Some(reason) = self.parent_reason(group, parent) { return Err(reason.into()); }
        self.edit(|asset| { if let Some(def) = asset.groups.iter_mut().find(|item| item.id == group) { def.output = Some(parent); } })
    }

    pub fn delete_group(&mut self, group: MixerGroupId) -> Result<bool, String> {
        if builtin(group) { return Ok(false); }
        let Some(parent) = self.group(group).and_then(|group| group.output) else { return Ok(false); };
        self.edit(|asset| {
            asset.groups.retain(|item| item.id != group);
            for item in &mut asset.groups {
                if item.output == Some(group) { item.output = Some(parent); }
                if item.processing.ducking.is_some_and(|duck| duck.source == group) { item.processing.ducking = None; }
                item.sends.retain(|send| send.target != group);
            }
            for snap in &mut asset.snapshots { snap.overrides.remove(&group); }
        })
    }

    pub fn add_snapshot(&mut self) -> Result<bool, String> {
        if self.asset.snapshots.len() >= MAX_MIXER_SNAPSHOTS { return Ok(false); }
        let id = MixerSnapshotId::new_v4().map_err(|error| error.to_string())?;
        let source = self.selected_snapshot();
        let name = unique_name(if source.id == MixerSnapshotId::DEFAULT { "New Snapshot" } else { &source.name }, |name| self.asset.snapshots.iter().any(|item| item.name.eq_ignore_ascii_case(name)));
        let overrides = source.overrides.clone();
        let changed = self.edit(|asset| asset.snapshots.push(MixerSnapshotDef { id, name, overrides }))?;
        if changed { self.selected = id; }
        Ok(changed)
    }

    pub fn delete_snapshot(&mut self) -> Result<bool, String> {
        let id = self.selected;
        if id == MixerSnapshotId::DEFAULT { return Ok(false); }
        self.edit(|asset| {
            asset.snapshots.retain(|item| item.id != id);
            if asset.default_snapshot == id { asset.default_snapshot = MixerSnapshotId::DEFAULT; }
        })
    }

    pub(super) fn rename(&mut self, target: DraftTarget, name: &str) -> Result<bool, String> {
        let name = name.trim().to_owned();
        self.edit(|asset| match target {
            DraftTarget::SnapshotName(id) if id != MixerSnapshotId::DEFAULT => {
                if let Some(item) = asset.snapshots.iter_mut().find(|item| item.id == id) { item.name = name; }
            }
            DraftTarget::GroupName(id) if !builtin(id) => {
                if let Some(item) = asset.groups.iter_mut().find(|item| item.id == id) { item.name = name; }
            }
            _ => {}
        })
    }

    pub fn clear_override(&mut self, group: MixerGroupId) -> Result<bool, String> {
        let id = self.selected;
        self.edit(|asset| {
            if let Some(item) = asset.snapshots.iter_mut().find(|item| item.id == id) { item.overrides.remove(&group); }
        })
    }

    pub fn set_value(&mut self, id: MixerGroupId, volume: Option<f32>, muted: Option<bool>, app: &mut App, playing: bool) {
        if !playing && !self.writable() { return; }
        if !playing {
            let before = self.drag.is_none().then(|| self.asset.clone());
            let Some(group) = self.asset.groups.iter_mut().find(|group| group.id == id) else { return; };
            if self.selected == MixerSnapshotId::DEFAULT {
                if let Some(volume) = volume { group.volume = volume; }
                if let Some(muted) = muted { group.muted = muted; }
                if let Some(entry) = self.asset.snapshots.iter_mut().find(|snapshot| snapshot.id == MixerSnapshotId::DEFAULT).and_then(|snapshot| snapshot.overrides.get_mut(&id)) {
                    if let Some(volume) = volume { entry.volume = volume; }
                    if muted.is_some() { entry.muted = muted; }
                }
            } else if let Some(snapshot) = self.asset.snapshots.iter_mut().find(|snapshot| snapshot.id == self.selected) {
                let entry = snapshot.overrides.entry(id).or_insert(MixerGroupOverride { volume: group.volume, muted: None });
                if let Some(volume) = volume { entry.volume = volume; }
                if muted.is_some() { entry.muted = muted; }
            }
            if let Some(before) = before { self.record(before); }
        }
        if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
            if let Some(volume) = volume { let _ = audio.set_mixer_group_volume(id, volume, if self.drag.is_some() { 0.005 } else { 0.0 }); }
            if let Some(muted) = muted { let _ = audio.set_mixer_group_muted(id, muted, 0.0); }
        }
    }

    pub fn begin_drag(&mut self, id: MixerGroupId, app: &App, playing: bool) {
        if self.drag.is_some() || !playing && !self.writable() { return; }
        let Some(group) = self.group(id) else { return; };
        let volume = app.world.get_non_send::<AudioEngine>().and_then(|audio| audio.mixer_group_volume(id)).unwrap_or(self.values(group).0);
        self.drag = Some(MixerFaderDragSession { id, volume, original: self.asset.clone() });
    }

    pub fn finish_drag(&mut self, cancel: bool, app: &mut App, playing: bool) -> bool {
        if crate::audio_mixer_compressor::finish_drag(self, app, playing, cancel) { return true; }
        if crate::audio_mixer_echo::finish_drag(self, app, playing, cancel) { return true; }
        if crate::audio_mixer_low_pass::finish_drag(self, app, cancel) { return true; }
        if crate::audio_mixer_reverb::finish_drag(self, app, playing, cancel) { return true; }
        if crate::audio_mixer_panel::sends::finish_drag(self, app, cancel) { return true; }
        let Some(drag) = self.drag.take() else { return false; };
        if cancel {
            self.asset = drag.original;
            if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() { let _ = audio.set_mixer_group_volume(drag.id, drag.volume, 0.0); }
        } else if !playing { self.record(drag.original); }
        true
    }

    pub fn sync(&self, app: &mut App) -> Result<(), String> {
        if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
            audio.apply_mixer_asset(self.asset.clone()).map_err(|err| err.to_string())?;
            audio.transition_to_snapshot(&self.selected_snapshot().id.0.to_string(), 0.0, MixerCurve::LinearAmplitude).map_err(|err| err.to_string())?;
            self.sync_solo(&mut audio);
        }
        Ok(())
    }

    pub fn sync_solo(&self, audio: &mut AudioEngine) {
        for group in &self.asset.groups { let _ = audio.set_mixer_group_solo(group.id, self.solo.contains(&group.id)); }
    }
}

pub(crate) enum MixerLeave {
    Tab(String, usize),
    Workspace,
    Floating(u64),
}

pub(crate) fn request_leave(state: &mut crate::state::EditorState, app: &mut App, action: MixerLeave) -> bool {
    state.mixer.finish_drag(true, app, state.is_playing);
    if !state.mixer.dirty() && state.mixer.draft.is_none() { return false; }
    crate::scene_leave::close_transient_menus(state);
    state.mixer.leave = Some(action);
    state.mixer.notice = None;
    state.active_modal = crate::state::ActiveModal::AudioMixerLeave;
    true
}

fn unique_name(base: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(base) { return base.into(); }
    (2..).map(|index| format!("{base} {index}")).find(|name| !exists(name)).unwrap()
}

pub(crate) fn builtin(id: MixerGroupId) -> bool {
    [MixerGroupId::MASTER, MixerGroupId::MUSIC, MixerGroupId::SFX, MixerGroupId::UI].contains(&id)
}

pub(crate) fn group_id(key: &str) -> Option<MixerGroupId> { key.parse().ok().map(MixerGroupId) }
pub(crate) fn snapshot_id(key: &str) -> Option<MixerSnapshotId> { key.parse().ok().map(MixerSnapshotId) }

pub(crate) fn open(state: &mut crate::state::EditorState) {
    state.open_dock_panel(PANEL, "Audio Mixer", &["profiler", "console", "project"]);
    state.focus_panel = crate::state::FocusPanel::AudioMixer;
}
