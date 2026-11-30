use me_app::App;
use me_base::AssetGuid;
use me_gpu::{wgpu, GlyphAtlas, GpuDevice, OrderedPrimitive};
use me_render::frame_debugger::{FrameDebugCaptureInput, FrameDebugError, FrameDebugPreviewOptions, FrameDebugTarget, FrozenFrameSession};
use me_render::{CanvasDraw, ExtractedScene, FrameTarget, SceneRenderer, SpriteRenderer};
use me_render::sprite_assets::{LoadedSprite, SpriteAssets, SpriteAtlasBinding, SpriteReference};
use me_scene::UiImage;
use me_scene::animation_2d::{AnimationAssets2D, AnimationRuntime2D};
use me_ui::TextEngine;
use me_ui_bridge::CanvasRuntime;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

pub const HEADLESS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub struct Presentation {
    renderer: SceneRenderer,
    sprites: HashMap<(Option<AssetGuid>, u32), HashMap<String, SpriteSample>>,
    text: Option<(GlyphAtlas, TextEngine)>,
    primitives: Vec<OrderedPrimitive>,
}

pub struct SpriteSample {
    pub sprite: LoadedSprite,
    pub atlas: Option<SpriteAtlasBinding>,
}

impl Presentation {
    pub fn new(app: &mut App, gpu: Arc<GpuDevice>, format: wgpu::TextureFormat, project: &Path) -> Result<Self, String> {
        let mut renderer = SceneRenderer::new(gpu, format);
        let mut authored = BTreeSet::new();
        authored.extend(app.world.query::<&SpriteRenderer>().iter(&app.world).map(|sprite| SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id }));
        authored.extend(app.world.query::<&UiImage>().iter(&app.world).map(|image| SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id }));
        authored.retain(|reference| !reference.is_empty());
        let animations = AnimationAssets2D::load(&mut app.world, project)?;
        let animation_refs = animations.sprite_references();
        authored.extend(animation_refs.iter().cloned());
        let mut sprites = HashMap::<(Option<AssetGuid>, u32), HashMap<String, SpriteSample>>::new();
        if !authored.is_empty() {
            let mut assets = SpriteAssets::open(project)?;
            let mut path_guids = HashMap::new();
            for reference in authored {
                let (sprite, atlas) = assets.resolve_with_binding(&mut renderer, &reference).map_err(|error| {
                    if animation_refs.contains(&reference) {
                        format!("2D animation Sprite preflight: {:?} slice #{} ({}): {error}", reference.guid, reference.slice_id, reference.path)
                    } else { error }
                })?;
                renderer.bind_sprite_asset(sprite);
                if reference.guid.is_none() { path_guids.insert(reference.path.clone(), sprite.key.guid); }
                sprites.entry((reference.guid, reference.slice_id)).or_default().insert(reference.path, SpriteSample { sprite, atlas });
            }
            for mut sprite in app.world.query::<&mut SpriteRenderer>().iter_mut(&mut app.world) {
                if sprite.sprite_guid.is_none() && let Some(&guid) = path_guids.get(&sprite.sprite_path) {
                    sprite.sprite_guid = Some(guid);
                }
            }
        }
        AnimationRuntime2D::begin(&mut app.world, animations);
        Ok(Self { renderer, sprites, text: None, primitives: Vec::new() })
    }

    pub fn sprite_sample(&self, guid: Option<AssetGuid>, path: &str, slice_id: u32) -> Option<&SpriteSample> {
        self.sprites.get(&(guid, slice_id)).and_then(|paths| paths.get(path))
    }

    fn prepare_canvas(&mut self, app: &App, gpu: &GpuDevice) {
        let canvas = app.world.resource::<CanvasRuntime>();
        self.primitives.clear();
        if canvas.frame().nodes.is_empty() {
            return;
        }
        let (atlas, text) = self.text.get_or_insert_with(|| (GlyphAtlas::new(gpu, 2048), TextEngine::new()));
        let sprites = &self.sprites;
        canvas.append_primitives(&app.world, gpu, atlas, text, |guid, path, slice_id| {
            sprites.get(&(guid, slice_id)).and_then(|paths| paths.get(path)).map(|sample| sample.sprite.texture)
        }, &mut self.primitives);
    }

    pub fn render(&mut self, app: &App, gpu: &GpuDevice, target: FrameTarget<'_>) {
        self.prepare_canvas(app, gpu);
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: self.text.as_ref().map(|(atlas, _)| atlas) };
        self.renderer.render_frame_with_draws(app.world.resource::<ExtractedScene>(), target, canvas);
    }

    pub fn capture(&mut self, app: &App, gpu: &GpuDevice, width: u32, height: u32) -> Result<(Vec<u8>, me_render::CaptureStats), me_gpu::GpuError> {
        self.prepare_canvas(app, gpu);
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: self.text.as_ref().map(|(atlas, _)| atlas) };
        self.renderer.render_headless_capture_with_draws(app.world.resource::<ExtractedScene>(), width, height, canvas)
    }

    pub fn capture_frame_debug(&mut self, app: &App, gpu: &GpuDevice, size: [u32; 2], step: Option<u32>) -> Result<(FrozenFrameSession, u32), FrameDebugError> {
        self.prepare_canvas(app, gpu);
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: self.text.as_ref().map(|(atlas, _)| atlas) };
        let mut session = self.renderer.capture_frame_debug(FrameDebugCaptureInput {
            target: FrameDebugTarget::GameView, size, format: HEADLESS_FORMAT,
            scene: app.world.resource::<ExtractedScene>(), canvas, overlay: None,
        }, None)?;
        let last = session.last_step();
        let step = step.unwrap_or(last);
        if step != last {
            self.renderer.replay_frame_debug(&mut session, None, step, FrameDebugPreviewOptions::default())?;
        }
        Ok((session, step))
    }
}
