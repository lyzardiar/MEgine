//! Editor presentation of CPU-admitted 2D particle emitters using GPU compute.

use crate::{ViewportSceneSlot, state::EditorState, tool_state::frame_debugger_actions::Status};
use me_app::App;
use me_ecs::Entity;
use me_gpu::GpuDevice;
use me_render::{SceneRenderer, particle_gpu_2d::GpuParticleMirror2D};
use me_vfx::ParticleRuntime2D;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct Selection {
    pub(crate) emitter: Option<Entity>,
    pub(crate) emitters: BTreeSet<Entity>,
    pub(crate) status: String,
}

impl Selection {
    pub(crate) fn is_selected(&self, entity: Entity) -> bool {
        self.emitters.contains(&entity) || self.emitter == Some(entity)
    }

    pub(crate) fn toggle(&mut self, entity: Entity) -> bool {
        let was_selected = self.is_selected(entity);
        if was_selected {
            self.emitters.remove(&entity);
            if self.emitter == Some(entity) {
                self.emitter = self.emitters.iter().next().copied();
            }
        } else {
            self.emitters.insert(entity);
            self.emitter = Some(entity);
        }
        !was_selected
    }

    fn explicit_keys(&self) -> BTreeSet<u64> {
        let mut keys: BTreeSet<u64> = self.emitters.iter().map(|e| e.to_bits()).collect();
        if let Some(e) = self.emitter {
            keys.insert(e.to_bits());
        }
        keys
    }
}

pub(crate) fn begin_play(state: &mut EditorState, app: &mut App, replay: bool) {
    let selection = &mut state.particle_inspector.gpu_preview;
    let explicit = selection.explicit_keys();
    if replay {
        if !explicit.is_empty() {
            selection.status = "CPU · Replay uses the CPU renderer".into();
        }
        return;
    }
    let Some(mut runtime) = app.world.get_resource_mut::<ParticleRuntime2D>() else {
        if !explicit.is_empty() {
            selection.status = "CPU · Particle runtime unavailable".into();
        }
        return;
    };
    let simulation = runtime.simulation_mut();
    let mut keys = simulation.gpu_eligible_keys(false);
    keys.extend(explicit);
    if keys.is_empty() {
        return;
    }
    simulation.sync_gpu_mirrors(&keys);
    let registered = simulation.gpu_mirror_keys().len();
    selection.status = if registered > 0 {
        if registered == 1 {
            "CPU · waiting for first fixed step".into()
        } else {
            format!("CPU · waiting for first fixed step ({registered} emitters)")
        }
    } else {
        "CPU · No eligible GPU particle emitters".into()
    };
}

#[derive(Default)]
pub(crate) struct Preview {
    mirror: GpuParticleMirror2D,
    blocked: BTreeMap<u64, String>,
    drawn: [bool; 2],
}

impl Preview {
    pub(crate) fn prepare(&mut self, gpu: &Arc<GpuDevice>, generation: u64, renderer: &mut SceneRenderer,
        app: &mut App, state: &mut EditorState, views: [&mut ViewportSceneSlot; 2], game_single: bool, evidence: bool,
    ) {
        self.drawn = [false; 2];
        if !state.is_playing {
            *self = Self::default();
            return;
        }
        let selection = &mut state.particle_inspector.gpu_preview;
        let Some(mut runtime) = app.world.get_resource_mut::<ParticleRuntime2D>() else {
            if self.mirror.active_count() > 0 { selection.status = "CPU · Particle runtime unavailable".into(); }
            self.mirror = Default::default();
            self.blocked.clear();
            return;
        };
        let simulation = runtime.simulation_mut();
        let active_keys = simulation.gpu_mirror_keys();
        if active_keys.is_empty() {
            if self.mirror.active_count() > 0 { selection.status = "CPU · GPU preview ended on scene change".into(); }
            self.mirror = Default::default();
            self.blocked.clear();
            return;
        }
        let fixed_dt = simulation.fixed_dt();
        let fd = &state.tools.frame_dbg;
        let view_entities = |view: &ViewportSceneSlot, id, single: bool| {
            let (scene, w, h) = view.as_ref().ok_or("Viewport unavailable")?;
            if evidence || (fd.target.id() == id && matches!(fd.status, Status::Armed | Status::Frozen)) {
                return Err("Frame capture uses CPU");
            }
            if !single { return Err("Camera stacks use CPU"); }
            if !scene.sprite_mask_receivers.is_empty() { return Err("Sprite masks use CPU"); }
            if !scene.pixel_perfect_layout([*w, *h], gpu.device.limits().max_texture_dimension_2d).is_ok_and(|layout| layout.is_none()) {
                return Err("Pixel Perfect uses CPU");
            }
            Ok(scene.particle_draws_2d.stats().iter().map(|s| s.entity).collect::<BTreeSet<_>>())
        };
        let modes = [view_entities(&*views[0], 0, true), view_entities(&*views[1], 2, game_single)];
        let any_view_compatible = modes.iter().any(Result::is_ok);
        if !any_view_compatible {
            selection.status = format!("CPU · Scene: {} · Game: {}", modes[0].as_ref().unwrap_err(), modes[1].as_ref().unwrap_err());
            return;
        }

        let results = self.mirror.advance_all(gpu, generation, renderer, fixed_dt, simulation);
        let mut scene_draws = Vec::new();
        let mut game_draws = Vec::new();
        let mut errors = Vec::new();
        for (key, res) in results {
            match res {
                Ok((order, packet)) => {
                    self.blocked.remove(&key);
                    let entity = Entity::from_bits(order.entity_bits());
                    if let Ok(set) = &modes[0] && set.contains(&entity) {
                        scene_draws.push((order, Arc::clone(&packet)));
                    }
                    if let Ok(set) = &modes[1] && set.contains(&entity) {
                        game_draws.push((order, Arc::clone(&packet)));
                    }
                }
                Err(reason) => {
                    simulation.remove_gpu_mirror(key);
                    self.blocked.insert(key, reason.clone());
                    errors.push(reason);
                }
            }
        }
        let attached_scene = if !scene_draws.is_empty() && let Some((scene, _, _)) = views[0].as_mut() {
            scene.particle_draws_2d.attach_gpu_draws(scene_draws)
        } else { 0 };
        let attached_game = if !game_draws.is_empty() && let Some((scene, _, _)) = views[1].as_mut() {
            scene.particle_draws_2d.attach_gpu_draws(game_draws)
        } else { 0 };
        if attached_scene + attached_game == 0 {
            selection.status = if let Some(err) = errors.first() {
                format!("CPU · {err}")
            } else if self.mirror.active_count() > 0 {
                "CPU · No indirect view submitted".into()
            } else {
                "CPU · waiting for first fixed step".into()
            };
        }
    }

    pub(crate) fn drawn(&mut self, viewport: u32, indirect: bool) {
        match viewport { 0 => self.drawn[0] = indirect, 2 => self.drawn[1] = indirect, _ => {} }
    }

    pub(crate) fn publish(&self, state: &mut EditorState) {
        if !state.is_playing { return; }
        let count = self.mirror.active_count();
        if count == 0 { return; }
        let views = match self.drawn {
            [true, true] => "Scene + Game",
            [true, false] => "Scene",
            [false, true] => "Game",
            _ => return,
        };
        let dispatches = self.mirror.total_dispatches();
        let counters = self.mirror.telemetry().and_then(|(_, stats)| stats).map_or_else(
            || "counts pending".into(),
            |(frame, alive, quads)| format!("F{frame} · {alive} alive · {quads} quads"),
        );
        state.particle_inspector.gpu_preview.status = if count == 1 {
            format!("GPU Compute · {views} · {dispatches} dispatches · {counters}")
        } else {
            format!("GPU Compute · {count} emitters · {views} · {dispatches} dispatches · {counters}")
        };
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
