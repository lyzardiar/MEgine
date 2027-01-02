use crate::{
    AudioBus, AudioError, BusState, MixerCurve, MixerCompressorDef, MixerEchoDef, MixerGroupId, MixerLowPassDef, MixerReverbDef,
    headless_backend::{HeadlessAudioBackend, MIX_BLOCK},
    mixer_snapshot::{GroupCommand, LinearGainEffect, MixBatch, RenderControl, RenderMix, snapshot_states},
    voice_routing::{RouteSound, VoicePcm, VoiceRouting},
};
use kira::{AudioManager, AudioManagerSettings, Capacities, backend::{Backend, cpal::CpalBackend}, command::{CommandWriter, command_writer_and_reader}, track::{MainTrackBuilder, TrackBuilder, TrackHandle}};
use me_project::audio_mixer::{AudioMixerAsset, MAX_MIXER_GROUPS};
use std::{collections::{BTreeMap, BTreeSet}, sync::{Arc, Mutex, MutexGuard, PoisonError, atomic::Ordering::Relaxed}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioDeviceStatus { Hardware, Headless, NoDevice, DeviceLost }

impl AudioDeviceStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hardware => "Audio Device",
            Self::Headless => "Mock 48kHz",
            Self::NoDevice => "Mock 48kHz (No Device)",
            Self::DeviceLost => "Mock 48kHz (Device Lost)",
        }
    }
}

impl From<AudioBus> for MixerGroupId {
    fn from(bus: AudioBus) -> Self {
        match bus { AudioBus::Master => Self::MASTER, AudioBus::Music => Self::MUSIC, AudioBus::Sfx => Self::SFX, AudioBus::Ui => Self::UI }
    }
}

enum Output {
    Hardware(Box<AudioManager<CpalBackend>>),
    Headless(Box<AudioManager<HeadlessAudioBackend>>),
}

// CPAL starts the replacement immediately and retires the old stream asynchronously.
#[derive(Default)]
pub(crate) struct RenderGate(Mutex<RenderState>);

#[derive(Default, PartialEq, Eq)]
pub(crate) enum RenderState { #[default] Inactive, Ready, Running }

impl RenderGate {
    pub fn enter(&self) -> Option<MutexGuard<'_, RenderState>> { self.0.try_lock().ok().filter(|state| **state != RenderState::Inactive) }

    pub fn enter_rendering(&self) -> Option<MutexGuard<'_, RenderState>> { self.enter().filter(|state| **state == RenderState::Running) }

    pub fn start_callback(&self) -> Option<MutexGuard<'_, RenderState>> {
        let mut state = self.enter()?;
        *state = RenderState::Running;
        Some(state)
    }

    fn set_state(&self, state: RenderState) { *self.0.lock().unwrap_or_else(PoisonError::into_inner) = state; }
}

pub(crate) struct Mixer {
    scene: TrackHandle,
    tracks: BTreeMap<MixerGroupId, TrackHandle>,
    output: Output,
    pub asset: AudioMixerAsset,
    pub status: AudioDeviceStatus,
    pub snapshot: usize,
    pub snapshot_from: Option<String>,
    pub solo: BTreeSet<MixerGroupId>,
    pub render_gate: Arc<RenderGate>,
    render: Arc<Mutex<RenderMix>>,
    control: Arc<RenderControl>,
    slots: BTreeMap<MixerGroupId, usize>,
    writer: CommandWriter<MixBatch>,
    commands: MixBatch,
    dirty: bool,
    serial: u64,
}

fn settings<B: Backend>(backend_settings: B::Settings, effect: LinearGainEffect) -> AudioManagerSettings<B> {
    AudioManagerSettings {
        backend_settings,
        internal_buffer_size: MIX_BLOCK,
        main_track_builder: MainTrackBuilder::new().sound_capacity(64).with_effect(effect),
        capacities: Capacities { sub_track_capacity: 128, ..Default::default() },
    }
}

fn tracks<B: Backend>(
    manager: &mut AudioManager<B>, asset: &AudioMixerAsset, slots: &BTreeMap<MixerGroupId, usize>, gate: &Arc<RenderGate>, render: &Arc<Mutex<RenderMix>>, control: &Arc<RenderControl>, commands: &MixBatch,
) -> Result<(TrackHandle, BTreeMap<MixerGroupId, TrackHandle>), String> {
    for group in &asset.groups {
        let slot = *slots.get(&group.id).ok_or_else(|| format!("missing mixer group slot for {:?}", group.id))?;
        if slot >= commands.len() {
            return Err(format!("mixer group slot {slot} out of bounds for {:?}", group.id));
        }
        if group.sends.len() > me_project::audio_mixer::MAX_MIXER_SENDS_PER_GROUP {
            return Err(format!("mixer group {:?} exceeds send limit", group.id));
        }
        if let Some(parent) = group.output && !slots.contains_key(&parent) {
            return Err(format!("missing mixer parent slot for {parent:?}"));
        }
        let mut cursor = group.output;
        let mut hops = 0usize;
        while let Some(parent) = cursor {
            if parent == group.id || hops >= asset.groups.len() {
                return Err(format!("cycle detected in mixer group output chain at {:?}", group.id));
            }
            hops += 1;
            let parent_slot = *slots.get(&parent).ok_or_else(|| format!("missing mixer parent slot for {parent:?}"))?;
            cursor = asset.groups.get(parent_slot).and_then(|g| g.output);
        }
        for send in &group.sends {
            if !slots.contains_key(&send.target) {
                return Err(format!("missing mixer send target slot for {:?}", send.target));
            }
        }
        if let Some(duck) = group.processing.ducking && !slots.contains_key(&duck.source) {
            return Err(format!("missing mixer ducking source slot for {:?}", duck.source));
        }
    }
    let mut tracks = BTreeMap::<_, TrackHandle>::new();
    let (ordered, send_delays) = crate::mixer_sends::build_track_order(asset, slots);
    for id in ordered.into_iter().filter(|id| *id != MixerGroupId::MASTER) {
        let slot = *slots.get(&id).ok_or_else(|| format!("missing mixer group slot for {id:?}"))?;
        let group = asset.groups.get(slot).ok_or_else(|| format!("missing mixer group at slot {slot}"))?;
        let Some(parent) = group.output else { continue; };
        let cmd = commands.get(slot).ok_or_else(|| format!("mixer command slot {slot} out of bounds"))?;
        let children = asset.groups.iter().filter(|g| g.output == Some(id)).count();
        let low_pass = group.low_pass.map(|target| (target, cmd.low_pass.map_or(0, |(serial, _)| serial)));
        let reverb = group.reverb.map(|target| (target, cmd.reverb.map_or(0, |(serial, _)| serial)));
        let echo = group.echo.map(|target| (target, cmd.echo.map_or(0, |(serial, _)| serial)));
        let compressor = group.compressor.map(|target| (target, cmd.compressor.map_or(0, |(serial, _)| serial)));
        let mut sends = Vec::with_capacity(group.sends.len());
        for (idx, send) in group.sends.iter().enumerate() {
            let target_slot = *slots.get(&send.target)
                .ok_or_else(|| format!("missing mixer send target slot for {:?}", send.target))?;
            let delay = send_delays.get(slot).and_then(|row| row.get(idx)).copied().unwrap_or(0);
            sends.push((target_slot, send.pre_fader, delay, send.level));
        }
        let duck_source = match group.processing.ducking {
            Some(duck) => Some(*slots.get(&duck.source)
                .ok_or_else(|| format!("missing mixer ducking source slot for {:?}", duck.source))?),
            None => None,
        };
        let builder = TrackBuilder::new().sound_capacity(128).sub_track_capacity(children)
            .with_effect(LinearGainEffect {
                gate: gate.clone(), render: render.clone(), control: control.clone(), index: Some(slot), scene_gate: parent == MixerGroupId::MASTER,
                reader: None, low_pass, reverb, compressor, echo, processing: group.processing,
                insert_order: group.ordered_inserts(),
                duck_source,
                sends,
            });
        let track = if parent == MixerGroupId::MASTER {
            manager.add_sub_track(builder)
        } else if let Some(parent_track) = tracks.get_mut(&parent) {
            parent_track.add_sub_track(builder)
        } else {
            continue;
        };
        tracks.insert(id, track.map_err(|e| format!("failed to add mixer track for {id:?}: {e}"))?);
    }
    // Master-direct scene voices sum after the built-in buses, as in the
    // legacy mixer. The main track also receives previews, outside the scene gate.
    let scene = manager.add_sub_track(TrackBuilder::new().sound_capacity(128).sub_track_capacity(0)
        .with_effect(LinearGainEffect { gate: gate.clone(), render: render.clone(), control: control.clone(), index: None, scene_gate: true, reader: None, low_pass: None, reverb: None, compressor: None, echo: None, processing: Default::default(), insert_order: Vec::new(), duck_source: None, sends: Vec::new() }))
        .map_err(|e| format!("failed to add master scene track: {e}"))?;
    Ok((scene, tracks))
}

impl Mixer {
    pub fn new(status: AudioDeviceStatus, asset: AudioMixerAsset, editor_mute: bool, resume: Option<&Self>) -> Result<Self, String> {
        let slots: BTreeMap<_, _> = asset.groups.iter().enumerate().map(|(index, group)| (group.id, index)).collect();
        let master_slot = *slots.get(&MixerGroupId::MASTER).ok_or_else(|| "missing Master mixer group".to_string())?;
        let snapshot = resume.map_or_else(|| asset.snapshots.iter().position(|snapshot| snapshot.id == asset.default_snapshot).unwrap_or(0), |old| old.snapshot);
        let states = snapshot_states(&asset, snapshot);
        let render_gate = Arc::new(RenderGate::default());
        let render = resume.map_or_else(|| RenderMix::new(&states, &asset), |old| old.render.clone());
        let control = resume.map_or_else(|| RenderControl::new(&states, editor_mute), |old| old.control.clone());
        let (writer, reader) = command_writer_and_reader();
        let commands = resume.map_or([GroupCommand::default(); MAX_MIXER_GROUPS], |old| old.commands);
        let effect = LinearGainEffect { gate: render_gate.clone(), render: render.clone(), control: control.clone(), index: Some(master_slot), scene_gate: false, reader: Some(reader), low_pass: None, reverb: None, compressor: None, echo: None, processing: Default::default(), insert_order: Vec::new(), duck_source: None, sends: Vec::new() };
        let (scene, tracks, output) = if status == AudioDeviceStatus::Hardware {
            let mut manager = Box::new(AudioManager::<CpalBackend>::new(settings(Default::default(), effect)).map_err(|e| e.to_string())?);
            let (scene, tracks) = tracks(&mut manager, &asset, &slots, &render_gate, &render, &control, &commands)?;
            (scene, tracks, Output::Hardware(manager))
        } else {
            let Ok(manager) = AudioManager::<HeadlessAudioBackend>::new(settings((), effect));
            let mut manager = Box::new(manager);
            let (scene, tracks) = tracks(&mut manager, &asset, &slots, &render_gate, &render, &control, &commands)?;
            (scene, tracks, Output::Headless(manager))
        };
        Ok(Self {
            scene, tracks, output, asset, status, snapshot, render_gate, render, control, slots, writer,
            snapshot_from: resume.and_then(|old| old.snapshot_from.clone()),
            solo: resume.map_or_else(BTreeSet::new, |old| old.solo.clone()),
            commands,
            serial: resume.map_or(0, |old| old.serial), dirty: true,
        })
    }

    pub fn same_render_state(&self, other: &Self) -> bool { Arc::ptr_eq(&self.control, &other.control) }

    pub fn retire_renderer(&self) {
        self.render_gate.set_state(RenderState::Inactive);
        // Discard any partial block cached at the previous device's frame size.
        self.control.clear_insert_history();
        self.control.clock.fetch_add(1, Relaxed);
    }

    pub fn activate_renderer(&mut self) {
        self.flush();
        // The master effect enables processing when it latches this command batch.
        self.render_gate.set_state(RenderState::Ready);
    }

    pub fn slot(&self, id: MixerGroupId) -> Option<usize> { self.slots.get(&id).copied() }

    pub fn group_state(&self, id: MixerGroupId) -> Option<BusState> {
        let slot = self.slot(id)?;
        let render = &self.control;
        let current = render.meter(slot);
        let cmd = self.commands[slot];
        if render.applied(slot) == cmd.serial { return Some(current); }
        let instant = cmd.snapshot_frames.max(cmd.volume_frames).max(cmd.mute_frames) == 0;
        Some(if instant { BusState { volume: cmd.volume.unwrap_or(current.volume), muted: cmd.muted.unwrap_or(current.muted) } } else { current })
    }

    pub fn group_target(&self, id: MixerGroupId) -> Option<BusState> {
        let slot = self.slot(id)?;
        let render = &self.control;
        let current = render.meter(slot);
        let cmd = self.commands[slot];
        Some(BusState { volume: cmd.volume.unwrap_or(current.volume), muted: cmd.muted.unwrap_or(current.muted) })
    }

    pub fn transitioning(&self) -> bool {
        let render = &self.control;
        self.commands.iter().enumerate().any(|(slot, cmd)| {
            if render.applied(slot) == cmd.serial { render.transitioning(slot) } else { cmd.snapshot && cmd.snapshot_frames != 0 }
        })
    }

    pub fn snapshot_progress(&self) -> Option<(f32, MixerCurve)> {
        self.commands.iter().enumerate().find_map(|(slot, cmd)| {
            if !cmd.snapshot || cmd.snapshot_frames == 0 { return None; }
            let progress = if self.control.applied(slot) == cmd.serial { self.control.snapshot_progress(slot) } else { 0.0 };
            (progress < 1.0).then_some((progress, cmd.curve))
        })
    }

    pub fn group_live_gain(&self, id: MixerGroupId) -> Option<f32> {
        let slot = self.slot(id)?;
        let cmd = self.commands[slot];
        if self.control.applied(slot) != cmd.serial && cmd.snapshot_frames.max(cmd.volume_frames).max(cmd.mute_frames) == 0 {
            return self.group_state(id).map(|state| if state.muted { 0.0 } else { state.volume });
        }
        Some(self.control.gain(slot))
    }

    fn next_serial(&mut self) -> u64 { self.serial += 1; self.dirty = true; self.serial }

    pub fn set_group(&mut self, id: MixerGroupId, volume: Option<f32>, muted: Option<bool>, frames: u64) -> Result<(), AudioError> {
        let slot = self.slot(id).ok_or(AudioError::MixerGroupNotFound(id))?;
        let old = self.commands[slot];
        let outstanding = self.control.applied(slot) != old.serial;
        let mut cmd = if outstanding { old } else { GroupCommand { low_pass: old.low_pass, reverb: old.reverb, compressor: old.compressor, echo: old.echo, send_levels: old.send_levels, ..Default::default() } };
        if cmd.snapshot {
            cmd.volume_frames = frames;
            cmd.mute_frames = frames;
        }
        cmd.snapshot = false;
        cmd.snapshot_frames = 0;
        cmd.curve = MixerCurve::default();
        if volume.is_some() { cmd.volume = volume; cmd.volume_frames = frames; }
        if muted.is_some() { cmd.muted = muted; cmd.mute_frames = frames; }
        cmd.serial = self.next_serial();
        self.commands[slot] = cmd;
        Ok(())
    }

    pub fn queue_snapshot(&mut self, frames: u64, curve: MixerCurve) {
        self.queue_states(snapshot_states(&self.asset, self.snapshot), frames, curve);
    }

    pub fn queue_states(&mut self, states: [BusState; MAX_MIXER_GROUPS], frames: u64, curve: MixerCurve) {
        let serial = self.next_serial();
        for (slot, state) in states.into_iter().take(self.slots.len()).enumerate() {
            let GroupCommand { low_pass, reverb, compressor, echo, send_levels, .. } = self.commands[slot];
            self.commands[slot] = GroupCommand { serial, volume: Some(state.volume), muted: Some(state.muted), snapshot_frames: frames, curve, snapshot: true, low_pass, reverb, compressor, echo, send_levels, ..Default::default() };
        }
    }

    pub fn queue_low_pass(&mut self, slot: usize, low_pass: MixerLowPassDef) {
        let serial = self.next_serial();
        self.commands[slot].low_pass = Some((serial, low_pass));
        self.asset.groups[slot].low_pass = Some(low_pass);
    }

    pub fn queue_reverb(&mut self, slot: usize, reverb: MixerReverbDef) {
        let serial = self.next_serial();
        self.commands[slot].reverb = Some((serial, reverb));
        self.asset.groups[slot].reverb = Some(reverb);
    }

    pub fn queue_compressor(&mut self, slot: usize, compressor: MixerCompressorDef) {
        let serial = self.next_serial();
        self.commands[slot].compressor = Some((serial, compressor));
        self.asset.groups[slot].compressor = Some(compressor);
    }

    pub fn queue_echo(&mut self, slot: usize, echo: MixerEchoDef) {
        let serial = self.next_serial();
        self.commands[slot].echo = Some((serial, echo));
        self.asset.groups[slot].echo = Some(echo);
    }

    pub fn queue_send_level(&mut self, slot: usize, send_index: usize, level: f32) {
        let serial = self.next_serial();
        let mut levels = self.commands[slot].send_levels.map_or_else(
            || {
                let mut arr = [0.0; me_project::audio_mixer::MAX_MIXER_SENDS_PER_GROUP];
                for (idx, send) in self.asset.groups[slot].sends.iter().enumerate() { arr[idx] = send.level; }
                arr
            },
            |(_, arr)| arr,
        );
        levels[send_index] = level;
        self.commands[slot].send_levels = Some((serial, levels));
        self.asset.groups[slot].sends[send_index].level = level;
    }

    pub fn author_states(&self) -> [BusState; MAX_MIXER_GROUPS] {
        let mut states = [BusState::default(); MAX_MIXER_GROUPS];
        for (&id, &slot) in &self.slots {
            if let Some(state) = self.group_target(id) {
                states[slot] = state;
            }
        }
        states
    }

    pub fn set_solo(&mut self, id: MixerGroupId, solo: bool) -> Result<(), AudioError> {
        if self.slot(id).is_none() { return Err(AudioError::MixerGroupNotFound(id)); }
        if id != MixerGroupId::MASTER {
            if solo { self.solo.insert(id); } else { self.solo.remove(&id); }
            self.apply_solo();
        }
        Ok(())
    }

    pub fn apply_solo(&self) {
        let mask = if self.solo.is_empty() { u64::MAX } else {
            self.asset.groups.iter().enumerate().fold(0, |mask, (slot, group)| {
                let mut cursor = Some(group.id);
                while let Some(id) = cursor {
                    if self.solo.contains(&id) { return mask | (1 << slot); }
                    cursor = self.asset.groups[self.slots[&id]].output;
                }
                mask
            })
        };
        self.control.solo_mask.store(mask, Relaxed);
    }

    pub fn clear_steps(&self) { self.control.clear_steps(); }
    pub fn clear_insert_history(&self) { self.control.clear_insert_history(); }
    pub fn end_insert_session(&self) { self.control.end_insert_session(); }

    pub fn mute_scene(&self, muted: bool) { self.control.editor_mute.store(muted, Relaxed); }
    pub fn set_paused(&self, paused: bool) { self.control.set_paused(paused); }
    pub fn request_step(&self, frames: u64) { self.control.request_step(frames); }

    pub fn routing(&self, pcm: VoicePcm, slot: usize, preview: bool) -> Arc<VoiceRouting> {
        VoiceRouting::new(self.control.clone(), pcm, slot, preview)
    }

    pub fn play(&mut self, id: MixerGroupId, preview: bool, sound: RouteSound) -> Result<(), AudioError> {
        let result = if preview {
            match &mut self.output {
                Output::Hardware(manager) => manager.play(sound),
                Output::Headless(manager) => manager.play(sound),
            }
        } else if id == MixerGroupId::MASTER {
            self.scene.play(sound)
        } else {
            self.tracks.get_mut(&id).ok_or(AudioError::MixerGroupNotFound(id))?.play(sound)
        };
        result.map_err(|_| AudioError::BackendCommandOverflow { operation: "play" })
    }

    pub fn poll_error(&mut self) -> Option<String> {
        match &mut self.output {
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            Output::Hardware(manager) => manager.backend_mut().pop_error().map(|error| error.to_string()),
            #[cfg(target_os = "android")]
            Output::Hardware(manager) => {
                while let Some(error) = manager.backend_mut().pop_error() {
                    if error.kind() == kira::backend::cpal::cpal::ErrorKind::Xrun {
                        tracing::warn!(%error, "Audio output underrun or overrun; keeping the current stream");
                        continue;
                    }
                    return Some(error.to_string());
                }
                None
            }
            #[cfg(target_arch = "wasm32")]
            Output::Hardware(_) => None,
            Output::Headless(_) => None,
        }
    }

    pub fn headless(&mut self) -> Option<&mut HeadlessAudioBackend> {
        if let Output::Headless(manager) = &mut self.output { Some(manager.backend_mut()) } else { None }
    }

    pub fn flush(&mut self) {
        if std::mem::take(&mut self.dirty) { self.writer.write(self.commands); }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn render_callback(backend: &mut HeadlessAudioBackend, frames: usize) {
        backend.start_tick();
        backend.render(frames, None);
    }

    #[test]
    fn overlapping_device_callbacks_defer_commands_until_handoff() {
        let mut old = Mixer::new(AudioDeviceStatus::Headless, AudioMixerAsset::builtin_default(), false, None).unwrap();
        old.activate_renderer();
        old.headless().unwrap().start_tick();
        let group = MixerGroupId::SFX;
        let slot = old.slot(group).unwrap();
        old.set_group(group, Some(0.25), None, MIX_BLOCK as u64).unwrap();
        old.flush();
        let mut replacement = Mixer::new(AudioDeviceStatus::DeviceLost, old.asset.clone(), false, Some(&old)).unwrap();
        replacement.flush();

        {
            let _old_callback = old.render_gate.enter_rendering().unwrap();
            let _old_mix = old.render.lock().unwrap();
            let backend = replacement.headless().unwrap();
            std::thread::scope(|thread| thread.spawn(move || render_callback(backend, 32)).join().unwrap());
        }
        render_callback(replacement.headless().unwrap(), 32);
        assert_eq!(old.control.clock.load(Relaxed), 0);
        assert_eq!(old.control.applied(slot), 0);

        old.retire_renderer();
        replacement.activate_renderer();
        let handoff_clock = old.control.clock.load(Relaxed);
        render_callback(old.headless().unwrap(), MIX_BLOCK);
        replacement.headless().unwrap().render(32, None);
        assert_eq!(old.control.clock.load(Relaxed), handoff_clock);
        assert_eq!(old.control.applied(slot), 0);

        render_callback(replacement.headless().unwrap(), MIX_BLOCK / 2);
        assert_eq!(old.control.applied(slot), replacement.commands[slot].serial);
        assert_eq!(old.control.clock.load(Relaxed), handoff_clock + MIX_BLOCK as u64 / 2);
        assert_eq!(replacement.group_state(group).unwrap().volume, 0.625);
        render_callback(replacement.headless().unwrap(), MIX_BLOCK / 2);
        assert_eq!(replacement.group_state(group).unwrap().volume, 0.25);
    }
}
