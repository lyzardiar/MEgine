use me_app::App;
use me_base::AssetGuid;
use me_ecs::bevy_ecs;
use me_ecs::bevy_ecs::system::SystemState;
use me_gpu::{GlyphAtlas, GpuDevice, OrderedPrimitive, wgpu};
#[cfg(any(test, feature = "qa-harness"))]
use me_render::frame_debugger::{FrameCaptureInput, FrameDebugTarget, FrozenFrameSession, PreviewOptions};
use me_render::{CanvasDraw, ExtractedScene, FrameTarget, SceneRenderer, SpriteRenderer, SpriteRigAssets2D};
use me_render::particle_2d_assets::ParticleSpritePolicy;
use me_render::particle_2d_frame::{ExtractedParticles2D, ParticleDrawFrame2D};
use me_render::particle_3d_frame::ParticleDrawFrame3D;
use me_render::render_cpu_profile::Phase;
use me_render::sprite_assets::{LoadedSprite, SpriteAssets, SpriteAtlasBinding, SpriteMaskAssets, SpriteReference};
use me_render::sprite_assets::scene_warmup::StagedSpriteScene;
use me_render::sprite_shape_2d::SpriteShape2D;
use me_render::tile_assets::TileAssets;
#[cfg(any(test, feature = "qa-harness"))]
use me_render::tilemap::TilemapChunkStats;
use me_render::tilemap::{authored_tile_references, tile_animation_clock};
use me_scene::animation_2d::{AnimationAssets2D, AnimationRuntime2D};
use me_scene::mesh_textures::runtime::Bindings as MeshTextureBindings;
#[cfg(test)]
use me_scene::mesh_textures::runtime::refresh_extracted_mesh_textures;
use me_scene::{SceneName, UiImage, UiMask, sprite_parts_2d::SpritePartRuntime2D};
use me_ui_bridge::{CanvasFontAssets, CanvasInlineSpriteAssets, CanvasMaskAssets, CanvasRuntime, CanvasScreenPresentation, CanvasScreenSpan};
use crate::canvas::{PlayerScreenPlan, layout_canvas};
#[cfg(any(test, feature = "qa-harness"))]
use crate::particles_3d_report::Camera as ParticleReportCamera;
use me_vfx::ParticleRuntime3D;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod assets;
#[cfg(any(test, feature = "qa-harness"))]
mod capture;
mod environment;
mod particle_gpu;
mod particles;
mod particles_3d;
mod splash;
mod sprite_normals;

pub(crate) use assets::prepare_shared_sprite_parts;
pub(crate) use environment::ProjectEnvironment;
pub use particle_gpu::ParticleGpu2DSelection;
#[cfg(any(test, feature = "qa-harness"))]
pub use particles::report_particles;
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
    has_ui_rt: bool,
    ui_rt_rescan: bool,
    changed_ui_images: Option<SystemState<me_ecs::Query<'static, 'static, &'static UiImage, me_ecs::Changed<UiImage>>>>,
    environment: PresentationEnvironment,
    gpu_particles_3d: Option<me_render::particle_3d_frame::GpuParticleRuntime3D>,
    particles_3d_scratch: particles_3d::Particle3DScratch,
    window_particle_gpu: Option<particle_gpu::WindowParticles2D>,
    splash: Option<SplashOverlayState>,
}

enum PresentationEnvironment {
    Legacy { restore_project: bool },
    Project(Option<me_render::SceneEnvironment>),
}

type SceneSprites = HashMap<(Option<AssetGuid>, u32), HashMap<String, SpriteSample>>;

#[derive(bevy_ecs::prelude::Resource)]
pub(crate) struct InitialReflectionProbeScene(pub(crate) PathBuf);

fn sync_reflection_probe(app: &App, renderer: &mut SceneRenderer, project: &Path) {
    let scene = crate::wave11_runtime::active_scene_path(&app.world, project);
    if let Err(error) = renderer.set_scene_reflection_probe(scene.as_deref()) {
        tracing::warn!(%error, "Scene reflection probe unavailable");
    }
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

fn scene_revision(app: &App) -> u64 {
    app.world
        .get_resource::<me_script::SceneSwitchQueue>()
        .map_or(0, |queue| queue.revision)
}

fn has_component<T: me_ecs::bevy_ecs::prelude::Component>(world: &me_ecs::World) -> bool {
    let Some(id) = world.components().component_id::<T>() else {
        return false;
    };
    world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id))
}

fn has_ui_render_texture_full(world: &mut me_ecs::World) -> bool {
    has_component::<UiImage>(world)
        && world.query::<&UiImage>().iter(world).any(UiImage::has_render_texture)
}

fn needs_render_textures(world: &mut me_ecs::World) -> bool {
    has_component::<me_render::CameraTargetTexture>(world) || has_ui_render_texture_full(world)
}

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

impl Presentation {
    #[cfg(any(test, feature = "qa-harness"))]
    pub fn new(
        app: &mut App,
        gpu: Arc<GpuDevice>,
        format: wgpu::TextureFormat,
        project: &Path,
        legacy: Option<&Path>,
    ) -> Result<Self, String> {
        Self::with_startup(app, gpu, format, project, legacy, None, None)
    }

    pub(crate) fn with_startup(
        app: &mut App,
        gpu: Arc<GpuDevice>,
        format: wgpu::TextureFormat,
        project: &Path,
        legacy: Option<&Path>,
        text: Option<GlyphAtlas>,
        environment: Option<std::thread::JoinHandle<ProjectEnvironment>>,
    ) -> Result<Self, String> {
        Self::prepare(app, gpu, format, project, legacy, text, environment, &mut crate::StartupProfile::default())
    }

    pub(crate) fn prepare(
        app: &mut App,
        gpu: Arc<GpuDevice>,
        format: wgpu::TextureFormat,
        project: &Path,
        legacy: Option<&Path>,
        text: Option<GlyphAtlas>,
        environment: Option<std::thread::JoinHandle<ProjectEnvironment>>,
        startup: &mut crate::StartupProfile,
    ) -> Result<Self, String> {
        let mut renderer = SceneRenderer::with_project_startup(Arc::clone(&gpu), format, None);
        startup.mark("renderer");
        app.world.init_resource::<ExtractedScene>();
        let environment = if let Some(path) = legacy {
            crate::legacy_scene::load(app, &mut renderer, project, path)?;
            prepare_shared_sprite_parts(&mut app.world, project)?;
            startup.mark("legacy_scene");
            PresentationEnvironment::Legacy { restore_project: true }
        } else {
            let prepared = environment
                .and_then(|job| job.join().ok())
                .unwrap_or_else(|| startup.environment(project));
            let env = prepared.install(&mut app.world, &mut renderer, false);
            startup.mark("environment_upload");
            let mut extracted = app.world.resource_mut::<ExtractedScene>();
            if let Some(env) = env {
                extracted.env = env;
            } else {
                extracted.env.emissive_scale = 1.0;
            }
            drop(extracted);
            ProjectEnvironment::reapply_quality_environment(&mut app.world);
            PresentationEnvironment::Project(env)
        };
        sync_reflection_probe(app, &mut renderer, project);
        startup.mark("reflection_probe");
        let has_ui_rt = has_ui_render_texture_full(&mut app.world);
        let has_rt = has_component::<me_render::CameraTargetTexture>(&app.world) || has_ui_rt;
        let scan_rt = has_rt || app.world.contains_resource::<me_script::SceneSwitchQueue>();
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
        if app.world.remove_resource::<crate::session::StartupWave12Ready>().is_none() {
            crate::wave12_runtime::on_scene_loaded(&mut app.world, project);
            crate::wave13_runtime::on_scene_loaded(&mut app.world, project);
        }
        startup.mark("scene_assets");
        let mut mesh_textures = MeshTextureBindings::default();
        mesh_textures.sync_startup(&mut app.world, &mut renderer, project)?;
        assets::refresh_mesh_textures(&mut app.world);
        let mut surface_shaders = me_scene::mesh_surface_shader::Bindings::default();
        surface_shaders.sync(&mut app.world, project, 0);
        startup.mark("mesh_textures");
        let text = text.unwrap_or_else(|| Self::prepare_canvas_fonts(app, &gpu, project));
        startup.mark("fonts");
        app.world.insert_resource(me_scene::scene_switch::RenderDrivenSceneSwitch);
        app.world.init_resource::<me_scene::ScriptImageSpriteChanges>();
        app.world.init_resource::<me_scene::scene_switch::RuntimePrefabRenderChanges>();
        let mut changed_ui_images = SystemState::new(&mut app.world);
        let _ = changed_ui_images.get(&app.world);
        Ok(Self {
            renderer,
            gpu,
            scene_revision: scene_revision(app),
            sprites,
            text,
            primitives: Vec::new(),
            screen: None,
            spans: Vec::new(),
            assets,
            sprite_masks: SpriteMaskAssets::default(),
            mesh_textures,
            surface_shaders,
            project: project.to_path_buf(),
            render_textures: Default::default(),
            render_texture_index,
            render_texture_index_scanned: scan_rt,
            has_ui_rt,
            ui_rt_rescan: false,
            changed_ui_images: Some(changed_ui_images),
            environment,
            gpu_particles_3d: None,
            particles_3d_scratch: Default::default(),
            window_particle_gpu: None,
            splash: None,
        })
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
        if let Some(issue) = issue {
            tracing::warn!(%issue, "Player Canvas font settings use legacy fallback");
        }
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

    fn invalidate_render_textures(&mut self) {
        self.ui_rt_rescan = true;
    }

    fn has_render_textures(&mut self, world: &mut me_ecs::World, invalidate: bool) -> bool {
        let force_rescan = invalidate || std::mem::take(&mut self.ui_rt_rescan);
        if force_rescan {
            self.has_ui_rt = has_ui_render_texture_full(world);
            let state = self.changed_ui_images.get_or_insert_with(|| SystemState::new(world));
            let _ = state.get(world);
        } else if !self.has_ui_rt {
            let state = self.changed_ui_images.get_or_insert_with(|| SystemState::new(world));
            if let Ok(changed) = state.get(world)
                && changed.iter().any(UiImage::has_render_texture)
            {
                self.has_ui_rt = true;
            }
        }
        has_component::<me_render::CameraTargetTexture>(world) || self.has_ui_rt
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
        let resolve = |guid, path: &str, slice_id| {
            sprites
                .get(&(guid, slice_id))
                .and_then(|paths| paths.get(path))
                .map(|sample| sample.sprite.texture)
        };
        frame.with_layout_text(|text| {
            if self.screen.is_some() {
                canvas.append_screen_primitives(
                    &app.world,
                    gpu,
                    &mut self.text,
                    text,
                    resolve,
                    &mut self.primitives,
                    &mut self.spans,
                );
            } else {
                canvas.append_primitives(&app.world, gpu, &mut self.text, text, resolve, &mut self.primitives);
            }
        });
    }

    pub(crate) fn prepare_frame(&mut self, app: &mut App, gpu: &GpuDevice) -> Result<(), String> {
        let profile = Phase::PresentationPrepare.enter();
        let asset_sync = profile.enter_detail(Phase::PresentationAssetSync);
        let scene_changed = self.sync_replaced_scene(app)?;
        let prefab_changed = self.sync_runtime_prefab_assets(app);
        self.mesh_textures.sync(&mut app.world, &mut self.renderer, &self.project)?;
        assets::refresh_mesh_textures(&mut app.world);
        self.surface_shaders.sync(&mut app.world, &self.project, 0);
        drop(asset_sync);
        let particle_prep = profile.enter_detail(Phase::PresentationParticles);
        let mut particles_3d = self.prepare_particles_3d(app)?;
        let replanned = Self::replan_particle_screen(app, &mut particles_3d);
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
        let particles = ParticleDrawFrame2D::prepare(
            app.world.resource::<ExtractedParticles2D>(),
            &mut self.renderer,
            &mut self.assets,
            &self.project,
            ParticleSpritePolicy::Player,
            |_| true,
        )
        .map_err(|err| err.to_string())?;
        drop(particle_prep);
        let asset_sync = profile.enter_detail(Phase::PresentationAssetSync);
        let references = app
            .world
            .resource::<ExtractedScene>()
            .sprite_masks
            .iter()
            .map(|mask| mask.authored.reference());
        self.sprite_masks.sync(
            &self.project,
            &mut self.renderer,
            &mut self.assets,
            references,
            SceneRenderer::bind_sprite_mask_sample,
            |warning| tracing::debug!("{warning}"),
        );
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
        let has_rt = self.has_render_textures(&mut app.world, scene_changed || prefab_changed);
        if has_rt || app.world.contains_resource::<me_render::RenderTextureFrameState>() {
            let scanned_now = has_rt && !self.render_texture_index_scanned;
            if scanned_now {
                self.render_texture_index =
                    me_asset::RenderTextureAssetIndex::scan(&self.project).map_err(|error| error.to_string())?;
                self.render_texture_index_scanned = true;
            }
            let frame = app.world.resource::<me_app::Time>().frame_count;
            if scene_changed || prefab_changed || scanned_now {
                me_ui_bridge::render_texture::validate_player(&mut app.world, &self.render_texture_index)?;
                self.render_textures.invalidate();
            }
            let viewport = app
                .world
                .resource::<CanvasRuntime>()
                .frame()
                .view()
                .map_or_else(|| me_ui_bridge::CanvasViewport::from_target(0, 0, 1.0), |view| view.viewport);
            let target = app
                .world
                .get_resource::<PlayerScreenPlan>()
                .and_then(|plan| plan.0.as_ref())
                .map(|screen| screen.plan.target());
            let sprites = &self.sprites;
            let renderer = &mut self.renderer;
            let text = &mut self.text;
            let render_textures = &mut self.render_textures;
            let render_texture_index = &self.render_texture_index;
            let rebuilt_screen = app.world.resource_scope(|world, scene: me_ecs::Mut<ExtractedScene>| {
                render_textures.prepare(
                    world,
                    &scene,
                    renderer,
                    gpu,
                    text,
                    |guid, path, slice| sprites.get(&(guid, slice))?.get(path).map(|sample| sample.sprite.texture),
                    render_texture_index,
                    frame,
                    true,
                    None,
                    viewport,
                );
                target.map(|target| CanvasScreenPresentation::build(world, &scene, target))
            });
            if let Some(screen) = rebuilt_screen {
                app.world.insert_resource(PlayerScreenPlan(screen));
            }
        }
        drop(render_textures);
        let _canvas = profile.enter_detail(Phase::PresentationCanvas);
        if (scene_changed || prefab_changed || masks_changed || screen_changed || has_rt)
            && let Some(view) = app.world.resource::<CanvasRuntime>().frame().view()
        {
            app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
                layout_canvas(world, &mut canvas, view)
            });
        }
        self.prepare_canvas(app, gpu);
        Ok(())
    }

    pub(crate) fn scene_renderer(&mut self) -> &mut SceneRenderer {
        &mut self.renderer
    }

    pub(crate) fn render_profiled(
        &mut self,
        app: &mut App,
        gpu: &GpuDevice,
        target: FrameTarget<'_>,
        sink: &mut me_render::gpu_profiler::LiveGpuTimingSink<'_>,
    ) -> Result<me_render::Frame2dStats, String> {
        self.prepare_frame(app, gpu)?;
        if let Some(mirror) = &mut self.window_particle_gpu
            && let Err(reason) = mirror.prepare(&mut app.world, &self.gpu, &mut self.renderer)
        {
            self.end_window_particle_gpu(app, &reason);
        }
        self.apply_splash_overlay(target.size);
        let canvas = CanvasDraw {
            primitives: &self.primitives,
            glyph_atlas: Some(&self.text),
        };
        let stats = if let Some(screen) = &self.screen {
            let scene = app.world.resource::<ExtractedScene>();
            screen
                .with_draws(scene, canvas.primitives, &self.spans, canvas.glyph_atlas, |input| {
                    self.renderer.render_camera_stack_2d_profiled(input, target, sink, None)
                })
                .map(|stats| stats.frame_2d())
                .map_err(|err| err.to_string())?
        } else {
            self.renderer.render_frame_with_live_gpu_timings(
                app.world.resource::<ExtractedScene>(),
                target,
                canvas,
                me_render::Lighting2DPreview::Enabled,
                sink,
            )
        };
        if let Some(mirror) = &mut self.window_particle_gpu {
            mirror.report_draw(stats.gpu_particle_indirect);
        }
        Ok(stats)
    }

    pub(crate) fn begin_window_particle_gpu(
        &mut self,
        app: &mut App,
        selection: &ParticleGpu2DSelection,
        window_capture: bool,
    ) {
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

    pub(crate) fn set_splash(&mut self, splash: Option<SplashOverlayState>) {
        self.splash = splash;
    }
    pub(crate) fn has_splash(&self) -> bool {
        self.splash.is_some()
    }
    pub(crate) fn skip_splash(&mut self) {
        if let Some(splash) = &mut self.splash {
            splash.skip();
        }
        self.splash = None;
    }
    pub(crate) fn tick_splash(&mut self, dt: f32) {
        if let Some(splash) = &mut self.splash
            && !splash.tick(dt)
        {
            self.splash = None;
        }
    }
    fn apply_splash_overlay(&mut self, size: [u32; 2]) {
        if let Some(splash) = &self.splash {
            splash.append_overlay(size, &mut self.primitives, &mut self.spans, self.screen.is_some());
        }
    }

    pub(super) fn end_window_particle_gpu(&mut self, app: &mut App, reason: &str) {
        if let Some(mirror) = self.window_particle_gpu.take() {
            mirror.end(&mut app.world, reason);
        }
    }

    pub(crate) fn render_window(
        &mut self,
        app: &mut App,
        gpu: &GpuDevice,
        target: FrameTarget<'_>,
    ) -> Result<(), String> {
        self.prepare_frame(app, gpu)?;
        if let Some(mirror) = &mut self.window_particle_gpu
            && let Err(reason) = mirror.prepare(&mut app.world, &self.gpu, &mut self.renderer)
        {
            self.end_window_particle_gpu(app, &reason);
        }
        self.apply_splash_overlay(target.size);
        let stats = self.render_prepared(app, target)?;
        if let Some(mirror) = &mut self.window_particle_gpu {
            mirror.report_draw(stats.gpu_particle_indirect);
        }
        Ok(())
    }

    fn render_prepared(
        &mut self,
        app: &mut App,
        target: FrameTarget<'_>,
    ) -> Result<me_render::Frame2dStats, String> {
        let scene = app.world.resource::<ExtractedScene>();
        let canvas = CanvasDraw {
            primitives: &self.primitives,
            glyph_atlas: Some(&self.text),
        };
        if let Some(screen) = &self.screen {
            return screen
                .with_draws(scene, canvas.primitives, &self.spans, canvas.glyph_atlas, |input| {
                    self.renderer.render_camera_stack_2d(input, target)
                })
                .map(|stats| stats.frame_2d())
                .map_err(|err| err.to_string());
        }
        Ok(self.renderer.render_frame_with_draws(scene, target, canvas))
    }
}

#[cfg(test)]
mod tests;
