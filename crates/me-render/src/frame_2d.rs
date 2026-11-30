use crate::extract::{CameraClearFlags, CameraProjection, ExtractedScene};
use crate::pbr_pipeline::SceneRenderer;
use crate::pixel_perfect::{PixelPerfectRenderer, reference_projection};
use crate::sprite_pass::{build_sprite_quads, sprite_filter, SpriteTexture};
use me_asset::{CookedTexture, SpriteImportSettings};
use me_base::AssetGuid;
use me_gpu::{needs_srgb_encoding, wgpu, BindlessTextureTable, GlyphAtlas, OrderedQuad, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats};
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Frame2dStats {
    pub world: OrderedQuadStats,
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

    /// Shared Editor, Player and headless composition entry.
    pub fn render_frame(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasOverlay<'_>) -> Frame2dStats {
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
            if scene.sprites.is_empty() && canvas.quads.is_empty() { return Frame2dStats::default(); }
        }

        let gpu = &self.gpu;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("me-render-2d-frame") });
        if pure_ortho && pixel_layout.is_none() {
            OrderedQuadRenderer::clear_target(&mut encoder, target.color, camera_clear_color(scene.camera.clear_color, target.format), target.depth);
        }
        let mut stats = Frame2dStats::default();
        if pixel_layout.is_some() || !scene.sprites.is_empty() || !canvas.quads.is_empty() {
            let state = &mut self.frame_2d;
            let textures = state.textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
            let pipeline = state.pipelines.entry(target.format).or_insert_with(|| OrderedQuadRenderer::new(gpu, target.format, textures));
            let reference = pixel_layout.map(|layout| state.pixel_perfect.reference_target(gpu, layout.reference_resolution, target.format));
            let (world_projection, grid) = pixel_layout.map_or_else(|| (scene.camera.projection_for_target(width, height) * scene.camera.view, None), |layout| {
                let (projection, grid) = reference_projection(&scene.camera, layout);
                (projection, Some(grid))
            });
            if let Some(reference) = &reference {
                OrderedQuadRenderer::clear_target(&mut encoder, reference, camera_clear_color(scene.camera.clear_color, target.format), None);
            }
            build_sprite_quads(&scene.sprites, &state.sprites, &mut state.world_quads, grid);
            stats.world = pipeline.render(gpu, &mut encoder, textures, OrderedQuadPass {
                target: reference.as_ref().unwrap_or(target.color), space: OrderedQuadSpace::World(world_projection),
                quads: &state.world_quads, glyph_atlas: None, clear: None,
            });
            if let (Some(reference), Some(layout)) = (&reference, pixel_layout) {
                state.pixel_perfect.composite(gpu, &mut encoder, reference, target.color, layout, target.format);
                tracing::trace!(?layout, world_quads = state.world_quads.len(), "pixel-perfect world composition");
            }
            stats.overlay = pipeline.render(gpu, &mut encoder, textures, OrderedQuadPass {
                target: target.color, space: OrderedQuadSpace::Screen(target.size),
                quads: canvas.quads, glyph_atlas: canvas.glyph_atlas, clear: None,
            });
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
