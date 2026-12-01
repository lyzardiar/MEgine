use me_app::App;
use me_base::AssetGuid;
use me_gpu::{wgpu, GlyphAtlas, GpuDevice, OrderedPrimitive};
use me_render::frame_debugger::{FrameCaptureInput, FrameDebugTarget, FrozenFrameSession, PreviewOptions};
use me_render::{CanvasDraw, ExtractedScene, FrameTarget, SceneRenderer, SpriteRenderer, SpriteRigAssets2D};
use me_render::particle_2d_assets::{ParticleSpritePolicy, particle_sprite_reference};
use me_render::particle_2d_frame::{ExtractedParticles2D, ParticleDrawFrame2D, resolve_frame_sprite};
use me_render::sprite_assets::{LoadedSprite, SpriteAssets, SpriteAtlasBinding, SpriteReference};
use me_render::tile_assets::TileAssets;
use me_render::tilemap::authored_tile_references;
use me_scene::animation_2d::{AnimationAssets2D, AnimationRuntime2D};
use me_scene::{SceneName, UiImage};
use me_ui_bridge::CanvasRuntime;
use me_vfx::ParticleSystem2D;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod sprite_normals;

pub const HEADLESS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub struct Presentation {
    renderer: SceneRenderer,
    sprites: HashMap<(Option<AssetGuid>, u32), HashMap<String, SpriteSample>>,
    text: Option<GlyphAtlas>,
    primitives: Vec<OrderedPrimitive>,
    assets: Option<Result<SpriteAssets, String>>,
    project: PathBuf,
}

pub struct SpriteSample {
    pub sprite: LoadedSprite,
    pub atlas: Option<SpriteAtlasBinding>,
}

impl Presentation {
    pub fn new(app: &mut App, gpu: Arc<GpuDevice>, format: wgpu::TextureFormat, project: &Path, legacy: Option<&Path>) -> Result<Self, String> {
        let mut renderer = SceneRenderer::new(gpu, format);
        if let Some(path) = legacy { crate::legacy_scene::load(app, &mut renderer, path)?; }
        me_scene::skinning_3d::preflight_skinning_3d(&mut app.world, project, Some(&mut renderer)).map_err(|error| error.to_string())?;
        SpriteRigAssets2D::prepare_player(&mut app.world, project, me_scene::scene_record_id).map_err(|faults| {
            let details = serde_json::json!({ "code": "SpriteSkinPreflightFailed", "diagnostics": faults });
            format!("SpriteSkin2D preflight failed: {details}")
        })?;
        let world_sprites: BTreeSet<_> = app.world.query::<&SpriteRenderer>().iter(&app.world)
            .map(|sprite| SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id }).collect();
        let mut authored = world_sprites.clone();
        authored.extend(app.world.query::<&UiImage>().iter(&app.world).map(|image| SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id }));
        authored.retain(|reference| !reference.is_empty());
        let animations = AnimationAssets2D::load(&mut app.world, project)?;
        let animation_refs = animations.sprite_references();
        authored.extend(animation_refs.iter().cloned());
        let mut sprites = HashMap::<(Option<AssetGuid>, u32), HashMap<String, SpriteSample>>::new();
        let used_tiles = authored_tile_references(&mut app.world);
        let mut assets = None;
        let mut normal_keys = BTreeSet::new();
        if !authored.is_empty() || !used_tiles.is_empty() {
            let assets = assets.insert(SpriteAssets::open(project));
            if !used_tiles.is_empty() {
                let mut tiles = TileAssets::default();
                tiles.sync(project, &mut renderer, assets, &used_tiles);
                tiles.preflight(&used_tiles)?;
                for reference in used_tiles.keys() { sprite_normals::add_tile_keys(&mut normal_keys, &tiles, reference); }
                if format == crate::HEADLESS_FORMAT { crate::tilemap_capture::report(&tiles, &used_tiles); }
            }
            let assets = assets.as_mut().map_err(|err| err.clone())?;
            let mut path_guids = HashMap::new();
            for reference in authored {
                if !world_sprites.contains(&reference) && !animation_refs.contains(&reference)
                    && let Err(error) = assets.validate_source(&reference) {
                    tracing::warn!(path = %reference.path, slice = reference.slice_id, %error, "Canvas Image uses its missing-source checkerboard");
                    continue;
                }
                let (sprite, atlas) = assets.resolve_with_binding(&mut renderer, &reference).map_err(|error| {
                    if animation_refs.contains(&reference) {
                        format!("2D animation Sprite preflight: {:?} slice #{} ({}): {error}", reference.guid, reference.slice_id, reference.path)
                    } else { error }
                })?;
                renderer.bind_sprite_asset(sprite);
                if world_sprites.contains(&reference) || animation_refs.contains(&reference) { normal_keys.insert(sprite.key); }
                if reference.guid.is_none() { path_guids.insert(reference.path.clone(), sprite.key.guid); }
                sprites.entry((reference.guid, reference.slice_id)).or_default().insert(reference.path, SpriteSample { sprite, atlas });
            }
            for mut sprite in app.world.query::<&mut SpriteRenderer>().iter_mut(&mut app.world) {
                if sprite.sprite_guid.is_none() && let Some(&guid) = path_guids.get(&sprite.sprite_path) {
                    sprite.sprite_guid = Some(guid);
                }
            }
        }
        for (entity, emitter) in app.world.query::<(me_ecs::Entity, &ParticleSystem2D)>().iter(&app.world) {
            if emitter.validate().is_err() { continue; }
            let reference = particle_sprite_reference(emitter);
            resolve_frame_sprite(&mut renderer, &mut assets, project, entity, &reference, ParticleSpritePolicy::Player).map_err(|err| err.to_string())?;
        }
        if let Some(Ok(assets)) = assets.as_mut() { sprite_normals::preflight(&mut renderer, assets, normal_keys); }
        AnimationRuntime2D::begin(&mut app.world, animations);
        Ok(Self { renderer, sprites, text: None, primitives: Vec::new(), assets, project: project.to_path_buf() })
    }

    /// Frame evidence reads the same evaluated mesh and Sprite binding as the world pass.
    #[allow(dead_code)] // Called by the Sprite skinning fixture reporter.
    pub fn sprite_skin_evaluation(&self, app: &App, entity: me_ecs::Entity) -> Option<me_render::sprite_skin::SpriteSkinEvaluation2D> {
        self.renderer.evaluate_sprite_skin(app.world.resource::<ExtractedScene>(), entity)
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
        let atlas = self.text.get_or_insert_with(|| GlyphAtlas::new(gpu, 2048));
        let sprites = &self.sprites;
        canvas.frame().with_layout_text(|text| canvas.append_primitives(&app.world, gpu, atlas, text, |guid, path, slice_id| {
            sprites.get(&(guid, slice_id)).and_then(|paths| paths.get(path)).map(|sample| sample.sprite.texture)
        }, &mut self.primitives));
    }

    fn prepare_frame(&mut self, app: &mut App, gpu: &GpuDevice) -> Result<(), String> {
        self.prepare_canvas(app, gpu);
        let particles = ParticleDrawFrame2D::prepare(app.world.resource::<ExtractedParticles2D>(), &mut self.renderer, &mut self.assets,
            &self.project, ParticleSpritePolicy::Player, |_| true).map_err(|err| err.to_string())?;
        app.world.resource_mut::<ExtractedScene>().particle_draws_2d = particles;
        Ok(())
    }

    pub fn render(&mut self, app: &mut App, gpu: &GpuDevice, target: FrameTarget<'_>) -> Result<(), String> {
        self.render_with_stats(app, gpu, target).map(|_| ())
    }

    pub fn render_with_stats(&mut self, app: &mut App, gpu: &GpuDevice, target: FrameTarget<'_>) -> Result<me_render::Frame2dStats, String> {
        self.prepare_frame(app, gpu)?;
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: self.text.as_ref() };
        Ok(self.renderer.render_frame_with_draws(app.world.resource::<ExtractedScene>(), target, canvas))
    }

    pub fn capture(&mut self, app: &mut App, gpu: &GpuDevice, width: u32, height: u32) -> Result<(Vec<u8>, me_render::CaptureStats), String> {
        self.prepare_frame(app, gpu)?;
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: self.text.as_ref() };
        self.renderer.render_headless_capture_with_draws(app.world.resource::<ExtractedScene>(), width, height, canvas)
            .map_err(|err| format!("capture {width}x{height}: {err}"))
    }

    pub fn capture_frame_debug(&mut self, app: &mut App, gpu: &GpuDevice, size: [u32; 2], requested: Option<u32>, dir: &Path) -> Result<(), String> {
        let mut session = self.freeze_frame(app, gpu, size)?;
        let last = session.report().events.len().checked_sub(1).ok_or("Frame Debugger capture contains no events")? as u32;
        let step = requested.unwrap_or(last);
        if step > last { return Err(format!("--replay-step {step} is out of range (valid steps 0..={last})")); }
        let view = session.replay(gpu, &mut self.renderer, None, step as usize, PreviewOptions::default()).map_err(|err| format!("replay frame debugger step {step}: {err}"))?;
        let [width, height] = [view.texture().width(), view.texture().height()];
        let rgba = session.preview().read_rgba8(gpu).map_err(|err| format!("read frame debugger preview: {err}"))?;
        crate::frame_debug_capture::write(dir, session.report(), &rgba, [width, height])?;
        println!("me-player Frame Debugger capture OK -> {} ({width}x{height}, step={step}/{last})", dir.display());
        Ok(())
    }

    pub fn freeze_frame(&mut self, app: &mut App, gpu: &GpuDevice, size: [u32; 2]) -> Result<FrozenFrameSession, String> {
        if size.contains(&0) { return Err(format!("Frame Debugger requires a nonzero render target ({}x{})", size[0], size[1])); }
        self.prepare_frame(app, gpu)?;
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: self.text.as_ref() };
        FrozenFrameSession::capture(FrameCaptureInput {
            gpu, renderer: &mut self.renderer, overlay_renderer: None, overlay: None, scene: app.world.resource::<ExtractedScene>(),
            canvas, target: FrameDebugTarget::GameView, size, format: HEADLESS_FORMAT,
        }).map_err(|err| format!("capture frame debugger: {err}"))
    }
}

pub fn report_particles(app: &App, frame: u64) {
    fn decimal(value: Option<impl ToString>) -> String { value.map_or_else(|| "none".into(), |value| value.to_string()) }
    let scene = app.world.resource::<ExtractedScene>();
    for emitter in scene.particle_draws_2d.stats() {
        let name = app.world.get::<SceneName>(emitter.entity).map_or_else(|| format!("{:?}", emitter.entity), |name| name.0.clone());
        let [first, last] = emitter.alive_ordinals.map_or([None; 2], |bounds| bounds.map(Some));
        let stats = emitter.stats;
        println!("Particle2D frame={frame} emitter={name} seed={} requested={} spawned={} expired={} dropped_capacity={} alive={} quads={} first_ordinal={} last_ordinal={}",
            decimal(emitter.seed), stats.requested, stats.spawned, stats.expired, stats.dropped_capacity, stats.alive, emitter.quads, decimal(first), decimal(last));
    }
}

#[cfg(test)]
mod tests;
