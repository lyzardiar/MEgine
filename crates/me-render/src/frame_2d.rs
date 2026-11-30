use crate::extract::{CameraClearFlags, CameraProjection, ExtractedScene};
use crate::frame_camera::FrameCamera;
use crate::pbr_pipeline::SceneRenderer;
use crate::pbr_pipeline::frame_debug_3d::{DebugAttachment, DebugPass, FrameDebug3d, elapsed_us, record_clear};
use crate::pixel_perfect::PixelPerfectRenderer;
use crate::sprite_pass::{build_sprite_quads, sprite_filter, SpriteTexture};
use me_asset::{CookedTexture, SpriteImportSettings};
use me_base::AssetGuid;
use me_gpu::{needs_srgb_encoding, wgpu, BindlessTextureTable, GlyphAtlas, GpuDevice, OrderedDrawInfo, OrderedDrawObserver, OrderedPassTrace, OrderedPrimitive, OrderedPrimitivePass, OrderedQuad, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats};
use std::collections::{HashMap, HashSet};

pub struct FrameTarget<'a> {
    pub color: &'a wgpu::TextureView,
    pub depth: Option<&'a wgpu::TextureView>,
    pub size: [u32; 2],
    pub format: wgpu::TextureFormat,
}

/// Canvas bridge packet in back-to-front paint order, expressed in target pixels.
#[derive(Default)]
pub struct CanvasOverlay<'a> {
    pub quads: &'a [OrderedQuad],
    pub glyph_atlas: Option<&'a GlyphAtlas>,
}

/// Canvas primitives in paint order (World, Camera, then Overlay), on the final target.
#[derive(Default)]
pub struct CanvasDraw<'a> {
    pub primitives: &'a [OrderedPrimitive],
    pub glyph_atlas: Option<&'a GlyphAtlas>,
}

pub(crate) enum CanvasPaint<'a> {
    Overlay(CanvasOverlay<'a>),
    Ordered(CanvasDraw<'a>),
}

impl CanvasPaint<'_> {
    fn is_empty(&self) -> bool {
        match self {
            Self::Overlay(canvas) => canvas.quads.is_empty(),
            Self::Ordered(canvas) => canvas.primitives.is_empty(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Frame2dStats {
    pub world: OrderedQuadStats,
    /// Canvas draw calls and primitives, across all Canvas modes.
    pub overlay: OrderedQuadStats,
}

#[derive(Default)]
pub(crate) struct Frame2d {
    pub(crate) textures: Option<BindlessTextureTable>,
    pipelines: HashMap<wgpu::TextureFormat, OrderedQuadRenderer>,
    pub(crate) sprites: HashMap<(AssetGuid, u32), SpriteTexture>,
    standalone_slots: HashMap<AssetGuid, u16>,
    world_quads: Vec<OrderedQuad>,
    pixel_perfect: PixelPerfectRenderer,
    pixel_perfect_warnings: HashSet<(me_ecs::Entity, &'static str)>,
}

impl SceneRenderer {
    /// Resolve the camera for the same extraction and target passed to `render_frame_with_draws`.
    pub fn frame_camera(&self, scene: &ExtractedScene, target_size: [u32; 2]) -> Option<FrameCamera> {
        scene.frame_camera(target_size, self.gpu.device.limits().max_texture_dimension_2d)
    }

    /// Register or refresh an imported texture. The slot also serves Canvas Sprite quads.
    pub fn upload_sprite_texture(&mut self, guid: AssetGuid, cooked: &CookedTexture, settings: SpriteImportSettings) -> u16 {
        self.invalidate_frame_debug_resources();
        let table = self.frame_2d.textures.get_or_insert_with(|| BindlessTextureTable::new(&self.gpu, 128));
        let key = (guid, 0);
        let retained = self.frame_2d.standalone_slots.get(&guid).copied()
            .filter(|&slot| table.replace_cooked(&self.gpu, slot, cooked));
        let slot = retained.unwrap_or_else(|| table.upload_cooked(&self.gpu, cooked));
        if slot != 0 {
            self.frame_2d.standalone_slots.insert(guid, slot);
            self.frame_2d.sprites.insert(key, SpriteTexture {
                texture: slot, texture_size: [cooked.width, cooked.height], rect_px: [0, 0, cooked.width, cooked.height],
                pixels_per_unit: settings.pixels_per_unit, pivot: settings.pivot, border: settings.border, filter: sprite_filter(settings.filter_mode),
            });
        }
        slot
    }

    /// Legacy screen-quad Canvas composition entry.
    pub fn render_frame(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasOverlay<'_>) -> Frame2dStats {
        self.render_composed_frame(scene, target, CanvasPaint::Overlay(canvas))
    }

    /// Shared Editor, Player and offscreen composition entry for all Canvas modes.
    pub fn render_frame_with_draws(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>) -> Frame2dStats {
        self.render_composed_frame(scene, target, CanvasPaint::Ordered(canvas))
    }

    pub(crate) fn render_composed_frame(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>) -> Frame2dStats {
        self.render_composed_frame_with_debug(scene, target, canvas, None)
    }

    pub(crate) fn render_composed_frame_with_debug(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>, mut debug: Option<&mut dyn FrameDebug3d>) -> Frame2dStats {
        if target.size.contains(&0) { return Frame2dStats::default(); }
        let max_texture_side = self.gpu.device.limits().max_texture_dimension_2d;
        let pixel_layout = match scene.pixel_perfect_layout(target.size, max_texture_side) {
            Ok(layout) => layout,
            Err(reason) => {
                if let Some(entity) = scene.active_camera && self.frame_2d.pixel_perfect_warnings.insert((entity, reason)) {
                    tracing::warn!(?entity, reason, "pixel-perfect camera fell back to the normal world viewport");
                }
                None
            }
        };
        let pure_ortho = scene.camera.projection == CameraProjection::Orthographic
            && scene.camera.clear_flags == CameraClearFlags::SolidColor && scene.draws.is_empty();
        if !pure_ortho {
            if let Some(debug) = debug.as_deref_mut() {
                self.render_urp_with_debug(scene, FrameTarget { ..target }, Some(debug));
            } else {
                self.render_urp(scene, target.color, target.depth, target.size[0], target.size[1], target.format);
            }
            if stopped(&debug) || (scene.sprites.is_empty() && canvas.is_empty()) { return Frame2dStats::default(); }
        }

        let frame = scene.frame_projection(target.size, pixel_layout);
        let state = &mut self.frame_2d;
        if !pure_ortho {
            build_sprite_quads(&scene.sprites, &state.sprites, &mut state.world_quads, frame.grid, debug.is_some());
            if state.world_quads.is_empty() && canvas.is_empty() { return Frame2dStats::default(); }
        }
        let gpu = &self.gpu;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("me-render-2d-frame") });
        if let Some(debug) = debug.as_deref_mut() { debug.begin_submit("me-render-2d-frame"); }
        if pure_ortho && pixel_layout.is_none() {
            let color = camera_clear_color(scene.camera.clear_color, target.format);
            clear_target(gpu, &mut encoder, &mut debug, "clear_2d_target", target.color, color, target.depth);
        }
        let mut stats = Frame2dStats::default();
        if !stopped(&debug) && (pixel_layout.is_some() || !scene.sprites.is_empty() || !canvas.is_empty()) {
            let textures = state.textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
            let pipeline = state.pipelines.entry(target.format).or_insert_with(|| OrderedQuadRenderer::new(gpu, target.format, textures));
            let reference = pixel_layout.map(|layout| state.pixel_perfect.reference_target(gpu, layout.reference_resolution, target.format));
            if let Some(reference) = &reference {
                let color = camera_clear_color(scene.camera.clear_color, target.format);
                clear_target(gpu, &mut encoder, &mut debug, "clear_pixel_perfect_ref", reference, color, None);
            }
            if !stopped(&debug) {
                if pure_ortho { build_sprite_quads(&scene.sprites, &state.sprites, &mut state.world_quads, frame.grid, debug.is_some()); }
                let view = reference.as_ref().unwrap_or(target.color);
                if !state.world_quads.is_empty() {
                    let attachment = if reference.is_some() { "pixel-perfect reference color" } else { "target_color" };
                    let info = color_pass("world_sprites_2d", attachment, view, wgpu::LoadOp::Load);
                    let mut run = |encoder: &mut wgpu::CommandEncoder, trace: Option<OrderedPassTrace<'_>>| pipeline.render_with_trace(gpu, encoder, textures, OrderedQuadPass {
                        target: view, space: OrderedQuadSpace::World(frame.view_proj()), quads: &state.world_quads, glyph_atlas: None, clear: None,
                    }, trace);
                    stats.world = ordered_pass(gpu, &mut encoder, &mut debug, &info, "world_sprite_batch", &mut run);
                }
            }
            if !stopped(&debug) && let (Some(reference), Some(layout)) = (&reference, pixel_layout) {
                state.pixel_perfect.composite(gpu, &mut encoder, reference, target.color, layout, target.format, &mut debug);
                tracing::trace!(?layout, world_quads = state.world_quads.len(), "pixel-perfect world composition");
            }
            if !stopped(&debug) && !canvas.is_empty() {
                let space = OrderedQuadSpace::Screen(target.size);
                let info = color_pass("canvas_overlay_2d", "target_color", target.color, wgpu::LoadOp::Load);
                let mut run = |encoder: &mut wgpu::CommandEncoder, trace: Option<OrderedPassTrace<'_>>| match &canvas {
                    CanvasPaint::Overlay(canvas) => pipeline.render_with_trace(gpu, encoder, textures, OrderedQuadPass {
                        target: target.color, space, quads: canvas.quads, glyph_atlas: canvas.glyph_atlas, clear: None,
                    }, trace),
                    CanvasPaint::Ordered(canvas) => pipeline.render_primitives_with_trace(gpu, encoder, textures, OrderedPrimitivePass {
                        target: target.color, space, primitives: canvas.primitives, glyph_atlas: canvas.glyph_atlas, clear: None,
                    }, trace),
                };
                stats.overlay = ordered_pass(gpu, &mut encoder, &mut debug, &info, "canvas_quad_batch", &mut run);
            }
        }
        if let Some(debug) = debug { debug.end_submit(&mut encoder); }
        gpu.queue.submit(Some(encoder.finish()));
        stats
    }
}

fn stopped(debug: &Option<&mut dyn FrameDebug3d>) -> bool { debug.as_ref().is_some_and(|debug| debug.stopped()) }

pub(crate) fn color_pass<'a>(label: &'static str, name: &'static str, view: &'a wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> DebugPass<'a> {
    DebugPass { label, graph: None, depth: None, color: Some(DebugAttachment { name, view, array_layer: None,
        ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } }) }
}

fn clear_target(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, debug: &mut Option<&mut dyn FrameDebug3d>, label: &'static str,
    view: &wgpu::TextureView, color: wgpu::Color, depth: Option<&wgpu::TextureView>,
) {
    if debug.is_none() {
        OrderedQuadRenderer::clear_target(encoder, view, color, depth);
        return;
    }
    let name = if label == "clear_pixel_perfect_ref" { "pixel-perfect reference color" } else { "target_color" };
    let mut info = color_pass(label, name, view, wgpu::LoadOp::Clear(color));
    info.depth = depth.map(|view| DebugAttachment { name: "target_depth", view, array_layer: None,
        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store } });
    let writes = debug.as_deref_mut().and_then(|debug| debug.begin_pass(&info));
    let started = std::time::Instant::now();
    OrderedQuadRenderer::clear_target_with_timing(encoder, view, color, depth, label, writes);
    record_clear(debug, label, elapsed_us(Some(started)));
    if let Some(debug) = debug { debug.end_pass(gpu, encoder, &info); }
}

struct QuadTrace<'a> { debug: &'a mut dyn FrameDebug3d, stage: &'static str }

impl OrderedDrawObserver for QuadTrace<'_> {
    fn draw(&mut self, draw: OrderedDrawInfo) -> bool {
        self.debug.ordered_draw(self.stage, draw);
        self.debug.stopped()
    }
}

fn ordered_pass(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, debug: &mut Option<&mut dyn FrameDebug3d>, info: &DebugPass<'_>,
    stage: &'static str, run: &mut dyn for<'a> FnMut(&mut wgpu::CommandEncoder, Option<OrderedPassTrace<'a>>) -> OrderedQuadStats,
) -> OrderedQuadStats {
    let Some(debug) = debug.as_deref_mut() else { return run(encoder, None); };
    let query = debug.begin_pass(info).map(|writes| (writes.query_set.clone(), writes.beginning_of_pass_write_index, writes.end_of_pass_write_index));
    let writes = query.as_ref().map(|(query_set, begin, end)| wgpu::RenderPassTimestampWrites {
        query_set, beginning_of_pass_write_index: *begin, end_of_pass_write_index: *end,
    });
    let stats = run(encoder, Some(OrderedPassTrace { label: info.label, writes, draws: &mut QuadTrace { debug, stage } }));
    debug.end_pass(gpu, encoder, info);
    stats
}

fn camera_clear_color(color: [f32; 4], format: wgpu::TextureFormat) -> wgpu::Color {
    let [r, g, b, a] = color.map(|c| f64::from(c.clamp(0.0, 1.0)));
    let [r, g, b] = if needs_srgb_encoding(format) { [r, g, b] } else {
        [r, g, b].map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
    };
    wgpu::Color { r, g, b, a }
}
