use crate::extract::{CameraClearFlags, CameraProjection, ExtractedScene};
use crate::extract_lighting_2d::LightingDiagnostics2D;
use crate::lighting_frame_2d::{Lighting2DPreview, Lighting2DStats, LightingPlan2D, LitQuadRange};
use crate::frame_camera::FrameCamera;
use crate::pbr_pipeline::SceneRenderer;
use crate::pixel_perfect::PixelPerfectRenderer;
use crate::sprite_pass::{build_sprite_quads, sprite_filter, SpriteTexture};
use me_asset::{CookedTexture, SpriteImportSettings};
use me_base::AssetGuid;
use me_gpu::lightmap_2d::{LightMap2D, LightMap2DFrame, LightMap2DObserver, LightMap2DRenderer};
use me_gpu::{needs_srgb_encoding, wgpu, BindlessTextureTable, GlyphAtlas, OrderedPrimitive, OrderedPrimitivePass, OrderedQuad, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats};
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
    pub lighting: Lighting2DStats,
}

#[derive(Default)]
pub(crate) struct Frame2d {
    pub(crate) textures: Option<BindlessTextureTable>,
    pipelines: HashMap<wgpu::TextureFormat, OrderedQuadRenderer>,
    pub(crate) sprites: HashMap<(AssetGuid, u32), SpriteTexture>,
    standalone_slots: HashMap<AssetGuid, u16>,
    world_quads: Vec<OrderedQuad>,
    lit_ranges: Vec<LitQuadRange>,
    lightmap: LightMap2DRenderer,
    scene_lightmap: LightMap2DRenderer,
    lighting_diagnostics: LightingDiagnostics2D,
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
        self.render_composed_frame(scene, target, CanvasPaint::Ordered(canvas))
    }

    /// Scene preview and frame capture can override lighting for this invocation alone.
    /// Pass the observer only for the view being captured or replayed.
    pub fn render_frame_with_draws_lighting(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>, preview: Lighting2DPreview, observer: Option<&mut dyn LightMap2DObserver>) -> Frame2dStats {
        self.render_composed_frame_lighting(scene, target, CanvasPaint::Ordered(canvas), preview, observer)
    }

    pub(crate) fn render_composed_frame(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>) -> Frame2dStats {
        self.render_composed_frame_lighting(scene, target, canvas, Lighting2DPreview::Enabled, None)
    }

    pub(crate) fn render_composed_frame_lighting(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>, preview: Lighting2DPreview, mut observer: Option<&mut dyn LightMap2DObserver>) -> Frame2dStats {
        let mut stats = Frame2dStats {
            lighting: Lighting2DStats { active_lights: scene.lighting_2d.active_lights(), matched_layers: scene.lighting_2d.matched_layers(), preview, ..Default::default() },
            ..Default::default()
        };
        if target.size.contains(&0) || lighting_replay_stopped(&observer) { return stats; }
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
            self.render_urp(scene, target.color, target.depth, width, height, target.format);
            if scene.sprites.is_empty() && canvas.is_empty() { return stats; }
        }

        let gpu = &self.gpu;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("me-render-2d-frame") });
        if pure_ortho && pixel_layout.is_none() {
            OrderedQuadRenderer::clear_target(&mut encoder, target.color, camera_clear_color(scene.camera.clear_color, target.format), target.depth);
        }
        if pixel_layout.is_some() || !scene.sprites.is_empty() || !canvas.is_empty() {
            let state = &mut self.frame_2d;
            let textures = state.textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
            let pipeline = state.pipelines.entry(target.format).or_insert_with(|| OrderedQuadRenderer::new(gpu, target.format, textures));
            let reference = pixel_layout.map(|layout| state.pixel_perfect.reference_target(gpu, layout.reference_resolution, target.format));
            let frame = scene.frame_projection(target.size, pixel_layout);
            let view_proj = frame.view_proj();
            let light_size = pixel_layout.map_or(target.size, |layout| layout.reference_resolution);
            if let Some(reference) = &reference {
                OrderedQuadRenderer::clear_target(&mut encoder, reference, camera_clear_color(scene.camera.clear_color, target.format), None);
            }
            state.lit_ranges.clear();
            let lighting = (preview.enabled() && stats.lighting.active_lights > 0 && view_proj.is_finite())
                .then_some((view_proj, &mut state.lit_ranges));
            build_sprite_quads(&scene.sprites, &state.sprites, &mut state.world_quads, frame.grid, lighting);
            let plan = if state.lit_ranges.is_empty() && !scene.lighting_2d.has_sprite_bounds() { LightingPlan2D::default() } else {
                LightingPlan2D::build(&scene.lighting_2d, &scene.sprites, &state.sprites, &state.lit_ranges, &mut state.lighting_diagnostics)
            };
            let lightmap = if plan.is_empty() { None } else {
                let points = plan.gpu_points();
                let slices = plan.gpu_slices(&points);
                let frame = LightMap2DFrame { size: light_size, view_proj, slices: &slices };
                // Alternating Game and Scene sizes must not recreate the same light map every frame.
                let renderer = match preview {
                    Lighting2DPreview::Scene { .. } => &mut state.scene_lightmap,
                    Lighting2DPreview::Enabled => &mut state.lightmap,
                };
                let lightmap = if let Some(observer) = observer.as_deref_mut() {
                    renderer.render_observed(gpu, &mut encoder, frame, observer)
                } else {
                    renderer.render(gpu, &mut encoder, frame)
                };
                if lightmap.is_some() {
                    plan.encode_quads(&mut state.world_quads, &state.lit_ranges);
                    stats.lighting.lightmap_slices = slices.len();
                }
                lightmap
            };
            if lighting_replay_stopped(&observer) {
                gpu.queue.submit(Some(encoder.finish()));
                return stats;
            }
            stats.world = pipeline.render_with_lightmap(gpu, &mut encoder, textures, OrderedQuadPass {
                target: reference.as_ref().unwrap_or(target.color), space: OrderedQuadSpace::World(view_proj),
                quads: &state.world_quads, glyph_atlas: None, clear: None,
            }, lightmap.map(LightMap2D::array_view));
            if let (Some(reference), Some(layout)) = (&reference, pixel_layout) {
                state.pixel_perfect.composite(gpu, &mut encoder, reference, target.color, layout, target.format);
                tracing::trace!(?layout, world_quads = state.world_quads.len(), "pixel-perfect world composition");
            }
            let space = OrderedQuadSpace::Screen(target.size);
            stats.overlay = match canvas {
                CanvasPaint::Overlay(canvas) => pipeline.render(gpu, &mut encoder, textures, OrderedQuadPass {
                    target: target.color, space, quads: canvas.quads, glyph_atlas: canvas.glyph_atlas, clear: None,
                }),
                CanvasPaint::Ordered(canvas) => pipeline.render_primitives(gpu, &mut encoder, textures, OrderedPrimitivePass {
                    target: target.color, space, primitives: canvas.primitives, glyph_atlas: canvas.glyph_atlas, clear: None,
                }),
            };
        }
        gpu.queue.submit(Some(encoder.finish()));
        stats
    }
}

fn lighting_replay_stopped(observer: &Option<&mut dyn LightMap2DObserver>) -> bool {
    observer.as_deref().is_some_and(LightMap2DObserver::stopped)
}

fn camera_clear_color(color: [f32; 4], format: wgpu::TextureFormat) -> wgpu::Color {
    let [r, g, b, a] = color.map(|c| f64::from(c.clamp(0.0, 1.0)));
    let [r, g, b] = if needs_srgb_encoding(format) { [r, g, b] } else {
        [r, g, b].map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
    };
    wgpu::Color { r, g, b, a }
}
