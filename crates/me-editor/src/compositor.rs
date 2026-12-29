//! Zero-copy multi-viewport GPU compositor:
//! - Simultaneous `Scene` (`view_id: 0`), `Preview` (`view_id: 1`), `Game` (`view_id: 2`), and extra views
//! - Per-viewport `Depth32Float` attachment so `Scene` world grid & real-AABB selection lines are hardware depth-tested
//! - Dynamic per-slot `ViewportBlitRenderer` pool (zero uniform aliasing across N viewports in one encoder)
//! - Three-tier UI compositing: Base UI -> 3D Viewports -> Floating HUD/Dock Overlays -> Topmost Cascading Popups/Modals.

use me_ecs::bevy_ecs;
use me_gpu::{
    wgpu, BlitParams, GlyphAtlas, GpuDevice, SdfUiRenderer, UiTextRenderer, ViewportBlitRenderer,
};
use me_render::{EditorOverlayRenderer, ExtractedScene, Frame2dStats, FrameDebugTarget, OverlayDrawDesc, SceneRenderer, lod_draw_evidence::LodFrameDrawEvidence};
use me_ui::{PaintOutput, TextEngine, UiPainter, UiTree};
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};
use me_render::gpu_profiler::LiveGpuTimingSink;
pub(crate) use frame_debugger_view::scissor;
use crate::canvas_preview::{CanvasPreview, CanvasResources};
use crate::project_panel::thumbnails;
use crate::lod_viewport::{self, LOD_VIEW_IDS, LodHudContext, LodHudPaint, LodViewportPlans};
use crate::tool_state::frame_debugger_actions::{Capture, PREVIEW_VIEW_ID};
#[path = "frame_debugger_view.rs"]
mod frame_debugger_view;
mod project_maps;
mod dock_outputs;
mod inspector_preview;
#[path = "frame_debugger_capture.rs"]
mod frame_debugger_capture;
#[cfg(test)]
mod particles_3d_tests;
#[cfg(test)]
mod grid_tests;
#[cfg(test)]
mod simultaneous_views;
#[cfg(test)]
mod project_probe;
use frame_debugger_view::{DebugBlit, DebugBlitters};
pub(crate) use frame_debugger_view::viewport_overlay;

pub struct ViewportRenderTarget {
    pub view_id: u32,
    pub width: u32,
    pub height: u32,
    pub _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub _depth_texture: wgpu::Texture,
    pub depth_view: wgpu::TextureView,
}

pub type ViewportOverlayConfig = OverlayDrawDesc;

/// Submission counts from the last rendered Game viewport. Other viewports do not contribute.
#[derive(me_ecs::Resource, Default)]
pub(crate) struct GameFrameStats(pub(crate) Option<Frame2dStats>, pub(crate) Option<[u32; 2]>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GameParticleCameraStats3D {
    pub(crate) entity: me_ecs::Entity,
    pub(crate) submitted_quads: usize,
}

pub struct EditorCompositor {
    gpu: Arc<GpuDevice>,
    gpu_generation: u64,
    dock_outputs: Vec<(me_ui::UiRect, wgpu::TextureView)>,
    skip_primary: bool,
    pub output_format: wgpu::TextureFormat,
    pub scene_renderer: SceneRenderer,
    pub overlay_renderer: EditorOverlayRenderer,
    pub ui_renderer: SdfUiRenderer,
    pub overlay_ui_renderer: SdfUiRenderer,
    pub popup_ui_renderer: SdfUiRenderer,
    pub text_renderer: UiTextRenderer,
    pub overlay_text_renderer: UiTextRenderer,
    pub popup_text_renderer: UiTextRenderer,
    blitters: Vec<(u32, ViewportBlitRenderer)>,
    project_thumbnails: thumbnails::Renderer,
    project_maps: project_maps::ProjectMaps,
    preview_maps: project_maps::ProjectMaps,
    surface_preview: crate::surface_preview::Renderer,
    external_frame: Option<(Arc<image::RgbaImage>, wgpu::TextureView)>,
    color_wheel: Option<crate::color_picker::gpu::Painter>,
    pixel_game_blitter: Option<ViewportBlitRenderer>,
    pub glyph_atlas: GlyphAtlas,
    pub(crate) canvas_atlas: GlyphAtlas,
    font_specimen: Option<crate::font_importer::painter::SpecimenPainter>,
    pub text_engine: TextEngine,
    paint_buf: PaintOutput,
    viewports: Vec<ViewportRenderTarget>,
    inspector_preview: Option<inspector_preview::Key>,
    pub(crate) lod_draws: Option<Vec<LodFrameDrawEvidence>>,
    pub(crate) lod_hud_paint: Option<Vec<LodHudPaint>>,
    pub(crate) canvas: CanvasPreview,
    scene_lighting_preview: me_render::Lighting2DPreview,
    pub(crate) lighting_stats: crate::lighting_2d_panel::PreviewStats,
    pub(crate) skin_telemetry: std::collections::HashMap<me_ecs::Entity, me_render::SkinInstanceTelemetry>,
    frame_debug_capture: Capture,
    frame_debug_blitters: Option<DebugBlitters>,
    animation_preview: Option<me_app::App>,
    animation_preview_active: bool,
    virtual_camera_preview: Option<ExtractedScene>,
    particle_gpu_preview: crate::particle_gpu_preview::Preview,
}

impl EditorCompositor {
    pub fn new(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat) -> Self {
        Self::with_initial_material_plan(gpu, output_format, None)
    }

    pub(crate) fn with_initial_material_plan(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat, plan: Option<me_render::textures::MaterialTexturePlan>) -> Self {
        static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);
        let mut timer = crate::project_startup::LoadTimer::start();
        let mut scene_renderer = SceneRenderer::with_project_startup(Arc::clone(&gpu), output_format, plan);
        scene_renderer.enable_viewport_attachment_reuse();
        timer.mark("scene_renderer");
        let overlay_renderer = EditorOverlayRenderer::new(&gpu, output_format);
        let ui_renderer = SdfUiRenderer::new(&gpu, output_format, 8192);
        let overlay_ui_renderer = ui_renderer.clone_shared(&gpu);
        let popup_ui_renderer = ui_renderer.clone_shared(&gpu);
        let text_renderer = UiTextRenderer::new(&gpu, output_format, 16_384);
        let overlay_text_renderer = text_renderer.clone_shared(&gpu);
        let popup_text_renderer = text_renderer.clone_shared(&gpu);
        let primary_blitter = ViewportBlitRenderer::new(&gpu, output_format);
        let blit_1 = primary_blitter.clone_shared(&gpu);
        let blit_2 = primary_blitter.clone_shared(&gpu);
        let blitters = vec![(0, primary_blitter), (1, blit_1), (2, blit_2)];
        let glyph_atlas = GlyphAtlas::new(&gpu, 2048);
        let canvas_atlas = GlyphAtlas::new(&gpu, 2048);
        timer.mark("editor_renderers");
        let text_engine = TextEngine::new();
        timer.mark("text_engine");
        Self {
            gpu,
            dock_outputs: Vec::new(),
            skip_primary: false,
            gpu_generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            output_format,
            scene_renderer,
            overlay_renderer,
            ui_renderer,
            overlay_ui_renderer,
            popup_ui_renderer,
            text_renderer,
            overlay_text_renderer,
            popup_text_renderer,
            blitters,
            project_thumbnails: Default::default(),
            project_maps: Default::default(),
            preview_maps: Default::default(),
            surface_preview: Default::default(),
            external_frame: None,
            color_wheel: None,
            pixel_game_blitter: None,
            glyph_atlas, canvas_atlas, font_specimen: None,
            text_engine,
            paint_buf: PaintOutput::default(),
            viewports: Vec::new(),
            inspector_preview: None,
            lod_draws: None,
            lod_hud_paint: None,
            canvas: CanvasPreview::default(),
            scene_lighting_preview: Default::default(),
            lighting_stats: Default::default(),
            skin_telemetry: Default::default(),
            frame_debug_capture: frame_debugger_capture::capture,
            frame_debug_blitters: None,
            animation_preview: None, animation_preview_active: false, virtual_camera_preview: None, particle_gpu_preview: Default::default(),
        }
    }

    pub(crate) fn set_map_wake(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        let wake: project_maps::Wake = Arc::new(wake);
        self.project_maps.set_wake(wake.clone());
        self.preview_maps.set_wake(wake);
    }

    pub(crate) fn publish_canvas_fonts(&mut self, app: &mut me_app::App, index: Arc<me_asset::FontAssetIndex>, settings: me_project::ProjectFontSettings) {
        use me_ui_bridge::CanvasFontAssets;
        if let Some(mut assets) = app.world.get_resource_mut::<CanvasFontAssets>() {
            assets.publish(index, settings, &self.gpu, &mut self.canvas_atlas);
        } else {
            app.world.insert_resource(CanvasFontAssets::new(index, settings, &self.gpu, &mut self.canvas_atlas));
        }
    }

    pub(crate) fn prepare_font_specimen(&mut self, state: &mut crate::state::EditorState, tree: &UiTree) {
        let Some(request) = crate::font_importer::sample_request(state, tree) else {
            if let Some(preview) = &mut self.font_specimen { preview.quads.clear(); }
            return;
        };
        let preview = self.font_specimen.get_or_insert_with(|| crate::font_importer::painter::SpecimenPainter::new(&self.gpu, self.output_format));
        let metrics = preview.prepare(&self.gpu, request);
        state.font_import.rendered_metrics = metrics;
    }

    pub(crate) fn recycle_paint(&mut self, mut paint: PaintOutput) {
        paint.clear();
        self.paint_buf = paint;
    }

    pub(crate) fn collect_ui_paint_into(&mut self, tree: &UiTree, out: &mut PaintOutput) {
        use crate::profiler_cpu::{Scope, measure, scope};
        let _profile = scope(Scope::Paint);
        measure(Scope::WidgetPaint, || UiPainter::collect_with_text_into(tree, &self.gpu, &mut self.glyph_atlas, &mut self.text_engine, out));
        measure(Scope::ThumbnailCollect, || self.project_thumbnails.collect(tree, out));
        measure(Scope::SurfaceCollect, || self.surface_preview.collect(tree, out));
    }

    pub fn collect_ui_paint(&mut self, tree: &UiTree) -> PaintOutput {
        let mut paint = std::mem::take(&mut self.paint_buf);
        self.collect_ui_paint_into(tree, &mut paint);
        paint
    }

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
            wheel.color = crate::color_picker::current_color(app, state);
            wheel.hsv = state.color_wheel.hsv(wheel.color);
            wheel.hsv_tracks = state.color_wheel.hsv_tracks();
        }
    }

    pub(crate) fn prepare_views(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, paint: &PaintOutput) -> (crate::ViewportSceneSlot, crate::ViewportSceneSlot, crate::ViewportSceneSlot) {
        state.sync_environment_hdr(&mut self.scene_renderer);
        state.sync_reflection_probe(app, &mut self.scene_renderer);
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
        let presented = if preview { self.animation_preview.as_mut().unwrap() } else { &mut *app };
        if preview { self.preview_maps.sync(&mut presented.world, state, &mut self.scene_renderer, false); }
        let resources = CanvasResources { gpu: &self.gpu, renderer: &mut self.scene_renderer, atlas: &mut self.canvas_atlas, text: &mut self.text_engine };
        let mut views = Self::prepare_viewports_inner(&mut self.canvas, resources, presented, state, paint, masks);
        if !preview { self.attach_particle_gpu_preview(app, state, &mut views.0, &mut views.2); }
        self.canvas.prepare_swap_thumbnails(app, state, paint);
        views
    }

    pub(crate) fn resolved_sprite(&self, reference: &me_render::sprite_assets::SpriteReference) -> Option<me_render::sprite_assets::LoadedSprite> {
        self.canvas.resolved_sprite(reference)
    }

    pub(crate) fn sprite_atlas_binding(&self, reference: &me_render::sprite_assets::SpriteReference) -> Option<&me_render::sprite_assets::SpriteAtlasBinding> {
        self.canvas.sprite_atlas_binding(reference)
    }

    pub(crate) fn prepare_capture_maps(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState) {
        self.project_maps.sync(&mut app.world, state, &mut self.scene_renderer, true);
    }

    pub(crate) fn prepare_viewports(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, paint: &PaintOutput) -> (crate::ViewportSceneSlot, crate::ViewportSceneSlot, crate::ViewportSceneSlot) {
        state.sync_environment_hdr(&mut self.scene_renderer);
        state.sync_reflection_probe(app, &mut self.scene_renderer);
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
        let resources = CanvasResources { gpu: &self.gpu, renderer: &mut self.scene_renderer, atlas: &mut self.canvas_atlas, text: &mut self.text_engine };
        let mut views = Self::prepare_viewports_inner(&mut self.canvas, resources, app, state, paint, masks);
        self.attach_particle_gpu_preview(app, state, &mut views.0, &mut views.2);
        views
    }

    fn attach_particle_gpu_preview(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, scene: &mut crate::ViewportSceneSlot, game: &mut crate::ViewportSceneSlot) {
        let game_single = self.canvas.game_screen.as_ref().is_none_or(|screen| screen.plan.mode() == me_render::CameraStackMode2D::Single);
        self.particle_gpu_preview.prepare(&self.gpu, self.gpu_generation, &mut self.scene_renderer, app, state,
            [scene, game], game_single, self.lod_draws.is_some());
    }

    fn prepare_viewports_inner(canvas: &mut CanvasPreview, resources: CanvasResources<'_>, app: &mut me_app::App, state: &mut crate::state::EditorState, paint: &PaintOutput,
        masks: Vec<me_render::sprite_assets::SpriteReference>) -> (crate::ViewportSceneSlot, crate::ViewportSceneSlot, crate::ViewportSceneSlot)
    {
        let metrics = crate::game_input::game_viewport_metrics(&app.world);
        let device_limit = resources.gpu.device.limits().max_texture_dimension_2d;
        if metrics.texture_limit > device_limit {
            app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: device_limit, ..metrics });
        }
        let particles = canvas.prepare_game_particles_3d(app, state, resources.renderer, paint);
        if !particles.is_empty() {
            app.world.insert_resource(crate::game_input::GameParticleDrawFrame3D(particles.clone()));
        } else { app.world.remove_resource::<crate::game_input::GameParticleDrawFrame3D>(); }
        use crate::profiler_cpu::{Scope, measure};
        let (mut scene, mesh, mut game) = measure(Scope::CollectViews, || crate::collect_active_views(app, state, paint));
        measure(Scope::CanvasPrepare, || canvas.prepare(app, state, paint, [Some(&mut scene), Some(&mut game)], resources, masks, particles));
        crate::lighting_2d_geometry::sync_textures(state, &mut app.world, canvas);
        (scene, mesh, game)
    }

    pub(crate) fn capture_game(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, slot: me_ui::UiRect) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        self.capture_game_with_particles(app, state, slot).map(|(image, _)| image)
    }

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
        let row = |entity, frame: Option<me_render::FrameCamera>| GameParticleCameraStats3D {
            entity, submitted_quads: frame.map_or(0, |camera| scene.particle_draws_3d.submitted_quads_for_frame(&camera)),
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

    fn ensure_blitter(&mut self, view_id: u32) {
        if !self.blitters.iter().any(|(id, _)| *id == view_id) {
            let blitter = match self.blitters.first() {
                Some((_, shared)) => shared.clone_shared(&self.gpu),
                None => ViewportBlitRenderer::new(&self.gpu, self.output_format),
            };
            self.blitters.push((view_id, blitter));
        }
    }

    pub(crate) fn game_frame_stats(&self, frame: Option<Frame2dStats>) -> GameFrameStats {
        let size = frame.and_then(|_| self.viewports.iter().find(|target| target.view_id == 2)
            .map(|target| [target.width, target.height]));
        GameFrameStats(frame, size)
    }

    pub fn ensure_viewport(&mut self, view_id: u32, width: u32, height: u32) -> &ViewportRenderTarget {
        // The caller can render into the returned attachment.
        if view_id == 1 { self.inspector_preview = None; }
        self.ensure_viewport_size(view_id, width.max(64), height.max(64))
    }

    pub(crate) fn viewport_color(&self, view_id: u32) -> Option<&wgpu::TextureView> {
        self.viewports.iter().find(|target| target.view_id == view_id).map(|target| &target.view)
    }

    fn ensure_viewport_size(&mut self, view_id: u32, w: u32, h: u32) -> &ViewportRenderTarget {
        if let Some(idx) = self.viewports.iter().position(|v| v.view_id == view_id) {
            if self.viewports[idx].width == w && self.viewports[idx].height == h {
                return &self.viewports[idx];
            }
            if view_id == 1 { self.inspector_preview = None; }
            self.viewports[idx] = self.create_target(view_id, w, h);
            return &self.viewports[idx];
        }
        let target = self.create_target(view_id, w, h);
        self.viewports.push(target);
        self.viewports.last().unwrap()
    }

    fn viewport_target_size(&self, id: u32, scene: &ExtractedScene, size: [u32; 2]) -> [u32; 2] {
        if id == 2 && let Some(screen) = &self.canvas.game_screen { return screen.plan.target().size; }
        let limit = self.gpu.device.limits().max_texture_dimension_2d;
        if size.contains(&0) || id == 2 && scene.pixel_perfect_layout(size, limit).ok().flatten().is_some() { size }
        else { size.map(|axis| axis.max(64).min(limit)) }
    }

    pub(crate) fn plan_lod_views(&self, scenes: &[(u32, &ExtractedScene, u32, u32)], state: &mut crate::state::EditorState) -> LodViewportPlans {
        if state.tools.frame_dbg.session.as_ref().is_some_and(|session| !session.resources_valid(&self.scene_renderer)) {
            state.close_frame_debugger(Some("Render resources changed"));
        }
        LOD_VIEW_IDS.map(|id| {
            let &(_, scene, w, h) = scenes.iter().find(|(view, scene, _, _)| *view == id && !scene.lod_groups.is_empty())?;
            let size = self.viewport_target_size(id, scene, [w, h]);
            let preview = (id == 0).then(|| state.lod_preview_override()).flatten();
            if id == 2 && let Some(screen) = &self.canvas.game_screen {
                if screen.plan.mode() != me_render::CameraStackMode2D::Single { return None; }
                let member = &screen.plan.members()[0];
                if scene.active_camera != member.entity() || scene.camera != member.extracted_camera() {
                    let scene = ExtractedScene { active_camera: member.entity(), camera: member.extracted_camera(), ..scene.clone() };
                    return Some(self.scene_renderer.build_lod_view_plan(&scene, size, None));
                }
            }
            Some(self.scene_renderer.build_lod_view_plan(scene, size, preview))
        })
    }

    pub(crate) fn refresh_lod_inspector(&mut self, state: &mut crate::state::EditorState, plans: &LodViewportPlans,
        rebuild: impl FnOnce(&crate::state::EditorState) -> UiTree) -> Option<(UiTree, PaintOutput)> {
        if !state.publish_lod_views(plans) { return None; }
        let _profile = crate::profiler_cpu::scope(crate::profiler_cpu::Scope::LodRefresh);
        let tree = rebuild(state);
        let paint = self.collect_ui_paint(&tree);
        Some((tree, paint))
    }

    fn create_target(&self, view_id: u32, width: u32, height: u32) -> ViewportRenderTarget {
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-editor-viewport-rt"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.output_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let depth_texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-editor-viewport-depth"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let depth_view = depth_texture.create_view(&Default::default());
        ViewportRenderTarget {
            view_id,
            width,
            height,
            _texture: texture,
            view,
            _depth_texture: depth_texture,
            depth_view,
        }
    }

    pub fn render_frame(
        &mut self,
        scenes: &[(u32, &ExtractedScene, u32, u32)],
        overlay: ViewportOverlayConfig,
        game_gizmos: bool,
        paint: &PaintOutput,
        swapchain_view: &wgpu::TextureView,
        swapchain_size: [u32; 2],
    ) -> Option<Frame2dStats> {
        self.render_composite(scenes, overlay, game_gizmos, paint, swapchain_view, swapchain_size, None, &[None, None], None, (0, None), None)
    }

    pub(crate) fn set_external_frame(&mut self, pixels: Option<&Arc<image::RgbaImage>>) {
        let Some(pixels) = pixels else { self.external_frame = None; return; };
        if self.external_frame.as_ref().is_some_and(|(previous, _)| Arc::ptr_eq(previous, pixels)) { return; }
        let size = wgpu::Extent3d { width: pixels.width(), height: pixels.height(), depth_or_array_layers: 1 };
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("external-project-preview"), size, mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        });
        self.gpu.queue.write_texture(texture.as_image_copy(), pixels.as_raw(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * size.width), rows_per_image: Some(size.height) }, size);
        self.external_frame = Some((Arc::clone(pixels), texture.create_view(&Default::default())));
        self.ensure_blitter(crate::external_project_ui::VIEW_ID);
    }

    fn render_composite(
        &mut self, scenes: &[(u32, &ExtractedScene, u32, u32)], overlay: ViewportOverlayConfig,
        game_gizmos: bool, paint: &PaintOutput, swapchain_view: &wgpu::TextureView, swapchain_size: [u32; 2],
        debug: Option<DebugBlit<'_>>, lod_plans: &LodViewportPlans, lod_hud: Option<LodHudContext>, (profile_id, mut timing): (u32, Option<LiveGpuTimingSink<'_>>),
        inspector: Option<inspector_preview::Key>,
    ) -> Option<Frame2dStats> {
        me_base::profile_function!();
        // Profiling Scene or Game must not force a static Inspector submission:
        // it would evict the sampled scene's shadow history every frame.
        let mut inspector = inspector.filter(|_| debug.is_none() && !(profile_id == 1 && timing.is_some()));
        if inspector.is_none() { self.inspector_preview = None; }
        let mut overlay = overlay;
        overlay.show_gizmos &= !self.canvas.tile_brush_active;
        if self.canvas.tile_brush_active { overlay.gizmo_origin = None; }
        let texture_limit = self.gpu.device.limits().max_texture_dimension_2d;
        let mut pixel_game = false;
        let mut game_stats = None;
        self.lighting_stats = Default::default();
        self.skin_telemetry.clear();
        self.scene_renderer.prepare_viewport_shadows(scenes.iter().filter_map(|&(id, scene, w, h)| {
            (matches!(id, 0 | 2) && w > 0 && h > 0 && debug.as_ref().is_none_or(|d| d.target != id)).then_some(scene)
        }));
        for &(view_id, scene, w, h) in scenes {
            if w == 0 || h == 0 || debug.as_ref().is_some_and(|debug| debug.target == view_id) { continue; }
            self.ensure_blitter(view_id);
            let layout = if view_id == 2 { scene.pixel_perfect_layout([w, h], texture_limit).ok().flatten() } else { None };
            if layout.is_some() {
                self.pixel_game_blitter.get_or_insert_with(|| ViewportBlitRenderer::new_nearest(&self.gpu, self.output_format));
                pixel_game = true;
            }
            let [width, height] = self.viewport_target_size(view_id, scene, [w, h]);
            self.ensure_viewport_size(view_id, width, height);
            if let Some(rt) = self.viewports.iter().find(|v| v.view_id == view_id) {
                if view_id == 1 && inspector.is_some() && self.inspector_preview == inspector {
                    // Only skip the offscreen draw. Normal UI blitting below still
                    // samples this same persistent attachment at today's slot rect.
                    #[cfg(test)]
                    project_probe::inspector_reused([width, height]);
                    continue;
                }
                let target = me_render::FrameTarget { color: &rt.view, depth: Some(&rt.depth_view), size: [rt.width, rt.height], format: self.output_format };
                let lod = lod_viewport::view_index(view_id).and_then(|index| lod_plans[index].as_ref());
                let primitives = self.canvas.primitives(view_id);
                let atlas = if view_id == 0 { self.canvas.scene_glyph_atlas().unwrap_or(&self.canvas_atlas) }
                    else { &self.canvas_atlas };
                let canvas = me_render::CanvasDraw { primitives, glyph_atlas: (!primitives.is_empty()).then_some(atlas) };
                let preview = if view_id == 0 { self.scene_lighting_preview } else { me_render::Lighting2DPreview::Enabled };
                let mut sink = if view_id == profile_id { timing.take() } else { None };
                let trace = self.lod_draws.is_some() && matches!(view_id, 0 | 2);
                #[cfg(test)]
                let view_probe = project_probe::ViewRenderSample::begin(self.scene_renderer.probe_urp_allocations());
                let stats = if let Some(screen) = self.canvas.game_screen.as_ref().filter(|_| view_id == 2) {
                    match screen.with_draws(scene, primitives, &self.canvas.game_spans, canvas.glyph_atlas, |input| {
                        if let Some(draws) = self.lod_draws.as_mut() {
                            let (stats, evidence) = self.scene_renderer.render_camera_stack_2d_with_draw_evidence(input, target, lod)?;
                            draws.push(evidence);
                            Ok(stats)
                        } else if let Some(sink) = &mut sink { self.scene_renderer.render_camera_stack_2d_profiled(input, target, sink, lod) }
                        else if let Some(plan) = lod { self.scene_renderer.render_camera_stack_2d_with_lod_plan(input, target, plan) }
                        else { self.scene_renderer.render_camera_stack_2d(input, target) }
                    }) {
                        Ok(stats) => {
                            self.lighting_stats.multi_camera_game = stats.members.len() > 1;
                            stats.frame_2d()
                        }
                        Err(error) => { tracing::error!(%error, "Game camera stack presentation failed"); continue; }
                    }
                } else if trace {
                    let viewport = if view_id == 0 { FrameDebugTarget::SceneView } else { FrameDebugTarget::GameView };
                    let (stats, evidence) = self.scene_renderer.render_frame_with_draw_evidence(scene, target, canvas, viewport, preview, lod);
                    self.lod_draws.as_mut().unwrap().push(evidence);
                    stats
                } else if let Some(sink) = &mut sink {
                    self.scene_renderer.render_frame_profiled_lod(scene, target, canvas, preview, sink, lod)
                } else if let Some(plan) = lod {
                    self.scene_renderer.render_frame_with_draws_lod_plan(scene, target, canvas, preview, plan)
                } else { self.scene_renderer.render_frame_with_draws_lighting(scene, target, canvas, preview, None) };
                #[cfg(test)]
                if let Some(probe) = view_probe {
                    probe.record(view_id, [width, height], self.scene_renderer.probe_urp_allocations());
                }
                if sink.is_some() && let Some(geometry) = stats.geometry {
                    tracing::trace!(target: "me_editor::native_profiler", view_id, mesh_draws = geometry.mesh_draws,
                        shadow_draws = geometry.shadow_draws, reused_shadow_views = geometry.reused_shadow_views, "profiled viewport geometry");
                }
                if view_id == 1 {
                    self.inspector_preview = inspector.take().filter(|_| stats.geometry.is_some_and(|g| g.mesh_draws > 0));
                }
                if view_id == 0 || view_id == 2 {
                    for draw in scene.draws.iter().filter(|draw| draw.skin.is_some()) {
                        if let Some(telemetry) = self.scene_renderer.skin_instance_telemetry(draw.entity) {
                            self.skin_telemetry.entry(draw.entity).or_insert(telemetry);
                        }
                    }
                }
                self.lighting_stats.record(view_id, scene.active_camera.is_some(), stats.lighting);
                self.particle_gpu_preview.drawn(view_id, stats.gpu_particle_indirect);
                if view_id == 2 { game_stats = Some(stats); }
                if let Some((mut overlay, projection, depth)) = viewport_overlay(view_id, scene, [width, height], texture_limit, overlay.clone(), game_gizmos, lod, lod_hud) {
                    overlay.resolved_msaa_depth = stats.geometry.is_some_and(|geometry| geometry.resolved_msaa_depth);
                    let depth = depth.then_some(&rt.depth_view);
                    #[cfg(test)]
                    let _probe = project_probe::render_scope(project_probe::RenderStep::Overlay);
                    if let Some(sink) = &mut sink {
                        self.overlay_renderer.render_desc_with_debug(&self.gpu, &rt.view, depth, projection, overlay, profile_id, view_id, game_gizmos, sink);
                    } else {
                        self.overlay_renderer.render_desc_with_depth(&self.gpu, &rt.view, depth, projection, overlay);
                    }
                }
                if let Some(sink) = sink { sink.finish(&self.gpu); }
            }
        }
        drop(timing);
        let mut rendered = std::collections::HashSet::new();
        use crate::inspector_canvas_sprite_swap::{BUTTON_VIEW_ID, TOGGLE_VIEW_ID};
        for slot in paint.viewports.iter().filter(|slot| matches!(slot.view_id, crate::sprite_importer::VIEW_ID | crate::sprite_importer::EDITOR_VIEW_ID | crate::sprite_atlas_ui::ATLAS_VIEW_ID | crate::inspector_panel::tile_inspector_actions::preview::VIEW_ID | BUTTON_VIEW_ID | TOGGLE_VIEW_ID | crate::inspector_2d::sprite_browser::IMAGE_VIEW) || slot.view_id >= crate::timeline_2d_panel::FIRST_THUMBNAIL) {
            let id = slot.view_id;
            let size = [slot.rect.width.round().max(1.0) as u32, slot.rect.height.round().max(1.0) as u32];
            if !rendered.insert(id) { continue; }
            self.ensure_viewport_size(id, size[0], size[1]);
            let rt = self.viewports.iter().find(|target| target.view_id == id).unwrap();
            let mut scene = ExtractedScene::default();
            scene.camera.projection = me_render::CameraProjection::Orthographic;
            scene.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
            scene.camera.clear_color = [0.16, 0.17, 0.19, 1.0];
            let target = me_render::FrameTarget { color: &rt.view, depth: None, size, format: self.output_format };
            let scene = if id == crate::sprite_importer::VIEW_ID { self.canvas.importer_lit_scene().unwrap_or(&scene) } else { &scene };
            self.scene_renderer.render_frame(scene, target, me_render::CanvasOverlay { quads: self.canvas.quads(id), glyph_atlas: None });
        }
        if let Some(slot) = paint.viewports.iter().find(|slot| slot.view_id == crate::inspector_virtual_camera_2d::VIEW_ID)
            && self.virtual_camera_preview.is_some()
        {
            let size = [slot.rect.width.round().max(1.0) as u32, slot.rect.height.round().max(1.0) as u32];
            self.ensure_viewport_size(slot.view_id, size[0], size[1]);
            let rt = self.viewports.iter().find(|target| target.view_id == slot.view_id).unwrap();
            let target = me_render::FrameTarget { color: &rt.view, depth: Some(&rt.depth_view), size, format: self.output_format };
            if let Some(scene) = &self.virtual_camera_preview {
                self.scene_renderer.render_frame(scene, target, me_render::CanvasOverlay { quads: &[], glyph_atlas: None });
            }
        }
        for slot in &paint.viewports {
            if thumbnails::slot(slot.view_id) || crate::surface_preview::slot(slot.view_id) { continue; }
            if slot.view_id != PREVIEW_VIEW_ID && !crate::color_picker::gpu::slot(slot.view_id) && debug.as_ref().is_none_or(|debug| debug.target != slot.view_id) { self.ensure_blitter(slot.view_id); }
        }
        let outputs = std::mem::take(&mut self.dock_outputs);
        let primary = (!std::mem::take(&mut self.skip_primary)).then_some(swapchain_view);
        if primary.is_none() && outputs.is_empty() { return game_stats; }
        let hosts = dock_outputs::hosts(primary.map(|_| swapchain_size), &outputs);
        // A skipped primary can supply a placeholder view. Use the first actual
        // output for thumbnail capture-mode detection as well as UI submission.
        let first_view = primary.unwrap_or_else(|| &outputs[0].1);
        crate::profiler_cpu::measure(crate::profiler_cpu::Scope::ThumbnailPrepare, || {
            #[cfg(test)]
            let _probe = project_probe::render_scope(project_probe::RenderStep::Thumbnails);
            if hosts.is_empty() {
                self.project_thumbnails.prepare(&self.gpu, self.output_format, paint, swapchain_view, swapchain_size);
            } else {
                self.project_thumbnails.prepare_hosts(&self.gpu, self.output_format, paint, first_view, &hosts);
            }
        });

        if hosts.is_empty() {
            self.composite_output(scenes, paint, swapchain_view, swapchain_size, debug.as_ref(), lod_plans, lod_hud, game_stats.is_some(), pixel_game, 0, None);
        } else {
            let views = primary.into_iter().chain(outputs.iter().map(|(_, view)| view));
            for (index, (host, view)) in hosts.into_iter().zip(views).enumerate() {
                let local = dock_outputs::local_paint(paint, host);
                let debug = debug.as_ref().map(|debug| debug.for_host(host));
                self.composite_output(scenes, &local, view, [host.width as u32, host.height as u32], debug.as_ref(),
                    lod_plans, lod_hud, game_stats.is_some(), pixel_game, index, Some(host));
            }
        }
        game_stats
    }

    fn composite_output(&mut self, scenes: &[(u32, &ExtractedScene, u32, u32)], paint: &PaintOutput,
        swapchain_view: &wgpu::TextureView, swapchain_size: [u32; 2], debug: Option<&DebugBlit<'_>>, lod_plans: &LodViewportPlans,
        lod_hud: Option<LodHudContext>, game_available: bool, pixel_game: bool, output_index: usize, host: Option<me_ui::UiRect>) {
        use crate::inspector_canvas_sprite_swap::{BUTTON_VIEW_ID, TOGGLE_VIEW_ID};
        #[derive(Clone, Copy)]
        enum UiLayer { Base, Overlay, Popup }
        #[derive(Clone, Copy)]
        enum BlitterRef { Pool(usize), PixelGame }
        #[derive(Clone, Copy)]
        enum ExternalStep { DebugSlot(usize), Thumbnails(thumbnails::Layer), SurfacePreview(bool), FontSpecimen, ColorWheel }
        enum CompositeStep {
            Sdf(UiLayer, u32),
            Text(UiLayer, wgpu::BindGroup, u32),
            Blit { blitter: BlitterRef, bg: wgpu::BindGroup, scissor: Option<[u32; 4]> },
            External(ExternalStep),
        }
        fn begin_composite_pass<'a>(enc: &'a mut wgpu::CommandEncoder, view: &'a wgpu::TextureView, cleared: &mut bool) -> wgpu::RenderPass<'a> {
            let load = if *cleared {
                wgpu::LoadOp::Load
            } else {
                *cleared = true;
                wgpu::LoadOp::Clear(wgpu::Color { r: 0.0025, g: 0.003, b: 0.0045, a: 1.0 })
            };
            enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("me-editor-ui-composite-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            })
        }

        #[cfg(test)]
        let ui_probe = project_probe::render_scope(project_probe::RenderStep::UiEncode);
        // Compute LOD HUD overlay before preparing any text layer so glyph atlas uploads finish first.
        let mut lod_paint = None;
        for slot in &paint.viewports {
            let Some(index) = lod_viewport::view_index(slot.view_id) else { continue; };
            let debug = debug.as_ref().filter(|debug| debug.target == slot.view_id);
            let (plan, hud) = if let Some(debug) = debug { (debug.lod_plan, debug.lod_hud) }
                else { (lod_plans[index].as_ref(), lod_hud) };
            let (Some(plan), Some(hud)) = (plan, hud) else { continue; };
            let Some(selection) = plan.selection(hud.group) else { continue; };
            let (rects, text) = lod_paint.get_or_insert_with(|| (paint.overlay_sdf_rects.clone(), paint.overlay_text_quads.clone()));
            let rows = lod_viewport::status_lines(selection, hud.read_only);
            let center = if slot.view_id == 0 { selection.world_sphere.zip(plan.frame_camera()).and_then(|(sphere, camera)|
                me_render::LodReferenceOverlay { sphere, camera }.center_target_px()) } else { None };
            let center_workspace = center.map(|[x, y]| {
                let rect = slot.rect;
                let [left, top, w, h] = debug.map_or([rect.x.round(), rect.y.round(), rect.width.round().max(2.0), rect.height.round().max(2.0)], |debug| debug.target_rect(rect));
                let [tw, th] = plan.target_size();
                [left + x * w / tw.max(1) as f32, top + y * h / th.max(1) as f32]
            });
            let painted = lod_viewport::paint_hud(slot.rect, swapchain_size, &rows, center_workspace, &self.gpu, &mut self.glyph_atlas, &mut self.text_engine, rects, text);
            if let (Some(records), Some((rect, count))) = (&mut self.lod_hud_paint, painted) {
                records.push(LodHudPaint { view_id: slot.view_id, rect, reference_center_target: center, reference_center_workspace: center_workspace,
                    rows: rows.into_iter().take(count).collect() });
            }
        }

        // Phase 1: prepare all owned UI, text, and blit draws into isolated buffers before opening any pass.
        for (_, blitter) in &mut self.blitters { blitter.reset_prepared(); }
        if let Some(blitter) = &mut self.pixel_game_blitter { blitter.reset_prepared(); }
        let mut steps = Vec::new();
        let base_sdf = self.ui_renderer.prepare(&self.gpu, &paint.sdf_rects, swapchain_size);
        if base_sdf > 0 { steps.push(CompositeStep::Sdf(UiLayer::Base, base_sdf)); }
        if let Some((bg, count)) = self.text_renderer.prepare(&self.gpu, &paint.text_quads, &self.glyph_atlas, swapchain_size) {
            steps.push(CompositeStep::Text(UiLayer::Base, bg, count));
        }
        for (slot_idx, slot) in paint.viewports.iter().enumerate().filter(|(_, slot)| slot.view_id < crate::timeline_2d_panel::PICKER_THUMBNAIL) {
            if thumbnails::slot(slot.view_id) || crate::surface_preview::slot(slot.view_id) { continue; }
            if slot.view_id == crate::external_project_ui::VIEW_ID {
                if let Some((_, view)) = &self.external_frame
                    && let Some(pos) = self.blitters.iter().position(|(id, _)| *id == slot.view_id)
                    && let Some(scissor) = frame_debugger_view::scissor(paint.viewport_clips.iter().find(|(id, _)| *id == slot.view_id).map_or(slot.rect, |(_, clip)| *clip), swapchain_size)
                {
                    let dst = slot.rect;
                    let params = BlitParams { dst_size: swapchain_size, rect_px: [dst.x, dst.y, dst.width, dst.height], corner_radius: 0.0 };
                    let preview = Some(me_gpu::viewport_blit::BlitPreviewOptions { scissor, checker: None });
                    if let Some((bg, scissor)) = self.blitters[pos].1.prepare_blit(&self.gpu, view, params, preview) {
                        steps.push(CompositeStep::Blit { blitter: BlitterRef::Pool(pos), bg, scissor });
                    }
                }
                continue;
            }
            if slot.view_id == me_ui_bridge::render_texture::RT_PREVIEW_VIEW_ID {
                if let Some(view) = self.canvas.render_texture_preview.and_then(|guid| self.scene_renderer.render_texture_view(guid))
                    && let Some(pos) = self.blitters.iter().position(|(id, _)| *id == slot.view_id)
                {
                    let dst = slot.rect;
                    let params = BlitParams { dst_size: swapchain_size, rect_px: [dst.x, dst.y, dst.width, dst.height], corner_radius: 0.0 };
                    if let Some((bg, scissor)) = self.blitters[pos].1.prepare_blit(&self.gpu, &view, params, None) {
                        steps.push(CompositeStep::Blit { blitter: BlitterRef::Pool(pos), bg, scissor });
                    }
                }
                continue;
            }
            if let Some(debug) = &debug && (slot.view_id == PREVIEW_VIEW_ID || debug.target == slot.view_id)
                && self.frame_debug_blitters.is_some()
            {
                if !paint.floating_viewports.contains(&slot.view_id) {
                    steps.push(CompositeStep::External(ExternalStep::DebugSlot(slot_idx)));
                }
                continue;
            }
            if slot.view_id == PREVIEW_VIEW_ID || (slot.view_id == 2 && !game_available)
                || (slot.view_id == 1 && !scenes.iter().any(|s| s.0 == 1))
                || scenes.iter().any(|&(id, _, w, h)| id == slot.view_id && (w == 0 || h == 0)) { continue; }
            let dst = if slot.view_id == 2 {
                let Some(rect) = crate::game_input::physical_game_slot(slot.rect) else { continue; };
                rect
            } else { slot.rect };
            let Some(rt) = self.viewports.iter().find(|v| v.view_id == slot.view_id) else { continue; };
            let params = BlitParams {
                dst_size: swapchain_size,
                rect_px: [
                    dst.x.round(), dst.y.round(),
                    if slot.view_id == 2 { dst.width } else { dst.width.round().max(2.0) },
                    if slot.view_id == 2 { dst.height } else { dst.height.round().max(2.0) },
                ],
                corner_radius: 0.0,
            };
            let clip = matches!(slot.view_id, crate::sprite_importer::VIEW_ID | crate::sprite_atlas_ui::ATLAS_VIEW_ID | BUTTON_VIEW_ID | TOGGLE_VIEW_ID | crate::inspector_2d::sprite_browser::IMAGE_VIEW)
                .then(|| paint.viewport_clips.iter().find(|(id, _)| *id == slot.view_id)).flatten();
            let preview = if let Some((_, clip)) = clip {
                let Some(scissor) = frame_debugger_view::scissor(*clip, swapchain_size) else { continue; };
                Some(me_gpu::viewport_blit::BlitPreviewOptions { scissor, checker: None })
            } else { None };
            let (blitter, prepared) = if slot.view_id == 2 && pixel_game {
                let Some(blitter) = self.pixel_game_blitter.as_mut() else { continue; };
                (BlitterRef::PixelGame, blitter.prepare_blit(&self.gpu, &rt.view, params, preview))
            } else {
                let Some(pos) = self.blitters.iter().position(|(id, _)| *id == slot.view_id) else { continue; };
                (BlitterRef::Pool(pos), self.blitters[pos].1.prepare_blit(&self.gpu, &rt.view, params, preview))
            };
            if let Some((bg, scissor)) = prepared { steps.push(CompositeStep::Blit { blitter, bg, scissor }); }
        }
        let has_thumb = |layer: thumbnails::Layer| paint.viewports.iter().any(|v| thumbnails::slot(v.view_id) && match layer {
            thumbnails::Layer::Base => v.view_id >= thumbnails::INSPECTOR_PREVIEW && !paint.floating_viewports.contains(&v.view_id),
            thumbnails::Layer::Floating => v.view_id >= thumbnails::INSPECTOR_PREVIEW && paint.floating_viewports.contains(&v.view_id),
            thumbnails::Layer::Popup => v.view_id < thumbnails::INSPECTOR_PREVIEW,
        });
        let has_surface = |floating: bool| paint.viewports.iter().any(|v| {
            crate::surface_preview::slot(v.view_id) && paint.floating_viewports.contains(&v.view_id) == floating
        });
        if has_thumb(thumbnails::Layer::Base) { steps.push(CompositeStep::External(ExternalStep::Thumbnails(thumbnails::Layer::Base))); }
        if has_surface(false) { steps.push(CompositeStep::External(ExternalStep::SurfacePreview(false))); }
        if let Some(debug) = &debug && self.frame_debug_blitters.is_some() {
            for (slot_idx, slot) in paint.viewports.iter().enumerate() {
                if slot.view_id == debug.target && debug.lod_hud.is_some() && paint.floating_viewports.contains(&slot.view_id) {
                    steps.push(CompositeStep::External(ExternalStep::DebugSlot(slot_idx)));
                }
            }
        }
        let (overlay_rects, overlay_text) = lod_paint.as_ref().map_or(
            (paint.overlay_sdf_rects.as_slice(), paint.overlay_text_quads.as_slice()),
            |(rects, text)| (rects.as_slice(), text.as_slice()),
        );
        let overlay_sdf = self.overlay_ui_renderer.prepare(&self.gpu, overlay_rects, swapchain_size);
        if overlay_sdf > 0 { steps.push(CompositeStep::Sdf(UiLayer::Overlay, overlay_sdf)); }
        if let Some((bg, count)) = self.overlay_text_renderer.prepare(&self.gpu, overlay_text, &self.glyph_atlas, swapchain_size) {
            steps.push(CompositeStep::Text(UiLayer::Overlay, bg, count));
        }
        if has_thumb(thumbnails::Layer::Floating) { steps.push(CompositeStep::External(ExternalStep::Thumbnails(thumbnails::Layer::Floating))); }
        if has_surface(true) { steps.push(CompositeStep::External(ExternalStep::SurfacePreview(true))); }
        if let Some(debug) = &debug && self.frame_debug_blitters.is_some() {
            for (slot_idx, slot) in paint.viewports.iter().enumerate() {
                if (slot.view_id == PREVIEW_VIEW_ID || slot.view_id == debug.target && debug.lod_hud.is_none())
                    && paint.floating_viewports.contains(&slot.view_id)
                {
                    steps.push(CompositeStep::External(ExternalStep::DebugSlot(slot_idx)));
                }
            }
        }
        for slot in paint.viewports.iter().filter(|slot| slot.view_id >= crate::timeline_2d_panel::PICKER_THUMBNAIL && !crate::inspector_2d::sprite_browser::slot(slot.view_id)) {
            let Some(rt) = self.viewports.iter().find(|target| target.view_id == slot.view_id) else { continue; };
            let Some(pos) = self.blitters.iter().position(|(id, _)| *id == slot.view_id) else { continue; };
            let params = BlitParams { dst_size: swapchain_size, rect_px: [slot.rect.x.round(), slot.rect.y.round(), rt.width as f32, rt.height as f32], corner_radius: 0.0 };
            if let Some((bg, scissor)) = self.blitters[pos].1.prepare_blit(&self.gpu, &rt.view, params, None) {
                steps.push(CompositeStep::Blit { blitter: BlitterRef::Pool(pos), bg, scissor });
            }
        }
        if self.font_specimen.as_ref().is_some_and(|preview| !preview.quads.is_empty()) {
            steps.push(CompositeStep::External(ExternalStep::FontSpecimen));
        }
        let popup_sdf = self.popup_ui_renderer.prepare(&self.gpu, &paint.popup_sdf_rects, swapchain_size);
        if popup_sdf > 0 { steps.push(CompositeStep::Sdf(UiLayer::Popup, popup_sdf)); }
        if has_thumb(thumbnails::Layer::Popup) { steps.push(CompositeStep::External(ExternalStep::Thumbnails(thumbnails::Layer::Popup))); }
        for slot in paint.viewports.iter().filter(|slot| crate::inspector_2d::sprite_browser::slot(slot.view_id)) {
            let Some(rt) = self.viewports.iter().find(|target| target.view_id == slot.view_id) else { continue; };
            let Some(pos) = self.blitters.iter().position(|(id, _)| *id == slot.view_id) else { continue; };
            let params = BlitParams { dst_size: swapchain_size, rect_px: [slot.rect.x.round(), slot.rect.y.round(), rt.width as f32, rt.height as f32], corner_radius: 0.0 };
            if let Some((bg, scissor)) = self.blitters[pos].1.prepare_blit(&self.gpu, &rt.view, params, None) {
                steps.push(CompositeStep::Blit { blitter: BlitterRef::Pool(pos), bg, scissor });
            }
        }
        if self.color_wheel.is_some() && paint.viewports.iter().any(|v| crate::color_picker::gpu::slot(v.view_id)) {
            steps.push(CompositeStep::External(ExternalStep::ColorWheel));
        }
        if let Some((bg, count)) = self.popup_text_renderer.prepare(&self.gpu, &paint.popup_text_quads, &self.glyph_atlas, swapchain_size) {
            steps.push(CompositeStep::Text(UiLayer::Popup, bg, count));
        }

        // Phase 2: encode all contiguous owned draws into a single RenderPass, splitting only around active external drawers.
        let mut enc = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("me-editor-ui-composite"),
        });
        let mut cleared = false;
        if matches!(steps.first(), None | Some(CompositeStep::External(_))) {
            let _ = begin_composite_pass(&mut enc, swapchain_view, &mut cleared);
        }
        let mut idx = 0;
        while idx < steps.len() {
            if let CompositeStep::External(ext) = steps[idx] {
                match ext {
                    ExternalStep::DebugSlot(slot_idx) => {
                        if let Some(debug) = &debug && let Some(blitters) = &self.frame_debug_blitters {
                            debug.blit(blitters, &self.gpu, &mut enc, &paint.viewports[slot_idx], swapchain_view, swapchain_size);
                        }
                    }
                    ExternalStep::Thumbnails(layer) => {
                        self.project_thumbnails.draw_host(&mut enc, swapchain_view, output_index, layer);
                    }
                    ExternalStep::SurfacePreview(floating) => {
                        self.surface_preview.draw(&self.gpu, &mut enc, paint, swapchain_view, swapchain_size, floating);
                    }
                    ExternalStep::FontSpecimen => {
                        if let Some(preview) = &mut self.font_specimen {
                            if let Some(host) = host {
                                let local = dock_outputs::local_text(&preview.quads, host);
                                let original = std::mem::replace(&mut preview.quads, local);
                                preview.draw(&self.gpu, &mut enc, swapchain_view, swapchain_size);
                                preview.quads = original;
                            } else {
                                preview.draw(&self.gpu, &mut enc, swapchain_view, swapchain_size);
                            }
                        }
                    }
                    ExternalStep::ColorWheel => {
                        if let Some(wheel) = &self.color_wheel {
                            wheel.draw(&self.gpu, &mut enc, swapchain_view, swapchain_size, paint);
                        }
                    }
                }
                idx += 1;
                continue;
            }
            let mut pass = begin_composite_pass(&mut enc, swapchain_view, &mut cleared);
            let mut scissor_dirty = false;
            while idx < steps.len() && !matches!(steps[idx], CompositeStep::External(_)) {
                match &steps[idx] {
                    CompositeStep::Sdf(layer, count) => {
                        if scissor_dirty {
                            pass.set_scissor_rect(0, 0, swapchain_size[0], swapchain_size[1]);
                            scissor_dirty = false;
                        }
                        match layer {
                            UiLayer::Base => self.ui_renderer.draw_into_pass(&mut pass, *count),
                            UiLayer::Overlay => self.overlay_ui_renderer.draw_into_pass(&mut pass, *count),
                            UiLayer::Popup => self.popup_ui_renderer.draw_into_pass(&mut pass, *count),
                        }
                    }
                    CompositeStep::Text(layer, bg, count) => {
                        if scissor_dirty {
                            pass.set_scissor_rect(0, 0, swapchain_size[0], swapchain_size[1]);
                            scissor_dirty = false;
                        }
                        match layer {
                            UiLayer::Base => self.text_renderer.draw_into_pass(&mut pass, bg, *count),
                            UiLayer::Overlay => self.overlay_text_renderer.draw_into_pass(&mut pass, bg, *count),
                            UiLayer::Popup => self.popup_text_renderer.draw_into_pass(&mut pass, bg, *count),
                        }
                    }
                    CompositeStep::Blit { blitter, bg, scissor } => {
                        if scissor.is_none() && scissor_dirty {
                            pass.set_scissor_rect(0, 0, swapchain_size[0], swapchain_size[1]);
                            scissor_dirty = false;
                        } else if scissor.is_some() {
                            scissor_dirty = true;
                        }
                        match blitter {
                            BlitterRef::Pool(pos) => self.blitters[*pos].1.draw_into_pass(&mut pass, bg, *scissor),
                            BlitterRef::PixelGame => if let Some(b) = &self.pixel_game_blitter {
                                b.draw_into_pass(&mut pass, bg, *scissor);
                            },
                        }
                    }
                    CompositeStep::External(_) => unreachable!(),
                }
                idx += 1;
            }
        }
        let commands = enc.finish();
        #[cfg(test)]
        drop(ui_probe);
        #[cfg(test)]
        let _probe = project_probe::render_scope(project_probe::RenderStep::UiSubmit);
        me_gpu::submit_render_commands(&self.gpu.queue, Some(commands));
    }
}
