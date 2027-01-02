use std::collections::HashMap;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

use me_app::{App, ParticleFixedUpdate2D, PhysicsFixedUpdate, Plugin, Stage, Time};
use me_ecs::bevy_ecs::schedule::{IntoScheduleConfigs, common_conditions::{any_with_component, resource_exists}};
use me_ecs::propagate_transforms_system;
use me_ecs::{DetectChanges, Entity, HierarchyOrder, Query, Ref, ResMut, Resource, SceneHierarchy, SceneRecordId, World, WorldTransform};
#[cfg(feature = "physics-2d")]
use me_ecs::Res;
use me_ecs::bevy_ecs::system::RunSystemOnce;

#[cfg(feature = "physics-2d")]
use me_physics::PhysicsWorld2D;
use crate::ParticleSystem2D;
use crate::script_emit::ScriptEmitQueue;
use crate::simulation::{EmitterInput2D, InvalidParticleFixedStep2D, ParticleDiagnostic2D, ParticleSimulation2D};

type EmitterQuery<'w, 's> = Query<'w, 's, (Entity, Ref<'static, ParticleSystem2D>, Option<&'static HierarchyOrder>, &'static WorldTransform)>;
type RecordQuery<'w, 's> = Query<'w, 's, (Entity, &'static SceneRecordId)>;

/// Refresh the emitter pose after fixed scripts and physics before advancing particles.
pub struct ParticlePlugin2D;

impl Plugin for ParticlePlugin2D {
    fn name(&self) -> &'static str { "me.vfx.particle_2d" }

    fn build(&self, app: &mut App) {
        app.add_systems(Stage::FixedUpdate, (propagate_transforms_system.run_if(any_with_component::<ParticleSystem2D>), particle_fixed_update_2d.in_set(ParticleFixedUpdate2D))
            .chain().after(PhysicsFixedUpdate).run_if(resource_exists::<ParticleRuntime2D>));
    }
}

/// A Play/Player session. RenderExtract reads its most recently completed fixed snapshot.
#[derive(Resource)]
pub struct ParticleRuntime2D {
    simulation: ParticleSimulation2D,
    reported: HashMap<u64, ParticleDiagnostic2D>,
    budget_reported: HashMap<u64, u64>,
    prewarm_reported: HashMap<u64, u64>,
}

/// Shared with hosts that own the global Play pause control.
#[derive(Clone, Default, Resource)]
pub struct ParticlePause2D(Arc<AtomicBool>);

impl ParticlePause2D {
    pub fn set(&self, paused: bool) { self.0.store(paused, Ordering::Relaxed); }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParticleState2D {
    pub particle_count: usize,
    pub is_playing: bool,
    pub is_paused: bool,
}

/// The CPU simulation is observable only between its exclusive sync, step and control operations.
pub fn get_particle_state_2d(world: &World, entity: Entity) -> Option<ParticleState2D> {
    world.get::<ParticleSystem2D>(entity)?;
    let simulation = world.get_resource::<ParticleRuntime2D>()?.simulation();
    let key = entity.to_bits();
    let particle_count = simulation.stats(key)?.alive;
    let running = simulation.is_playing(key);
    let paused = world.get_resource::<ParticlePause2D>().is_some_and(|pause| pause.0.load(Ordering::Relaxed));
    Some(ParticleState2D { particle_count, is_playing: running && !paused, is_paused: running && paused })
}

impl ParticleRuntime2D {
    pub fn simulation(&self) -> &ParticleSimulation2D { &self.simulation }
    pub fn simulation_mut(&mut self) -> &mut ParticleSimulation2D { &mut self.simulation }

    fn sync(&mut self, emitters: &EmitterQuery<'_, '_>, hierarchy: &SceneHierarchy<'_, '_>, records: &RecordQuery<'_, '_>) {
        self.simulation.sync_inputs_with_record_ids_and_hints(
            emitters.iter().map(|(entity, config, hierarchy_order, transform)| {
                let changed = config.is_changed();
                (
                    EmitterInput2D {
                        key: entity.to_bits(),
                        hierarchy_order: hierarchy_order.map_or(u32::MAX, |order| order.0),
                        hierarchy_active: hierarchy.is_active(entity),
                        config: config.into_inner(),
                        world_transform: transform.to_mat4(),
                    },
                    changed,
                )
            }),
            records.iter().map(|(entity, id)| (id.0, entity.to_bits())),
        );
    }

    fn report_diagnostics(&mut self) {
        let simulation = &self.simulation;
        self.budget_reported.retain(|key, generation| simulation.emitter(*key).and_then(|emitter| emitter.session_generation) == Some(*generation));
        self.reported.retain(|key, _| simulation.emitter(*key).is_some_and(|emitter| emitter.diagnostic.is_some()));
        self.prewarm_reported.retain(|key, generation| simulation.emitter(*key).and_then(|emitter| emitter.session_generation) == Some(*generation));
        for emitter in simulation.emitters() {
            if let (Some(duration_steps), Some(generation)) = (emitter.prewarm_clipped_from, emitter.session_generation)
                && self.prewarm_reported.insert(emitter.key, generation) != Some(generation) {
                tracing::warn!(entity = emitter.key, generation, duration_steps, prewarm_steps = emitter.prewarm_steps,
                    fixed_dt = simulation.fixed_dt(), "ParticleSystem2D prewarm clipped");
            }
            if emitter.diagnostic == Some(&ParticleDiagnostic2D::CollisionBudgetExhausted) {
                if let Some(generation) = emitter.session_generation && self.budget_reported.insert(emitter.key, generation) != Some(generation) {
                    tracing::warn!(entity = emitter.key, diagnostic = %ParticleDiagnostic2D::CollisionBudgetExhausted, "ParticleSystem2D");
                }
                continue;
            }
            if let Some(diagnostic) = emitter.diagnostic
                && self.reported.get(&emitter.key) != Some(diagnostic)
            {
                tracing::warn!(entity = emitter.key, %diagnostic, "ParticleSystem2D");
                self.reported.insert(emitter.key, diagnostic.clone());
            }
        }
    }
}

/// Reset and populate the F0 snapshot once the initial hierarchy has propagated.
pub fn initialize_particle_simulation_2d(world: &mut World) -> Result<(), InvalidParticleFixedStep2D> {
    world.remove_resource::<ParticleRuntime2D>();
    let startup = world.remove_resource::<ScriptEmitQueue>();
    let mut simulation = ParticleSimulation2D::new(world.resource::<Time>().fixed_step_seconds())?;
    simulation.script_emit = startup;
    world.insert_resource(ParticleRuntime2D { simulation, reported: HashMap::new(), budget_reported: HashMap::new(), prewarm_reported: HashMap::new() });
    if let Some(source) = world.remove_resource::<crate::ParticleReplaySeedSource2D>() {
        world.resource_mut::<ParticleRuntime2D>().simulation.set_replay_seed_source(source);
    }
    sync_particle_simulation_2d(world);
    Ok(())
}

/// Update emitter membership at a scene boundary while keeping live particle sessions.
pub fn sync_particle_simulation_2d(world: &mut World) {
    if !world.contains_resource::<ParticleRuntime2D>() { return; }
    world.run_system_once(|mut runtime: ResMut<ParticleRuntime2D>, emitters: EmitterQuery, hierarchy: SceneHierarchy, records: RecordQuery| {
        runtime.sync(&emitters, &hierarchy, &records);
        runtime.report_diagnostics();
    }).expect("particle initialization has the ParticleRuntime2D resource");
}

/// Clear the snapshot on Stop or scene replacement.
pub fn reset_particle_simulation_2d(world: &mut World) {
    world.remove_resource::<ParticleRuntime2D>();
    world.remove_resource::<ScriptEmitQueue>();
}

/// Schedule in FixedUpdate after fixed scripts, physics writeback and hierarchy propagation.
#[cfg(feature = "physics-2d")]
pub fn particle_fixed_update_2d(runtime: Option<ResMut<ParticleRuntime2D>>, emitters: EmitterQuery, hierarchy: SceneHierarchy, physics: Option<Res<PhysicsWorld2D>>, records: RecordQuery) {
    let Some(mut runtime) = runtime else { return };
    runtime.sync(&emitters, &hierarchy, &records);
    if let Some(physics) = physics { runtime.simulation.step_with_collision(&*physics); } else { runtime.simulation.step(); }
    runtime.report_diagnostics();
}

/// Schedule in FixedUpdate after fixed scripts, physics writeback and hierarchy propagation.
#[cfg(not(feature = "physics-2d"))]
pub fn particle_fixed_update_2d(runtime: Option<ResMut<ParticleRuntime2D>>, emitters: EmitterQuery, hierarchy: SceneHierarchy, records: RecordQuery) {
    let Some(mut runtime) = runtime else { return };
    runtime.sync(&emitters, &hierarchy, &records);
    runtime.simulation.step();
    runtime.report_diagnostics();
}
