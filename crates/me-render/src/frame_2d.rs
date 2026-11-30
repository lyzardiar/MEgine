use crate::extract::{CameraClearFlags, CameraProjection, ExtractedScene};
use crate::frame_camera::FrameCamera;
use crate::pbr_pipeline::SceneRenderer;
use crate::pixel_perfect::PixelPerfectRenderer;
use crate::tilemap::{TilemapCache, TilemapStats, WorldStream};
use crate::sprite_pass::{build_sprite_quads, sprite_filter, SpriteTexture, World2dOrder};
use me_asset::{CookedTexture, SpriteImportSettings};
use me_base::AssetGuid;
use me_gpu::{needs_srgb_encoding, wgpu, BindlessTextureTable, GlyphAtlas, OrderedPrimitive, OrderedPrimitivePass, OrderedQuad, OrderedQuadDraw, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats, OrderedQuadStreamPass};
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

/// One caller-ordered world group, for example the Alpha or Additive quads of an emitter.
#[derive(Clone, Copy)]
pub struct World2dDraw<'a> {
    pub order: World2dOrder,
    pub draw: OrderedQuadDraw<'a>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Frame2dStats {
    pub world: OrderedQuadStats,
    pub tilemap: TilemapStats,
    /// Canvas draw calls and primitives, across all Canvas modes.
    pub overlay: OrderedQuadStats,
}

impl Frame2dStats {
    pub fn sprite_stats(self) -> OrderedQuadStats {
        OrderedQuadStats { quads: self.world.quads.saturating_sub(self.tilemap.quads), batches: self.world.batches.saturating_sub(self.tilemap.batches) }
    }
}

#[derive(Default)]
pub(crate) struct Frame2d {
    pub(crate) textures: Option<BindlessTextureTable>,
    pipelines: HashMap<wgpu::TextureFormat, OrderedQuadRenderer>,
    pub(crate) sprites: HashMap<(AssetGuid, u32), SpriteTexture>,
    pub(crate) tilemaps: TilemapCache,
    pub(crate) sprite_binding_generation: u64,
    pub(crate) sprite_slot_generations: HashMap<u16, u64>,
    standalone_slots: HashMap<AssetGuid, u16>,
    world_quads: Vec<OrderedQuad>,
    pixel_perfect: PixelPerfectRenderer,
    pixel_perfect_warnings: HashSet<(me_ecs::Entity, &'static str)>,
}

impl SceneRenderer {
    /// Release removed blocks even when the Editor does not currently present a scene viewport.
    pub fn sync_tilemap_scene(&mut self, scene: &crate::tilemap::ExtractedTilemaps) { self.frame_2d.tilemaps.sync_scene(scene); }

    /// Visit live world Tile surfaces in draw order after resolving their Tile assets.
    /// Visits all occupied cells independent of a camera. Collision owns SolidCell contours.
    pub fn visit_tile_surfaces(&self, scene: &ExtractedScene, visit: impl FnMut(crate::tilemap::TileSurface<'_>)) {
        self.frame_2d.tilemaps.visit_surfaces(&scene.tilemaps, visit);
    }

    pub fn take_tilemap_warnings(&mut self) -> Vec<String> { self.frame_2d.tilemaps.take_warnings() }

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

    /// Merge additional groups into the world stream before pixel-camera and Canvas composition.
    /// Equal keys retain caller order. Returns the combined world draw counts.
    /// For linear-light blending use a GPU-managed sRGB target or a linear intermediate target.
    pub fn render_frame_with_world_draws(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>, draws: &[World2dDraw<'_>]) -> OrderedQuadStats {
        self.render_composed_frame_with_world(scene, target, CanvasPaint::Ordered(canvas), draws).world
    }

    pub(crate) fn render_composed_frame(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>) -> Frame2dStats {
        self.render_composed_frame_with_world(scene, target, canvas, &[])
    }

    fn render_composed_frame_with_world(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>, external: &[World2dDraw<'_>]) -> Frame2dStats {
        self.frame_2d.tilemaps.sync_scene(&scene.tilemaps);
        let has_world_stream = TilemapCache::has_visible_layers(&scene.tilemaps) || external.iter().any(|item| !item.draw.is_empty());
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
        let [width, height] = target.size;
        if !pure_ortho {
            self.render_urp(scene, target.color, target.depth, width, height, target.format);
            if scene.sprites.is_empty() && !has_world_stream && canvas.is_empty() { return Frame2dStats::default(); }
        }

        let gpu = &self.gpu;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("me-render-2d-frame") });
        if pure_ortho && pixel_layout.is_none() {
            OrderedQuadRenderer::clear_target(&mut encoder, target.color, camera_clear_color(scene.camera.clear_color, target.format), target.depth);
        }
        let mut stats = Frame2dStats::default();
        if pixel_layout.is_some() || !scene.sprites.is_empty() || has_world_stream || !canvas.is_empty() {
            let state = &mut self.frame_2d;
            let textures = state.textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
            let pipeline = state.pipelines.entry(target.format).or_insert_with(|| OrderedQuadRenderer::new(gpu, target.format, textures));
            let reference = pixel_layout.map(|layout| state.pixel_perfect.reference_target(gpu, layout.reference_resolution, target.format));
            let frame = scene.frame_projection(target.size, pixel_layout);
            if let Some(reference) = &reference {
                OrderedQuadRenderer::clear_target(&mut encoder, reference, camera_clear_color(scene.camera.clear_color, target.format), None);
            }
            let world_target = reference.as_ref().unwrap_or(target.color);
            let world_space = OrderedQuadSpace::World(frame.view_proj());
            if has_world_stream {
                stats.tilemap = state.tilemaps.prepare(WorldStream { gpu, textures, layers: &scene.tilemaps, sprites: &scene.sprites,
                    sprite_textures: &state.sprites, projection: &frame, external }, &mut state.world_quads);
                let draws = state.tilemaps.draws(&state.world_quads, external);
                stats.world = pipeline.render_stream(gpu, &mut encoder, textures, OrderedQuadStreamPass {
                    target: world_target, space: world_space, draws: &draws, glyph_atlas: None, clear: None,
                });
            } else {
                build_sprite_quads(&scene.sprites, &state.sprites, &mut state.world_quads, frame.grid);
                stats.world = pipeline.render(gpu, &mut encoder, textures, OrderedQuadPass {
                    target: world_target, space: world_space, quads: &state.world_quads, glyph_atlas: None, clear: None,
                });
            }
            if let (Some(reference), Some(layout)) = (&reference, pixel_layout) {
                state.pixel_perfect.composite(gpu, &mut encoder, reference, target.color, layout, target.format);
                tracing::trace!(?layout, world_quads = stats.world.quads, "pixel-perfect world composition");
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

fn camera_clear_color(color: [f32; 4], format: wgpu::TextureFormat) -> wgpu::Color {
    let [r, g, b, a] = color.map(|c| f64::from(c.clamp(0.0, 1.0)));
    let [r, g, b] = if needs_srgb_encoding(format) { [r, g, b] } else {
        [r, g, b].map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
    };
    wgpu::Color { r, g, b, a }
}
