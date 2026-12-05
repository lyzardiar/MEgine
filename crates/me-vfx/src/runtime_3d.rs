use me_app::Time;
use me_base::Mat4;
use me_ecs::bevy_ecs::system::RunSystemOnce;
use me_ecs::{Entity, HierarchyOrder, Query, ResMut, Resource, SceneHierarchy, World, WorldTransform};

use crate::{EmitterInput3D, InvalidParticleFixedStep3D, ParticleSimulation3D, ParticleSystem3D};

type EmitterQuery<'w, 's> = Query<'w, 's, (Entity, &'static ParticleSystem3D, Option<&'static HierarchyOrder>, Option<&'static WorldTransform>)>;

/// The Game or Player session. Render extraction reads its last completed step.
#[derive(Resource)]
pub struct ParticleRuntime3D {
    simulation: ParticleSimulation3D,
}

impl ParticleRuntime3D {
    pub fn simulation(&self) -> &ParticleSimulation3D { &self.simulation }

    fn sync(&mut self, emitters: &EmitterQuery<'_, '_>, hierarchy: &SceneHierarchy<'_, '_>) {
        self.simulation.sync_inputs(emitters.iter().map(|(entity, config, order, transform)| EmitterInput3D {
            key: entity.to_bits(),
            hierarchy_order: order.map_or(u32::MAX, |order| order.0),
            hierarchy_active: hierarchy.is_active(entity),
            config,
            world_transform: transform.map_or(Mat4::ZERO, WorldTransform::to_mat4),
        }));
    }
}

/// Publish the empty F0 snapshot after initial scene transforms have propagated.
pub fn initialize_particle_simulation_3d(world: &mut World) -> Result<(), InvalidParticleFixedStep3D> {
    reset_particle_simulation_3d(world);
    let simulation = ParticleSimulation3D::new(world.resource::<Time>().fixed_step_seconds())?;
    world.insert_resource(ParticleRuntime3D { simulation });
    sync_particle_simulation_3d(world);
    Ok(())
}

/// Update emitter membership without stepping surviving simulations.
pub fn sync_particle_simulation_3d(world: &mut World) {
    if !world.contains_resource::<ParticleRuntime3D>() { return; }
    world.run_system_once(|mut runtime: ResMut<ParticleRuntime3D>, emitters: EmitterQuery, hierarchy: SceneHierarchy| {
        runtime.sync(&emitters, &hierarchy);
    }).expect("particle initialization has a ParticleRuntime3D resource");
}

pub fn reset_particle_simulation_3d(world: &mut World) { world.remove_resource::<ParticleRuntime3D>(); }

/// Register after fixed scripts, physics writeback and scene transform propagation.
pub fn particle_fixed_update_3d(mut runtime: ResMut<ParticleRuntime3D>, emitters: EmitterQuery, hierarchy: SceneHierarchy) {
    runtime.sync(&emitters, &hierarchy);
    runtime.simulation.step();
}
