use std::sync::Arc;
#[cfg(feature = "font")]
use std::path::Path;

use me_app::{App, CorePlugin, Time};
#[cfg(all(feature = "physics-3d", feature = "script"))]
use me_app::Stage;
#[cfg(feature = "font")]
use me_asset::FontAssetIndex;
#[cfg(feature = "vfx")]
use me_ecs::{Entity, With, bevy_ecs::{query::Or, system::RunSystemOnce}};
#[cfg(all(feature = "physics-3d", feature = "script"))]
use me_ecs::{World, bevy_ecs::schedule::IntoScheduleConfigs};
#[cfg(feature = "ui")]
use me_gpu::{GlyphAtlas, OrderedPrimitive};
use me_gpu::{GpuDevice, wgpu};
use me_platform::Vfs;
#[cfg(feature = "font")]
use me_project::{PROJECT_FONT_SETTINGS_REL_PATH, ProjectFontSettings};
use me_render::{CanvasDraw, ExtractedScene, FrameTarget, RenderPlugin, SceneRenderer};
#[cfg(feature = "vfx")]
use me_render::particle_3d_frame::{ParticleDrawFrame3D, ParticleSpritePolicy};
#[cfg(feature = "animation")]
use me_scene::animation_2d::{AnimationAssets2D, AnimationRuntime2D};
#[cfg(feature = "ui")]
use me_ui_bridge::{CanvasRuntime, GameUiBridgePlugin};
#[cfg(feature = "vfx")]
use me_vfx::{ParticleRuntime3D, ParticleSystem2D, ParticleSystem3D};
use wasm_bindgen::JsValue;

#[cfg(feature = "script")]
use super::input_actions;
use super::{BootFailure, WebCanvasView, evidence};
use crate::{bundle::WebBundle, material_budget};

#[cfg(feature = "animation")]
mod skinned;
mod static_meshes;

pub(super) struct LoadedGameFrame {
    pub frame: GameFrame,
    #[cfg(feature = "audio")]
    pub audio: Option<super::audio::WebAudio>,
}

pub(super) struct GameFrame {
    pub app: App,
    #[cfg(feature = "font")]
    pub font_epoch: u64,
    #[cfg(feature = "font")]
    pub mounted_fonts: Vec<String>,
    #[cfg(feature = "font")]
    pub fonts: Arc<FontAssetIndex>,
    #[cfg(feature = "font")]
    pub settings: ProjectFontSettings,
    renderer: SceneRenderer,
    initial_material_capacity: [u32; 4],
    sprites: super::sprites::SpriteSamples,
    #[cfg(feature = "ui")]
    atlas: GlyphAtlas,
    #[cfg(feature = "ui")]
    primitives: Vec<OrderedPrimitive>,
    #[cfg(feature = "ui")]
    gpu: Arc<GpuDevice>,
    #[cfg(not(feature = "ui"))]
    gpu: Arc<GpuDevice>,
    #[cfg(feature = "ui")]
    render_textures: me_ui_bridge::render_texture::RenderTextureFrame,
    #[cfg(feature = "ui")]
    render_texture_index: me_asset::RenderTextureAssetIndex,
    mesh_textures: super::mesh_textures::MountedMeshTextures,
}

impl GameFrame {
    #[allow(clippy::too_many_arguments)]
    pub fn load(gpu: Arc<GpuDevice>, format: wgpu::TextureFormat, vfs: Arc<Vfs>, mounted_paths: &[String], bundle: &WebBundle, scene_path: &str,
        script_entry: Option<String>, prelinked_scripts: JsValue, view: WebCanvasView, physics_read_replay: bool) -> Result<LoadedGameFrame, BootFailure> {
        let manifest = bundle.manifest();
        let mut app = new_game_app();
        me_scene::restore_scene_from_vfs(&mut app.world, &vfs, scene_path)
            .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error.to_string()).asset(scene_path))?;
        let scene_error = |error: String| BootFailure::new("SceneLoadFailed", "scene_restore", error).asset(scene_path);
        #[cfg(feature = "ui")]
        let render_texture_index = {
            let index = me_asset::RenderTextureAssetIndex::from_vfs(&vfs, mounted_paths).map_err(|error| scene_error(error.to_string()))?;
            me_ui_bridge::render_texture::validate_player(&mut app.world, &index).map_err(scene_error)?;
            index
        };

        #[cfg(feature = "ui")]
        let mut atlas = GlyphAtlas::new(&gpu, 2048);
        #[cfg(feature = "font")]
        let (font_epoch, mounted_fonts, fonts, settings) = {
            let settings = read_font_settings(&vfs)?;
            #[cfg(not(feature = "font-assets"))]
            {
                if !settings.allow_system_fallback || mounted_paths.iter().any(|path| me_asset::is_font_asset(Path::new(path))) {
                    return Err(BootFailure::new("FontAssetsRequired", "scene_restore", "Rebuild the Web engine with --features font-assets for project fonts."));
                }
                if !me_ui::TextEngine::font_backend_available() {
                    return Err(BootFailure::new("Canvas2DUnavailable", "scene_restore", "Browser text requires a Canvas 2D context."));
                }
            }
            let fonts = Arc::new(FontAssetIndex::from_vfs(&vfs, mounted_paths)
                .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error.to_string()))?);
            let mounted_fonts = mounted_paths.iter().filter(|path| {
                let source = path.strip_suffix(".meta").unwrap_or(path);
                (source == PROJECT_FONT_SETTINGS_REL_PATH || me_asset::is_font_asset(Path::new(source))) && vfs.exists(path)
            }).cloned().collect();
            let publication = me_ui_bridge::CanvasFontAssets::new(Arc::clone(&fonts), settings.clone(), &gpu, &mut atlas);
            let font_epoch = publication.epoch();
            app.world.insert_resource(publication);
            (font_epoch, mounted_fonts, fonts, settings)
        };

        #[cfg(feature = "animation")]
        let animations = {
            let animations = AnimationAssets2D::load_from_vfs(&mut app.world, &vfs, mounted_paths)
                .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error).asset(scene_path))?;
            animations.validate_packaged_motions()
                .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error).asset(scene_path))?;
            animations
        };
        let (environment, hdr) = static_meshes::read_environment(&vfs, scene_path).map_err(scene_error)?;
        let static_models = static_meshes::model_entities(&mut app.world, scene_path).map_err(scene_error)?;
        #[cfg(feature = "vfx")]
        me_scene::particle_modules_3d::sync_mounted(&mut app.world, &vfs).map_err(scene_error)?;
        let material_layers = if gpu.caps.is_software { None } else {
            let static_albedos = static_models.values().filter_map(|model| model.albedo.as_deref()).collect();
            material_budget::startup_layers(&mut app.world, &manifest.files, &vfs, &static_albedos, gpu.device.limits().max_texture_array_layers)
        };
        let mut renderer = SceneRenderer::with_web_startup(Arc::clone(&gpu), format, material_layers, hdr.as_deref()).map_err(scene_error)?;
        let initial_material_capacity = renderer.remaining_material_texture_layers();
        if let Some(env) = environment { app.world.resource_mut::<ExtractedScene>().env = env; }
        #[cfg(feature = "animation")]
        skinned::install(&mut app.world, Arc::clone(&vfs), mounted_paths).map_err(scene_error)?;
        let sprites = super::sprites::load(
            &mut app.world,
            &mut renderer,
            Arc::clone(&vfs),
            mounted_paths,
            &manifest.sprite_payload,
            #[cfg(feature = "animation")] &animations,
        )?;
        let mut mesh_textures = super::mesh_textures::MountedMeshTextures::new(Arc::clone(&vfs), mounted_paths);
        mesh_textures.sync(&mut app.world, &mut renderer)
            .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error).asset(scene_path))?;

        let static_albedos = static_meshes::mount(&mut app.world, &mut renderer, &vfs, static_models).map_err(scene_error)?;
        #[cfg(feature = "animation")]
        skinned::preflight(&mut app.world, &mut renderer, scene_path)?;
        #[cfg(feature = "script")]
        let loader = {
            let data_error = |error: String| BootFailure::new("ScriptDataAssetPreflightFailed", "scene_restore", error);
            let entries = me_asset::project_data::mounted_entries(bundle.mount().as_ref(), mounted_paths)
                .map_err(|error| data_error(error.to_string()))?;
            let sources = me_script::ScriptAssetSources::memory(Arc::clone(bundle.mount()), entries)
                .map_err(|error| data_error(error.to_string()))?;
            app.world.insert_resource(sources);
            let (loader, modules) = super::script_loader::load(Arc::clone(&vfs), mounted_paths, &prelinked_scripts)?;
            app.world.insert_non_send(modules);
            loader
        };
        #[cfg(not(feature = "script"))]
        let _ = (script_entry, prelinked_scripts);
        let max_texture_side = gpu.device.limits().max_texture_dimension_2d;
        if view.viewport.is_valid() {
            configure_view(&mut app, view.viewport.target_size, max_texture_side);
            app.tick_edit_only();
        }
        prepare_script_view(&mut app, view, max_texture_side);
        let replay_error = |error: String| BootFailure::new("PhysicsReadReplayFailed", "scene_restore", error);
        #[cfg(feature = "devtools-probes")]
        if physics_read_replay { me_scene::physics_read_2d_replay::prepare_startup(&mut app).map_err(replay_error)?; }
        #[cfg(not(feature = "devtools-probes"))]
        if physics_read_replay { return Err(replay_error("devtools-probes feature is disabled in this build".into())); }
        #[cfg(feature = "physics-2d")]
        me_physics::sync_bodies_and_colliders_2d(&mut app.world);
        #[cfg(feature = "script")]
        input_actions::begin(&mut app.world, &vfs).map_err(|error| {
            BootFailure::new("ScriptInitFailed", "scene_restore", error).asset(me_platform::action_model::INPUT_ACTIONS_PATH)
        })?;
        #[cfg(feature = "audio")]
        let audio = super::audio::WebAudio::load(&mut app.world, Arc::clone(&vfs), &manifest.files)?;
        let startup = (|| {
            #[cfg(feature = "script")]
            {
                let options = me_script::ScriptSessionOptions::web_player(loader, script_entry.clone()).with_adapter(me_scene::SceneScriptHost);
                start_scripts(&mut app, options).map_err(|error| {
                    let mut failure = BootFailure::new("ScriptInitFailed", "scene_restore", error.to_string());
                    failure.detail["script_entry"] = serde_json::json!(script_entry);
                    failure
                })?;
            }
            #[cfg(all(feature = "navigation", not(feature = "script")))]
            me_scene::begin_navigation_play(&mut app.world, std::path::Path::new(""), false);
            #[cfg(all(not(feature = "script"), feature = "ui"))]
            app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.begin_play(world));
            #[cfg(feature = "devtools-probes")]
            if physics_read_replay { me_scene::physics_read_2d_replay::apply_awake_request(&mut app); }
            #[cfg(feature = "animation")]
            {
                me_scene::format::start_scene_timelines(&mut app.world);
                AnimationRuntime2D::begin(&mut app.world, animations);
                AnimationRuntime2D::dispatch_initial_events(&mut app.world);
            }
            me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
            #[cfg(feature = "physics-2d")]
            me_physics::sync_bodies_and_colliders_2d(&mut app.world);
            #[cfg(feature = "physics-3d")]
            me_physics::sync_bodies_and_colliders_3d(&mut app.world);
            #[cfg(feature = "vfx")]
            initialize_particles(&mut app.world).map_err(scene_error)?;
            #[cfg(feature = "animation")]
            if skinned::sync(&mut app.world, &mut renderer) { app.tick_edit_only(); }
            mesh_textures.sync(&mut app.world, &mut renderer).map_err(scene_error)?;
            static_meshes::bind_albedos(&mut renderer, &vfs, static_albedos);
            Ok(())
        })();
        if let Err(error) = startup {
            stop_play(&mut app.world);
            return Err(error);
        }

        let frame = Self {
            app,
            #[cfg(feature = "font")]
            font_epoch,
            #[cfg(feature = "font")]
            mounted_fonts,
            #[cfg(feature = "font")]
            fonts,
            #[cfg(feature = "font")]
            settings,
            renderer,
            initial_material_capacity,
            sprites,
            #[cfg(feature = "ui")]
            atlas,
            #[cfg(feature = "ui")]
            primitives: Vec::new(),
            gpu,
            #[cfg(feature = "ui")]
            render_textures: Default::default(),
            #[cfg(feature = "ui")]
            render_texture_index,
            mesh_textures,
        };
        Ok(LoadedGameFrame { frame, #[cfg(feature = "audio")] audio })
    }

    pub fn stop(&mut self) {
        stop_play(&mut self.app.world);
    }

    pub fn refresh(&mut self, view: WebCanvasView, steps: u32, mut prepare_input: impl FnMut(&mut Self)) -> Result<(), String> {
        let max_texture_side = self.configure_view(view.viewport.target_size);
        if steps == 0 {
            prepare_input(self);
            self.app.tick_edit_only();
        }
        for _ in 0..steps {
            prepare_input(self);
            self.app.tick_fixed_once();
        }
        self.sync_models()?;
        self.layout(view, max_texture_side)
    }

    pub fn tick(&mut self, view: WebCanvasView, seconds: f32) -> Result<(), String> {
        let max_texture_side = self.configure_view(view.viewport.target_size);
        self.app.tick(seconds);
        self.sync_models()?;
        self.layout(view, max_texture_side)
    }

    fn sync_models(&mut self) -> Result<(), String> {
        #[cfg(feature = "animation")]
        if skinned::sync(&mut self.app.world, &mut self.renderer) { self.app.tick_edit_only(); }
        self.mesh_textures.sync(&mut self.app.world, &mut self.renderer)
    }

    pub fn mounted_mesh_file(&mut self, path: &str) { self.mesh_textures.mounted_file(path); }

    pub fn prepare_canvas_viewport(&mut self, view: WebCanvasView) {
        prepare_script_view(&mut self.app, view, self.gpu.device.limits().max_texture_dimension_2d);
    }

    fn configure_view(&mut self, size: [u32; 2]) -> u32 {
        let max_texture_side = self.gpu.device.limits().max_texture_dimension_2d;
        configure_view(&mut self.app, size, max_texture_side);
        max_texture_side
    }

    fn layout(&mut self, view: WebCanvasView, max_texture_side: u32) -> Result<(), String> {
        #[cfg(feature = "ui")]
        let frame = self.app.world.resource::<Time>().frame_count;
        #[cfg(feature = "vfx")]
        let particle_draws = if let Some(runtime) = self.app.world.get_resource::<ParticleRuntime3D>() {
            let sprites = &self.sprites;
            ParticleDrawFrame3D::prepare_resolving(runtime.simulation(), ParticleSpritePolicy::Player, |reference| {
                sprites.get(reference.guid, &reference.path, reference.slice_id).ok_or_else(|| "Sprite was not preloaded for the Web scene".to_owned())
            })?
        } else { ParticleDrawFrame3D::default() };
        let sprites = &self.sprites;
        let world = &mut self.app.world;
        if let Some(mut pending) = world.get_resource_mut::<me_scene::PendingReflectionProbeRenders>() {
            for entity in pending.take() {
                self.renderer.request_reflection_probe_render(entity);
            }
        }
        #[cfg(feature = "ui")]
        world.resource_scope(|world, mut scene: me_ecs::Mut<ExtractedScene>| {
            #[cfg(feature = "vfx")]
            { scene.particle_draws_3d = particle_draws; }
            self.renderer.step_realtime_reflection_probes(&scene);
            self.render_textures.prepare(world, &scene, &mut self.renderer, &self.gpu, &mut self.atlas,
                |guid, path, slice| sprites.get(guid, path, slice), &self.render_texture_index, frame, true, None, view.viewport);
        });
        #[cfg(all(not(feature = "ui"), feature = "vfx"))]
        { world.resource_mut::<ExtractedScene>().particle_draws_3d = particle_draws; }
        #[cfg(not(feature = "ui"))]
        {
            if let Some(scene) = world.get_resource::<ExtractedScene>() {
                self.renderer.step_realtime_reflection_probes(scene);
            }
            let _ = sprites;
        }
        publish_canvas_layout(&mut self.app, view, max_texture_side);
        Ok(())
    }

    pub fn draw(&mut self, target: FrameTarget<'_>) {
        #[cfg(feature = "ui")]
        {
            let canvas = self.app.world.resource::<CanvasRuntime>();
            let frame = canvas.frame();
            self.primitives.clear();
            #[cfg(feature = "font")]
            frame.prepare_font_atlas(&self.gpu, &mut self.atlas);
            let append = |atlas: &mut GlyphAtlas, primitives: &mut Vec<OrderedPrimitive>| {
                frame.with_layout_text(|text| canvas.append_primitives(&self.app.world, &self.gpu, atlas, text,
                    |guid, path, slice| self.sprites.get(guid, path, slice), primitives));
            };
            #[cfg(all(feature = "font", not(feature = "font-assets")))]
            let failures = self.atlas.allocation_failures();
            append(&mut self.atlas, &mut self.primitives);
            // Dynamic strings can outlive the atlas. Rebuild all UVs together before submission.
            #[cfg(all(feature = "font", not(feature = "font-assets")))]
            if self.atlas.allocation_failures() != failures {
                self.atlas.reset(&self.gpu);
                self.primitives.clear();
                append(&mut self.atlas, &mut self.primitives);
            }
            self.renderer.render_frame_with_draws(self.app.world.resource::<ExtractedScene>(), target,
                CanvasDraw { primitives: &self.primitives, glyph_atlas: Some(&self.atlas) });
        }
        #[cfg(not(feature = "ui"))]
        {
            self.renderer.render_frame_with_draws(self.app.world.resource::<ExtractedScene>(), target, CanvasDraw::default());
        }
    }

    pub fn material_texture_evidence(&self) -> serde_json::Value {
        let (base, normal, orm, emissive) = self.renderer.material_texture_sizes();
        let sizes = [base, normal, orm, emissive];
        let layers = self.initial_material_capacity.map(|count| count + 1);
        let remaining = self.renderer.remaining_material_texture_layers();
        let used: [u32; 4] = std::array::from_fn(|slot| self.initial_material_capacity[slot] - remaining[slot]);
        let (hdr_width, hdr_height, hdr_mips) = self.renderer.environment_texture_size();
        serde_json::json!({
            "roles": ["base", "normal", "orm", "emissive"],
            "array_sizes": sizes, "array_layers": layers, "custom_layers_used": used, "custom_layers_available": remaining,
            "nominal_array_bytes": material_budget::nominal_array_bytes(sizes, layers),
            "environment_size": [hdr_width, hdr_height], "environment_mips": hdr_mips,
        })
    }

    pub fn first_frame_evidence(&self, fixed_steps: u32, mount_seq: u32, snapshot_seq: u32, frame_seq: u32) -> serde_json::Value {
        evidence::canvas(self, fixed_steps, mount_seq, snapshot_seq, frame_seq)
    }

    pub fn click_count(&self) -> u64 {
        #[cfg(feature = "ui")]
        {
            let canvas = self.app.world.resource::<CanvasRuntime>();
            canvas.frame().nodes.iter().map(|node| u64::from(canvas.click_count(node.entity))).sum()
        }
        #[cfg(not(feature = "ui"))]
        { 0 }
    }
}

fn new_game_app() -> App {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    #[cfg(any(feature = "physics-2d", feature = "physics-3d"))]
    app.add_plugin(me_physics::PhysicsPlugin);
    #[cfg(all(feature = "physics-3d", feature = "animation"))]
    me_scene::register_ragdoll_3d_systems(&mut app);
    #[cfg(feature = "script")]
    app.add_plugin(me_script::ScriptPlugin);
    #[cfg(feature = "ui")]
    app.add_plugin(GameUiBridgePlugin);
    #[cfg(feature = "animation")]
    app.add_plugin(me_scene::animation_2d::AnimationPlugin2D);
    app.add_plugin(me_scene::camera_follow_2d::CameraFollow2DPlugin);
    #[cfg(feature = "navigation")]
    app.add_plugin(me_scene::NavigationPlugin3D);
    #[cfg(feature = "animation")]
    app.add_plugin(me_anim::AnimPlugin);
    #[cfg(feature = "vfx")]
    app.add_plugin(me_scene::SceneParticlePlugin2D).add_plugin(me_scene::SceneParticlePlugin3D);
    #[cfg(all(feature = "physics-3d", feature = "script"))]
    app.add_systems(Stage::ScriptUpdate, sync_idle_physics_3d.before(me_script::script_update_system));
    app
}

#[cfg(all(feature = "physics-3d", feature = "script"))]
fn sync_idle_physics_3d(world: &mut World) {
    if world.resource::<Time>().fixed_steps_this_frame == 0 { me_physics::sync_bodies_and_colliders_3d(world); }
}

#[cfg(feature = "script")]
fn start_scripts(app: &mut App, options: me_script::ScriptSessionOptions) -> Result<(), me_script::ScriptSessionStartError> {
    #[cfg(feature = "vfx")]
    {
        me_vfx::begin_particle_script_emit_session_2d(&mut app.world);
        me_vfx::begin_particle_playback_3d(&mut app.world);
    }
    me_script::begin_play_session(&mut app.world, options)?;
    #[cfg(feature = "ui")]
    app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.begin_play(world));
    Ok(())
}

#[cfg(feature = "vfx")]
fn initialize_particles(world: &mut me_ecs::World) -> Result<(), String> {
    if world.query_filtered::<Entity, Or<(With<ParticleSystem2D>, With<ParticleSystem3D>)>>().iter(world).next().is_some() {
        world.run_system_once(me_ecs::propagate_transforms_system).map_err(|error| error.to_string())?;
    }
    me_vfx::initialize_particle_simulation_2d(world).map_err(|error| error.to_string())?;
    me_vfx::initialize_particle_simulation_3d(world).map_err(|error| error.to_string())
}

fn stop_play(world: &mut me_ecs::World) {
    let _ = world;
    #[cfg(all(feature = "navigation", not(feature = "script")))]
    me_scene::end_navigation_play(world);
    #[cfg(feature = "vfx")]
    {
        me_vfx::reset_particle_simulation_2d(world);
        me_vfx::reset_particle_simulation_3d(world);
    }
    #[cfg(feature = "script")]
    {
        me_script::end_play_session(world);
        input_actions::end(world);
    }
}

fn configure_view(app: &mut App, size: [u32; 2], max_texture_side: u32) {
    if let Some(mut follow) = app.world.get_resource_mut::<me_render::CameraFollowViewport2D>() {
        follow.target_size = size;
        follow.max_texture_side = max_texture_side;
    }
    if size[0] > 0 && size[1] > 0 {
        app.world.resource_mut::<ExtractedScene>().aspect = size[0] as f32 / size[1] as f32;
    }
}

fn prepare_script_view(app: &mut App, view: WebCanvasView, max_texture_side: u32) {
    #[cfg(feature = "ui")]
    {
        let view = view.canvas_view(app.world.resource::<ExtractedScene>(), max_texture_side);
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.prepare_script_view(world, view, None));
    }
    #[cfg(not(feature = "ui"))]
    let _ = (app, view, max_texture_side);
}

fn publish_canvas_layout(app: &mut App, view: WebCanvasView, max_texture_side: u32) {
    #[cfg(feature = "ui")]
    {
        let view = view.canvas_view(app.world.resource::<ExtractedScene>(), max_texture_side);
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| { canvas.layout_frame(world, view); });
    }
    #[cfg(not(feature = "ui"))]
    let _ = (app, view, max_texture_side);
}

#[cfg(all(feature = "canvas-layout-replay", feature = "ui"))]
#[path = "frame/canvas_layout_flush_replay.rs"]
mod canvas_layout_flush_replay;

#[cfg(feature = "font")]
fn read_font_settings(vfs: &Vfs) -> Result<ProjectFontSettings, BootFailure> {
    let path = PROJECT_FONT_SETTINGS_REL_PATH;
    let bytes = match vfs.read_bytes(path) {
        Ok(bytes) => bytes,
        Err(me_platform::VfsError::NotFound(_)) => return Ok(ProjectFontSettings::legacy_default()),
        Err(error) => return Err(BootFailure::new("SceneLoadFailed", "scene_restore", error.to_string()).asset(path)),
    };
    ProjectFontSettings::from_bytes(&bytes)
        .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error.to_string()).asset(path))
}
