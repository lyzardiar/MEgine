use std::collections::{HashMap, HashSet, VecDeque};

use bevy_ecs::prelude::Component;
use me_base::Mat4;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

use crate::emission::EmissionSchedule;
use crate::{ParticleModules3D, ParticleSystem3D};

/// Author-selected simulation backend for a 3D particle emitter.
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleSimulationBackend3D {
    #[default]
    Auto,
    Cpu,
    Gpu,
}

/// Effective simulation backend resolved at runtime.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParticleActiveBackend3D {
    Cpu,
    Gpu,
}

/// Active backend and optional fallback explanation for Inspector/diagnostics.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParticleBackendDecision3D {
    pub active: ParticleActiveBackend3D,
    pub fallback_reason: Option<String>,
}

impl ParticleBackendDecision3D {
    pub fn gpu() -> Self {
        Self { active: ParticleActiveBackend3D::Gpu, fallback_reason: None }
    }

    pub fn cpu(reason: Option<String>) -> Self {
        Self { active: ParticleActiveBackend3D::Cpu, fallback_reason: reason }
    }
}

/// Returns a human-readable reason if the emitter uses modules unsupported by GPU compute.
pub fn unsupported_gpu_module_reason_3d(modules: Option<&ParticleModules3D>) -> Option<&'static str> {
    let modules = modules?;
    if modules.collision.enabled { return Some("ParticleCollision3D"); }
    if modules.mesh.is_some() { return Some("mesh emission"); }
    if modules.render_mesh.is_some() { return Some("mesh rendering"); }
    if modules.flipbook.is_active() { return Some("flipbook module"); }
    if modules.stretch > 0.0 { return Some("stretch module"); }
    None
}

/// Resolves whether a 3D emitter should simulate on GPU or fall back to CPU.
pub fn select_backend_3d(
    config: &ParticleSystem3D,
    modules: Option<&ParticleModules3D>,
    gpu_compute_available: bool,
    is_wasm: bool,
    gpu_fallback_reason: Option<&str>,
) -> ParticleBackendDecision3D {
    if config.simulation_backend == ParticleSimulationBackend3D::Cpu {
        return ParticleBackendDecision3D::cpu(None);
    }
    if is_wasm {
        return ParticleBackendDecision3D::cpu(Some("wasm32 WebGPU compute disabled".into()));
    }
    if let Some(reason) = unsupported_gpu_module_reason_3d(modules) {
        return ParticleBackendDecision3D::cpu(Some(reason.into()));
    }
    if !gpu_compute_available {
        let reason = gpu_fallback_reason.unwrap_or("GPU compute unavailable").to_owned();
        return ParticleBackendDecision3D::cpu(Some(reason));
    }
    if let Some(reason) = gpu_fallback_reason {
        return ParticleBackendDecision3D::cpu(Some(reason.to_owned()));
    }
    ParticleBackendDecision3D::gpu()
}

/// One fixed-step input recorded for a GPU-owned 3D emitter without running CPU particle math.
#[derive(Clone, Debug)]
pub struct ParticleGpuStepRecord3D {
    pub key: u64,
    pub hierarchy_order: u32,
    pub config: ParticleSystem3D,
    pub world_transform: Mat4,
    pub fixed_step: u64,
    pub request_count: u64,
    pub request_base_ordinal: u64,
    pub reset: bool,
}

#[derive(Clone, Debug)]
pub struct ParticleGpuEmitterSnapshot3D {
    pub key: u64,
    pub hierarchy_order: u32,
    pub config: ParticleSystem3D,
    pub world_transform: Mat4,
    pub fixed_step: u64,
    pub requested: u64,
    pub playing: bool,
}

struct TrackedEmitter {
    config: ParticleSystem3D,
    schedule: Option<EmissionSchedule>,
    hierarchy_order: u32,
    world_transform: Mat4,
    eligible: bool,
    playing: bool,
    fixed_step: u64,
    phase: u64,
    requested: u64,
    pending_reset: bool,
    seen_generation: u64,
}

impl TrackedEmitter {
    fn new(config: &ParticleSystem3D, fixed_dt: f64) -> Self {
        let schedule = config.validate().ok().map(|_| EmissionSchedule::new(config.duration, &config.bursts, config.rate_per_second, fixed_dt));
        Self {
            config: config.clone(), schedule, hierarchy_order: u32::MAX, world_transform: Mat4::IDENTITY,
            eligible: false, playing: false, fixed_step: 0, phase: 0, requested: 0, pending_reset: true, seen_generation: 0,
        }
    }

    fn reset_session(&mut self, play: bool) {
        self.playing = play;
        self.fixed_step = 0;
        self.phase = 0;
        self.requested = 0;
        self.pending_reset = true;
    }

    fn pose_valid(world: Mat4, config: &ParticleSystem3D) -> bool {
        if !world.is_finite() { return false; }
        let local = me_base::Vec3::from_array(config.direction).as_dvec3();
        world.as_dmat4().transform_vector3(local).try_normalize().is_some()
            && local.try_normalize().is_some()
    }
}

const MAX_PENDING_STEPS: usize = 32;

/// Lightweight O(1)-per-emitter schedule tracker used when 3D emitters simulate on GPU.
#[derive(Default)]
pub struct ParticleGpuJournal3D {
    owned: HashSet<u64>,
    emitters: HashMap<u64, TrackedEmitter>,
    steps: VecDeque<ParticleGpuStepRecord3D>,
    generation: u64,
    removed: Vec<u64>,
    keys_scratch: Vec<u64>,
    pub(crate) fixed_step: u64,
}

impl ParticleGpuJournal3D {
    fn push_removed(&mut self, key: u64) {
        if !self.removed.contains(&key) {
            self.removed.push(key);
        }
    }

    fn push_step(&mut self, mut record: ParticleGpuStepRecord3D) {
        let max_records = MAX_PENDING_STEPS
            .saturating_mul(self.emitters.len().max(1))
            .min(MAX_PENDING_STEPS * 256);
        while self.steps.len() >= max_records {
            if let Some(evicted) = self.steps.pop_front()
                && evicted.reset
            {
                if let Some(next) = self.steps.iter_mut().find(|r| r.key == evicted.key) {
                    next.reset = true;
                } else if record.key == evicted.key {
                    record.reset = true;
                } else if let Some(emitter) = self.emitters.get_mut(&evicted.key) {
                    emitter.pending_reset = true;
                }
            }
        }
        self.steps.push_back(record);
    }

    pub fn set_owned(&mut self, key: u64, owned: bool) {
        if owned {
            self.owned.insert(key);
        } else {
            self.owned.remove(&key);
            self.emitters.remove(&key);
            self.push_removed(key);
        }
    }

    pub fn is_owned(&self, key: u64) -> bool { self.owned.contains(&key) }
    pub fn owned_keys(&self) -> impl Iterator<Item = u64> + '_ { self.owned.iter().copied() }
    pub fn drain_removed(&mut self) -> Vec<u64> { std::mem::take(&mut self.removed) }
    pub fn drain_steps(&mut self) -> Vec<ParticleGpuStepRecord3D> { self.steps.drain(..).collect() }
    pub fn has_pending_steps(&self) -> bool { !self.steps.is_empty() }
    pub fn pending_step_count(&self) -> usize { self.steps.len() }

    pub fn snapshot(&self, key: u64) -> Option<ParticleGpuEmitterSnapshot3D> {
        let emitter = self.emitters.get(&key)?;
        Some(ParticleGpuEmitterSnapshot3D {
            key, hierarchy_order: emitter.hierarchy_order, config: emitter.config.clone(),
            world_transform: emitter.world_transform, fixed_step: emitter.fixed_step,
            requested: emitter.requested, playing: emitter.playing,
        })
    }

    pub fn snapshots(&self) -> Vec<ParticleGpuEmitterSnapshot3D> {
        let mut out: Vec<_> = self.emitters.keys().filter_map(|&key| self.snapshot(key)).collect();
        out.sort_unstable_by_key(|s| (s.hierarchy_order, s.key));
        out
    }

    pub(crate) fn sync_begin(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    pub(crate) fn sync_input(&mut self, input: crate::EmitterInput3D<'_>, config_maybe_changed: bool, fixed_dt: f64, sync_gen: u64) {
        if !self.owned.contains(&input.key) { return; }
        let mut inserted = false;
        let emitter = self.emitters.entry(input.key).or_insert_with(|| {
            inserted = true;
            TrackedEmitter::new(input.config, fixed_dt)
        });
        let was_eligible = emitter.eligible;
        let config_changed = !inserted && config_maybe_changed && &emitter.config != input.config;
        emitter.seen_generation = sync_gen;
        emitter.hierarchy_order = input.hierarchy_order;
        emitter.world_transform = input.world_transform;
        if config_changed {
            emitter.config.clone_from(input.config);
            emitter.schedule = input.config.validate().ok().map(|_| EmissionSchedule::new(input.config.duration, &input.config.bursts, input.config.rate_per_second, fixed_dt));
        }
        let active = input.hierarchy_active && input.config.enabled && emitter.schedule.is_some();
        emitter.eligible = active && TrackedEmitter::pose_valid(input.world_transform, input.config);
        if !emitter.eligible {
            if emitter.playing { emitter.reset_session(false); }
        } else if inserted || config_changed || !was_eligible {
            let start = emitter.playing || emitter.config.play_on_awake;
            emitter.reset_session(start);
        }
    }

    pub(crate) fn sync_finish(&mut self, sync_gen: u64) {
        self.keys_scratch.clear();
        for (&k, e) in &self.emitters {
            if e.seen_generation != sync_gen {
                self.keys_scratch.push(k);
            }
        }
        let mut removed_keys = std::mem::take(&mut self.keys_scratch);
        for &key in &removed_keys {
            self.emitters.remove(&key);
            self.owned.remove(&key);
            self.push_removed(key);
        }
        // Prune owned keys that were never present in live inputs (e.g. despawned before first sync).
        removed_keys.clear();
        for &key in &self.owned {
            if !self.emitters.contains_key(&key) {
                removed_keys.push(key);
            }
        }
        for &key in &removed_keys {
            self.owned.remove(&key);
            self.push_removed(key);
        }
        self.keys_scratch = removed_keys;
    }

    #[cfg(test)]
    pub(crate) fn sync<'a>(&mut self, inputs: &[(crate::EmitterInput3D<'a>, Option<&'a ParticleModules3D>)], fixed_dt: f64) {
        let sync_gen = self.sync_begin();
        for &(input, _) in inputs {
            self.sync_input(input, true, fixed_dt, sync_gen);
        }
        self.sync_finish(sync_gen);
    }

    pub(crate) fn apply_playback(&mut self, key: u64, command: crate::ParticlePlayback3D) {
        if let Some(emitter) = self.emitters.get_mut(&key) {
            match command {
                crate::ParticlePlayback3D::Restart => {
                    if emitter.eligible { emitter.reset_session(true); }
                }
                crate::ParticlePlayback3D::Stop => emitter.reset_session(false),
            }
        }
    }

    pub(crate) fn record_step(&mut self, global_step: u64) {
        self.fixed_step = global_step;
        let mut keys = std::mem::take(&mut self.keys_scratch);
        keys.clear();
        keys.extend(self.emitters.keys().copied());
        keys.sort_unstable_by_key(|k| (self.emitters[k].hierarchy_order, *k));
        for &key in &keys {
            let record = {
                let emitter = self.emitters.get_mut(&key).unwrap();
                if !emitter.playing || !emitter.eligible {
                    if emitter.pending_reset {
                        emitter.pending_reset = false;
                        Some(ParticleGpuStepRecord3D {
                            key, hierarchy_order: emitter.hierarchy_order, config: emitter.config.clone(),
                            world_transform: emitter.world_transform, fixed_step: 0,
                            request_count: 0, request_base_ordinal: 0, reset: true,
                        })
                    } else {
                        None
                    }
                } else if let Some(schedule) = &emitter.schedule {
                    emitter.fixed_step += 1;
                    let request_count = schedule.requests(emitter.fixed_step, &mut emitter.phase, emitter.config.looping);
                    let request_base_ordinal = emitter.requested;
                    emitter.requested += request_count;
                    let reset = std::mem::take(&mut emitter.pending_reset);
                    Some(ParticleGpuStepRecord3D {
                        key, hierarchy_order: emitter.hierarchy_order, config: emitter.config.clone(),
                        world_transform: emitter.world_transform, fixed_step: emitter.fixed_step,
                        request_count, request_base_ordinal, reset,
                    })
                } else {
                    None
                }
            };
            if let Some(record) = record {
                self.push_step(record);
            }
        }
        self.keys_scratch = keys;
    }

    pub fn clear(&mut self) {
        self.owned.clear();
        self.emitters.clear();
        self.steps.clear();
        self.removed.clear();
        self.keys_scratch.clear();
    }
}
