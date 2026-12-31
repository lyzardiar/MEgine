use me_ecs::{Entity, SceneRecordId, With, World};
use me_gpu::GpuDevice;
use me_render::{ExtractedScene, SceneRenderer, particle_gpu_2d::{GpuParticleMirror2D, mirror_world_order}};
use me_vfx::{ParticleRuntime2D, ParticleSystem2D};
use std::sync::Arc;

pub(super) struct WindowParticles2D {
    record_id: u64,
    mirror: GpuParticleMirror2D,
    drew_indirect: bool,
}

impl WindowParticles2D {
    pub(super) fn begin(world: &mut World, record_id: u64) -> Result<Self, &'static str> {
        let mut query = world.query_filtered::<(Entity, &SceneRecordId), With<ParticleSystem2D>>();
        let mut matches = query.iter(world).filter(|(_, id)| id.0 == record_id);
        let (entity, _) = matches.next().ok_or("No 2D particle emitter with this scene record ID")?;
        if matches.next().is_some() { return Err("Scene record ID matches multiple 2D particle emitters"); }
        world.get_resource_mut::<ParticleRuntime2D>().ok_or("Particle runtime unavailable")?
            .simulation_mut().enable_gpu_mirror(entity.to_bits())?;
        Ok(Self { record_id, mirror: Default::default(), drew_indirect: false })
    }

    pub(super) fn prepare(&mut self, world: &mut World, gpu: &Arc<GpuDevice>, renderer: &mut SceneRenderer) -> Result<(), String> {
        let mut runtime = world.get_resource_mut::<ParticleRuntime2D>().ok_or("Particle runtime unavailable")?;
        let simulation = runtime.simulation_mut();
        let fixed_dt = simulation.fixed_dt();
        let journal = simulation.gpu_mirror().ok_or("Particle mirror ended")?;
        let order = mirror_world_order(simulation, journal)?;
        let journal = simulation.gpu_mirror_mut().unwrap();
        if let Some(packet) = self.mirror.advance(gpu, 1, renderer, fixed_dt, journal, order)? {
            world.resource_mut::<ExtractedScene>().particle_draws_2d.attach_gpu_draw(order, packet);
        }
        Ok(())
    }

    pub(super) fn report_draw(&mut self, indirect: bool) {
        if self.drew_indirect == indirect { return; }
        self.drew_indirect = indirect;
        let dispatches = self.mirror.telemetry().map_or(0, |(dispatches, _)| dispatches);
        tracing::info!(record_id = self.record_id, indirect, dispatches, "Desktop 2D particle draw");
    }

    pub(super) fn end(self, world: &mut World, reason: &str) {
        if let Some(mut runtime) = world.get_resource_mut::<ParticleRuntime2D>() {
            runtime.simulation_mut().disable_gpu_mirror();
        }
        tracing::info!(record_id = self.record_id, reason, "Desktop 2D particles use CPU");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_app::App;
    use me_ecs::WorldTransform;
    use me_vfx::initialize_particle_simulation_2d;

    #[test]
    fn player_gpu_particle_selection_requires_f0_and_clears_on_scene_change() {
        let mut app = App::new();
        let world = &mut app.world;
        let emitter = world.spawn((ParticleSystem2D::default(), SceneRecordId(42), WorldTransform::IDENTITY)).id();
        initialize_particle_simulation_2d(world).unwrap();
        assert!(WindowParticles2D::begin(world, 43).is_err());
        assert!(world.resource::<ParticleRuntime2D>().simulation().gpu_mirror().is_none());
        let mirror = WindowParticles2D::begin(world, 42).unwrap();
        assert_eq!(world.resource::<ParticleRuntime2D>().simulation().gpu_mirror().unwrap().key, emitter.to_bits());
        mirror.end(world, "Scene changed");
        assert!(world.resource::<ParticleRuntime2D>().simulation().gpu_mirror().is_none());
        let simulation = world.resource_mut::<ParticleRuntime2D>().into_inner().simulation_mut();
        simulation.step();
        assert!(WindowParticles2D::begin(world, 42).is_err());
        assert_eq!(world.resource::<ParticleRuntime2D>().simulation().frame(emitter.to_bits()), Some(1));
    }
}
