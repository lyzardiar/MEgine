//! Bounded fixed-step inputs for opt-in render mirrors. CPU state owns admission and gameplay.

use super::{Emitter, ParticleSimulation2D};
use crate::{ParticleLightMode2D, ParticleSimulationBackend2D, ParticleSystem2D};
use me_base::Mat4;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};

/// Maximum per-emitter capacity supported by 2D GPU particle compute mirrors.
pub const MAX_GPU_MIRROR_PARTICLES: u32 = 16_384;
const MAX_PENDING_STEPS: usize = 32;
static NEXT_MIRROR: AtomicU64 = AtomicU64::new(1);

pub fn gpu_mirror_block_reason(config: &ParticleSystem2D) -> Option<&'static str> {
    if !config.enabled || !config.play_on_awake { return Some("Requires Enabled and Play On Awake"); }
    if config.prewarm || config.trigger_only || !config.sub_emitters.is_empty() { return Some("Prewarm, triggers and sub-emitters use CPU"); }
    if !config.ring_buffer.is_disabled() || config.trails.is_some() { return Some("Ring buffers and trails use CPU"); }
    if config.collision != Default::default() || !config.noise.is_default() || !config.limit_velocity.is_default() {
        return Some("Collision, noise and limit velocity use CPU");
    }
    if config.flipbook.enabled { return Some("Flipbooks use CPU"); }
    if config.light_mode != ParticleLightMode2D::Unlit { return Some("Lit particles use CPU"); }
    if config.max_particles > MAX_GPU_MIRROR_PARTICLES { return Some("More than 16384 particles uses CPU"); }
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
    pub cpu_demand_before: u32,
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
        Ok(Self {
            id: NEXT_MIRROR.fetch_add(1, Ordering::Relaxed),
            key,
            generation: session.generation,
            seed: session.seed,
            config: emitter.config.clone(),
            failure: None,
            last: None,
            steps: VecDeque::new(),
        })
    }

    fn reject(&mut self, reason: &'static str) {
        if self.failure.is_none() {
            self.failure = Some(reason);
        }
        self.steps.clear();
    }

    fn begin(&mut self, emitter: Option<&Emitter>, explicit: bool) -> Option<(u64, u64)> {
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

    fn finish(&mut self, emitter: &Emitter, base_ordinal: u64, spawned: u64, cpu_demand_before: u32) {
        let session = emitter.session.as_ref().expect("mirror emitter remains attached during a fixed step");
        if session.frame == self.last.map_or(0, |step| step.frame) { return; }
        if self.steps.len() >= MAX_PENDING_STEPS || emitter.dynamic_diagnostic.is_some() {
            self.reject("GPU preview missed fixed steps or the CPU reported invalid particles");
            return;
        }
        let step = ParticleGpuMirrorStep2D {
            frame: session.frame,
            plane: emitter.plane.unwrap().matrix(),
            base_ordinal,
            births: (session.stats.spawned - spawned) as u32,
            alive: session.stats.alive,
            spawned: session.stats.spawned,
            cpu_demand_before,
        };
        self.last = Some(step);
        self.steps.push_back(step);
    }

    pub fn pop_step(&mut self) -> Option<ParticleGpuMirrorStep2D> { self.steps.pop_front() }
    pub fn steps_pending(&self) -> bool { !self.steps.is_empty() }
}

pub(super) struct PendingMirrorStep {
    key: u64,
    base_ordinal: u64,
    spawned: u64,
    cpu_demand_before: u32,
}

#[derive(Default)]
pub(super) struct GpuMirrorRegistry2D {
    mirrors: BTreeMap<u64, ParticleGpuMirrorJournal2D>,
    primary: Option<u64>,
}

impl GpuMirrorRegistry2D {
    pub(super) fn clear(&mut self) {
        self.mirrors.clear();
        self.primary = None;
    }

    pub(super) fn reject_key(&mut self, key: u64, reason: &'static str) {
        if let Some(journal) = self.mirrors.get_mut(&key) {
            journal.reject(reason);
        }
    }

    pub(super) fn reject_incompatible(&mut self, key: u64) {
        self.reject_key(key, "Emitter settings or transform changed incompatibly");
    }

    pub(super) fn reject_restarted(&mut self, key: u64) {
        self.reject_key(key, "Emitter restarted or stopped; GPU preview needs a fresh Play");
    }

    pub(super) fn reject_removed(&mut self, key: u64) {
        self.reject_key(key, "The emitter was removed");
    }

    pub(super) fn reject_cleared(&mut self, key: u64) {
        self.reject_key(key, "Emitter cleared; GPU preview needs a fresh Play");
    }

    pub(super) fn begin_step(&mut self, emitters: &HashMap<u64, Emitter>, pending: &HashMap<u64, Vec<u32>>) -> Vec<PendingMirrorStep> {
        if self.mirrors.is_empty() { return Vec::new(); }
        let mut steps = Vec::with_capacity(self.mirrors.len());
        for (&key, journal) in &mut self.mirrors {
            if let Some((base_ordinal, spawned)) = journal.begin(emitters.get(&key), pending.contains_key(&key)) {
                steps.push(PendingMirrorStep { key, base_ordinal, spawned, cpu_demand_before: 0 });
            }
        }
        steps
    }

    pub(super) fn note_emitted(steps: &mut [PendingMirrorStep], key: u64, emitted: usize, cpu_demand_before: &mut u32) {
        if let Some(entry) = steps.iter_mut().find(|entry| entry.key == key) {
            entry.cpu_demand_before = *cpu_demand_before;
            *cpu_demand_before = 0;
        } else {
            *cpu_demand_before = cpu_demand_before.saturating_add(emitted.min(u32::MAX as usize) as u32);
        }
    }

    pub(super) fn finish_step(&mut self, emitters: &HashMap<u64, Emitter>, steps: Vec<PendingMirrorStep>) {
        if steps.is_empty() { return; }
        for entry in steps {
            if let (Some(journal), Some(emitter)) = (self.mirrors.get_mut(&entry.key), emitters.get(&entry.key)) {
                journal.finish(emitter, entry.base_ordinal, entry.spawned, entry.cpu_demand_before);
            }
        }
    }
}

impl ParticleSimulation2D {
    pub fn enable_gpu_mirror(&mut self, key: u64) -> Result<(), &'static str> {
        let emitter = self.emitters.get(&key).ok_or("Invalid GPU preview emitter")?;
        let journal = ParticleGpuMirrorJournal2D::new(key, emitter)?;
        self.gpu_mirrors.mirrors.clear();
        self.gpu_mirrors.mirrors.insert(key, journal);
        self.gpu_mirrors.primary = Some(key);
        Ok(())
    }

    pub fn enable_gpu_mirror_for(&mut self, key: u64) -> Result<(), &'static str> {
        let emitter = self.emitters.get(&key).ok_or("Invalid GPU preview emitter")?;
        let journal = ParticleGpuMirrorJournal2D::new(key, emitter)?;
        self.gpu_mirrors.mirrors.insert(key, journal);
        if self.gpu_mirrors.primary.is_none() {
            self.gpu_mirrors.primary = Some(key);
        }
        Ok(())
    }

    pub fn remove_gpu_mirror(&mut self, key: u64) -> bool {
        let removed = self.gpu_mirrors.mirrors.remove(&key).is_some();
        if removed && self.gpu_mirrors.primary == Some(key) {
            self.gpu_mirrors.primary = self.gpu_mirrors.mirrors.keys().next().copied();
        }
        removed
    }

    pub fn clear_gpu_mirrors(&mut self) { self.gpu_mirrors.clear(); }

    pub fn sync_gpu_mirrors(&mut self, keys: &BTreeSet<u64>) {
        self.gpu_mirrors.mirrors.retain(|key, _| keys.contains(key));
        if self.gpu_mirrors.primary.is_some_and(|key| !self.gpu_mirrors.mirrors.contains_key(&key)) {
            self.gpu_mirrors.primary = self.gpu_mirrors.mirrors.keys().next().copied();
        }
        for &key in keys {
            if self.gpu_mirrors.mirrors.contains_key(&key) { continue; }
            if let Some(emitter) = self.emitters.get(&key)
                && let Ok(journal) = ParticleGpuMirrorJournal2D::new(key, emitter)
            {
                self.gpu_mirrors.mirrors.insert(key, journal);
            }
        }
        if self.gpu_mirrors.primary.is_none() {
            self.gpu_mirrors.primary = self.gpu_mirrors.mirrors.keys().next().copied();
        }
    }

    pub fn gpu_mirror_keys(&self) -> Vec<u64> {
        self.gpu_mirrors.mirrors.keys().copied().collect()
    }

    pub fn gpu_mirror_journal_for(&self, key: u64) -> Option<&ParticleGpuMirrorJournal2D> {
        self.gpu_mirrors.mirrors.get(&key)
    }

    pub fn gpu_mirror_journal_for_mut(&mut self, key: u64) -> Option<&mut ParticleGpuMirrorJournal2D> {
        self.gpu_mirrors.mirrors.get_mut(&key)
    }

    pub fn gpu_mirror_journals_mut(&mut self) -> impl Iterator<Item = &mut ParticleGpuMirrorJournal2D> {
        self.gpu_mirrors.mirrors.values_mut()
    }

    pub fn gpu_eligible_keys(&self, include_auto: bool) -> BTreeSet<u64> {
        self.emitters
            .iter()
            .filter(|(_, emitter)| {
                emitter.eligible()
                    && match emitter.config.simulation_backend {
                        ParticleSimulationBackend2D::Gpu => true,
                        ParticleSimulationBackend2D::Auto => include_auto,
                        ParticleSimulationBackend2D::Cpu => false,
                    }
                    && emitter.config.validate().is_ok()
                    && gpu_mirror_block_reason(&emitter.config).is_none()
            })
            .map(|(&key, _)| key)
            .collect()
    }

    pub fn gpu_mirror(&self) -> Option<&ParticleGpuMirrorJournal2D> {
        self.gpu_mirrors.primary
            .and_then(|key| self.gpu_mirrors.mirrors.get(&key))
            .or_else(|| self.gpu_mirrors.mirrors.values().next())
    }

    pub fn gpu_mirror_mut(&mut self) -> Option<&mut ParticleGpuMirrorJournal2D> {
        let key = self.gpu_mirrors.primary
            .filter(|key| self.gpu_mirrors.mirrors.contains_key(key))
            .or_else(|| self.gpu_mirrors.mirrors.keys().next().copied())?;
        self.gpu_mirrors.mirrors.get_mut(&key)
    }

    pub fn disable_gpu_mirror(&mut self) { self.gpu_mirrors.clear(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EmitterInput2D, ParticleBurst, ParticleFlipbook2D};
    use me_base::AssetGuid;

    fn simulation(config: &ParticleSystem2D) -> ParticleSimulation2D {
        let mut simulation = ParticleSimulation2D::new(1.0 / 60.0).unwrap();
        simulation.sync_inputs([EmitterInput2D { key: 1, hierarchy_order: 0, hierarchy_active: true, config, world_transform: Mat4::IDENTITY }]);
        simulation
    }

    fn input(key: u64, hierarchy_order: u32, config: &ParticleSystem2D) -> EmitterInput2D<'_> {
        EmitterInput2D { key, hierarchy_order, hierarchy_active: true, config, world_transform: Mat4::IDENTITY }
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
        assert_eq!((step.frame, step.base_ordinal, step.births, step.cpu_demand_before), (1, 0, 2, 0));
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

    #[test]
    fn multi_emitter_mirrors_textured_and_solid_while_blocking_flipbook() {
        let solid_a = ParticleSystem2D {
            rate_per_second: 0.0,
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 3 }],
            simulation_backend: ParticleSimulationBackend2D::Gpu,
            ..Default::default()
        };
        let textured = ParticleSystem2D {
            rate_per_second: 0.0,
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 4 }],
            sprite_guid: Some(AssetGuid::from_bytes([7; 16])),
            sprite_path: "assets/spark.png".into(),
            sprite_slice_id: 2,
            simulation_backend: ParticleSimulationBackend2D::Gpu,
            ..Default::default()
        };
        let solid_b = ParticleSystem2D {
            rate_per_second: 0.0,
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }],
            simulation_backend: ParticleSimulationBackend2D::Auto,
            ..Default::default()
        };
        let flipbook = ParticleSystem2D {
            rate_per_second: 0.0,
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 5 }],
            flipbook: ParticleFlipbook2D { enabled: true, ..Default::default() },
            simulation_backend: ParticleSimulationBackend2D::Gpu,
            ..Default::default()
        };
        let mut sim = ParticleSimulation2D::new(1.0 / 60.0).unwrap();
        sim.sync_inputs([
            input(10, 0, &solid_a),
            input(20, 1, &flipbook),
            input(30, 2, &textured),
            input(40, 3, &solid_b),
        ]);

        assert!(gpu_mirror_block_reason(&textured).is_none());
        assert_eq!(gpu_mirror_block_reason(&flipbook), Some("Flipbooks use CPU"));
        assert_eq!(sim.gpu_eligible_keys(false), BTreeSet::from([10, 30]));
        assert_eq!(sim.gpu_eligible_keys(true), BTreeSet::from([10, 30, 40]));

        let eligible = sim.gpu_eligible_keys(true);
        sim.sync_gpu_mirrors(&eligible);
        assert_eq!(sim.gpu_mirror_keys(), vec![10, 30, 40]);
        assert!(sim.enable_gpu_mirror_for(20).is_err());

        sim.step();
        let s10 = sim.gpu_mirror_journal_for_mut(10).unwrap().pop_step().unwrap();
        let s30 = sim.gpu_mirror_journal_for_mut(30).unwrap().pop_step().unwrap();
        let s40 = sim.gpu_mirror_journal_for_mut(40).unwrap().pop_step().unwrap();
        assert_eq!((s10.frame, s10.base_ordinal, s10.births, s10.alive, s10.cpu_demand_before), (1, 0, 3, 3, 0));
        // Emitter 20 stays on CPU and emits 5 particles between 10 and 30 in hierarchy order.
        assert_eq!((s30.frame, s30.base_ordinal, s30.births, s30.alive, s30.cpu_demand_before), (1, 0, 4, 4, 5));
        assert_eq!((s40.frame, s40.base_ordinal, s40.births, s40.alive, s40.cpu_demand_before), (1, 0, 2, 2, 0));
        assert_eq!(sim.stats(20).unwrap().alive, 5);
    }

    #[test]
    fn partial_invalidation_only_fails_affected_emitter_journal() {
        let base = ParticleSystem2D {
            rate_per_second: 0.0,
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }],
            simulation_backend: ParticleSimulationBackend2D::Gpu,
            ..Default::default()
        };
        let edited = ParticleSystem2D { start_speed: [3.0; 2], ..base.clone() };
        let mut sim = ParticleSimulation2D::new(1.0 / 60.0).unwrap();
        sim.sync_inputs([input(1, 0, &base), input(2, 1, &base), input(3, 2, &base)]);
        sim.enable_gpu_mirror_for(1).unwrap();
        sim.enable_gpu_mirror_for(2).unwrap();
        sim.enable_gpu_mirror_for(3).unwrap();

        sim.step();
        assert!(sim.restart(2));
        assert!(sim.gpu_mirror_journal_for(2).unwrap().failure.is_some());
        assert!(sim.gpu_mirror_journal_for(1).unwrap().failure.is_none());
        assert!(sim.gpu_mirror_journal_for(3).unwrap().failure.is_none());

        sim.sync_inputs([input(1, 0, &edited), input(2, 1, &base), input(3, 2, &base)]);
        assert!(sim.gpu_mirror_journal_for(1).unwrap().failure.is_some());
        assert!(sim.gpu_mirror_journal_for(3).unwrap().failure.is_none());

        sim.step();
        let steps_3: Vec<_> = std::iter::from_fn(|| sim.gpu_mirror_journal_for_mut(3).unwrap().pop_step()).collect();
        assert_eq!(steps_3.len(), 2);
        assert_eq!((steps_3[0].frame, steps_3[1].frame), (1, 2));
        assert_eq!(sim.gpu_mirror_journals_mut().filter(|j| j.failure.is_none()).count(), 1);
    }

    #[test]
    fn sync_gpu_mirrors_adds_and_removes_entries_cleanly() {
        let cfg = ParticleSystem2D {
            rate_per_second: 0.0,
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }],
            simulation_backend: ParticleSimulationBackend2D::Gpu,
            ..Default::default()
        };
        let mut sim = ParticleSimulation2D::new(1.0 / 60.0).unwrap();
        sim.sync_inputs([input(1, 0, &cfg), input(2, 1, &cfg), input(3, 2, &cfg)]);
        sim.sync_gpu_mirrors(&BTreeSet::from([1, 2]));
        assert_eq!(sim.gpu_mirror_keys(), vec![1, 2]);
        sim.step();
        // Keep key 2 (with its pending step), drop key 1, and add key 3 (now at F1 so skipped).
        sim.sync_gpu_mirrors(&BTreeSet::from([2, 3]));
        assert_eq!(sim.gpu_mirror_keys(), vec![2]);
        assert!(sim.gpu_mirror_journal_for(2).unwrap().steps_pending());
        assert!(sim.remove_gpu_mirror(2));
        assert!(!sim.remove_gpu_mirror(2));
        assert!(sim.gpu_mirror_keys().is_empty());
        sim.clear_gpu_mirrors();
        assert!(sim.gpu_mirror().is_none());
    }

    #[test]
    fn simulation_backend_round_trips_and_admits_16384_particles() {
        let default_cfg = ParticleSystem2D::default();
        assert_eq!(default_cfg.simulation_backend, ParticleSimulationBackend2D::Cpu);
        let default_ron = ron::to_string(&default_cfg).unwrap();
        assert!(!default_ron.contains("simulation_backend"));
        assert_eq!(ron::from_str::<ParticleSystem2D>(&default_ron).unwrap().simulation_backend, ParticleSimulationBackend2D::Cpu);

        for backend in [ParticleSimulationBackend2D::Cpu, ParticleSimulationBackend2D::Auto, ParticleSimulationBackend2D::Gpu] {
            let cfg = ParticleSystem2D {
                simulation_backend: backend,
                max_particles: MAX_GPU_MIRROR_PARTICLES,
                ..Default::default()
            };
            assert_eq!(cfg.validate(), Ok(()));
            assert!(gpu_mirror_block_reason(&cfg).is_none());
            let ron = ron::to_string(&cfg).unwrap();
            assert_eq!(ron::from_str::<ParticleSystem2D>(&ron).unwrap(), cfg);
            let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&cfg).unwrap();
            assert_eq!(rkyv::from_bytes::<ParticleSystem2D, rkyv::rancor::Error>(&bytes).unwrap(), cfg);
        }

        let over = ParticleSystem2D { max_particles: MAX_GPU_MIRROR_PARTICLES + 1, ..Default::default() };
        assert!(gpu_mirror_block_reason(&over).is_some());
    }
}
