use std::{path::Path, sync::Arc};

use me_app::{App, CorePlugin, Stage, Time};
use me_asset::FontAssetIndex;
use me_ecs::{Entity, With, World, bevy_ecs::{query::Or, schedule::IntoScheduleConfigs, system::RunSystemOnce}};
use me_gpu::{GlyphAtlas, GpuDevice, OrderedPrimitive, wgpu};
use me_platform::Vfs;
use me_project::{PROJECT_FONT_SETTINGS_REL_PATH, ProjectFontSettings};
use me_render::{CanvasDraw, ExtractedScene, FrameTarget, RenderPlugin, SceneRenderer};
use me_render::particle_3d_frame::{ParticleDrawFrame3D, ParticleSpritePolicy};
use me_scene::{SceneScriptHost, animation_2d::{AnimationAssets2D, AnimationRuntime2D}};
use me_ui_bridge::{CanvasRuntime, CanvasView, CanvasViewport, GameUiBridgePlugin};
use me_vfx::{ParticleRuntime3D, ParticleSystem2D, ParticleSystem3D};
use wasm_bindgen::JsValue;

use super::{BootFailure, evidence, input_actions};
use crate::{bundle::WebFileEntry, material_budget};

mod skinned;
mod static_meshes;

pub(super) struct GameFrame {
    pub app: App,
    pub font_epoch: u64,
    pub mounted_fonts: Vec<String>,
    pub fonts: Arc<FontAssetIndex>,
    pub settings: ProjectFontSettings,
    renderer: SceneRenderer,
    initial_material_capacity: [u32; 4],
    sprites: super::sprites::SpriteSamples,
    atlas: GlyphAtlas,
    primitives: Vec<OrderedPrimitive>,
    gpu: Arc<GpuDevice>,
    render_textures: me_ui_bridge::render_texture::RenderTextureFrame,
    render_texture_index: me_asset::RenderTextureAssetIndex,
    mesh_textures: super::mesh_textures::MountedMeshTextures,
}

impl GameFrame {
    pub fn load(gpu: Arc<GpuDevice>, format: wgpu::TextureFormat, vfs: Arc<Vfs>, mounted_paths: &[String], manifest_files: &[WebFileEntry], scene_path: &str,
        script_entry: Option<String>, prelinked_scripts: JsValue, viewport: CanvasViewport, physics_read_replay: bool) -> Result<Self, BootFailure> {
        let mut app = new_game_app();
        me_scene::restore_scene_from_vfs(&mut app.world, &vfs, scene_path)
            .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error.to_string()).asset(scene_path))?;
        let scene_error = |error: String| BootFailure::new("SceneLoadFailed", "scene_restore", error).asset(scene_path);
        let render_texture_index = me_asset::RenderTextureAssetIndex::from_vfs(&vfs, mounted_paths).map_err(|error| scene_error(error.to_string()))?;
        me_ui_bridge::render_texture::validate_player(&mut app.world, &render_texture_index).map_err(scene_error)?;

        let settings = read_font_settings(&vfs)?;
        let fonts = Arc::new(FontAssetIndex::from_vfs(&vfs, mounted_paths)
            .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error.to_string()))?);
        let mounted_fonts = mounted_paths.iter().filter(|path| {
            let source = path.strip_suffix(".meta").unwrap_or(path);
            (source == PROJECT_FONT_SETTINGS_REL_PATH || me_asset::is_font_asset(Path::new(source))) && vfs.exists(path)
        }).cloned().collect();
        let mut atlas = GlyphAtlas::new(&gpu, 2048);
        let publication = me_ui_bridge::CanvasFontAssets::new(Arc::clone(&fonts), settings.clone(), &gpu, &mut atlas);
        let font_epoch = publication.epoch();
        app.world.insert_resource(publication);

        let animations = AnimationAssets2D::load_from_vfs(&mut app.world, &vfs, mounted_paths)
            .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error).asset(scene_path))?;
        animations.validate_packaged_motions()
            .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error).asset(scene_path))?;
        let (environment, hdr) = static_meshes::read_environment(&vfs, scene_path).map_err(scene_error)?;
        let static_models = static_meshes::model_entities(&mut app.world, scene_path).map_err(scene_error)?;
        let material_layers = if gpu.caps.is_software { None } else {
            let static_albedos = static_models.values().filter_map(|model| model.albedo.as_deref()).collect();
            material_budget::startup_layers(&mut app.world, manifest_files, &vfs, &static_albedos, gpu.device.limits().max_texture_array_layers)
        };
        let mut renderer = SceneRenderer::with_web_startup(Arc::clone(&gpu), format, material_layers, hdr.as_deref()).map_err(scene_error)?;
        let initial_material_capacity = renderer.remaining_material_texture_layers();
        if let Some(env) = environment { app.world.resource_mut::<ExtractedScene>().env = env; }
        skinned::install(&mut app.world, Arc::clone(&vfs), mounted_paths).map_err(scene_error)?;
        let sprites = super::sprites::load(&mut app.world, &mut renderer, Arc::clone(&vfs), mounted_paths, &animations)?;
        let mut mesh_textures = super::mesh_textures::MountedMeshTextures::new(Arc::clone(&vfs), mounted_paths);
        mesh_textures.sync(&mut app.world, &mut renderer)
            .map_err(|error| BootFailure::new("SceneLoadFailed", "scene_restore", error).asset(scene_path))?;

        let static_albedos = static_meshes::mount(&mut app.world, &mut renderer, &vfs, static_models).map_err(scene_error)?;
        skinned::preflight(&mut app.world, &mut renderer, scene_path)?;
        let (loader, modules) = super::script_loader::load(Arc::clone(&vfs), mounted_paths, &prelinked_scripts)?;
        app.world.insert_non_send(modules);
        let max_texture_side = gpu.device.limits().max_texture_dimension_2d;
        if viewport.is_valid() {
            configure_view(&mut app, viewport.target_size, max_texture_side);
            app.tick_edit_only();
        }
        prepare_script_view(&mut app, viewport, max_texture_side);
        let replay_error = |error: String| BootFailure::new("PhysicsReadReplayFailed", "scene_restore", error);
        #[cfg(feature = "devtools-probes")]
        if physics_read_replay { me_scene::physics_read_2d_replay::prepare_startup(&mut app).map_err(replay_error)?; }
        #[cfg(not(feature = "devtools-probes"))]
        if physics_read_replay { return Err(replay_error("devtools-probes feature is disabled in this build".into())); }
        me_physics::sync_bodies_and_colliders_2d(&mut app.world);
        input_actions::begin(&mut app.world, &vfs).map_err(|error| {
            BootFailure::new("ScriptInitFailed", "scene_restore", error).asset(me_platform::action_model::INPUT_ACTIONS_PATH)
        })?;
        let options = me_script::ScriptSessionOptions::web_player(loader, script_entry.clone()).with_adapter(SceneScriptHost);
        let startup = (|| {
            start_scripts(&mut app, options).map_err(|error| {
                let mut failure = BootFailure::new("ScriptInitFailed", "scene_restore", error.to_string());
                failure.detail["script_entry"] = serde_json::json!(script_entry);
                failure
            })?;
            #[cfg(feature = "devtools-probes")]
            if physics_read_replay { me_scene::physics_read_2d_replay::apply_awake_request(&mut app); }
            me_scene::format::start_scene_timelines(&mut app.world);
            AnimationRuntime2D::begin(&mut app.world, animations);
            AnimationRuntime2D::dispatch_initial_events(&mut app.world);
            me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
            me_physics::sync_bodies_and_colliders_2d(&mut app.world);
            me_physics::sync_bodies_and_colliders_3d(&mut app.world);
            initialize_particles(&mut app.world).map_err(scene_error)?;
            if skinned::sync(&mut app.world, &mut renderer) { app.tick_edit_only(); }
            mesh_textures.sync(&mut app.world, &mut renderer).map_err(scene_error)?;
            static_meshes::bind_albedos(&mut renderer, &vfs, static_albedos);
            Ok(())
        })();
        if let Err(error) = startup {
            stop_play(&mut app.world);
            return Err(error);
        }

        if !manifest_files.iter().any(|file| file.path == me_project::audio_mixer::PROJECT_AUDIO_MIXER_REL_PATH) {
            me_scene::WebOneShotAudio::install_if_present(&mut app.world);
        }
        Ok(Self { app, font_epoch, mounted_fonts, fonts, settings, renderer, initial_material_capacity, sprites, atlas, primitives: Vec::new(), gpu,
            render_textures: Default::default(), render_texture_index, mesh_textures })
    }

    pub fn stop(&mut self) {
        stop_play(&mut self.app.world);
    }

    pub fn refresh(&mut self, size: [u32; 2], dpr: f32, steps: u32, mut prepare_input: impl FnMut(&mut Self)) -> Result<(), String> {
        let max_texture_side = self.configure_view(size);
        if steps == 0 {
            prepare_input(self);
            self.app.tick_edit_only();
        }
        for _ in 0..steps {
            prepare_input(self);
            self.app.tick_fixed_once();
        }
        self.sync_models()?;
        self.layout(size, dpr, max_texture_side)
    }

    pub fn tick(&mut self, size: [u32; 2], dpr: f32, seconds: f32) -> Result<(), String> {
        let max_texture_side = self.configure_view(size);
        self.app.tick(seconds);
        self.sync_models()?;
        self.layout(size, dpr, max_texture_side)
    }

    fn sync_models(&mut self) -> Result<(), String> {
        if skinned::sync(&mut self.app.world, &mut self.renderer) { self.app.tick_edit_only(); }
        self.mesh_textures.sync(&mut self.app.world, &mut self.renderer)
    }

    pub fn mounted_mesh_file(&mut self, path: &str) { self.mesh_textures.mounted_file(path); }

    pub fn prepare_canvas_viewport(&mut self, size: [u32; 2], dpr: f32) {
        let viewport = CanvasViewport::from_target(size[0], size[1], dpr);
        prepare_script_view(&mut self.app, viewport, self.gpu.device.limits().max_texture_dimension_2d);
    }

    fn configure_view(&mut self, size: [u32; 2]) -> u32 {
        let max_texture_side = self.gpu.device.limits().max_texture_dimension_2d;
        configure_view(&mut self.app, size, max_texture_side);
        max_texture_side
    }

    fn layout(&mut self, size: [u32; 2], dpr: f32, max_texture_side: u32) -> Result<(), String> {
        let viewport = CanvasViewport::from_target(size[0], size[1], dpr);
        let frame = self.app.world.resource::<me_app::Time>().frame_count;
        let sprites = &self.sprites;
        let world = &mut self.app.world;
        let particle_draws = if let Some(runtime) = world.get_resource::<ParticleRuntime3D>() {
            ParticleDrawFrame3D::prepare_resolving(runtime.simulation(), ParticleSpritePolicy::Player, |reference| {
                sprites.get(reference.guid, &reference.path, reference.slice_id).ok_or_else(|| "Sprite was not preloaded for the Web scene".to_owned())
            })?
        } else { ParticleDrawFrame3D::default() };
        world.resource_scope(|world, mut scene: me_ecs::Mut<ExtractedScene>| {
            scene.particle_draws_3d = particle_draws;
            self.render_textures.prepare(world, &scene, &mut self.renderer, &self.gpu, &mut self.atlas,
                |guid, path, slice| sprites.get(guid, path, slice), &self.render_texture_index, frame, true, None, viewport);
        });
        publish_canvas_layout(&mut self.app, viewport, max_texture_side);
        Ok(())
    }

    pub fn draw(&mut self, target: FrameTarget<'_>) {
        let canvas = self.app.world.resource::<CanvasRuntime>();
        let frame = canvas.frame();
        self.primitives.clear();
        frame.prepare_font_atlas(&self.gpu, &mut self.atlas);
        frame.with_layout_text(|text| canvas.append_primitives(&self.app.world, &self.gpu, &mut self.atlas, text,
            |guid, path, slice| self.sprites.get(guid, path, slice), &mut self.primitives));
        self.renderer.render_frame_with_draws(self.app.world.resource::<ExtractedScene>(), target,
            CanvasDraw { primitives: &self.primitives, glyph_atlas: Some(&self.atlas) });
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
        let canvas = self.app.world.resource::<CanvasRuntime>();
        canvas.frame().nodes.iter().map(|node| u64::from(canvas.click_count(node.entity))).sum()
    }
}

fn new_game_app() -> App {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin).add_plugin(me_physics::PhysicsPlugin)
        .add_plugin(me_script::ScriptPlugin).add_plugin(GameUiBridgePlugin)
        .add_plugin(me_scene::animation_2d::AnimationPlugin2D)
        .add_plugin(me_scene::camera_follow_2d::CameraFollow2DPlugin)
        .add_plugin(me_scene::NavigationPlugin3D)
        .add_plugin(me_anim::AnimPlugin).add_plugin(me_scene::SceneParticlePlugin2D).add_plugin(me_scene::SceneParticlePlugin3D);
    app.add_systems(Stage::ScriptUpdate, sync_idle_physics_3d.before(me_script::script_update_system));
    app
}

fn sync_idle_physics_3d(world: &mut World) {
    if world.resource::<Time>().fixed_steps_this_frame == 0 { me_physics::sync_bodies_and_colliders_3d(world); }
}

fn start_scripts(app: &mut App, options: me_script::ScriptSessionOptions) -> Result<(), me_script::ScriptSessionStartError> {
    me_vfx::begin_particle_script_emit_session_2d(&mut app.world);
    me_vfx::begin_particle_playback_3d(&mut app.world);
    me_script::begin_play_session(&mut app.world, options)?;
    app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.begin_play(world));
    Ok(())
}

fn initialize_particles(world: &mut World) -> Result<(), String> {
    if world.query_filtered::<Entity, Or<(With<ParticleSystem2D>, With<ParticleSystem3D>)>>().iter(world).next().is_some() {
        world.run_system_once(me_ecs::propagate_transforms_system).map_err(|error| error.to_string())?;
    }
    me_vfx::initialize_particle_simulation_2d(world).map_err(|error| error.to_string())?;
    me_vfx::initialize_particle_simulation_3d(world).map_err(|error| error.to_string())
}

fn stop_play(world: &mut World) {
    me_vfx::reset_particle_simulation_2d(world);
    me_vfx::reset_particle_simulation_3d(world);
    me_script::end_play_session(world);
    input_actions::end(world);
}

fn configure_view(app: &mut App, size: [u32; 2], max_texture_side: u32) {
    if let Some(mut follow) = app.world.get_resource_mut::<me_render::CameraFollowViewport2D>() {
        follow.target_size = size;
        follow.max_texture_side = max_texture_side;
    }
    app.world.resource_mut::<ExtractedScene>().aspect = size[0] as f32 / size[1] as f32;
}

fn prepare_script_view(app: &mut App, viewport: CanvasViewport, max_texture_side: u32) {
    let view = CanvasView::from_extracted(1, viewport, app.world.resource::<ExtractedScene>(), max_texture_side);
    app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.prepare_script_view(world, view, None));
}

fn publish_canvas_layout(app: &mut App, viewport: CanvasViewport, max_texture_side: u32) {
    let view = CanvasView::from_extracted(1, viewport, app.world.resource::<ExtractedScene>(), max_texture_side);
    app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| { canvas.layout_frame(world, view); });
}

#[cfg(feature = "canvas-layout-replay")]
#[path = "frame/canvas_layout_flush_replay.rs"]
mod canvas_layout_flush_replay;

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
