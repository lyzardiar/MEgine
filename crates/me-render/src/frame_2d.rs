use crate::extract::{CameraClearFlags, CameraProjection, ExtractedScene};
use crate::frame_camera::FrameCamera;
use crate::pbr_pipeline::frame_debug_3d::{DebugEvent, DebugEventKind, DebugPass, DebugPipelineState, DebugQuadBatch, FrameDebug3d};
use crate::pbr_pipeline::SceneRenderer;
use crate::pixel_perfect::{PixelPerfectLayout, PixelPerfectRenderer};
use crate::sprite_pass::{build_sprite_quads, sprite_filter, SpriteTexture};
use me_asset::{CookedTexture, SpriteImportSettings};
use me_base::AssetGuid;
use me_gpu::{needs_srgb_encoding, wgpu, BindlessTextureTable, GlyphAtlas, GpuDevice, OrderedPrimitive, OrderedPrimitivePass, OrderedQuad, OrderedQuadDebug, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats};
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
        self.render_frame_with_draws_debug(scene, target, canvas, None)
    }

    /// Render or replay the composed frame using one cursor across URP and 2D submits.
    pub fn render_frame_with_draws_debug(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>, debug: Option<&mut dyn FrameDebug3d>) -> Frame2dStats {
        self.render_composed_frame_debug(scene, target, CanvasPaint::Ordered(canvas), debug)
    }

    pub(crate) fn render_composed_frame(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>) -> Frame2dStats {
        self.render_composed_frame_debug(scene, target, canvas, None)
    }

    fn render_composed_frame_debug(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>, mut debug: Option<&mut dyn FrameDebug3d>) -> Frame2dStats {
        if target.size.contains(&0) || stopped(&debug) { return Frame2dStats::default(); }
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
        let [width, height] = target.size;
        if !pure_ortho {
            if let Some(capture) = debug.as_mut() {
                let urp_target = FrameTarget { color: target.color, depth: target.depth, size: target.size, format: target.format };
                self.render_urp_with_debug(scene, urp_target, Some(&mut **capture));
            } else {
                self.render_urp(scene, target.color, target.depth, width, height, target.format);
            }
            if stopped(&debug) || (scene.sprites.is_empty() && canvas.is_empty()) { return Frame2dStats::default(); }
        }

        const ENCODER_LABEL: &str = "me-render-2d-frame";
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(ENCODER_LABEL) });
        if let Some(capture) = debug.as_deref_mut() {
            capture.begin_submit(ENCODER_LABEL);
        }
        let stats = self.frame_2d.encode(&self.gpu, &mut encoder, scene, target, canvas, pure_ortho, pixel_layout, &mut debug);
        if let Some(capture) = debug {
            capture.end_submit(&mut encoder);
        }
        self.gpu.queue.submit(Some(encoder.finish()));
        stats
    }
}

impl Frame2d {
    fn encode(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>,
        pure_ortho: bool, pixel_layout: Option<PixelPerfectLayout>, debug: &mut Option<&mut dyn FrameDebug3d>,
    ) -> Frame2dStats {
        let reference = pixel_layout.map(|layout| self.pixel_perfect.reference_target(gpu, layout.reference_resolution, target.format));
        let world_target = reference.as_ref().unwrap_or(target.color);
        let world_color_name = if reference.is_some() { "pixel_perfect_ref" } else { "frame_color" };
        if pure_ortho {
            let (label, depth) = if reference.is_some() { ("clear_pixel_perfect_ref", None) } else { ("clear_2d_target", target.depth) };
            let mut capture = QuadCapture::new(debug, gpu, world_color_name, label, "clear", false);
            OrderedQuadRenderer::clear_target_with_debug(encoder, world_target, camera_clear_color(scene.camera.clear_color, target.format), depth, label, capture.as_mut().map(QuadCapture::as_observer));
        }
        if stopped(debug) || (pixel_layout.is_none() && scene.sprites.is_empty() && canvas.is_empty()) {
            return Frame2dStats::default();
        }

        let textures = self.textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
        let pipeline = self.pipelines.entry(target.format).or_insert_with(|| OrderedQuadRenderer::new(gpu, target.format, textures));
        let frame = scene.frame_projection(target.size, pixel_layout);
        build_sprite_quads(&scene.sprites, &self.sprites, &mut self.world_quads, frame.grid);
        const WORLD_LABEL: &str = "world_sprites_2d";
        let mut capture = QuadCapture::new(debug, gpu, world_color_name, WORLD_LABEL, "world_sprite_batch", false);
        let mut stats = Frame2dStats::default();
        stats.world = pipeline.render_with_debug(gpu, encoder, textures, OrderedQuadPass {
            target: world_target, space: OrderedQuadSpace::World(frame.view_proj()), quads: &self.world_quads, glyph_atlas: None, clear: None,
        }, WORLD_LABEL, capture.as_mut().map(QuadCapture::as_observer));
        if stopped(debug) { return stats; }

        if let (Some(reference), Some(layout)) = (&reference, pixel_layout) {
            self.pixel_perfect.composite(gpu, encoder, reference, target.color, layout, target.format, debug);
            tracing::trace!(?layout, world_quads = self.world_quads.len(), "pixel-perfect world composition");
        }
        if stopped(debug) { return stats; }

        const CANVAS_LABEL: &str = "canvas_overlay_2d";
        let glyph_atlas = match &canvas { CanvasPaint::Overlay(canvas) => canvas.glyph_atlas, CanvasPaint::Ordered(canvas) => canvas.glyph_atlas };
        let mut capture = QuadCapture::new(debug, gpu, "frame_color", CANVAS_LABEL, "canvas_quad_batch", glyph_atlas.is_some());
        let observer = capture.as_mut().map(QuadCapture::as_observer);
        let space = OrderedQuadSpace::Screen(target.size);
        stats.overlay = match canvas {
            CanvasPaint::Overlay(canvas) => pipeline.render_with_debug(gpu, encoder, textures, OrderedQuadPass {
                target: target.color, space, quads: canvas.quads, glyph_atlas, clear: None,
            }, CANVAS_LABEL, observer),
            CanvasPaint::Ordered(canvas) => pipeline.render_primitives_with_debug(gpu, encoder, textures, OrderedPrimitivePass {
                target: target.color, space, primitives: canvas.primitives, glyph_atlas, clear: None,
            }, CANVAS_LABEL, observer),
        };
        stats
    }
}

fn stopped(debug: &Option<&mut dyn FrameDebug3d>) -> bool {
    debug.as_ref().is_some_and(|capture| capture.stopped())
}

struct QuadCapture<'a> {
    capture: &'a mut dyn FrameDebug3d,
    gpu: &'a GpuDevice,
    color_name: &'static str,
    label: &'static str,
    stage: &'static str,
    glyph_atlas: bool,
}

impl<'a> QuadCapture<'a> {
    fn new(debug: &'a mut Option<&mut dyn FrameDebug3d>, gpu: &'a GpuDevice, color_name: &'static str, label: &'static str, stage: &'static str, glyph_atlas: bool) -> Option<Self> {
        debug.as_mut().map(|capture| Self { capture: &mut **capture, gpu, color_name, label, stage, glyph_atlas })
    }

    fn as_observer(&mut self) -> &mut dyn OrderedQuadDebug { self }
}

impl OrderedQuadDebug for QuadCapture<'_> {
    fn begin_pass(&mut self, desc: &wgpu::RenderPassDescriptor<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.capture.begin_pass(&DebugPass::from_descriptor(desc, None, self.color_name, "frame_depth", None))
    }

    fn clear(&mut self, cpu_encode_us: f64) {
        self.capture.event(DebugEvent { kind: DebugEventKind::ClearPass, stage: self.stage, source_label: self.label,
            mesh: None, pipeline: None, bindings: &[], cpu_encode_us });
    }

    fn draw(&mut self, batch: DebugQuadBatch) -> bool {
        let pipeline = DebugPipelineState { label: batch.pipeline_label, blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            depth_compare: None, depth_write: false, cull_mode: None, topology: batch.topology };
        let bindings: &'static [&'static str] = if self.glyph_atlas { &["view_projection", "sprite_texture_page", "glyph_atlas"] }
            else { &["view_projection", "sprite_texture_page", "white_glyph_fallback"] };
        self.capture.quad_event(DebugEvent {
            kind: DebugEventKind::Draw { vertices: batch.vertices, instances: batch.instances },
            stage: self.stage, source_label: self.label, mesh: None, pipeline: Some(pipeline), bindings, cpu_encode_us: batch.cpu_encode_us,
        }, batch);
        self.capture.stopped()
    }

    fn end_pass(&mut self, encoder: &mut wgpu::CommandEncoder, desc: &wgpu::RenderPassDescriptor<'_>) {
        self.capture.end_pass(self.gpu, encoder, &DebugPass::from_descriptor(desc, None, self.color_name, "frame_depth", None));
    }
}

fn camera_clear_color(color: [f32; 4], format: wgpu::TextureFormat) -> wgpu::Color {
    let [r, g, b, a] = color.map(|c| f64::from(c.clamp(0.0, 1.0)));
    let [r, g, b] = if needs_srgb_encoding(format) { [r, g, b] } else {
        [r, g, b].map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
    };
    wgpu::Color { r, g, b, a }
}
