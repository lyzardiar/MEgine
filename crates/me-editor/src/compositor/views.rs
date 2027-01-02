//! Viewport scene preparation and headless Game capture helpers for `EditorCompositor`.

use super::{
    CanvasPreview, CanvasResources, EditorCompositor, ExtractedScene, GameParticleCameraStats3D,
    PaintOutput, project_maps,
};
use me_ecs::bevy_ecs::system::SystemState;
use std::sync::Arc;

fn step_reflection_probes(
    world: &mut me_ecs::World,
    renderer: &mut me_render::SceneRenderer,
    scene: Option<&ExtractedScene>,
    game: Option<&ExtractedScene>,
) {
    if let Some(mut pending) = world.get_resource_mut::<me_scene::PendingReflectionProbeRenders>() {
        for entity in pending.take() {
            renderer.request_reflection_probe_render(entity);
        }
    }
    if let Some(extracted) = scene.or(game) {
        renderer.step_realtime_reflection_probes(extracted);
    }
}

impl EditorCompositor {
    fn prepare_virtual_camera_preview(&mut self, app: &me_app::App, state: &crate::state::EditorState, paint: &PaintOutput) {
        self.virtual_camera_preview = paint.viewports.iter().find(|slot| slot.view_id == crate::inspector_virtual_camera_2d::VIEW_ID)
            .and_then(|slot| crate::inspector_virtual_camera_2d::preview_view(app, state).and_then(|(base, [x, y, half])| {
                let mut scene = app.world.get_resource::<ExtractedScene>()?.clone();
                let mut camera = *app.world.get::<me_render::Camera3D>(base)?;
                let mut pose = me_base::Affine3A::from_mat4(app.world.get::<me_ecs::WorldTransform>(base)?.to_mat4());
                pose.translation.x = x as f32;
                pose.translation.y = y as f32;
                camera.orthographic_size = half as f32;
                camera.pixel_perfect_2d = None;
                scene.camera = me_render::ExtractedCamera::from_component(&camera, &me_ecs::WorldTransform::from_affine(pose), slot.rect.width / slot.rect.height.max(1.0), None);
                Some(scene)
            }));
    }

    pub(crate) fn prepare_color_wheel(&mut self, app: &me_app::App, state: &crate::state::EditorState, paint: &PaintOutput) {
        if paint.viewports.iter().any(|s| crate::color_picker::gpu::slot(s.view_id)) {
            let wheel = self.color_wheel.get_or_insert_with(|| crate::color_picker::gpu::Painter::new(&self.gpu, self.output_format));
            if let Some((color, hsv)) = state.external_projects.color_wheel() {
                wheel.color = color;
                wheel.hsv = hsv;
                wheel.hsv_tracks = false;
                return;
            }
            wheel.color = crate::color_picker::wheel::gpu_display_color(app, state);
            wheel.hsv = state.color_wheel.hsv(wheel.color);
            wheel.hsv_tracks = state.color_wheel.hsv_tracks();
        }
    }

    pub(crate) fn prepare_views(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, paint: &PaintOutput) -> (crate::ViewportSceneSlot, crate::ViewportSceneSlot, crate::ViewportSceneSlot) {
        state.sync_environment_hdr(&mut self.scene_renderer);
        state.sync_reflection_probe(app, &mut self.scene_renderer);
        state.sync_lightmap_gi(app, &mut self.scene_renderer);
        self.project_thumbnails.revision = state.asset_index_revision;
        self.project_thumbnails.set_project_root(&state.project_root);
        self.project_thumbnails.set_disk_cache(state.asset_refresh.native);
        self.project_thumbnails.anticipate(state);
        self.surface_preview.prepare(&self.gpu, state, self.output_format);
        self.prepare_color_wheel(app, state, paint);
        self.prepare_virtual_camera_preview(app, state, paint);
        state.sync_lod_scene_preview(app);
        use crate::profiler_cpu::{Scope, measure};
        let skin_changed = measure(Scope::ModelSync, || state.sync_skinning_3d(app, Some(&mut self.scene_renderer)));
        let textures_changed = measure(Scope::TextureSync, || state.sync_project_textures_with(app, &mut self.scene_renderer, |map, source| !project_maps::owns(map, source)));
        if skin_changed || textures_changed { app.tick_edit_only(); }
        measure(Scope::ProjectMaps, || self.project_maps.sync(&mut app.world, state, &mut self.scene_renderer, false));
        measure(Scope::Navigation, || {
            if !state.is_playing { me_scene::refresh_navmesh_editor_3d(&mut app.world, &state.project_root, |id| self.scene_renderer.cpu_mesh(id)); }
            crate::nav_actions::refresh_estimates(app, state, &self.scene_renderer);
        });
        if paint.viewports.iter().any(|slot| slot.view_id == 1) { crate::inspector_skinned_3d::sync_preview(state, &mut self.scene_renderer); }
        self.scene_lighting_preview = crate::lighting_2d_panel::preview(state);
        let masks = crate::canvas_preview::SpriteMaskAuthoringSamples::references(app, state);
        let preview = crate::timeline_2d_actions::render_app(state, app, &mut self.animation_preview);
        self.animation_preview_active = preview;
        if !preview { self.sync_gpu_particles_3d(app, state); }
        let presented = if preview { self.animation_preview.as_mut().unwrap() } else { &mut *app };
        if preview { self.preview_maps.sync(&mut presented.world, state, &mut self.scene_renderer, false); }
        self.canvas_atlas.begin_frame();
        let resources = CanvasResources { gpu: &self.gpu, renderer: &mut self.scene_renderer, atlas: &mut self.canvas_atlas, text: &mut self.text_engine };
        let mut views = Self::prepare_viewports_inner(&mut self.canvas, resources, presented, state, paint, masks, self.gpu_particles_3d.as_mut().filter(|_| !preview));
        step_reflection_probes(
            &mut app.world,
            &mut self.scene_renderer,
            views.0.as_ref().map(|(s, _, _)| s),
            views.2.as_ref().map(|(s, _, _)| s),
        );
        if !preview {
            self.attach_particle_gpu_preview(app, state, &mut views.0, &mut views.2);
        }
        self.canvas.prepare_swap_thumbnails(app, state, paint);
        views
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn resolved_sprite(&self, reference: &me_render::sprite_assets::SpriteReference) -> Option<me_render::sprite_assets::LoadedSprite> {
        self.canvas.resolved_sprite(reference)
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn sprite_atlas_binding(&self, reference: &me_render::sprite_assets::SpriteReference) -> Option<&me_render::sprite_assets::SpriteAtlasBinding> {
        self.canvas.sprite_atlas_binding(reference)
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn prepare_capture_maps(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState) {
        self.project_maps.sync(&mut app.world, state, &mut self.scene_renderer, true);
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn prepare_viewports(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, paint: &PaintOutput) -> (crate::ViewportSceneSlot, crate::ViewportSceneSlot, crate::ViewportSceneSlot) {
        state.sync_environment_hdr(&mut self.scene_renderer);
        state.sync_reflection_probe(app, &mut self.scene_renderer);
        state.sync_lightmap_gi(app, &mut self.scene_renderer);
        self.prepare_capture_maps(app, state);
        self.project_thumbnails.revision = state.asset_index_revision;
        self.project_thumbnails.set_project_root(&state.project_root);
        self.project_thumbnails.set_disk_cache(state.asset_refresh.native);
        self.project_thumbnails.anticipate(state);
        self.surface_preview.prepare(&self.gpu, state, self.output_format);
        self.prepare_color_wheel(app, state, paint);
        self.canvas.sync_adaptive_inspector(app, state, &mut self.scene_renderer);
        self.prepare_virtual_camera_preview(app, state, paint);
        state.sync_lod_scene_preview(app);
        self.scene_lighting_preview = crate::lighting_2d_panel::preview(state);
        let masks = crate::canvas_preview::SpriteMaskAuthoringSamples::references(app, state);
        self.sync_gpu_particles_3d(app, state);
        self.canvas_atlas.begin_frame();
        let resources = CanvasResources { gpu: &self.gpu, renderer: &mut self.scene_renderer, atlas: &mut self.canvas_atlas, text: &mut self.text_engine };
        let mut views = Self::prepare_viewports_inner(&mut self.canvas, resources, app, state, paint, masks, self.gpu_particles_3d.as_mut());
        step_reflection_probes(
            &mut app.world,
            &mut self.scene_renderer,
            views.0.as_ref().map(|(s, _, _)| s),
            views.2.as_ref().map(|(s, _, _)| s),
        );
        self.attach_particle_gpu_preview(app, state, &mut views.0, &mut views.2);
        views
    }

    fn sync_gpu_particles_3d(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState) {
        if !state.is_playing || !app.world.contains_resource::<me_vfx::ParticleRuntime3D>() {
            if self.gpu_particles_3d.as_ref().is_some_and(|rt| rt.has_active_emitters()) {
                self.gpu_particles_3d.as_mut().unwrap().reset(self.gpu_generation);
            }
            if let Some(entity) = state.inspected_entity().filter(|&e| app.world.get::<me_vfx::ParticleSystem3D>(e).is_some()) {
                let config = app.world.get::<me_vfx::ParticleSystem3D>(entity).unwrap();
                let modules = app.world.get::<me_vfx::ParticleModules3D>(entity);
                let support = me_gpu::particle_compute::ParticleGpuSupport::probe(&self.gpu, &Default::default());
                let fallback = support.fallback.map(|fb| support.detail.as_deref().map_or_else(|| format!("{fb:?}"), |d| format!("{fb:?}: {d}")));
                let decision = me_vfx::select_backend_3d(config, modules, support.fallback.is_none(), cfg!(target_arch = "wasm32"), fallback.as_deref());
                state.particle_3d_inspector.backend_status = match (decision.active, decision.fallback_reason) {
                    (me_vfx::ParticleActiveBackend3D::Gpu, _) => "GPU Compute · ready".into(),
                    (me_vfx::ParticleActiveBackend3D::Cpu, Some(reason)) => format!("CPU · {reason}"),
                    (me_vfx::ParticleActiveBackend3D::Cpu, None) => "CPU".into(),
                };
            }
            return;
        }
        let mut emitters = app.world.query::<(me_ecs::Entity, &me_vfx::ParticleSystem3D, Option<&me_vfx::ParticleModules3D>, Option<&me_ecs::HierarchyOrder>, Option<&me_ecs::WorldTransform>)>();
        if emitters.iter(&app.world).next().is_none() {
            if let Some(gpu_rt) = self.gpu_particles_3d.as_mut().filter(|rt| rt.has_active_emitters()) {
                gpu_rt.reset(self.gpu_generation);
            }
            return;
        }
        let mut hierarchy = SystemState::<me_ecs::SceneHierarchy>::new(&mut app.world);
        let hierarchy = hierarchy.get(&app.world).expect("SceneHierarchy only reads optional components");
        let inputs: Vec<_> = emitters.iter(&app.world).map(|(entity, config, modules, order, transform)| (
            entity.to_bits(),
            order.map_or(u32::MAX, |o| o.0),
            hierarchy.is_active(entity),
            config.clone(),
            modules.cloned(),
            transform.map_or(me_base::Mat4::ZERO, me_ecs::WorldTransform::to_mat4),
        )).collect();
        let gpu_rt = self.gpu_particles_3d.get_or_insert_with(|| {
            me_render::particle_3d_frame::GpuParticleRuntime3D::new(Arc::clone(&self.gpu), self.gpu_generation, Default::default())
        });
        let renderer = &mut self.scene_renderer;
        let canvas = &mut self.canvas;
        let mut owned_changed = false;
        let res = app.world.resource_scope(|_, mut runtime: me_ecs::Mut<me_vfx::ParticleRuntime3D>| {
            let refs: Vec<_> = inputs.iter().map(|(key, order, active, config, modules, world)| {
                me_render::particle_3d_frame::EmitterSyncInput3D {
                    key: *key, hierarchy_order: *order, hierarchy_active: *active,
                    config, modules: modules.as_ref(), world_transform: *world,
                }
            }).collect();
            gpu_rt.sync_and_step(&self.gpu, &mut runtime, &refs, |reference| {
                canvas.resolve_sprite_for_particle_3d(state, renderer, reference)
            })
        });
        match res {
            Ok(changed) => owned_changed = changed,
            Err(err) => tracing::warn!(%err, "3D GPU particle sync failed"),
        }
        if owned_changed {
            me_vfx::sync_particle_simulation_3d(&mut app.world);
        }
        if let Some(entity) = state.inspected_entity() {
            state.particle_3d_inspector.backend_status = gpu_rt.status_text(entity.to_bits());
        }
    }

    fn attach_particle_gpu_preview(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, scene: &mut crate::ViewportSceneSlot, game: &mut crate::ViewportSceneSlot) {
        let game_single = self.canvas.game_screen.as_ref().is_none_or(|screen| screen.plan.mode() == me_render::CameraStackMode2D::Single);
        self.particle_gpu_preview.prepare(&self.gpu, self.gpu_generation, &mut self.scene_renderer, app, state,
            [scene, game], game_single, self.lod_draws.is_some());
    }

    fn prepare_viewports_inner(canvas: &mut CanvasPreview, resources: CanvasResources<'_>, app: &mut me_app::App, state: &mut crate::state::EditorState, paint: &PaintOutput,
        masks: Vec<me_render::sprite_assets::SpriteReference>, gpu_rt: Option<&mut me_render::particle_3d_frame::GpuParticleRuntime3D>) -> (crate::ViewportSceneSlot, crate::ViewportSceneSlot, crate::ViewportSceneSlot)
    {
        let metrics = crate::game_input::game_viewport_metrics(&app.world);
        let device_limit = resources.gpu.device.limits().max_texture_dimension_2d;
        if metrics.texture_limit > device_limit {
            app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: device_limit, ..metrics });
        }
        let particles = canvas.prepare_game_particles_3d(app, state, resources.renderer, paint);
        let gpu_rt = gpu_rt.filter(|rt| state.is_playing && rt.has_active_emitters() && paint.viewports.iter().any(|slot| slot.view_id == 2));
        let set_frame = |app: &mut me_app::App, frame: me_render::particle_3d_frame::ParticleDrawFrame3D| {
            if frame.is_empty() { app.world.remove_resource::<crate::game_input::GameParticleDrawFrame3D>(); }
            else { app.world.insert_resource(crate::game_input::GameParticleDrawFrame3D(frame)); }
        };
        set_frame(app, if gpu_rt.is_some() { particles.clone().with_pending_gpu_draws() } else { particles.clone() });
        use crate::profiler_cpu::{Scope, measure};
        let (mut scene, mesh, mut game) = measure(Scope::CollectViews, || crate::collect_active_views(app, state, paint));
        if let Some(rt) = gpu_rt {
            let frame = if let Some((view, w, h)) = game.as_mut() {
                let draws = view.active_camera.and_then(|_| resources.renderer.frame_camera(view, [*w, *h]))
                    .map(|cam| rt.build_draws(resources.gpu, cam.view, cam.view_proj)).unwrap_or_default();
                view.particle_draws_3d = std::mem::take(&mut view.particle_draws_3d).with_gpu_draws(draws);
                view.particle_draws_3d.clone()
            } else { particles.clone() };
            set_frame(app, frame);
        }
        measure(Scope::CanvasPrepare, || canvas.prepare(app, state, paint, [Some(&mut scene), Some(&mut game)], resources, masks, particles));
        crate::lighting_2d_geometry::sync_textures(state, &mut app.world, canvas);
        (scene, mesh, game)
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn capture_game(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, slot: me_ui::UiRect) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        self.capture_game_with_particles(app, state, slot).map(|(image, _)| image)
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn capture_game_with_particles(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, slot: me_ui::UiRect)
        -> Result<(image::RgbaImage, Vec<me_render::particle_2d_frame::ParticleEmitterDrawStats2D>), Box<dyn std::error::Error>>
    {
        let (scene, w, h) = self.prepare_game_capture(app, state, slot).ok_or("Game viewport unavailable")?;
        let image = self.capture_prepared_game(&scene, w, h)?;
        Ok((image, scene.particle_draws_2d.stats().to_vec()))
    }

    /// Capture the production Game packet and report submissions using the same planned cameras.
    #[allow(dead_code)] // Used by the Editor 3D particle verification entry point.
    pub(crate) fn capture_game_with_particles_3d(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, slot: me_ui::UiRect)
        -> Result<(image::RgbaImage, Vec<GameParticleCameraStats3D>), Box<dyn std::error::Error>>
    {
        let (scene, w, h) = self.prepare_game_capture(app, state, slot).ok_or("Game viewport unavailable")?;
        let draws = scene.particle_draws_3d.gpu_draws();
        let gpu_quads = if draws.is_empty() { 0 } else {
            let stats = self.gpu_particles_3d.as_mut().ok_or("Missing GPU particle runtime")?.read_stats_exact()?;
            draws.iter().filter_map(|draw| stats.get(&draw.key)).map(|counts| counts.quads as usize).sum::<usize>()
        };
        let row = |entity, frame: Option<me_render::FrameCamera>| GameParticleCameraStats3D {
            entity, submitted_quads: frame.map_or(0, |camera| scene.particle_draws_3d.submitted_quads_for_frame(&camera) + gpu_quads),
        };
        let cameras = if let Some(screen) = &self.canvas.game_screen {
            screen.plan.members().iter().filter_map(|member| Some(row(member.entity()?, member.frame))).collect()
        } else {
            scene.active_camera.into_iter().map(|entity| row(entity, self.scene_renderer.frame_camera(&scene, [w, h]))).collect()
        };
        Ok((self.capture_prepared_game(&scene, w, h)?, cameras))
    }

    pub(crate) fn capture_prepared_game(&mut self, scene: &me_render::ExtractedScene, w: u32, h: u32) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        self.capture_prepared_game_with_stats(scene, w, h).map(|(image, _)| image)
    }

    pub(crate) fn capture_prepared_game_with_stats(&mut self, scene: &me_render::ExtractedScene, w: u32, h: u32)
        -> Result<(image::RgbaImage, me_render::Frame2dStats), Box<dyn std::error::Error>>
    {
        let canvas = me_render::CanvasDraw { primitives: self.canvas.primitives(2), glyph_atlas: Some(&self.canvas_atlas) };
        let (pixels, stats) = if let Some(screen) = &self.canvas.game_screen {
            screen.with_draws(scene, canvas.primitives, &self.canvas.game_spans, canvas.glyph_atlas, |input| self.scene_renderer.render_headless_camera_stack_2d(input))?
        } else { self.scene_renderer.render_headless_capture_with_draws(scene, w, h, canvas)? };
        let image = image::RgbaImage::from_raw(w, h, pixels).ok_or("Invalid Game readback size")?;
        Ok((image, stats.frame_2d))
    }

    pub(crate) fn prepare_game_capture(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, slot: me_ui::UiRect) -> crate::ViewportSceneSlot {
        let mut paint = PaintOutput::default();
        paint.viewports.push(me_ui::paint::ViewportSlotRect { view_id: 2, rect: slot });
        self.prepare_views(app, state, &paint).2
    }
}
