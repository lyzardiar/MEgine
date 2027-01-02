//! MEngine v2 Pure-Rust Native Editor (`me-editor` · Unity-Aligned Workspace).
//! Built 100% on `me-ui` + `me-gpu` + `me-render` + `me-physics` + `me-audio` + `me-anim` + `me-agent`.

mod agent_panel;
mod code_editor;
mod animator_layers_3d;
mod animator_panel;
mod animator_override_layers;
mod animator_override_preview;
mod animator_sub_state_machine;
mod animator_sub_state_machine_3d;
mod audio_mixer_actions;
mod audio_mixer_echo;
mod audio_mixer_input;
mod audio_mixer_compressor;
mod audio_mixer_low_pass;
mod audio_mixer_number;
mod audio_mixer_panel;
mod audio_mixer_processing;
mod audio_mixer_reverb;
mod inspector_audio_routing;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_audio_mixer;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_spatial_audio;
mod animator_skin3d_ext;
mod asset_cache;
mod asset_db;
mod asset_import;
mod skinning_3d;
mod canvas_binding_ui;
mod canvas_color;
mod canvas_clip_gizmos;
mod canvas_clip_ghost;
mod canvas_layout_actions;
mod canvas_layout_ui;
mod canvas_menus;
mod canvas_nav_actions;
mod canvas_nav_gizmos;
mod canvas_nav_ui;
mod canvas_ops;
mod canvas_preview;
mod canvas_scene_camera;
mod canvas_virtual_list_gizmos;
mod color_picker;
mod compositor;
mod console_panel;
mod context_menus;
mod control_actions;
mod controls;
mod controls_ctx;
mod dock_host;
mod editor_cli;
mod font_importer;
mod font_settings_ui;
mod localization_actions;
mod localization_settings_ui;
mod localization_table_ui;
mod localization_ui;
mod font_watcher;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_font_assets;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_localization;
mod localization_preview;
mod inspector_font_ui;
mod game_actions;
mod game_input;
pub mod input_actions_ops;
mod game_nav_bridge;
mod screen_reader;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_screen_reader;
mod gizmo_drag;
#[cfg(any(test, feature = "qa-harness"))]
mod headless;
mod external_projects;
mod external_project_ui;
mod extensions;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_canvas;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_canvas_event_trigger_authoring;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_anim2d_events;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_input_actions;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_virtual_list;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_animator_blend_tree_1d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_canvas_graphic_effects;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_canvas_alpha_hit;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_frame_debugger;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_render_texture;
mod render_texture_actions;
mod render_texture_ui;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_project_save;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_lighting_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_spot_light;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_sprite_normal_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_sprite_adaptive_tiling;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_sprite_shape_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_physics_3d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_polygon_collider_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod edge_collider_2d_verification_args;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_edge_collider_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_composite_collider_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_area_force_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_buoyancy_effector_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_constant_force_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_relative_joint_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_box_cast_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_physics_queries_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_joints_3d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_prefab_overrides;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_particles_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_particles_2d_flipbook;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_particles_2d_script_emit;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_physics_read_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_particles_3d;
mod particle_prefab;
mod particle_gpu_preview;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_platformer_sample;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_audio_ue;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_script_ui;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_script_debugger;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_script_execution_priority;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_skinning_3d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_urp;
mod project_startup;
mod insp_widgets;
mod inspector_actions;
mod prefab_input;
mod inspector_2d;
mod inspector_raw_image;
mod inspector_inline_sprite_assets;
mod inspector_particle_2d;
mod inspector_particle_3d;
mod particle_2d_ops;
mod particle_preview;
mod inspector_anim2d;
mod inspector_2d_actions;
mod inspector_sprite_mask;
mod inspector_canvas_controls;
mod inspector_virtual_list;
mod inspector_virtual_list_actions;
mod inspector_canvas_sprite_swap;
mod inspector_canvas_control_actions;
mod inspector_canvas_group;
mod inspector_canvas_group_actions;
mod inspector_graphic_effects;
mod inspector_image_fill;
mod inspector_image_fill_actions;
mod inspector_standard_controls;
mod inspector_drag_drop;
mod inspector_event_trigger;
mod inspector_drag_drop_actions;
mod inspector_standard_control_actions;
mod inspector_components;
mod inspector_advanced_pbr;
mod inspector_environment_3d;
mod inspector_terrain_3d;
mod inspector_wave12;
mod inspector_wave12_actions;
mod inspector_wave13;
mod git_vcs;
mod git_vcs_ui;
mod gizmo_wave12;
mod inspector_humanoid;
mod inspector_morph_targets;
mod inspector_timeline_director;
#[cfg(test)]
mod wave10_editor_tests;
#[cfg(test)]
mod wave11_editor_tests;
#[cfg(test)]
mod wave12_editor_tests;
#[cfg(test)]
mod wave13_editor_tests;
mod inspector_panel;
pub(crate) mod inspector_pro;
mod inspector_style;
mod input_actions_panel;
mod inspector_skinned_3d;
mod rig_3d;
use inspector_panel::script_ui;
mod inspector_tilemap;
mod keyboard;
mod name_edit;
mod kit;
mod lighting_panel;
mod inspector_lighting_2d;
mod lighting_2d_actions;
mod lighting_2d_gizmos;
mod camera_follow_gizmos;
pub(crate) use controls::scene_2d_gizmo_input::sprite_shape_gizmo;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_camera_follow_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_rigidbody_2d_interpolation;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_line_renderer_2d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_trail_renderer_2d;
#[cfg(test)]
mod camera_follow_editor_tests;
mod inspector_camera_follow_2d;
mod inspector_camera_stack_2d;
mod inspector_virtual_camera_2d;
mod inspector_lod_group;
mod lighting_2d_geometry;
mod inspector_sorting_group;
mod component_search;
mod sorting_group_gizmos;
mod hierarchy_reparent;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_sorting_group;
mod lighting_2d_input;
mod lighting_2d_panel;
#[cfg(test)]
mod lighting_2d_tests;
mod menu_engine;
mod menus;
mod native_dock;
mod mesh_inspector;
mod mesh_import_inspector;
mod modal_windows;
mod unified_history;
#[cfg(test)]
mod wave8_editor_tests;
#[cfg(test)]
mod wave9_editor_tests;
mod build_scenes;
mod player_build;
mod package_preview;
mod panels;
mod physics_2d;
mod physics_material_2d;
mod composite_scene;
mod polygon_vertices;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_gpu_profiler;
mod gpu_profiler_ui;
mod gpu_profiler_host;
mod profiler_panel;
mod profiler_cpu;
mod slow_frame;
mod project_panel;
mod rect_tool;
mod rect_tool_layout;
mod rect_tool_projection;
mod sample_presets;
mod scene_camera;
mod quick_search;
mod scene_document;
mod scene_leave;
mod selection;
mod scene_ops;
mod play_scene_switch;
mod script_debug_ui;
mod script_hot_reload;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_script_hot_reload;
mod sprite_importer;
#[cfg(test)]
mod sprite_normal_tests;
mod sprite_atlas_ui;
mod sprite_authoring_ui;
mod inspector_skin2d;
mod inspector_ik2d;
#[cfg(test)]
mod skin2d_editor_tests;
mod scene_ik2d_overlay;
mod scene_skin2d_overlay;
mod scene_sprite_adaptive;
mod scene_sprite_mask_overlay;
mod timeline_2d_bones;
mod sprite_slice_editor;
mod sprite_draft_feedback;
mod sprite_draft_leave;
mod state;
mod surface_preview;
mod theme_ext;
mod rule_tile_actions;
mod rule_tile_variant;
mod rule_tile_diagnostics;
mod rule_tile_ui;
mod tile_anim_scene_preview;
mod tile_brush_rule_preview;
mod tile_palette;
mod texture_inspector;
mod timeline_curves;
mod timeline_2d_panel;
mod timeline_2d_actions;
mod timeline_panel;
mod legacy_animation;
mod tool_actions;
mod tool_state;
mod urp_settings;
mod preview_lighting;
mod viewport_scene;
mod nav_actions;
mod nav_panel;
mod inspector_nav;
mod inspector_ragdoll_3d;
mod gizmo_wave7;
mod inspector_decal;
mod inspector_reflection_probe;
mod inspector_post_process_volume;
#[cfg(test)]
mod wave7_editor_tests;
mod inspector_render_layers_3d;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_nav3d;
mod lod_viewport;
mod viewport_tabs;
mod workspace;
mod native_events;

use asset_import::populate_default_scene;
use compositor::EditorCompositor;
use controls::{hover_name, EditorInputController};
use me_anim::AnimPlugin;
use me_app::{App, CorePlugin, FrameExecutionMode};
use me_audio::AudioPlugin;
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};
use me_physics::PhysicsPlugin;
use me_render::RenderPlugin;
use me_scene::ScenePlugin;
use me_script::ScriptPlugin;
use me_ui::{SplitAxis, UiTree};
use state::{EditorState, WindowAction, scene_recovery};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{DeviceId, ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{CursorIcon, ResizeDirection, Window, WindowId};

pub(crate) use game_input::viewport_dimensions;
pub(crate) use viewport_scene::{ViewportSceneSlot, build_viewport_scene, collect_active_views, overlay_cfg};

pub(crate) fn build_editor_app(headless_audio: bool) -> App {
    let mut app = build_editor_shell_app(headless_audio);
    populate_default_scene(&mut app);
    font_watcher::mount(&mut app);
    app
}

fn build_editor_shell_app(headless_audio: bool) -> App {
    let mut app = App::new();
    app.add_plugin(CorePlugin)
        .add_plugin(RenderPlugin)
        .add_plugin(ScenePlugin)
        .add_plugin(me_ui_bridge::GameUiBridgePlugin)
        .add_plugin(PhysicsPlugin)
        .add_plugin(me_scene::tilemap_physics::TilemapPhysicsPlugin)
        .add_plugin(AudioPlugin { headless: headless_audio })
        .add_plugin(AnimPlugin)
        .add_plugin(me_scene::animation_2d::AnimationPlugin2D)
        .add_plugin(ScriptPlugin)
        .add_plugin(me_scene::camera_follow_2d::CameraFollow2DPlugin)
        .add_plugin(me_scene::SceneParticlePlugin2D)
        .add_plugin(me_scene::SceneParticlePlugin3D)
        .insert_resource(me_render::AuthoritativeScene::default())
        .insert_resource(me_script::ScriptSceneGizmos::default())
        .insert_resource(FrameExecutionMode::EditorLowLatency)
        .insert_resource(game_input::GameInputState::default());
    me_scene::register_ragdoll_3d_systems(&mut app);
    tile_anim_scene_preview::register_runtime(&mut app);
    app.add_systems(me_app::Stage::First, play_scene_switch::frame_boundary);
    state::audio::production::install(&mut app, headless_audio);
    app
}

pub(crate) fn gpu_label(gpu: &GpuDevice) -> String {
    let info = gpu.adapter.get_info();
    format!("{:?} · {}", info.backend, info.name)
}

enum EditorUserEvent {
    StartupFailed,
    #[cfg(windows)]
    ScreenReader(screen_reader::windows::Event),
}

struct NativeEditorRunner {
    docks: native_dock::Hosts,
    #[cfg(windows)]
    screen_reader: Option<screen_reader::windows::WindowScreenReader>,
    event_proxy: winit::event_loop::EventLoopProxy<EditorUserEvent>,
    disable_timestamp_query: bool,
    app: App,
    startup_scene: Option<std::path::PathBuf>,
    standalone_startup_scene: bool,
    startup_error: Option<me_project::ProjectError>,
    editor_state: EditorState,
    controls: EditorInputController,
    gamepads: me_platform::NativeGamepads,
    last_tree: Option<UiTree>,
    last_frame_instant: Instant,
    last_present: Option<Instant>,
    startup_profiler: bool,
    startup_play: bool,
    no_activate: bool,
    last_traced_redraw_end: Option<Instant>,
    slow_log: slow_frame::SlowLog,
    cursor_phys: (f64, f64),
    editor_touch: Option<(me_ui_bridge::CanvasTouchKey<DeviceId>, [f32; 2])>,
    window: Option<Arc<Window>>,
    primary_occluded: bool,
    gpu: Option<Arc<GpuDevice>>,
    surface: Option<wgpu::Surface<'static>>,
    primary_acquire_retry: native_dock::AcquireRetry,
    config: Option<wgpu::SurfaceConfiguration>,
    window_capture: Option<me_gpu::NativeWindowCapture>,
    compositor: Option<EditorCompositor>,
    startup_reporter: me_project::StartupReporter,
    idle_settle_frames: u8,
    wake_deadline: Option<Instant>,
    play_advanced_this_batch: bool,
}

fn main() {
    editor_cli::run();
}

fn run_editor(args: &[std::ffi::OsString]) -> me_project::Result<()> {
    let external = if args.iter().any(|arg| arg == "--external-project" || arg == "--creator-link" || arg == "--creator-start-scene" || arg == "--creator-play") {
        let invalid = |message: String| me_project::ProjectError::new("InvalidArgument", message);
        let options = external_projects::inspect::parse(args).map_err(invalid)?;
        if sample_presets::SamplePreset::from_args(args).is_some() || args.iter().any(|arg| matches!(arg.to_str(), Some("--project" | "--scene" | "--mscene" | "--hub-result"))) {
            return Err(invalid("Open a native project or an external project in separate sessions.".into()));
        }
        if options.out.is_some() || options.audit_prefabs || options.scenes.len() > 1 {
            return Err(invalid("Use --nographics for --external-audit-prefabs, --external-out or multiple --external-scene arguments.".into()));
        }
        let cwd = std::env::current_dir().and_then(std::fs::canonicalize).map_err(|error| invalid(error.to_string()))?;
        for path in std::iter::once(&options.root).chain(options.engine.iter()) {
            let source = std::fs::canonicalize(path).map_err(|error| invalid(error.to_string()))?;
            if cwd.starts_with(&source) { return Err(invalid("Launch the editor from outside the Creator project and installation.".into())); }
        }
        Some(options)
    } else { None };
    let project_startup::Startup { project, scene: startup_scene, sample: startup_sample, mut reporter, nographics, profiler, profiler_gpu, play, no_activate, dap_port, screen_reader, disable_timestamp_query } = project_startup::Startup::parse(args)?;
    let standalone_startup_scene = project.is_none() && !startup_sample;
    let mut state = if nographics || external.is_some() { project_startup::editor_state(project) } else { project_startup::native_editor_state(project) };
    if let Some(options) = external {
        external_project_ui::open_cli(&mut state, &options.root, options.scenes.first().map(String::as_str), options.engine.as_deref())
            .map_err(|message| me_project::ProjectError::new("ExternalProjectFailed", message))?;
        if let (Some(entry), Some(engine)) = (options.creator_start_scene, options.engine) {
            state.external_projects.enable_creator_link(options.root, engine, entry, options.creator_play)
                .map_err(|message| me_project::ProjectError::new("CreatorLinkFailed", message))?;
        }
    }
    if profiler_gpu { state.audio.profiler_open = false; state.tools.gpu_profiler.gpu_tab = true; state.tools.gpu_profiler.compact_timeline = false; }
    script_debug_ui::open_startup(&mut state, dap_port);
    if nographics { return project_startup::run_headless(state, startup_scene, reporter, screen_reader); }
    state.defer_profiler_start();
    let event_loop = me_platform::input::build_touch_event_loop::<EditorUserEvent>().map_err(|err| {
        let err = me_project::ProjectError::new("GraphicsInitFailed", err.to_string());
        if let Err(report_error) = reporter.failed(&err) { eprintln!("{report_error}"); }
        err
    })?;
    state.bind_native_chat_history();
    state.code.debugger.enable_native_controls();
    let mut app = build_editor_app(false);
    preview_lighting::restore(&mut state, &mut app);
    if let Err(error) = state.mixer.sync(&mut app) { state.log("WARN", error); }
    state.sync_game_layout(&mut app);
    let mut runner = NativeEditorRunner {
        docks: Default::default(),
        #[cfg(windows)]
        screen_reader: None,
        event_proxy: event_loop.create_proxy(),
        app,
        startup_scene,
        standalone_startup_scene,
        startup_reporter: reporter,
        startup_error: None,
        disable_timestamp_query,
        editor_state: state,
        controls: EditorInputController::default(),
        gamepads: me_platform::NativeGamepads::new(),
        last_tree: None,
        last_frame_instant: Instant::now(),
        last_present: None,
        startup_profiler: profiler,
        startup_play: play,
        no_activate,
        last_traced_redraw_end: None,
        slow_log: slow_frame::SlowLog::default(),
        cursor_phys: (0.0, 0.0),
        editor_touch: None,
        window: None,
        primary_occluded: false,
        primary_acquire_retry: Default::default(),
        gpu: None,
        surface: None,
        config: None,
        window_capture: None,
        compositor: None,
        idle_settle_frames: 4,
        wake_deadline: None,
        play_advanced_this_batch: false,
    };
    let result = event_loop.run_app(&mut runner).map_err(|err| me_project::ProjectError::new("GraphicsInitFailed", err.to_string()));
    runner.startup_reporter.finish_window(runner.startup_error.take().map_or(result, Err))
}
