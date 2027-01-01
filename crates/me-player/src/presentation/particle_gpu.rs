use me_ecs::{Entity, SceneRecordId, With, World};
use me_gpu::GpuDevice;
use me_render::{ExtractedScene, SceneRenderer, particle_gpu_2d::GpuParticleMirror2D};
use me_vfx::{ParticleRuntime2D, ParticleSystem2D};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ParticleGpu2DSelection {
    #[default]
    None,
    Auto,
    RecordIds(Vec<u64>),
}

impl ParticleGpu2DSelection {
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub fn parse_arg(&mut self, raw: &str) -> Result<(), String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("--particle-2d-gpu requires 'auto' or comma-separated scene record IDs".into());
        }
        for part in trimmed.split(',') {
            let token = part.trim();
            if token.is_empty() {
                return Err(format!("--particle-2d-gpu contains an empty entry in {raw:?}"));
            }
            if token.eq_ignore_ascii_case("auto") {
                if !trimmed.eq_ignore_ascii_case("auto") {
                    return Err("--particle-2d-gpu cannot mix 'auto' with scene record IDs".into());
                }
                match self {
                    Self::None => *self = Self::Auto,
                    Self::Auto => return Err("duplicate --particle-2d-gpu auto".into()),
                    Self::RecordIds(_) => {
                        return Err("--particle-2d-gpu cannot mix 'auto' with scene record IDs".into());
                    }
                }
                return Ok(());
            }
            let id: u64 = token.parse().map_err(|_| {
                format!("--particle-2d-gpu requires 'auto' or unsigned 64-bit scene record IDs, got {token:?}")
            })?;
            match self {
                Self::Auto => {
                    return Err("--particle-2d-gpu cannot mix 'auto' with scene record IDs".into());
                }
                Self::None => *self = Self::RecordIds(vec![id]),
                Self::RecordIds(ids) => {
                    if ids.contains(&id) {
                        return Err(format!("duplicate --particle-2d-gpu scene record ID {id}"));
                    }
                    ids.push(id);
                }
            }
        }
        Ok(())
    }
}

pub(super) struct WindowParticles2D {
    mirror: GpuParticleMirror2D,
    active_count: usize,
    drew_indirect: bool,
}

impl WindowParticles2D {
    #[cfg(test)]
    pub(super) fn begin(world: &mut World, record_id: u64) -> Result<Self, String> {
        Self::begin_selection(world, &ParticleGpu2DSelection::RecordIds(vec![record_id]))?
            .ok_or_else(|| "No 2D particle emitter selected".into())
    }

    pub(super) fn begin_selection(
        world: &mut World,
        selection: &ParticleGpu2DSelection,
    ) -> Result<Option<Self>, String> {
        match selection {
            ParticleGpu2DSelection::RecordIds(ids) => {
                if ids.is_empty() {
                    return Err("No 2D particle scene record IDs requested".into());
                }
                let mut by_record: HashMap<u64, Option<Entity>> = HashMap::new();
                let mut query = world.query_filtered::<(Entity, &SceneRecordId), With<ParticleSystem2D>>();
                for (entity, rec) in query.iter(world) {
                    if ids.contains(&rec.0) {
                        by_record
                            .entry(rec.0)
                            .and_modify(|slot| *slot = None)
                            .or_insert(Some(entity));
                    }
                }
                let mut entities = Vec::with_capacity(ids.len());
                for &id in ids {
                    match by_record.get(&id) {
                        Some(Some(entity)) => entities.push(*entity),
                        Some(None) => {
                            return Err(format!("Scene record ID {id} matches multiple 2D particle emitters"));
                        }
                        None => {
                            return Err(format!("No 2D particle emitter with scene record ID {id}"));
                        }
                    }
                }
                let mut runtime = world
                    .get_resource_mut::<ParticleRuntime2D>()
                    .ok_or("Particle runtime unavailable")?;
                let simulation = runtime.simulation_mut();
                simulation.clear_gpu_mirrors();
                for entity in entities {
                    if let Err(reason) = simulation.enable_gpu_mirror_for(entity.to_bits()) {
                        simulation.clear_gpu_mirrors();
                        return Err(reason.into());
                    }
                }
                let active_count = simulation.gpu_mirror_keys().len();
                if active_count == 0 {
                    return Ok(None);
                }
                Ok(Some(Self { mirror: Default::default(), active_count, drew_indirect: false }))
            }
            ParticleGpu2DSelection::Auto | ParticleGpu2DSelection::None => {
                let include_auto = matches!(selection, ParticleGpu2DSelection::Auto);
                let Some(mut runtime) = world.get_resource_mut::<ParticleRuntime2D>() else {
                    return Ok(None);
                };
                let simulation = runtime.simulation_mut();
                let keys: BTreeSet<u64> = simulation.gpu_eligible_keys(include_auto);
                if keys.is_empty() {
                    return Ok(None);
                }
                simulation.sync_gpu_mirrors(&keys);
                let active_count = simulation.gpu_mirror_keys().len();
                if active_count == 0 {
                    return Ok(None);
                }
                Ok(Some(Self { mirror: Default::default(), active_count, drew_indirect: false }))
            }
        }
    }

    pub(super) fn prepare(
        &mut self,
        world: &mut World,
        gpu: &Arc<GpuDevice>,
        renderer: &mut SceneRenderer,
    ) -> Result<(), String> {
        let (healthy, remaining) = {
            let mut runtime = world
                .get_resource_mut::<ParticleRuntime2D>()
                .ok_or("Particle runtime unavailable")?;
            let simulation = runtime.simulation_mut();
            let fixed_dt = simulation.fixed_dt();
            if simulation.gpu_mirror_keys().is_empty() {
                return Err("Particle mirror ended".into());
            }
            let results = self.mirror.advance_all(gpu, 1, renderer, fixed_dt, simulation);
            let mut healthy = Vec::with_capacity(results.len());
            for (key, outcome) in results {
                match outcome {
                    Ok(draw) => healthy.push(draw),
                    Err(reason) => {
                        tracing::warn!(key, %reason, "Desktop 2D GPU particle emitter fell back to CPU");
                        simulation.remove_gpu_mirror(key);
                    }
                }
            }
            (healthy, simulation.gpu_mirror_keys().len())
        };
        self.active_count = remaining;
        if !healthy.is_empty() {
            world.resource_mut::<ExtractedScene>().particle_draws_2d.attach_gpu_draws(healthy);
        }
        if remaining == 0 {
            return Err("All 2D GPU particle emitters fell back to CPU".into());
        }
        Ok(())
    }

    pub(super) fn report_draw(&mut self, indirect: bool) {
        if self.drew_indirect == indirect {
            return;
        }
        self.drew_indirect = indirect;
        let dispatches = self.mirror.total_dispatches();
        tracing::info!(active_emitters = self.active_count, indirect, dispatches, "Desktop 2D particle draw");
    }

    pub(super) fn end(self, world: &mut World, reason: &str) {
        if let Some(mut runtime) = world.get_resource_mut::<ParticleRuntime2D>() {
            runtime.simulation_mut().clear_gpu_mirrors();
        }
        tracing::info!(active_emitters = self.active_count, reason, "Desktop 2D particles use CPU");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_app::App;
    use me_ecs::WorldTransform;
    use me_vfx::{ParticleSimulationBackend2D, initialize_particle_simulation_2d};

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

    #[test]
    fn player_gpu_particle_multi_record_selection_and_conflict_checks() {
        let mut app = App::new();
        let world = &mut app.world;
        let a = world.spawn((ParticleSystem2D::default(), SceneRecordId(10), WorldTransform::IDENTITY)).id();
        let b = world.spawn((ParticleSystem2D::default(), SceneRecordId(20), WorldTransform::IDENTITY)).id();
        world.spawn((ParticleSystem2D::default(), SceneRecordId(30), WorldTransform::IDENTITY));
        world.spawn((ParticleSystem2D::default(), SceneRecordId(30), WorldTransform::IDENTITY));
        initialize_particle_simulation_2d(world).unwrap();

        assert!(WindowParticles2D::begin_selection(world, &ParticleGpu2DSelection::RecordIds(vec![10, 99])).is_err());
        assert!(world.resource::<ParticleRuntime2D>().simulation().gpu_mirror_keys().is_empty());
        assert!(WindowParticles2D::begin_selection(world, &ParticleGpu2DSelection::RecordIds(vec![30])).is_err());

        let mirror = WindowParticles2D::begin_selection(world, &ParticleGpu2DSelection::RecordIds(vec![10, 20]))
            .unwrap()
            .unwrap();
        let mut keys = world.resource::<ParticleRuntime2D>().simulation().gpu_mirror_keys();
        keys.sort_unstable();
        let mut expected = vec![a.to_bits(), b.to_bits()];
        expected.sort_unstable();
        assert_eq!(keys, expected);
        assert_eq!(mirror.active_count, 2);

        mirror.end(world, "Done");
        assert!(world.resource::<ParticleRuntime2D>().simulation().gpu_mirror_keys().is_empty());
    }

    #[test]
    fn player_gpu_particle_auto_and_explicit_backend_selection() {
        let mut app = App::new();
        let world = &mut app.world;
        let cpu = world
            .spawn((ParticleSystem2D { simulation_backend: ParticleSimulationBackend2D::Cpu, ..Default::default() }, SceneRecordId(1), WorldTransform::IDENTITY))
            .id();
        let auto = world
            .spawn((ParticleSystem2D { simulation_backend: ParticleSimulationBackend2D::Auto, ..Default::default() }, SceneRecordId(2), WorldTransform::IDENTITY))
            .id();
        let gpu = world
            .spawn((ParticleSystem2D { simulation_backend: ParticleSimulationBackend2D::Gpu, ..Default::default() }, SceneRecordId(3), WorldTransform::IDENTITY))
            .id();
        initialize_particle_simulation_2d(world).unwrap();

        let auto_mirror = WindowParticles2D::begin_selection(world, &ParticleGpu2DSelection::Auto)
            .unwrap()
            .unwrap();
        let keys: BTreeSet<u64> = world.resource::<ParticleRuntime2D>().simulation().gpu_mirror_keys().into_iter().collect();
        assert!(!keys.contains(&cpu.to_bits()));
        assert!(keys.contains(&auto.to_bits()));
        assert!(keys.contains(&gpu.to_bits()));
        auto_mirror.end(world, "Reset");

        let explicit_mirror = WindowParticles2D::begin_selection(world, &ParticleGpu2DSelection::None)
            .unwrap()
            .unwrap();
        let keys: BTreeSet<u64> = world.resource::<ParticleRuntime2D>().simulation().gpu_mirror_keys().into_iter().collect();
        assert!(!keys.contains(&cpu.to_bits()));
        assert!(!keys.contains(&auto.to_bits()));
        assert!(keys.contains(&gpu.to_bits()));
        explicit_mirror.end(world, "Done");
    }
}
