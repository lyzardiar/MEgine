use crate::{
    AudioBus, AudioClipRef, AudioError, AudioSessionMode, AudioSource, BuiltInAudioClip,
    ListenerTelemetry, MixerGroupId, MixerGroupRef, PlaybackState, VoiceId, VoiceLimitPolicy, VoiceParams, VoiceTelemetry, sanitize_pitch,
    mixer_graph::Mixer, voice_routing::ActiveRoute, render_sound::{GainFade, Input, Shared, VoiceSound},
    residency::{Clip, Residency, StaticKeyRef}, streaming::{STREAM_VOICE_LIMIT, StreamLease, StreamPool, unpack},
    voice_occlusion::{Occlusion, VoiceOcclusion},
};
use kira::{Frame, sound::static_sound::StaticSoundData};
use me_base::Vec3;
use me_ecs::Entity;
use std::{cmp::Reverse, collections::{HashMap, HashSet, VecDeque}, sync::{Arc, Mutex, atomic::Ordering::{Acquire, Relaxed}}};

mod control;
#[path = "motion.rs"] mod motion;
use motion::Doppler;

pub const VOICE_LIMIT: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceSpatial {
    pub position: Vec3,
    pub min_distance: f32,
    pub max_distance: f32,
}

impl VoiceSpatial {
    fn validate(self) -> Result<(), AudioError> {
        if !self.position.is_finite() { return Err(AudioError::InvalidVoiceParameter("spatial position")); }
        if !self.min_distance.is_finite() || !self.max_distance.is_finite() || self.min_distance <= 0.0 || self.max_distance <= self.min_distance {
            return Err(AudioError::InvalidVoiceParameter("spatial distances"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner { Detached, Entity(Entity), Preview }

// A script VM owns its source slots. Only weak references leave the VM, so a
// looping voice cannot retain a deleted component or survive a VM replacement.
struct VoiceControl {
    owner: std::sync::Weak<()>,
    slot: u32,
    source_gain: f32,
}

pub(crate) struct Voice {
    owner: Owner,
    control: Option<VoiceControl>,
    clip: Clip,
    params: VoiceParams,
    spatial: Option<VoiceSpatial>,
    doppler: Option<Doppler>,
    occlusion: Option<Occlusion>,
    gain_fade: Arc<Mutex<GainFade>>,
    shared: Arc<Shared>,
    stream: Option<StreamLease>,
    route: ActiveRoute,
    pub(crate) paused_by_editor_session: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioStats {
    pub active_voices: usize,
    pub active_streams: usize,
    pub stream_pool_reserved_bytes: usize,
    pub stream_ring_allocated_bytes: usize,
    pub open_stream_files: u64,
    pub file_bytes_read: u64,
    pub cached_bytes: usize,
    pub compressed_cached_bytes: usize,
    pub active_static_pcm_bytes: usize,
    pub active_compressed_payload_bytes: usize,
    pub played_count: u64,
    pub rejected_voice_count: u64,
    pub evicted_voice_count: u64,
    pub stream_failure_count: u64,
    pub listener_conflict_warnings: u64,
    pub no_active_listener_warnings: u64,
    pub device_fallback_count: u64,
    pub device_retry_count: u64,
    pub mock_frames: u64,
}

pub struct AudioEngine {
    pub(crate) mixer: Mixer,
    pub(crate) mixer_diagnostics: crate::mixer_session::MixerDiagnostics,
    pub(crate) mixer_backup: Option<crate::mixer_session::MixerBackup>,
    pub(crate) editor_mute: bool,
    pub(crate) residency: Residency,
    pub(crate) streams: StreamPool,
    pub(crate) voices: HashMap<VoiceId, Voice>,
    pub(crate) entities: HashMap<Entity, VoiceId>,
    pub(crate) recent: VecDeque<(VoiceTelemetry, Owner)>,
    pub(crate) preview_slot: Option<VoiceId>,
    pub(crate) built_ins: [StaticSoundData; 2],
    pub(crate) ordinal: u64,
    pub(crate) totals: AudioStats,
    pub(crate) carry: f64,
    pub(crate) policy: VoiceLimitPolicy,
    pub(crate) session: AudioSessionMode,
    pub(crate) session_paused: bool,
    pub(crate) session_stepping: bool,
    pub(crate) awake: HashSet<Entity>,
    pub(crate) listener: crate::ListenerTelemetry,
    pub(crate) warned_listeners: HashSet<Vec<u64>>,
    pub(crate) warned_no_listener: bool,
    pub(crate) record_ids: HashMap<Entity, u64>,
    pub(crate) device_loss: bool,
    pub(crate) commands: HashMap<Entity, Vec<crate::AudioVoiceCommand>>,
    pub(crate) inactive_scratch: Vec<Entity>,
    pub(crate) reap_scratch: Vec<VoiceId>,
    pub(crate) last_app_frame: u64,
    pub(crate) mock_capture_limit: usize,
    pub(crate) reverb_zones: Vec<crate::reverb_zone::AudioReverbZoneDef>,
    pub(crate) effective_reverb: crate::reverb_zone::ResolvedReverbZone,
    pub(crate) reverb_zone_target: Option<MixerGroupId>,
}

impl AudioEngine {
    pub fn mixer_voice_routes(&self) -> impl Iterator<Item = MixerGroupId> + '_ {
        self.voices.values().filter(|voice| voice.owner != Owner::Preview && voice.shared.state() != PlaybackState::Stopped)
            .map(|voice| voice.route.group)
    }

    pub fn set_voice_limit_policy(&mut self, policy: VoiceLimitPolicy) { self.policy = policy; }

    fn resolve_named(&mut self, id: &str, built_in_only: bool) -> Result<Clip, AudioError> {
        let named = if built_in_only { None } else { self.residency.static_pcm.get_by(StaticKeyRef::Name(id)) };
        let clip = named.or_else(|| BuiltInAudioClip::from_name(id).map(|clip| self.built_ins[clip as usize].clone()));
        clip.map(Clip::Static).ok_or_else(|| AudioError::ClipNotFound(id.into()))
    }

    fn resolve(&mut self, reference: &AudioClipRef, legacy: &str) -> Result<Clip, AudioError> {
        match reference {
            AudioClipRef::None => self.resolve_named(legacy, false),
            AudioClipRef::BuiltIn(name) => self.resolve_named(name, true),
            AudioClipRef::Asset { guid, .. } => self.residency.resolve(*guid),
        }
    }

    pub fn play_clip(&mut self, id: &str, linear_gain: f32, pan: f32, pitch: f64) -> Result<(), AudioError> {
        let clip = self.resolve_named(id, false)?;
        self.play(Owner::Detached, clip, VoiceParams { volume: linear_gain, pan, pitch, ..Default::default() }, None, None).map(|_| ())
    }

    pub fn play_ref(&mut self, clip: &AudioClipRef, params: VoiceParams) -> Result<VoiceId, AudioError> {
        let clip = self.resolve(clip, "")?;
        self.play(Owner::Detached, clip, params, None, None)
    }

    pub fn play_preview(&mut self, clip: &AudioClipRef, params: VoiceParams) -> Result<VoiceId, AudioError> {
        self.play_preview_routed(clip, params, None)
    }

    /// Replace the Edit session's preview voice and mix it through the given group.
    pub fn play_group_preview(&mut self, clip: &AudioClipRef, params: VoiceParams, group: MixerGroupRef) -> Result<VoiceId, AudioError> {
        self.play_preview_routed(clip, params, Some(group))
    }

    fn play_preview_routed(&mut self, clip: &AudioClipRef, mut params: VoiceParams, binding: Option<MixerGroupRef>) -> Result<VoiceId, AudioError> {
        self.stop_preview();
        if self.session != AudioSessionMode::Edit { return Err(AudioError::InvalidSession); }
        params.bus = AudioBus::Master;
        let clip = self.resolve(clip, "")?;
        self.play(Owner::Preview, clip, params, binding, None)
    }

    /// Apply source changes to the current mixer-routed preview without restarting playback.
    pub fn update_group_preview(&mut self, id: VoiceId, params: VoiceParams, group: &MixerGroupRef) -> Result<(), AudioError> {
        if self.preview_slot != Some(id) || self.voices.get(&id).is_none_or(|voice| voice.route.binding.is_none()) {
            return Err(AudioError::InvalidSession);
        }
        self.update_bound_voice(id, params, Some(group))
    }

    pub fn preview_slot(&self) -> Option<VoiceId> { self.preview_slot }
    pub fn entity_voice(&self, entity: Entity) -> Option<VoiceId> { self.entities.get(&entity).copied() }

    /// Raw clip duration in seconds. Reading the registered header needs no
    /// file access, stream reservation or change to the PCM eviction order.
    pub fn source_clip_duration(&self, source: &AudioSource) -> Option<f64> {
        let builtin = |name: &str| BuiltInAudioClip::from_name(name).map(|clip| &self.built_ins[clip as usize]);
        let pcm = match &source.clip {
            AudioClipRef::Asset { guid, .. } => {
                let header = &self.residency.assets.get(guid)?.header;
                return Some(header.total_frames as f64 / f64::from(header.sample_rate_hz));
            }
            AudioClipRef::BuiltIn(name) => builtin(name)?,
            AudioClipRef::None => self.residency.static_pcm.peek_by(StaticKeyRef::Name(&source.clip_id))
                .or_else(|| builtin(&source.clip_id))?,
        };
        (pcm.sample_rate > 0 && !pcm.frames.is_empty()).then(|| pcm.frames.len() as f64 / f64::from(pcm.sample_rate))
    }

    /// Start an independent, non-looping 2D voice through the authored mixer
    /// route. This must not stop the source's main voice or older one-shots.
    pub fn play_one_shot_2d(&mut self, source: &AudioSource, volume_scale: f32) -> Result<VoiceId, AudioError> {
        let clip = self.resolve(&source.clip, &source.clip_id)?;
        let gain = source.one_shot_2d_gain(volume_scale);
        let params = VoiceParams {
            looping: false, loop_region: None, ..VoiceParams::from_source(source, gain, 0.0)
        };
        self.play(Owner::Detached, clip, params, source.output_group.clone(), None)
    }

    pub fn play_entity_voice(&mut self, entity: Entity, source: &AudioSource, gain: f32, pan: f32) -> Result<VoiceId, AudioError> {
        self.stop_entity_voice(entity);
        let clip = self.resolve(&source.clip, &source.clip_id)?;
        self.play(Owner::Entity(entity), clip, VoiceParams::from_source(source, gain, pan), source.output_group.clone(), None)
    }

    fn play(&mut self, owner: Owner, clip: Clip, params: VoiceParams, binding: Option<MixerGroupRef>, spatial: Option<VoiceSpatial>) -> Result<VoiceId, AudioError> {
        self.reap_finished();
        let params = params.sanitized();
        if clip.frames() == 0 || clip.sample_rate() == 0 { return Err(AudioError::UnsupportedFormat { clip_id: "static".into(), detail: "empty clip or zero rate".into() }); }
        self.reserve(&clip, params)?;
        let id = VoiceId(self.ordinal.wrapping_add(1));
        let paused = owner != Owner::Preview && self.session_paused && (!self.session_stepping || !self.is_headless());
        let position = if paused { PlaybackState::Paused } else { PlaybackState::Playing };
        let mut voice = self.start_voice(owner, clip, params, binding, Restart { state: position, spatial, ..Default::default() })?;
        voice.set_session_suspended(paused);
        self.ordinal = id.0;
        self.totals.played_count += 1;
        match owner {
            Owner::Entity(entity) => { self.entities.insert(entity, id); }
            Owner::Preview => self.preview_slot = Some(id),
            Owner::Detached => {}
        }
        self.voices.insert(id, voice);
        Ok(id)
    }

    fn reserve(&mut self, clip: &Clip, params: VoiceParams) -> Result<(), AudioError> {
        let stream_full = matches!(clip, Clip::File(..)) && self.active_stream_count() >= STREAM_VOICE_LIMIT;
        if !stream_full && self.active_voice_count() < VOICE_LIMIT { return Ok(()); }
        let buses = AudioBus::ALL.map(|bus| self.bus_state(bus));
        let master = if self.editor_mute { 0.0 } else { buses[0].effective_gain() };
        let weight = |params: VoiceParams| {
            let gain = params.volume * master * if params.bus == AudioBus::Master { 1.0 } else { buses[params.bus as usize].effective_gain() };
            (params.priority, !params.looping, Reverse((gain * 4096.0).round() as u32))
        };
        if self.policy == VoiceLimitPolicy::StealLowestPriority {
            let candidate = self.voices.iter().filter(|(_, voice)| voice.owner != Owner::Preview && (!stream_full || voice.stream.is_some()))
                .max_by_key(|(id, voice)| (weight(voice.params), Reverse(**id)));
            if let Some((&id, voice)) = candidate {
                if weight(params) < weight(voice.params) {
                    self.stop_voice(id);
                    self.totals.evicted_voice_count += 1;
                    return Ok(());
                }
            }
        }
        self.totals.rejected_voice_count += 1;
        let (pool, active, limit) = if stream_full { ("streaming", self.active_stream_count(), STREAM_VOICE_LIMIT) } else { ("global", self.active_voice_count(), VOICE_LIMIT) };
        Err(AudioError::VoiceLimitExceeded { pool, active, limit })
    }

    fn start_voice(&mut self, owner: Owner, clip: Clip, params: VoiceParams, binding: Option<MixerGroupRef>, restart: Restart) -> Result<Voice, AudioError> {
        let region = params.region(clip.frames());
        if let Some([start, end]) = params.loop_region.filter(|_| params.looping) {
            if start >= end.min(clip.frames()) { tracing::warn!(start, end, frames = clip.frames(), "invalid audio loop range; using the entire clip"); }
        }
        let (mut gain, pan) = mix_voice(params, restart.spatial, &self.listener);
        if let Some(occlusion) = restart.occlusion { gain *= occlusion.gain(); }
        let pitch = effective_pitch(params.pitch, restart.doppler.as_ref());
        let shared = Arc::new(Shared::new(restart.state, restart.position, gain, pan, pitch));
        if let Some(occlusion) = restart.occlusion { shared.set_occlusion_cutoff(occlusion.cutoff()); }
        shared.loops.store(restart.loops, Relaxed);
        shared.underruns.store(restart.underruns, Relaxed);
        let (input, stream) = match &clip {
            Clip::Static(data) => (Input::Static(data.clone()), None),
            Clip::File(..) => {
                let (lease, reader) = self.streams.open(&clip, shared.clone(), restart.position.floor() as u64, region, self.residency.file_bytes.clone(), self.residency.open_files.clone())?;
                (Input::Stream(reader), Some(lease))
            }
        };
        let gain_fade = restart.gain_fade.unwrap_or_default();
        let sound = VoiceSound { shared: shared.clone(), input, rate: clip.sample_rate(), total: clip.frames(), region, initial: (gain, pan, pitch), crossfade: restart.crossfade, gain_fade: gain_fade.clone() };
        let pcm = Arc::new(Mutex::new(sound.into_render()));
        let group = self.resolve_source_group(params.bus, binding.as_ref());
        let direct_preview = owner == Owner::Preview && binding.is_none();
        let route = ActiveRoute::new(&self.mixer, pcm, group, binding, direct_preview);
        if let Err(error) = route.attach(&mut self.mixer) {
            if let Some(stream) = stream { self.streams.close(stream); }
            return Err(error);
        }
        Ok(Voice { owner, control: None, clip, params, spatial: restart.spatial, doppler: restart.doppler, occlusion: restart.occlusion, gain_fade, shared, stream, route, paused_by_editor_session: false })
    }

    pub fn pause_voice(&mut self, id: VoiceId) {
        let session_paused = self.session_paused && (!self.session_stepping || !self.is_headless());
        if let Some(voice) = self.voices.get_mut(&id) {
            if voice.shared.state() == PlaybackState::Playing || session_paused {
                voice.set_session_suspended(false);
                voice.pause(&self.listener);
            }
        }
    }

    pub fn resume_voice(&mut self, id: VoiceId) {
        let session_paused = self.session_paused && (!self.session_stepping || !self.is_headless());
        if let Some(voice) = self.voices.get_mut(&id) {
            if session_paused && voice.owner != Owner::Preview {
                if voice.shared.state() == PlaybackState::Paused { voice.set_session_suspended(true); }
            } else {
                voice.set_session_suspended(false);
                voice.resume();
            }
        }
    }

    pub fn stop_voice(&mut self, id: VoiceId) { self.stop(id, true); }

    fn stop(&mut self, id: VoiceId, fade: bool) {
        if let Some((voice, mut telemetry)) = self.remove_voice(id, fade, false) {
            telemetry.cursor = 0;
            telemetry.loop_count = 0;
            self.keep_receipt(voice.owner, telemetry);
        }
    }

    fn remove_voice(&mut self, id: VoiceId, fade: bool, remember: bool) -> Option<(Voice, VoiceTelemetry)> {
        let mut voice = self.voices.remove(&id)?;
        voice.shared.stop(fade && voice.shared.state() == PlaybackState::Playing);
        let mut telemetry = voice.telemetry(id);
        telemetry.state = PlaybackState::Stopped;
        telemetry.stream_reserved_bytes = 0;
        telemetry.buffered_frames = 0;
        if telemetry.error.is_some() { self.totals.stream_failure_count += 1; }
        if let Some(stream) = voice.stream.take() { self.streams.close(stream); }
        match voice.owner {
            Owner::Entity(entity) if self.entities.get(&entity) == Some(&id) => { self.entities.remove(&entity); }
            Owner::Preview if self.preview_slot == Some(id) => self.preview_slot = None,
            _ => {}
        }
        if remember { self.keep_receipt(voice.owner, telemetry.clone()); }
        Some((voice, telemetry))
    }

    fn keep_receipt(&mut self, owner: Owner, telemetry: VoiceTelemetry) {
        if self.recent.len() == VOICE_LIMIT { self.recent.pop_front(); }
        self.recent.push_back((telemetry, owner));
    }

    pub fn stop_preview(&mut self) { if let Some(id) = self.preview_slot { self.stop(id, false); } }
    pub fn stop_entity_voice(&mut self, entity: Entity) { if let Some(id) = self.entity_voice(entity) { self.stop_voice(id); } }

    pub fn stop_all_voices(&mut self) {
        let ids: Vec<_> = self.voices.keys().copied().collect();
        for id in ids { self.stop(id, false); }
    }

    pub fn stop_all_scene_voices(&mut self) {
        let ids: Vec<_> = self.voices.iter().filter(|(_, voice)| voice.owner != Owner::Preview).map(|(id, _)| *id).collect();
        for id in ids { self.stop(id, false); }
        self.awake.clear();
        self.commands.clear();
    }

    pub fn seek_voice(&mut self, id: VoiceId, frame: u64) -> Result<(), AudioError> {
        let Some(voice) = self.voices.get(&id) else { return Ok(()); };
        let state = voice.shared.state();
        if state == PlaybackState::Stopped { return Ok(()); }
        let total = voice.clip.frames();
        let position = normalize_position(frame, total, voice.params.region(total));
        let Some(position) = position else { self.stop_voice(id); return Ok(()); };
        self.rebind(id, position as f64, voice.params, state, true)
    }

    pub fn update_voice(&mut self, id: VoiceId, params: VoiceParams) -> Result<(), AudioError> {
        let binding = self.voices.get(&id).and_then(|voice| voice.route.binding.clone());
        self.update_bound_voice(id, params, binding.as_ref())
    }

    pub(crate) fn update_bound_voice(&mut self, id: VoiceId, params: VoiceParams, binding: Option<&MixerGroupRef>) -> Result<(), AudioError> {
        let Some(voice) = self.voices.get(&id) else { return Ok(()); };
        let mut params = params.sanitized();
        if voice.preview() { params.bus = AudioBus::Master; }
        let same_binding = voice.route.binding.as_ref() == binding;
        let group = if same_binding && params.bus == voice.params.bus { voice.route.group }
            else { self.resolve_source_group(params.bus, binding) };
        let voice = match self.voices.get_mut(&id) { Some(voice) => voice, None => return Ok(()) };
        let total = voice.clip.frames();
        if params.region(total) != voice.params.region(total) {
            if !same_binding { voice.route.binding = binding.cloned(); }
            let state = voice.shared.state();
            let position = voice.shared.position();
            let position = normalize_position(position as u64, total, params.region(total)).map_or(0.0, |frame| frame as f64 + position.fract());
            return self.rebind(id, position, params, state, true);
        }
        if voice.route.group != group { voice.route.select(&mut self.mixer, group, 240)?; }
        if !same_binding { voice.route.binding = binding.cloned(); }
        if (params.volume - voice.params.volume).abs() <= 0.0001 { params.volume = voice.params.volume; }
        if (params.pan - voice.params.pan).abs() <= 0.0001 { params.pan = voice.params.pan; }
        if (params.pitch - voice.params.pitch).abs() <= 0.00001 { params.pitch = voice.params.pitch; }
        let changed = (params.volume, params.pan, params.pitch) != (voice.params.volume, voice.params.pan, voice.params.pitch);
        voice.params = params;
        if changed { voice.sync_params(&self.listener); }
        Ok(())
    }

    fn rebind(&mut self, id: VoiceId, position: f64, params: VoiceParams, state: PlaybackState, crossfade: bool) -> Result<(), AudioError> {
        let Some((old, telemetry)) = self.remove_voice(id, false, false) else { return Ok(()); };
        let mut restart = Restart { position, state, spatial: old.spatial, doppler: old.doppler, occlusion: old.occlusion, gain_fade: Some(old.gain_fade),
            loops: telemetry.loop_count, underruns: telemetry.underrun_count, crossfade: None };
        if crossfade && state == PlaybackState::Playing { restart.crossfade = Some(unpack(old.shared.last.load(Acquire))); }
        match self.start_voice(old.owner, old.clip, params, old.route.binding, restart) {
            Ok(mut voice) => {
                voice.control = old.control;
                voice.set_session_suspended(old.paused_by_editor_session);
                match voice.owner {
                    Owner::Entity(entity) => { self.entities.insert(entity, id); }
                    Owner::Preview => self.preview_slot = Some(id),
                    Owner::Detached => {}
                }
                self.voices.insert(id, voice);
                Ok(())
            }
            Err(error) => {
                let mut telemetry = telemetry;
                telemetry.error = Some(error.clone());
                if matches!(error, AudioError::StreamDecodeFailed { .. }) { self.totals.stream_failure_count += 1; }
                self.keep_receipt(old.owner, telemetry);
                Err(error)
            }
        }
    }

    pub fn active_stream(&self) -> Option<crate::StreamTelemetry> {
        self.voices.iter().filter(|(_, voice)| voice.stream.is_some()).min_by_key(|(id, _)| *id)
            .and_then(|(&id, voice)| voice.telemetry(id).stream)
    }

    pub fn last_stream_failure(&self) -> Option<&VoiceTelemetry> {
        self.recent.iter().rev().map(|(record, _)| record).find(|record| record.error.is_some())
    }

    pub fn entity_static_sound(&self, entity: Entity) -> Option<&StaticSoundData> {
        match self.voices.get(&self.entity_voice(entity)?)?.resident_clip() {
            Clip::Static(data) => Some(data),
            _ => None,
        }
    }

    pub fn voice_telemetry(&self, id: VoiceId) -> Option<VoiceTelemetry> {
        self.voices.get(&id).map(|voice| voice.telemetry(id))
            .or_else(|| self.recent.iter().rev().find(|(voice, _)| voice.id == id).map(|(voice, _)| voice.clone()))
    }

    pub fn entity_voice_telemetry(&self, entity: Entity) -> Option<VoiceTelemetry> {
        self.entity_voice(entity).and_then(|id| self.voice_telemetry(id))
            .or_else(|| self.recent.iter().rev().find(|(_, owner)| *owner == Owner::Entity(entity)).map(|(voice, _)| voice.clone()))
    }

    pub fn preview_telemetry(&self) -> Option<VoiceTelemetry> {
        self.preview_slot.and_then(|id| self.voice_telemetry(id))
            .or_else(|| self.recent.iter().rev().find(|(_, owner)| *owner == Owner::Preview).map(|(voice, _)| voice.clone()))
    }

    pub(crate) fn reap_finished(&mut self) {
        let mut ids = std::mem::take(&mut self.reap_scratch);
        ids.clear();
        ids.extend(self.voices.iter().filter(|(_, voice)| !voice.is_active()).map(|(id, _)| *id));
        for id in ids.drain(..) { self.remove_voice(id, false, true); }
        self.reap_scratch = ids;
    }

    pub(crate) fn switch_mixer(&mut self, mixer: Mixer) {
        self.mixer.retire_renderer();
        self.streams.stop_worker();
        let samples = self.mixer.headless().map(|backend| backend.take_capture());
        let same_graph = self.mixer.same_render_state(&mixer);
        self.mixer = mixer;
        if let Some(backend) = self.mixer.headless() {
            backend.set_capture_capacity(self.mock_capture_limit);
            if let Some(samples) = samples { backend.restore_capture(samples); }
        }
        self.reap_finished();
        let mut ids: Vec<_> = self.voices.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            let Some(voice) = self.voices.get(&id) else { continue; };
            let binding = voice.route.binding.clone();
            let bus = voice.params.bus;
            let group = self.resolve_source_group(bus, binding.as_ref());
            let Some(voice) = self.voices.get_mut(&id) else { continue; };
            let result = if same_graph { voice.route.attach(&mut self.mixer) } else { voice.restore_route(&mut self.mixer, group) };
            if let Err(error) = result {
                self.stop(id, false);
                tracing::warn!(%error, voice = id.0, "failed to restore an audio voice after mixer switch");
            }
        }
        self.mixer.activate_renderer();
    }

}

impl Voice {
    fn is_active(&self) -> bool {
        self.state() != PlaybackState::Stopped && self.control.as_ref().is_none_or(|control| control.owner.strong_count() != 0)
    }

    fn sync_params(&self, listener: &ListenerTelemetry) {
        let (gain, pan) = mix_voice(self.params, self.spatial, listener);
        self.shared.params(gain * self.occlusion.map_or(1.0, Occlusion::gain), pan, effective_pitch(self.params.pitch, self.doppler.as_ref()));
        self.shared.set_occlusion_cutoff(self.occlusion.map_or(0.0, Occlusion::cutoff));
    }

    pub(crate) fn resident_clip(&self) -> &Clip { &self.clip }
    pub(crate) fn reserved_stream_bytes(&self) -> usize { self.stream.as_ref().map_or(0, StreamLease::reserved_bytes) }

    pub(crate) fn set_session_suspended(&mut self, suspended: bool) {
        self.paused_by_editor_session = suspended;
        self.shared.session_suspended.store(suspended, std::sync::atomic::Ordering::Release);
    }

    pub(crate) fn pause(&mut self, listener: &ListenerTelemetry) {
        if self.shared.state() == PlaybackState::Playing {
            if self.doppler.as_mut().is_some_and(Doppler::reset) { self.sync_params(listener); }
            self.shared.set_state(PlaybackState::Paused);
            if let Some(stream) = &self.stream { stream.pause_barrier(); }
        }
    }

    pub(crate) fn resume(&self) {
        if self.shared.state() == PlaybackState::Paused { self.shared.set_state(PlaybackState::Playing); }
    }

    pub(crate) fn state(&self) -> PlaybackState { self.shared.state() }
    pub(crate) fn bus(&self) -> AudioBus { self.params.bus }
    pub(crate) fn preview(&self) -> bool { self.owner == Owner::Preview }

    fn telemetry(&self, id: VoiceId) -> VoiceTelemetry {
        VoiceTelemetry {
            id, state: self.shared.state(), load_type: self.clip.load_type(), cursor: self.shared.position() as u64,
            total_frames: self.clip.frames(), sample_rate: self.clip.sample_rate(), bus: self.params.bus,
            loop_count: self.shared.loops.load(Relaxed), underrun_count: self.shared.underruns.load(Relaxed),
            buffered_frames: self.stream.as_ref().map_or(0, StreamLease::buffered_frames),
            stream_reserved_bytes: self.stream.as_ref().map_or(0, StreamLease::reserved_bytes),
            paused_by_editor_session: self.paused_by_editor_session,
            fault_fade_frames: self.shared.fault_fade_frames.load(Relaxed),
            error: self.stream.as_ref().and_then(StreamLease::error),
            stream: match (&self.clip, &self.stream) {
                (Clip::File(file, bytes), Some(stream)) => Some(crate::StreamTelemetry {
                    backing_file: bytes.is_none().then(|| file.path.clone()), payload_offset: file.payload_offset,
                    payload_bytes: file.header.payload_byte_len, bytes_read: stream.bytes_read.load(Relaxed), decoder_bytes: stream.codec_bytes(),
                }),
                _ => None,
            },
        }
    }
}

#[derive(Default)]
struct Restart {
    position: f64,
    state: PlaybackState,
    spatial: Option<VoiceSpatial>,
    doppler: Option<Doppler>,
    occlusion: Option<Occlusion>,
    gain_fade: Option<Arc<Mutex<GainFade>>>,
    loops: u64,
    underruns: u64,
    crossfade: Option<Frame>,
}

fn mix_voice(params: VoiceParams, spatial: Option<VoiceSpatial>, listener: &ListenerTelemetry) -> (f32, f32) {
    let Some(spatial) = spatial else { return (params.volume, params.pan); };
    let (gain, pan) = crate::evaluate_source_spatial(listener.position, listener.right, spatial.position, spatial.min_distance, spatial.max_distance);
    let gain = gain * params.volume;
    (if crate::linear_to_decibels(gain) <= -60.0 { 0.0 } else { gain }, pan)
}

fn effective_pitch(base: f64, doppler: Option<&Doppler>) -> f64 {
    doppler.map_or(base, |motion| sanitize_pitch(base * motion.ratio))
}

fn normalize_position(frame: u64, total: u64, region: Option<[u64; 2]>) -> Option<u64> {
    if let Some([start, end]) = region {
        if end <= start { return Some(start.min(total)); }
        return Some(if frame < end { frame } else { start + (frame - end) % (end - start) });
    }
    (frame < total).then_some(frame)
}

impl VoiceParams {
    fn sanitized(mut self) -> Self {
        self.volume = crate::sanitize_gain(self.volume);
        self.pan = if self.pan.is_finite() { self.pan.clamp(-1.0, 1.0) } else { 0.0 };
        self.pitch = sanitize_pitch(self.pitch);
        self
    }
}
impl Voice {
    fn restore_route(&mut self, mixer: &mut Mixer, group: MixerGroupId) -> Result<(), AudioError> {
        let previous = self.route.group;
        let initial = if mixer.slot(previous).is_some() { previous } else { group };
        let direct_preview = self.preview() && self.route.binding.is_none();
        let route = ActiveRoute::new(mixer, self.route.pcm.clone(), initial, self.route.binding.clone(), direct_preview);
        route.attach(mixer)?;
        self.route = route;
        if initial != group { self.route.select(mixer, group, 480)?; }
        Ok(())
    }
}
