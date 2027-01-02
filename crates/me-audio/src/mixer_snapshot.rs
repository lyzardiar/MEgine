use crate::{AudioEngine, AudioError, BusState, MAX_MIXER_SENDS_PER_GROUP, MixerCompressorDef, MixerEchoDef, MixerGroupId, MixerLowPassDef, MixerReverbDef, MixerSnapshotId, MOCK_SAMPLE_RATE, mixer_compressor::GroupCompressor, mixer_echo::GroupEcho, mixer_graph::RenderGate, mixer_insert::InsertBoundary, mixer_low_pass::GroupLowPass, mixer_processing::{GroupDucking, GroupFilters, SidechainTap}, mixer_reverb::GroupReverb, mixer_sends::{GroupSends, SendBusAccumulator}, sanitize_gain};
use kira::{Frame, command::CommandReader, effect::{Effect, EffectBuilder}, info::Info};
use me_project::audio_mixer::{AudioMixerAsset, MAX_MIXER_GROUPS, MixerInsert, MixerProcessingDef};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, Ordering::{Acquire, Relaxed, Release}}};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MixerCurve { #[default] LinearAmplitude, SmoothStep, EqualPower }

pub(crate) fn duration_frames(seconds: f64) -> u64 {
    if seconds.is_finite() { (seconds.clamp(0.0, 3600.0) * f64::from(MOCK_SAMPLE_RATE)).round() as u64 } else { 0 }
}

fn interpolate(curve: MixerCurve, start: f32, end: f32, t: f32) -> f32 {
    if t <= 0.0 { return start; }
    if t >= 1.0 { return end; }
    match curve {
        MixerCurve::LinearAmplitude => start + (end - start) * t,
        MixerCurve::SmoothStep => start + (end - start) * (t * t * (3.0 - 2.0 * t)),
        MixerCurve::EqualPower if (end - start).abs() <= 1e-7 => end,
        MixerCurve::EqualPower => {
            let (sin, cos) = (std::f32::consts::FRAC_PI_2 * t).sin_cos();
            ((cos * start).powi(2) + (sin * end).powi(2)).sqrt()
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct GroupCommand {
    pub serial: u64,
    pub volume: Option<f32>,
    pub muted: Option<bool>,
    pub volume_frames: u64,
    pub mute_frames: u64,
    pub snapshot_frames: u64,
    pub curve: MixerCurve,
    pub snapshot: bool,
    pub low_pass: Option<(u64, MixerLowPassDef)>,
    pub reverb: Option<(u64, MixerReverbDef)>,
    pub compressor: Option<(u64, MixerCompressorDef)>,
    pub echo: Option<(u64, MixerEchoDef)>,
    pub send_levels: Option<(u64, [f32; MAX_MIXER_SENDS_PER_GROUP])>,
}

pub(crate) type MixBatch = [GroupCommand; MAX_MIXER_GROUPS];

#[derive(Clone, Copy)]
struct Ramp {
    start: f32,
    target: f32,
    elapsed: f64,
    total: u64,
    curve: MixerCurve,
}

impl Ramp {
    fn new(start: f32, target: f32, total: u64, curve: MixerCurve) -> Self { Self { start, target, elapsed: 0.0, total, curve } }
    fn value(self) -> f32 {
        if self.done() { self.target } else { interpolate(self.curve, self.start, self.target, (self.elapsed / self.total as f64) as f32) }
    }
    fn done(self) -> bool { self.elapsed >= self.total as f64 }
    fn advance(&mut self, frames: f64) { self.elapsed = (self.elapsed + frames).min(self.total as f64); }
}

#[derive(Clone, Copy)]
struct Fader {
    volume: Ramp,
    gain: Ramp,
    target_muted: bool,
    keep_gate_closed: bool,
    serial: u64,
    snapshot: bool,
    snapshot_time: Ramp,
    low_pass: Option<(u64, MixerLowPassDef)>,
    reverb: Option<(u64, MixerReverbDef)>,
    compressor: Option<(u64, MixerCompressorDef)>,
    echo: Option<(u64, MixerEchoDef)>,
    send_levels: Option<(u64, [f32; MAX_MIXER_SENDS_PER_GROUP])>,
}

impl Fader {
    fn new(state: BusState) -> Self {
        Self {
            volume: Ramp::new(state.volume, state.volume, 0, MixerCurve::default()),
            gain: Ramp::new(state.effective_gain(), state.effective_gain(), 0, MixerCurve::default()),
            target_muted: state.muted, keep_gate_closed: state.muted, serial: 0, snapshot: false,
            snapshot_time: Ramp::new(0.0, 0.0, 0, MixerCurve::default()), low_pass: None, reverb: None, compressor: None, echo: None, send_levels: None,
        }
    }

    fn muted(self) -> bool { self.target_muted && (self.keep_gate_closed || self.gain.done()) }

    fn apply(&mut self, cmd: GroupCommand) {
        self.low_pass = cmd.low_pass;
        self.reverb = cmd.reverb;
        self.compressor = cmd.compressor;
        self.echo = cmd.echo;
        self.send_levels = cmd.send_levels;
        if cmd.serial == self.serial || cmd.serial == 0 { return; }
        self.serial = cmd.serial;
        let volume = cmd.volume.unwrap_or_else(|| self.volume.value());
        let was_muted = self.muted();
        let muted = cmd.muted.unwrap_or(was_muted);
        let frames = if cmd.snapshot { cmd.snapshot_frames } else { cmd.mute_frames.max(cmd.volume_frames) };
        let volume_frames = if cmd.snapshot { frames } else { cmd.volume_frames };
        self.volume = Ramp::new(self.volume.value(), volume, volume_frames, cmd.curve);
        self.gain = Ramp::new(self.gain.value(), if muted { 0.0 } else { volume }, frames, cmd.curve);
        self.keep_gate_closed = was_muted && muted;
        self.target_muted = muted;
        self.snapshot = cmd.snapshot;
        self.snapshot_time = Ramp::new(0.0, 0.0, frames, cmd.curve);
    }
}

pub(crate) struct RenderControl {
    pub clock: AtomicU64,
    meters: [AtomicU64; MAX_MIXER_GROUPS],
    applied: [AtomicU64; MAX_MIXER_GROUPS],
    snapshot_progress: [AtomicU64; MAX_MIXER_GROUPS],
    snapshot_mask: AtomicU64,
    step_samples: AtomicU64,
    pause_epoch: AtomicU64,
    chunk: Mutex<StepChunk>,
    pub paused: AtomicBool,
    pub editor_mute: AtomicBool,
    latched_editor_mute: AtomicBool,
    pub solo_mask: AtomicU64,
    pub latched_solo: AtomicU64,
    insert_scene: AtomicU64,
    latched_insert_scene: AtomicU64,
    insert_session: AtomicU64,
    latched_insert_session: AtomicU64,
}

#[derive(Default)]
struct StepChunk {
    clock: Option<u64>,
    epoch: u64,
    remaining: f64,
    frames: usize,
}

impl RenderControl {
    pub fn new(states: &[BusState; MAX_MIXER_GROUPS], editor_mute: bool) -> Arc<Self> {
        Arc::new(Self {
            clock: AtomicU64::new(0), meters: states.map(|state| AtomicU64::new(Self::pack(state, if state.muted { 0.0 } else { state.volume }))),
            applied: std::array::from_fn(|_| AtomicU64::new(0)),
            snapshot_progress: std::array::from_fn(|_| AtomicU64::new(0)),
            snapshot_mask: AtomicU64::new(0), paused: AtomicBool::new(false),
            step_samples: AtomicU64::new(0), pause_epoch: AtomicU64::new(0), chunk: Default::default(),
            editor_mute: AtomicBool::new(editor_mute), latched_editor_mute: AtomicBool::new(editor_mute), solo_mask: AtomicU64::new(u64::MAX),
            latched_solo: AtomicU64::new(u64::MAX),
            insert_scene: AtomicU64::new(0), latched_insert_scene: AtomicU64::new(0),
            insert_session: AtomicU64::new(0), latched_insert_session: AtomicU64::new(0),
        })
    }

    fn pack(state: BusState, gain: f32) -> u64 {
        // Gains are nonnegative, so the upper 31 bits carry the gain without its sign bit.
        u64::from(state.volume.to_bits()) | (u64::from(state.muted) << 32) | (u64::from(gain.to_bits()) << 33)
    }

    pub fn meter(&self, index: usize) -> BusState {
        let bits = self.meters[index].load(Acquire);
        BusState { volume: f32::from_bits(bits as u32), muted: bits & (1 << 32) != 0 }
    }

    pub fn gain(&self, index: usize) -> f32 { f32::from_bits((self.meters[index].load(Acquire) >> 33) as u32) }
    pub fn snapshot_progress(&self, index: usize) -> f32 {
        f32::from_bits(self.snapshot_progress[index].load(Acquire) as u32)
    }

    pub fn applied(&self, index: usize) -> u64 { self.applied[index].load(Acquire) }

    pub fn transitioning(&self, index: usize) -> bool { self.snapshot_mask.load(Acquire) & (1 << index) != 0 }

    pub fn set_paused(&self, paused: bool) {
        if self.paused.swap(paused, Release) != paused { self.clear_steps(); }
    }

    pub fn clear_steps(&self) {
        self.step_samples.store(0, Relaxed);
        self.pause_epoch.fetch_add(1, Release);
    }

    pub fn request_step(&self, samples: u64) { self.step_samples.fetch_add(samples, Release); }

    pub fn clear_insert_history(&self) { self.insert_scene.fetch_add(1, Release); }
    pub fn end_insert_session(&self) { self.insert_session.fetch_add(1, Release); }

    pub fn active_frames(&self, frames: usize, dt: f64) -> usize {
        let clock = self.clock.load(Relaxed);
        let Ok(mut chunk) = self.chunk.try_lock() else { return 0; };
        if chunk.clock != Some(clock) {
            chunk.clock = Some(clock);
            let epoch = self.pause_epoch.load(Acquire);
            if epoch != chunk.epoch { chunk.epoch = epoch; chunk.remaining = 0.0; }
            if self.paused.load(Acquire) {
                chunk.remaining += self.step_samples.swap(0, Relaxed) as f64;
                let step = dt * f64::from(MOCK_SAMPLE_RATE);
                chunk.frames = ((chunk.remaining / step).round() as usize).min(frames);
                chunk.remaining -= chunk.frames as f64 * step;
            } else {
                chunk.frames = frames;
            }
        }
        chunk.frames
    }

    fn publish(&self, index: usize, fader: Fader) {
        let state = BusState { volume: fader.volume.value(), muted: fader.muted() };
        self.meters[index].store(Self::pack(state, fader.gain.value()), Release);
        let ramp = fader.snapshot_time;
        let progress = if ramp.total == 0 { 1.0_f32 } else { (ramp.elapsed / ramp.total as f64) as f32 };
        self.snapshot_progress[index].store(u64::from(progress.to_bits()), Release);
        self.applied[index].store(fader.serial, Release);
    }
}

pub(crate) struct RenderMix {
    faders: [Fader; MAX_MIXER_GROUPS],
    taps: [Option<Box<SidechainTap>>; MAX_MIXER_GROUPS],
    send_buses: [Option<Box<SendBusAccumulator>>; MAX_MIXER_GROUPS],
}

impl RenderMix {
    pub fn new(states: &[BusState; MAX_MIXER_GROUPS], asset: &AudioMixerAsset) -> Arc<Mutex<Self>> {
        let mut taps = std::array::from_fn(|_| None);
        for duck in asset.groups.iter().filter_map(|group| group.processing.ducking).filter(|duck| !duck.bypass && duck.reduction_db != 0.0) {
            let slot = asset.groups.iter().position(|group| group.id == duck.source).expect("validated sidechain source");
            taps[slot].get_or_insert_with(Box::default);
        }
        let mut send_buses = std::array::from_fn(|_| None);
        for send in asset.groups.iter().flat_map(|group| &group.sends) {
            let slot = asset.groups.iter().position(|group| group.id == send.target).expect("validated send target");
            send_buses[slot].get_or_insert_with(Box::default);
        }
        Arc::new(Mutex::new(Self { faders: states.map(Fader::new), taps, send_buses }))
    }

    fn transitioning(&self) -> u64 {
        self.faders.iter().enumerate().fold(0, |bits, (index, fader)| {
            if fader.snapshot && !fader.snapshot_time.done() { bits | (1 << index) } else { bits }
        })
    }
}

pub(crate) struct LinearGainEffect {
    pub gate: Arc<RenderGate>,
    pub render: Arc<Mutex<RenderMix>>,
    pub control: Arc<RenderControl>,
    pub index: Option<usize>,
    pub scene_gate: bool,
    pub reader: Option<CommandReader<MixBatch>>,
    pub low_pass: Option<(MixerLowPassDef, u64)>,
    pub reverb: Option<(MixerReverbDef, u64)>,
    pub compressor: Option<(MixerCompressorDef, u64)>,
    pub echo: Option<(MixerEchoDef, u64)>,
    pub processing: MixerProcessingDef,
    pub insert_order: Vec<MixerInsert>,
    pub duck_source: Option<usize>,
    pub sends: Vec<(usize, bool, u64, f32)>,
}

impl EffectBuilder for LinearGainEffect {
    type Handle = ();
    fn build(self) -> (Box<dyn Effect>, ()) { (Box::new(TrackEffect { gain: self, low_pass: None, reverb: None, compressor: None, echo: None, filters: None, ducking: None, sends: None }), ()) }
}

struct TrackEffect {
    gain: LinearGainEffect,
    low_pass: Option<GroupLowPass>,
    reverb: Option<GroupReverb>,
    compressor: Option<GroupCompressor>,
    echo: Option<GroupEcho>,
    filters: Option<GroupFilters>,
    ducking: Option<GroupDucking>,
    sends: Option<GroupSends>,
}

impl TrackEffect {
    fn change_processing_rate(&mut self, sample_rate: u32) {
        let settings = self.gain.processing;
        if settings.high_pass.is_some_and(|filter| !filter.bypass) || settings.band_pass.is_some_and(|filter| !filter.bypass)
            || settings.eq.is_some_and(|eq| !eq.bypass && eq.bands.iter().any(|band| band.gain_db != 0.0)) {
            self.filters = Some(GroupFilters::new(settings, sample_rate));
        }
        self.ducking = settings.ducking.filter(|duck| !duck.bypass && duck.reduction_db != 0.0).map(|settings| GroupDucking::new(settings, sample_rate));
    }
}

impl Effect for TrackEffect {
    fn init(&mut self, sample_rate: u32, _: usize) {
        self.low_pass = self.gain.low_pass.map(|(target, serial)| GroupLowPass::new(target, serial, sample_rate));
        self.reverb = self.gain.reverb.map(|(target, serial)| GroupReverb::new(target, serial, sample_rate));
        self.compressor = self.gain.compressor.map(|(target, serial)| GroupCompressor::new(target, serial, sample_rate));
        self.echo = self.gain.echo.map(|(target, serial)| GroupEcho::new(target, serial, sample_rate));
        self.sends = GroupSends::new(&self.gain.sends, sample_rate);
        self.change_processing_rate(sample_rate);
    }

    fn on_change_sample_rate(&mut self, sample_rate: u32) {
        if let Some(low_pass) = &mut self.low_pass { low_pass.change_sample_rate(sample_rate); }
        if let Some(reverb) = &mut self.reverb { reverb.change_sample_rate(sample_rate); }
        if let Some(compressor) = &mut self.compressor { compressor.change_sample_rate(sample_rate); }
        if let Some(echo) = &mut self.echo { echo.change_sample_rate(sample_rate); }
        if let Some(sends) = &mut self.sends { sends.change_sample_rate(sample_rate); }
        self.change_processing_rate(sample_rate);
    }

    fn on_start_processing(&mut self) {
        let Self { gain, .. } = self;
        let Some(reader) = &mut gain.reader else { return; };
        let LinearGainEffect { gate, control, render, .. } = gain;
        let Some(_rendering) = gate.start_callback() else { return; };
        control.latched_editor_mute.store(control.editor_mute.load(Relaxed), Relaxed);
        control.latched_solo.store(control.solo_mask.load(Relaxed), Relaxed);
        control.latched_insert_scene.store(control.insert_scene.load(Acquire), Relaxed);
        control.latched_insert_session.store(control.insert_session.load(Acquire), Relaxed);
        if let Ok(mut render) = render.try_lock() && let Some(batch) = reader.read() {
            for (index, (fader, command)) in render.faders.iter_mut().zip(batch).enumerate() {
                fader.apply(command);
                control.publish(index, *fader);
            }
            control.snapshot_mask.store(render.transitioning(), Release);
        }
    }

    fn process(&mut self, frames: &mut [Frame], dt: f64, _: &Info) {
        let LinearGainEffect { gate, render, control, index, scene_gate, reader, insert_order, duck_source, .. } = &self.gain;
        let Some(_rendering) = gate.enter_rendering() else { frames.fill(Frame::ZERO); return; };
        if let Some(index) = *index {
            let Ok(mut render) = render.try_lock() else { frames.fill(Frame::ZERO); return; };
            let advancing = control.active_frames(frames.len(), dt);
            let step = dt * f64::from(MOCK_SAMPLE_RATE);
            let RenderMix { faders, taps, send_buses } = &mut *render;
            let fader = &mut faders[index];
            let boundary = InsertBoundary { scene: control.latched_insert_scene.load(Relaxed), solo: control.latched_solo.load(Relaxed), session: control.latched_insert_session.load(Relaxed) };
            let clock = control.clock.load(Relaxed);
            if advancing != 0 && let Some(bus) = &send_buses[index] {
                bus.mix_into(clock, &mut frames[..advancing], boundary);
            }
            for &insert in insert_order {
                match insert {
                    MixerInsert::HighPass | MixerInsert::BandPass | MixerInsert::Eq => { if let Some(filters) = &mut self.filters { filters.process(insert, frames, advancing, boundary); } }
                    MixerInsert::LowPass => { if let Some(effect) = &mut self.low_pass { effect.process(frames, advancing, boundary, fader.low_pass); } }
                    MixerInsert::Reverb => { if let Some(effect) = &mut self.reverb { effect.process(frames, advancing, boundary, fader.reverb); } }
                    MixerInsert::Echo => { if let Some(effect) = &mut self.echo { effect.process(frames, advancing, boundary, fader.echo); } }
                    MixerInsert::Compressor => { if let Some(effect) = &mut self.compressor { effect.process(frames, advancing, boundary, fader.compressor); } }
                }
            }
            let editor_muted = control.latched_editor_mute.load(Relaxed);
            if let Some(sends) = &mut self.sends {
                sends.apply_command(fader.send_levels);
                if advancing != 0 {
                    sends.tap(true, &frames[..advancing], send_buses, clock, boundary, editor_muted);
                }
            }
            if fader.gain.done() {
                let gain = fader.gain.target;
                if gain == 0.0 {
                    frames.fill(Frame::ZERO);
                } else if gain != 1.0 {
                    for frame in frames.iter_mut() {
                        *frame *= gain;
                    }
                }
                if !fader.volume.done() {
                    fader.volume.advance(step * advancing as f64);
                }
            } else {
                for (offset, frame) in frames.iter_mut().enumerate() {
                    let gain = fader.gain.value();
                    if gain == 0.0 { *frame = Frame::ZERO; }
                    else if gain != 1.0 { *frame *= gain; }
                    if offset < advancing {
                        fader.gain.advance(step);
                        fader.volume.advance(step);
                    }
                }
            }
            if let Some(sends) = &mut self.sends && advancing != 0 {
                sends.tap(false, &frames[..advancing], send_buses, clock, boundary, editor_muted);
            }
            if advancing != 0 && (taps[index].is_some() || self.ducking.is_some()) {
                let active = &mut frames[..advancing];
                // A group keys other groups with its post-fader, pre-ducking signal.
                if let Some(tap) = &mut taps[index] && !editor_muted { tap.write(clock, active, boundary); }
                if let Some(ducking) = &mut self.ducking && let Some(source) = duck_source && let Some(key) = &taps[*source] {
                    ducking.process(active, key, clock, boundary);
                }
            }
            fader.snapshot_time.advance(step * advancing as f64);
            control.publish(index, *fader);
            if reader.is_some() {
                control.clock.fetch_add(frames.len() as u64, Relaxed);
                control.snapshot_mask.store(render.transitioning(), Release);
            }
        }
        if *scene_gate && control.latched_editor_mute.load(Relaxed) { frames.fill(Frame::ZERO); }
    }
}

impl AudioEngine {
    pub fn mixer_group_volume(&self, id: MixerGroupId) -> Option<f32> { self.mixer.group_state(id).map(|state| state.volume) }
    pub fn mixer_group_muted(&self, id: MixerGroupId) -> Option<bool> { self.mixer.group_state(id).map(|state| state.muted) }

    pub fn set_mixer_group_volume(&mut self, id: MixerGroupId, volume: f32, fade_seconds: f64) -> Result<(), AudioError> {
        self.mixer.set_group(id, Some(sanitize_gain(volume).max(0.0)), None, duration_frames(fade_seconds))
    }

    pub fn set_mixer_group_muted(&mut self, id: MixerGroupId, muted: bool, fade_seconds: f64) -> Result<(), AudioError> {
        self.mixer.set_group(id, None, Some(muted), duration_frames(fade_seconds))
    }

    pub fn active_mixer_snapshot(&self) -> (MixerSnapshotId, &str) {
        let snapshot = &self.mixer.asset.snapshots[self.mixer.snapshot];
        (snapshot.id, &snapshot.name)
    }

    pub fn is_snapshot_transitioning(&self) -> bool { self.mixer.transitioning() }

    pub fn mixer_snapshot_transition(&self) -> Option<(&str, &str, f32, MixerCurve)> {
        let from = self.mixer.snapshot_from.as_deref()?;
        let (progress, curve) = self.mixer.snapshot_progress()?;
        Some((from, self.active_mixer_snapshot().1, progress, curve))
    }

    pub fn mixer_group_target_volume(&self, id: MixerGroupId) -> Option<f32> { self.mixer.group_target(id).map(|state| state.volume) }

    pub fn mixer_group_live_gain(&self, id: MixerGroupId) -> Option<f32> { self.mixer.group_live_gain(id) }

    fn snapshot_index(&self, key: &str) -> Option<usize> {
        let snapshots = &self.mixer.asset.snapshots;
        if matches!(key.len(), 32 | 36) && let Ok(guid) = key.parse::<me_base::AssetGuid>()
            && let Some(index) = snapshots.iter().position(|snapshot| snapshot.id.0 == guid) {
            return Some(index);
        }
        snapshots.iter().position(|snapshot| snapshot.name == key)
            .or_else(|| snapshots.iter().position(|snapshot| snapshot.name.eq_ignore_ascii_case(key)))
    }

    pub fn mixer_snapshot(&self, key: &str) -> Option<(MixerSnapshotId, &str)> {
        let snapshot = &self.mixer.asset.snapshots[self.snapshot_index(key)?];
        Some((snapshot.id, &snapshot.name))
    }

    pub fn transition_to_snapshot(&mut self, key: &str, duration_seconds: f64, curve: MixerCurve) -> Result<(), AudioError> {
        let Some(index) = self.snapshot_index(key) else {
            if self.mixer_diagnostics.snapshots.insert(key.to_ascii_lowercase()) { tracing::warn!(snapshot = key, "unknown audio mixer snapshot"); }
            return Err(AudioError::SnapshotNotFound(key.into()));
        };
        let frames = duration_frames(duration_seconds);
        self.mixer.snapshot_from = (frames != 0).then(|| self.active_mixer_snapshot().1.to_owned());
        self.mixer.snapshot = index;
        self.mixer.queue_snapshot(frames, curve);
        Ok(())
    }
}

pub(crate) fn snapshot_states(asset: &AudioMixerAsset, index: usize) -> [BusState; MAX_MIXER_GROUPS] {
    let snapshot = &asset.snapshots[index];
    let mut states = [BusState::default(); MAX_MIXER_GROUPS];
    for (slot, group) in asset.groups.iter().enumerate() {
        let value = snapshot.overrides.get(&group.id);
        states[slot] = BusState { volume: value.map_or(group.volume, |over| over.volume), muted: value.and_then(|over| over.muted).unwrap_or(group.muted) };
    }
    states
}
