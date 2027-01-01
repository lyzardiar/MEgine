//! Shared render mirror for CPU-admitted 2D particle emitters.
use crate::{SceneRenderer, World2dDrawKind, World2dOrder, World2dSortKey, world_sort_key};
use me_ecs::{Entity, HierarchyOrder};
use me_gpu::{GpuDevice, OrderedQuad, OrderedQuadSource, QuadBlend, particle_compute::{
    ParticleGpuBudget, ParticleGpuConfig, ParticleGpuDrawPacket, ParticleGpuEmitter, ParticleGpuOptions,
    ParticleGpuPlane, ParticleGpuRender, ParticleGpuSession, ParticleGpuShape, ParticleGpuStep,
}};
use me_vfx::{ParticleBlendMode, ParticleGpuMirrorJournal2D, ParticleGpuMirrorStep2D, ParticleShape, ParticleSimulation2D, ParticleSimulationSpace, ParticleSortMode, ParticleSystem2D};
use std::{collections::{BTreeMap, BTreeSet, VecDeque}, sync::Arc};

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
    session: Option<ParticleGpuSession>,
    session_generation: u64,
    runs: BTreeMap<u64, SlotRun>,
    last_readback: u64,
    readbacks: VecDeque<(u64, Vec<(u64, ParticleGpuMirrorStep2D)>)>,
    total_dispatches: u64,
    pending_errors: BTreeMap<u64, String>,
}

struct SlotRun {
    id: u64,
    emitter: ParticleGpuEmitter,
    frame: u64,
    last_plane: me_base::Mat4,
    last_alive: usize,
    last_base_ordinal: u64,
    last_step: Option<ParticleGpuMirrorStep2D>,
    packet: Option<Arc<ParticleGpuDrawPacket>>,
    dispatches: u64,
    stats: Option<(u64, u32, u32)>,
    pending: VecDeque<ParticleGpuMirrorStep2D>,
}

impl GpuParticleMirror2D {
    pub fn active_count(&self) -> usize { self.runs.len() }

    pub fn total_dispatches(&self) -> u64 { self.total_dispatches }

    pub fn telemetry(&self) -> Option<(u64, Option<(u64, u32, u32)>)> {
        self.runs.values().next().map(|run| (run.dispatches, run.stats))
    }

    pub fn slot_telemetry(&self, key: u64) -> Option<(u64, Option<(u64, u32, u32)>)> {
        self.runs.get(&key).map(|run| (run.dispatches, run.stats))
    }

    pub fn clear(&mut self) {
        self.session = None;
        self.session_generation = 0;
        self.runs.clear();
        self.last_readback = 0;
        self.readbacks.clear();
        self.total_dispatches = 0;
        self.pending_errors.clear();
    }

    pub fn advance(&mut self, gpu: &Arc<GpuDevice>, generation: u64, renderer: &mut SceneRenderer, fixed_dt: f64,
        journal: &mut ParticleGpuMirrorJournal2D, order: World2dOrder,
    ) -> Result<Option<Arc<ParticleGpuDrawPacket>>, String> {
        let key = journal.key;
        if self.runs.keys().any(|&k| k != key) || self.runs.get(&key).is_some_and(|run| run.id != journal.id) {
            self.clear();
        }
        if let Err(err) = self.poll_session() {
            self.clear();
            return Err(err);
        }
        if let Some(err) = self.pending_errors.remove(&key) {
            self.clear();
            return Err(err);
        }
        if !journal.steps_pending() {
            if !self.runs.contains_key(&key) && journal.last.is_some() { return Err("GPU state lost; restart Play".into()); }
            return Ok(self.runs.get(&key).and_then(|run| run.packet.clone()));
        }
        self.ensure_session(gpu, generation)?;
        let mut encoder = gpu.device.create_command_encoder(&me_gpu::wgpu::CommandEncoderDescriptor { label: Some("2D GPU particle mirror") });
        if !self.runs.contains_key(&key) {
            let emitter = {
                let session = self.session.as_mut().expect("session initialized");
                allocate_slot(session, &mut encoder, journal)?
            };
            self.readbacks.clear();
            self.runs.insert(key, SlotRun {
                id: journal.id,
                emitter,
                frame: 0,
                last_plane: me_base::Mat4::IDENTITY,
                last_alive: 0,
                last_base_ordinal: 0,
                last_step: None,
                packet: None,
                dispatches: 0,
                stats: None,
                pending: VecDeque::new(),
            });
        }
        let mut last_step = None;
        let run = self.runs.get_mut(&key).expect("slot initialized");
        let session = self.session.as_mut().expect("session initialized");
        for _ in 0..MAX_STEPS_PER_REDRAW {
            let Some(step) = journal.pop_step() else { break; };
            if step.frame != run.frame + 1 { return Err("Fixed steps are out of sync; restart Play".into()); }
            let dispatch = session.encode_step(&mut encoder, fixed_dt, ParticleGpuBudget::default(),
                &[ParticleGpuStep { emitter: run.emitter, plane: plane(step.plane), request_count: step.births,
                    request_base_ordinal: step.base_ordinal, cpu_demand_before: step.cpu_demand_before }]).map_err(|e| e.to_string())?;
            run.frame = step.frame;
            run.last_plane = step.plane;
            run.last_alive = step.alive;
            run.last_base_ordinal = step.base_ordinal.wrapping_add(u64::from(step.births));
            run.last_step = Some(step);
            let d = u64::from(dispatch.dispatches);
            run.dispatches += d;
            self.total_dispatches += d;
            last_step = Some(step);
        }
        if journal.steps_pending() { return Err("GPU preview fell behind fixed updates; restart Play".into()); }
        let work = last_step.ok_or_else(|| "No fixed-step input for GPU preview".to_string())?;
        let (template, source) = emitter_material(&journal.config, key, order.key, renderer)?;
        let dispatch = session.encode_instances(&mut encoder, renderer.particle_gpu_textures(),
            &[ParticleGpuRender { emitter: run.emitter, plane: plane(work.plane), material: &template }]).map_err(|e| e.to_string())?;
        let d = u64::from(dispatch.dispatches);
        run.dispatches += d;
        self.total_dispatches += d;
        let session_frame = session.frame();
        let ticket = (self.last_readback == 0 || session_frame.saturating_sub(self.last_readback) >= 8)
            .then(|| session.encode_stats_readback(&mut encoder)).flatten();
        let blend = quad_blend(journal.config.blend_mode);
        let packet = session.indirect(run.emitter, blend, Some(source)).ok_or("Indirect particle commands unavailable")?.retain_for_frame();
        me_gpu::submit_render_commands(&gpu.queue, Some(encoder.finish()));
        if let Some(ticket) = ticket && session.map_stats_after_submit(ticket) {
            self.last_readback = session_frame;
            if self.readbacks.len() == 8 { self.readbacks.pop_front(); }
            self.readbacks.push_back((session_frame, vec![(key, work)]));
        }
        let packet = Arc::new(packet);
        run.packet = Some(Arc::clone(&packet));
        Ok(Some(packet))
    }

    pub fn advance_all(&mut self, gpu: &Arc<GpuDevice>, generation: u64, renderer: &mut SceneRenderer, fixed_dt: f64,
        simulation: &mut ParticleSimulation2D,
    ) -> Vec<(u64, Result<(World2dOrder, Arc<ParticleGpuDrawPacket>), String>)> {
        let active_keys = simulation.gpu_mirror_keys();
        if active_keys.is_empty() {
            if !self.runs.is_empty() { self.clear(); }
            return Vec::new();
        }
        let active_set: BTreeSet<u64> = active_keys.iter().copied().collect();
        self.pending_errors.retain(|key, _| active_set.contains(key));
        if let Err(err) = self.ensure_session(gpu, generation) {
            return active_keys.into_iter().map(|key| (key, Err(err.clone()))).collect();
        }
        if let Err(err) = self.poll_session() {
            self.clear();
            return active_keys.into_iter().map(|key| (key, Err(err.clone()))).collect();
        }

        let mut results: BTreeMap<u64, Result<(World2dOrder, Arc<ParticleGpuDrawPacket>), String>> = BTreeMap::new();
        let mut orders: BTreeMap<u64, World2dOrder> = BTreeMap::new();
        let mut blends: BTreeMap<u64, QuadBlend> = BTreeMap::new();
        let mut materials: BTreeMap<u64, (OrderedQuad, OrderedQuadSource)> = BTreeMap::new();
        let mut drop_keys: BTreeSet<u64> = self.runs.keys().copied().filter(|k| !active_set.contains(k)).collect();

        for &key in &active_keys {
            if let Some(err) = self.pending_errors.remove(&key) {
                results.insert(key, Err(err));
                drop_keys.insert(key);
                continue;
            }
            let Some(journal) = simulation.gpu_mirror_journal_for(key) else {
                drop_keys.insert(key);
                continue;
            };
            match mirror_world_order(simulation, journal) {
                Ok(order) => match emitter_material(&journal.config, key, order.key, renderer) {
                    Ok(material) => {
                        if self.runs.get(&key).is_some_and(|run| run.id != journal.id) {
                            drop_keys.insert(key);
                        }
                        orders.insert(key, order);
                        blends.insert(key, quad_blend(journal.config.blend_mode));
                        materials.insert(key, material);
                    }
                    Err(err) => {
                        results.insert(key, Err(err));
                        drop_keys.insert(key);
                    }
                },
                Err(reason) => {
                    results.insert(key, Err(reason.to_owned()));
                    drop_keys.insert(key);
                }
            }
        }

        let mut encoder = gpu.device.create_command_encoder(&me_gpu::wgpu::CommandEncoderDescriptor { label: Some("2D GPU particle mirror batch") });
        let mut encoded_any = false;
        let session = self.session.as_mut().expect("session initialized");

        if !drop_keys.is_empty() {
            let mut stopped_any = false;
            for key in drop_keys {
                if let Some(run) = self.runs.remove(&key) {
                    session.stop(&mut encoder, run.emitter);
                    stopped_any = true;
                }
            }
            if stopped_any {
                encoded_any = true;
                self.readbacks.clear();
            }
        }

        // Allocate newly admitted emitters; isolate failures per emitter.
        for &key in &active_keys {
            if !orders.contains_key(&key) || self.runs.contains_key(&key) { continue; }
            let Some(journal) = simulation.gpu_mirror_journal_for(key) else { continue; };
            if !journal.steps_pending() {
                if journal.last.is_some() {
                    results.insert(key, Err("GPU state lost; restart Play".into()));
                }
                continue;
            }
            match allocate_slot(session, &mut encoder, journal) {
                Ok(emitter) => {
                    encoded_any = true;
                    self.readbacks.clear();
                    self.runs.insert(key, SlotRun {
                        id: journal.id,
                        emitter,
                        frame: 0,
                        last_plane: me_base::Mat4::IDENTITY,
                        last_alive: 0,
                        last_base_ordinal: 0,
                        last_step: None,
                        packet: None,
                        dispatches: 0,
                        stats: None,
                        pending: VecDeque::new(),
                    });
                }
                Err(err) => {
                    results.insert(key, Err(err));
                }
            }
        }

        // Drain bounded pending steps for every active slot.
        let mut overflow_keys = Vec::new();
        for (&key, run) in &mut self.runs {
            let Some(journal) = simulation.gpu_mirror_journal_for_mut(key) else { continue; };
            for _ in 0..MAX_STEPS_PER_REDRAW {
                let Some(step) = journal.pop_step() else { break; };
                run.pending.push_back(step);
            }
            if journal.steps_pending() || run.pending.len() > MAX_STEPS_PER_REDRAW {
                overflow_keys.push(key);
            }
        }
        for key in overflow_keys {
            if let Some(run) = self.runs.remove(&key) {
                session.stop(&mut encoder, run.emitter);
                encoded_any = true;
                self.readbacks.clear();
                results.insert(key, Err("GPU preview fell behind fixed updates; restart Play".into()));
            }
        }

        // Encode aligned batched steps across live emitters in hierarchy preorder.
        // Paused emitters with 0 alive particles take a zero-birth no-op step so active emitters
        // never stall; paused emitters holding live particles drop to CPU to avoid aging drift.
        let mut last_steps: BTreeMap<u64, ParticleGpuMirrorStep2D> = BTreeMap::new();
        let mut did_step = false;
        while !self.runs.is_empty() && self.runs.values().any(|run| !run.pending.is_empty()) {
            let stalled_paused: Vec<u64> = self.runs.iter()
                .filter(|(key, run)| run.pending.is_empty() && !simulation.is_playing(**key) && run.last_alive > 0)
                .map(|(&key, _)| key)
                .collect();
            if !stalled_paused.is_empty() {
                for key in stalled_paused {
                    if let Some(run) = self.runs.remove(&key) {
                        session.stop(&mut encoder, run.emitter);
                        encoded_any = true;
                        self.readbacks.clear();
                        results.insert(key, Err("Paused emitter uses CPU while other GPU emitters step".into()));
                    }
                }
                continue;
            }
            if self.runs.iter().any(|(&key, run)| run.pending.is_empty() && simulation.is_playing(key) && run.last_alive > 0) {
                break;
            }
            let desynced: Vec<u64> = self.runs.iter()
                .filter(|(_, run)| run.pending.front().is_some_and(|step| step.frame != run.frame + 1))
                .map(|(&key, _)| key)
                .collect();
            if !desynced.is_empty() {
                for key in desynced {
                    if let Some(run) = self.runs.remove(&key) {
                        session.stop(&mut encoder, run.emitter);
                        encoded_any = true;
                        self.readbacks.clear();
                        results.insert(key, Err("Fixed steps are out of sync; restart Play".into()));
                    }
                }
                continue;
            }
            let mut step_keys: Vec<u64> = self.runs.keys().copied().collect();
            step_keys.sort_by_key(|key| (orders[key].key, *key));
            let mut step_batch = Vec::with_capacity(step_keys.len());
            for key in step_keys {
                let run = self.runs.get_mut(&key).expect("active slot");
                if let Some(step) = run.pending.pop_front() {
                    run.frame = step.frame;
                    run.last_plane = step.plane;
                    run.last_alive = step.alive;
                    run.last_base_ordinal = step.base_ordinal.wrapping_add(u64::from(step.births));
                    run.last_step = Some(step);
                    last_steps.insert(key, step);
                    step_batch.push(ParticleGpuStep {
                        emitter: run.emitter,
                        plane: plane(step.plane),
                        request_count: step.births,
                        request_base_ordinal: step.base_ordinal,
                        cpu_demand_before: step.cpu_demand_before,
                    });
                } else {
                    if let Some(step) = run.last_step {
                        last_steps.entry(key).or_insert(step);
                    }
                    step_batch.push(ParticleGpuStep {
                        emitter: run.emitter,
                        plane: plane(run.last_plane),
                        request_count: 0,
                        request_base_ordinal: run.last_base_ordinal,
                        cpu_demand_before: 0,
                    });
                }
            }
            let cpu_survivors = simulation.emitters()
                .filter(|emitter| !self.runs.contains_key(&emitter.key))
                .map(|emitter| emitter.stats.alive.min(u32::MAX as usize) as u32)
                .fold(0u32, u32::saturating_add);
            match session.encode_step(&mut encoder, fixed_dt, ParticleGpuBudget { cpu_survivors }, &step_batch) {
                Ok(dispatch) => {
                    did_step = true;
                    encoded_any = true;
                    let d = u64::from(dispatch.dispatches);
                    self.total_dispatches += d;
                    for run in self.runs.values_mut() { run.dispatches += d; }
                }
                Err(err) => {
                    let message = err.to_string();
                    for &key in self.runs.keys() { results.insert(key, Err(message.clone())); }
                    self.clear();
                    return results.into_iter().collect();
                }
            }
        }

        if self.runs.is_empty() {
            if encoded_any { me_gpu::submit_render_commands(&gpu.queue, Some(encoder.finish())); }
            return results.into_iter().collect();
        }

        if did_step {
            let renders: Vec<ParticleGpuRender<'_>> = self.runs.iter().map(|(&key, run)| ParticleGpuRender {
                emitter: run.emitter,
                plane: plane(run.last_plane),
                material: &materials[&key].0,
            }).collect();
            match session.encode_instances(&mut encoder, renderer.particle_gpu_textures(), &renders) {
                Ok(dispatch) => {
                    let d = u64::from(dispatch.dispatches);
                    self.total_dispatches += d;
                    for run in self.runs.values_mut() { run.dispatches += d; }
                }
                Err(err) => {
                    let message = err.to_string();
                    for &key in self.runs.keys() { results.insert(key, Err(message.clone())); }
                    self.clear();
                    return results.into_iter().collect();
                }
            }
            let session_frame = session.frame();
            let ticket = (self.last_readback == 0 || session_frame.saturating_sub(self.last_readback) >= 8)
                .then(|| session.encode_stats_readback(&mut encoder)).flatten();
            for (&key, run) in &mut self.runs {
                let order = orders[&key];
                let blend = blends[&key];
                let source = materials[&key].1;
                if let Some(indirect) = session.indirect(run.emitter, blend, Some(source)) {
                    let packet = Arc::new(indirect.retain_for_frame());
                    run.packet = Some(Arc::clone(&packet));
                    results.insert(key, Ok((order, packet)));
                } else {
                    results.insert(key, Err("Indirect particle commands unavailable".into()));
                }
            }
            me_gpu::submit_render_commands(&gpu.queue, Some(encoder.finish()));
            if let Some(ticket) = ticket && session.map_stats_after_submit(ticket) {
                self.last_readback = session_frame;
                if self.readbacks.len() == 8 { self.readbacks.pop_front(); }
                self.readbacks.push_back((session_frame, last_steps.into_iter().collect()));
            }
        } else {
            if encoded_any { me_gpu::submit_render_commands(&gpu.queue, Some(encoder.finish())); }
            for (&key, run) in &self.runs {
                if let Some(packet) = &run.packet {
                    results.insert(key, Ok((orders[&key], Arc::clone(packet))));
                }
            }
        }

        results.into_iter().collect()
    }

    fn ensure_session(&mut self, gpu: &Arc<GpuDevice>, generation: u64) -> Result<(), String> {
        if gpu.caps.is_software { return Err("Software graphics adapters use CPU particles".into()); }
        let recreate = self.session.as_ref().is_none_or(|session| session.device_lost() || self.session_generation != generation);
        if recreate {
            self.clear();
            self.session_generation = generation;
            self.session = Some(ParticleGpuSession::new(Arc::clone(gpu), generation, ParticleGpuOptions::default()));
        }
        Ok(())
    }

    fn poll_session(&mut self) -> Result<(), String> {
        let Some(session) = self.session.as_mut() else { return Ok(()); };
        if session.device_lost() { return Err("GPU device lost".into()); }
        if self.readbacks.is_empty() { return Ok(()); }
        if let Some(snapshot) = session.poll_stats() {
            if let Some((_, entries)) = self.readbacks.iter().find(|(frame, _)| *frame == snapshot.frame) {
                for (key, step) in entries {
                    let Some(run) = self.runs.get_mut(key) else { continue; };
                    if let Some((_, counts)) = snapshot.emitters.iter().find(|(emitter, _)| *emitter == run.emitter) {
                        if counts.alive as usize != step.alive || counts.spawned != step.spawned {
                            self.pending_errors.insert(*key, "GPU counts diverged from the CPU reference; restart Play".into());
                        } else {
                            run.stats = Some((step.frame, counts.alive, counts.quads));
                        }
                    }
                }
            }
            self.readbacks.retain(|(frame, _)| *frame > snapshot.frame);
        }
        Ok(())
    }
}

fn allocate_slot(
    session: &mut ParticleGpuSession,
    encoder: &mut me_gpu::wgpu::CommandEncoder,
    journal: &ParticleGpuMirrorJournal2D,
) -> Result<ParticleGpuEmitter, String> {
    let config = &journal.config;
    let shape = match config.shape {
        ParticleShape::Point => ParticleGpuShape::Point,
        ParticleShape::Box { half_extents } => ParticleGpuShape::Box { half_extents },
        ParticleShape::Disk { inner_radius, radius } => ParticleGpuShape::Disk { inner_radius, radius },
    };
    let size_curve: Vec<_> = config.size_curve.iter().map(|key| (key.t, key.value)).collect();
    let color_gradient: Vec<_> = config.color_gradient.iter().map(|key| (key.t, key.value)).collect();
    session.allocate(encoder, config.max_particles, &ParticleGpuConfig {
        seed: journal.seed, shape, world_space: config.simulation_space == ParticleSimulationSpace::World,
        youngest_first: config.sort_mode == ParticleSortMode::YoungestFirst, direction_degrees: config.direction_degrees,
        start_speed: config.start_speed, lifetime: config.lifetime, acceleration: config.acceleration, start_size: config.start_size,
        start_color: config.start_color, size_curve: &size_curve, color_gradient: &color_gradient,
    }).map_err(|reason| session.support().last_allocation_error.as_ref().or(session.support().detail.as_ref())
        .cloned().unwrap_or_else(|| format!("{reason:?}")))
}

fn emitter_material(
    config: &ParticleSystem2D,
    key: u64,
    sort_key: World2dSortKey,
    renderer: &SceneRenderer,
) -> Result<(OrderedQuad, OrderedQuadSource), String> {
    let expects_sprite = config.sprite_guid.is_some()
        || !config.sprite_path.is_empty()
        || config.sprite_slice_id != 0;
    if expects_sprite {
        if let Some(guid) = config.sprite_guid
            && let Some(texture) = renderer.frame_2d.sprites.get(&(guid, config.sprite_slice_id))
        {
            let source_rect = texture.source_rect();
            let quad = OrderedQuad::world_sprite([0.0; 3], [[0.0; 3]; 2], texture.uv_rect(), [1.0; 4], texture.texture, texture.filter);
            let material = texture.isolate_sampling(quad, source_rect, source_rect);
            let source = OrderedQuadSource { entity_bits: key, sprite_guid: Some(guid), sprite_slice_id: config.sprite_slice_id, sprite_sort_key: Some(sort_key) };
            return Ok((material, source));
        }
        return Err("Sprite texture not resident for GPU particle; using CPU".into());
    }
    let material = OrderedQuad::solid([0.0, 0.0, 1.0, 1.0], [1.0; 4], 0.0, None);
    let source = OrderedQuadSource { entity_bits: key, sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: Some(sort_key) };
    Ok((material, source))
}

fn quad_blend(blend: ParticleBlendMode) -> QuadBlend {
    match blend { ParticleBlendMode::Alpha => QuadBlend::Alpha, ParticleBlendMode::Additive => QuadBlend::Additive }
}

fn plane(matrix: me_base::Mat4) -> ParticleGpuPlane {
    ParticleGpuPlane { origin: matrix.w_axis.truncate().to_array(),
        axis_x: [matrix.x_axis.x, matrix.x_axis.y], axis_y: [matrix.y_axis.x, matrix.y_axis.y] }
}
