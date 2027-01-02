use me_app::App;
use me_base::AssetGuid;
use me_ecs::bevy_ecs::system::SystemState;
use me_gpu::{wgpu, GlyphAtlas, GpuDevice, OrderedPrimitive};
#[cfg(any(test, feature = "qa-harness"))]
use me_render::frame_debugger::{FrameCaptureInput, FrameDebugTarget, FrozenFrameSession, PreviewOptions};
use me_render::{CanvasDraw, ExtractedScene, FrameTarget, SceneRenderer, SpriteRenderer, SpriteRigAssets2D};
use me_render::particle_2d_assets::ParticleSpritePolicy;
use me_render::particle_2d_frame::{ExtractedParticles2D, ParticleDrawFrame2D};
use me_render::particle_3d_frame::ParticleDrawFrame3D;
use me_render::render_cpu_profile::Phase;
use me_render::sprite_assets::{LoadedSprite, SpriteAssets, SpriteAtlasBinding, SpriteMaskAssets, SpriteReference};
use me_render::sprite_shape_2d::SpriteShape2D;
use me_render::sprite_assets::scene_warmup::StagedSpriteScene;
use me_render::tile_assets::TileAssets;
#[cfg(any(test, feature = "qa-harness"))]
use me_render::tilemap::TilemapChunkStats;
use me_render::tilemap::{authored_tile_references, tile_animation_clock};
use me_scene::animation_2d::{AnimationAssets2D, AnimationRuntime2D};
use me_scene::{SceneName, UiImage, UiMask, sprite_parts_2d::SpritePartRuntime2D};
use me_scene::mesh_textures::runtime::Bindings as MeshTextureBindings;
use me_ui_bridge::{CanvasFontAssets, CanvasInlineSpriteAssets, CanvasMaskAssets, CanvasRuntime, CanvasScreenPresentation, CanvasScreenSpan};
use crate::canvas::{PlayerScreenPlan, layout_canvas};
#[cfg(any(test, feature = "qa-harness"))]
use crate::particles_3d_report::Camera as ParticleReportCamera;
use me_vfx::ParticleRuntime3D;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod environment;
mod sprite_normals;
pub(crate) use environment::ProjectEnvironment;
mod particle_gpu;
pub use particle_gpu::ParticleGpu2DSelection;
mod particles;
#[cfg(any(test, feature = "qa-harness"))]
pub use particles::report_particles;
mod splash;
pub(crate) use splash::SplashOverlayState;

pub const HEADLESS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub struct Presentation {
    renderer: SceneRenderer,
    gpu: Arc<GpuDevice>,
    scene_revision: u64,
    sprites: SceneSprites,
    text: GlyphAtlas,
    primitives: Vec<OrderedPrimitive>,
    screen: Option<Arc<CanvasScreenPresentation>>,
    spans: Vec<CanvasScreenSpan>,
    assets: Option<Result<SpriteAssets, String>>,
    sprite_masks: SpriteMaskAssets,
    mesh_textures: MeshTextureBindings,
    surface_shaders: me_scene::mesh_surface_shader::Bindings,
    project: PathBuf,
    render_textures: me_ui_bridge::render_texture::RenderTextureFrame,
    render_texture_index: me_asset::RenderTextureAssetIndex,
    render_texture_index_scanned: bool,
    environment: PresentationEnvironment,
    gpu_particles_3d: Option<me_render::particle_3d_frame::GpuParticleRuntime3D>,
    window_particle_gpu: Option<particle_gpu::WindowParticles2D>,
    splash: Option<SplashOverlayState>,
}

enum PresentationEnvironment {
    Legacy { restore_project: bool },
    Project(Option<me_render::SceneEnvironment>),
}

type SceneSprites = HashMap<(Option<AssetGuid>, u32), HashMap<String, SpriteSample>>;

use me_ecs::bevy_ecs;

#[derive(bevy_ecs::prelude::Resource)]
pub(crate) struct InitialReflectionProbeScene(pub(crate) PathBuf);

fn sync_reflection_probe(app: &App, renderer: &mut SceneRenderer, project: &Path) {
    let runtime = app.world.get_resource::<me_script::SceneSwitchQueue>().filter(|queue| !queue.current.path.is_empty())
        .map(|queue| project.join(&queue.current.path));
    let scene = runtime.as_deref().or_else(|| app.world.get_resource::<InitialReflectionProbeScene>().map(|scene| scene.0.as_path()));
    let scene = scene.filter(|path| path.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        name.ends_with(".mscene.ron") || name.ends_with(".mscene.bin")
    }));
    if let Err(error) = renderer.set_scene_reflection_probe(scene) { tracing::warn!(%error, "Scene reflection probe unavailable"); }
}

pub(super) fn step_realtime_reflection_probes(world: &mut me_ecs::World, renderer: &mut SceneRenderer) {
    if let Some(mut pending) = world.get_resource_mut::<me_scene::PendingReflectionProbeRenders>() {
        for entity in pending.take() {
            renderer.request_reflection_probe_render(entity);
        }
    }
    if let Some(scene) = world.get_resource::<ExtractedScene>() {
        renderer.step_realtime_reflection_probes(scene);
    }
}

fn scene_revision(app: &App) -> u64 { app.world.get_resource::<me_script::SceneSwitchQueue>().map_or(0, |queue| queue.revision) }

fn has_component<T: me_ecs::bevy_ecs::prelude::Component>(world: &me_ecs::World) -> bool {
    let Some(id) = world.components().component_id::<T>() else { return false };
    world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id))
}

fn needs_render_textures(world: &mut me_ecs::World) -> bool {
    has_component::<me_render::CameraTargetTexture>(world)
        || (has_component::<UiImage>(world)
            && world.query::<&UiImage>().iter(world).any(UiImage::has_render_texture))
}

use me_scene::mesh_textures::runtime::refresh_extracted_mesh_textures;

pub struct SpriteSample {
    pub sprite: LoadedSprite,
    #[cfg_attr(not(any(test, feature = "qa-harness")), allow(dead_code))]
    pub atlas: Option<SpriteAtlasBinding>,
}

struct StagedPresentation {
    textures: StagedSpriteScene,
    sprites: SceneSprites,
    rigs: SpriteRigAssets2D,
    mesh_textures: MeshTextureBindings,
}

pub(crate) fn prepare_shared_sprite_parts(world: &mut me_ecs::World, project: &Path) -> Result<(), String> {
    if !has_component::<me_render::sprite_skin::SharedSpriteSkeleton2D>(world)
        && !has_component::<me_render::SpriteSkin2D>(world)
        && !world.get_resource::<SpritePartRuntime2D>().is_some_and(|runtime| !runtime.is_empty())
    {
        world.insert_resource(SpritePartRuntime2D::default());
        return Ok(());
    }
    SpritePartRuntime2D::prepare(world, project);
    let faults = world.resource::<SpritePartRuntime2D>().binding_faults();
    if faults.is_empty() { return Ok(()); }
    let details = serde_json::json!({ "code": "SpritePartPreflightFailed", "diagnostics": faults });
    Err(format!("shared Sprite preflight failed: {details}"))
}

impl Presentation {
    #[cfg(any(test, feature = "qa-harness"))]
    pub fn new(app: &mut App, gpu: Arc<GpuDevice>, format: wgpu::TextureFormat, project: &Path, legacy: Option<&Path>) -> Result<Self, String> {
        Self::with_startup(app, gpu, format, project, legacy, None, None)
    }

    pub(crate) fn with_startup(app: &mut App, gpu: Arc<GpuDevice>, format: wgpu::TextureFormat, project: &Path, legacy: Option<&Path>, text: Option<GlyphAtlas>, environment: Option<std::thread::JoinHandle<ProjectEnvironment>>) -> Result<Self, String> {
        Self::prepare(app, gpu, format, project, legacy, text, environment, &mut crate::StartupProfile::default())
    }

    pub(crate) fn prepare(app: &mut App, gpu: Arc<GpuDevice>, format: wgpu::TextureFormat, project: &Path, legacy: Option<&Path>, text: Option<GlyphAtlas>, environment: Option<std::thread::JoinHandle<ProjectEnvironment>>, startup: &mut crate::StartupProfile) -> Result<Self, String> {
        let mut renderer = SceneRenderer::with_project_startup(Arc::clone(&gpu), format, None);
        startup.mark("renderer");
        app.world.init_resource::<ExtractedScene>();
        let environment = if let Some(path) = legacy {
            crate::legacy_scene::load(app, &mut renderer, project, path)?;
            prepare_shared_sprite_parts(&mut app.world, project)?;
            startup.mark("legacy_scene");
            PresentationEnvironment::Legacy { restore_project: true }
        } else {
            let prepared = environment.and_then(|job| job.join().ok()).unwrap_or_else(|| startup.environment(project));
            let env = prepared.install(&mut app.world, &mut renderer, false);
            startup.mark("environment_upload");
            let mut extracted = app.world.resource_mut::<ExtractedScene>();
            if let Some(env) = env { extracted.env = env; } else { extracted.env.emissive_scale = 1.0; }
            drop(extracted);
            ProjectEnvironment::reapply_quality_environment(&mut app.world);
            PresentationEnvironment::Project(env)
        };
        sync_reflection_probe(app, &mut renderer, project);
        startup.mark("reflection_probe");
        let scan_rt = needs_render_textures(&mut app.world)
            || app.world.contains_resource::<me_script::SceneSwitchQueue>();
        let render_texture_index = if scan_rt {
            me_asset::RenderTextureAssetIndex::scan(project).map_err(|error| error.to_string())?
        } else {
            me_asset::RenderTextureAssetIndex::default()
        };
        if scan_rt {
            me_ui_bridge::render_texture::validate_player(&mut app.world, &render_texture_index)?;
        }
        let mut assets = None;
        let sprites = Self::load_scene_assets(app, &mut renderer, &mut assets, project, format == HEADLESS_FORMAT)?;
        crate::wave11_runtime::on_scene_loaded(&mut app.world, &mut renderer, project);
        crate::wave12_runtime::on_scene_loaded(&mut app.world, project);
        crate::wave13_runtime::on_scene_loaded(&mut app.world, project);
        startup.mark("scene_assets");
        let mut mesh_textures = MeshTextureBindings::default();
        mesh_textures.sync_startup(&mut app.world, &mut renderer, project)?;
        refresh_extracted_mesh_textures(&mut app.world);
        let mut surface_shaders = me_scene::mesh_surface_shader::Bindings::default();
        surface_shaders.sync(&mut app.world, project, 0);
        startup.mark("mesh_textures");
        let text = text.unwrap_or_else(|| Self::prepare_canvas_fonts(app, &gpu, project));
        startup.mark("fonts");
        app.world.insert_resource(me_scene::scene_switch::RenderDrivenSceneSwitch);
        app.world.init_resource::<me_scene::ScriptImageSpriteChanges>();
        app.world.init_resource::<me_scene::scene_switch::RuntimePrefabRenderChanges>();
        Ok(Self { renderer, gpu, scene_revision: scene_revision(app), sprites, text, primitives: Vec::new(), screen: None, spans: Vec::new(), assets, sprite_masks: SpriteMaskAssets::default(), mesh_textures, surface_shaders, project: project.to_path_buf(),
            render_textures: Default::default(), render_texture_index, render_texture_index_scanned: scan_rt, environment, gpu_particles_3d: None, window_particle_gpu: None, splash: None })
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn clear_project_env(&mut self) {
        match &mut self.environment {
            PresentationEnvironment::Legacy { restore_project } => *restore_project = false,
            PresentationEnvironment::Project(env) => *env = None,
        }
    }

    pub(crate) fn prepare_canvas_fonts(app: &mut App, gpu: &GpuDevice, project: &Path) -> GlyphAtlas {
        let (settings, issue) = me_project::ProjectFontSettings::load_state(project).for_runtime();
        if let Some(issue) = issue { tracing::warn!(%issue, "Player Canvas font settings use legacy fallback"); }
        let needs_fonts = settings.default_font.is_some()
            || !settings.fallback_fonts.is_empty()
            || has_component::<me_scene::UiText>(&app.world)
            || has_component::<me_scene::UiInputField>(&app.world)
            || has_component::<me_scene::UiDropdown>(&app.world)
            || has_component::<me_script::ScriptComponents>(&app.world)
            || app.world.contains_resource::<me_script::SceneSwitchQueue>();
        let fonts = if needs_fonts {
            me_asset::FontAssetIndex::scan(project).unwrap_or_else(|error| {
                tracing::warn!(%error, "Player Canvas font index is unavailable");
                me_asset::FontAssetIndex::default()
            })
        } else {
            me_asset::FontAssetIndex::default()
        };
        let mut text = GlyphAtlas::new(gpu, 2048);
        app.world.insert_resource(CanvasFontAssets::new(Arc::new(fonts), settings, gpu, &mut text));
        text
    }

    fn load_scene_assets(app: &mut App, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path, headless: bool) -> Result<SceneSprites, String> {
        me_scene::skinning_3d::preflight_skinning_3d(&mut app.world, project, Some(renderer)).map_err(|error| error.to_string())?;
        if has_component::<me_render::SpriteSkin2D>(&app.world) {
            SpriteRigAssets2D::prepare_player(&mut app.world, project, me_scene::scene_record_id).map_err(|faults| {
                let details = serde_json::json!({ "code": "SpriteSkinPreflightFailed", "diagnostics": faults });
                format!("SpriteSkin2D preflight failed: {details}")
            })?;
        } else {
            app.world.insert_resource(SpriteRigAssets2D::default());
        }
        Self::load_scene_2d_assets(&mut app.world, renderer, assets, project, headless)
    }

    fn load_scene_2d_assets(world: &mut me_ecs::World, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path, headless: bool) -> Result<SceneSprites, String> {
        Self::preflight_sprite_shapes(world, renderer, assets, project)?;
        if !world.contains_resource::<SpritePartRuntime2D>() { prepare_shared_sprite_parts(world, project)?; }
        let part_runtime = world.resource::<SpritePartRuntime2D>();
        let part_refs = part_runtime.sprite_references();
        let author_part_refs = part_runtime.author_sprite_references();
        let shared_members: std::collections::HashSet<_> = part_runtime.active_members().collect();
        let world_sprites: BTreeSet<_> = world.query::<(me_ecs::Entity, &SpriteRenderer)>().iter(world)
            .filter(|(entity, _)| !shared_members.contains(entity))
            .map(|(_, sprite)| SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id }).collect();
        let mask_images: BTreeSet<_> = world.query::<(&UiMask, &UiImage)>().iter(world).filter(|(mask, _)| mask.enabled)
            .map(|(_, image)| SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id }).collect();
        let mut authored = world_sprites.clone();
        authored.extend(world.query::<&UiImage>().iter(world).map(|image| SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id }));
        authored.retain(|reference| !reference.is_empty());
        let (animation_refs, animations) = match me_scene::scene_switch::take_checked_animation_sprites(world, project) {
            Some(frames) => (frames, None),
            None => {
                let animations = AnimationAssets2D::load(world, project)?;
                (animations.scene_sprite_references(world), Some(animations))
            }
        };
        authored.extend(part_refs.iter().cloned());
        authored.extend(animation_refs.iter().cloned());
        let mut sprites = HashMap::<(Option<AssetGuid>, u32), HashMap<String, SpriteSample>>::new();
        let used_tiles = authored_tile_references(world);
        let mut normal_keys = BTreeSet::new();
        if !authored.is_empty() || !used_tiles.is_empty() {
            let assets = assets.get_or_insert_with(|| SpriteAssets::open(project));
            if !used_tiles.is_empty() {
                let mut tiles = TileAssets::default();
                tiles.sync(project, renderer, assets, &used_tiles);
                tiles.preflight(&used_tiles)?;
                for reference in used_tiles.keys() { sprite_normals::add_tile_keys(&mut normal_keys, &tiles, reference); }
                #[cfg(any(test, feature = "qa-harness"))]
                if headless { crate::tilemap_capture::report(&tiles, &used_tiles); }
                #[cfg(not(any(test, feature = "qa-harness")))]
                let _ = headless;
            }
            let mut path_guids = HashMap::new();
            for reference in authored {
                let animation = animation_refs.contains(&reference);
                let world_sprite = world_sprites.contains(&reference);
                let part = part_refs.contains(&reference);
                let result = assets.as_mut().map_err(|error| error.clone()).and_then(|assets| assets.resolve_with_binding(renderer, &reference));
                let (sprite, atlas) = match result {
                    Ok(sample) => sample,
                    Err(error) if animation => return Err(format!("2D animation Sprite preflight: {:?} slice #{} ({}): {error}", reference.guid, reference.slice_id, reference.path)),
                    Err(error) if world_sprite => return Err(error),
                    Err(error) if author_part_refs.contains(&reference) => return Err(format!("shared Sprite part source {reference:?}: {error}")),
                    Err(error) if part => {
                        world.resource_mut::<SpritePartRuntime2D>().reject_unavailable_source(&reference, error);
                        continue;
                    }
                    Err(_) if mask_images.contains(&reference) => continue,
                    Err(error) => {
                        tracing::warn!(path = %reference.path, slice = reference.slice_id, %error, "Canvas Image uses its missing-source checkerboard");
                        continue;
                    }
                };
                renderer.bind_sprite_asset(sprite);
                if world_sprite || animation || part { normal_keys.insert(sprite.key); }
                if reference.guid.is_none() { path_guids.insert(reference.path.clone(), sprite.key.guid); }
                sprites.entry((reference.guid, reference.slice_id)).or_default().insert(reference.path, SpriteSample { sprite, atlas });
            }
            for mut sprite in world.query::<&mut SpriteRenderer>().iter_mut(world) {
                if sprite.sprite_guid.is_none() && let Some(&guid) = path_guids.get(&sprite.sprite_path) {
                    sprite.sprite_guid = Some(guid);
                }
            }
        }
        CanvasInlineSpriteAssets::sync(world, renderer, assets, project, None);
        me_ui_bridge::CanvasRawImageAssets::sync(world, renderer, project);
        CanvasMaskAssets::sync(world, renderer, assets, project);
        me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::sync(world, renderer, assets, project, None);
        particles::preflight(world, renderer, assets, project)?;
        if let Some(Ok(assets)) = assets.as_mut() { sprite_normals::preflight(renderer, assets, normal_keys); }
        if let Some(animations) = animations && !world.contains_resource::<AnimationRuntime2D>() {
            AnimationRuntime2D::begin(world, animations);
        }
        Ok(sprites)
    }

    fn preflight_sprite_shapes(world: &mut me_ecs::World, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path) -> Result<(), String> {
        for (entity, name, shape) in world.query::<(me_ecs::Entity, Option<&SceneName>, &SpriteShape2D)>().iter(world) {
            for (channel, reference) in shape.sprite_references() {
                let (sprite, _) = assets.get_or_insert_with(|| SpriteAssets::open(project)).as_mut().map_err(|error| error.clone())
                    .and_then(|assets| assets.resolve_with_binding(renderer, &reference)).map_err(|error| {
                        let name = name.map_or("<unnamed>", |name| name.0.as_str());
                        format!("SpriteShape2D preflight failed for {name:?} ({entity:?}), channel {channel:?}, GUID {:?}, path {:?}, slice_id {}: {error}", reference.guid, reference.path, reference.slice_id)
                    })?;
                renderer.bind_sprite_asset(sprite);
            }
        }
        Ok(())
    }

    pub(crate) fn advance_scene(&mut self, app: &mut App) -> Result<bool, String> {
        self.advance_scene_with(app, || Ok(()))
    }

    pub(crate) fn advance_scene_with(&mut self, app: &mut App, after_warmup: impl FnOnce() -> Result<(), String>) -> Result<bool, String> {
        let main_environment = app.world.resource::<ExtractedScene>().env;
        let mut prepared = None;
        let change = crate::scene_switch::advance_with(&mut app.world, |scratch, project| {
            let staged = self.stage_scene(scratch, project)?;
            after_warmup()?;
            prepared = Some(staged);
            Ok(())
        });
        let Some(kind) = change else { return Ok(false); };
        self.commit_scene(app, prepared.expect("scene resources prepared before commit"));
        if kind == me_scene::scene_switch::SceneChangeKind::Single {
            self.restore_project_environment(app);
            sync_reflection_probe(app, &mut self.renderer, &self.project);
            me_scene::skinning_3d::preflight_skinning_3d(&mut app.world, &self.project, Some(&mut self.renderer)).map_err(|error| error.to_string())?;
            crate::wave11_runtime::on_scene_loaded(&mut app.world, &mut self.renderer, &self.project);
            crate::wave12_runtime::on_scene_loaded(&mut app.world, &self.project);
            crate::wave13_runtime::on_scene_loaded_with_mode(&mut app.world, &self.project, false);
        } else {
            // Additive unload clears the extracted snapshot along with the removed draws.
            app.world.resource_mut::<ExtractedScene>().env = main_environment;
            me_scene::skinning_3d::sync_skinning_3d(&mut app.world, &self.project, Some(&mut self.renderer));
            crate::wave11_runtime::sync_terrain_colliders(&mut app.world);
            crate::wave12_runtime::on_scene_loaded(&mut app.world, &self.project);
            crate::wave13_runtime::on_scene_loaded_with_mode(&mut app.world, &self.project, true);
        }
        self.mesh_textures.apply(&mut app.world);
        refresh_extracted_mesh_textures(&mut app.world);
        self.surface_shaders.sync(&mut app.world, &self.project, 0);
        Ok(true)
    }

    fn stage_scene(&mut self, scratch: &mut me_ecs::World, project: &Path) -> Result<StagedPresentation, String> {
        let needs_rt = needs_render_textures(scratch);
        if needs_rt && !self.render_texture_index_scanned {
            self.render_texture_index = me_asset::RenderTextureAssetIndex::scan(project).map_err(|error| error.to_string())?;
            self.render_texture_index_scanned = true;
        }
        if needs_rt {
            me_ui_bridge::render_texture::validate_player(scratch, &self.render_texture_index)?;
        }
        let mut mesh_textures = self.mesh_textures.clone();
        mesh_textures.stage(scratch, &mut self.renderer, project)?;
        let mut sprites = None;
        let checked = me_scene::scene_switch::take_checked_sprite_assets(scratch, project);
        let textures = self.renderer.stage_sprite_scene_with_assets(project, self.assets.as_ref().and_then(|assets| assets.as_ref().ok()), checked, |renderer, assets| {
            sprites = Some(Self::load_scene_2d_assets(scratch, renderer, assets, project, false)?);
            me_ui_bridge::scene_sprite_warmup::prepare_world_masks(scratch, renderer, assets);
            Ok(())
        })?;
        let rigs = scratch.remove_resource::<SpriteRigAssets2D>().expect("preflight prepared Sprite rigs");
        Ok(StagedPresentation { textures, sprites: sprites.expect("prepared scene sprites"), rigs, mesh_textures })
    }

    fn commit_scene(&mut self, app: &mut App, staged: StagedPresentation) {
        self.end_window_particle_gpu(app, "Scene changed");
        let StagedPresentation { textures, sprites, rigs, mesh_textures } = staged;
        rigs.install_prepared(&mut app.world, me_scene::scene_record_id);
        mesh_textures.apply(&mut app.world);
        self.mesh_textures = mesh_textures;
        for mut sprite in app.world.query::<&mut SpriteRenderer>().iter_mut(&mut app.world) {
            if sprite.sprite_guid.is_none() && let Some(sample) = sprites.get(&(None, sprite.sprite_slice_id)).and_then(|paths| paths.get(&sprite.sprite_path)) {
                sprite.sprite_guid = Some(sample.sprite.key.guid);
            }
        }
        self.assets = self.renderer.commit_sprite_scene(textures);
        self.sprites = sprites;
        self.clear_scene_mask_bindings(app);
        self.render_textures.invalidate();
        self.scene_revision = scene_revision(app);
        self.sync_canvas_mask_assets(app);
    }

    fn restore_project_environment(&mut self, app: &mut App) {
        if let PresentationEnvironment::Legacy { restore_project } = self.environment {
            let env = if restore_project {
                ProjectEnvironment::load(&self.project).install(&mut app.world, &mut self.renderer, true)
            } else {
                self.renderer.reset_default_environment();
                None
            };
            self.environment = PresentationEnvironment::Project(env);
        }
        if let PresentationEnvironment::Project(Some(env)) = self.environment {
            app.world.resource_mut::<ExtractedScene>().env = env;
            ProjectEnvironment::reapply_quality_environment(&mut app.world);
        }
    }

    fn clear_scene_mask_bindings(&mut self, app: &mut App) {
        self.sprite_masks = SpriteMaskAssets::default();
        app.world.remove_resource::<CanvasInlineSpriteAssets>();
        app.world.remove_resource::<CanvasMaskAssets>();
        app.world.remove_resource::<me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets>();
    }

    pub(crate) fn sync_replaced_scene(&mut self, app: &mut App) -> Result<bool, String> {
        let revision = scene_revision(app);
        if self.scene_revision == revision { return Ok(false); }
        self.end_window_particle_gpu(app, "Scene changed");
        self.renderer.reset_sprite_assets();
        self.assets = None;
        self.clear_scene_mask_bindings(app);
        self.sprites = Self::load_scene_assets(app, &mut self.renderer, &mut self.assets, &self.project, false)?;
        let mut mesh_textures = self.mesh_textures.clone();
        mesh_textures.stage(&mut app.world, &mut self.renderer, &self.project)?;
        mesh_textures.apply(&mut app.world);
        self.mesh_textures = mesh_textures;
        refresh_extracted_mesh_textures(&mut app.world);
        self.surface_shaders.sync(&mut app.world, &self.project, 0);
        self.restore_project_environment(app);
        sync_reflection_probe(app, &mut self.renderer, &self.project);
        crate::wave11_runtime::on_scene_loaded(&mut app.world, &mut self.renderer, &self.project);
        crate::wave12_runtime::on_scene_loaded(&mut app.world, &self.project);
        crate::wave13_runtime::on_scene_loaded(&mut app.world, &self.project);
        self.scene_revision = revision;
        Ok(true)
    }

    /// Frame evidence reads the same evaluated mesh and Sprite binding as the world pass.
    #[cfg(any(test, feature = "qa-harness"))]
    pub fn sprite_skin_evaluation(&self, app: &App, entity: me_ecs::Entity) -> Option<me_render::sprite_skin::SpriteSkinEvaluation2D> {
        self.renderer.evaluate_sprite_skin(app.world.resource::<ExtractedScene>(), entity)
    }

    pub fn sprite_sample(&self, guid: Option<AssetGuid>, path: &str, slice_id: u32) -> Option<&SpriteSample> {
        self.sprites.get(&(guid, slice_id)).and_then(|paths| paths.get(path))
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn set_replay_atlas_draw_filter(&mut self, reference: &SpriteReference, filter: me_asset::SpriteFilterMode) -> Result<me_gpu::QuadFilter, String> {
        let assets = self.assets.as_mut().ok_or("Player Canvas Sprite assets are unpublished")?.as_mut().map_err(|error| error.clone())?;
        assets.set_atlas_draw_filter(reference, filter)?;
        let (sprite, atlas) = assets.resolve_with_binding(&mut self.renderer, reference)?;
        if atlas.is_none() { return Err("Player Canvas draw binding did not use the atlas".into()); }
        self.renderer.bind_sprite_asset(sprite);
        self.sprites.entry((reference.guid, reference.slice_id)).or_default().insert(reference.path.clone(), SpriteSample { sprite, atlas });
        Ok(sprite.texture.filter)
    }

    fn prepare_canvas(&mut self, app: &App, gpu: &GpuDevice) {
        let canvas = app.world.resource::<CanvasRuntime>();
        let frame = canvas.frame();
        self.screen = app.world.get_resource::<PlayerScreenPlan>().and_then(|plan| plan.0.clone());
        self.primitives.clear();
        self.spans.clear();
        if frame.nodes.is_empty() {
            return;
        }
        self.text.begin_frame();
        frame.prepare_font_atlas(gpu, &mut self.text);
        let sprites = &self.sprites;
        let resolve = |guid, path: &str, slice_id| sprites.get(&(guid, slice_id)).and_then(|paths| paths.get(path)).map(|sample| sample.sprite.texture);
        frame.with_layout_text(|text| {
            if self.screen.is_some() {
                canvas.append_screen_primitives(&app.world, gpu, &mut self.text, text, resolve, &mut self.primitives, &mut self.spans);
            } else { canvas.append_primitives(&app.world, gpu, &mut self.text, text, resolve, &mut self.primitives); }
        });
    }

    fn prepare_particles_3d(&mut self, app: &mut App) -> Result<ParticleDrawFrame3D, String> {
        if !app.world.contains_resource::<ParticleRuntime3D>() { return Ok(ParticleDrawFrame3D::default()); }
        let mut emitters = app.world.query::<(me_ecs::Entity, &me_vfx::ParticleSystem3D, Option<&me_vfx::ParticleModules3D>, Option<&me_ecs::HierarchyOrder>, Option<&me_ecs::WorldTransform>)>();
        if emitters.iter(&app.world).next().is_none() {
            if let Some(gpu_rt) = self.gpu_particles_3d.as_mut().filter(|rt| rt.has_active_emitters()) {
                gpu_rt.reset(0);
            }
            return Ok(ParticleDrawFrame3D::default());
        }
        let mut hierarchy = SystemState::<me_ecs::SceneHierarchy>::new(&mut app.world);
        let hierarchy = hierarchy.get(&app.world).expect("SceneHierarchy only reads optional components");
        let inputs: Vec<_> = emitters.iter(&app.world).map(|(entity, config, modules, order, transform)| (
            entity.to_bits(), order.map_or(u32::MAX, |o| o.0), hierarchy.is_active(entity),
            config.clone(), modules.cloned(), transform.map_or(me_base::Mat4::ZERO, me_ecs::WorldTransform::to_mat4),
        )).collect();
        let gpu = &self.gpu;
        let gpu_rt = self.gpu_particles_3d.get_or_insert_with(|| {
            me_render::particle_3d_frame::GpuParticleRuntime3D::new(Arc::clone(gpu), 0, Default::default())
        });
        let renderer = &mut self.renderer;
        let assets = &mut self.assets;
        let project = &self.project;
        let owned_changed = app.world.resource_scope(|_, mut runtime: me_ecs::bevy_ecs::prelude::Mut<ParticleRuntime3D>| {
            let refs: Vec<_> = inputs.iter().map(|(key, order, active, config, modules, world)| {
                me_render::particle_3d_frame::EmitterSyncInput3D {
                    key: *key, hierarchy_order: *order, hierarchy_active: *active,
                    config, modules: modules.as_ref(), world_transform: *world,
                }
            }).collect();
            gpu_rt.sync_and_step(gpu, &mut runtime, &refs, |reference| {
                let assets = assets.get_or_insert_with(|| SpriteAssets::open(project)).as_mut().map_err(|error| error.clone())?;
                assets.resolve(renderer, reference).map(|sprite| sprite.texture)
            })
        })?;
        if owned_changed { me_vfx::sync_particle_simulation_3d(&mut app.world); }
        let simulation = app.world.resource::<ParticleRuntime3D>().simulation();
        let cpu_frame = if simulation.emitters().next().is_some() {
            ParticleDrawFrame3D::prepare_resolving(simulation, ParticleSpritePolicy::Player, |reference| {
                let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&self.project)).as_mut().map_err(|error| error.clone())?;
                assets.resolve(&mut self.renderer, reference).map(|sprite| sprite.texture)
            })?
        } else {
            ParticleDrawFrame3D::default()
        };
        if gpu_rt.has_active_emitters() {
            let target_size = app.world.get_resource::<PlayerScreenPlan>()
                .and_then(|plan| plan.0.as_ref())
                .map(|screen| screen.plan.target().size)
                .or_else(|| app.world.get_resource::<CanvasRuntime>().and_then(|c| c.frame().view()).map(|v| [v.viewport.target_size[0].max(1), v.viewport.target_size[1].max(1)]))
                .unwrap_or([1280, 720]);
            let scene = app.world.resource::<ExtractedScene>();
            if let Some(cam) = self.renderer.frame_camera(scene, target_size) {
                let draws = gpu_rt.build_draws(gpu, cam.view, cam.view_proj);
                return Ok(cpu_frame.with_gpu_draws(draws));
            }
        }
        Ok(cpu_frame)
    }

    fn replan_particle_screen(app: &mut App, frame: &ParticleDrawFrame3D) -> Option<Arc<CanvasScreenPresentation>> {
        // Canvas may already have built a 2D camera stack before the 3D draw frame was ready.
        let screen = app.world.get_resource::<PlayerScreenPlan>()?.0.as_ref()?;
        if frame.is_empty() || screen.plan.mode() != me_render::CameraStackMode2D::Stacked { return None; }
        let target = screen.plan.target();
        let mut scene = app.world.resource::<ExtractedScene>().clone();
        scene.particle_draws_3d = frame.clone();
        CanvasScreenPresentation::build(&mut app.world, &scene, target)
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn particle_3d_cameras(&mut self, app: &mut App, target_size: [u32; 2]) -> Result<Vec<ParticleReportCamera>, String> {
        let frame = self.prepare_particles_3d(app)?;
        let gpu_quads = self.gpu_particles_3d.as_mut()
            .filter(|rt| rt.has_active_emitters())
            .and_then(|rt| rt.read_stats_exact().ok())
            .map_or(0usize, |stats| stats.values().map(|c| c.quads as usize).sum());
        let replanned = Self::replan_particle_screen(app, &frame);
        let scene = app.world.resource::<ExtractedScene>();
        let camera_row = |entity: Option<me_ecs::Entity>, camera: me_render::ExtractedCamera| {
            let submitted_quads = if frame.is_empty() { 0 } else {
                let view = ExtractedScene { camera, active_camera: entity, particle_draws_3d: frame.clone(), ..scene.clone() };
                self.renderer.frame_camera(&view, target_size).map_or(0, |camera| frame.submitted_quads_for_frame(&camera)) + gpu_quads
            };
            ParticleReportCamera { entity_id: entity.and_then(|entity| me_scene::scene_record_id(&app.world, entity)), submitted_quads }
        };
        if let Some(screen) = replanned.as_deref().or_else(|| app.world.get_resource::<PlayerScreenPlan>().and_then(|plan| plan.0.as_deref())) {
            return Ok(screen.plan.members().iter().map(|member| camera_row(member.entity(), member.extracted_camera())).collect());
        }
        Ok(vec![camera_row(scene.active_camera, scene.camera)])
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn glyph_upload_count(&self) -> u64 { self.text.upload_count() }

    pub(crate) fn prepare_frame(&mut self, app: &mut App, gpu: &GpuDevice) -> Result<(), String> {
        let profile = Phase::PresentationPrepare.enter();
        let asset_sync = profile.enter_detail(Phase::PresentationAssetSync);
        let scene_changed = self.sync_replaced_scene(app)?;
        let prefab_changed = self.sync_runtime_prefab_assets(app);
        self.mesh_textures.sync(&mut app.world, &mut self.renderer, &self.project)?;
        refresh_extracted_mesh_textures(&mut app.world);
        self.surface_shaders.sync(&mut app.world, &self.project, 0);
        drop(asset_sync);
        let particle_prep = profile.enter_detail(Phase::PresentationParticles);
        let particles_3d = self.prepare_particles_3d(app)?;
        let replanned = Self::replan_particle_screen(app, &particles_3d);
        let screen_changed = replanned.is_some();
        if let Some(screen) = replanned {
            CanvasScreenPresentation::report_diagnostics(&mut app.world, Some(&screen));
            app.world.insert_resource(PlayerScreenPlan(Some(screen)));
        }
        drop(particle_prep);
        let asset_sync = profile.enter_detail(Phase::PresentationAssetSync);
        self.renderer.sync_sprite_shape_assets(&mut app.world, &mut self.assets, &self.project);
        let masks_changed = self.sync_canvas_mask_assets(app);
        drop(asset_sync);
        let particle_prep = profile.enter_detail(Phase::PresentationParticles);
        let particles = ParticleDrawFrame2D::prepare(app.world.resource::<ExtractedParticles2D>(), &mut self.renderer, &mut self.assets,
            &self.project, ParticleSpritePolicy::Player, |_| true).map_err(|err| err.to_string())?;
        drop(particle_prep);
        let asset_sync = profile.enter_detail(Phase::PresentationAssetSync);
        let references = app.world.resource::<ExtractedScene>().sprite_masks.iter().map(|mask| mask.authored.reference());
        self.sprite_masks.sync(&self.project, &mut self.renderer, &mut self.assets, references, SceneRenderer::bind_sprite_mask_sample,
            |warning| tracing::debug!("{warning}"));
        drop(asset_sync);
        let clock = tile_animation_clock(&app.world);
        {
            let mut scene = app.world.resource_mut::<ExtractedScene>();
            scene.particle_draws_2d = particles;
            scene.particle_draws_3d = particles_3d;
            scene.tilemaps.set_animation_clock(Some(clock));
        }
        step_realtime_reflection_probes(&mut app.world, &mut self.renderer);
        let render_textures = profile.enter_detail(Phase::PresentationRenderTextures);
        let has_rt = needs_render_textures(&mut app.world);
        if has_rt || app.world.contains_resource::<me_render::RenderTextureFrameState>() {
            let scanned_now = has_rt && !self.render_texture_index_scanned;
            if scanned_now {
                self.render_texture_index = me_asset::RenderTextureAssetIndex::scan(&self.project).map_err(|error| error.to_string())?;
                self.render_texture_index_scanned = true;
            }
            let scene = app.world.resource::<ExtractedScene>().clone();
            let frame = app.world.resource::<me_app::Time>().frame_count;
            if scene_changed || prefab_changed || scanned_now {
                me_ui_bridge::render_texture::validate_player(&mut app.world, &self.render_texture_index)?;
                self.render_textures.invalidate();
            }
            let sprites = &self.sprites;
            let viewport = app.world.resource::<CanvasRuntime>().frame().view().map_or_else(|| me_ui_bridge::CanvasViewport::from_target(0, 0, 1.0), |view| view.viewport);
            self.render_textures.prepare(&mut app.world, &scene, &mut self.renderer, gpu, &mut self.text,
                |guid, path, slice| sprites.get(&(guid, slice))?.get(path).map(|sample| sample.sprite.texture),
                &self.render_texture_index, frame, true, None, viewport);
            let target = app.world.get_resource::<PlayerScreenPlan>().and_then(|plan| plan.0.as_ref()).map(|screen| screen.plan.target());
            if let Some(target) = target {
                let screen = CanvasScreenPresentation::build(&mut app.world, &scene, target);
                app.world.insert_resource(PlayerScreenPlan(screen));
            }
        }
        drop(render_textures);
        let _canvas = profile.enter_detail(Phase::PresentationCanvas);
        if (scene_changed || prefab_changed || masks_changed || screen_changed || has_rt) && let Some(view) = app.world.resource::<CanvasRuntime>().frame().view() {
            app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| layout_canvas(world, &mut canvas, view));
        }
        self.prepare_canvas(app, gpu);
        Ok(())
    }

    fn cache_sprite_reference(&mut self, reference: &SpriteReference) -> Result<LoadedSprite, String> {
        if let Some(sample) = self.sprite_sample(reference.guid, &reference.path, reference.slice_id) { return Ok(sample.sprite); }
        let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&self.project));
        let (sprite, atlas) = assets.as_mut().map_err(|error| error.clone())?.resolve_with_binding(&mut self.renderer, reference)?;
        self.renderer.bind_sprite_asset(sprite);
        self.sprites.entry((reference.guid, reference.slice_id)).or_default().insert(reference.path.clone(), SpriteSample { sprite, atlas });
        Ok(sprite)
    }

    fn sync_runtime_prefab_assets(&mut self, app: &mut App) -> bool {
        let world = &mut app.world;
        let Some(mut pending) = world.get_resource_mut::<me_scene::scene_switch::RuntimePrefabRenderChanges>() else { return false; };
        let mut entities = Vec::new();
        let mut sprite_refs = BTreeSet::new();
        for (mut added, sprites) in std::mem::take(&mut pending.0) {
            added.retain(|&entity| world.get_entity(entity).is_ok());
            if added.is_empty() { continue; }
            entities.extend(added);
            sprite_refs.extend(sprites);
        }
        if entities.is_empty() { return false; }
        let has_sprite_skin = entities.iter().any(|&entity| world.get::<me_render::SpriteSkin2D>(entity).is_some());
        if has_sprite_skin {
            SpriteRigAssets2D::sync_with_ids(world, &self.project, me_scene::scene_record_id);
            if let Some(parts) = world.get_resource::<SpritePartRuntime2D>() { sprite_refs.extend(parts.sprite_references()); }
        }
        let mut refresh = has_sprite_skin;
        if entities.iter().any(|&entity| world.get::<me_render::SkinnedMesh3D>(entity).is_some() || world.get::<me_scene::skinning_3d::StaticMesh3D>(entity).is_some()) {
            refresh |= me_scene::skinning_3d::sync_skinning_3d(world, &self.project, Some(&mut self.renderer));
        }
        let mut normal_keys = BTreeSet::new();
        if entities.iter().any(|&entity| world.get::<me_ecs::tilemap::Tilemap>(entity).is_some()) {
            let used_tiles = authored_tile_references(world);
            let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&self.project));
            let mut tiles = TileAssets::default();
            tiles.sync(&self.project, &mut self.renderer, assets, &used_tiles);
            for reference in used_tiles.keys() { sprite_normals::add_tile_keys(&mut normal_keys, &tiles, reference); }
        }
        for entity in entities {
            if let Some(image) = world.get::<UiImage>(entity) { self.cache_image_sprite(image); }
            let Some(sprite) = world.get::<SpriteRenderer>(entity) else { continue; };
            let reference = SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id };
            if reference.is_empty() { continue; }
            match self.cache_sprite_reference(&reference) {
                Ok(sprite) => {
                    normal_keys.insert(sprite.key);
                    if reference.guid.is_none() {
                        world.get_mut::<SpriteRenderer>(entity).expect("spawned SpriteRenderer").sprite_guid = Some(sprite.key.guid);
                        refresh = true;
                    }
                }
                Err(error) => tracing::warn!(path = %reference.path, %error, "runtime Prefab Sprite is unavailable"),
            }
        }
        for reference in sprite_refs {
            match self.cache_sprite_reference(&reference) {
                Ok(sprite) => { normal_keys.insert(sprite.key); }
                Err(error) => tracing::warn!(path = %reference.path, %error, "runtime Prefab animation or Sprite part is unavailable"),
            }
        }
        if let Some(Ok(assets)) = self.assets.as_mut() { sprite_normals::preflight(&mut self.renderer, assets, normal_keys); }
        if refresh {
            app.tick_edit_only();
            let scene = app.world.resource::<ExtractedScene>();
            let target = app.world.get_resource::<PlayerScreenPlan>().and_then(|plan| plan.0.as_ref()).map(|screen| screen.plan.target());
            if let Some(target) = target {
                let scene = scene.clone();
                let screen = CanvasScreenPresentation::build(&mut app.world, &scene, target);
                app.world.insert_resource(PlayerScreenPlan(screen));
            }
        }
        true
    }

    fn cache_image_sprite(&mut self, image: &UiImage) {
        let reference = SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id };
        if !reference.is_empty() && let Err(error) = self.cache_sprite_reference(&reference) {
            tracing::warn!(path = %reference.path, slice = reference.slice_id, %error, "script Canvas Image uses its missing-source checkerboard");
        }
    }

    fn sync_script_image_sprites(&mut self, world: &mut me_ecs::World) {
        let Some(mut pending) = world.get_resource_mut::<me_scene::ScriptImageSpriteChanges>() else { return; };
        if pending.0.is_empty() { return; }
        // Resolve only the final reference for each changed entity, after callback commit.
        for entity in std::mem::take(&mut pending.0) {
            if let Some(image) = world.get::<UiImage>(entity) { self.cache_image_sprite(image); }
        }
    }

    pub(crate) fn sync_canvas_mask_assets(&mut self, app: &mut App) -> bool {
        self.sync_script_image_sprites(&mut app.world);
        // Inline and state Sprites change paint only. The return value requests a mask layout rebuild.
        CanvasInlineSpriteAssets::sync(&mut app.world, &mut self.renderer, &mut self.assets, &self.project, None);
        me_ui_bridge::CanvasRawImageAssets::sync(&mut app.world, &mut self.renderer, &self.project);
        let masks_changed = CanvasMaskAssets::sync(&mut app.world, &mut self.renderer, &mut self.assets, &self.project);
        me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::sync(&mut app.world, &mut self.renderer, &mut self.assets, &self.project, None);
        masks_changed
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn tilemap_chunk_stats(&self) -> &[TilemapChunkStats] { self.renderer.tilemap_chunk_stats() }

    pub(crate) fn scene_renderer(&mut self) -> &mut SceneRenderer { &mut self.renderer }

    pub(crate) fn render_profiled(&mut self, app: &mut App, gpu: &GpuDevice, target: FrameTarget<'_>,
        sink: &mut me_render::gpu_profiler::LiveGpuTimingSink<'_>,
    ) -> Result<me_render::Frame2dStats, String> {
        self.prepare_frame(app, gpu)?;
        if let Some(mirror) = &mut self.window_particle_gpu
            && let Err(reason) = mirror.prepare(&mut app.world, &self.gpu, &mut self.renderer)
        {
            self.end_window_particle_gpu(app, &reason);
        }
        self.apply_splash_overlay(target.size);
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: Some(&self.text) };
        let stats = if let Some(screen) = &self.screen {
            let scene = app.world.resource::<ExtractedScene>();
            screen.with_draws(scene, canvas.primitives, &self.spans, canvas.glyph_atlas, |input| self.renderer.render_camera_stack_2d_profiled(input, target, sink, None))
                .map(|stats| stats.frame_2d()).map_err(|err| err.to_string())?
        } else {
            self.renderer.render_frame_with_live_gpu_timings(app.world.resource::<ExtractedScene>(), target, canvas, me_render::Lighting2DPreview::Enabled, sink)
        };
        if let Some(mirror) = &mut self.window_particle_gpu { mirror.report_draw(stats.gpu_particle_indirect); }
        Ok(stats)
    }

    pub(crate) fn begin_window_particle_gpu(&mut self, app: &mut App, selection: &ParticleGpu2DSelection, window_capture: bool) {
        let result = if window_capture {
            Err("Native window capture uses CPU".into())
        } else if self.gpu.caps.is_software {
            Err("Software graphics adapters use CPU particles".into())
        } else {
            particle_gpu::WindowParticles2D::begin_selection(&mut app.world, selection)
        };
        match result {
            Ok(mirror) => self.window_particle_gpu = mirror,
            Err(reason) => {
                if !selection.is_none() {
                    tracing::info!(?selection, %reason, "Desktop 2D particles use CPU");
                }
            }
        }
    }

    pub(crate) fn set_splash(&mut self, splash: Option<SplashOverlayState>) { self.splash = splash; }
    pub(crate) fn has_splash(&self) -> bool { self.splash.is_some() }
    pub(crate) fn skip_splash(&mut self) {
        if let Some(splash) = &mut self.splash { splash.skip(); }
        self.splash = None;
    }
    pub(crate) fn tick_splash(&mut self, dt: f32) {
        if let Some(splash) = &mut self.splash && !splash.tick(dt) { self.splash = None; }
    }
    fn apply_splash_overlay(&mut self, size: [u32; 2]) {
        if let Some(splash) = &self.splash {
            splash.append_overlay(size, &mut self.primitives, &mut self.spans, self.screen.is_some());
        }
    }

    fn end_window_particle_gpu(&mut self, app: &mut App, reason: &str) {
        if let Some(mirror) = self.window_particle_gpu.take() { mirror.end(&mut app.world, reason); }
    }

    pub(crate) fn render_window(&mut self, app: &mut App, gpu: &GpuDevice, target: FrameTarget<'_>) -> Result<(), String> {
        self.prepare_frame(app, gpu)?;
        if let Some(mirror) = &mut self.window_particle_gpu
            && let Err(reason) = mirror.prepare(&mut app.world, &self.gpu, &mut self.renderer)
        {
            self.end_window_particle_gpu(app, &reason);
        }
        self.apply_splash_overlay(target.size);
        let stats = self.render_prepared(app, target)?;
        if let Some(mirror) = &mut self.window_particle_gpu { mirror.report_draw(stats.gpu_particle_indirect); }
        Ok(())
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn render_with_stats(&mut self, app: &mut App, gpu: &GpuDevice, target: FrameTarget<'_>) -> Result<me_render::Frame2dStats, String> {
        self.prepare_frame(app, gpu)?;
        self.render_prepared(app, target)
    }

    fn render_prepared(&mut self, app: &mut App, target: FrameTarget<'_>) -> Result<me_render::Frame2dStats, String> {
        let scene = app.world.resource::<ExtractedScene>();
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: Some(&self.text) };
        if let Some(screen) = &self.screen {
            return screen.with_draws(scene, canvas.primitives, &self.spans, canvas.glyph_atlas, |input| self.renderer.render_camera_stack_2d(input, target))
                .map(|stats| stats.frame_2d()).map_err(|err| err.to_string());
        }
        Ok(self.renderer.render_frame_with_draws(scene, target, canvas))
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn flush_occlusion_stats(&mut self) -> me_render::OcclusionFrameStats {
        self.renderer.flush_occlusion_stats()
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn capture(&mut self, app: &mut App, gpu: &GpuDevice, width: u32, height: u32) -> Result<(Vec<u8>, me_render::CaptureStats), String> {
        self.prepare_frame(app, gpu)?;
        let scene = app.world.resource::<ExtractedScene>();
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: Some(&self.text) };
        if let Some(screen) = &self.screen {
            if screen.plan.target().size != [width, height] { return Err("Canvas screen plan size changed before capture".into()); }
            return screen.with_draws(scene, canvas.primitives, &self.spans, canvas.glyph_atlas, |input| self.renderer.render_headless_camera_stack_2d(input));
        }
        self.renderer.render_headless_capture_with_draws(scene, width, height, canvas)
            .map_err(|err| format!("capture {width}x{height}: {err}"))
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn prepared_extracted_scene(&self, app: &App) -> ExtractedScene {
        let mut scene = app.world.resource::<ExtractedScene>().clone();
        if let Some(member) = self.screen.as_ref().and_then(|screen| screen.plan.members().first()) {
            scene.active_camera = member.entity();
            scene.camera = member.extracted_camera();
        }
        scene
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn capture_lod_draws(&mut self, app: &mut App, gpu: &GpuDevice, size: [u32; 2], viewport: FrameDebugTarget)
        -> Result<(Vec<u8>, me_render::lod_draw_evidence::LodFrameDrawEvidence), String>
    {
        self.prepare_frame(app, gpu)?;
        let [width, height] = size;
        let output = me_gpu::OffscreenCaptureTarget::try_new(gpu, width, height).map_err(|error| error.to_string())?;
        let scene = app.world.resource::<ExtractedScene>();
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: Some(&self.text) };
        let evidence = if viewport == FrameDebugTarget::GameView && let Some(screen) = &self.screen {
            if screen.plan.target().size != size { return Err("Canvas screen plan size changed before LOD capture".into()); }
            let depth = screen.plan.target().has_depth.then(|| gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("LOD Player capture depth"), size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
            }).create_view(&Default::default()));
            let target = FrameTarget { color: &output.view, depth: depth.as_ref(), size, format: output.format };
            let (_, evidence) = screen.with_draws(scene, canvas.primitives, &self.spans, canvas.glyph_atlas,
                |input| self.renderer.render_camera_stack_2d_with_draw_evidence(input, target, None)).map_err(|error| error.to_string())?;
            evidence
        } else {
            let target = FrameTarget { color: &output.view, depth: None, size, format: output.format };
            let preview = if viewport == FrameDebugTarget::SceneView { me_render::Lighting2DPreview::Scene { enabled: true } } else { me_render::Lighting2DPreview::Enabled };
            self.renderer.render_frame_with_draw_evidence(scene, target, canvas, viewport, preview, None).1
        };
        let rgba = output.readback_rgba8(gpu).map_err(|error| error.to_string())?;
        Ok((rgba, evidence))
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn capture_frame_debug(&mut self, app: &mut App, gpu: &GpuDevice, size: [u32; 2], requested: Option<u32>, dir: &Path) -> Result<(), String> {
        let mut session = self.freeze_frame(app, gpu, size)?;
        let (rgba, size, step, last) = self.replay_frame_debug(gpu, &mut session, requested)?;
        crate::frame_debug_capture::write(dir, session.report(), &rgba, size)?;
        let [width, height] = size;
        println!("me-player Frame Debugger capture OK -> {} ({width}x{height}, step={step}/{last})", dir.display());
        Ok(())
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn replay_frame_debug(&mut self, gpu: &GpuDevice, session: &mut FrozenFrameSession, requested: Option<u32>) -> Result<(Vec<u8>, [u32; 2], u32, u32), String> {
        let last = session.report().events.len().checked_sub(1).ok_or("Frame Debugger capture contains no events")? as u32;
        let step = requested.unwrap_or(last);
        if step > last { return Err(format!("--replay-step {step} is out of range (valid steps 0..={last})")); }
        let view = session.replay(gpu, &mut self.renderer, None, step as usize, PreviewOptions::default()).map_err(|err| format!("replay frame debugger step {step}: {err}"))?;
        let size = [view.texture().width(), view.texture().height()];
        let rgba = session.preview().read_rgba8(gpu).map_err(|err| format!("read frame debugger preview: {err}"))?;
        Ok((rgba, size, step, last))
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn freeze_frame(&mut self, app: &mut App, gpu: &GpuDevice, size: [u32; 2]) -> Result<FrozenFrameSession, String> {
        self.freeze_frame_for(app, gpu, size, FrameDebugTarget::GameView)
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn freeze_frame_for(&mut self, app: &mut App, gpu: &GpuDevice, size: [u32; 2], target: FrameDebugTarget) -> Result<FrozenFrameSession, String> {
        if size.contains(&0) { return Err(format!("Frame Debugger requires a nonzero render target ({}x{})", size[0], size[1])); }
        self.prepare_frame(app, gpu)?;
        let scene = app.world.resource::<ExtractedScene>();
        let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: Some(&self.text) };
        if target == FrameDebugTarget::GameView && let Some(screen) = &self.screen {
            if screen.plan.target().size != size { return Err("Canvas screen plan size changed before frame debug capture".into()); }
            return screen.with_draws(scene, canvas.primitives, &self.spans, canvas.glyph_atlas, |input| self.renderer.capture_camera_stack_2d(input, HEADLESS_FORMAT))
                .map_err(|err| format!("capture frame debugger: {err}"));
        }
        FrozenFrameSession::capture(FrameCaptureInput {
            gpu, renderer: &mut self.renderer, overlay_renderer: None, overlay: None, scene,
            canvas, target, size, format: HEADLESS_FORMAT,
        }).map_err(|err| format!("capture frame debugger: {err}"))
    }
}

#[cfg(test)]
mod tests;
