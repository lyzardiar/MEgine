//! Opt-in Editor presentation of one CPU-admitted particle emitter using GPU compute.

use crate::{ViewportSceneSlot, state::EditorState, tool_state::frame_debugger_actions::Status};
use me_app::App;
use me_ecs::{Entity, HierarchyOrder};
use me_gpu::{GpuDevice, OrderedQuad, OrderedQuadSource, QuadBlend, particle_compute::{
    ParticleGpuBudget, ParticleGpuConfig, ParticleGpuDrawPacket, ParticleGpuEmitter, ParticleGpuOptions,
    ParticleGpuPlane, ParticleGpuRender, ParticleGpuSession, ParticleGpuShape, ParticleGpuStep,
}};
use me_render::{SceneRenderer, World2dDrawKind, World2dOrder, world_sort_key};
use me_vfx::{ParticleBlendMode, ParticleGpuMirrorJournal2D, ParticleGpuMirrorStep2D, ParticleRuntime2D, ParticleShape, ParticleSimulationSpace, ParticleSortMode};
use std::{collections::VecDeque, sync::Arc};

const MAX_STEPS_PER_REDRAW: usize = 8;

#[derive(Default)]
pub(crate) struct Selection {
    pub(crate) emitter: Option<Entity>,
    pub(crate) status: String,
}

pub(crate) fn begin_play(state: &mut EditorState, app: &mut App, replay: bool) {
    let selection = &mut state.particle_inspector.gpu_preview;
    let Some(entity) = selection.emitter else { return };
    let result = if replay { Err("Replay uses the CPU renderer") }
        else if let Some(mut runtime) = app.world.get_resource_mut::<ParticleRuntime2D>() {
            runtime.simulation_mut().enable_gpu_mirror(entity.to_bits())
        } else { Err("Particle runtime unavailable") };
    selection.status = match result {
        Ok(()) => "CPU · waiting for first fixed step".into(),
        Err(reason) => format!("CPU · {reason}"),
    };
}

#[derive(Default)]
pub(crate) struct Preview {
    active: Option<Run>,
    blocked: Option<(u64, String)>,
    drawn: [bool; 2],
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

impl Preview {
    pub(crate) fn prepare(&mut self, gpu: &Arc<GpuDevice>, generation: u64, renderer: &mut SceneRenderer,
        app: &mut App, state: &mut EditorState, views: [&mut ViewportSceneSlot; 2], game_single: bool, evidence: bool,
    ) {
        self.drawn = [false; 2];
        if !state.is_playing || state.particle_inspector.gpu_preview.emitter.is_none() {
            if self.active.is_some() || self.blocked.is_some() { *self = Self::default(); }
            return;
        }
        let selection = &mut state.particle_inspector.gpu_preview;
        let Some(mut runtime) = app.world.get_resource_mut::<ParticleRuntime2D>() else {
            if self.active.take().is_some() { selection.status = "CPU · Particle runtime unavailable".into(); }
            return;
        };
        let simulation = runtime.simulation_mut();
        let fixed_dt = simulation.fixed_dt();
        let Some(journal) = simulation.gpu_mirror() else {
            if self.active.take().is_some() { selection.status = "CPU · GPU preview ended on scene change".into(); }
            return;
        };
        let id = journal.id;
        if self.active.as_ref().is_some_and(|run| run.id != id) { self.active = None; }
        if let Some((_, reason)) = self.blocked.as_ref().filter(|(blocked, _)| *blocked == id) {
            selection.status.clone_from(reason);
            return;
        }
        self.blocked = None;
        if let Some(reason) = journal.failure {
            self.fail(id, reason, selection);
            return;
        }
        let Some(emitter) = simulation.emitter(journal.key).filter(|emitter| {
            emitter.session_generation == Some(journal.generation) && emitter.config == &journal.config
                && emitter.frame == journal.last.map_or(0, |step| step.frame)
                && emitter.stats.alive == journal.last.map_or(0, |step| step.alive)
        }) else {
            self.fail(id, "Emitter stopped, changed, or restarted; restart Play", selection);
            return;
        };
        let entity = Entity::from_bits(emitter.key);
        let hierarchy = (emitter.hierarchy_order != u32::MAX).then_some(HierarchyOrder(emitter.hierarchy_order));
        let order = World2dOrder::new(world_sort_key(&emitter.config.sorting_layer, emitter.config.order_in_layer,
            emitter.world_z, entity, hierarchy.as_ref()), entity, World2dDrawKind::Particle);
        let fd = &state.tools.frame_dbg;
        let compatible = |view: &ViewportSceneSlot, id, single: bool| {
            let (scene, w, h) = view.as_ref().ok_or("Viewport unavailable")?;
            if evidence || (fd.target.id() == id && matches!(fd.status, Status::Armed | Status::Frozen)) {
                return Err("Frame capture uses CPU");
            }
            if !single { return Err("Camera stacks use CPU"); }
            if !scene.sprite_mask_receivers.is_empty() { return Err("Sprite masks use CPU"); }
            if !scene.pixel_perfect_layout([*w, *h], gpu.device.limits().max_texture_dimension_2d).is_ok_and(|layout| layout.is_none()) {
                return Err("Pixel Perfect uses CPU");
            }
            if !scene.particle_draws_2d.stats().iter().any(|stats| stats.entity == entity) {
                return Err("Emitter is outside this view's particle set");
            }
            Ok(())
        };
        let modes = [compatible(&*views[0], 0, true), compatible(&*views[1], 2, game_single)];
        let visible = modes.map(|mode| mode.is_ok());
        if !visible.into_iter().any(|value| value) {
            selection.status = format!("CPU · Scene: {} · Game: {}", modes[0].unwrap_err(), modes[1].unwrap_err());
            return;
        }
        let journal = simulation.gpu_mirror_mut().unwrap();
        match self.advance(gpu, generation, renderer, fixed_dt, journal, order) {
            Ok(Some(packet)) => {
                selection.status = "CPU · No indirect view submitted".into();
                for (slot, visible) in views.into_iter().zip(visible) {
                    if visible && let Some((scene, _, _)) = slot {
                        scene.particle_draws_2d.attach_gpu_draw(order, Arc::clone(&packet));
                    }
                }
            }
            Ok(None) => selection.status = "CPU · waiting for first fixed step".into(),
            Err(reason) => {
                self.fail(id, &reason, selection);
                simulation.disable_gpu_mirror();
            }
        }
    }

    fn fail(&mut self, id: u64, reason: &str, selection: &mut Selection) {
        self.active = None;
        selection.status = format!("CPU · {reason}");
        self.blocked = Some((id, selection.status.clone()));
    }

    fn advance(&mut self, gpu: &Arc<GpuDevice>, generation: u64, renderer: &mut SceneRenderer, fixed_dt: f64,
        journal: &mut ParticleGpuMirrorJournal2D, order: World2dOrder,
    ) -> Result<Option<Arc<ParticleGpuDrawPacket>>, String> {
        if let Some(run) = &mut self.active { run.poll()?; }
        if !journal.steps_pending() {
            if self.active.is_none() && journal.last.is_some() { return Err("GPU state lost; restart Play".into()); }
            return Ok(self.active.as_ref().and_then(|run| run.packet.clone()));
        }
        let mut encoder = gpu.device.create_command_encoder(&me_gpu::wgpu::CommandEncoderDescriptor { label: Some("Editor GPU particle preview") });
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

    pub(crate) fn drawn(&mut self, viewport: u32, indirect: bool) {
        match viewport { 0 => self.drawn[0] = indirect, 2 => self.drawn[1] = indirect, _ => {} }
    }

    pub(crate) fn publish(&self, state: &mut EditorState) {
        if !state.is_playing { return; }
        let Some(run) = &self.active else { return };
        let views = match self.drawn {
            [true, true] => "Scene + Game",
            [true, false] => "Scene",
            [false, true] => "Game",
            _ => return,
        };
        let counters = run.stats.map_or_else(|| "counts pending".into(), |(frame, alive, quads)| {
            format!("F{frame} · {alive} alive · {quads} quads")
        });
        state.particle_inspector.gpu_preview.status = format!("GPU Compute · {views} · {} dispatches · {counters}", run.dispatches);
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

#[cfg(test)]
mod tests {
    use super::*;
    use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget, particle_compute::ParticleGpuSupport};
    use me_render::{CameraClearFlags, CameraProjection, CanvasDraw, ExtractedScene, FrameTarget, particle_2d_assets::ParticleSpritePolicy, particle_2d_frame::ParticleDrawFrame2D};
    use me_vfx::{ParticleBurst, ParticleSystem2D, initialize_particle_simulation_2d};

    #[test]
    fn editor_gpu_particle_preview_dispatches_once_for_both_views_and_keeps_cpu_fallback() {
        let Ok(gpu) = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }) else { return };
        if gpu.caps.is_software || ParticleGpuSupport::probe(&gpu, &Default::default()).fallback.is_some() { return; }
        let target = OffscreenCaptureTarget::new(&gpu, 64, 64);
        let mut renderer = SceneRenderer::new(Arc::clone(&gpu), target.format);
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let config = ParticleSystem2D { rate_per_second: 0.0, start_size: [0.75; 2],
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 3 }], ..Default::default() };
        let emitter = app.world.spawn((config, me_ecs::LocalTransform::default(), me_ecs::WorldTransform::IDENTITY)).id();
        state.selected = Some(emitter);
        assert!(crate::inspector_particle_2d::handle("Particle2DGpuPreview", &mut state, &mut app));
        assert_eq!(state.particle_inspector.gpu_preview.emitter, Some(emitter));
        state.is_playing = true;
        initialize_particle_simulation_2d(&mut app.world).unwrap();
        begin_play(&mut state, &mut app, false);
        app.tick_fixed_once();
        let mut scene = ExtractedScene::default();
        scene.camera.projection = CameraProjection::Orthographic;
        scene.camera.clear_flags = CameraClearFlags::SolidColor;
        scene.particle_draws_2d = ParticleDrawFrame2D::prepare(
            app.world.resource::<me_render::particle_2d_frame::ExtractedParticles2D>(), &mut renderer, &mut None,
            &state.project_root, ParticleSpritePolicy::Editor, |_| true,
        ).unwrap();
        assert_eq!(scene.particle_draws_2d.stats()[0].quads, 3);
        let mut scene_view = Some((scene.clone(), 64, 64));
        let mut game_view = Some((scene.clone(), 64, 64));
        let mut preview = Preview::default();
        preview.prepare(&gpu, 1, &mut renderer, &mut app, &mut state, [&mut scene_view, &mut game_view], true, false);
        let frame_target = || FrameTarget { color: &target.view, depth: None, size: [64; 2], format: target.format };
        for (slot, viewport) in [(scene_view, 0), (game_view, 2)] {
            let frame = renderer.render_frame_with_draws(&slot.unwrap().0, frame_target(), CanvasDraw::default());
            assert!(frame.gpu_particle_indirect);
            assert_eq!(frame.world.batches, 1);
            preview.drawn(viewport, frame.gpu_particle_indirect);
        }
        preview.publish(&mut state);
        assert!(state.particle_inspector.gpu_preview.status.contains("GPU Compute · Scene + Game"));
        let dispatches = preview.active.as_ref().unwrap().dispatches;
        assert!(dispatches > 0);
        eprintln!("GPU particle preview adapter={} dispatches={dispatches} indirect=Scene+Game", gpu.caps.adapter_name);

        // Repaint without a fixed step and keep Game on CPU when its camera stack changes.
        let mut scene_view = Some((scene.clone(), 64, 64));
        let mut game_view = Some((scene, 64, 64));
        preview.prepare(&gpu, 1, &mut renderer, &mut app, &mut state, [&mut scene_view, &mut game_view], false, false);
        assert_eq!(preview.active.as_ref().unwrap().dispatches, dispatches);
        let scene_stats = renderer.render_frame_with_draws(&scene_view.unwrap().0, frame_target(), CanvasDraw::default());
        let game_stats = renderer.render_frame_with_draws(&game_view.unwrap().0, frame_target(), CanvasDraw::default());
        assert!(scene_stats.gpu_particle_indirect);
        assert!(!game_stats.gpu_particle_indirect);
        assert_eq!(game_stats.world.quads, 3);
    }
}
