use me_app::App;
use me_asset::{import_sprite, AssetMeta, CookCache, SpriteFilterMode};
use me_base::AssetGuid;
use me_gpu::{wgpu, GlyphAtlas, GpuDevice, OrderedQuad, QuadFilter};
use me_render::{CanvasOverlay, ExtractedScene, FrameTarget, SceneRenderer, SpriteRenderer};
use me_scene::UiImage;
use me_ui::TextEngine;
use me_ui_bridge::{CanvasRuntime, CanvasSprite};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

pub struct Presentation {
    renderer: SceneRenderer,
    sprite_guids: HashMap<String, AssetGuid>,
    sprites: HashMap<AssetGuid, CanvasSprite>,
    text: Option<(GlyphAtlas, TextEngine)>,
    quads: Vec<OrderedQuad>,
}

impl Presentation {
    pub fn new(app: &mut App, gpu: Arc<GpuDevice>, format: wgpu::TextureFormat, project: &Path) -> Result<Self, String> {
        let mut renderer = SceneRenderer::new(gpu, format);
        let mut paths = BTreeSet::new();
        paths.extend(app.world.query::<&SpriteRenderer>().iter(&app.world).map(|sprite| sprite.sprite_path.clone()));
        paths.extend(app.world.query::<&UiImage>().iter(&app.world).map(|image| image.sprite_path.clone()));
        paths.remove("");
        let mut sprite_guids = HashMap::with_capacity(paths.len());
        let mut sprites = HashMap::with_capacity(paths.len());
        if !paths.is_empty() {
            let cache = CookCache::new(project.join("Library/Cache/sprites"), 256 * 1024 * 1024).map_err(|err| format!("open Sprite cache: {err}"))?;
            for relative in paths {
                let path = project.join(&relative);
                if !AssetMeta::sidecar_path(&path).is_file() {
                    return Err(format!("missing Sprite sidecar: {relative}.meta"));
                }
                let (meta, cooked) = import_sprite(&cache, &path, &relative).map_err(|err| format!("import Sprite {relative}: {err}"))?;
                let settings = meta.sprite;
                let slot = renderer.upload_sprite_texture(meta.guid, &cooked, settings);
                if slot == 0 {
                    return Err(format!("upload Sprite {relative}: no texture slot available"));
                }
                let filter = match settings.filter_mode {
                    SpriteFilterMode::Nearest => QuadFilter::Nearest,
                    SpriteFilterMode::Linear => QuadFilter::Linear,
                };
                sprite_guids.insert(relative, meta.guid);
                sprites.insert(meta.guid, CanvasSprite { texture: slot, size: [cooked.width, cooked.height], uv_rect: [0.0, 0.0, 1.0, 1.0], filter });
            }
        }
        for mut sprite in app.world.query::<&mut SpriteRenderer>().iter_mut(&mut app.world) {
            if let Some(guid) = sprite_guids.get(&sprite.sprite_path) {
                validate_guid(sprite.sprite_guid, *guid, &sprite.sprite_path)?;
                sprite.sprite_guid = Some(*guid);
            }
        }
        for image in app.world.query::<&UiImage>().iter(&app.world) {
            if let Some(guid) = sprite_guids.get(&image.sprite_path) {
                validate_guid(image.sprite_guid, *guid, &image.sprite_path)?;
            }
        }
        Ok(Self { renderer, sprite_guids, sprites, text: None, quads: Vec::new() })
    }

    fn prepare_canvas(&mut self, app: &App, gpu: &GpuDevice) {
        let canvas = app.world.resource::<CanvasRuntime>();
        self.quads.clear();
        if canvas.frame().nodes.is_empty() {
            return;
        }
        let (atlas, text) = self.text.get_or_insert_with(|| (GlyphAtlas::new(gpu, 2048), TextEngine::new()));
        canvas.append_quads(&app.world, gpu, atlas, text, |guid, path| {
            guid.or_else(|| self.sprite_guids.get(path).copied()).and_then(|guid| self.sprites.get(&guid).copied())
        }, &mut self.quads);
    }

    pub fn render(&mut self, app: &App, gpu: &GpuDevice, target: FrameTarget<'_>) {
        self.prepare_canvas(app, gpu);
        let canvas = CanvasOverlay { quads: &self.quads, glyph_atlas: self.text.as_ref().map(|(atlas, _)| atlas) };
        self.renderer.render_frame(app.world.resource::<ExtractedScene>(), target, canvas);
    }

    pub fn capture(&mut self, app: &App, gpu: &GpuDevice, width: u32, height: u32) -> Result<(Vec<u8>, me_render::CaptureStats), me_gpu::GpuError> {
        self.prepare_canvas(app, gpu);
        let canvas = CanvasOverlay { quads: &self.quads, glyph_atlas: self.text.as_ref().map(|(atlas, _)| atlas) };
        self.renderer.render_headless_capture_with_canvas(app.world.resource::<ExtractedScene>(), width, height, canvas)
    }
}

fn validate_guid(authored: Option<AssetGuid>, imported: AssetGuid, path: &str) -> Result<(), String> {
    if let Some(expected) = authored && expected != imported {
        return Err(format!("Sprite {path} has GUID {imported}, scene requires {expected}"));
    }
    Ok(())
}
