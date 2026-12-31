use crate::{AudioError, MixerGroupId, MixerGroupRef, mixer_graph::{Mixer, RenderGate}, headless_backend::MIX_BLOCK, mixer_snapshot::RenderControl, render_sound::RenderSound};
use kira::{Frame, info::Info, sound::{Sound, SoundData}};
use me_project::audio_mixer::MAX_MIXER_GROUPS;
use std::{collections::BTreeMap, convert::Infallible, sync::{Arc, Mutex, atomic::{AtomicU8, AtomicU64, Ordering::{Acquire, Relaxed, Release}}}};

pub(crate) type VoicePcm = Arc<Mutex<RenderSound>>;

/// Each destination sees the same rendered block. Only the first destination
/// consumes the source, including its stream reader, resampler and loop cursor.
pub(crate) struct VoiceRouting {
    render: Arc<RenderControl>,
    pcm: VoicePcm,
    preview: bool,
    request: AtomicU64,
    cache: Mutex<RouteBlock>,
}

struct RouteBlock {
    clock: Option<u64>,
    ready: u64,
    target: usize,
    elapsed: f64,
    duration: u64,
    from: [f32; MAX_MIXER_GROUPS],
    mix: [f32; MAX_MIXER_GROUPS],
    frames: [Frame; MIX_BLOCK],
    phase: [f32; MIX_BLOCK],
}

impl VoiceRouting {
    pub fn new(render: Arc<RenderControl>, pcm: VoicePcm, initial: usize, preview: bool) -> Arc<Self> {
        let mut mix = [0.0; MAX_MIXER_GROUPS];
        mix[initial] = 1.0;
        Arc::new(Self {
            render, pcm, preview, request: AtomicU64::new(initial as u64),
            cache: Mutex::new(RouteBlock {
                clock: None, ready: 0, target: initial, elapsed: 0.0, duration: 0,
                from: mix, mix, frames: [Frame::ZERO; MIX_BLOCK], phase: [1.0; MIX_BLOCK],
            }),
        })
    }

    pub fn select(&self, slot: usize, frames: u64) { self.request.store((frames << 6) | slot as u64, Release); }
}

const RELEASED: u8 = 0;
const PINNED: u8 = 1;
const RETIRED: u8 = 2;

struct RouteTicket(AtomicU8);

impl RouteTicket {
    fn new() -> Arc<Self> { Arc::new(Self(AtomicU8::new(PINNED))) }
    fn pin(&self) -> bool { self.0.compare_exchange(RELEASED, PINNED, Acquire, Relaxed) != Err(RETIRED) }
    fn release(&self) { self.0.store(RELEASED, Release); }
    fn retire(&self) -> bool { self.0.compare_exchange(RELEASED, RETIRED, Release, Relaxed).is_ok() }
}

pub(crate) struct RouteSound {
    routing: Arc<VoiceRouting>,
    gate: Arc<RenderGate>,
    slot: usize,
    ticket: Arc<RouteTicket>,
}

impl SoundData for RouteSound {
    type Error = Infallible;
    type Handle = ();
    fn into_sound(self) -> Result<(Box<dyn Sound>, ()), Infallible> { Ok((Box::new(self), ())) }
}

impl Sound for RouteSound {
    fn on_start_processing(&mut self) {
        let Some(_rendering) = self.gate.enter() else { return; };
        if let Ok(mut cache) = self.routing.cache.try_lock() { cache.ready |= 1 << self.slot; }
    }

    fn process(&mut self, out: &mut [Frame], dt: f64, _: &Info) {
        let Some(_rendering) = self.gate.enter_rendering() else { out.fill(Frame::ZERO); return; };
        let channel = self.slot;
        let routing = &self.routing;
        let clock = routing.render.clock.load(Relaxed);
        let solo_mask = routing.render.latched_solo.load(Relaxed);
        let advancing = if routing.preview { out.len() } else { routing.render.active_frames(out.len(), dt) };
        let Ok(mut cache) = routing.cache.try_lock() else { out.fill(Frame::ZERO); return; };
        let block = &mut *cache;
        if block.clock != Some(clock) {
            let request = routing.request.load(Acquire);
            if advancing > 0 {
                let Ok(mut pcm) = routing.pcm.try_lock() else { out.fill(Frame::ZERO); return; };
                pcm.process(&mut block.frames[..advancing], dt);
            }
            block.clock = Some(clock);
            let target = (request & 63) as usize;
            if target != block.target && block.ready & (1 << target) != 0 {
                block.from = block.mix;
                block.target = target;
                block.duration = request >> 6;
                block.elapsed = 0.0;
            }
            block.frames[advancing..out.len()].fill(Frame::ZERO);
            let step = dt * f64::from(crate::MOCK_SAMPLE_RATE);
            for (offset, phase) in block.phase[..out.len()].iter_mut().enumerate() {
                *phase = if block.duration == 0 { 1.0 } else { (block.elapsed / block.duration as f64) as f32 };
                if offset < advancing { block.elapsed = (block.elapsed + step).min(block.duration as f64); }
            }
            let phase = if block.duration == 0 { 1.0 } else { (block.elapsed / block.duration as f64) as f32 };
            if phase >= 1.0 {
                block.mix.fill(0.0);
                block.mix[block.target] = 1.0;
            } else {
                for (index, weight) in block.mix.iter_mut().enumerate() {
                    *weight = block.from[index] * (1.0 - phase) + if index == block.target { phase } else { 0.0 };
                }
            }
        }

        if !routing.preview && solo_mask & (1 << channel) == 0 {
            out.fill(Frame::ZERO);
            return;
        }
        let start = block.from[channel];
        for (index, output) in out.iter_mut().enumerate() {
            let phase = block.phase[index];
            let gain = start * (1.0 - phase) + if channel == block.target { phase } else { 0.0 };
            *output = if gain == 0.0 { Frame::ZERO } else if gain == 1.0 { block.frames[index] } else { block.frames[index] * gain };
        }
    }

    fn finished(&self) -> bool {
        let Some(_rendering) = self.gate.enter() else { return false; };
        let Ok(pcm) = self.routing.pcm.try_lock() else { return false; };
        if pcm.finished() { return true; }
        let Ok(mut cache) = self.routing.cache.try_lock() else { return false; };
        if cache.mix[self.slot] == 0.0 && self.ticket.retire() {
            cache.ready &= !(1 << self.slot);
            return true;
        }
        false
    }
}


pub(crate) struct ActiveRoute {
    pub pcm: VoicePcm,
    routing: Arc<VoiceRouting>,
    pub group: MixerGroupId,
    outputs: BTreeMap<MixerGroupId, Arc<RouteTicket>>,
    pub binding: Option<MixerGroupRef>,
    preview: bool,
}

impl ActiveRoute {
    pub fn new(mixer: &Mixer, pcm: VoicePcm, group: MixerGroupId, binding: Option<MixerGroupRef>, preview: bool) -> Self {
        let routing = mixer.routing(pcm.clone(), mixer.slot(group).unwrap(), preview);
        Self { pcm, routing, group, outputs: BTreeMap::from([(group, RouteTicket::new())]), binding, preview }
    }

    fn output(&self, mixer: &Mixer, group: MixerGroupId, ticket: Arc<RouteTicket>) -> RouteSound {
        RouteSound { routing: self.routing.clone(), gate: mixer.render_gate.clone(), slot: mixer.slot(group).unwrap(), ticket }
    }

    pub fn attach(&self, mixer: &mut Mixer) -> Result<(), AudioError> {
        for (&group, ticket) in &self.outputs {
            if ticket.0.load(Acquire) != RETIRED {
                mixer.play(group, self.preview, self.output(mixer, group, ticket.clone()))?;
            }
        }
        Ok(())
    }

    pub fn select(&mut self, mixer: &mut Mixer, group: MixerGroupId, frames: u64) -> Result<(), AudioError> {
        if !self.outputs.get(&group).is_some_and(|ticket| ticket.pin()) {
            let ticket = RouteTicket::new();
            mixer.play(group, self.preview, self.output(mixer, group, ticket.clone()))?;
            self.outputs.insert(group, ticket);
        }
        self.routing.select(mixer.slot(group).unwrap(), frames);
        self.outputs[&self.group].release();
        self.group = group;
        Ok(())
    }
}
