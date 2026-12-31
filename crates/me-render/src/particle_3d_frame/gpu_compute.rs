//! GPU compute execution and indirect draw preparation for 3D particle emitters.

use crate::SpriteTexture;
use crate::pbr_pipeline::frame_debug_3d::{DebugEvent, DebugEventKind, DebugPipeline, FrameDebug3d};
use crate::sprite_assets::SpriteReference;
use me_base::{Mat4, Vec3};
use me_gpu::particle_compute_3d::{
    ParticleGpu3DBudget, ParticleGpu3DConfig, ParticleGpu3DDrawPacket, ParticleGpu3DEmitter,
    ParticleGpu3DMaterial, ParticleGpu3DRender, ParticleGpu3DSession, ParticleGpu3DShape,
    ParticleGpu3DStep, ParticleGpu3DView, ParticleGpuCounts,
    ParticleGpuOptions, ParticleGpuSupport,
};
use me_gpu::{GpuDevice, QuadFilter, wgpu};
use me_vfx::{
    ParticleActiveBackend3D, ParticleBackendDecision3D, ParticleBlendMode, ParticleModules3D,
    ParticleRuntime3D, ParticleShape3D, ParticleSimulationSpace, ParticleSystem3D,
    select_backend_3d,
};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Owned GPU parameter buffers corresponding to a `ParticleSystem3D` configuration.
pub struct ParticleGpu3DParams {
    pub seed: u32,
    pub shape: ParticleGpu3DShape,
    pub world_space: bool,
    pub direction: [f32; 3],
    pub spread_degrees: f32,
    pub start_speed: [f32; 2],
    pub gravity: [f32; 3],
    pub lifetime: [f64; 2],
    pub start_size: [f32; 2],
    pub size_curve: Vec<(f32, f32)>,
    pub color_gradient: Vec<(f32, [f32; 4])>,
}

impl ParticleGpu3DParams {
    pub fn from_config(config: &ParticleSystem3D) -> Self {
        let shape = match config.shape {
            ParticleShape3D::Point => ParticleGpu3DShape::Point,
            ParticleShape3D::Sphere { radius } => ParticleGpu3DShape::Sphere { radius },
            ParticleShape3D::Box { half_extents } => ParticleGpu3DShape::Box { half_extents },
        };
        Self {
            seed: config.seed,
            shape,
            world_space: config.simulation_space == ParticleSimulationSpace::World,
            direction: config.direction,
            spread_degrees: config.spread_degrees,
            start_speed: config.start_speed,
            gravity: config.gravity,
            lifetime: config.lifetime,
            start_size: config.start_size,
            size_curve: config.size_curve.iter().map(|k| (k.t, k.value)).collect(),
            color_gradient: config.color_gradient.iter().map(|k| (k.t, k.value)).collect(),
        }
    }

    pub fn as_gpu_config(&self) -> ParticleGpu3DConfig<'_> {
        ParticleGpu3DConfig {
            seed: self.seed,
            shape: self.shape,
            world_space: self.world_space,
            direction: self.direction,
            spread_degrees: self.spread_degrees,
            start_speed: self.start_speed,
            gravity: self.gravity,
            lifetime: self.lifetime,
            start_size: self.start_size,
            size_curve: &self.size_curve,
            color_gradient: &self.color_gradient,
        }
    }
}

/// Converts a resolved `SpriteTexture` into GPU-side UV / nearest-filter parameters matching `Instance::from`.
pub fn sprite_to_gpu_material_3d(sprite: SpriteTexture) -> ParticleGpu3DMaterial {
    let source = sprite.source_rect();
    let (uv_rect, uv_clamp, nearest) = if sprite.filter == QuadFilter::Nearest {
        (source, crate::sprite_pass::texel_center_bounds(source), [sprite.rect_px[0], sprite.rect_px[1], 1])
    } else {
        (sprite.uv_rect(), sprite.uv_clamp(source), [0; 3])
    };
    ParticleGpu3DMaterial { uv_rect, uv_clamp, nearest }
}

/// Computes camera clip-space billboard basis matching `BillboardProjection::new`.
pub fn camera_to_gpu_view_3d(view: Mat4, view_proj: Mat4) -> Option<ParticleGpu3DView> {
    if !view_proj.is_finite() { return None; }
    let pose = view.try_inverse()?;
    let right = pose.x_axis.truncate().try_normalize()?;
    let up = pose.y_axis.truncate();
    let up = (up - right * up.dot(right)).try_normalize()?;
    Some(ParticleGpu3DView {
        view_proj: view_proj.to_cols_array_2d(),
        cam_right_clip: (view_proj * right.extend(0.0)).to_array(),
        cam_down_clip: (view_proj * (-up).extend(0.0)).to_array(),
    })
}

/// One GPU-simulated emitter ready to be drawn via `draw_indirect`.
#[derive(Clone)]
pub struct GpuParticleDraw3D {
    pub key: u64,
    pub hierarchy_order: u32,
    pub depth: f32,
    pub packet: ParticleGpu3DDrawPacket,
    pub sprite: SpriteTexture,
    pub blend: ParticleBlendMode,
}

pub(crate) struct GpuParticleSubmission3D {
    pub draw: GpuParticleDraw3D,
    pub bind_group: wgpu::BindGroup,
}

impl GpuParticleSubmission3D {
    pub(crate) fn encode(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &DebugPipeline, debug: &mut Option<&mut dyn FrameDebug3d>) -> bool {
        pass.set_pipeline(&pipeline.raw);
        pass.set_bind_group(0, &self.bind_group, &[]);
        let packet = &self.draw.packet;
        if packet.first_instance() == 0 {
            pass.set_vertex_buffer(0, packet.instances().slice(packet.instance_buffer_range()));
        } else {
            pass.set_vertex_buffer(0, packet.instances().slice(..));
        }
        let started = debug.as_ref().filter(|d| d.captures_draw_events()).map(|_| me_gpu::time::Instant::now());
        pass.draw_indirect(packet.args(), packet.indirect_offset());
        if let Some(debug) = debug.as_deref_mut().filter(|d| d.captures_draw_events()) {
            let cpu_encode_us = started.map_or(0.0, |s| s.elapsed().as_secs_f64() * 1_000_000.0);
            debug.event(DebugEvent {
                kind: DebugEventKind::Draw { vertices: (0, 6), instances: (0, packet.capacity()) },
                stage: "particle_3d",
                source_label: "world gpu particle batch",
                mesh: None,
                pipeline: Some(debug_pipeline_state(pipeline)),
                bindings: &["sprite texture", "sprite sampler"],
                cpu_encode_us,
            });
            return debug.stopped();
        }
        false
    }
}

fn debug_pipeline_state(pipeline: &DebugPipeline) -> crate::pbr_pipeline::frame_debug_3d::DebugPipelineState {
    pipeline.state()
}

pub struct EmitterSyncInput3D<'a> {
    pub key: u64,
    pub hierarchy_order: u32,
    pub hierarchy_active: bool,
    pub config: &'a ParticleSystem3D,
    pub modules: Option<&'a ParticleModules3D>,
    pub world_transform: Mat4,
}

struct ActiveSlot {
    emitter: ParticleGpu3DEmitter,
    config: ParticleSystem3D,
    hierarchy_order: u32,
    world_transform: Mat4,
    requested: u64,
    sprite: SpriteTexture,
}

/// Host session bridging `me_vfx::ParticleRuntime3D` and `me_gpu::particle_compute_3d`.
pub struct GpuParticleRuntime3D {
    session: ParticleGpu3DSession,
    options: ParticleGpuOptions,
    slots: HashMap<u64, ActiveSlot>,
    decisions: HashMap<u64, ParticleBackendDecision3D>,
    stats: HashMap<u64, ParticleGpuCounts>,
    dispatches: u64,
    last_readback_frame: u64,
    last_global_step: u64,
    readback_in_flight: bool,
}

impl GpuParticleRuntime3D {
    pub fn new(gpu: Arc<GpuDevice>, generation: u64, options: ParticleGpuOptions) -> Self {
        let session = ParticleGpu3DSession::new(gpu, generation, options.clone());
        Self {
            session, options, slots: HashMap::new(), decisions: HashMap::new(), stats: HashMap::new(),
            dispatches: 0, last_readback_frame: 0, last_global_step: 0, readback_in_flight: false,
        }
    }

    pub fn support(&self) -> &ParticleGpuSupport { self.session.support() }
    pub fn dispatches(&self) -> u64 { self.dispatches }
    pub fn decision(&self, key: u64) -> Option<&ParticleBackendDecision3D> { self.decisions.get(&key) }
    pub fn stats(&self, key: u64) -> Option<ParticleGpuCounts> { self.stats.get(&key).copied() }
    pub fn is_gpu_active(&self, key: u64) -> bool { self.slots.contains_key(&key) }
    pub fn has_active_emitters(&self) -> bool { !self.slots.is_empty() }

    pub fn status_text(&self, key: u64) -> String {
        match self.decisions.get(&key) {
            Some(ParticleBackendDecision3D { active: ParticleActiveBackend3D::Gpu, .. }) => {
                if let Some(counts) = self.stats.get(&key) {
                    format!("GPU Compute · {} alive · {} quads · {} dispatches", counts.alive, counts.quads, self.dispatches)
                } else {
                    format!("GPU Compute · {} dispatches", self.dispatches)
                }
            }
            Some(ParticleBackendDecision3D { active: ParticleActiveBackend3D::Cpu, fallback_reason: Some(reason) }) => {
                format!("CPU · {reason}")
            }
            Some(ParticleBackendDecision3D { active: ParticleActiveBackend3D::Cpu, fallback_reason: None }) => "CPU".into(),
            None => "CPU · idle".into(),
        }
    }

    pub fn reset(&mut self, generation: u64) {
        self.session.reset(generation);
        self.slots.clear();
        self.decisions.clear();
        self.stats.clear();
        self.dispatches = 0;
        self.last_readback_frame = 0;
        self.last_global_step = 0;
        self.readback_in_flight = false;
    }

    /// Evaluates backend eligibility, claims GPU emitters in `ParticleRuntime3D`,
    /// frees removed/CPU emitters, and runs pending fixed steps on GPU.
    /// Returns `true` if GPU ownership changed (caller should re-sync CPU simulation).
    pub fn sync_and_step(
        &mut self,
        gpu: &GpuDevice,
        runtime: &mut ParticleRuntime3D,
        emitters: &[EmitterSyncInput3D<'_>],
        mut resolve_sprite: impl FnMut(&SpriteReference) -> Result<SpriteTexture, String>,
    ) -> Result<bool, String> {
        let current_step = runtime.simulation().fixed_step();
        if current_step < self.last_global_step {
            self.reset(self.session.generation().wrapping_add(1));
        }
        self.last_global_step = current_step;
        let mut ownership_changed = false;
        let support = self.session.support().clone();
        let fallback_str = support.fallback.map(|fb| {
            support.last_allocation_error.as_deref()
                .or(support.detail.as_deref())
                .map_or_else(|| format!("{fb:?}"), |detail| format!("{fb:?}: {detail}"))
        });
        let gpu_available = support.fallback.is_none() && !self.options.disabled && !self.session.device_lost();
        let mut keep = std::collections::HashSet::with_capacity(emitters.len());
        let mut to_stop = Vec::new();
        let mut to_allocate = Vec::new();

        for input in emitters {
            keep.insert(input.key);
            let decision = select_backend_3d(
                input.config,
                input.modules,
                gpu_available,
                cfg!(target_arch = "wasm32"),
                fallback_str.as_deref(),
            );
            let sprite_ref = SpriteReference {
                guid: input.config.sprite_guid,
                path: input.config.sprite_path.clone(),
                slice_id: input.config.sprite_slice_id,
            };
            let sprite = if sprite_ref.is_empty() {
                SpriteTexture::default()
            } else {
                match resolve_sprite(&sprite_ref) {
                    Ok(tex) => tex,
                    Err(err) => {
                        self.decisions.insert(input.key, ParticleBackendDecision3D::cpu(Some(format!("sprite error: {err}"))));
                        if runtime.gpu_journal().is_owned(input.key) {
                            runtime.gpu_journal_mut().set_owned(input.key, false);
                            ownership_changed = true;
                        }
                        if self.slots.contains_key(&input.key) { to_stop.push(input.key); }
                        continue;
                    }
                }
            };
            if decision.active == ParticleActiveBackend3D::Gpu {
                if !runtime.gpu_journal().is_owned(input.key) {
                    runtime.gpu_journal_mut().set_owned(input.key, true);
                    ownership_changed = true;
                }
                if let Some(slot) = self.slots.get_mut(&input.key) {
                    slot.hierarchy_order = input.hierarchy_order;
                    slot.world_transform = input.world_transform;
                    slot.sprite = sprite;
                    if slot.config.max_particles != input.config.max_particles {
                        to_stop.push(input.key);
                        to_allocate.push((input.key, input.hierarchy_order, input.config.clone(), input.world_transform, sprite));
                    }
                } else {
                    to_allocate.push((input.key, input.hierarchy_order, input.config.clone(), input.world_transform, sprite));
                }
            } else {
                if runtime.gpu_journal().is_owned(input.key) {
                    runtime.gpu_journal_mut().set_owned(input.key, false);
                    ownership_changed = true;
                }
                if self.slots.contains_key(&input.key) { to_stop.push(input.key); }
            }
            self.decisions.insert(input.key, decision);
        }

        let removed_from_journal = runtime.gpu_journal_mut().drain_removed();
        for key in removed_from_journal {
            if self.slots.contains_key(&key) { to_stop.push(key); }
            if !keep.contains(&key) { self.decisions.remove(&key); self.stats.remove(&key); }
        }
        let stale: Vec<_> = self.slots.keys().copied().filter(|k| !keep.contains(k)).collect();
        to_stop.extend(stale);
        to_stop.sort_unstable();
        to_stop.dedup();
        self.decisions.retain(|k, _| keep.contains(k));
        self.stats.retain(|k, _| keep.contains(k));

        let pending_steps = runtime.gpu_journal_mut().drain_steps();
        if to_stop.is_empty() && to_allocate.is_empty() && pending_steps.is_empty() {
            self.poll_stats();
            return Ok(ownership_changed);
        }

        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("Particles 3D GPU step") });
        let mut encoded_any = false;
        for key in to_stop {
            if let Some(slot) = self.slots.remove(&key) {
                self.session.stop(&mut encoder, slot.emitter);
                encoded_any = true;
            }
        }
        to_allocate.sort_unstable_by_key(|(key, order, _, _, _)| (*order, *key));
        for (key, hierarchy_order, config, world_transform, sprite) in to_allocate {
            let params = ParticleGpu3DParams::from_config(&config);
            let capacity = config.max_particles.max(1);
            match self.session.allocate(&mut encoder, capacity, &params.as_gpu_config()) {
                Ok(emitter) => {
                    self.slots.insert(key, ActiveSlot {
                        emitter, config, hierarchy_order, world_transform, requested: 0, sprite,
                    });
                    encoded_any = true;
                }
                Err(reason) => {
                    let detail = self.session.support().last_allocation_error.as_deref()
                        .or(self.session.support().detail.as_deref())
                        .map_or_else(|| format!("{reason:?}"), |d| format!("{reason:?}: {d}"));
                    self.decisions.insert(key, ParticleBackendDecision3D::cpu(Some(detail)));
                    runtime.gpu_journal_mut().set_owned(key, false);
                    ownership_changed = true;
                }
            }
        }

        let fixed_dt = runtime.simulation().fixed_dt();
        let cpu_survivors = runtime.simulation().emitters().map(|e| e.stats.alive as u32).sum::<u32>();
        if !pending_steps.is_empty() && !self.slots.is_empty() {
            // Organize step records into ordered rounds so each allocated GPU slot appears exactly once per encode_step.
            let mut per_key: BTreeMap<u64, std::collections::VecDeque<_>> = BTreeMap::new();
            let mut max_rounds = 0usize;
            for record in pending_steps {
                if !self.slots.contains_key(&record.key) { continue; }
                let queue = per_key.entry(record.key).or_default();
                queue.push_back(record);
                max_rounds = max_rounds.max(queue.len());
            }
            for _ in 0..max_rounds {
                let mut ordered_keys: Vec<_> = self.slots.keys().copied().collect();
                ordered_keys.sort_unstable_by_key(|k| (self.slots[k].hierarchy_order, *k));
                let mut steps = Vec::with_capacity(ordered_keys.len());
                for key in ordered_keys {
                    let record = per_key.get_mut(&key).and_then(|q| q.pop_front());
                    let slot = self.slots.get_mut(&key).unwrap();
                    let (request_count, request_base_ordinal) = if let Some(record) = record {
                        slot.hierarchy_order = record.hierarchy_order;
                        slot.world_transform = record.world_transform;
                        if slot.config != record.config {
                            let params = ParticleGpu3DParams::from_config(&record.config);
                            self.session.update_config(slot.emitter, &params.as_gpu_config());
                            slot.config = record.config;
                            self.session.restart(&mut encoder, slot.emitter);
                            slot.requested = 0;
                        } else if record.reset {
                            self.session.restart(&mut encoder, slot.emitter);
                            slot.requested = 0;
                        }
                        slot.requested = record.request_base_ordinal + record.request_count;
                        (record.request_count.min(u32::MAX as u64) as u32, record.request_base_ordinal)
                    } else {
                        (0, slot.requested)
                    };
                    steps.push(ParticleGpu3DStep {
                        emitter: slot.emitter,
                        world_transform: slot.world_transform.to_cols_array_2d(),
                        request_count,
                        request_base_ordinal,
                        cpu_demand_before: 0,
                    });
                }
                if let Ok(dispatch) = self.session.encode_step(&mut encoder, fixed_dt, ParticleGpu3DBudget { cpu_survivors }, &steps) {
                    self.dispatches += u64::from(dispatch.dispatches);
                    encoded_any = true;
                } else {
                    self.fallback_all_to_cpu(runtime, "GPU compute step failed");
                    ownership_changed = true;
                    break;
                }
            }
        }

        let ticket = if encoded_any && !self.readback_in_flight && self.session.frame().saturating_sub(self.last_readback_frame) >= 4 {
            self.session.encode_stats_readback(&mut encoder)
        } else {
            None
        };
        if encoded_any {
            me_gpu::submit_render_commands(&gpu.queue, Some(encoder.finish()));
            if let Some(ticket) = ticket && self.session.map_stats_after_submit(ticket) {
                self.last_readback_frame = self.session.frame();
                self.readback_in_flight = true;
            }
        }
        self.poll_stats();
        Ok(ownership_changed)
    }

    /// Runs GPU billboard projection + 6-plane frustum culling for one camera and returns
    /// indirect draw packets sorted back-to-front by emitter depth (tie-broken by hierarchy order).
    pub fn build_draws(&mut self, gpu: &GpuDevice, view: Mat4, view_proj: Mat4) -> Vec<GpuParticleDraw3D> {
        if self.slots.is_empty() { return Vec::new(); }
        let Some(gpu_view) = camera_to_gpu_view_3d(view, view_proj) else { return Vec::new(); };
        let mut ordered: Vec<_> = self.slots.iter().map(|(&key, slot)| {
            let origin = slot.world_transform.w_axis.truncate();
            let depth = -(view * origin.extend(1.0)).z;
            (key, slot.hierarchy_order, if depth.is_finite() { depth } else { 0.0 })
        }).collect();
        ordered.sort_unstable_by(|a, b| {
            b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.0.cmp(&b.0))
        });
        let renders: Vec<_> = ordered.iter().map(|&(key, _, _)| {
            let slot = &self.slots[&key];
            ParticleGpu3DRender {
                emitter: slot.emitter,
                world_transform: slot.world_transform.to_cols_array_2d(),
                material: sprite_to_gpu_material_3d(slot.sprite),
            }
        }).collect();
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("Particles 3D GPU build") });
        let Ok(dispatch) = self.session.encode_instances(&mut encoder, gpu_view, &renders) else { return Vec::new(); };
        self.dispatches += u64::from(dispatch.dispatches);
        me_gpu::submit_render_commands(&gpu.queue, Some(encoder.finish()));
        ordered.into_iter().filter_map(|(key, hierarchy_order, depth)| {
            let slot = &self.slots[&key];
            let packet = self.session.indirect(slot.emitter)?;
            Some(GpuParticleDraw3D { key, hierarchy_order, depth, packet, sprite: slot.sprite, blend: slot.config.blend_mode })
        }).collect()
    }

    pub fn poll_stats(&mut self) {
        if let Some(snapshot) = self.session.poll_stats() {
            self.readback_in_flight = false;
            for (emitter, counts) in snapshot.emitters {
                if let Some((&key, _)) = self.slots.iter().find(|(_, slot)| slot.emitter == emitter) {
                    self.stats.insert(key, counts);
                }
            }
        }
    }

    pub fn read_stats_exact(&mut self) -> Result<HashMap<u64, ParticleGpuCounts>, me_gpu::GpuError> {
        let snapshot = self.session.read_stats_exact()?;
        let mut out = HashMap::new();
        for (emitter, counts) in snapshot.emitters {
            if let Some((&key, _)) = self.slots.iter().find(|(_, slot)| slot.emitter == emitter) {
                self.stats.insert(key, counts);
                out.insert(key, counts);
            }
        }
        Ok(out)
    }

    pub fn read_states_exact(&mut self, key: u64) -> Result<(ParticleGpuCounts, Vec<me_gpu::particle_compute_3d::GpuParticleState3D>), me_gpu::GpuError> {
        let Some(slot) = self.slots.get(&key) else {
            return Err(me_gpu::GpuError::Readback("emitter is not active on GPU".into()));
        };
        let emitter = slot.emitter;
        let result = self.session.read_states_exact(emitter)?;
        self.stats.insert(key, result.0);
        Ok(result)
    }

    pub fn emitter_world_transform(&self, key: u64) -> Option<Mat4> {
        self.slots.get(&key).map(|slot| slot.world_transform)
    }

    pub fn emitter_config(&self, key: u64) -> Option<&ParticleSystem3D> {
        self.slots.get(&key).map(|slot| &slot.config)
    }

    fn fallback_all_to_cpu(&mut self, runtime: &mut ParticleRuntime3D, reason: &str) {
        let keys: Vec<_> = self.slots.keys().copied().collect();
        for key in keys {
            runtime.gpu_journal_mut().set_owned(key, false);
            self.decisions.insert(key, ParticleBackendDecision3D::cpu(Some(reason.to_owned())));
        }
        self.slots.clear();
        self.stats.clear();
        self.session.reset(self.session.generation().wrapping_add(1));
    }
}

/// Helper to extract world positions of GPU particles from raw states for CPU-vs-GPU verification.
pub fn state_world_center(config: &ParticleSystem3D, world_transform: Mat4, state: &me_gpu::particle_compute_3d::GpuParticleState3D) -> Vec3 {
    let pos = Vec3::from_array(state.pos);
    if config.simulation_space == ParticleSimulationSpace::Local {
        world_transform.transform_point3(pos)
    } else {
        pos
    }
}

#[cfg(test)]
#[path = "gpu_compute_tests.rs"]
mod gpu_compute_tests;
