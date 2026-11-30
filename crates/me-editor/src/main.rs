//! MEngine v2 Pure-Rust Native Editor (`me-editor` · Unity-Aligned Workspace).
//! Built 100% on `me-ui` + `me-gpu` + `me-render` + `me-physics` + `me-audio` + `me-anim` + `me-agent`.

mod agent_panel;
mod animator_panel;
mod asset_cache;
mod asset_db;
mod asset_import;
mod canvas_binding_ui;
mod canvas_color;
mod canvas_clip_gizmos;
mod canvas_clip_ghost;
mod canvas_layout_actions;
mod canvas_layout_ui;
mod canvas_menus;
mod canvas_ops;
mod canvas_preview;
mod canvas_scene_camera;
mod color_picker;
mod compositor;
mod console_panel;
mod context_menus;
mod control_actions;
mod controls;
mod controls_ctx;
mod dock_host;
mod game_input;
mod gizmo_drag;
mod headless;
mod headless_canvas;
mod headless_frame_debugger;
mod headless_lighting_2d;
mod headless_script_ui;
mod headless_urp;
mod project_startup;
mod insp_widgets;
mod inspector_actions;
mod inspector_2d;
mod inspector_particle_2d;
mod particle_2d_ops;
mod particle_preview;
mod inspector_anim2d;
mod inspector_2d_actions;
mod inspector_canvas_controls;
mod inspector_canvas_control_actions;
mod inspector_components;
mod inspector_panel;
use inspector_panel::script_ui;
mod inspector_tilemap;
mod keyboard;
mod kit;
mod lighting_panel;
mod inspector_lighting_2d;
mod lighting_2d_actions;
mod lighting_2d_gizmos;
mod lighting_2d_geometry;
mod lighting_2d_input;
mod lighting_2d_panel;
#[cfg(test)]
mod lighting_2d_tests;
mod menu_engine;
mod menus;
mod mesh_inspector;
mod modal_windows;
mod panels;
mod physics_2d;
mod profiler_panel;
mod project_panel;
mod rect_tool;
mod rect_tool_layout;
mod rect_tool_projection;
mod scene_camera;
mod scene_document;
mod scene_ops;
mod sprite_importer;
mod sprite_atlas_ui;
mod sprite_slice_editor;
mod state;
mod theme_ext;
mod tile_palette;
mod timeline_curves;
mod timeline_2d_panel;
mod timeline_2d_actions;
mod timeline_panel;
mod tool_actions;
mod tool_state;
mod urp_settings;
mod viewport_tabs;
mod workspace;

use asset_import::populate_default_scene;
use compositor::{EditorCompositor, ViewportOverlayConfig};
use controls::{hover_name, EditorInputController};
use me_anim::AnimPlugin;
use me_app::{App, CorePlugin, FrameExecutionMode};
use me_audio::{generate_sine_clip, AudioEngine, AudioPlugin};
use me_base::{Quat, Vec3, Vec4};
use me_ecs::WorldTransform;
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};
use me_physics::PhysicsPlugin;
use me_render::{
    builtin_mesh_aabb, Camera3D, DirectionalLight, ExtractedScene, MeshRenderer, PointLight,
    RenderPipelineAsset, RenderPlugin,
};
use me_scene::ScenePlugin;
use me_script::ScriptPlugin;
use me_ui::{PaintOutput, SplitAxis, UiTree};
use mesh_inspector::resolve_mesh_meta;
use state::{EditorState, FocusPanel, PreviewMode, WindowAction};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use theme_ext::build_ide_theme;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{CursorIcon, ResizeDirection, Window, WindowId};

pub(crate) fn build_editor_app(headless_audio: bool) -> App {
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
        .add_plugin(me_vfx::ParticlePlugin2D)
        .insert_resource(FrameExecutionMode::EditorLowLatency)
        .insert_resource(game_input::GameInputState::default());
    if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
        audio.register_clip("chime", generate_sine_clip(523.25, 0.25, 48_000));
        audio.register_clip("beep", generate_sine_clip(440.0, 0.15, 48_000));
    }
    populate_default_scene(&mut app);
    app
}

pub(crate) fn gpu_label(gpu: &GpuDevice) -> String {
    let info = gpu.adapter.get_info();
    format!("{:?} · {}", info.backend, info.name)
}

pub(crate) fn overlay_cfg(app: &App, state: &EditorState) -> ViewportOverlayConfig {
    let sel = state.selected.filter(|e| app.world.get_entity(*e).is_ok());
    let gizmo_origin = sel.and_then(|e| gizmo_drag::gizmo_origin_for(state, app, e));
    let gizmo_rotation = sel.map(|e| state.gizmo_basis_rotation(app, e)).unwrap_or(Quat::IDENTITY);
    let selection_model = sel
        .filter(|e| app.world.get::<MeshRenderer>(*e).is_some())
        .and_then(|e| app.world.get::<WorldTransform>(e))
        .map(|wt| wt.to_mat4());
    let selection_aabb = sel
        .and_then(|e| app.world.get::<MeshRenderer>(e))
        .map(|mr| {
            state
                .mesh_registry_snapshot
                .iter()
                .find(|m| m.mesh_id == mr.mesh_id)
                .map(|m| (m.aabb_min, m.aabb_max))
                .unwrap_or_else(|| builtin_mesh_aabb(mr.mesh_id))
        });
    let point_light_gizmo = sel.and_then(|e| {
        let pl = app.world.get::<PointLight>(e)?;
        let wt = app.world.get::<WorldTransform>(e)?;
        Some((wt.translation(), pl.range))
    });
    let dir_light_gizmo = sel.and_then(|e| {
        let _dl = app.world.get::<DirectionalLight>(e)?;
        let wt = app.world.get::<WorldTransform>(e)?;
        let dir = (wt.to_mat4() * Vec4::new(0.0, 0.0, -1.0, 0.0)).truncate();
        Some((wt.translation(), dir))
    });
    let camera_frustum = sel.and_then(|e| {
        let cam = app.world.get::<Camera3D>(e)?;
        let wt = app.world.get::<WorldTransform>(e)?;
        Some((wt.to_mat4(), cam.fov_y_degrees, 16.0 / 9.0))
    });
    let extracted = app.world.resource::<ExtractedScene>();
    let camera_frame = if sel.is_some() && sel == extracted.active_camera {
        extracted.pixel_perfect_world_frame(game_input::game_viewport_metrics(&app.world).texture_limit)
    } else { None };
    let (cam_pos, _) = state.scene_camera_pose();
    let gizmo_scale = gizmo_origin
        .map(|o| gizmo_drag::gizmo_scale_at(state, o))
        .unwrap_or_else(|| gizmo_drag::gizmo_scale(state));
    ViewportOverlayConfig {
        show_grid: state.show_grid && !state.scene_is_2d,
        show_gizmos: state.show_gizmos && !state.rect_tool,
        gizmo_mode: state.gizmo_mode,
        gizmo_origin,
        gizmo_rotation,
        gizmo_scale,
        active_axis: state.hovered_gizmo_axis,
        selection_model,
        selection_aabb,
        point_light_gizmo,
        dir_light_gizmo,
        camera_frustum,
        camera_frame,
        camera_pos: cam_pos,
        clip_pixels: None,
    }
}

/// Build `ExtractedScene` for `Scene` (`view_id: 0`, independent editor camera + scene visibility)
/// vs `Game` (`view_id: 2`, `MainCamera`).
pub(crate) fn build_viewport_scene(app: &App, state: &EditorState, is_scene_view: bool, aspect: f32) -> ExtractedScene {
    let extracted = app.world.resource::<ExtractedScene>();
    if !is_scene_view && extracted.active_camera.is_none() {
        return ExtractedScene {
            aspect,
            camera: me_render::ExtractedCamera {
                projection: me_render::CameraProjection::Orthographic,
                clear_flags: me_render::CameraClearFlags::SolidColor,
                clear_color: viewport_tabs::GAME_STAGE_COLOR,
                ..Default::default()
            },
            ..Default::default()
        };
    }
    let mut scene = extracted.clone();
    scene.aspect = aspect;
    if let Some(urp) = app.world.get_resource::<RenderPipelineAsset>() {
        scene.pipeline = *urp;
    }
    scene.env = me_render::SceneEnvironment {
        ambient_intensity: state.tools.ambient_intensity,
        ibl_intensity: state.tools.ibl_intensity,
        fog_enabled: state.tools.fog_enabled,
        fog_color: [state.tools.fog_color[0], state.tools.fog_color[1], state.tools.fog_color[2]],
        fog_density: state.tools.fog_density,
        exposure_ev: state.tools.exposure_ev,
        bloom_enabled: state.tools.bloom_enabled,
        bloom_intensity: state.tools.bloom_intensity,
        bloom_threshold: state.tools.bloom_threshold,
        ssao_enabled: state.tools.ssao_enabled,
        ssao_radius: state.tools.ssao_radius,
    };
    scene.draws.retain(|d| {
        if !EditorState::is_entity_active(app, d.entity) {
            return false;
        }
        if is_scene_view && state.hidden_entities.contains(&d.entity.to_bits()) {
            return false;
        }
        true
    });
    if is_scene_view {
        scene.sprites.retain(|sprite| !state.hidden_entities.contains(&sprite.entity.to_bits()));
        for layer in &mut scene.tilemaps.layers {
            if state.hidden_entities.contains(&layer.entity.to_bits()) || layer.grid_entity.is_some_and(|grid| state.hidden_entities.contains(&grid.to_bits())) {
                layer.visible = false;
            }
        }
        scene.camera = state.build_scene_camera(aspect);
        if state.scene_is_2d {
            scene.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
            scene.camera.clear_color = [0.15, 0.16, 0.18, 1.0];
        }
    } else {
        scene.debug_mode = me_render::DebugViewMode::Lit;
    }
    scene
}

/// Build the interactive 3D Preview scene (`view_id: 1`) for either `Mesh` or `Material` mode.
pub(crate) fn build_preview_scene(app: &App, state: &EditorState, aspect: f32) -> ExtractedScene {
    let mr = state.inspected_entity().and_then(|e| app.world.get::<MeshRenderer>(e).copied());
    let glb_focus = !state.inspector_locked && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets);
    let (mesh_id, meta) = if glb_focus
        && let Some((_, ref gm)) = *state.inspected_glb_meta.borrow()
    {
        (gm.mesh_id, gm.clone())
    } else if state.preview_mode == PreviewMode::Material {
        (1, resolve_mesh_meta(state, 1))
    } else {
        let mid = mr.map(|m| m.mesh_id).unwrap_or(1);
        (mid, resolve_mesh_meta(state, mid))
    };
    ExtractedScene::interactive_preview(
        mesh_id,
        mr,
        state.preview_yaw,
        state.preview_pitch,
        state.preview_zoom,
        meta.sphere_radius,
        Vec3::from_array(meta.local_center()),
        state.preview_debug,
        aspect,
    )
}

pub(crate) type ViewportSceneSlot = Option<(ExtractedScene, u32, u32)>;

use game_input::viewport_dimensions;

/// Assemble all live viewport scenes (`Scene` `0`, `Preview` `1`, `Game` `2`) present in `paint.viewports`!
pub(crate) fn collect_active_views(
    app: &mut App,
    state: &EditorState,
    paint: &PaintOutput,
) -> (ViewportSceneSlot, ViewportSceneSlot, ViewportSceneSlot) {
    let vp0 = paint.viewports.iter().find(|v| v.view_id == 0);
    let vp1 = paint.viewports.iter().find(|v| v.view_id == 1);
    let vp2 = paint.viewports.iter().find(|v| v.view_id == 2);

    let s2 = vp2.and_then(|slot| game_input::sync_game_view(app, state, slot.rect).0);
    if vp2.is_none() && let Some(s) = vp0 {
        let sa = (s.rect.width.max(1.0)) / (s.rect.height.max(1.0));
        app.world.resource_mut::<ExtractedScene>().aspect = sa;
    }

    let s0 = vp0.map(|s| {
        let lw = s.rect.width.round().max(64.0);
        let lh = s.rect.height.round().max(64.0);
        let [w, h] = viewport_dimensions(&app.world, [lw, lh]);
        (build_viewport_scene(app, state, true, lw / lh), w, h)
    });
    let s1 = vp1.map(|s| {
        let w = (s.rect.width.round() as u32).max(64);
        let h = (s.rect.height.round() as u32).max(64);
        (build_preview_scene(app, state, w as f32 / h as f32), w, h)
    });
    (s0, s1, s2)
}

const RESIZE_BAND: f64 = 5.0;

struct NativeEditorRunner {
    app: App,
    startup_scene: Option<std::path::PathBuf>,
    startup_reporter: me_project::StartupReporter,
    startup_error: Option<me_project::ProjectError>,
    editor_state: EditorState,
    controls: EditorInputController,
    last_tree: Option<UiTree>,
    last_frame_instant: Instant,
    cursor_phys: (f64, f64),
    window: Option<Arc<Window>>,
    gpu: Option<Arc<GpuDevice>>,
    surface: Option<wgpu::Surface<'static>>,
    config: Option<wgpu::SurfaceConfiguration>,
    compositor: Option<EditorCompositor>,
}

impl NativeEditorRunner {
    fn fail_startup(&mut self, event_loop: &ActiveEventLoop, error: me_project::ProjectError) {
        if let Err(report_error) = self.startup_reporter.failed(&error) { eprintln!("{report_error}"); }
        self.startup_error = Some(error);
        event_loop.exit();
    }
    fn sync_game_layout(&mut self, size: [u32; 2]) {
        use me_ui::UiRect;
        let slot = if size.contains(&0) {
            self.last_tree = None;
            UiRect::default()
        } else {
            let tree = workspace::build_editor_ui_tree(&build_ide_theme(), &mut self.app, &self.editor_state, size[0] as f32, size[1] as f32);
            let slot = controls_ctx::find_named_rect(&tree, "game_view").unwrap_or_default();
            self.last_tree = Some(tree);
            slot
        };
        self.editor_state.sync_game_slot(&mut self.app, slot);
    }

    fn resize_direction(&self) -> Option<ResizeDirection> {
        let w = self.window.as_ref()?;
        if w.is_maximized() {
            return None;
        }
        let size = w.inner_size();
        let (x, y) = self.cursor_phys;
        let (wf, hf) = (size.width as f64, size.height as f64);
        let (l, r, t, b) = (x < RESIZE_BAND, x > wf - RESIZE_BAND, y < RESIZE_BAND, y > hf - RESIZE_BAND);
        Some(match (l, r, t, b) {
            (true, _, true, _) => ResizeDirection::NorthWest,
            (_, true, true, _) => ResizeDirection::NorthEast,
            (true, _, _, true) => ResizeDirection::SouthWest,
            (_, true, _, true) => ResizeDirection::SouthEast,
            (true, _, _, _) => ResizeDirection::West,
            (_, true, _, _) => ResizeDirection::East,
            (_, _, true, _) => ResizeDirection::North,
            (_, _, _, true) => ResizeDirection::South,
            _ => return None,
        })
    }

    fn apply_window_action(&mut self, event_loop: &ActiveEventLoop) {
        let Some(action) = self.editor_state.window_action.take() else { return };
        let Some(w) = &self.window else { return };
        match action {
            WindowAction::Minimize => w.set_minimized(true),
            WindowAction::ToggleMaximize => w.set_maximized(!w.is_maximized()),
            WindowAction::Close => event_loop.exit(),
            WindowAction::Drag => { let _ = w.drag_window(); }
        }
    }
}

impl ApplicationHandler for NativeEditorRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("MEngine")
            .with_decorations(false)
            .with_inner_size(winit::dpi::LogicalSize::new(1600u32, 900u32));
        let window = match event_loop.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(err) => return self.fail_startup(event_loop, me_project::ProjectError::new("GraphicsInitFailed", err.to_string())),
        };
        self.editor_state.game_window_focus(&mut self.app, window.has_focus());
        let size = window.inner_size();
        let (gpu, surface) = match GpuDevice::new_for_surface(GpuDeviceConfig::default(), Arc::clone(&window)) {
            Ok(resources) => resources,
            Err(err) => return self.fail_startup(event_loop, me_project::ProjectError::new("GraphicsInitFailed", err.to_string())),
        };
        self.app.world.insert_resource(game_input::GameViewportMetrics {
            texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: window.scale_factor() as f32,
        });
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps.formats.iter().copied().find(|f| f.is_srgb()).unwrap_or(caps.formats[0]);
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
            wgpu::PresentMode::Immediate
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        let mut config = surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)).expect("surface config");
        config.format = format;
        config.present_mode = present_mode;
        surface.configure(&gpu.device, &config);
        let mut compositor = EditorCompositor::new(Arc::clone(&gpu), format);
        if let Some(path) = self.startup_scene.take() {
            if let Err(err) = self.editor_state.try_load_mscene_path_into_viewport(&path, &mut self.app, Some(&mut compositor.scene_renderer)) {
                if self.startup_reporter.requested() {
                    return self.fail_startup(event_loop, me_project::ProjectError::at("SceneLoadFailed", &path, err));
                }
                self.editor_state.log("ERR", err);
            }
        } else {
            self.editor_state.select_by_name(&mut self.app, "HeroSphere");
        }
        self.editor_state.gpu_label = gpu_label(&gpu);
        self.editor_state.mesh_registry_snapshot = compositor.scene_renderer.all_meshes().to_vec();
        self.editor_state.apply_camera_to_world(&mut self.app);
        self.last_frame_instant = Instant::now();
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.surface = Some(surface);
        self.config = Some(config);
        self.compositor = Some(compositor);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(true) => self.editor_state.game_window_focus(&mut self.app, true),
            WindowEvent::Focused(false) => {
                self.controls.cancel_canvas_drag(&mut self.editor_state, &mut self.app);
                if crate::color_picker::finish_input_color_drag(&mut self.app, &mut self.editor_state, false) { self.controls.active_drag = None; }
                self.controls.handle_window_focus_lost(&mut self.editor_state, &mut self.app);
            }
            WindowEvent::Resized(new_size) => {
                if let (Some(gpu), Some(surface), Some(cfg)) = (&self.gpu, &self.surface, &mut self.config)
                    && new_size.width > 0
                    && new_size.height > 0
                {
                    cfg.width = new_size.width;
                    cfg.height = new_size.height;
                    surface.configure(&gpu.device, cfg);
                    if let Some(window) = &self.window { window.request_redraw(); }
                }
                self.sync_game_layout([new_size.width, new_size.height]);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(mut metrics) = self.app.world.get_resource_mut::<game_input::GameViewportMetrics>() {
                    metrics.dpi_scale = scale_factor as f32;
                }
                if let Some(size) = self.window.as_ref().map(|window| window.inner_size()) {
                    self.sync_game_layout([size.width, size.height]);
                }
            }
            WindowEvent::ModifiersChanged(mods) => self.controls.modifiers = mods.state(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_phys = (position.x, position.y);
                let icon = match self.resize_direction() {
                    Some(ResizeDirection::East | ResizeDirection::West) => CursorIcon::EwResize,
                    Some(ResizeDirection::North | ResizeDirection::South) => CursorIcon::NsResize,
                    Some(ResizeDirection::NorthWest | ResizeDirection::SouthEast) => CursorIcon::NwseResize,
                    Some(ResizeDirection::NorthEast | ResizeDirection::SouthWest) => CursorIcon::NeswResize,
                    None => {
                        let over = self.last_tree.as_ref().map(|t| hover_name(t, position.x as f32, position.y as f32)).unwrap_or_default();
                        if let Some(sp) = over.strip_prefix("DockSplit_") {
                            let is_h = self
                                .editor_state
                                .dock_split_rects
                                .borrow()
                                .iter()
                                .find(|(p, _, _)| p == sp)
                                .is_some_and(|(_, ax, _)| *ax == SplitAxis::Horizontal);
                            if is_h { CursorIcon::ColResize } else { CursorIcon::RowResize }
                        } else if over == "Splitter_LeftV" {
                            CursorIcon::RowResize
                        } else if over.starts_with("FloatResize_") {
                            CursorIcon::NwseResize
                        } else {
                            CursorIcon::Default
                        }
                    }
                };
                self.controls.handle_cursor_moved(
                    position.x as f32,
                    position.y as f32,
                    self.last_tree.as_ref(),
                    &mut self.editor_state,
                    &mut self.app,
                );
                self.editor_state.flush_game_pointer(&mut self.app);
                if let Some(w) = &self.window { w.set_cursor(self.editor_state.game_cursor_icon(&self.app).unwrap_or(icon)); }
                if let Some(tree) = &self.last_tree {
                    self.editor_state.hovered = hover_name(tree, position.x as f32, position.y as f32);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.controls.handle_window_cursor_left(&mut self.editor_state, &mut self.app);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.controls.handle_wheel(delta, self.last_tree.as_ref(), &mut self.editor_state, &mut self.app);
            }
            WindowEvent::Ime(ime) => self.editor_state.route_native_ime(&mut self.app, ime),
            WindowEvent::KeyboardInput { event, .. } => {
                let renderer = self.compositor.as_mut().map(|c| &mut c.scene_renderer);
                self.controls.handle_key_event(&event, &mut self.editor_state, &mut self.app, renderer);
                self.editor_state.flush_game_pointer(&mut self.app);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.editor_state.flush_game_text(&mut self.app, self.window.as_deref());
                if state == ElementState::Pressed
                    && button == MouseButton::Left
                    && let Some(dir) = self.resize_direction()
                    && let Some(w) = &self.window
                {
                    self.editor_state.release_game_input();
                    self.editor_state.flush_game_pointer(&mut self.app);
                    let _ = w.drag_resize_window(dir);
                    self.sync_game_text_window();
                    return;
                }
                if let Some(tree) = &self.last_tree {
                    let renderer = self.compositor.as_mut().map(|c| &mut c.scene_renderer);
                    self.controls.handle_mouse_button(button, state, tree, &mut self.editor_state, &mut self.app, renderer);
                }
                self.editor_state.flush_game_pointer(&mut self.app);
                self.apply_window_action(event_loop);
            }
            WindowEvent::RedrawRequested => {
                self.editor_state.flush_game_text(&mut self.app, self.window.as_deref());
                if self.window.as_ref().is_some_and(|window| {
                    let size = window.inner_size();
                    size.width == 0 || size.height == 0 || window.is_minimized() == Some(true)
                }) { self.editor_state.play_clock = None; return; }
                let now = Instant::now();
                let frame_dt_ms = (now - self.last_frame_instant).as_secs_f32() * 1000.0;
                self.last_frame_instant = now;
                let dt_sec = (frame_dt_ms * 0.001).clamp(0.001, 0.05);

                if let (Some(gpu), Some(surface), Some(cfg), Some(comp)) = (&self.gpu, &self.surface, &self.config, &mut self.compositor) {
                    let frame_opt = match surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => Some(f),
                        _ => None,
                    };
                    let cpu_t0 = Instant::now();
                    self.controls.apply_camera_fly(&mut self.editor_state, &mut self.app, dt_sec);
                    self.editor_state.flush_game_input(&mut self.app);
                    script_ui::consume_diagnostics(&mut self.editor_state, &mut self.app);
                    me_scene::tilemap_physics::set_tilemap_physics_project(&mut self.app.world, &self.editor_state.project_root, self.editor_state.asset_index_revision);
                    if self.editor_state.is_playing && !self.editor_state.is_paused {
                        if let Some(last) = self.editor_state.play_clock.replace(now) {
                            self.app.tick(now.duration_since(last).as_secs_f32() * self.editor_state.time_scale.clamp(0.0, 4.0));
                        } else {
                            self.app.tick_edit_only();
                        }
                        script_ui::consume_diagnostics(&mut self.editor_state, &mut self.app);
                    } else {
                        self.editor_state.play_clock = None;
                        self.app.tick_edit_only();
                    }
                    physics_2d::report_diagnostics(&mut self.editor_state, &mut self.app);
                    particle_preview::sync(&mut self.editor_state, &self.app, now);
                    inspector_particle_2d::report_invalid(&mut self.editor_state, &self.app);
                    let _ = self.editor_state.step_agent_if_running(&mut self.app, Some(&mut comp.scene_renderer));
                    mesh_inspector::sync_selected_glb_preview(&self.editor_state, &mut comp.scene_renderer);
                    self.editor_state.mesh_registry_snapshot = comp.scene_renderer.all_meshes().to_vec();

                    timeline_2d_actions::sync(&mut self.editor_state, &self.app);
                    timeline_2d_actions::advance(&mut self.editor_state, dt_sec);
                    timeline_2d_actions::refresh_diagnostics(&mut self.editor_state, &mut self.app);
                    let theme = build_ide_theme();
                    let tree = workspace::build_editor_ui_tree(&theme, &mut self.app, &self.editor_state, cfg.width as f32, cfg.height as f32);
                    self.controls.sync_tile_brush_hover(&tree, &mut self.editor_state, &self.app);
                    let paint = comp.collect_ui_paint(&tree);
                    if self.editor_state.game_input.captured && paint.viewports.iter().all(|slot| slot.view_id != 2) {
                        self.editor_state.release_game_input();
                        self.editor_state.flush_game_pointer(&mut self.app);
                    }
                    let (s0, s1, s2) = comp.prepare_views(&mut self.app, &mut self.editor_state, &paint);
                    let ov = overlay_cfg(&self.app, &self.editor_state);

                    if let Some(frame) = frame_opt {
                        let view = frame.texture.create_view(&Default::default());
                        let mut views: Vec<(u32, &ExtractedScene, u32, u32)> = Vec::with_capacity(3);
                        if let Some((ref sc, w, h)) = s0 {
                            views.push((0, sc, w, h));
                        }
                        if let Some((ref sc, w, h)) = s1 {
                            views.push((1, sc, w, h));
                        }
                        if let Some((ref sc, w, h)) = s2 {
                            views.push((2, sc, w, h));
                        }
                        let stats = comp.render_frame_with_debugger(&views, ov, &mut self.editor_state, &paint, &view, [cfg.width, cfg.height]);
                        self.app.world.insert_resource(compositor::GameFrameStats(stats));
                        let cpu_ms = cpu_t0.elapsed().as_secs_f32() * 1000.0;
                        gpu.queue.present(frame);
                        if let Err(err) = self.startup_reporter.ready() {
                            return self.fail_startup(event_loop, err);
                        }
                        me_base::new_profiler_frame();
                        self.editor_state.record_frame_timing(cpu_ms, frame_dt_ms);
                        if self.editor_state.profiler_recording {
                            let fno = self.editor_state.tools.prof_frame_counter;
                            self.editor_state.tools.prof_frame_counter += 1;
                            let dc = self.app.world.resource::<ExtractedScene>().draws.len() as u32;
                            let rb = self.app.world.get_resource::<me_physics::PhysicsWorld3D>().map(|p| p.rigid_body_set.len() as u32).unwrap_or(0);
                            let tris: u32 = self.editor_state.mesh_registry_snapshot.iter().map(|m| m.triangle_count).sum();
                            let vram_kb: f32 = self.editor_state.mesh_registry_snapshot.iter().map(|m| m.vram_bytes as f32 / 1024.0).sum();
                            let sample = tool_state::ProfilerFrameSample::from_live(
                                fno,
                                cpu_ms,
                                (cpu_ms * 0.22).max(0.10),
                                dc,
                                tris,
                                vram_kb,
                                self.app.world.entities().len(),
                                rb,
                                self.editor_state.is_playing,
                            );
                            if self.editor_state.tools.prof_frames.len() >= tool_state::MAX_PROFILER_FRAMES {
                                self.editor_state.tools.prof_frames.pop_front();
                            }
                            self.editor_state.tools.prof_frames.push_back(sample);
                        }
                    }
                    self.last_tree = Some(tree);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
        self.sync_game_text_window();
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        self.editor_state.flush_game_text(&mut self.app, self.window.as_deref());
        self.sync_game_text_window();
    }
}

fn main() {
    let args_os: Vec<_> = std::env::args_os().skip(1).collect();
    if args_os.len() == 1 && args_os[0] == "--engine-info" {
        me_project::print_engine_info(me_project::Role::Editor);
        return;
    }
    let args: Vec<_> = args_os.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
    if let Some(result) = headless_frame_debugger::run_if_requested(&args) {
        if let Err(error) = result {
            eprintln!("Frame Debugger verification failed: {error}");
            std::process::exit(1);
        }
        return;
    }
    me_base::init_telemetry(true);
    if let Some(result) = headless_lighting_2d::run_if_requested(&args) {
        if let Err(error) = result {
            eprintln!("2D lighting verification failed: {error}");
            std::process::exit(1);
        }
        return;
    }
    if headless_script_ui::run_if_requested(&args) { return; }
    if headless_canvas::anim2d::run_if_requested(&args) || headless_canvas::run_if_requested(&args) { return; }
    if args.iter().any(|a| a == "--verify-urp-materials") {
        if let Err(error) = headless_urp::verify(&args) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|a| a == "--verify-m3") {
        headless::run_m3_verification();
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--capture-editor") {
        let out = args.get(i + 1).map(|s| s.as_str()).unwrap_or("tmp/docs-artifacts/unity-realign/editor.png");
        headless::run_capture_editor(Path::new(out), &args);
        return;
    }
    if let Err(err) = run_editor(&args_os) {
        eprintln!("me-editor: {err}");
        std::process::exit(1);
    }
}

fn run_editor(args: &[std::ffi::OsString]) -> me_project::Result<()> {
    let project_startup::Startup { project, scene: startup_scene, mut reporter, nographics } = project_startup::Startup::parse(args)?;
    let mut state = project.map_or_else(EditorState::default, |project| EditorState::for_project(project.root, project.assets));
    if nographics {
        let mut app = build_editor_app(true);
        if let Some(path) = startup_scene && let Err(err) = state.open_scene_document(&path, &mut app) {
            let err = me_project::ProjectError::at("SceneLoadFailed", &path, err);
            if let Err(report_error) = reporter.failed(&err) { eprintln!("{report_error}"); }
            return Err(err);
        }
        app.tick_edit_only();
        return reporter.ready();
    }
    let event_loop = EventLoop::new().map_err(|err| {
        let err = me_project::ProjectError::new("GraphicsInitFailed", err.to_string());
        if let Err(report_error) = reporter.failed(&err) { eprintln!("{report_error}"); }
        err
    })?;
    let mut runner = NativeEditorRunner {
        app: build_editor_app(false),
        startup_scene,
        startup_reporter: reporter,
        startup_error: None,
        editor_state: state,
        controls: EditorInputController::default(),
        last_tree: None,
        last_frame_instant: Instant::now(),
        cursor_phys: (0.0, 0.0),
        window: None,
        gpu: None,
        surface: None,
        config: None,
        compositor: None,
    };
    event_loop.run_app(&mut runner).map_err(|err| me_project::ProjectError::new("GraphicsInitFailed", err.to_string()))?;
    runner.startup_error.map_or(Ok(()), Err)
}
