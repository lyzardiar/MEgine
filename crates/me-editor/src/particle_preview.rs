//! Independent fixed-step particle preview owned by the Edit Scene viewport.

use me_base::Mat4;
use me_ecs::Entity;
use me_physics::ParticleQuerySnapshot2D;
use me_vfx::{ParticleQuad2D, ParticleSeed, ParticleSimulation2D, ParticleStats2D, ParticleSystem2D};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[path = "particle_preview_input.rs"]
pub(crate) mod input;
#[path = "particle_preview_scene.rs"]
mod scene;
#[path = "particle_preview_collision_overlay.rs"]
pub(crate) mod collision_overlay;
#[path = "particle_preview_ui.rs"]
pub(crate) mod ui;
#[cfg(test)]
#[path = "particle_preview_tests.rs"]
mod tests;

pub(crate) use scene::{scene_batches, scene_quads, sync};
pub(crate) const MAX_FRAME: u32 = 18_000;
const MIN_EXTENSION: u32 = 60;
const REPLAY_STEPS_PER_UPDATE: u32 = 192;
const REPLAY_TIME_PER_UPDATE: Duration = Duration::from_millis(2);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Playback {
    #[default]
    Ready,
    Playing,
    Paused,
    Finished,
    Seeking(u32),
    Suspended,
}

struct Target {
    entity: Entity,
    name: String,
    config: ParticleSystem2D,
    pose: Mat4,
    has_pose: bool,
    dt: f64,
    active: bool,
    error: Option<String>,
    order: u32,
    record_id: Option<u64>,
    references: Vec<scene::Reference<'static>>,
}

impl Target {
    fn same_inputs(&self, entity: Entity, config: &ParticleSystem2D, pose: Mat4, has_pose: bool, active: bool, dt: f64) -> bool {
        self.entity == entity && &self.config == config && self.active == active && self.has_pose == has_pose && self.dt.to_bits() == dt.to_bits()
            && self.pose.to_cols_array().map(f32::to_bits) == pose.to_cols_array().map(f32::to_bits)
    }

    fn initial_end(&self) -> u32 {
        let ticks = (self.config.duration / self.dt).round().max(1.0);
        let tail = if self.config.looping { 0.0 } else {
            let child_tail = self.references.iter().filter_map(|reference| reference.awake_config(self.entity))
                .map(|config| (config.lifetime[1] / self.dt).round().max(1.0)).fold(0.0, f64::max);
            (self.config.lifetime[1] / self.dt).round().max(1.0) + child_tail
        };
        ((ticks + tail) as u32).clamp(1, MAX_FRAME)
    }
}

#[derive(Clone, Copy)]
struct SessionSeeds {
    parent: u32,
    children: [u32; 2],
}

struct CompletedFrame {
    simulation: ParticleSimulation2D,
    frame: u64,
    seeds: SessionSeeds,
    quads: [OnceCell<Vec<ParticleQuad2D>>; 3],
}

impl CompletedFrame {
    fn new(simulation: ParticleSimulation2D, frame: u64, seeds: SessionSeeds) -> Rc<Self> {
        Rc::new(Self { simulation, frame, seeds, quads: Default::default() })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RequestId {
    generation: u64,
    sequence: u64,
}

struct Replay {
    id: RequestId,
    target: u32,
    simulated: u32,
    simulation: ParticleSimulation2D,
    seeds: SessionSeeds,
}

#[derive(Default)]
pub(crate) struct ParticlePreview {
    target: Option<Target>,
    collision_query: Option<ParticleQuerySnapshot2D>,
    refresh_after_stop: bool,
    completed: Option<Rc<CompletedFrame>>,
    mode: Playback,
    suspended: bool,
    visible: bool,
    last_tick: Option<Instant>,
    accumulator: f64,
    axis_end: u32,
    generation: u64,
    sequence: u64,
    replay: Option<Replay>,
    feedback: Option<&'static str>,
    invalid_settings: HashMap<Entity, String>,
    input: input::State,
}

impl ParticlePreview {
    pub(crate) fn reset(&mut self) {
        *self = Self { generation: self.generation.wrapping_add(1), ..Self::default() };
    }

    fn replace_target(&mut self, target: Option<Target>) {
        if self.target.is_none() && target.is_none() { return; }
        let flipbook_edit = self.target.as_ref().zip(target.as_ref()).is_some_and(|(old, next)| {
            if old.config.flipbook == next.config.flipbook || next.error.is_some() { return false; }
            let config = ParticleSystem2D { flipbook: next.config.flipbook.clone(), ..old.config.clone() };
            next.references == old.references && (next.references.is_empty() || next.order == old.order)
                && next.same_inputs(old.entity, &config, old.pose, old.has_pose, old.active, old.dt)
        });
        let resume = self.completed.as_ref().filter(|_| flipbook_edit).map(|frame| (self.axis_frame(), frame.seeds));
        let contacts = self.input.contacts;
        let details_open = flipbook_edit && self.input.details_open;
        let invalid_settings = std::mem::take(&mut self.invalid_settings);
        self.reset();
        self.invalid_settings = invalid_settings;
        self.axis_end = target.as_ref().filter(|target| target.error.is_none()).map_or(1, Target::initial_end);
        self.target = target;
        self.input.details_open = details_open;
        self.input.contacts = contacts;
        if let Some((frame, seeds)) = resume {
            self.completed = Some(CompletedFrame::new(scene::simulation(self.target.as_ref().unwrap(), seeds), 0, seeds));
            self.seek_completed(frame);
        }
    }

    pub(crate) fn suspend(&mut self) {
        self.suspended = true;
        self.cancel_pending();
        self.input.hide();
        self.stop_clock();
    }

    pub(crate) fn restore(&mut self, ids: &HashMap<u64, Entity>) {
        if let Some(target) = &mut self.target {
            let Some(&entity) = ids.get(&target.entity.to_bits()) else { self.reset(); return };
            target.entity = entity;
            for reference in &mut target.references {
                if let Some(mapped) = reference.entity.and_then(|old| ids.get(&old.to_bits())) { reference.entity = Some(*mapped); }
            }
        }
        self.invalid_settings = self.invalid_settings.drain().filter_map(|(entity, reason)| ids.get(&entity.to_bits()).map(|&mapped| (mapped, reason))).collect();
        if let Some(frame) = self.completed.as_mut().and_then(Rc::get_mut) {
            frame.simulation.remap_collision_entities(|entity| ids.get(&entity.to_bits()).copied().unwrap_or(entity));
        }
        self.suspended = false;
        self.refresh_after_stop = true;
        self.stop_clock();
    }

    pub(crate) fn playback(&self) -> Playback {
        if self.suspended { return Playback::Suspended; }
        self.replay.as_ref().map_or(self.mode, |job| Playback::Seeking(job.target))
    }

    pub(crate) fn frame(&self) -> u64 { self.completed.as_ref().map_or(0, |frame| frame.frame) }

    fn enabled(&self) -> bool { !self.suspended && self.target.as_ref().is_some_and(|target| target.error.is_none()) }

    fn axis_frame(&self) -> u32 { self.frame().min(u64::from(self.axis_end)) as u32 }

    fn extend_axis(&mut self, frame: u64) {
        if frame > u64::from(self.axis_end) {
            self.axis_end = (frame.max(u64::from(self.axis_end + MIN_EXTENSION))).min(u64::from(MAX_FRAME)) as u32;
        }
    }

    fn playable_target(&self) -> Option<&Target> { self.target.as_ref().filter(|_| self.enabled()) }

    fn start(&mut self, mut random_seed: impl FnMut() -> u32) -> bool {
        let Some(target) = self.playable_target() else { return false };
        let parent = match target.config.seed { ParticleSeed::Fixed(seed) => seed, ParticleSeed::RandomOnPlay => random_seed() };
        let mut seeds = SessionSeeds { parent, children: [0; 2] };
        let random_children = target.references.iter().filter_map(|reference| reference.awake_config(target.entity)).filter(|config| config.seed == ParticleSeed::RandomOnPlay);
        for (slot, _) in seeds.children.iter_mut().zip(random_children) {
            *slot = random_seed();
        }
        self.completed = Some(CompletedFrame::new(scene::simulation(target, seeds), 0, seeds));
        true
    }

    fn toggle(&mut self, random_seed: impl FnMut() -> u32) {
        if !self.enabled() || self.replay.is_some() { return; }
        self.feedback = None;
        self.stop_clock();
        if self.mode == Playback::Playing {
            self.mode = Playback::Paused;
        } else {
            if self.completed.is_none() || self.mode == Playback::Finished { self.start(random_seed); }
            self.mode = Playback::Playing;
        }
    }

    fn step(&mut self, random_seed: impl FnMut() -> u32) {
        if !self.enabled() || self.mode == Playback::Playing || self.replay.is_some() { return; }
        self.feedback = None;
        if self.completed.is_none() { self.start(random_seed); }
        self.mode = Playback::Paused;
        self.fixed_step();
    }

    fn fixed_step(&mut self) {
        // Dragging pauses playback, leaving its retained snapshot immutable.
        let completed = Rc::get_mut(self.completed.as_mut().unwrap()).expect("exclusive live preview");
        scene::step(&mut completed.simulation, self.collision_query.as_ref());
        completed.quads = Default::default();
        completed.frame += 1;
        let frame = completed.frame;
        if !completed.simulation.is_playing(scene::EMITTER) && completed.simulation.sub_emitter_step().alive == 0 { self.mode = Playback::Finished; }
        self.extend_axis(frame);
    }

    fn restart(&mut self) {
        if !self.enabled() || self.replay.is_some() { return; }
        if self.completed.is_none() { return; }
        self.feedback = None;
        self.stop_clock();
        let seeds = self.completed.as_ref().unwrap().seeds;
        self.completed = Some(CompletedFrame::new(scene::simulation(self.target.as_ref().unwrap(), seeds), 0, seeds));
        self.mode = Playback::Paused;
    }

    pub(crate) fn reset_clock(&mut self) { self.stop_clock(); }

    pub(crate) fn disabled_colliders(&self) -> usize { self.collision_query.as_ref().map_or(0, ParticleQuerySnapshot2D::disabled_colliders) }

    pub(crate) fn collision_layers(&self) -> Option<me_physics::ParticleCollisionLayers2D> {
        self.collision_query.as_ref().map(|snapshot| snapshot.queries().particle_collision_layers_2d())
    }

    pub(crate) fn collision_budget(&self) -> Option<(me_vfx::ParticleCollisionStats2D, u32, u32)> {
        let sim = &self.completed.as_ref()?.simulation;
        Some((sim.stats(scene::EMITTER)?.collision, sim.step_collision_queries_used(), sim.max_collision_queries_per_step()))
    }

    fn stop_clock(&mut self) {
        self.last_tick = None;
        self.accumulator = 0.0;
    }

    fn cancel_pending(&mut self) {
        self.sequence = self.sequence.wrapping_add(1);
        self.replay = None;
    }

    fn reject_frame(&mut self) {
        self.cancel_pending();
        self.feedback = Some("Enter a step from F0 to F18000.");
    }

    fn seek(&mut self, frame: u32, random_seed: impl FnMut() -> u32) {
        if !self.enabled() { return; }
        if frame > MAX_FRAME {
            self.reject_frame();
            return;
        }
        self.feedback = None;
        if self.replay.as_ref().is_some_and(|job| job.target == frame) { return; }
        if self.completed.is_none() { self.start(random_seed); }
        self.seek_completed(frame);
    }

    fn seek_completed(&mut self, frame: u32) {
        self.stop_clock();
        self.cancel_pending();
        self.mode = Playback::Paused;
        self.extend_axis(u64::from(frame));
        if self.frame() == u64::from(frame) { return; }
        let seeds = self.completed.as_ref().unwrap().seeds;
        self.replay = Some(Replay {
            id: RequestId { generation: self.generation, sequence: self.sequence },
            target: frame, simulated: 0, simulation: scene::simulation(self.target.as_ref().unwrap(), seeds), seeds,
        });
    }

    fn advance_replay(&mut self, max_steps: u32) {
        let Some(replay) = self.replay.as_mut() else { return };
        let deadline = Instant::now() + REPLAY_TIME_PER_UPDATE;
        for _ in 0..max_steps {
            if replay.simulated == replay.target { break; }
            scene::step(&mut replay.simulation, self.collision_query.as_ref());
            replay.simulated += 1;
            if Instant::now() >= deadline { break; }
        }
        if replay.simulated == replay.target {
            let replay = self.replay.take().unwrap();
            self.publish_replay(replay);
        }
    }

    fn publish_replay(&mut self, replay: Replay) {
        if replay.id != (RequestId { generation: self.generation, sequence: self.sequence }) || self.suspended || replay.simulated != replay.target { return; }
        self.completed = Some(CompletedFrame::new(replay.simulation, u64::from(replay.target), replay.seeds));
        self.mode = Playback::Paused;
    }

    fn update(&mut self, now: Instant, visible: bool, max_steps: u32) {
        if !visible || self.suspended {
            if self.visible { self.input.hide(); }
            self.visible = false;
            self.stop_clock();
            return;
        }
        self.visible = true;
        if self.replay.is_some() {
            self.advance_replay(REPLAY_STEPS_PER_UPDATE);
        } else if self.mode == Playback::Playing {
            let elapsed = self.last_tick.replace(now).map_or(0.0, |then| now.saturating_duration_since(then).as_secs_f64());
            let fixed_dt = self.target.as_ref().unwrap().dt;
            self.accumulator += elapsed.min(0.25);
            for _ in 0..max_steps {
                if self.accumulator < fixed_dt || self.mode != Playback::Playing { return; }
                self.fixed_step();
                self.accumulator -= fixed_dt;
            }
            if self.accumulator >= fixed_dt { self.accumulator %= fixed_dt; }
        }
    }

    pub(crate) fn seed(&self) -> Option<u32> { self.completed.as_ref().map(|frame| frame.seeds.parent) }

    pub(crate) fn sampled_emitter(&self, entity: Entity) -> Option<(&ParticleSimulation2D, u64)> {
        let target = self.target.as_ref()?;
        let key = if target.entity == entity { scene::EMITTER }
            else { target.references.iter().position(|reference| reference.entity == Some(entity))? as u64 + 1 };
        Some((&self.completed.as_ref()?.simulation, key))
    }

    pub(crate) fn motion_samples(&self) -> Vec<me_vfx::ParticleMotionSample2D> {
        self.completed.as_ref().map_or_else(Vec::new, |frame| frame.simulation.motion_samples(scene::EMITTER))
    }

    pub(crate) fn stats(&self) -> ParticleStats2D {
        self.completed.as_ref().map_or_else(ParticleStats2D::default, |frame| frame.simulation.stats(scene::EMITTER).unwrap_or_default())
    }

    fn frame_readout(&self, state: &crate::state::EditorState) -> Option<(String, bool)> {
        let target = self.target.as_ref().filter(|target| self.input.details_open && target.config.flipbook.is_active())?;
        let order = match target.config.sort_mode {
            me_vfx::ParticleSortMode::OldestFirst => "Oldest→Youngest",
            me_vfx::ParticleSortMode::YoungestFirst => "Youngest→Oldest",
        };
        let quads = if self.suspended || state.hidden_entities.contains(&target.entity.to_bits()) { &[] } else { self.quads() };
        let mut missing = false;
        let mut values = quads.iter().take(16).filter_map(|quad| {
            let k = quad.frame_index?;
            let frame = target.config.flipbook.frames.get(k as usize)?;
            Some(if frame.is_empty() { format!("{k}(S)") }
                else if crate::inspector_particle_2d::flipbook_actions::missing(state, frame).is_some() { missing = true; format!("!{k}") }
                else { k.to_string() })
        }).collect::<Vec<_>>().join(", ");
        if quads.len() > 16 { values.push_str(&format!(",+{}", quads.len() - 16)); }
        Some((format!("Frames ({order}): [{values}]"), missing))
    }

    fn quads(&self) -> &[ParticleQuad2D] {
        self.emitter_quads(scene::EMITTER)
    }

    fn emitter_quads(&self, key: u64) -> &[ParticleQuad2D] {
        self.completed.as_ref().map_or(&[], |frame| frame.quads[key as usize].get_or_init(|| frame.simulation.quads(key)))
    }
}
