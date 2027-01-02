use std::collections::HashMap;

use me_app::Time;
use me_base::Mat4;
use me_ecs::bevy_ecs::system::RunSystemOnce;
#[cfg(feature = "physics-3d")]
use me_ecs::Res;
use me_ecs::{DetectChanges, Entity, HierarchyOrder, Query, Ref, ResMut, Resource, SceneHierarchy, World, WorldTransform};
#[cfg(feature = "physics-3d")]
use me_physics::PhysicsWorld3D;

#[cfg(feature = "physics-3d")]
use crate::ParticleCollisionQuery3D;
use crate::{EmitterInput3D, InvalidParticleFixedStep3D, ParticleGpuJournal3D, ParticleModules3D, ParticleSimulation3D, ParticleSystem3D};
use crate::simulation_3d::SyncMode;

type EmitterQuery<'w, 's> = Query<'w, 's, (Entity, Ref<'static, ParticleSystem3D>, Option<Ref<'static, ParticleModules3D>>, Option<&'static HierarchyOrder>, Option<&'static WorldTransform>)>;

#[derive(Clone, Copy)]
pub enum ParticlePlayback3D { Restart, Stop }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParticlePlaybackResult3D { Queued, Unavailable, TargetMissing, Inactive }

#[derive(Default, Resource)]
struct StartupPlayback3D(HashMap<Entity, ParticlePlayback3D>);

/// The Game or Player session. Render extraction reads its last completed step.
#[derive(Resource)]
pub struct ParticleRuntime3D {
    simulation: ParticleSimulation3D,
    playback: HashMap<Entity, ParticlePlayback3D>,
    gpu_journal: ParticleGpuJournal3D,
}

impl ParticleRuntime3D {
    pub fn simulation(&self) -> &ParticleSimulation3D { &self.simulation }
    pub fn gpu_journal(&self) -> &ParticleGpuJournal3D { &self.gpu_journal }
    pub fn gpu_journal_mut(&mut self) -> &mut ParticleGpuJournal3D { &mut self.gpu_journal }

    fn sync(&mut self, emitters: &EmitterQuery<'_, '_>, hierarchy: &SceneHierarchy<'_, '_>, mode: SyncMode) {
        let fixed_dt = self.simulation.fixed_dt();
        let gpu_gen = self.gpu_journal.sync_begin();
        let sim_gen = self.simulation.sync_begin();
        for (entity, config, modules, order, transform) in emitters.iter() {
            let key = entity.to_bits();
            let config_changed = config.is_changed();
            let modules_changed = modules.as_ref().is_some_and(DetectChanges::is_changed);
            let input = EmitterInput3D {
                key,
                hierarchy_order: order.map_or(u32::MAX, |order| order.0),
                hierarchy_active: hierarchy.is_active(entity),
                config: &config,
                world_transform: transform.map_or(Mat4::ZERO, WorldTransform::to_mat4),
            };
            if self.gpu_journal.is_owned(key) {
                self.gpu_journal.sync_input(input, config_changed, fixed_dt, gpu_gen);
            } else {
                self.simulation.sync_input(input, modules.as_deref(), config_changed, modules_changed, sim_gen, mode);
            }
        }
        self.gpu_journal.sync_finish(gpu_gen);
        self.simulation.sync_finish(sim_gen);
    }

    pub fn sync_owned_changes(&mut self, emitters: &EmitterQuery<'_, '_>, hierarchy: &SceneHierarchy<'_, '_>) {
        self.sync(emitters, hierarchy, SyncMode::Snapshot);
    }
}

/// Accept startup script commands before the initial transforms are synchronized.
pub fn begin_particle_playback_3d(world: &mut World) {
    reset_particle_simulation_3d(world);
    world.insert_resource(StartupPlayback3D::default());
}

pub fn check_particle_playback_3d(world: &World, entity: Entity) -> ParticlePlaybackResult3D {
    use ParticlePlaybackResult3D::*;
    if !world.contains_resource::<ParticleRuntime3D>() && !world.contains_resource::<StartupPlayback3D>() { return Unavailable; }
    let Some(config) = world.get::<ParticleSystem3D>(entity) else { return TargetMissing; };
    if !config.enabled || !crate::script_emit::hierarchy_active(world, entity) { return Inactive; }
    Queued
}

/// Commands for the same target take effect in commit order. Only the last command before a step is needed.
pub fn queue_particle_playback_3d(world: &mut World, entity: Entity, command: ParticlePlayback3D) {
    if check_particle_playback_3d(world, entity) != ParticlePlaybackResult3D::Queued { return; }
    if let Some(mut runtime) = world.get_resource_mut::<ParticleRuntime3D>() {
        runtime.playback.insert(entity, command);
    } else if let Some(mut startup) = world.get_resource_mut::<StartupPlayback3D>() {
        startup.0.insert(entity, command);
    }
}

/// Publish the empty F0 snapshot after initial scene transforms have propagated.
pub fn initialize_particle_simulation_3d(world: &mut World) -> Result<(), InvalidParticleFixedStep3D> {
    let playback = world.remove_resource::<StartupPlayback3D>().unwrap_or_default().0;
    reset_particle_simulation_3d(world);
    let simulation = ParticleSimulation3D::new(world.resource::<Time>().fixed_step_seconds())?;
    world.insert_resource(ParticleRuntime3D { simulation, playback, gpu_journal: ParticleGpuJournal3D::default() });
    sync_particle_simulation_3d(world);
    Ok(())
}

/// Update emitter membership without stepping surviving simulations.
pub fn sync_particle_simulation_3d(world: &mut World) {
    if !world.contains_resource::<ParticleRuntime3D>() { return; }
    world.run_system_once(|mut runtime: ResMut<ParticleRuntime3D>, emitters: EmitterQuery, hierarchy: SceneHierarchy| {
        runtime.sync(&emitters, &hierarchy, SyncMode::Snapshot);
    }).expect("particle initialization has a ParticleRuntime3D resource");
}

pub fn reset_particle_simulation_3d(world: &mut World) {
    world.remove_resource::<StartupPlayback3D>();
    world.remove_resource::<ParticleRuntime3D>();
}

/// Register after fixed scripts, physics writeback and scene transform propagation.
pub fn particle_fixed_update_3d(mut runtime: ResMut<ParticleRuntime3D>, emitters: EmitterQuery, hierarchy: SceneHierarchy, #[cfg(feature = "physics-3d")] physics: Option<Res<PhysicsWorld3D>>) {
    runtime.sync(&emitters, &hierarchy, SyncMode::BeforeStep);
    let ParticleRuntime3D { simulation, playback, gpu_journal } = &mut *runtime;
    for (entity, command) in playback.drain() {
        let key = entity.to_bits();
        if gpu_journal.is_owned(key) {
            gpu_journal.apply_playback(key, command);
        } else {
            simulation.apply_playback(key, command);
        }
    }
    #[cfg(feature = "physics-3d")]
    simulation.step_with_collision(physics.as_deref().map(|physics| physics as &dyn ParticleCollisionQuery3D));
    #[cfg(not(feature = "physics-3d"))]
    simulation.step();
    gpu_journal.record_step(simulation.fixed_step());
}
