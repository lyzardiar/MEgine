//! Opt-in Editor presentation of one CPU-admitted particle emitter using GPU compute.

use crate::{ViewportSceneSlot, state::EditorState, tool_state::frame_debugger_actions::Status};
use me_app::App;
use me_ecs::Entity;
use me_gpu::GpuDevice;
use me_render::{SceneRenderer, particle_gpu_2d::{GpuParticleMirror2D, mirror_world_order}};
use me_vfx::ParticleRuntime2D;
use std::sync::Arc;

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
    mirror: GpuParticleMirror2D,
    blocked: Option<(u64, String)>,
    drawn: [bool; 2],
}

impl Preview {
    pub(crate) fn prepare(&mut self, gpu: &Arc<GpuDevice>, generation: u64, renderer: &mut SceneRenderer,
        app: &mut App, state: &mut EditorState, views: [&mut ViewportSceneSlot; 2], game_single: bool, evidence: bool,
    ) {
        self.drawn = [false; 2];
        if !state.is_playing || state.particle_inspector.gpu_preview.emitter.is_none() {
            *self = Self::default();
            return;
        }
        let selection = &mut state.particle_inspector.gpu_preview;
        let Some(mut runtime) = app.world.get_resource_mut::<ParticleRuntime2D>() else {
            if self.mirror.telemetry().is_some() { selection.status = "CPU · Particle runtime unavailable".into(); }
            self.mirror = Default::default();
            return;
        };
        let simulation = runtime.simulation_mut();
        let fixed_dt = simulation.fixed_dt();
        let Some(journal) = simulation.gpu_mirror() else {
            if self.mirror.telemetry().is_some() { selection.status = "CPU · GPU preview ended on scene change".into(); }
            self.mirror = Default::default();
            return;
        };
        let id = journal.id;
        if let Some((_, reason)) = self.blocked.as_ref().filter(|(blocked, _)| *blocked == id) {
            selection.status.clone_from(reason);
            return;
        }
        self.blocked = None;
        let order = match mirror_world_order(simulation, journal) {
            Ok(order) => order,
            Err(reason) => { self.fail(id, reason, selection); return; }
        };
        let entity = Entity::from_bits(order.entity_bits());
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
        match self.mirror.advance(gpu, generation, renderer, fixed_dt, journal, order) {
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
        self.mirror = Default::default();
        selection.status = format!("CPU · {reason}");
        self.blocked = Some((id, selection.status.clone()));
    }

    pub(crate) fn drawn(&mut self, viewport: u32, indirect: bool) {
        match viewport { 0 => self.drawn[0] = indirect, 2 => self.drawn[1] = indirect, _ => {} }
    }

    pub(crate) fn publish(&self, state: &mut EditorState) {
        if !state.is_playing { return; }
        let Some((dispatches, stats)) = self.mirror.telemetry() else { return };
        let views = match self.drawn {
            [true, true] => "Scene + Game",
            [true, false] => "Scene",
            [false, true] => "Game",
            _ => return,
        };
        let counters = stats.map_or_else(|| "counts pending".into(), |(frame, alive, quads)| {
            format!("F{frame} · {alive} alive · {quads} quads")
        });
        state.particle_inspector.gpu_preview.status = format!("GPU Compute · {views} · {dispatches} dispatches · {counters}");
    }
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
        let dispatches = preview.mirror.telemetry().unwrap().0;
        assert!(dispatches > 0);
        eprintln!("GPU particle preview adapter={} dispatches={dispatches} indirect=Scene+Game", gpu.caps.adapter_name);

        // Repaint without a fixed step and keep Game on CPU when its camera stack changes.
        let mut scene_view = Some((scene.clone(), 64, 64));
        let mut game_view = Some((scene, 64, 64));
        preview.prepare(&gpu, 1, &mut renderer, &mut app, &mut state, [&mut scene_view, &mut game_view], false, false);
        assert_eq!(preview.mirror.telemetry().unwrap().0, dispatches);
        let scene_stats = renderer.render_frame_with_draws(&scene_view.unwrap().0, frame_target(), CanvasDraw::default());
        let game_stats = renderer.render_frame_with_draws(&game_view.unwrap().0, frame_target(), CanvasDraw::default());
        assert!(scene_stats.gpu_particle_indirect);
        assert!(!game_stats.gpu_particle_indirect);
        assert_eq!(game_stats.world.quads, 3);
    }
}
