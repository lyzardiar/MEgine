use crate::{
    AudioBus, AudioDeviceStatus, AudioEngine, AudioError, AudioSessionMode, AudioSource, AudioListener, BusState, BusTelemetry,
    ListenerCandidate, ListenerFrame, MixerGroupId, PlaybackState, VoiceParams,
    mixer_graph::Mixer, mixer_snapshot::duration_frames, resolve_active_listener, sanitize_gain,
};
use me_app::{App, Plugin, Stage, Time};
use me_base::Vec3;
use me_ecs::{Entity, HierarchyOrder, IntoScheduleConfigs, NonSendMut, Query, Res, Resource, SceneHierarchy, SceneRecordId, World, WorldTransform, bevy_ecs};

/// Keeps scene voice synchronization active while a headless host renders exact frame ranges.
#[derive(Resource)]
pub struct ExternalHeadlessAudioClock;

#[derive(Clone, Debug, PartialEq)]
pub struct ListenerTelemetry {
    pub active: Option<Entity>,
    pub position: Vec3,
    pub right: Vec3,
    pub conflicts: Vec<Entity>,
    pub active_record_id: Option<u64>,
    pub tier: Option<u8>,
    /// Winner followed by the other listeners in the winning tier, when there is a conflict.
    pub conflict_record_ids: Vec<u64>,
}

impl Default for ListenerTelemetry {
    fn default() -> Self { Self { active: None, position: Vec3::ZERO, right: Vec3::X, conflicts: Vec::new(), active_record_id: None, tier: None, conflict_record_ids: Vec::new() } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioVoiceCommand { Stop, Play, Pause, Resume, Seek(u64) }

impl AudioEngine {
    pub fn device_status(&self) -> AudioDeviceStatus { self.mixer.status }
    pub fn is_headless(&self) -> bool { self.device_status() != AudioDeviceStatus::Hardware }

    pub fn simulate_device_loss(&mut self) { self.device_loss = true; }

    fn build_headless_fallback(&self, status: AudioDeviceStatus) -> Option<Mixer> {
        match Mixer::new(status, self.mixer.asset.clone(), self.editor_mute, Some(&self.mixer)) {
            Ok(mixer) => Some(mixer),
            Err(reason) => {
                tracing::error!(%reason, ?status, "Failed to rebuild headless mixer with active asset; falling back to built-in default");
                match Mixer::new(status, me_project::audio_mixer::AudioMixerAsset::builtin_default(), self.editor_mute, None) {
                    Ok(mixer) => {
                        mixer.set_paused(self.session_paused && !self.session_stepping);
                        Some(mixer)
                    }
                    Err(fallback_error) => {
                        tracing::error!(%fallback_error, ?status, "Failed to build fallback default headless mixer; keeping current mixer");
                        None
                    }
                }
            }
        }
    }

    pub fn poll_audio_device(&mut self) -> bool {
        let error = self.mixer.poll_error();
        let simulated = std::mem::take(&mut self.device_loss);
        if (error.is_none() && !simulated) || self.device_status() == AudioDeviceStatus::DeviceLost { return false; }
        tracing::warn!(?error, "Audio output device lost; switched to 48 kHz headless audio at current playback cursors");
        let Some(mixer) = self.build_headless_fallback(AudioDeviceStatus::DeviceLost) else {
            return false;
        };
        self.switch_mixer(mixer);
        self.totals.device_fallback_count += 1;
        true
    }

    pub fn retry_audio_device(&mut self) -> Result<(), AudioError> {
        if !self.is_headless() { return Ok(()); }
        self.totals.device_retry_count += 1;
        let mixer = Mixer::new(AudioDeviceStatus::Hardware, self.mixer.asset.clone(), self.editor_mute, Some(&self.mixer)).map_err(AudioError::PlayFailed)?;
        self.switch_mixer(mixer);
        self.start_audio_worker_if_needed()
    }

    pub fn simulate_device_retry_failure(&mut self, reason: impl ToString) -> Result<(), AudioError> {
        if !self.is_headless() { return Ok(()); }
        self.totals.device_retry_count += 1;
        Err(AudioError::PlayFailed(reason.to_string()))
    }

    pub(crate) fn start_audio_worker_if_needed(&mut self) -> Result<(), AudioError> {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.is_headless() && let Err(error) = self.streams.start_worker() {
            if let Some(mixer) = self.build_headless_fallback(AudioDeviceStatus::NoDevice) {
                self.switch_mixer(mixer);
                self.totals.device_fallback_count += 1;
            }
            return Err(AudioError::PlayFailed(error.to_string()));
        }
        Ok(())
    }

    pub fn set_bus_state(&mut self, bus: AudioBus, mut state: BusState) {
        state.volume = sanitize_gain(state.volume);
        if self.bus_state(bus) != state {
            self.mixer.set_group(bus.into(), Some(state.volume), Some(state.muted), 240).expect("built-in mixer group");
        }
    }

    pub fn bus_state(&self, bus: AudioBus) -> BusState { self.mixer.group_target(bus.into()).expect("built-in mixer group") }

    pub fn bus_telemetry(&self, bus: AudioBus) -> BusTelemetry {
        let state = self.bus_state(bus);
        let editor_muted = bus == AudioBus::Master && self.editor_mute;
        let active_voices = self.voices.values().filter(|voice| voice.state() != PlaybackState::Stopped && (bus == AudioBus::Master || voice.bus() == bus)).count();
        BusTelemetry { bus, state, active_voices, editor_muted, effective_gain: if editor_muted { 0.0 } else { state.effective_gain() } }
    }

    pub fn set_editor_mute(&mut self, mute: bool) {
        if self.editor_mute != mute {
            self.editor_mute = mute;
            self.mixer.mute_scene(mute);
        }
    }

    pub fn editor_mute(&self) -> bool { self.editor_mute }
    pub fn session_mode(&self) -> AudioSessionMode { self.session }
    pub fn session_paused(&self) -> bool { self.session_paused }
    pub fn listener_telemetry(&self) -> &ListenerTelemetry { &self.listener }

    /// Replace the active 3D reverb zones evaluated against the listener position.
    pub fn set_reverb_zones(&mut self, zones: Vec<crate::reverb_zone::AudioReverbZoneDef>) -> Result<(), AudioError> {
        for zone in &zones { zone.validate()?; }
        self.reverb_zones = zones;
        self.refresh_reverb_zone();
        Ok(())
    }

    pub fn clear_reverb_zones(&mut self) {
        self.reverb_zones.clear();
        self.refresh_reverb_zone();
    }

    pub fn reverb_zones(&self) -> &[crate::reverb_zone::AudioReverbZoneDef] { &self.reverb_zones }

    /// Designate a mixer group whose existing reverb insert tracks the resolved spatial reverb zone.
    pub fn set_reverb_zone_target_group(&mut self, group: Option<MixerGroupId>) -> Result<(), AudioError> {
        if let Some(id) = group && self.mixer.slot(id).is_none() {
            return Err(AudioError::MixerGroupNotFound(id));
        }
        self.reverb_zone_target = group;
        self.refresh_reverb_zone();
        Ok(())
    }

    pub fn reverb_zone_target_group(&self) -> Option<MixerGroupId> { self.reverb_zone_target }

    pub fn effective_reverb_zone(&self) -> crate::reverb_zone::ResolvedReverbZone { self.effective_reverb }

    pub(crate) fn refresh_reverb_zone(&mut self) {
        let pos = self.listener.position;
        self.effective_reverb = crate::reverb_zone::evaluate_reverb_zones([pos.x, pos.y, pos.z], &self.reverb_zones);
        let Some(target_id) = self.reverb_zone_target else { return; };
        let Some(slot) = self.mixer.slot(target_id) else { return; };
        let Some(current) = self.mixer.asset.groups[slot].reverb else { return; };
        let next = self.effective_reverb.as_mixer_reverb(current.bypass);
        if current != next {
            self.mixer.queue_reverb(slot, next);
        }
    }

    /// Legacy identity override for hosts without scene record components.
    pub fn set_listener_record_id(&mut self, entity: Entity, record_id: u64) { self.record_ids.insert(entity, record_id); }

    pub fn begin_play_session(&mut self) {
        self.backup_author_mixer();
        self.stop_preview();
        self.reset_mixer_for_scene(Some(self.mixer.asset.default_snapshot)).expect("validated startup snapshot");
        self.mixer.set_paused(false);
        self.session = AudioSessionMode::Play;
        self.warned_listeners.clear();
        self.warned_no_listener = false;
        self.session_paused = false;
        self.session_stepping = false;
    }

    pub fn end_play_session(&mut self) {
        self.stop_all_voices();
        self.awake.clear();
        self.commands.clear();
        self.mixer.end_insert_session();
        self.session_paused = false;
        self.session_stepping = false;
        self.restore_author_mixer();
        self.mixer.set_paused(false);
        self.session = AudioSessionMode::Edit;
        self.warned_listeners.clear();
        self.warned_no_listener = false;
    }

    pub fn pause_session(&mut self) {
        if self.session != AudioSessionMode::Play || self.session_paused { return; }
        self.session_paused = true;
        self.mixer.set_paused(true);
        for voice in self.voices.values_mut().filter(|voice| !voice.preview() && voice.state() == PlaybackState::Playing) {
            voice.set_session_suspended(true);
            voice.pause(&self.listener);
        }
    }

    pub fn resume_session(&mut self) {
        if !self.session_paused { return; }
        self.session_paused = false;
        self.session_stepping = false;
        self.mixer.set_paused(false);
        for voice in self.voices.values_mut().filter(|voice| voice.paused_by_editor_session) {
            voice.set_session_suspended(false);
            voice.resume();
        }
    }

    /// Brackets a host-driven app fixed step while the session remains paused.
    pub fn begin_session_step(&mut self) {
        if !self.session_paused || self.session_stepping { return; }
        self.session_stepping = true;
        if !self.is_headless() { return; }
        self.mixer.set_paused(false);
        for voice in self.voices.values().filter(|voice| voice.paused_by_editor_session) { voice.resume(); }
    }

    pub fn finish_session_step(&mut self) {
        if !self.session_stepping { return; }
        self.session_stepping = false;
        self.mixer.set_paused(true);
        for voice in self.voices.values_mut().filter(|voice| !voice.preview() && voice.state() == PlaybackState::Playing) {
            voice.set_session_suspended(true);
            voice.pause(&self.listener);
        }
    }

    pub fn step_session(&mut self, fixed_seconds: f64) -> u64 {
        if !self.session_paused || self.session_stepping { return 0; }
        self.begin_session_step();
        let frames = self.advance_audio_tick(fixed_seconds);
        self.finish_session_step();
        frames
    }

    fn advance_audio_tick(&mut self, seconds: f64) -> u64 {
        if self.is_headless() { return self.advance_mock(seconds); }
        if !self.session_stepping { return 0; }
        let frames = duration_frames(seconds);
        if frames > 0 {
            self.streams.pump_for_session_step();
            self.mixer.flush();
            self.mixer.request_step(frames);
        }
        frames
    }

    /// Submit a command for the next scene sync, in submission order for this entity.
    pub fn queue_entity_voice(&mut self, entity: Entity, command: AudioVoiceCommand) {
        self.commands.entry(entity).or_default().push(command);
    }
}

pub fn begin_play_session(world: &mut World) {
    if let Some(mut audio) = world.get_non_send_mut::<AudioEngine>() { audio.begin_play_session(); }
}

pub fn end_play_session(world: &mut World) {
    if let Some(mut audio) = world.get_non_send_mut::<AudioEngine>() { audio.end_play_session(); }
}

pub fn stop_all_scene_voices(world: &mut World) {
    if let Some(mut audio) = world.get_non_send_mut::<AudioEngine>() {
        audio.stop_preview();
        audio.stop_all_scene_voices();
        audio.record_ids.clear();
        audio.listener = Default::default();
        audio.warned_listeners.clear();
        audio.warned_no_listener = false;
    }
}

fn update_listener(audio: &mut AudioEngine, listener: &ListenerTelemetry) {
    if listener.active.is_some() { audio.warned_no_listener = false; }
    if !listener.conflict_record_ids.is_empty() && audio.listener.conflict_record_ids != listener.conflict_record_ids {
        const MAX_WARNED_LISTENERS: usize = 64;
        let mut key = listener.conflict_record_ids.clone();
        key.sort_unstable();
        if audio.warned_listeners.len() < MAX_WARNED_LISTENERS && audio.warned_listeners.insert(key) {
            audio.totals.listener_conflict_warnings += 1;
            tracing::warn!(record_ids = ?listener.conflict_record_ids, "MultipleActiveListeners");
        }
    }
    let moved = audio.listener.position != listener.position || audio.listener.right != listener.right;
    audio.listener.active = listener.active;
    audio.listener.position = listener.position;
    audio.listener.right = listener.right;
    audio.listener.active_record_id = listener.active_record_id;
    audio.listener.tier = listener.tier;
    if audio.listener.conflicts != listener.conflicts {
        audio.listener.conflicts.clone_from(&listener.conflicts);
    }
    if audio.listener.conflict_record_ids != listener.conflict_record_ids {
        audio.listener.conflict_record_ids.clone_from(&listener.conflict_record_ids);
    }
    if moved {
        audio.refresh_spatial_voices();
        audio.refresh_reverb_zone();
    }
}

pub fn sync_audio_sources_system(
    engine: Option<NonSendMut<AudioEngine>>,
    time: Res<Time>,
    external_clock: Option<Res<ExternalHeadlessAudioClock>>,
    hierarchy: SceneHierarchy,
    frame: Option<Res<ListenerFrame>>,
    q_listener: Query<(Entity, &AudioListener, Option<&WorldTransform>, Option<&HierarchyOrder>, Option<&SceneRecordId>)>,
    mut q_sources: Query<(Entity, Option<&WorldTransform>, &mut AudioSource)>,
) {
    let Some(mut audio) = engine else { return; };
    audio.poll_audio_device();
    audio.reap_finished();
    let mut inactive = std::mem::take(&mut audio.inactive_scratch);
    inactive.clear();
    inactive.extend(
        audio
            .entities
            .keys()
            .copied()
            .filter(|&entity| q_sources.get(entity).is_err() || !hierarchy.is_active(entity)),
    );
    for entity in inactive.drain(..) { audio.stop_entity_voice(entity); }
    audio.inactive_scratch = inactive;
    if !audio.awake.is_empty() {
        audio.awake.retain(|&entity| q_sources.get(entity).is_ok() && hierarchy.is_active(entity));
    }
    if !audio.record_ids.is_empty() {
        audio.record_ids.retain(|&entity, _| q_listener.get(entity).is_ok() || q_sources.get(entity).is_ok());
    }
    if let Some(frame) = frame {
        update_listener(&mut audio, &frame.0);
    } else {
        let listener = resolve_active_listener(q_listener.iter().filter_map(|(entity, listener, transform, order, record)| {
            if !listener.enabled || !hierarchy.is_active(entity) { return None; }
            Some(ListenerCandidate { entity, transform: transform?, camera_active: None, hierarchy_order: order.map(|order| order.0), record_id: record.map(|record| record.0).or_else(|| audio.record_ids.get(&entity).copied()) })
        }));
        update_listener(&mut audio, &listener);
    }

    let diagnose_fallback = audio.session == AudioSessionMode::Play && audio.listener.active.is_none() && !audio.warned_no_listener;
    let mut playing_spatial = diagnose_fallback && audio.has_playing_spatial_voice();
    let mut commands = std::mem::take(&mut audio.commands);
    for (entity, world, mut source) in &mut q_sources {
        let requested = source.play_requested;
        if requested { source.play_requested = false; }
        if !hierarchy.is_active(entity) {
            audio.stop_entity_voice(entity);
            audio.awake.remove(&entity);
            continue;
        }
        let has_reference = source.clip != crate::AudioClipRef::None || !source.clip_id.is_empty();
        let implicit_play = if audio.session == AudioSessionMode::Play {
            let awake = audio.awake.insert(entity) && source.play_on_awake && has_reference;
            awake || requested
        } else { requested && !source.clip_id.is_empty() };
        let entity_commands = if commands.is_empty() { None } else { commands.remove(&entity) };
        let implicit_play = implicit_play && !matches!(entity_commands.as_deref().and_then(|queue| queue.first()), Some(AudioVoiceCommand::Play | AudioVoiceCommand::Stop));
        let (gain, pan) = source.effective_gain_pan(audio.listener_telemetry(), world.map_or(Vec3::ZERO, WorldTransform::translation));
        for command in implicit_play.then_some(AudioVoiceCommand::Play).into_iter().chain(entity_commands.into_iter().flatten()) {
            match (command, audio.entity_voice(entity)) {
                (AudioVoiceCommand::Play, _) => {
                    if let Err(error) = audio.play_entity_voice(entity, &source, gain, pan) { tracing::warn!(?entity, %error, "failed to play AudioSource"); }
                }
                (AudioVoiceCommand::Stop, Some(id)) => audio.stop_voice(id),
                (AudioVoiceCommand::Pause, Some(id)) => audio.pause_voice(id),
                (AudioVoiceCommand::Resume, Some(id)) => audio.resume_voice(id),
                (AudioVoiceCommand::Seek(frame), Some(id)) => {
                    if let Err(error) = audio.seek_voice(id, frame) { tracing::warn!(?entity, %error, "failed to seek AudioSource"); }
                }
                _ => {}
            }
        }
        if let Some(id) = audio.entity_voice(entity) {
            if let Err(error) = audio.update_bound_voice(id, VoiceParams::from_source(&source, gain, pan), source.output_group.as_ref()) {
                tracing::warn!(?entity, %error, "failed to update AudioSource");
            }
            playing_spatial |= diagnose_fallback && source.spatial && audio.voices.get(&id).is_some_and(|voice| voice.state() == PlaybackState::Playing);
        }
    }
    commands.clear();
    audio.commands = commands;
    if playing_spatial {
        audio.warned_no_listener = true;
        audio.totals.no_active_listener_warnings += 1;
        tracing::warn!("NoActiveListener");
    }
    let new_frame = audio.last_app_frame != time.frame_count;
    if new_frame {
        audio.last_app_frame = time.frame_count;
        let dt = if !audio.session_paused && !time.single_fixed_step && time.delta_seconds > 0.0 { time.unscaled_delta_seconds } else { 0.0 };
        audio.update_doppler(time.frame_count, dt);
    }
    audio.mixer.flush();
    if new_frame && !(external_clock.is_some() && audio.is_headless()) && (!audio.session_paused || audio.session_stepping) {
        let dt = if audio.session_stepping || time.delta_seconds == time.fixed_dt { time.fixed_step_seconds() } else { f64::from(time.delta_seconds) };
        audio.advance_audio_tick(dt);
    }
}

/// Audio is a non-send host resource and runs after world transforms.
#[derive(Default)]
pub struct AudioPlugin { pub headless: bool }

impl Plugin for AudioPlugin {
    fn name(&self) -> &'static str { "me.audio" }

    fn build(&self, app: &mut App) {
        app.world.insert_non_send(if self.headless { AudioEngine::new_headless() } else { AudioEngine::new_auto() });
        app.add_systems(Stage::PostUpdate, sync_audio_sources_system.after(me_ecs::propagate_transforms_system));
    }
}
