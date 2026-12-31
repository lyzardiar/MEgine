//! Shared render mirror for one CPU-admitted 2D particle emitter.
use crate::{SceneRenderer, World2dDrawKind, World2dOrder, world_sort_key};
use me_ecs::{Entity, HierarchyOrder};
use me_gpu::{GpuDevice, OrderedQuad, OrderedQuadSource, QuadBlend, particle_compute::{
    ParticleGpuBudget, ParticleGpuConfig, ParticleGpuDrawPacket, ParticleGpuEmitter, ParticleGpuOptions,
    ParticleGpuPlane, ParticleGpuRender, ParticleGpuSession, ParticleGpuShape, ParticleGpuStep,
}};
use me_vfx::{ParticleBlendMode, ParticleGpuMirrorJournal2D, ParticleGpuMirrorStep2D, ParticleShape, ParticleSimulation2D, ParticleSimulationSpace, ParticleSortMode};
use std::{collections::VecDeque, sync::Arc};

const MAX_STEPS_PER_REDRAW: usize = 8;

pub fn mirror_world_order(simulation: &ParticleSimulation2D, journal: &ParticleGpuMirrorJournal2D) -> Result<World2dOrder, &'static str> {
    if let Some(reason) = journal.failure { return Err(reason); }
    let Some(emitter) = simulation.emitter(journal.key).filter(|emitter| {
        emitter.session_generation == Some(journal.generation) && emitter.config == &journal.config
            && emitter.frame == journal.last.map_or(0, |step| step.frame)
            && emitter.stats.alive == journal.last.map_or(0, |step| step.alive)
    }) else {
        return Err("Emitter stopped, changed, or restarted; restart Play");
    };
    let entity = Entity::from_bits(emitter.key);
    let hierarchy = (emitter.hierarchy_order != u32::MAX).then_some(HierarchyOrder(emitter.hierarchy_order));
    Ok(World2dOrder::new(world_sort_key(&emitter.config.sorting_layer, emitter.config.order_in_layer,
        emitter.world_z, entity, hierarchy.as_ref()), entity, World2dDrawKind::Particle))
}

#[derive(Default)]
pub struct GpuParticleMirror2D {
    active: Option<Run>,
}

struct Run {
    id: u64,
    session: ParticleGpuSession,
    emitter: ParticleGpuEmitter,
    frame: u64,
    packet: Option<Arc<ParticleGpuDrawPacket>>,
    dispatches: u64,
    last_readback: u64,
    readbacks: VecDeque<ParticleGpuMirrorStep2D>,
    stats: Option<(u64, u32, u32)>,
}

impl GpuParticleMirror2D {
    pub fn telemetry(&self) -> Option<(u64, Option<(u64, u32, u32)>)> {
        self.active.as_ref().map(|run| (run.dispatches, run.stats))
    }

    pub fn advance(&mut self, gpu: &Arc<GpuDevice>, generation: u64, renderer: &mut SceneRenderer, fixed_dt: f64,
        journal: &mut ParticleGpuMirrorJournal2D, order: World2dOrder,
    ) -> Result<Option<Arc<ParticleGpuDrawPacket>>, String> {
        if self.active.as_ref().is_some_and(|run| run.id != journal.id) { self.active = None; }
        if let Some(run) = &mut self.active { run.poll()?; }
        if !journal.steps_pending() {
            if self.active.is_none() && journal.last.is_some() { return Err("GPU state lost; restart Play".into()); }
            return Ok(self.active.as_ref().and_then(|run| run.packet.clone()));
        }
        let mut encoder = gpu.device.create_command_encoder(&me_gpu::wgpu::CommandEncoderDescriptor { label: Some("2D GPU particle mirror") });
        let mut run = match self.active.take() {
            Some(run) => run,
            None => Run::begin(gpu, generation, journal, &mut encoder)?,
        };
        let work = run.encode(journal, fixed_dt, &mut encoder)?;
        let template = OrderedQuad::solid([0.0, 0.0, 1.0, 1.0], [1.0; 4], 0.0, None);
        let dispatch = run.session.encode_instances(&mut encoder, renderer.particle_gpu_textures(),
            &[ParticleGpuRender { emitter: run.emitter, plane: plane(work.plane), material: &template }]).map_err(|e| e.to_string())?;
        run.dispatches += u64::from(dispatch.dispatches);
        let ticket = (run.last_readback == 0 || work.frame.saturating_sub(run.last_readback) >= 8)
            .then(|| run.session.encode_stats_readback(&mut encoder)).flatten();
        let blend = match journal.config.blend_mode { ParticleBlendMode::Alpha => QuadBlend::Alpha, ParticleBlendMode::Additive => QuadBlend::Additive };
        let source = OrderedQuadSource { entity_bits: journal.key, sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: Some(order.key) };
        let packet = run.session.indirect(run.emitter, blend, Some(source)).ok_or("Indirect particle commands unavailable")?.retain_for_frame();
        me_gpu::submit_render_commands(&gpu.queue, Some(encoder.finish()));
        if let Some(ticket) = ticket && run.session.map_stats_after_submit(ticket) {
            run.last_readback = work.frame;
            if run.readbacks.len() == 8 { run.readbacks.pop_front(); }
            run.readbacks.push_back(work);
        }
        let packet = Arc::new(packet);
        run.packet = Some(Arc::clone(&packet));
        self.active = Some(run);
        Ok(Some(packet))
    }

}

impl Run {
    fn begin(gpu: &Arc<GpuDevice>, generation: u64, journal: &ParticleGpuMirrorJournal2D, encoder: &mut me_gpu::wgpu::CommandEncoder) -> Result<Self, String> {
        if gpu.caps.is_software { return Err("Software graphics adapters use CPU particles".into()); }
        let mut session = ParticleGpuSession::new(Arc::clone(gpu), generation, ParticleGpuOptions::default());
        let config = &journal.config;
        let shape = match config.shape {
            ParticleShape::Point => ParticleGpuShape::Point,
            ParticleShape::Box { half_extents } => ParticleGpuShape::Box { half_extents },
            ParticleShape::Disk { inner_radius, radius } => ParticleGpuShape::Disk { inner_radius, radius },
        };
        let size_curve: Vec<_> = config.size_curve.iter().map(|key| (key.t, key.value)).collect();
        let color_gradient: Vec<_> = config.color_gradient.iter().map(|key| (key.t, key.value)).collect();
        let emitter = session.allocate(encoder, config.max_particles, &ParticleGpuConfig {
            seed: journal.seed, shape, world_space: config.simulation_space == ParticleSimulationSpace::World,
            youngest_first: config.sort_mode == ParticleSortMode::YoungestFirst, direction_degrees: config.direction_degrees,
            start_speed: config.start_speed, lifetime: config.lifetime, acceleration: config.acceleration, start_size: config.start_size,
            start_color: config.start_color, size_curve: &size_curve, color_gradient: &color_gradient,
        }).map_err(|reason| session.support().last_allocation_error.as_ref().or(session.support().detail.as_ref())
            .cloned().unwrap_or_else(|| format!("{reason:?}")))?;
        Ok(Self { id: journal.id, session, emitter, frame: 0, packet: None, dispatches: 0, last_readback: 0, readbacks: VecDeque::new(), stats: None })
    }

    fn encode(&mut self, journal: &mut ParticleGpuMirrorJournal2D, fixed_dt: f64, encoder: &mut me_gpu::wgpu::CommandEncoder)
        -> Result<ParticleGpuMirrorStep2D, String>
    {
        let mut last = None;
        for _ in 0..MAX_STEPS_PER_REDRAW {
            let Some(step) = journal.pop_step() else { break; };
            if step.frame != self.frame + 1 { return Err("Fixed steps are out of sync; restart Play".into()); }
            let dispatch = self.session.encode_step(encoder, fixed_dt, ParticleGpuBudget::default(),
                &[ParticleGpuStep { emitter: self.emitter, plane: plane(step.plane), request_count: step.births,
                    request_base_ordinal: step.base_ordinal, cpu_demand_before: 0 }]).map_err(|e| e.to_string())?;
            self.frame = step.frame;
            self.dispatches += u64::from(dispatch.dispatches);
            last = Some(step);
        }
        if journal.steps_pending() { return Err("GPU preview fell behind fixed updates; restart Play".into()); }
        last.ok_or_else(|| "No fixed-step input for GPU preview".into())
    }

    fn poll(&mut self) -> Result<(), String> {
        if self.session.device_lost() { return Err("GPU device lost".into()); }
        if self.readbacks.is_empty() { return Ok(()); }
        if let Some(snapshot) = self.session.poll_stats() {
            if let Some(step) = self.readbacks.iter().find(|step| step.frame == snapshot.frame)
                && let Some((_, counts)) = snapshot.emitters.iter().find(|(emitter, _)| *emitter == self.emitter)
            {
                if counts.alive as usize != step.alive || counts.spawned != step.spawned {
                    return Err("GPU counts diverged from the CPU reference; restart Play".into());
                }
                self.stats = Some((snapshot.frame, counts.alive, counts.quads));
            }
            self.readbacks.retain(|step| step.frame > snapshot.frame);
        }
        Ok(())
    }
}

fn plane(matrix: me_base::Mat4) -> ParticleGpuPlane {
    ParticleGpuPlane { origin: matrix.w_axis.truncate().to_array(),
        axis_x: [matrix.x_axis.x, matrix.x_axis.y], axis_y: [matrix.y_axis.x, matrix.y_axis.y] }
}
