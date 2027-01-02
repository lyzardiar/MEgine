//! Native window event loop handler and per-frame redraw orchestration for `NativeEditorRunner`.

use crate::{
    ActiveEventLoop, ApplicationHandler, Arc, CursorIcon, EditorCompositor, EditorUserEvent,
    ElementState, GpuDevice, GpuDeviceConfig, Instant, MouseButton, NativeEditorRunner,
    ResizeDirection, SplitAxis, Window, WindowAction, WindowEvent, WindowId, asset_import,
    code_editor, control_actions, dock_host, external_project_ui, font_watcher, game_input,
    gpu_label, hover_name, inspector_particle_2d, inspector_sorting_group, mesh_inspector,
    modal_windows, native_dock, nav_actions, overlay_cfg, particle_preview, physics_2d,
    profiler_cpu, profiler_panel, project_panel, scene_ik2d_overlay, scene_leave, scene_recovery,
    script_debug_ui, script_hot_reload, script_ui, slow_frame, sprite_slice_editor, state,
    surface_preview, tile_anim_scene_preview, timeline_2d_actions, timeline_panel, tool_state,
    wgpu, workspace,
};
#[cfg(windows)]
use crate::screen_reader;

impl NativeEditorRunner {
    fn sync_profiler_workers(&self) -> bool {
        let state = &self.editor_state;
        let recording = state.frame_timing.profiler_recording && state.dock.is_tab_present("profiler");
        profiler_cpu::workers::set_recording(recording);
        recording
    }

    pub(crate) fn needs_continuous_redraw(&self) -> bool {
        let s = &self.editor_state;
        (s.is_playing && !s.is_paused)
            || s.frame_timing.profiler_recording && self.profiler_output_drawable()
            || !self.controls.fly_keys.is_empty()
            || self.controls.active_drag.is_some()
            || self.controls.inspector_drag.is_some()
            || s.dock_drag.is_some() || s.prefab_drag.is_some() || s.material_drag.is_some()
            || s.hier_drag_entity.is_some() || s.ik2d_drag.is_some()
            || s.lighting_slider.is_some() || s.lighting_number.is_some()
            || s.project_split.dragging() || s.sprite_normal_preview.drag.is_some()
            || s.inspector_pro.submenu_grace.is_some()
            || s.inspector_pro.needs_ping_redraw()
            || s.prefab_ui.ping.as_ref().is_some_and(|(_, t)| t.elapsed().as_millis() < 650)
            || s.script_ui.hierarchy_flash.as_ref().is_some_and(|(_, t)| t.elapsed().as_secs_f32() < 1.25)
            || project_panel::marquee::active(s)
            || matches!(s.particle_preview.playback(), particle_preview::Playback::Playing | particle_preview::Playback::Seeking(_))
            || s.anim2d.preview.as_ref().is_some_and(|p| p.playing)
            || timeline_panel::preview::current(s).is_some_and(|p| p.running)
            || (!s.is_playing && s.scene_is_2d && s.dock.is_tab_active("scene_view") && !s.tools.frame_dbg.frozen(0)
                && tile_anim_scene_preview::view_clock(s, &self.app, state::ViewportTab::Scene).is_some())
            || s.agent_busy() || s.copilot_probe_running() || s.asset_refresh.running() || s.git_vcs.running() || s.player_build.running()
            || s.code.debugger.reload_pending() || s.code.debugger.paused.is_some()
            || s.tools.frame_dbg.status == tool_state::frame_debugger_actions::Status::Armed
            || self.compositor.as_ref().is_some_and(|c| {
                let stats = c.scene_renderer.realtime_probe_stats();
                stats.active_phase.is_some() || stats.pending_queue_len > 0
            })
    }
    fn fail_startup(&mut self, event_loop: &ActiveEventLoop, error: me_project::ProjectError) {
        self.startup_error.get_or_insert(error);
        event_loop.exit();
    }
}

impl ApplicationHandler<EditorUserEvent> for NativeEditorRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            self.editor_state.game_window_focus(&mut self.app, window.has_focus());
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("MEngine")
            .with_active(!self.no_activate)
            .with_decorations(false)
            .with_inner_size(winit::dpi::LogicalSize::new(1600u32, 900u32));
        #[cfg(windows)]
        let attrs = attrs.with_visible(false);
        let window = match event_loop.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(err) => return self.fail_startup(event_loop, me_project::ProjectError::new("GraphicsInitFailed", err.to_string())),
        };
        #[cfg(windows)]
        {
            self.screen_reader = Some(screen_reader::windows::WindowScreenReader::new(event_loop, &window, self.event_proxy.clone()));
            window.set_visible(true);
        }
        self.editor_state.game_window_focus(&mut self.app, window.has_focus());
        font_watcher::start_native(&mut self.editor_state, &self.app, Self::background_redraw(&window));
        self.editor_state.code.diagnostics_redraw = Some(Arc::new(Self::background_redraw(&window)));
        me_render::MaterialTextureBank::prewarm_studio_environment();
        let size = window.inner_size();
        let (gpu, surface) = match GpuDevice::new_for_surface(GpuDeviceConfig { disable_timestamp_query: self.disable_timestamp_query, ..Default::default() }, Arc::clone(&window)) {
            Ok(resources) => resources,
            Err(err) => return self.fail_startup(event_loop, me_project::ProjectError::new("GraphicsInitFailed", err.to_string())),
        };
        let preparation = self.startup_scene.as_deref().filter(|_| !self.standalone_startup_scene).and_then(|path| {
            let cap = self.app.world.get_resource::<me_render::RenderPipelineAsset>().copied().unwrap_or_default().max_texture_size;
            asset_import::LegacyStartupPreparation::start(&self.editor_state.project_root, path, &gpu, cap)
        });
        let side = native_dock::surface_limit(&gpu);
        window.set_max_inner_size(Some(winit::dpi::PhysicalSize::new(side, side)));
        let size = native_dock::surface_size(&gpu, size);
        let ui_scale = (window.scale_factor() as f32).clamp(0.5, 4.0);
        self.editor_state.ui_scale_factor = ui_scale;
        self.app.world.insert_resource(game_input::GameViewportMetrics {
            texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: ui_scale,
        });
        self.editor_state.sync_game_layout(&mut self.app);
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps.formats.iter().copied().find(|f| f.is_srgb()).unwrap_or(caps.formats[0]);
        let uncap_fps = std::env::var_os("MEGINE_UNCAP_FPS").is_some_and(|v| v == "1");
        let present_mode = if uncap_fps && caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
            wgpu::PresentMode::Immediate
        } else if uncap_fps && caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
            wgpu::PresentMode::Immediate
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        let mut config = surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)).expect("surface config");
        config.format = format;
        config.present_mode = present_mode;
        tracing::debug!(target: "me_editor::slow_frame", ?present_mode, uncap_fps, width = config.width, height = config.height, "editor primary surface");
        self.window_capture = me_gpu::NativeWindowCapture::configure(&caps, &mut config);
        surface.configure(&gpu.device, &config);
        let mut compositor = EditorCompositor::with_initial_material_plan(Arc::clone(&gpu), format, preparation.as_ref().and_then(asset_import::LegacyStartupPreparation::texture_plan));
        compositor.set_map_wake(Self::background_redraw(&window));
        self.editor_state.finish_native_startup_assets();
        self.editor_state.set_mask_checks(&mut self.app, true);
        scene_recovery::bind_native(&mut self.editor_state);
        if let Some(path) = self.startup_scene.take() {
            if let Err(err) = self.editor_state.load_launch_scene_with_preparation(&path, self.standalone_startup_scene, &mut self.app, Some(&mut compositor.scene_renderer), preparation) {
                if !scene_recovery::allow_launch_failure(&mut self.editor_state, &err) {
                    return self.fail_startup(event_loop, me_project::ProjectError::at("SceneCorruptOrUnsupported", &path, err));
                }
            }
        } else {
            self.editor_state.select_by_name(&mut self.app, "HeroSphere");
        }
        if std::mem::take(&mut self.startup_play) && !scene_recovery::pending(&self.editor_state) { control_actions::handle_unity_command("PlayButton", &mut self.editor_state, &mut self.app, Some(&mut compositor.scene_renderer)); }
        if self.startup_profiler {
            control_actions::handle_unity_command("Win_Profiler", &mut self.editor_state, &mut self.app, Some(&mut compositor.scene_renderer));
        }
        self.editor_state.gpu_label = gpu_label(&gpu);
        self.editor_state.mesh_registry_snapshot = compositor.scene_renderer.all_meshes().to_vec();
        self.editor_state.apply_camera_to_world(&mut self.app);
        self.last_frame_instant = Instant::now();
        self.editor_state.native_docks.enabled = cfg!(any(windows, target_os = "macos", target_os = "linux"));
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.primary_acquire_retry = Default::default();
        self.surface = Some(surface);
        self.config = Some(config);
        self.compositor = Some(compositor);
    }
    fn suspended(&mut self, event_loop: &ActiveEventLoop) { self.suspend_window_timing(); self.handle_window_event(event_loop, WindowEvent::Focused(false)); }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        profiler_cpu::workers::set_recording(false);
        self.shutdown_editor();
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.slow_log.flush(false);
        let play_advanced = std::mem::take(&mut self.play_advanced_this_batch);
        self.run_scheduled_wake(event_loop, play_advanced);
        self.sync_profiler_workers();
        self.schedule_editor_wake(event_loop);
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // Logical hover coordinates are stale after either the main or a dock window changes DPI.
        if matches!(&event, WindowEvent::ScaleFactorChanged { .. }) { self.editor_state.hovered.clear(); }
        if !matches!(&event, WindowEvent::RedrawRequested | WindowEvent::Destroyed | WindowEvent::Occluded(true)) {
            self.idle_settle_frames = 4;
            if let Some(window) = &self.window { window.request_redraw(); }
        }
        if let (Some(capture), Some(window)) = (&mut self.window_capture, &self.window)
            && id == window.id() && capture.request_from_event(&event)
        {
            window.request_redraw();
        }
        // External documents are static between events. Schedule the redraw
        // before dispatch because a click may close the preview itself.
        if self.editor_state.external_projects.active()
            && !matches!(&event, WindowEvent::RedrawRequested | WindowEvent::Destroyed | WindowEvent::Occluded(true))
            && let Some(window) = &self.window
        {
            if matches!(&event, WindowEvent::Focused(true)) && id == window.id() {
                self.editor_state.external_projects.check_creator_changes();
            }
            window.request_redraw();
        }
        self.dispatch_native_window(event_loop, id, event);
        self.sync_profiler_workers();
    }
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: EditorUserEvent) {
        match event {
            EditorUserEvent::StartupFailed => event_loop.exit(),
            #[cfg(windows)]
            EditorUserEvent::ScreenReader(event) => self.handle_screen_reader_event(event),
        }
        self.sync_profiler_workers();
    }
}

impl NativeEditorRunner {
    pub(crate) fn request_close(&mut self, event_loop: &ActiveEventLoop) {
        if surface_preview::graph::intercept_quit(&mut self.editor_state) || self.editor_state.external_projects.block_link_exit() {
            if let Some(window) = &self.window { window.request_redraw(); }
            return;
        }
        self.controls.finish_gizmo_drag(&mut self.editor_state, &mut self.app, false);
        self.controls.finish_transform_scrub(&mut self.editor_state, &mut self.app, false);
        scene_leave::request(scene_leave::Action::Exit, &mut self.editor_state, &mut self.app, None);
        if self.editor_state.window_action == Some(WindowAction::CloseConfirmed) {
            self.editor_state.window_action = None;
            event_loop.exit();
        } else if let Some(window) = &self.window { window.request_redraw(); }
    }

    fn handle_window_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        self.handle_window_event_with_play_wake(event_loop, event, false);
    }

    pub(crate) fn handle_window_event_with_play_wake(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent, play_wake: bool) {
        self.editor_state.asset_refresh.native = true;
        self.editor_state.native_sprite_preview.enabled = true;
        let mut frame_timing = None;
        let mut redraw_requested = false;
        match event {
            WindowEvent::CloseRequested => self.request_close(event_loop),
            WindowEvent::Focused(true) => {
                script_hot_reload::focus_changed(&mut self.editor_state);
                self.editor_state.game_window_focus(&mut self.app, true);
                self.editor_state.reload_prefab_sources(&mut self.app);
            }
            WindowEvent::Focused(false) => self.handle_focus_lost(),
            WindowEvent::Occluded(occluded) => {
                self.primary_occluded = occluded;
                if occluded { self.suspend_window_timing(); }
            }
            WindowEvent::Resized(new_size) => {
                if let (Some(gpu), Some(surface), Some(cfg)) = (&self.gpu, &self.surface, &mut self.config)
                    && new_size.width > 0
                    && new_size.height > 0
                {
                    let size = native_dock::surface_size(gpu, new_size);
                    native_dock::resize_surface(gpu, surface, cfg, size, self.window.as_deref(), None, &mut self.primary_acquire_retry);
                    if let Some(window) = &self.window { window.request_redraw(); }
                }
                self.sync_game_layout([new_size.width, new_size.height]);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => self.handle_primary_scale_change(event_loop, scale_factor),
            WindowEvent::ModifiersChanged(mods) => {
                self.editor_state.sorting_group.modifiers = [mods.state().shift_key(), mods.state().alt_key()];
                self.controls.update_gizmo_modifiers(mods.state(), &mut self.editor_state, &mut self.app);
                self.editor_state.game_modifiers(&mut self.app, me_platform::Modifiers::from_winit(mods.state()));
            }
            WindowEvent::Touch(touch) => self.handle_touch(event_loop, touch),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_phys = (position.x, position.y);
                let [lx, ly] = native_dock::logical_point([position.x, position.y], self.editor_state.ui_scale_factor);
                let over = self.last_tree.as_ref().map(|t| hover_name(t, lx, ly)).unwrap_or_default();
                let icon = match self.resize_direction() {
                    Some(ResizeDirection::East | ResizeDirection::West) => CursorIcon::EwResize,
                    Some(ResizeDirection::North | ResizeDirection::South) => CursorIcon::NsResize,
                    Some(ResizeDirection::NorthWest | ResizeDirection::SouthEast) => CursorIcon::NwseResize,
                    Some(ResizeDirection::NorthEast | ResizeDirection::SouthWest) => CursorIcon::NeswResize,
                    None => {
                        if self.controls.value_scrub_dragging
                            || matches!(self.controls.active_drag, Some(crate::controls::ActiveDrag::ScrubTransform(_) | crate::controls::ActiveDrag::ScrubUv { .. }))
                            || over == "SortingGroupOrderScrub"
                            || inspector_sorting_group::actions::dragging(&self.editor_state)
                            || (over.starts_with("Scrub_") && over.ends_with("::ax"))
                        {
                            CursorIcon::EwResize
                        } else if over == crate::mesh_inspector::RESIZE_GRIP
                            || matches!(self.controls.inspector_drag, Some(crate::controls::InspectorDrag::PreviewResize { .. }))
                            || over == "Splitter_LeftV"
                            || over == crate::inspector_components::static_preview::GRIP
                        {
                            CursorIcon::RowResize
                        } else if over == crate::panels::inspector_scroll::LABEL_SPLIT_ID
                            || over.starts_with("InspLabelSplit_")
                            || matches!(self.controls.inspector_drag, Some(crate::controls::InspectorDrag::InspectorLabelSplit { .. }))
                            || over == project_panel::split::ID
                            || self.editor_state.project_split.dragging()
                        {
                            CursorIcon::ColResize
                        } else if let Some(sp) = over.strip_prefix("DockSplit_") {
                            let is_h = self
                                .editor_state
                                .dock_split_rects
                                .borrow()
                                .iter()
                                .find(|(p, _, _)| p == sp)
                                .is_some_and(|(_, ax, _)| *ax == SplitAxis::Horizontal);
                            if is_h { CursorIcon::ColResize } else { CursorIcon::RowResize }
                        } else if matches!(self.controls.active_drag, Some(crate::controls::ActiveDrag::PreviewOrbit))
                            || matches!(self.controls.inspector_drag, Some(crate::controls::InspectorDrag::CompReorder { active: true, .. }))
                        {
                            CursorIcon::Grabbing
                        } else if over == "MaterialPreviewViewport" {
                            CursorIcon::Grab
                        } else if over == "InspEntityName"
                            || over == "InspSearchBox"
                            || over.starts_with("InspSearchBox_")
                            || over.ends_with("_Val")
                            || (over.starts_with("Scrub_") && !over.ends_with("::ax"))
                        {
                            CursorIcon::Text
                        } else if over.starts_with("InspectorScrollThumb")
                            || over.starts_with("OpenColor_")
                            || over.starts_with("Fold_")
                            || over.starts_with("CompMenu_")
                            || over.starts_with("InspPanelMenuBtn")
                            || over.starts_with("InspDebugModeBtn")
                            || over.starts_with("InspToolbar")
                            || over.starts_with("PreviewMode_")
                            || over.starts_with("PrevShade_")
                            || crate::inspector_pro::ping::is_command(over.as_str())
                            || matches!(
                                over.as_str(),
                                "InspTagPick" | "InspLayerPick" | "InspLayerBtn" | "InspStaticFlagsBtn"
                                    | "InspActiveToggle" | "InspStaticToggle" | "OpenAddCompBtn"
                                    | "MaterialPickBtn" | "InspMeshField" | "PrevResetOrbitBtn"
                            )
                        {
                            CursorIcon::Pointer
                        } else if over.starts_with("FloatResize_") {
                            CursorIcon::NwseResize
                        } else if over == "FdAttachmentViewport" && self.editor_state.tools.frame_dbg.pixel_history.picking {
                            CursorIcon::Crosshair
                        } else {
                            CursorIcon::Default
                        }
                    }
                };
                self.controls.handle_cursor_moved_with_hover(lx, ly, self.last_tree.as_ref(), Some(&over), &mut self.editor_state, &mut self.app);
                self.editor_state.flush_game_pointer(&mut self.app);
                if let Some(w) = self.source_window() { w.set_cursor(if self.editor_state.hier_drop_invalid { CursorIcon::NotAllowed } else { self.editor_state.game_cursor_icon(&self.app).unwrap_or(icon) }); }
                if self.last_tree.is_some() { self.editor_state.hovered = over; }
            }
            WindowEvent::CursorLeft { .. } => {
                self.controls.handle_window_cursor_left(&mut self.editor_state, &mut self.app);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.controls.handle_wheel(delta, self.last_tree.as_ref(), &mut self.editor_state, &mut self.app);
            }
            WindowEvent::Ime(ime) => self.editor_state.route_native_ime(&mut self.app, ime),
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => {
                let renderer = self.compositor.as_mut().map(|c| &mut c.scene_renderer);
                if !is_synthetic || !self.editor_state.game_capture_owned() {
                    self.controls.handle_key_event(&event, &mut self.editor_state, &mut self.app, renderer);
                    inspector_sorting_group::actions::cancel_stale(&mut self.editor_state, &mut self.app);
                }
                self.editor_state.flush_game_pointer(&mut self.app);
                self.apply_window_action(event_loop);
            }
            WindowEvent::MouseInput { state, button, .. } => {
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
                    if !self.controls.dock_tab_captured() {
                        self.editor_state.track_uncaptured_game_mouse(&mut self.app, tree, self.controls.cursor_px, button, state.is_pressed());
                    }
                    let renderer = self.compositor.as_mut().map(|c| &mut c.scene_renderer);
                    self.controls.handle_mouse_button(button, state, tree, &mut self.editor_state, &mut self.app, renderer);
                }
                self.editor_state.flush_game_pointer(&mut self.app);
                self.apply_window_action(event_loop);
            }
            WindowEvent::RedrawRequested => {
                if !play_wake { frame_timing = slow_frame::Timing::start(self.last_traced_redraw_end.take(), Some(&mut self.slow_log)); }
                modal_windows::poll(&mut self.editor_state, &mut self.app, self.window.as_ref());
                external_project_ui::poll_window(self, event_loop);
                if play_wake && !self.editor_state.game_live() { return; }
                if external_project_ui::render_window(self) { self.editor_state.suspend_present_timing(&mut self.last_present); return; }
                self.editor_state.poll_asset_refresh(&mut self.app);
                self.editor_state.git_vcs.poll(&self.editor_state.project_root);
                self.sync_game_host_dpi();
                if !play_wake && self.editor_state.frame_timing.profiler_start_pending {
                    let drawable = self.profiler_output_drawable();
                    self.editor_state.start_pending_profiler(drawable);
                }
                let profiler_recording = self.sync_profiler_workers();
                let layout_suspended = self.primary_layout_suspended();
                let drawable = self.workspace_drawable(layout_suspended);
                if layout_suspended {
                    if self.last_tree.is_some() || self.editor_state.game_input.captured { self.sync_game_layout([0; 2]); }
                    self.sync_game_text_window();
                    if !self.editor_state.game_live() { self.editor_state.play_clock = None; }
                    self.editor_state.suspend_present_timing(&mut self.last_present);
                    self.editor_state.tile_preview_clock.hold();
                    if !play_wake {
                        script_debug_ui::frame_unwound(&mut self.editor_state, &mut self.app);
                        script_hot_reload::poll(&mut self.editor_state, &mut self.app);
                        crate::inspector_panel::prefab::apply::finish_write(&mut self.editor_state, &mut self.app);
                        return;
                    }
                }
                // While hidden, only the timer advances Play. Window events can still arrive.
                if !play_wake && !drawable && self.editor_state.game_live() { return; }
                let input_poll_started = frame_timing.is_some().then(Instant::now);
                let gamepads = self.gamepads.poll();
                if let (Some(timing), Some(started)) = (&mut frame_timing, input_poll_started) { timing.input_poll = Some(started.elapsed()); }
                let now = Instant::now();
                let frame_dt_ms = (now - self.last_frame_instant).as_secs_f32() * 1000.0;
                self.last_frame_instant = now;
                let dt_sec = (frame_dt_ms * 0.001).clamp(0.001, 0.05);

                if let (Some(gpu), Some(surface), Some(cfg), Some(comp)) = (&self.gpu, &mut self.surface, &mut self.config, &mut self.compositor) {
                    use tool_state::{CpuStage, CpuStageTimer, ProfilerCounters, ProfilerFrameSample};
                    use profiler_cpu::{Scope, measure};

                    let cpu_t0 = Instant::now();
                    comp.canvas.poll_render_texture_index(&mut self.editor_state, now);
                    comp.canvas.native_previews.tick(&mut self.editor_state, now);
                    sprite_slice_editor::removal::poll(&mut self.editor_state, &mut self.app, Some(&mut comp.scene_renderer));
                    let mut cpu_profile = profiler_recording.then(|| CpuStageTimer::new_native(cpu_t0));
                    if self.editor_state.game_live() {
                        comp.canvas.advance_scene(&mut self.app, &mut self.editor_state, &mut comp.scene_renderer);
                    }
                    let (_, font_watch) = profiler_cpu::measure_with_timestamps(Scope::FontWatch, frame_timing.is_some(), || font_watcher::frame_start(&mut self.editor_state, &mut self.app, comp, now));
                    if let (Some(timing), Some((start, end))) = (&mut frame_timing, font_watch) { timing.font_watch = Some(end - start); }
                    self.controls.apply_camera_fly(&mut self.editor_state, &mut self.app, dt_sec);
                    let focused = self.docks.focused.and_then(|wid| self.docks.windows.get(&wid)).map(|host| Arc::clone(&host.window));
                    let window = focused.as_deref().or(self.window.as_deref());
                    #[cfg(windows)]
                    if self.screen_reader.as_ref().is_some_and(screen_reader::windows::WindowScreenReader::has_pending)
                        || self.docks.windows.values().any(|host| host.reader.has_pending()) {
                        self.editor_state.sync_game_lifecycle(&mut self.app);
                        comp.canvas.sync_mask_assets(&mut self.app, &mut self.editor_state, &mut comp.scene_renderer);
                        self.editor_state.refresh_canvas_reference(&mut self.app);
                    }
                    measure(Scope::GameInput, || {
                        #[cfg(windows)]
                        self.editor_state.flush_game_input_frame_with(&mut self.app, frame_dt_ms * 0.001, gamepads, window, |state, canvas, world, output| {
                            if let (Some(reader), Some(window)) = (&mut self.screen_reader, &self.window) {
                                reader.drain(window, state, canvas, world, self.last_tree.as_ref(), output);
                            }
                            for host in self.docks.windows.values_mut() {
                                host.reader.drain(&host.window, state, canvas, world, self.last_tree.as_ref(), output);
                            }
                        });
                        #[cfg(not(windows))]
                        self.editor_state.flush_game_input_frame(&mut self.app, frame_dt_ms * 0.001, gamepads, window);
                    });
                    script_ui::consume_diagnostics(&mut self.editor_state, &mut self.app);
                    state::audio::inspection::poll(&mut self.editor_state, &mut self.app);
                    state::audio::production::report_listener_warning(&mut self.editor_state, &mut self.app);
                    me_scene::tilemap_physics::set_tilemap_physics_project(&mut self.app.world, &self.editor_state.project_root, self.editor_state.asset_index_revision);
                    if let Some(mut registry) = self.app.world.get_resource_mut::<me_scene::BehaviorTreeRegistry3D>() {
                        registry.set_project_root(self.editor_state.project_root.clone());
                    }
                    if let Some(mut dlc) = self.app.world.get_resource_mut::<me_scene::DlcMountRegistry>()
                        && dlc.project_root() != Some(self.editor_state.project_root.as_path())
                    {
                        dlc.set_project_root(self.editor_state.project_root.clone());
                    }
                    let mut close = false;
                    let mut native = script_debug_ui::NativePauseFrame { window: self.window.as_ref(), gpu, surface, config: cfg, compositor: comp, close: &mut close, #[cfg(windows)] acquire_retry: &mut self.primary_acquire_retry };
                    let input_frame = self.app.world.resource::<me_app::Time>().frame_count;
                    let was_playing = self.editor_state.is_playing;
                    if measure(Scope::AdvanceEditor, || native.advance(&mut self.editor_state, &mut self.app, now)) {
                        self.last_frame_instant = Instant::now();
                        self.editor_state.suspend_present_timing(&mut self.last_present);
                        self.controls.finish_gizmo_drag(&mut self.editor_state, &mut self.app, false);
                        self.controls.finish_transform_scrub(&mut self.editor_state, &mut self.app, false);
                        self.controls.active_drag = None;
                    } else if was_playing != self.editor_state.is_playing {
                        self.controls.finish_gizmo_drag(&mut self.editor_state, &mut self.app, false);
                        self.controls.finish_transform_scrub(&mut self.editor_state, &mut self.app, false);
                    }
                    if self.app.world.resource::<me_app::Time>().frame_count != input_frame {
                        self.play_advanced_this_batch |= !play_wake;
                        me_ui_bridge::begin_game_touches(&mut self.app.world);
                    }
                    self.editor_state.flush_game_action_save(&mut self.app);
                    let game_captured = drawable && self.editor_state.game_captured();
                    if !game_captured { self.gamepads.stop_vibration(); }
                    if let Some(mut input) = self.app.world.get_resource_mut::<me_script::ScriptGameInput>() {
                        for command in input.take_gamepad_vibration().filter(|_| game_captured) {
                            self.gamepads.vibrate(command.id, command.low, command.high, std::time::Duration::from_millis(command.duration_ms.into()));
                        }
                    }
                    if close { self.request_close(event_loop); return; }
                    state::audio::production::advance_edit_preview(&mut self.app, f64::from(dt_sec));
                    physics_2d::report_diagnostics(&mut self.editor_state, &mut self.app);
                    particle_preview::sync(&mut self.editor_state, &mut self.app, now);
                    inspector_particle_2d::report_invalid(&mut self.editor_state, &self.app);
                    code_editor::finish_rename(&mut self.editor_state);
                    let _ = self.editor_state.step_agent_if_running(&mut self.app, Some(&mut comp.scene_renderer));
                    mesh_inspector::sync_mesh_inspector(&mut self.editor_state, &mut comp.scene_renderer);

                    timeline_2d_actions::sync(&mut self.editor_state, &self.app);
                    timeline_2d_actions::advance(&mut self.editor_state, dt_sec);
                    timeline_panel::preview::advance(&mut self.editor_state, &self.app, dt_sec);
                    timeline_2d_actions::refresh_diagnostics(&mut self.editor_state, &mut self.app);
                    tile_anim_scene_preview::advance(&mut self.editor_state, &self.app, Instant::now());
                    comp.canvas.sync_swap_inspector(&mut self.app, &mut self.editor_state, &mut comp.scene_renderer);
                    comp.canvas.sync_adaptive_inspector(&mut self.app, &mut self.editor_state, &mut comp.scene_renderer);
                    nav_actions::link::reconcile(&mut self.editor_state, &self.app);
                    project_panel::marquee::advance(self.last_tree.as_ref(), &mut self.editor_state, dt_sec);
                    if !drawable || play_wake {
                        crate::inspector_panel::prefab::apply::finish_write(&mut self.editor_state, &mut self.app);
                        if drawable { self.editor_state.record_primary_present_miss(self.last_present, Instant::now()); }
                        else { self.suspend_window_timing(); }
                        self.sync_game_text_window();
                        return;
                    }
                    if let Some(profile) = &mut cpu_profile { profile.finish_stage(CpuStage::Update, Instant::now()); }
                    if let Some(timing) = &mut frame_timing { timing.ui_started = Some(Instant::now()); }
                    if self.editor_state.open_menu == state::OpenMenu::None || self.editor_state.submenu_id.is_none() {
                        self.editor_state.inspector_pro.submenu_grace = None;
                    } else if let Some((_, since)) = self.editor_state.inspector_pro.submenu_grace.as_ref()
                        && since.elapsed() >= std::time::Duration::from_millis(220)
                    {
                        self.editor_state.inspector_pro.submenu_grace = None;
                        crate::menu_engine::navigation::truncate(&mut self.editor_state, 0);
                    }
                    if self.editor_state.inspector_pro.project_ping.as_ref().is_some_and(|p| {
                        p.started_at.elapsed().as_secs_f32() >= crate::inspector_pro::state_ext::ProjectPing::DURATION_SECS + 0.12
                    }) {
                        self.editor_state.inspector_pro.project_ping = None;
                    }
                    profiler_panel::memory::sample_visible(&mut self.editor_state, &self.app, &comp.scene_renderer);
                    let mut tree = self.editor_state.layout_live_viewport_tree(&mut self.app, [cfg.width, cfg.height]);
                    let ik_cancelled = scene_ik2d_overlay::cancel_if_hidden(&mut self.editor_state, &mut self.app, &tree);
                    if self.controls.refresh_scene_drags(&mut self.editor_state, &mut self.app, &tree) || ik_cancelled {
                        tree = self.editor_state.layout_live_viewport_tree(&mut self.app, [cfg.width, cfg.height]);
                    }
                    let mut paint = comp.collect_ui_paint(&tree);
                    self.controls.sync_tile_brush_hover(&tree, &mut self.editor_state, &self.app);
                    if let Some(profile) = &mut cpu_profile { profile.finish_stage(CpuStage::Ui, Instant::now()); }
                    if let Some(timing) = &mut frame_timing { timing.views_started = Some(Instant::now()); }
                    let (s0, s1, s2) = measure(Scope::PrepareViewportScenes, || comp.prepare_views(&mut self.app, &mut self.editor_state, &paint));
                    let views: Vec<_> = [s0.as_ref(), s1.as_ref(), s2.as_ref()].into_iter().enumerate()
                        .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
                    let lod = comp.plan_lod_views(&views, &mut self.editor_state);
                    let scale = self.editor_state.ui_scale_factor.clamp(0.5, 4.0);
                    if let Some(updated) = comp.refresh_lod_inspector(&mut self.editor_state, &lod,
                        |state| {
                            let mut tree = workspace::build_live_editor_ui_tree(&mut self.app, state, cfg.width as f32 / scale, cfg.height as f32 / scale);
                            tree.set_scale_factor(scale);
                            tree
                        }) {
                        comp.recycle_paint(paint);
                        (tree, paint) = updated;
                    }
                    comp.prepare_font_specimen(&mut self.editor_state, &tree);
                    #[cfg(windows)]
                    let uia_started = (frame_timing.as_ref().is_some_and(|timing| timing.debug_detail) && (self.screen_reader.is_some() || !self.docks.windows.is_empty())).then(Instant::now);
                    #[cfg(windows)]
                    if let (Some(reader), Some(window)) = (&mut self.screen_reader, &self.window) {
                        reader.publish(window, &self.editor_state, &self.app, Some(&tree));
                    }
                    #[cfg(windows)]
                    for host in self.docks.windows.values_mut() {
                        host.reader.publish(&host.window, &self.editor_state, &self.app, Some(&tree));
                    }
                    #[cfg(windows)]
                    if let (Some(timing), Some(started)) = (&mut frame_timing, uia_started) { timing.uia_publish = Some(started.elapsed()); }
                    let ov = overlay_cfg(&self.app, &self.editor_state);

                    let acquire_started = Instant::now();
                    if let Some(timing) = &mut frame_timing {
                        if timing.debug_detail { timing.view_sizes = [s0.as_ref(), s1.as_ref(), s2.as_ref()].map(|slot| slot.map(|(_, w, h)| [*w, *h])); }
                        timing.acquire_started = Some(acquire_started);
                    }
                    if let Some(profile) = &mut cpu_profile { profile.finish_stage(CpuStage::PrepareViews, acquire_started); }
                    let (primary, primary_occluded) = self.window.as_ref().filter(|window| !self.primary_occluded && native_dock::window_can_acquire(window))
                        .map_or((None, false), |window| native_dock::acquire_frame(gpu, window, surface, cfg, &mut self.primary_acquire_retry, frame_timing.as_mut()));
                    if primary_occluded { self.editor_state.suspend_present_timing(&mut self.last_present); }
                    let (outputs, dock_frames) = self.docks.acquire(gpu, &self.editor_state, frame_timing.as_mut());
                    let acquired = Instant::now();
                    if let Some(timing) = &mut frame_timing { timing.acquire_finished = Some(acquired); }
                    // An occluded or recovering primary swapchain must not pause visible tool windows.
                    let target = primary.as_ref().map(|frame| frame.texture.create_view(&Default::default()))
                        .or_else(|| outputs.first().map(|(_, view)| view.clone()));
                    if let Some(view) = target {
                        if let Some(profile) = &mut cpu_profile { profile.finish_stage(CpuStage::Acquire, acquired); }
                        comp.set_dock_outputs(outputs);
                        let primary_presented = primary.is_some();
                        if !primary_presented { comp.skip_primary_output(); }
                        let stats = comp.render_live_frame_with_view_plans(&self.app, &views, ov, &mut self.editor_state, &paint, &view, [cfg.width, cfg.height], &lod);
                        self.app.world.insert_resource(comp.game_frame_stats(stats));
                        let submit_end = Instant::now();
                        if let Some(profile) = &mut cpu_profile { profile.finish_stage(CpuStage::EncodeSubmit, submit_end); }
                        if let Some(timing) = &mut frame_timing { timing.present_started = Some(Instant::now()); }
                        let floating_present_count = dock_frames.len();
                        let profiler_page = tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::TRACE)
                            .then(|| self.editor_state.presented_profiler_page(primary_presented, |id| dock_frames.iter().any(|frame| frame.0 == id)));
                        let (primary_time, presented) = native_dock::present_frames(gpu, primary, self.window.as_ref().map(|window| window.id()), dock_frames, self.window_capture.as_mut(), frame_timing.as_mut());
                        if let Some(profile) = &mut cpu_profile { profile.finish_stage(CpuStage::Present, presented); }
                        if let Some(timing) = &mut frame_timing { timing.present_finished = Some(presented); }
                        if self.startup_reporter.requested() {
                            let proxy = self.event_proxy.clone();
                            if let Err(err) = self.startup_reporter.window_ready(move || { let _ = proxy.send_event(EditorUserEvent::StartupFailed); }) {
                                return self.fail_startup(event_loop, err);
                            }
                        }
                        if let Some(timing) = &mut frame_timing && timing.debug_detail { timing.tail.startup_finished = Some(Instant::now()); }
                        me_base::new_profiler_frame();
                        if let Some(timing) = &mut frame_timing { timing.begin_present_record(self.editor_state.tools.prof_frame_counter, self.last_present, primary_time, floating_present_count); }
                        let acquire = acquired - acquire_started;
                        let (interval_ms, cpu_ms) = self.editor_state.record_present(&mut self.last_present, primary_time.unwrap_or(presented), submit_end - cpu_t0, acquire, primary_presented);
                        if let Some(profiler_page) = profiler_page {
                            let state = &self.editor_state;
                            tracing::trace!(target: "me_editor::slow_frame", frame_no = state.tools.prof_frame_counter, interval_ms, cpu_ms,
                                acquire_ms = acquire.as_secs_f32() * 1000.0, fps = state.frame_timing.fps, recording = state.frame_timing.profiler_recording,
                                visible = dock_host::panel_visible(state, "profiler"), gpu_tab = state.tools.gpu_profiler.gpu_tab,
                                profiler_page, profiler_compact_timeline = state.tools.gpu_profiler.compact_timeline,
                                primary_presented, floating_present_count, "editor present");
                        }
                        if let Some(timing) = &mut frame_timing && timing.debug_detail { timing.tail.record_finished = Some(Instant::now()); }
                        let fno = self.editor_state.tools.prof_frame_counter;
                        self.editor_state.tools.prof_frame_counter += 1;
                        if let Some(profile) = cpu_profile {
                            let counters = ProfilerCounters::capture(&self.app, comp.scene_renderer.all_meshes());
                            let times = profile.finish();
                            if let Some(timing) = &mut frame_timing && timing.debug_detail { timing.tail.counters_finished = Some(Instant::now()); }
                            tracing::trace!(target: "me_editor::native_profiler", frame_no = fno, playing = self.editor_state.is_playing, ms = %times, "editor CPU stages");
                            if let Some(timing) = &mut frame_timing && timing.debug_detail { timing.tail.trace_finished = Some(Instant::now()); }
                            self.editor_state.tools.push_profiler_frame(ProfilerFrameSample::new(fno, times, counters));
                            if let Some(timing) = &mut frame_timing && timing.debug_detail { timing.tail.profile_finished = Some(Instant::now()); }
                        }
                    } else {
                        self.editor_state.record_primary_present_miss(self.last_present, acquired);
                    }
                    comp.recycle_paint(paint);
                    if let Some(timing) = &mut frame_timing && timing.debug_detail { timing.tail.paint_recycled = Some(Instant::now()); }
                    self.last_tree = Some(tree);
                    if let Some(timing) = &mut frame_timing && timing.debug_detail { timing.tail.tree_replaced = Some(Instant::now()); }
                }
                crate::inspector_panel::prefab::apply::finish_write(&mut self.editor_state, &mut self.app);
                if let Some(timing) = &mut frame_timing && timing.debug_detail { timing.tail.prefab_finished = Some(Instant::now()); }
                let continuous = self.needs_continuous_redraw();
                if continuous || self.idle_settle_frames > 0 {
                    if !continuous { self.idle_settle_frames = self.idle_settle_frames.saturating_sub(1); }
                    if self.workspace_acquire_ready(self.primary_layout_suspended()) && let Some(w) = &self.window { w.request_redraw(); redraw_requested = true; }
                } else {
                    self.editor_state.idle_present_timing(&mut self.last_present);
                }
                if let Some(timing) = &mut frame_timing && timing.debug_detail { timing.tail.redraw_scheduled = Some(Instant::now()); }
            }
            _ => {}
        }
        self.sync_game_text_window();
        if let Some(timing) = frame_timing {
            let target = slow_frame::FrameTarget {
                window_id: self.window.as_ref().map(|window| window.id()),
                backend: self.gpu.as_ref().map(|gpu| gpu.caps.backend),
                surface_size: self.config.as_ref().map(|cfg| [cfg.width, cfg.height]),
            };
            self.last_traced_redraw_end = timing.finish(&self.editor_state, self.last_tree.as_ref(), target, redraw_requested, &mut self.slow_log);
        }
    }
}
