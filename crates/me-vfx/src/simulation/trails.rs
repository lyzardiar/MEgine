use std::collections::{HashMap, VecDeque, hash_map::Entry};

use me_base::{Mat4, Vec3};

use super::{Emitter, Session};
use crate::{ParticleRingBuffer2D, ParticleSimulationSpace, ParticleSortMode, ParticleSystem2D, ParticleTrails2D};

pub const MAX_PARTICLE_TRAIL_POINTS_PER_SESSION_2D: usize = 65_536;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParticleTrailStats2D {
    pub has_enabled_emitters: bool,
    pub retained_points: usize,
    pub points_dropped_budget: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleTrailPoint2D {
    /// Center in the emitter's simulation space.
    pub center: Vec3,
    /// Completed emitter step, including any prewarm steps.
    pub completed_step: u64,
}

pub struct ParticleTrail2D<'a> {
    pub ordinal: u64,
    /// Current straight-alpha linear RGBA, shared with the particle quad.
    pub color: [f32; 4],
    /// Retained points in order from oldest to newest.
    pub points: ParticleTrailPoints2D<'a>,
}

pub struct EmitterTrails2D<'a> {
    pub session_generation: u64,
    pub config: &'a ParticleTrails2D,
    pub simulation_space: ParticleSimulationSpace,
    /// Apply to ribbon vertices after forming the ribbon in simulation space.
    /// Identity for World, current projected emitter plane for Local.
    pub simulation_to_world: Mat4,
    session: &'a Session,
    particle_config: &'a ParticleSystem2D,
    histories: Option<&'a EmitterHistories>,
    pool: &'a PointPool,
}

impl<'a> EmitterTrails2D<'a> {
    /// Iterate histories in painter order, including particles without a visible quad.
    pub fn particles(&self) -> impl Iterator<Item = ParticleTrail2D<'a>> + '_ {
        let mut particles = self.session.particles.iter();
        let mut histories = self.histories.map(|h| h.particles.iter());
        let mut current_history: Option<&(u64, History)> = None;
        let oldest_first = matches!(self.particle_config.sort_mode, ParticleSortMode::OldestFirst);
        std::iter::from_fn(move || {
            let h_iter = histories.as_mut()?;
            loop {
                let particle = if oldest_first {
                    particles.next()?
                } else {
                    particles.next_back()?
                };
                if current_history.is_none() {
                    current_history = if oldest_first { h_iter.next() } else { h_iter.next_back() };
                }
                while let Some(&(ord, _)) = current_history {
                    let cmp = if oldest_first { ord.cmp(&particle.ordinal) } else { particle.ordinal.cmp(&ord) };
                    match cmp {
                        std::cmp::Ordering::Less => {
                            current_history = if oldest_first { h_iter.next() } else { h_iter.next_back() };
                        }
                        std::cmp::Ordering::Equal => {
                            let history = &current_history.take()?.1;
                            return Some(ParticleTrail2D {
                                ordinal: particle.ordinal,
                                color: particle.color(self.particle_config),
                                points: ParticleTrailPoints2D { pool: self.pool, next: history.head, remaining: history.len },
                            });
                        }
                        std::cmp::Ordering::Greater => break,
                    }
                }
            }
        })
    }
}

#[derive(Clone)]
pub struct ParticleTrailPoints2D<'a> {
    pool: &'a PointPool,
    next: Option<usize>,
    remaining: usize,
}

impl Iterator for ParticleTrailPoints2D<'_> {
    type Item = ParticleTrailPoint2D;

    fn next(&mut self) -> Option<Self::Item> {
        let node = &self.pool.nodes[self.next?];
        self.next = node.next;
        self.remaining -= 1;
        Some(node.point)
    }

    fn size_hint(&self) -> (usize, Option<usize>) { (self.remaining, Some(self.remaining)) }
}

impl ExactSizeIterator for ParticleTrailPoints2D<'_> {}

pub(super) struct TrailRuntime {
    histories: HashMap<u64, EmitterHistories>,
    pool: PointPool,
    limit: usize,
    points_dropped_budget: u64,
}

impl Default for TrailRuntime {
    fn default() -> Self {
        Self { histories: HashMap::new(), pool: PointPool::default(), limit: MAX_PARTICLE_TRAIL_POINTS_PER_SESSION_2D, points_dropped_budget: 0 }
    }
}

impl TrailRuntime {
    pub(super) fn clear(&mut self) {
        self.histories.clear();
        self.pool.clear();
        self.points_dropped_budget = 0;
    }

    pub(super) fn set_limit(&mut self, count: usize) { self.limit = count.min(MAX_PARTICLE_TRAIL_POINTS_PER_SESSION_2D); }

    pub(super) fn stats(&self, has_enabled_emitters: bool) -> ParticleTrailStats2D {
        ParticleTrailStats2D { has_enabled_emitters, retained_points: self.pool.retained, points_dropped_budget: self.points_dropped_budget }
    }

    pub(super) fn snapshot<'a>(&'a self, key: u64, emitter: &'a Emitter) -> Option<EmitterTrails2D<'a>> {
        let session = emitter.session.as_ref()?;
        let config = emitter.config.trails.as_ref()?;
        let simulation_space = emitter.config.simulation_space;
        let simulation_to_world = match simulation_space {
            ParticleSimulationSpace::Local => emitter.plane?.matrix(),
            ParticleSimulationSpace::World => Mat4::IDENTITY,
        };
        Some(EmitterTrails2D { session_generation: session.generation, config, simulation_space, simulation_to_world,
            session, particle_config: &emitter.config, histories: self.histories.get(&key), pool: &self.pool })
    }

    pub(super) fn remove_emitter(&mut self, key: u64) {
        if let Some(histories) = self.histories.remove(&key) { histories.release(&mut self.pool); }
    }

    pub(super) fn reclaim(&mut self, emitters: &HashMap<u64, Emitter>) {
        self.histories.retain(|key, histories| {
            histories.reclaim(emitters.get(key).and_then(|emitter| emitter.session.as_ref()), &mut self.pool);
            !histories.particles.is_empty()
        });
    }

    pub(super) fn sample_prewarm(&mut self, key: u64, emitter: &Emitter) {
        let Some(config) = &emitter.config.trails else { return };
        if let Entry::Occupied(mut entry) = self.histories.entry(key) {
            entry.get_mut().reclaim(emitter.session.as_ref(), &mut self.pool);
            if entry.get().particles.is_empty() { entry.remove(); }
        }
        self.sample(key, emitter, config);
    }

    pub(super) fn sample(&mut self, key: u64, emitter: &Emitter, config: &ParticleTrails2D) {
        let Some(session) = &emitter.session else { return };
        if session.particles.is_empty() { return; }
        // Frozen ring particles keep their history without competing for more points.
        let frozen_at_end = emitter.config.ring_buffer == ParticleRingBuffer2D::PauseUntilReplaced;
        let samples = session.particles.iter().filter(|particle| {
            (!frozen_at_end || particle.age < particle.life) && particle.position.is_finite()
        });
        let histories = match self.histories.entry(key) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(_) if self.pool.retained >= self.limit => {
                self.points_dropped_budget = self.points_dropped_budget.saturating_add(samples.count() as u64);
                return;
            }
            Entry::Vacant(entry) => entry.insert(EmitterHistories { generation: session.generation, particles: VecDeque::new() }),
        };
        let min_distance_squared = f64::from(config.min_vertex_distance).powi(2);
        let mut cursor = 0usize;
        for particle in samples {
            let point = ParticleTrailPoint2D { center: particle.position, completed_step: session.emission_step };
            while cursor < histories.particles.len() && histories.particles[cursor].0 < particle.ordinal {
                cursor += 1;
            }
            if cursor < histories.particles.len() && histories.particles[cursor].0 == particle.ordinal {
                let history = &mut histories.particles[cursor].1;
                cursor += 1;
                let delta = point.center.truncate().as_dvec2() - self.pool.nodes[history.tail.unwrap()].point.center.truncate().as_dvec2();
                let distance_squared = delta.length_squared();
                if distance_squared == 0.0 || distance_squared < min_distance_squared { continue; }
                if history.len == config.max_points_per_particle as usize {
                    history.pop_front(&mut self.pool);
                    history.push_back(&mut self.pool, point);
                    continue;
                }
                if self.pool.retained >= self.limit {
                    self.points_dropped_budget = self.points_dropped_budget.saturating_add(1);
                    continue;
                }
                history.push_back(&mut self.pool, point);
            } else {
                if self.pool.retained >= self.limit {
                    self.points_dropped_budget = self.points_dropped_budget.saturating_add(1);
                    continue;
                }
                let mut history = History::default();
                history.push_back(&mut self.pool, point);
                if cursor == histories.particles.len() {
                    histories.particles.push_back((particle.ordinal, history));
                } else {
                    histories.particles.insert(cursor, (particle.ordinal, history));
                }
                cursor += 1;
            }
        }
    }
}

struct EmitterHistories {
    generation: u64,
    /// Sorted by ascending spawn ordinal to match `Session::particles`.
    particles: VecDeque<(u64, History)>,
}

impl EmitterHistories {
    fn reclaim(&mut self, session: Option<&Session>, pool: &mut PointPool) {
        let Some(session) = session.filter(|session| session.generation == self.generation) else {
            for (_, history) in &mut self.particles {
                history.release(pool);
            }
            self.particles.clear();
            return;
        };
        // Both deques are sorted by ascending ordinal: reclaim in a single O(N + M) pass.
        let mut alive = session.particles.iter().peekable();
        self.particles.retain_mut(|(ordinal, history)| {
            while let Some(particle) = alive.peek() {
                if particle.ordinal < *ordinal {
                    alive.next();
                } else {
                    break;
                }
            }
            if alive.peek().is_some_and(|particle| particle.ordinal == *ordinal) {
                return true;
            }
            history.release(pool);
            false
        });
    }

    fn release(mut self, pool: &mut PointPool) {
        for (_, history) in &mut self.particles {
            history.release(pool);
        }
    }
}

#[derive(Default)]
struct History {
    head: Option<usize>,
    tail: Option<usize>,
    len: usize,
}

impl History {
    fn push_back(&mut self, pool: &mut PointPool, point: ParticleTrailPoint2D) {
        let index = pool.insert(point);
        if let Some(tail) = self.tail {
            pool.nodes[tail].next = Some(index);
        } else {
            self.head = Some(index);
        }
        self.tail = Some(index);
        self.len += 1;
    }

    fn pop_front(&mut self, pool: &mut PointPool) {
        self.head = pool.remove(self.head.unwrap());
        self.len -= 1;
        if self.head.is_none() { self.tail = None; }
    }

    fn release(&mut self, pool: &mut PointPool) {
        while self.head.is_some() { self.pop_front(pool); }
    }
}

#[derive(Default)]
struct PointPool {
    nodes: Vec<PointNode>,
    // Released nodes link the available slots until a later sample reuses them.
    free: Option<usize>,
    retained: usize,
}

struct PointNode {
    point: ParticleTrailPoint2D,
    next: Option<usize>,
}

impl PointPool {
    fn clear(&mut self) {
        self.nodes.clear();
        self.free = None;
        self.retained = 0;
    }

    fn insert(&mut self, point: ParticleTrailPoint2D) -> usize {
        let node = PointNode { point, next: None };
        let index = if let Some(index) = self.free {
            self.free = self.nodes[index].next;
            self.nodes[index] = node;
            index
        } else {
            self.nodes.push(node);
            self.nodes.len() - 1
        };
        self.retained += 1;
        index
    }

    fn remove(&mut self, index: usize) -> Option<usize> {
        let next = self.nodes[index].next;
        self.nodes[index].next = self.free;
        self.free = Some(index);
        self.retained -= 1;
        next
    }
}
