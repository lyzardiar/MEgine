//! Independent fixed-step particle preview owned by the Edit Scene viewport.

use me_base::Mat4;
use me_ecs::Entity;
use me_physics::{ParticleQuerySnapshot2D, PhysicsWorld3D};
use me_vfx::{ParticleQuad2D, ParticleSeed, ParticleSimulation2D, ParticleSimulation3D, ParticleStats2D, ParticleStats3D, ParticleSystem2D, ParticleSystem3D};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[path = "particle_preview_input.rs"]
pub(crate) mod input;
#[path = "particle_preview_scene.rs"]
mod scene;
#[path = "particle_preview_3d.rs"]
mod three_d;
#[path = "particle_preview_collision_overlay.rs"]
pub(crate) mod collision_overlay;
#[path = "particle_preview_ui.rs"]
pub(crate) mod ui;
#[cfg(test)]
#[path = "particle_preview_tests.rs"]
mod tests;

pub(crate) use scene::{scene_batches, scene_quads, scene_simulation_3d, select_kind, selected_kind, sync};
pub(crate) use three_d::{reveal_inspector, texture_reference};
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PreviewKind { TwoD, ThreeD }

#[derive(PartialEq)]
enum Config {
    TwoD(ParticleSystem2D),
    ThreeD(ParticleSystem3D),
}

impl Config {
    fn two_d(&self) -> Option<&ParticleSystem2D> {
        match self { Self::TwoD(config) => Some(config), _ => None }
    }

    fn three_d(&self) -> Option<&ParticleSystem3D> {
        match self { Self::ThreeD(config) => Some(config), _ => None }
    }
}

struct Target {
    entity: Entity,
    name: String,
    config: Config,
    pose: Mat4,
    has_pose: bool,
    dt: f64,
    active: bool,
    error: Option<String>,
    order: u32,
    record_id: Option<u64>,
    references: Vec<scene::Reference<'static>>,
    modules_3d: Option<me_vfx::ParticleModules3D>,
}

impl Target {
    fn same_context(&self, entity: Entity, has_pose: bool, active: bool, dt: f64) -> bool {
        self.entity == entity && self.active == active && self.has_pose == has_pose && self.dt.to_bits() == dt.to_bits()
    }

    fn same_pose(&self, pose: Mat4) -> bool {
        self.pose.to_cols_array().map(f32::to_bits) == pose.to_cols_array().map(f32::to_bits)
    }

    fn kind(&self) -> PreviewKind {
        if self.config.three_d().is_some() { PreviewKind::ThreeD } else { PreviewKind::TwoD }
    }

    fn initial_end(&self) -> u32 {
        let Some(config) = self.config.two_d() else { return MAX_FRAME };
        let ticks = (config.duration / self.dt).round().max(1.0);
        let tail = if config.looping { 0.0 } else {
            let child_tail = self.references.iter().filter_map(|reference| reference.awake_config(self.entity))
                .map(|config| (config.lifetime[1] / self.dt).round().max(1.0)).fold(0.0, f64::max);
            (config.lifetime[1] / self.dt).round().max(1.0) + child_tail
        };
        ((ticks + tail) as u32).clamp(1, MAX_FRAME)
    }
}

#[derive(Clone, Copy)]
struct SessionSeeds {
    parent: u32,
    children: [u32; 2],
}

enum Simulation {
    TwoD(ParticleSimulation2D),
    ThreeD(ParticleSimulation3D),
}

impl Simulation {
    fn new(target: &Target, seeds: SessionSeeds) -> Self {
        match &target.config {
            Config::TwoD(config) => Self::TwoD(scene::simulation(target, config, seeds)),
            Config::ThreeD(config) => Self::ThreeD(three_d::simulation(target, config)),
        }
    }

    fn two_d(&self) -> Option<&ParticleSimulation2D> {
        match self { Self::TwoD(sim) => Some(sim), _ => None }
    }

    fn three_d(&self) -> Option<&ParticleSimulation3D> {
        match self { Self::ThreeD(sim) => Some(sim), _ => None }
    }

    fn step(&mut self, collision: Option<&ParticleQuerySnapshot2D>, collision_3d: Option<three_d::Collision<'_>>) {
        match self {
            Self::TwoD(sim) => scene::step(sim, collision),
            Self::ThreeD(sim) => sim.step_with_collision(collision_3d.as_ref().map(|query| query as &dyn me_vfx::ParticleCollisionQuery3D)),
        }
    }
}

struct CompletedFrame {
    simulation: Simulation,
    frame: u64,
    seeds: SessionSeeds,
    static_pose: bool,
    quads: [OnceCell<Vec<ParticleQuad2D>>; 3],
}

impl CompletedFrame {
    fn new(simulation: Simulation, frame: u64, seeds: SessionSeeds) -> Rc<Self> {
        Rc::new(Self { simulation, frame, seeds, static_pose: true, quads: Default::default() })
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
    simulation: Simulation,
    seeds: SessionSeeds,
}

#[derive(Default)]
pub(crate) struct ParticlePreview {
    target: Option<Target>,
    collision_query: Option<ParticleQuerySnapshot2D>,
    collision_query_3d: Option<Box<PhysicsWorld3D>>,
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
    kinds: HashMap<Entity, PreviewKind>,
    input: input::State,
    pub(crate) sprite_warning: bool,
    inspector_reveal: three_d::InspectorReveal,
}

impl ParticlePreview {
    pub(crate) fn reset(&mut self) {
        *self = Self { generation: self.generation.wrapping_add(1), ..Self::default() };
    }

    pub(crate) fn begin_collision_preview(&mut self) -> Self {
        let scratch = Self { kinds: self.kinds.clone(), ..Self::default() };
        std::mem::replace(self, scratch)
    }

    pub(crate) fn restore_collision_preview(&mut self, mut original: Self, entity: Entity) {
        if self.kinds.get(&entity) == Some(&PreviewKind::ThreeD) { return; }
        original.kinds = std::mem::take(&mut self.kinds);
        *self = original;
        self.reset_clock();
    }

    pub(crate) fn reset_session(&mut self) {
        let kinds = std::mem::take(&mut self.kinds);
        self.reset();
        self.kinds = kinds;
    }

    pub(crate) fn reset_3d_context(&mut self, app: &me_app::App, entity: Option<Entity>) {
        if self.is_3d() || entity.is_some_and(|entity| app.world.get::<ParticleSystem3D>(entity).is_some()) {
            self.reset_session();
        }
    }

    pub(crate) fn reset_3d_after_history(&mut self, app: &me_app::App, entity: Option<Entity>) {
        let Some(target) = &self.target else { return; };
        let Some(config) = target.config.three_d() else { return; };
        let current = entity.filter(|&entity| entity == target.entity).and_then(|entity| app.world.get::<ParticleSystem3D>(entity));
        if !scene::same_3d_config(Some(config), current) { self.reset_session(); }
    }

    pub(crate) fn is_3d(&self) -> bool {
        self.target.as_ref().is_some_and(|target| target.kind() == PreviewKind::ThreeD)
    }

    fn replace_target(&mut self, target: Option<Target>) {
        if self.target.is_none() && target.is_none() { return; }
        let flipbook_edit = self.target.as_ref().zip(target.as_ref()).is_some_and(|(old, next)| {
            let (Some(old_config), Some(next_config)) = (old.config.two_d(), next.config.two_d()) else { return false };
            if old_config.flipbook == next_config.flipbook || next.error.is_some() { return false; }
            let config = ParticleSystem2D { flipbook: next_config.flipbook.clone(), ..old_config.clone() };
            next.references == old.references && (next.references.is_empty() || next.order == old.order)
                && next_config == &config && next.same_context(old.entity, old.has_pose, old.active, old.dt) && next.same_pose(old.pose)
        });
        let resume = self.completed.as_ref().filter(|_| flipbook_edit).map(|frame| (self.axis_frame(), frame.seeds));
        let contacts = self.input.contacts;
        let details_open = flipbook_edit && self.input.details_open;
        let invalid_settings = std::mem::take(&mut self.invalid_settings);
        self.reset_session();
        self.invalid_settings = invalid_settings;
        self.axis_end = target.as_ref().filter(|target| target.error.is_none()).map_or(1, Target::initial_end);
        self.target = target;
        self.input.details_open = details_open;
        self.input.contacts = contacts;
        if let Some((frame, seeds)) = resume {
            self.completed = Some(CompletedFrame::new(Simulation::new(self.target.as_ref().unwrap(), seeds), 0, seeds));
            self.seek_completed(frame);
        }
    }

    fn sync_3d_pose(&mut self, pose: Mat4, order: u32) {
        self.cancel_pending();
        // A drag can retain a frame from the previous pose for Escape.
        self.input.hide();
        let target = self.target.as_mut().unwrap();
        target.pose = pose;
        target.order = order;
        let config = target.config.three_d().unwrap();
        let error = if let Some(completed) = &mut self.completed {
            let completed = Rc::get_mut(completed).expect("exclusive live preview");
            let Simulation::ThreeD(sim) = &mut completed.simulation else { unreachable!() };
            completed.static_pose &= completed.frame == 0;
            three_d::sync_pose(sim, target, config)
        } else {
            three_d::validate(target, config)
        };
        if target.error != error {
            target.error = error;
            let target = self.target.take();
            self.replace_target(target);
        }
    }

    pub(crate) fn suspend(&mut self) {
        if self.is_3d() { self.stop(); }
        self.suspended = true;
        self.cancel_pending();
        self.input.hide();
        self.stop_clock();
    }

    pub(crate) fn restore(&mut self, ids: &HashMap<u64, Entity>) {
        self.kinds = self.kinds.drain().filter_map(|(entity, kind)| ids.get(&entity.to_bits()).map(|&mapped| (mapped, kind))).collect();
        if let Some(target) = &mut self.target {
            let Some(&entity) = ids.get(&target.entity.to_bits()) else { self.reset_session(); return };
            target.entity = entity;
            for reference in &mut target.references {
                if let Some(mapped) = reference.entity.and_then(|old| ids.get(&old.to_bits())) { reference.entity = Some(*mapped); }
            }
        }
        self.invalid_settings = self.invalid_settings.drain().filter_map(|(entity, reason)| ids.get(&entity.to_bits()).map(|&mapped| (mapped, reason))).collect();
        if let Some(frame) = self.completed.as_mut().and_then(Rc::get_mut) && let Simulation::TwoD(sim) = &mut frame.simulation {
            sim.remap_collision_entities(|entity| ids.get(&entity.to_bits()).copied().unwrap_or(entity));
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

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn generation(&self) -> u64 { self.generation }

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
        let parent = match &target.config {
            Config::TwoD(config) => match config.seed { ParticleSeed::Fixed(seed) => seed, ParticleSeed::RandomOnPlay => random_seed() },
            Config::ThreeD(config) => config.seed,
        };
        let mut seeds = SessionSeeds { parent, children: [0; 2] };
        let random_children = target.references.iter().filter_map(|reference| reference.awake_config(target.entity)).filter(|config| config.seed == ParticleSeed::RandomOnPlay);
        for (slot, _) in seeds.children.iter_mut().zip(random_children) {
            *slot = random_seed();
        }
        self.completed = Some(CompletedFrame::new(Simulation::new(target, seeds), 0, seeds));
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
        let collision = self.collision_query_3d.as_deref().zip(self.target.as_ref()).map(|(physics, target)| three_d::Collision { physics, entity: target.entity });
        completed.simulation.step(self.collision_query.as_ref(), collision);
        completed.quads = Default::default();
        completed.frame += 1;
        let frame = completed.frame;
        let finished = match &completed.simulation {
            Simulation::TwoD(sim) => !sim.is_playing(scene::EMITTER) && sim.sub_emitter_step().alive == 0,
            Simulation::ThreeD(sim) => self.mode == Playback::Playing && three_d::finished(sim),
        };
        if finished { self.mode = Playback::Finished; }
        self.extend_axis(frame);
    }

    fn restart(&mut self) {
        if !self.enabled() || self.replay.is_some() { return; }
        if self.completed.is_none() { return; }
        self.feedback = None;
        self.stop_clock();
        let seeds = self.completed.as_ref().unwrap().seeds;
        self.completed = Some(CompletedFrame::new(Simulation::new(self.target.as_ref().unwrap(), seeds), 0, seeds));
        if !self.is_3d() || self.mode != Playback::Playing { self.mode = Playback::Paused; }
    }

    fn stop(&mut self) {
        self.cancel_pending();
        self.completed = None;
        self.mode = Playback::Ready;
        self.feedback = None;
        self.stop_clock();
    }

    pub(crate) fn reset_clock(&mut self) { self.stop_clock(); }

    pub(crate) fn disabled_colliders(&self) -> usize { self.collision_query.as_ref().map_or(0, ParticleQuerySnapshot2D::disabled_colliders) }

    pub(crate) fn collision_layers(&self) -> Option<me_physics::ParticleCollisionLayers2D> {
        self.collision_query.as_ref().map(|snapshot| snapshot.queries().particle_collision_layers_2d())
    }

    pub(crate) fn collision_budget(&self) -> Option<(me_vfx::ParticleCollisionStats2D, u32, u32)> {
        let sim = self.completed.as_ref()?.simulation.two_d()?;
        Some((sim.stats(scene::EMITTER)?.collision, sim.step_collision_queries_used(), sim.max_collision_queries_per_step()))
    }

    pub(crate) fn trail_stats(&self) -> Option<me_vfx::ParticleTrailStats2D> {
        if self.suspended { return None; }
        let stats = self.completed.as_ref()?.simulation.two_d()?.trail_stats();
        stats.has_enabled_emitters.then_some(stats)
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
        let completed = self.completed.as_ref().unwrap();
        if completed.frame == u64::from(frame) && completed.static_pose { return; }
        let seeds = completed.seeds;
        self.replay = Some(Replay {
            id: RequestId { generation: self.generation, sequence: self.sequence },
            target: frame, simulated: 0, simulation: Simulation::new(self.target.as_ref().unwrap(), seeds), seeds,
        });
    }

    fn advance_replay(&mut self, max_steps: u32) {
        let Some(replay) = self.replay.as_mut() else { return };
        let deadline = Instant::now() + REPLAY_TIME_PER_UPDATE;
        for _ in 0..max_steps {
            if replay.simulated == replay.target { break; }
            let collision = self.collision_query_3d.as_deref().zip(self.target.as_ref()).map(|(physics, target)| three_d::Collision { physics, entity: target.entity });
            replay.simulation.step(self.collision_query.as_ref(), collision);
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
            if self.visible && self.is_3d() { self.cancel_pending(); }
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

    pub(crate) fn completed_config_2d(&self) -> Option<&ParticleSystem2D> {
        Some(self.completed.as_ref()?.simulation.two_d()?.emitter(scene::EMITTER)?.config)
    }

    pub(crate) fn prewarm_steps(&self) -> Option<u64> {
        let Simulation::TwoD(simulation) = &self.completed.as_ref()?.simulation else { return None; };
        Some(simulation.emitter(scene::EMITTER)?.prewarm_steps)
    }

    pub(crate) fn seed(&self) -> Option<u32> { self.completed.as_ref().map(|frame| frame.seeds.parent) }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn sampled_emitter(&self, entity: Entity) -> Option<(&ParticleSimulation2D, u64)> {
        let target = self.target.as_ref()?;
        let key = if target.entity == entity { scene::EMITTER }
            else { target.references.iter().position(|reference| reference.entity == Some(entity))? as u64 + 1 };
        Some((self.completed.as_ref()?.simulation.two_d()?, key))
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn motion_samples(&self) -> Vec<me_vfx::ParticleMotionSample2D> {
        self.completed.as_ref().and_then(|frame| frame.simulation.two_d()).map_or_else(Vec::new, |sim| sim.motion_samples(scene::EMITTER))
    }

    pub(crate) fn stats(&self) -> ParticleStats2D {
        self.completed.as_ref().and_then(|frame| frame.simulation.two_d()).and_then(|sim| sim.stats(scene::EMITTER)).unwrap_or_default()
    }

    pub(crate) fn stats_3d(&self) -> ParticleStats3D {
        self.completed.as_ref().and_then(|frame| frame.simulation.three_d()).and_then(|sim| sim.emitter(scene::EMITTER)).map_or_else(ParticleStats3D::default, |emitter| emitter.stats)
    }

    fn frame_readout(&self, state: &crate::state::EditorState) -> Option<(String, bool)> {
        let target = self.target.as_ref().filter(|_| self.input.details_open)?;
        let config = target.config.two_d().filter(|config| config.flipbook.is_active())?;
        let order = match config.sort_mode {
            me_vfx::ParticleSortMode::OldestFirst => "Oldest→Youngest",
            me_vfx::ParticleSortMode::YoungestFirst => "Youngest→Oldest",
        };
        let quads = if self.suspended || state.hidden_entities.contains(&target.entity.to_bits()) { &[] } else { self.quads() };
        let mut missing = false;
        let mut values = quads.iter().take(16).filter_map(|quad| {
            let k = quad.frame_index?;
            let frame = config.flipbook.frames.get(k as usize)?;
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
        self.completed.as_ref().and_then(|frame| frame.simulation.two_d().map(|sim| frame.quads[key as usize].get_or_init(|| sim.quads(key)).as_slice())).unwrap_or_default()
    }
}
