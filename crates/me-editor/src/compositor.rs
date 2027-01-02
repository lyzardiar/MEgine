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
mod views;
mod composite;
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
    pub(crate) gpu_generation: u64,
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
    pub(crate) gpu_particles_3d: Option<me_render::particle_3d_frame::GpuParticleRuntime3D>,
}

impl EditorCompositor {
    #[cfg(any(test, feature = "qa-harness"))]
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
            gpu_particles_3d: None,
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
        self.glyph_atlas.begin_frame();
        measure(Scope::WidgetPaint, || UiPainter::collect_with_text_into(tree, &self.gpu, &mut self.glyph_atlas, &mut self.text_engine, out));
        measure(Scope::ThumbnailCollect, || self.project_thumbnails.collect(tree, out));
        measure(Scope::SurfaceCollect, || self.surface_preview.collect(tree, out));
    }

    pub fn collect_ui_paint(&mut self, tree: &UiTree) -> PaintOutput {
        let mut paint = std::mem::take(&mut self.paint_buf);
        self.collect_ui_paint_into(tree, &mut paint);
        paint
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

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn ensure_viewport(&mut self, view_id: u32, width: u32, height: u32) -> &ViewportRenderTarget {
        // The caller can render into the returned attachment.
        if view_id == 1 { self.inspector_preview = None; }
        self.ensure_viewport_size(view_id, width.max(64), height.max(64))
    }

    #[cfg(any(test, feature = "qa-harness"))]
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
}
