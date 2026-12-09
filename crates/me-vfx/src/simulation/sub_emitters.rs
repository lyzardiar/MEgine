use super::{Emitter, Particle, ParticleBirthKind2D, ParticleDiagnostic2D, ParticleRingBuffer2D, Plane2D};
use crate::{MAX_SUB_EMITTER_BIRTHS_PER_STEP_2D, ParticleSimulationSpace, ParticleSubEmitterBirth2D, ParticleSubEmitterDrop2D as Drop,
    ParticleSubEmitterRejection2D as Rejection, ParticleSubEmitterRequest2D, ParticleSubEmitterSlot2D, ParticleSubEmitterStep2D,
    ParticleSubEmitterTrigger2D as Trigger, ParticleSubEmitterWarning2D, ParticleSubEmitters2D};
use me_base::Vec3;
use std::collections::HashMap;

pub(super) struct SubEmitterRuntime {
    records: HashMap<u64, Option<u64>>,
    parent_ids: HashMap<u64, u64>,
    pending: Vec<TriggerEvent>,
    pub(super) stats: ParticleSubEmitterStep2D,
    pub(super) max_births: u32,
    pub(super) capture: bool,
    pub(super) requests: Vec<ParticleSubEmitterRequest2D>,
    pub(super) births: Vec<ParticleSubEmitterBirth2D>,
    pub(super) warnings: Vec<ParticleSubEmitterWarning2D>,
}

impl Default for SubEmitterRuntime {
    fn default() -> Self {
        Self { records: HashMap::new(), parent_ids: HashMap::new(), pending: Vec::new(), stats: Default::default(),
            max_births: MAX_SUB_EMITTER_BIRTHS_PER_STEP_2D, capture: false, requests: Vec::new(), births: Vec::new(), warnings: Vec::new() }
    }
}

impl SubEmitterRuntime {
    pub(super) fn clear_reports(&mut self) {
        self.stats = ParticleSubEmitterStep2D { step: self.stats.step, ..Default::default() };
        self.pending.clear();
        self.requests.clear();
        self.births.clear();
        self.warnings.clear();
    }

    pub(super) fn sync_records(&mut self, has_sources: bool, records: impl IntoIterator<Item = (u64, u64)>) {
        self.records.clear();
        self.parent_ids.clear();
        if !has_sources { return; }
        for (id, key) in records {
            self.records.entry(id).and_modify(|previous| { if *previous != Some(key) { *previous = None; } }).or_insert(Some(key));
        }
        for (id, key) in self.records.iter().filter_map(|(&id, &key)| Some((id, key?))) {
            self.parent_ids.entry(key).and_modify(|previous| *previous = (*previous).min(id)).or_insert(id);
        }
    }

    pub(super) fn source(&mut self, parent_key: u64, emitter: &Emitter) -> Option<TriggerCapture<'_>> {
        let slots = emitter.config.sub_emitters;
        (!emitter.config.trigger_only && !slots.is_empty()).then_some(TriggerCapture { parent_key, slots, pending: &mut self.pending })
    }

    pub(super) fn consume(&mut self, emitters: &mut HashMap<u64, Emitter>, mut session_slots: usize, fixed_dt: f64, child_alive: usize) {
        self.stats.alive = child_alive;
        if self.pending.is_empty() { return; }
        let mut step_slots = self.max_births as usize;
        let mut pending = std::mem::take(&mut self.pending);
        for event in pending.drain(..) {
            let mut report = ParticleSubEmitterRequest2D {
                step: self.stats.step, parent_id: self.parent_ids.get(&event.parent_key).copied(), parent_ordinal: event.ordinal,
                trigger: event.trigger, target_id: event.slot.target.record_id(), count: event.slot.count,
                first_target_ordinal: None, born: 0, dropped: None, rejected: None,
            };
            let accepted = self.target_key(&event).and_then(|key| {
                let target = emitters.get_mut(&key).ok_or(Rejection::SubEmitterTargetIneligible)?;
                self.spawn(target, &mut report, event.origin, session_slots, &mut step_slots, fixed_dt)
            });
            match accepted {
                Ok(count) => {
                    session_slots -= count;
                    self.stats.alive += count;
                }
                Err(reason) => {
                    self.stats.rejected[reason as usize] += 1;
                    report.rejected = Some(reason);
                    let source = emitters.get_mut(&event.parent_key).and_then(|emitter| emitter.session.as_mut()).unwrap();
                    let flags = &mut source.sub_rejections[event.trigger as usize];
                    let flag = 1 << reason as u8;
                    if *flags & flag == 0 {
                        tracing::warn!(parent = event.parent_key, target_id = report.target_id, trigger = ?event.trigger, ?reason, "ParticleSystem2D sub emitter rejected");
                        *flags |= flag;
                        if self.capture {
                            self.warnings.push(ParticleSubEmitterWarning2D { parent_id: report.parent_id, slot: event.trigger, target_id: report.target_id, reason });
                        }
                    }
                }
            }
            if self.capture { self.requests.push(report); }
        }
        self.pending = pending;
    }

    fn target_key(&self, event: &TriggerEvent) -> Result<u64, Rejection> {
        let key = self.records.get(&event.slot.target.record_id()).copied().flatten().ok_or(Rejection::SubEmitterTargetMissing)?;
        if key == event.parent_key { return Err(Rejection::SubEmitterSelfReference); }
        Ok(key)
    }

    fn spawn(&mut self, target: &mut Emitter, report: &mut ParticleSubEmitterRequest2D, origin: Vec3, session_slots: usize,
        step_slots: &mut usize, fixed_dt: f64) -> Result<usize, Rejection> {
        let config = &target.config;
        if !config.trigger_only || !config.sub_emitters.is_empty() || target.schedule.is_err() { return Err(Rejection::SubEmitterTargetIneligible); }
        if !target.active { return Err(Rejection::SubEmitterTargetInactive); }
        let plane = target.plane.ok_or(Rejection::SubEmitterInvalidTransform)?;
        let session = target.session.as_mut().filter(|session| session.running).ok_or(Rejection::SubEmitterTargetInactive)?;
        if !valid_origin(plane, config.simulation_space, origin) { return Err(Rejection::SubEmitterInvalidTransform); }

        let count = report.count as usize;
        let target_slots = (config.max_particles as usize).saturating_sub(session.particles.len());
        let first = session.stats.requested;
        let before = session.particles.len();
        let (accepted, born, drop) = if config.ring_buffer == ParticleRingBuffer2D::Disabled {
            let accepted = count.min(target_slots).min(session_slots).min(*step_slots);
            for ordinal in first..first + accepted as u64 {
                let particle = Particle::at_birth(config, plane, session.seed, ordinal, fixed_dt, Some(origin));
                if !particle.is_finite(config, plane) {
                    session.particles.truncate(before);
                    return Err(Rejection::SubEmitterInvalidTransform);
                }
                session.particles.push_back(particle);
            }
            for particle in session.particles.iter().skip(before) {
                if let Some(trace) = &mut session.ring_buffer_trace { trace.birth(particle.ordinal, ParticleBirthKind2D::SubEmitter, None); }
                self.capture_birth(report, particle, config.simulation_space, plane, session.seed);
            }
            let drop = if accepted == target_slots { Drop::TargetCapacity }
                else if accepted == session_slots { Drop::SessionCapacity } else { Drop::StepBudget };
            (accepted, accepted, drop)
        } else {
            let mut accepted = 0;
            let mut born = 0;
            let mut drop = Drop::StepBudget;
            for ordinal in first..first + count as u64 {
                let replace = session.particles.len() == config.max_particles as usize;
                if !replace && session.particles.len() - before == session_slots { drop = Drop::SessionCapacity; break; }
                if accepted == *step_slots { break; }
                accepted += 1;
                let particle = Particle::at_birth(config, plane, session.seed, ordinal, fixed_dt, Some(origin));
                if !particle.is_finite(config, plane) {
                    target.dynamic_diagnostic = Some(ParticleDiagnostic2D::NonFiniteState);
                    continue;
                }
                self.capture_birth(report, &particle, config.simulation_space, plane, session.seed);
                session.push_birth(particle, ParticleBirthKind2D::SubEmitter, replace);
                born += 1;
            }
            (accepted, born, drop)
        };
        *step_slots -= accepted;

        report.first_target_ordinal = Some(first);
        report.born = born as u32;
        self.stats.requested += u64::from(report.count);
        self.stats.born += report.born;
        session.stats.requested += u64::from(report.count);
        session.stats.spawned += accepted as u64;
        session.stats.alive = session.particles.len();
        if accepted < count {
            let dropped = (count - accepted) as u64;
            report.dropped = Some(drop);
            self.stats.dropped[drop as usize] += dropped;
            session.stats.dropped_capacity += dropped;
            let flag = 1 << drop as u8;
            if session.sub_drops & flag == 0 {
                tracing::warn!(target_id = report.target_id, reason = ?drop, "ParticleSystem2D sub emitter capacity exhausted");
                session.sub_drops |= flag;
            }
        }
        Ok(session.particles.len() - before)
    }

    fn capture_birth(&mut self, report: &ParticleSubEmitterRequest2D, particle: &Particle, space: ParticleSimulationSpace, plane: Plane2D, seed: u32) {
        if !self.capture { return; }
        self.births.push(ParticleSubEmitterBirth2D {
            step: report.step, parent_id: report.parent_id, parent_ordinal: report.parent_ordinal, trigger: report.trigger,
            target_id: report.target_id, target_ordinal: particle.ordinal, world_xyz: particle.center(plane),
            local_xyz: (space == ParticleSimulationSpace::Local).then_some(particle.position), actual_seed: seed, age_ticks: particle.age,
        });
    }
}

fn valid_origin(plane: Plane2D, space: ParticleSimulationSpace, origin: Vec3) -> bool {
    origin.is_finite() && (space != ParticleSimulationSpace::Local || plane.inverse_point(origin).is_finite())
}

struct TriggerEvent { parent_key: u64, ordinal: u64, trigger: Trigger, slot: ParticleSubEmitterSlot2D, origin: Vec3 }

pub(super) struct TriggerCapture<'a> { parent_key: u64, slots: ParticleSubEmitters2D, pending: &'a mut Vec<TriggerEvent> }

impl TriggerCapture<'_> {
    pub(super) fn lifetime_end(&mut self, ordinal: u64, origin: Vec3) {
        if let Some(slot) = self.slots.on_lifetime_end { self.push(ordinal, Trigger::LifetimeEnd, slot, origin); }
    }

    pub(super) fn collision(&mut self, ordinal: u64, first: Vec3, terminal: Option<Vec3>) {
        if let Some(slot) = self.slots.on_collision { self.push(ordinal, Trigger::Collision, slot, first); }
        else if let Some(origin) = terminal { self.lifetime_end(ordinal, origin); }
    }

    fn push(&mut self, ordinal: u64, trigger: Trigger, slot: ParticleSubEmitterSlot2D, origin: Vec3) {
        self.pending.push(TriggerEvent { parent_key: self.parent_key, ordinal, trigger, slot, origin });
    }
}
