//! Bounded fixed-step inputs for an opt-in render mirror. CPU state owns admission and gameplay.

use super::{Emitter, ParticleSimulation2D};
use crate::{ParticleLightMode2D, ParticleSystem2D};
use me_base::Mat4;
use std::{collections::VecDeque, sync::atomic::{AtomicU64, Ordering}};

const MAX_PENDING_STEPS: usize = 32;
static NEXT_MIRROR: AtomicU64 = AtomicU64::new(1);

pub fn gpu_mirror_block_reason(config: &ParticleSystem2D) -> Option<&'static str> {
    if !config.enabled || !config.play_on_awake { return Some("Requires Enabled and Play On Awake"); }
    if config.prewarm || config.trigger_only || !config.sub_emitters.is_empty() { return Some("Prewarm, triggers and sub-emitters use CPU"); }
    if !config.ring_buffer.is_disabled() || config.trails.is_some() { return Some("Ring buffers and trails use CPU"); }
    if config.collision != Default::default() || !config.noise.is_default() || !config.limit_velocity.is_default() {
        return Some("Collision, noise and limit velocity use CPU");
    }
    if !config.flipbook.is_default() || config.sprite_guid.is_some() || !config.sprite_path.is_empty() || config.sprite_slice_id != 0 {
        return Some("Sprites and flipbooks use CPU");
    }
    if config.light_mode != ParticleLightMode2D::Unlit { return Some("Lit particles use CPU"); }
    if config.max_particles > 4096 { return Some("More than 4096 particles uses CPU"); }
    None
}

#[derive(Clone, Copy)]
pub struct ParticleGpuMirrorStep2D {
    pub frame: u64,
    pub plane: Mat4,
    pub base_ordinal: u64,
    pub births: u32,
    pub alive: usize,
    pub spawned: u64,
}

pub struct ParticleGpuMirrorJournal2D {
    pub id: u64,
    pub key: u64,
    pub generation: u64,
    pub seed: u32,
    pub config: ParticleSystem2D,
    pub failure: Option<&'static str>,
    pub last: Option<ParticleGpuMirrorStep2D>,
    steps: VecDeque<ParticleGpuMirrorStep2D>,
}

impl ParticleGpuMirrorJournal2D {
    fn new(key: u64, emitter: &Emitter) -> Result<Self, &'static str> {
        if emitter.config.validate().is_err() { return Err("Invalid particle settings"); }
        if let Some(reason) = gpu_mirror_block_reason(&emitter.config) { return Err(reason); }
        let session = emitter.session.as_ref().filter(|s| s.running && !s.manual && s.frame == 0 && s.stats.requested == 0)
            .ok_or("The GPU preview requires an active emitter at Play start")?;
        Ok(Self { id: NEXT_MIRROR.fetch_add(1, Ordering::Relaxed), key, generation: session.generation, seed: session.seed,
            config: emitter.config.clone(), failure: None, last: None, steps: VecDeque::new() })
    }

    fn reject(&mut self, reason: &'static str) {
        self.failure = Some(reason);
        self.steps.clear();
    }

    pub(super) fn begin(&mut self, emitter: Option<&Emitter>, explicit: bool) -> Option<(u64, u64)> {
        if self.failure.is_some() { return None; }
        if explicit || emitter.is_some_and(|e| e.pending_emit_count > 0) {
            self.reject("Explicit or scripted Emit uses CPU");
            return None;
        }
        let Some(emitter) = emitter else {
            self.reject("The emitter was removed");
            return None;
        };
        let Some(session) = emitter.session.as_ref().filter(|s| s.generation == self.generation && !s.manual) else {
            self.reject("Emitter restarted or stopped; GPU preview needs a fresh Play");
            return None;
        };
        if self.config != emitter.config || emitter.plane.is_none() || emitter.dynamic_diagnostic.is_some() {
            self.reject("Emitter settings or transform changed incompatibly");
            return None;
        }
        let (frame, alive) = self.last.map_or((0, 0), |step| (step.frame, step.alive));
        if session.frame != frame || session.stats.alive != alive {
            self.reject("Fixed steps are out of sync; restart Play");
            return None;
        }
        Some((session.stats.requested, session.stats.spawned))
    }

    pub(super) fn finish(&mut self, emitter: &Emitter, (base_ordinal, spawned): (u64, u64)) {
        let session = emitter.session.as_ref().expect("mirror emitter remains attached during a fixed step");
        if session.frame == self.last.map_or(0, |step| step.frame) { return; }
        if self.steps.len() >= MAX_PENDING_STEPS || emitter.dynamic_diagnostic.is_some() {
            self.reject("GPU preview missed fixed steps or the CPU reported invalid particles");
            return;
        }
        let step = ParticleGpuMirrorStep2D { frame: session.frame, plane: emitter.plane.unwrap().matrix(),
            base_ordinal, births: (session.stats.spawned - spawned) as u32, alive: session.stats.alive, spawned: session.stats.spawned };
        self.last = Some(step);
        self.steps.push_back(step);
    }

    pub fn pop_step(&mut self) -> Option<ParticleGpuMirrorStep2D> { self.steps.pop_front() }
    pub fn steps_pending(&self) -> bool { !self.steps.is_empty() }
}

impl ParticleSimulation2D {
    pub fn enable_gpu_mirror(&mut self, key: u64) -> Result<(), &'static str> {
        let emitter = self.emitters.get(&key).ok_or("Invalid GPU preview emitter")?;
        self.gpu_mirror = Some(Box::new(ParticleGpuMirrorJournal2D::new(key, emitter)?));
        Ok(())
    }

    pub fn gpu_mirror(&self) -> Option<&ParticleGpuMirrorJournal2D> { self.gpu_mirror.as_deref() }
    pub fn gpu_mirror_mut(&mut self) -> Option<&mut ParticleGpuMirrorJournal2D> { self.gpu_mirror.as_deref_mut() }
    pub fn disable_gpu_mirror(&mut self) { self.gpu_mirror = None; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EmitterInput2D, ParticleBurst};

    fn simulation(config: &ParticleSystem2D) -> ParticleSimulation2D {
        let mut simulation = ParticleSimulation2D::new(1.0 / 60.0).unwrap();
        simulation.sync_inputs([EmitterInput2D { key: 1, hierarchy_order: 0, hierarchy_active: true, config, world_transform: Mat4::IDENTITY }]);
        simulation
    }

    #[test]
    fn gpu_mirror_uses_actual_host_admission_and_preserves_cpu_when_script_emits() {
        let config = ParticleSystem2D { rate_per_second: 0.0, max_particles: 2,
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 5 }], ..Default::default() };
        let mut sim = simulation(&config);
        assert!(sim.gpu_mirror().is_none());
        sim.enable_gpu_mirror(1).unwrap();
        sim.step();
        let step = sim.gpu_mirror_mut().unwrap().pop_step().unwrap();
        assert_eq!((step.frame, step.base_ordinal, step.births), (1, 0, 2));
        assert_eq!((sim.stats(1).unwrap().requested, sim.stats(1).unwrap().alive), (5, 2));
        let _ = sim.queue_emit(1, 1);
        sim.step();
        assert_eq!(sim.gpu_mirror().unwrap().failure, Some("Explicit or scripted Emit uses CPU"));
        assert_eq!(sim.stats(1).unwrap().requested, 6);
    }

    #[test]
    fn gpu_mirror_requires_f0_and_does_not_replay_unbounded_backlog() {
        let mut sim = simulation(&ParticleSystem2D::default());
        sim.step();
        assert!(sim.enable_gpu_mirror(1).is_err());
        assert!(sim.restart(1));
        sim.enable_gpu_mirror(1).unwrap();
        for _ in 0..=MAX_PENDING_STEPS { sim.step(); }
        assert!(sim.gpu_mirror().unwrap().failure.is_some());
        assert!(!sim.gpu_mirror().unwrap().steps_pending());
        assert_eq!(sim.frame(1), Some(MAX_PENDING_STEPS as u64 + 1));
    }
}
