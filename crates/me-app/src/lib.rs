//! MEngine v2 Layer-1.5 Application & Schedule host.
//!
//! Built directly on `bevy_ecs::schedule::Schedule` and `me-jobs` (`bevy_tasks`) so there is
//! ONE scheduler, ONE plugin contract, and ONE deterministic frame loop shared across
//! `me-player`, `me-editor`, headless `me-cli agent-serve`, and external `plugins/*`.

use bevy_ecs::schedule::{IntoScheduleConfigs, Schedule, ScheduleLabel};
use me_base::{TypeRegistry, ReflectedType};
use me_ecs::{
    propagate_transforms_system, HierarchyBuckets, LocalTransform, Resource, World, WorldTransform,
};
use me_jobs::{init_task_pools, TaskPoolConfig};
use std::collections::HashSet;

/// Unified stage ordering executed on every frame tick.
#[repr(usize)]
#[derive(ScheduleLabel, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Stage {
    First = 0,
    Input = 1,
    FixedUpdate = 2,
    ScriptUpdate = 3,
    Physics = 4,
    Animation = 5,
    PostUpdate = 6,
    RenderExtract = 7,
    Last = 8,
}

/// Fixed-step physics systems, ordered after script callbacks when both are installed.
#[derive(bevy_ecs::schedule::SystemSet, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct PhysicsFixedUpdate;

#[derive(bevy_ecs::schedule::SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParticleFixedUpdate2D;

/// Selects between zero-lag editor interaction and overlapped player pipelining.
#[derive(Resource, Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FrameExecutionMode {
    /// Same-frame Extract -> Render (no 1-frame gizmo drag latency).
    #[default]
    EditorLowLatency,
    /// Overlapped Frame N render with Frame N+1 simulation.
    PlayerPipelined,
}

const DEFAULT_FIXED_STEP_SECONDS: f64 = 1.0 / 60.0;

/// Engine simulation clock with NaN-guarded, substep-clamped fixed timestep accumulator.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Time {
    pub delta_seconds: f32,
    pub elapsed_seconds: f64,
    pub unscaled_delta_seconds: f32,
    pub unscaled_elapsed_seconds: f64,
    pub time_scale: f32,
    pub fixed_dt: f32,
    pub max_fixed_substeps: u32,
    pub fixed_accumulator: f64,
    pub fixed_steps_this_frame: u32,
    /// The current frame was advanced by the explicit fixed-step entry point.
    pub single_fixed_step: bool,
    pub frame_count: u64,
}

impl Default for Time {
    fn default() -> Self {
        Self {
            delta_seconds: 0.0,
            elapsed_seconds: 0.0,
            unscaled_delta_seconds: 0.0,
            unscaled_elapsed_seconds: 0.0,
            time_scale: 1.0,
            fixed_dt: DEFAULT_FIXED_STEP_SECONDS as f32,
            max_fixed_substeps: 8,
            fixed_accumulator: 0.0,
            fixed_steps_this_frame: 0,
            single_fixed_step: false,
            frame_count: 0,
        }
    }
}

impl Time {
    /// Reset simulation state for a new session while retaining fixed-step configuration.
    pub fn reset(&mut self) {
        *self = Self { fixed_dt: self.fixed_dt, max_fixed_substeps: self.max_fixed_substeps, ..Self::default() };
    }

    /// Fixed interval for authoring-time calculations, preserving the exact default 60 Hz.
    pub fn fixed_step_seconds(&self) -> f64 {
        if self.fixed_dt == DEFAULT_FIXED_STEP_SECONDS as f32 { DEFAULT_FIXED_STEP_SECONDS } else if self.fixed_dt == 1e-4_f32 { 1e-4 } else { f64::from(self.fixed_dt) }
    }

    /// The interval actually used to count and subtract accumulator steps.
    pub fn effective_fixed_step_seconds(&self) -> f64 {
        if self.fixed_dt.is_finite() {
            f64::from(self.fixed_dt.max(1e-4))
        } else {
            DEFAULT_FIXED_STEP_SECONDS
        }
    }

    pub fn fixed_interpolation_alpha(&self) -> f32 {
        if !self.fixed_accumulator.is_finite() {
            return 0.0;
        }
        (self.fixed_accumulator / self.effective_fixed_step_seconds()).clamp(0.0, 1.0) as f32
    }

    pub fn set_time_scale(&mut self, scale: f32) -> bool {
        if !scale.is_finite() || scale < 0.0 { return false; }
        self.time_scale = scale;
        true
    }

    pub fn time_scale(&self) -> f32 {
        if self.time_scale.is_finite() && self.time_scale >= 0.0 { self.time_scale } else { 1.0 }
    }

    /// Advance clock by raw `dt` (clamped against NaN/negative/huge spikes) and compute substeps.
    pub fn advance(&mut self, raw_dt: f32) -> u32 {
        let dt = if raw_dt.is_finite() && raw_dt >= 0.0 {
            raw_dt.min(0.25)
        } else {
            0.0
        };
        let scale = self.time_scale();
        let scaled = f64::from(dt) * f64::from(scale);
        self.begin_frame(scaled, f64::from(dt));

        self.single_fixed_step = false;
        if scale == 0.0 {
            self.fixed_steps_this_frame = 0;
            return 0;
        }
        let fixed = self.effective_fixed_step_seconds();
        self.fixed_accumulator += scaled;
        let mut steps = 0u32;
        while self.fixed_accumulator >= fixed && steps < self.max_fixed_substeps {
            self.fixed_accumulator -= fixed;
            steps += 1;
        }
        if steps == self.max_fixed_substeps && self.fixed_accumulator >= fixed {
            // Drop excess lag cleanly instead of spiraling to death.
            self.fixed_accumulator = 0.0;
        }
        self.fixed_steps_this_frame = steps;
        steps
    }

    fn begin_frame(&mut self, dt: f64, unscaled: f64) {
        self.delta_seconds = dt as f32;
        self.elapsed_seconds += dt;
        self.unscaled_delta_seconds = unscaled as f32;
        self.unscaled_elapsed_seconds += unscaled;
        self.frame_count = self.frame_count.wrapping_add(1);
    }

    fn advance_fixed_once(&mut self) {
        let dt = self.effective_fixed_step_seconds().max(1e-4);
        self.begin_frame(dt, dt);
        self.fixed_steps_this_frame = 1;
        self.single_fixed_step = true;
    }
}

/// Reflection registry stored as an ECS resource so `me-scene`, `me-agent`, and `me-editor` share it.
#[derive(Resource, Default)]
pub struct AppTypeRegistry(pub TypeRegistry);

/// First-class extension contract used by both built-in subsystems and external `plugins/*`.
pub trait Plugin: Send + Sync + 'static {
    fn name(&self) -> &'static str;
    fn build(&self, app: &mut App);
}

pub struct App {
    pub world: World,
    schedules: [Schedule; 9],
    stage_has_systems: [bool; 9],
    installed_plugins: HashSet<&'static str>,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        init_task_pools(TaskPoolConfig::default());
        let mut world = World::new();
        world.insert_resource(Time::default());
        world.insert_resource(FrameExecutionMode::default());
        world.insert_resource(HierarchyBuckets::default());

        let mut registry = TypeRegistry::new();
        registry.register::<LocalTransform>();
        world.insert_resource(AppTypeRegistry(registry));

        let schedules = [
            Schedule::new(Stage::First),
            Schedule::new(Stage::Input),
            Schedule::new(Stage::FixedUpdate),
            Schedule::new(Stage::ScriptUpdate),
            Schedule::new(Stage::Physics),
            Schedule::new(Stage::Animation),
            Schedule::new(Stage::PostUpdate),
            Schedule::new(Stage::RenderExtract),
            Schedule::new(Stage::Last),
        ];

        let mut app = Self {
            world,
            schedules,
            stage_has_systems: [false; 9],
            installed_plugins: HashSet::new(),
        };
        // Core transform propagation always runs in PostUpdate.
        app.add_systems(Stage::PostUpdate, propagate_transforms_system);
        app
    }

    #[inline]
    fn stage_index(stage: Stage) -> usize {
        stage as usize
    }

    pub fn add_plugin<P: Plugin>(&mut self, plugin: P) -> &mut Self {
        let name = plugin.name();
        if self.installed_plugins.insert(name) {
            tracing::debug!(plugin = name, "installing plugin");
            plugin.build(self);
        }
        self
    }

    pub fn has_plugin(&self, name: &str) -> bool {
        self.installed_plugins.contains(name)
    }

    pub fn add_systems<M>(
        &mut self,
        stage: Stage,
        systems: impl IntoScheduleConfigs<bevy_ecs::system::ScheduleSystem, M>,
    ) -> &mut Self {
        let idx = Self::stage_index(stage);
        self.schedules[idx].add_systems(systems);
        self.stage_has_systems[idx] = true;
        self
    }

    /// Declare ordering across plugins without depending on their concrete systems.
    pub fn configure_sets<M>(&mut self, stage: Stage, sets: impl IntoScheduleConfigs<bevy_ecs::schedule::InternedSystemSet, M>) -> &mut Self {
        self.schedules[Self::stage_index(stage)].configure_sets(sets);
        self
    }

    pub fn insert_resource<R: Resource>(&mut self, resource: R) -> &mut Self {
        self.world.insert_resource(resource);
        self
    }

    pub fn register_type<T: ReflectedType>(&mut self) -> &mut Self {
        self.world
            .resource_mut::<AppTypeRegistry>()
            .0
            .register::<T>();
        self
    }

    /// Execute one complete deterministic engine frame tick.
    pub fn tick(&mut self, delta_seconds: f32) {
        self.tick_with_scopes(delta_seconds, |_| ());
    }

    /// Keep the returned guard alive for each schedule run, including every fixed substep.
    pub fn tick_with_scopes<G>(&mut self, delta_seconds: f32, scope: impl FnMut(Stage) -> G) {
        me_base::new_profiler_frame();
        me_base::profile_scope!("me_app::tick");
        let fixed_steps = self.world.resource_mut::<Time>().advance(delta_seconds);
        self.run_frame(fixed_steps, scope);
    }

    /// Execute a complete application frame with one fixed update, leaving accrued realtime lag untouched.
    pub fn tick_fixed_once(&mut self) {
        me_base::new_profiler_frame();
        me_base::profile_scope!("me_app::tick_fixed_once");
        self.world.resource_mut::<Time>().advance_fixed_once();
        self.run_frame(1, |_| ());
    }

    fn run_frame<G>(&mut self, fixed_steps: u32, mut scope: impl FnMut(Stage) -> G) {
        let mut run = |stage| self.run_stage(stage, &mut scope);
        run(Stage::First);
        run(Stage::Input);
        for _ in 0..fixed_steps {
            run(Stage::FixedUpdate);
        }
        run(Stage::ScriptUpdate);
        run(Stage::Physics);
        run(Stage::Animation);
        run(Stage::PostUpdate);
        run(Stage::RenderExtract);
        run(Stage::Last);
    }

    #[inline]
    fn run_stage<G>(&mut self, stage: Stage, scope: &mut impl FnMut(Stage) -> G) {
        let _guard = scope(stage);
        let idx = Self::stage_index(stage);
        if self.stage_has_systems[idx] {
            self.schedules[idx].run(&mut self.world);
        }
    }

    /// Editor-only presentation refresh: propagates transforms and extracts the render scene
    /// without advancing `Time`, `FixedUpdate` physics, `ScriptUpdate`, or `Animation`.
    pub fn tick_edit_only(&mut self) {
        self.tick_edit_only_with_scopes(|_| ());
    }

    /// Keep the returned guard alive for each editor presentation schedule run.
    pub fn tick_edit_only_with_scopes<G>(&mut self, mut scope: impl FnMut(Stage) -> G) {
        me_base::new_profiler_frame();
        me_base::profile_scope!("me_app::tick_edit_only");
        self.run_stage(Stage::PostUpdate, &mut scope);
        self.run_stage(Stage::RenderExtract, &mut scope);
    }
}

/// Core default plugin confirming core ECS components are registered.
pub struct CorePlugin;

impl Plugin for CorePlugin {
    fn name(&self) -> &'static str {
        "me.core"
    }

    fn build(&self, _app: &mut App) {
        let _ = std::mem::size_of::<WorldTransform>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::Vec3;

    #[derive(Resource, Default)]
    struct Counter(u32);

    fn bump_counter(mut c: me_ecs::ResMut<Counter>) {
        c.0 += 1;
    }

    #[test]
    fn time_reset_retains_fixed_step_configuration() {
        let mut time = Time { fixed_dt: 0.0625, max_fixed_substeps: 2, ..Time::default() };
        assert_eq!(time.advance(f32::INFINITY), 0);
        assert_eq!(time.advance(0.1875), 2);
        assert_eq!(time.fixed_accumulator, 0.0);
        assert_eq!(time.advance(0.03125), 0);
        time.reset();
        assert_eq!((time.fixed_dt, time.max_fixed_substeps), (0.0625, 2));
        assert_eq!((time.delta_seconds, time.elapsed_seconds, time.fixed_accumulator), (0.0, 0.0, 0.0));
        assert_eq!((time.frame_count, time.fixed_steps_this_frame), (0, 0));
        assert_eq!(time.advance(time.fixed_dt), 1);
    }

    #[test]
    fn time_scale_preserves_fixed_lag_while_paused() {
        let mut time = Time { fixed_dt: 0.125, ..Time::default() };
        assert_eq!(time.time_scale(), 1.0);
        assert!(!time.set_time_scale(f32::NAN));
        assert!(!time.set_time_scale(-1.0));
        assert!(time.set_time_scale(0.5));
        assert_eq!(time.advance(0.125), 0);
        assert_eq!((time.delta_seconds, time.unscaled_delta_seconds, time.fixed_accumulator), (0.0625, 0.125, 0.0625));

        assert!(time.set_time_scale(0.0));
        assert_eq!(time.advance(0.25), 0);
        assert_eq!((time.elapsed_seconds, time.unscaled_elapsed_seconds, time.fixed_accumulator), (0.0625, 0.375, 0.0625));
        time.advance_fixed_once();
        assert_eq!((time.fixed_steps_this_frame, time.fixed_accumulator), (1, 0.0625));
        assert!(time.set_time_scale(2.0));
        assert_eq!(time.advance(0.03125), 1);
        assert_eq!((time.delta_seconds, time.unscaled_delta_seconds, time.fixed_accumulator), (0.0625, 0.03125, 0.0));
    }

    #[test]
    fn app_runs_fixed_substeps_and_propagates_transforms() {
        let mut app = App::new();
        app.add_plugin(CorePlugin)
            .insert_resource(Counter::default())
            .add_systems(Stage::FixedUpdate, bump_counter);

        let e = app
            .world
            .spawn((
                LocalTransform::from_translation(Vec3::new(3.0, 4.0, 5.0)),
                WorldTransform::IDENTITY,
            ))
            .id();

        // 51ms => 3 fixed substeps at 60Hz (16.67ms each)
        app.tick(0.051);
        assert_eq!(app.world.resource::<Counter>().0, 3);
        let wt = app.world.get::<WorldTransform>(e).unwrap().translation();
        assert!((wt - Vec3::new(3.0, 4.0, 5.0)).length() < 1e-4);
    }

    #[test]
    fn fixed_once_runs_a_complete_frame_at_240_hz() {
        let mut app = App::new();
        app.insert_resource(VecStages::default());
        for stage in [Stage::First, Stage::Input, Stage::FixedUpdate, Stage::ScriptUpdate, Stage::Physics, Stage::Animation, Stage::PostUpdate, Stage::RenderExtract, Stage::Last] {
            app.add_systems(stage, move |mut stages: me_ecs::ResMut<VecStages>| stages.0.push(stage));
        }
        app.insert_resource(Time { fixed_dt: 1.0 / 240.0, max_fixed_substeps: 0, fixed_accumulator: 0.2, ..Time::default() });
        app.tick_fixed_once();
        assert_eq!(app.world.resource::<VecStages>().0, [Stage::First, Stage::Input, Stage::FixedUpdate, Stage::ScriptUpdate, Stage::Physics, Stage::Animation, Stage::PostUpdate, Stage::RenderExtract, Stage::Last]);
        let time = app.world.resource::<Time>();
        assert_eq!(time.delta_seconds, 1.0 / 240.0);
        assert_eq!(time.elapsed_seconds, f64::from(time.fixed_dt));
        assert_eq!(time.fixed_accumulator, 0.2);
        assert_eq!((time.frame_count, time.fixed_steps_this_frame), (1, 1));
        assert_eq!(Time::default().fixed_step_seconds(), 1.0 / 60.0);
        assert_eq!(Time { fixed_dt: 1e-4, ..Time::default() }.fixed_step_seconds(), 1e-4);
    }

    #[test]
    fn scoped_ticks_wrap_each_schedule_without_changing_time() {
        use std::sync::{Arc, Mutex};

        struct Guard<'a>(&'a Mutex<Vec<(Stage, &'static str)>>, Stage);
        impl Drop for Guard<'_> {
            fn drop(&mut self) { self.0.lock().unwrap().push((self.1, "end")); }
        }

        let mut app = App::new();
        app.insert_resource(Time { fixed_dt: 0.0625, max_fixed_substeps: 2, ..Time::default() });
        let events = Arc::new(Mutex::new(Vec::new()));
        let stages = [Stage::First, Stage::Input, Stage::FixedUpdate, Stage::ScriptUpdate, Stage::Physics, Stage::Animation, Stage::PostUpdate, Stage::RenderExtract, Stage::Last];
        for stage in stages {
            let events = Arc::clone(&events);
            app.add_systems(stage, move || events.lock().unwrap().push((stage, "run")));
        }
        let scope = |stage| {
            events.lock().unwrap().push((stage, "begin"));
            Guard(events.as_ref(), stage)
        };
        let expected = |stages: &[Stage]| stages.iter().flat_map(|&stage| [(stage, "begin"), (stage, "run"), (stage, "end")]).collect::<Vec<_>>();

        app.tick_with_scopes(0.15625, scope);
        let mut play = stages.to_vec();
        play.insert(2, Stage::FixedUpdate);
        assert_eq!(std::mem::take(&mut *events.lock().unwrap()), expected(&play));
        let time = |app: &App| {
            let time = app.world.resource::<Time>();
            (time.frame_count, time.fixed_steps_this_frame, time.delta_seconds, time.elapsed_seconds, time.fixed_accumulator)
        };
        assert_eq!(time(&app), (1, 2, 0.15625, 0.15625, 0.03125));

        app.tick_edit_only_with_scopes(scope);
        assert_eq!(std::mem::take(&mut *events.lock().unwrap()), expected(&[Stage::PostUpdate, Stage::RenderExtract]));
        assert_eq!(time(&app), (1, 2, 0.15625, 0.15625, 0.03125));

        app.tick_with_scopes(0.0, scope);
        play.retain(|stage| *stage != Stage::FixedUpdate);
        assert_eq!(*events.lock().unwrap(), expected(&play));
        assert_eq!(time(&app), (2, 0, 0.0, 0.15625, 0.03125));
    }

    #[test]
    fn time_nan_safety_in_fixed_once_and_interpolation_alpha() {
        let mut time = Time { fixed_dt: f32::NAN, fixed_accumulator: f64::NAN, ..Time::default() };
        assert_eq!(time.fixed_interpolation_alpha(), 0.0);
        time.fixed_accumulator = f64::INFINITY;
        assert_eq!(time.fixed_interpolation_alpha(), 0.0);
        time.fixed_accumulator = f64::NEG_INFINITY;
        assert_eq!(time.fixed_interpolation_alpha(), 0.0);
        time.advance_fixed_once();
        assert!(time.delta_seconds.is_finite() && time.delta_seconds > 0.0);
        assert!(time.elapsed_seconds.is_finite() && time.elapsed_seconds > 0.0);
        assert!(time.unscaled_delta_seconds.is_finite() && time.unscaled_delta_seconds > 0.0);
        assert!(time.unscaled_elapsed_seconds.is_finite() && time.unscaled_elapsed_seconds > 0.0);
        assert_eq!((time.fixed_steps_this_frame, time.single_fixed_step), (1, true));
    }

    #[derive(Default, Resource)]
    struct VecStages(Vec<Stage>);
}
