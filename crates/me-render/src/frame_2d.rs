use crate::extract::{CameraClearFlags, CameraProjection, ExtractedScene};
use crate::pbr_pipeline::SceneRenderer;
use crate::sprite_pass::{build_sprite_quads, SpriteTexture};
use me_asset::{CookedTexture, SpriteImportSettings};
use me_base::AssetGuid;
use me_gpu::{needs_srgb_encoding, wgpu, BindlessTextureTable, GlyphAtlas, OrderedQuad, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace};
use std::collections::HashMap;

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

#[derive(Default)]
pub(crate) struct Frame2d {
    textures: Option<BindlessTextureTable>,
    pipelines: HashMap<wgpu::TextureFormat, OrderedQuadRenderer>,
    sprites: HashMap<AssetGuid, SpriteTexture>,
    world_quads: Vec<OrderedQuad>,
}

impl SceneRenderer {
    /// Register or refresh an imported texture. The slot also serves Canvas Sprite quads.
    pub fn upload_sprite_texture(&mut self, guid: AssetGuid, cooked: &CookedTexture, settings: SpriteImportSettings) -> u16 {
        let table = self.frame_2d.textures.get_or_insert_with(|| BindlessTextureTable::new(&self.gpu, 128));
        if let Some(sprite) = self.frame_2d.sprites.get_mut(&guid) && table.replace_cooked(&self.gpu, sprite.slot, cooked) {
            sprite.settings = settings;
            sprite.size = [cooked.width, cooked.height];
            return sprite.slot;
        }
        let slot = table.upload_cooked(&self.gpu, cooked);
        if slot != 0 {
            self.frame_2d.sprites.insert(guid, SpriteTexture { slot, size: [cooked.width, cooked.height], settings });
        }
        slot
    }

    /// Shared Editor, Player and headless composition entry.
    pub fn render_frame(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasOverlay<'_>) {
        let pure_ortho = scene.camera.projection == CameraProjection::Orthographic
            && scene.camera.clear_flags == CameraClearFlags::SolidColor && scene.draws.is_empty();
        let [width, height] = target.size;
        if !pure_ortho {
            self.render_urp(scene, target.color, target.depth, width, height, target.format);
            if scene.sprites.is_empty() && canvas.quads.is_empty() { return; }
        }

        let gpu = &self.gpu;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("me-render-2d-frame") });
        if pure_ortho {
            OrderedQuadRenderer::clear_target(&mut encoder, target.color, camera_clear_color(scene.camera.clear_color, target.format), target.depth);
        }
        if !scene.sprites.is_empty() || !canvas.quads.is_empty() {
            let state = &mut self.frame_2d;
            let textures = state.textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
            let pipeline = state.pipelines.entry(target.format).or_insert_with(|| OrderedQuadRenderer::new(gpu, target.format, textures));
            build_sprite_quads(&scene.sprites, &state.sprites, &mut state.world_quads);
            pipeline.render(gpu, &mut encoder, textures, OrderedQuadPass {
                target: target.color, space: OrderedQuadSpace::World(scene.camera.projection_for_target(width, height) * scene.camera.view),
                quads: &state.world_quads, glyph_atlas: None, clear: None,
            });
            pipeline.render(gpu, &mut encoder, textures, OrderedQuadPass {
                target: target.color, space: OrderedQuadSpace::Screen(target.size),
                quads: canvas.quads, glyph_atlas: canvas.glyph_atlas, clear: None,
            });
        }
        gpu.queue.submit(Some(encoder.finish()));
    }
}

fn camera_clear_color(color: [f32; 4], format: wgpu::TextureFormat) -> wgpu::Color {
    let [r, g, b, a] = color.map(|c| f64::from(c.clamp(0.0, 1.0)));
    let [r, g, b] = if needs_srgb_encoding(format) { [r, g, b] } else {
        [r, g, b].map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
    };
    wgpu::Color { r, g, b, a }
}
