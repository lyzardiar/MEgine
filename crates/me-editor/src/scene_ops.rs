//! Scene CRUD, Play/Pause/Step simulation control, Unity GameObject factory (all 6 primitives,
//! lights, camera, audio, timeline), entity Cut/Copy/Paste/Paste-As-Child clipboard, Prefab export,
//! and Component ops for `EditorState`.

use crate::asset_import;
use crate::state::{EditorState, FocusedInput, ViewportTab};
use me_ecs::bevy_ecs::{self, system::RunSystemOnce};
use me_anim::TimelinePlayer;
use me_app::{App, Time};
use crate::state::audio::{self, Lifecycle};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_physics::{PhysicsSettings2D, PhysicsSettings3D, reset_physics_2d, reset_physics_3d, sync_bodies_and_colliders_2d, sync_bodies_and_colliders_3d};
use me_scene::{
    PlayWorldSnapshot, save_prefab_subtree, SceneActive, SceneName, SceneOp, TransactionBatch, TransactionLog,
};
#[cfg(test)]
use me_scene::{capture_scene_document, restore_scene_snapshot, scene_record_id};

#[derive(me_ecs::Resource, Clone, Copy)]
pub(crate) struct PlayAudioRefreshHint {
    pub(crate) revision: u64,
    pub(crate) has_audio_or_scripts: bool,
}

fn has_any_entity<T: me_ecs::bevy_ecs::prelude::Component>(world: &me_ecs::World) -> bool {
    let Some(id) = world.components().component_id::<T>() else { return false };
    world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id))
}
use me_ui::{DockTab, DockWorkspace};

mod play_keep;

#[derive(Default)]
pub(crate) struct PlayRestoreState {
    pub(crate) edit_snapshot: Option<(PlayWorldSnapshot, std::collections::HashMap<u64, u64>)>,
    pub(crate) edit_transactions: Option<TransactionLog>,
    edit_history_ledger: Option<crate::unified_history::HistoryJournalLedger>,
    edit_physics_layers: Option<me_physics::PhysicsLayerMatrix>,
    keep_edits: Vec<(u64, Vec<play_keep::Edit>)>,
    pub(crate) pre_play_dirty: bool,
    pub(crate) pre_play_insp_scroll: f32,
    pub(crate) pre_play_viewport_tab: Option<ViewportTab>,
    pub(crate) pre_play_code: bool,
    pub(crate) pre_play_game_camera: Option<Entity>,
    pub(crate) pre_play_maximized: Option<Option<DockTab>>,
}

impl PlayRestoreState {
    // Play can temporarily replace Code with Game in the same tab group, even behind a maximized tab.
    pub(crate) fn restore_dock(&self, dock: &mut DockWorkspace) {
        if self.pre_play_code && dock.is_tab_active("game_view")
            && let Some((path, index)) = code_viewport_tab(dock) {
            dock.activate_tab(&path, index);
        }
        if let Some(previous) = &self.pre_play_maximized {
            dock.maximized = previous.as_ref().filter(|tab| dock.is_tab_present(&tab.id)).cloned();
        }
    }
}

fn code_viewport_tab(dock: &DockWorkspace) -> Option<(String, usize)> {
    let (viewport, _) = dock.tab_location("game_view").or_else(|| dock.tab_location("scene_view"))?;
    dock.tab_location("code_editor").filter(|(path, _)| *path == viewport)
}

pub(crate) enum PlayStartup {
    Scripts(me_script::ScriptSessionOptions),
    AnimationEvents,
}

#[cfg(test)]
mod async_data_tests;
#[cfg(test)]
mod clipboard_tests;
#[cfg(test)]
mod one_way_tests;
#[cfg(test)]
mod spawn_history_tests;

impl EditorState {
    pub fn select_by_name(&mut self, app: &mut App, target: &str) {
        let mut q = app.world.query::<(Entity, &SceneName)>();
        if let Some((e, _)) = q.iter(&app.world).find(|(_, n)| n.0 == target) {
            self.select_entity(Some(e), app);
        }
    }

    #[cfg(test)]
    pub fn reset_default_scene(&mut self, app: &mut App) {
        self.reset_default_scene_with_renderer(app, None);
    }

    pub(crate) fn reset_default_scene_with_renderer(
        &mut self,
        app: &mut App,
        renderer: Option<&mut me_render::SceneRenderer>,
    ) {
        if let Err(message) = crate::scene_leave::check_replacement(self, app) { self.log("WARN", message); return; }
        if audio::importer::guard(self, audio::importer::Deferred::Command("ResetDefaultSceneBtn".into())) { return; }
        self.close_scene_audio(app);
        if self.is_playing {
            self.exit_play_mode(app);
        }
        self.warn_scene_replacement(app);
        let existing: Vec<Entity> = app
            .world
            .query_filtered::<Entity, me_ecs::With<LocalTransform>>()
            .iter(&app.world)
            .collect();
        for e in existing {
            let _ = app.world.despawn(e);
        }
        reset_physics_worlds(app);
        asset_import::populate_default_scene(app);
        self.reset_scene_editor_state(app);
        self.use_studio_environment_hdr(renderer);
        self.active_scene_name = "Main.mscene.ron".into();
        self.active_scene_path = None;
        self.scene_dirty = false;
        self.cam_target = Vec3::new(-0.3, 0.7, 0.0);
        self.cam_yaw = 0.30;
        self.cam_pitch = -0.32;
        self.cam_distance = 5.8;
        self.apply_camera_to_world(app);
        self.select_by_name(app, "HeroSphere");
        self.log("INFO", "Created new default studio scene");
    }

    pub fn enter_play_mode(&mut self, app: &mut App) -> f64 {
        self.enter_play_mode_with(app, |_, app, scripts| me_script::begin_play_session(&mut app.world, scripts))
    }
    pub(crate) fn enter_play_mode_with(&mut self, app: &mut App, start_scripts: impl FnOnce(&mut Self, &mut App, me_script::ScriptSessionOptions) -> Result<(), me_script::ScriptSessionStartError>) -> f64 {
        crate::inspector_panel::data_asset::cancel(self);
        crate::physics_material_2d::asset::cancel(self, app);
        let mut start_scripts = Some(start_scripts);
        self.enter_play_mode_dispatching(app, |state, app, stage| match stage {
            PlayStartup::Scripts(scripts) => start_scripts.take().expect("Play starts scripts once")(state, app, scripts),
            PlayStartup::AnimationEvents => {
                me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut app.world);
                Ok(())
            }
        })
    }
    pub(crate) fn enter_play_mode_dispatching(&mut self, app: &mut App, mut run: impl FnMut(&mut Self, &mut App, PlayStartup) -> Result<(), me_script::ScriptSessionStartError>) -> f64 {
        crate::rig_3d::reset(self);
        crate::color_picker::cancel_canvas_picker(app, self);
        crate::inspector_sorting_group::actions::cancel(self, app);
        crate::inspector_2d::adaptive::cancel(self);
        crate::inspector_ik2d::cancel(self, app); crate::scene_ik2d_overlay::finish(self, app, false);
        crate::canvas_layout_actions::aspect::cancel_ratio(self);
        if crate::canvas_layout_actions::aspect::picked(self) { self.close_menus(); }
        crate::inspector_image_fill::gradient::cancel(self);
        crate::inspector_graphic_effects::cancel(self);
        crate::inspector_panel::tile_inspector_actions::input::suspend(self);
        crate::color_picker::finish_input_color_drag(app, self, false);
        crate::controls::scene_2d_gizmo_input::cancel_sprite_shape(self, app);
        if self.is_playing || crate::inspector_panel::prefab::apply::writing(self) { return 0.0; }
        self.tools.tl_preview = None;
        crate::physics_2d::cancel_one_way_for_play(self, app);
        crate::inspector_panel::prefab::apply::blur(self);
        crate::inspector_components::physics_3d::joint_tool::cancel(self, app);
        if self.is_playing || audio::importer::guard(self, audio::importer::Deferred::Play) { return 0.0; }
        if self.console_auto_clear.play { self.clear_console(); }
        let physics_layers = match me_scene::load_project_physics_layers(&self.project_root) {
            Ok(layers) => layers,
            Err(error) => { self.log("ERR", error.to_string()); return 0.0; }
        };
        if let Err(error) = me_project::creator_scripts::compile_if_enabled(&self.project_root) {
            self.log("ERR", error.to_string());
            return 0.0;
        }
        let data = if self.project_root.as_os_str().is_empty() || !self.project_root.exists() { None } else {
            match me_script::ScriptAssetSources::from_project(&self.project_root) {
                Ok(data) => Some(data),
                Err(error) => { self.log("ERR", error); return 0.0; }
            }
        };
        self.cancel_agent("Stopped before entering Play. Scene edits need approval in Edit mode.");
        crate::legacy_animation::cancel_drag(self);
        crate::legacy_animation::clear_preview(self);
        self.tools.tl_auto_key = false;
        self.tools.anim_pending_src = None;
        crate::inspector_particle_2d::prepare_for_play(self);
        crate::inspector_particle_3d::discard(self);
        self.lod_inspector.cancel();
        self.clear_lod_scene_preview();
        crate::inspector_camera_stack_2d::cancel(self);
        crate::inspector_virtual_camera_2d::enter_play(self);
        crate::polygon_vertices::close(self);
        crate::inspector_camera_follow_2d::polygon::discard(self, true);
        crate::inspector_panel::line_renderer_2d::reset(self);
        audio::overlay::gizmos::finish(self, app, false);
        audio::input::cancel_drag(self, app);
        audio::input::finish_number(self, app, false);
        audio::importer::invalidate_preview(self, app);
        crate::controls::scene_2d_gizmo_input::cancel_authoring(self, app, false);
        crate::physics_2d::joints_gizmo::finish(self, app, false);
        crate::inspector_canvas_control_actions::cancel_range_previews(self, app);
        crate::lighting_2d_input::finish(self, app, false);
        self.sprite_normal_preview.drag = None;
        self.rule_tile.play_inspector = self.rule_tile.show_inspector;
        self.rule_tile.play_brush = crate::tile_palette::rule_play_brush(self);
        if self.rule_tile.create.is_some() { crate::rule_tile_actions::cancel(self); }
        crate::rule_tile_variant::clear_input(self);
        crate::rule_tile_actions::commit_text(self);
        crate::physics_2d::cancel_joint_and_buoyancy_drafts(self);
        if self.focused_input == crate::state::FocusedInput::InspectorCanvas {
            crate::keyboard::finish_text_focus(self, app);
        }
        crate::inspector_skin2d::swap::leave_binding(self);
        self.close_menus();
        self.tile_brush.deactivate("Play Mode");
        crate::controls::terrain_brush::cancel(&mut self.tools.terrain_brush, Some(&mut app.world));
        self.tools.lightmap_gi.cancel_for_play();
        self.tile_preview_clock.hold();
        crate::tile_palette::cancel_create_for_play(self);
        let t0 = std::time::Instant::now();
        self.close_frame_debugger(Some("Play mode changed"));
        crate::inspector_particle_2d::discard_for_play(self);
        self.tile_palette.deactivate();
        crate::inspector_tilemap::commit_field(self, app);
        crate::nav_actions::finish_field(self, app, true);
        crate::inspector_components::physics_3d::commit_field(self, app, false);
        crate::physics_2d::commit_field(self, app, false);
        crate::inspector_panel::script_actions::prepare_play(self, app);
        for warning in me_scene::physics_material_3d::refresh_world(&mut app.world, &self.project_root) {
            self.log("WARN", warning);
        }
        crate::physics_material_2d::refresh(self, app);
        crate::scene_recovery::write_before_play(self, app);
        let (snapshot, authored_ids) = PlayWorldSnapshot::capture_with_runtime_ids(&mut app.world, "EditWorldBackup");
        self.play_restore.edit_physics_layers = app.world.remove_resource::<me_physics::PhysicsLayerMatrix>();
        app.world.insert_resource(physics_layers);
        reset_physics_2d(&mut app.world, snapshot.physics_2d);
        reset_physics_3d(&mut app.world, snapshot.physics_3d);
        me_scene::ragdoll_3d::clear_ragdoll_3d_runtime(&mut app.world);
        me_scene::tilemap_physics::set_tilemap_physics_project(&mut app.world, &self.project_root, self.asset_index_revision);
        if let Some(mut registry) = app.world.get_resource_mut::<me_scene::BehaviorTreeRegistry3D>() {
            registry.clear();
            registry.set_project_root(self.project_root.clone());
        }
        if let Some(mut dlc) = app.world.get_resource_mut::<me_scene::DlcMountRegistry>() {
            dlc.set_project_root(self.project_root.clone());
        }
        sync_bodies_and_colliders_2d(&mut app.world);
        me_scene::terrain_runtime::sync_terrain_colliders(&mut app.world);
        sync_bodies_and_colliders_3d(&mut app.world);
        self.play_restore.edit_snapshot = Some((snapshot, authored_ids));
        self.play_restore.edit_transactions = app.world.remove_resource::<TransactionLog>();
        app.world.insert_resource(TransactionLog::default());
        self.play_restore.edit_history_ledger = app.world.remove_resource::<crate::unified_history::HistoryJournalLedger>();
        app.world.insert_resource(crate::unified_history::HistoryJournalLedger::default());
        self.play_restore.pre_play_dirty = self.scene_dirty;
        self.play_restore.pre_play_insp_scroll = self.insp_scroll;
        self.release_game_input();
        self.game_input.pointer.clear();
        self.particle_preview.reset_3d_context(app, self.inspected_entity());
        self.particle_preview.suspend();
        me_scene::camera_follow_2d::end_play_camera_follow_2d(&mut app.world);
        app.world.resource_mut::<Time>().reset();
        crate::tile_anim_scene_preview::reset_runtime(app);
        me_render::TrailRuntime2D::begin_session(&mut app.world);
        self.tools.play_backup = Some(crate::tool_state::PlayModeRuntimeBackup::capture(app, self.selected));
        self.selections.before_play = self.capture_selection();
        crate::inspector_anim2d::begin_play(self, app);
        me_scene::skinning_3d::restart_skinning_3d(&mut app.world, &self.project_root);
        let project = me_project::Project::open(&self.project_root);
        // Capture all materials a later Single or additive scene may use.
        // A scratch editor with no references can start Play without any asset traversal.
        let materials = if project.is_ok() || me_scene::physics_material_2d::has_bindings(&mut app.world) {
            (*crate::physics_material_2d::index(self)).clone()
        } else {
            Ok(Default::default())
        };
        me_scene::physics_material_2d::begin_editor_play(&mut app.world, materials);
        let script_entry = match &project {
            Ok(project) => Some(project.manifest.script_entry.clone()),
            Err(error) if error.code == "ManifestMissing" => me_project::conventional_script_entry(&self.project_root),
            Err(error) => {
                self.log("ERR", error.to_string());
                None
            }
        };
        let scripts = self.code.debugger.configure(me_script::ScriptSessionOptions::editor(&self.project_root, script_entry).with_adapter(me_scene::SceneScriptHost));
        if let Ok(project) = project {
            crate::play_scene_switch::begin(self, &mut app.world, &project, &scripts);
        }
        self.play_restore.pre_play_viewport_tab = Some(self.viewport_tab);
        self.play_restore.pre_play_code = self.dock.is_tab_active("code_editor") && code_viewport_tab(&self.dock).is_some();
        self.play_restore.pre_play_game_camera = crate::game_input::camera::selected(&app.world);
        self.play_restore.pre_play_maximized = (self.game_maximize_on_play || self.dock.maximized.as_ref().is_some_and(|tab| tab.id != "game_view"))
            .then(|| self.dock.maximized.clone());
        self.viewport_tab = ViewportTab::Game;
        if matches!(self.focus_panel, crate::state::FocusPanel::Scene | crate::state::FocusPanel::Game) {
            self.focus_panel = crate::state::FocusPanel::Game;
        }
        if self.game_maximize_on_play {
            self.dock.maximized = Some(DockTab::new("game_view", "Game", true));
        } else if !self.dock.is_tab_active("game_view") {
            self.open_dock_panel("game_view", "Game", &["scene_view"]);
        }
        if self.focus_panel == crate::state::FocusPanel::CodeEditor && !self.dock.is_tab_active("code_editor") {
            crate::controls_ctx::sync_focus_panel_from_tab(self, "game_view");
        }
        self.lod_views = Default::default();
        self.skin2d.brush.cancel();
        self.selections.current = crate::selection::Selection::single(self.selected);
        self.is_playing = true; self.nav.link = Default::default();
        self.texture_inspector.invalidate_changed_target(self);
        crate::localization_preview::install(self, &mut app.world);
        self.set_play_paused(false);
        app.world.insert_resource(self.particle_pause_2d.clone());
        if let Err(error) = self.game_input.actions.start(app, &self.project_root) { self.log("WARN", error); }
        self.input_actions.sync_runtime(app);
        self.code.debugger.play_changed(true);
        crate::inspector_virtual_list_actions::hide_play_templates(&mut app.world);
        self.prepare_startup_game_layout(app);
        me_vfx::begin_particle_script_emit_session_2d(&mut app.world);
        me_vfx::begin_particle_playback_3d(&mut app.world);
        let has_script_entry = scripts.script_entry.as_deref().is_some_and(|path| !path.is_empty());
        if let Some(data) = data { app.world.insert_resource(data); }
        let script_ready = match run(self, app, PlayStartup::Scripts(scripts)) {
            Ok(()) => true,
            Err(error) => {
                app.world.remove_resource::<me_script::ScriptAssetSources>();
                me_vfx::reset_particle_simulation_2d(&mut app.world);
                me_vfx::reset_particle_simulation_3d(&mut app.world);
                self.log("ERR", error.to_string());
                false
            }
        };
        if self.code.debugger.action == Some(crate::script_debug_ui::DebugAction::Stop) || app.world.get_non_send::<me_script::ScriptHost>().is_some_and(me_script::ScriptHost::debugger_stopped) {
            me_vfx::reset_particle_simulation_2d(&mut app.world);
            me_vfx::reset_particle_simulation_3d(&mut app.world);
            return 0.0;
        }
        crate::script_hot_reload::poll(self, app);
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<me_ui_bridge::CanvasRuntime>| canvas.begin_play(world));
        me_scene::format::start_scene_timelines(&mut app.world);
        crate::inspector_anim2d::blend::reset(self);
        crate::timeline_2d_actions::begin_play(self, app);
        if script_ready && let Err(error) = run(self, app, PlayStartup::AnimationEvents) { self.log("ERR", error.to_string()); }
        if self.code.debugger.action == Some(crate::script_debug_ui::DebugAction::Stop) || app.world.get_non_send::<me_script::ScriptHost>().is_some_and(me_script::ScriptHost::debugger_stopped) {
            me_vfx::reset_particle_simulation_2d(&mut app.world);
            me_vfx::reset_particle_simulation_3d(&mut app.world);
            return 0.0;
        }
        let has_scripts = has_script_entry || has_any_entity::<me_script::ScriptComponents>(&app.world);
        let has_startup_mutators = (script_ready && has_scripts)
            || has_any_entity::<TimelinePlayer>(&app.world)
            || has_any_entity::<me_anim::AnimatorController>(&app.world)
            || has_any_entity::<me_scene::AnimationPlayer2D>(&app.world)
            || has_any_entity::<me_scene::UiCanvas>(&app.world)
            || has_any_entity::<me_scene::UiVirtualList>(&app.world);
        let has_particles_2d = has_any_entity::<me_vfx::ParticleSystem2D>(&app.world);
        if has_startup_mutators || has_particles_2d || has_any_entity::<me_vfx::ParticleSystem3D>(&app.world) {
            app.world.run_system_once(me_ecs::propagate_transforms_system).expect("propagate the initial Play hierarchy");
        }
        if has_particles_2d {
            sync_bodies_and_colliders_2d(&mut app.world);
        }
        if has_startup_mutators {
            sync_bodies_and_colliders_3d(&mut app.world);
        }
        let has_audio_or_scripts = has_scripts
            || has_any_entity::<me_audio::AudioSource>(&app.world)
            || has_any_entity::<me_audio::AudioListener>(&app.world);
        app.world.insert_resource(PlayAudioRefreshHint {
            revision: self.asset_index_revision,
            has_audio_or_scripts,
        });
        audio::production::enter_play(self, app);
        app.world.remove_resource::<PlayAudioRefreshHint>();
        let particle_replay = app.world.contains_resource::<me_vfx::ParticleReplaySeedSource2D>();
        if let Err(error) = me_vfx::initialize_particle_simulation_2d(&mut app.world) { self.log("ERR", error.to_string()); }
        crate::particle_gpu_preview::begin_play(self, app, particle_replay);
        if let Err(error) = me_scene::particle_modules_3d::sync_project(&mut app.world, &self.project_root, self.asset_index_revision) { self.log("WARN", error); }
        if let Err(error) = me_vfx::initialize_particle_simulation_3d(&mut app.world) { self.log("ERR", error.to_string()); }
        me_scene::camera_follow_2d::begin_play_camera_follow_2d_with_propagate(&mut app.world, false);
        app.tick_edit_only();
        self.play_step_count = 0;
        self.play_clock = None;
        crate::script_ui::consume_diagnostics(self, app);
        audio::production::report_listener_warning(self, app);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.log("INFO", format!("Entered Play Mode (snapshot {ms:.2} ms)"));
        ms
    }

    pub fn toggle_pause(&mut self) {
        if !self.is_playing {
            return;
        }
        self.frame_debug_pause_override();
        self.set_play_paused(!self.is_paused);
        self.play_clock = None;
        self.log("INFO", if self.is_paused { "Simulation paused" } else { "Simulation resumed" });
    }

    pub fn step_play_frame(&mut self, app: &mut App) {
        if self.code.debugger.queue_play_request(crate::script_debug_ui::PlayRequest::Step) { return; }
        self.step_play_frame_with(app, |_, app| app.tick_fixed_once());
    }

    pub(crate) fn step_play_frame_with(&mut self, app: &mut App, tick: impl FnOnce(&mut Self, &mut App)) {
        if !self.is_playing {
            self.enter_play_mode(app);
            if !self.is_playing { return; }
        }
        self.frame_debug_pause_override();
        self.set_play_paused(true);
        self.play_clock = None;
        crate::script_hot_reload::before_manual_step(self, app);
        let step_dt = app.world.resource::<Time>().fixed_dt;
        self.flush_game_step(app, step_dt);
        audio::lifecycle(app, Lifecycle::BeforeStep);
        me_scene::terrain_runtime::sync_terrain_colliders(&mut app.world);
        tick(self, app);
        audio::lifecycle(app, Lifecycle::AfterStep);
        if self.code.debugger.action == Some(crate::script_debug_ui::DebugAction::Stop) { return; }
        crate::script_ui::consume_diagnostics(self, app);
        self.play_step_count += 1;
        crate::inspector_skin2d::swap::observe(self, app);
        self.log("INFO", format!("Stepped 1 frame ({:.2} ms, step #{})", step_dt * 1000.0, self.play_step_count));
    }
    pub fn exit_play_mode(&mut self, app: &mut App) -> f64 { self.stop_play_mode(app, false) }

    pub(crate) fn exit_play_mode_keeping_changes(&mut self, app: &mut App) -> f64 { self.stop_play_mode(app, true) }

    fn stop_play_mode(&mut self, app: &mut App, keep_changes: bool) -> f64 {
        crate::inspector_sorting_group::actions::cancel(self, app);
        crate::inspector_2d::adaptive::cancel(self);
        crate::canvas_layout_actions::aspect::cancel_ratio(self);
        if crate::canvas_layout_actions::aspect::picked(self) { self.close_menus(); }
        self.code.hot_reload.stop();
        crate::inspector_canvas_control_actions::cancel_range_previews(self, app);
        crate::lighting_2d_input::finish(self, app, false);
        self.sprite_normal_preview.drag = None;
        self.tile_brush.deactivate("Stop");
        if !self.is_playing {
            return 0.0;
        }
        crate::color_picker::cancel_canvas_picker(app, self);
        let t0 = std::time::Instant::now();
        self.stop_game_input(app);
        self.frame_debug_pause_override();
        self.close_frame_debugger(Some("Play mode changed"));
        audio::input::cancel_drag(self, app);
        self.audio.number = None;
        audio::importer::invalidate_preview(self, app);
        audio::production::exit_play(self, app);
        me_scene::animation_2d::AnimationRuntime2D::report_event_summary(&app.world);
        me_vfx::reset_particle_simulation_2d(&mut app.world);
        me_scene::scene_switch::unload_additive_for_stop(&mut app.world);
        me_script::end_play_session(&mut app.world);
        app.world.remove_resource::<me_script::ScriptAssetSources>();
        self.game_input.actions.stop(app);
        self.input_actions.sync_runtime(app);
        me_scene::scene_switch::clear(&mut app.world);
        crate::inspector_virtual_list_actions::stop_canvas_play(&mut app.world);
        me_vfx::reset_particle_simulation_3d(&mut app.world);
        app.world.remove_resource::<crate::game_input::GameParticleDrawFrame3D>();
        me_render::TrailRuntime2D::end_session(&mut app.world);
        me_scene::camera_follow_2d::end_play_camera_follow_2d(&mut app.world);
        app.world.resource_mut::<Time>().reset();
        crate::tile_anim_scene_preview::reset_runtime(app);
        crate::script_ui::end_session(self, app);
        let keep_edits = std::mem::take(&mut self.play_restore.keep_edits);
        let runtime_transactions = app.world.remove_resource::<TransactionLog>();
        app.world.remove_resource::<me_physics::PhysicsLayerMatrix>();
        if let Some(layers) = self.play_restore.edit_physics_layers.take() { app.world.insert_resource(layers); }
        let id_map = self
            .play_restore.edit_snapshot
            .take()
            .map(|(snapshot, authored_ids)| {
                let restored = snapshot.restore(&mut app.world);
                authored_ids.into_iter().filter_map(|(bits, id)| restored.get(&id).map(|&entity| (bits, entity))).collect()
            })
            .unwrap_or_else(|| { reset_physics_worlds(app); Default::default() });
        me_scene::ragdoll_3d::clear_ragdoll_3d_runtime(&mut app.world);
        me_scene::rebind_navmesh_editor_surface_3d(&mut app.world);
        let mut transactions = self.play_restore.edit_transactions.take().unwrap_or_default();
        transactions.rebind_scene_entities(&id_map);
        app.world.insert_resource(transactions);
        if let Some(ledger) = self.play_restore.edit_history_ledger.take() {
            app.world.insert_resource(ledger);
        } else {
            app.world.remove_resource::<crate::unified_history::HistoryJournalLedger>();
        }
        if let Some(subtree) = &mut self.copied_entity { subtree.rebind_scene_entities(&id_map); }
        let restored_camera = self.play_restore.pre_play_game_camera.take().and_then(|camera| id_map.get(&camera.to_bits()).copied());
        crate::game_input::camera::set(&mut app.world, restored_camera);
        self.remap_scene_selection(&id_map);
        self.tile_brush.set_target(self.tile_brush.target().and_then(|layer| id_map.get(&layer.to_bits()).copied()));
        crate::inspector_anim2d::blend::reset(self);
        crate::timeline_2d_actions::end_play(self, &id_map);
        let restored_sel = self
            .tools
            .play_backup
            .take()
            .and_then(|b| b.restore(app, &id_map));
        self.sync_skinning_3d(app, None);
        self.lod_views = Default::default();
        self.is_playing = false;
        crate::localization_preview::install(self, &mut app.world);
        self.tile_preview_clock.hold();
        self.code.debugger.play_changed(false);
        self.set_play_paused(false);
        app.world.remove_resource::<me_vfx::ParticlePause2D>();
        self.play_clock = None;
        self.release_game_input();
        self.game_input.frozen = false;
        self.game_input.pointer.clear();
        self.scene_dirty = self.play_restore.pre_play_dirty;
        let viewport = self.play_restore.pre_play_viewport_tab.take();
        if let Some(previous) = viewport { self.viewport_tab = previous; }
        self.play_restore.restore_dock(&mut self.dock);
        self.play_restore.pre_play_maximized = None;
        self.play_restore.pre_play_code = false;
        let restore_code = self.dock.is_tab_active("code_editor") && code_viewport_tab(&self.dock).is_some();
        let (tab, title, sibling) = match self.viewport_tab {
            _ if restore_code => ("code_editor", "Code", "game_view"),
            ViewportTab::Scene => ("scene_view", "Scene", "game_view"),
            ViewportTab::Game => ("game_view", "Game", "scene_view"),
        };
        if viewport.is_some() && self.dock.maximized.is_none() && !self.dock.is_tab_active(tab) {
            self.open_dock_panel(tab, title, &[sibling]);
        }
        if matches!(self.focus_panel, crate::state::FocusPanel::Scene | crate::state::FocusPanel::Game) {
            let maximized = self.dock.maximized.as_ref().map(|tab| tab.id.clone());
            crate::controls_ctx::sync_focus_panel_from_tab(self, maximized.as_deref().unwrap_or(tab));
        }
        let same_selection = self.selected.and_then(|entity| id_map.get(&entity.to_bits()).copied()) == restored_sel;
        let part_focus = self.canvas_controls.focus.clone().filter(|id| crate::inspector_skin2d::swap::tab_control(id));
        let toolbar_focus = self.canvas_controls.focus.as_deref() == Some("PlayButton");
        self.selected = None;
        let restored = std::mem::take(&mut self.selections.before_play);
        if restored.active() == restored_sel { self.select_entities(restored, app); } else { self.select_entity(restored_sel, app); }
        crate::inspector_anim2d::end_play(self, app, &id_map);
        if toolbar_focus { self.canvas_controls.focus = Some("PlayButton".into()); }
        else if self.focus_panel == crate::state::FocusPanel::Inspector {
            if same_selection { self.canvas_controls.focus = part_focus; }
            else if part_focus.is_some() { self.skin2d.stop_focus_first = true; }
        }
        crate::inspector_skin2d::swap::end_session(self, same_selection);
        self.rule_tile.show_inspector = self.rule_tile.play_inspector;
        crate::tile_palette::restore_rule_play_brush(self, app, &id_map);
        self.particle_preview.restore(&id_map);
        self.insp_scroll = self.play_restore.pre_play_insp_scroll;
        crate::inspector_skin2d::refresh_rigs(self, app);
        if std::mem::take(&mut self.pending_prefab_reload) { self.reload_prefab_sources(app); }
        me_scene::physics_material_2d::end_editor_play(&mut app.world);
        me_scene::sync_cloth_softbody_preview(&mut app.world);
        crate::physics_material_2d::refresh(self, app);
        crate::timeline_2d_actions::refresh_shared_parts(self, app);
        app.tick_edit_only();
        crate::particle_preview::sync(self, app, std::time::Instant::now());
        self.particle_preview.reset_clock();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.log("INFO", format!("Exited Play Mode & restored ({ms:.2} ms)"));
        if keep_changes && let Some(runtime) = runtime_transactions { play_keep::apply(self, app, keep_edits, &runtime, &id_map); }
        ms
    }
    pub fn commit_tx(&mut self, app: &mut App, batch: TransactionBatch) -> Option<Vec<Entity>> {
        crate::inspector_actions::material::cancel(self, app);
        crate::legacy_animation::cancel_drag(self);
        crate::inspector_sorting_group::actions::cancel(self, app);
        if self.is_playing && batch.ops.iter().any(|op| matches!(op, SceneOp::RevertPrefabField { .. } | SceneOp::RevertPrefabComponent { .. }
            | SceneOp::RevertPrefabInstance { .. } | SceneOp::RevertPrefabInstanceWithOrigin { .. } | SceneOp::UnpackPrefabInstance { .. })) { return None; }
        crate::controls::scene_2d_gizmo_input::cancel_transaction_previews(self, app);
        let label = batch.label.clone();
        let journal_ops = (self.persist_editor_history && !self.is_playing).then(|| batch.ops.clone());
        let keep = self.play_restore.edit_snapshot.as_ref().filter(|_| self.is_playing)
            .map(|(_, authored)| play_keep::capture(&app.world, &batch.ops, authored)).unwrap_or_default();
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let discarded: std::collections::HashSet<_> = if self.is_playing && log.redo_len() > 0 {
            log.redo_labels().into_iter().map(|(id, _)| id).collect()
        } else { Default::default() };
        let res = crate::physics_2d::relative::apply(&mut log, &mut app.world, batch, self.is_playing);
        app.world.insert_resource(log);
        match res {
            Ok((tx_id, spawned)) if tx_id == me_scene::transaction::NOOP_TRANSACTION_ID => Some(spawned),
            Ok((tx_id, spawned)) => {
                if !discarded.is_empty() { self.play_restore.keep_edits.retain(|(id, _)| !discarded.contains(id)); }
                if !keep.is_empty() { self.play_restore.keep_edits.push((tx_id, keep)); }
                if let Some(ops) = journal_ops {
                    crate::unified_history::record_scene_commit(app, tx_id, &label, &ops);
                }
                self.scene_dirty = true;
                self.sync_after_scene_edit(app);
                crate::unified_history::save_persistent_history_if_enabled(self, app);
                self.project_selection.batch.sync_top(app);
                self.log("INFO", format!("Applied `{label}` (tx #{tx_id})"));
                Some(spawned)
            }
            Err(err) => {
                if let me_scene::transaction::TxError::CannotDeletePrefabChildMember(bits) | me_scene::transaction::TxError::PrefabTopologyLocked(bits) = &err
                    && let Some(entity) = Entity::try_from_bits(*bits) {
                    crate::inspector_panel::prefab::prefab_ops::topology_feedback(self, entity);
                    return None;
                }
                self.log("ERR", format!("Tx `{label}` failed: {err}"));
                None
            }
        }
    }
    pub fn undo(&mut self, app: &mut App) -> Option<String> { self.replay_history(app, false) }
    pub fn redo(&mut self, app: &mut App) -> Option<String> { self.replay_history(app, true) }

    fn replay_history(&mut self, app: &mut App, redo: bool) -> Option<String> {
        crate::color_picker::cancel_stale_canvas_picker(app, self);
        if self.canvas_color_owner.is_some() && self.canvas_controls.color_drag.is_some() {
            crate::color_picker::cancel_canvas_picker(app, self);
            return None;
        }
        let motion = history::SkinSelection::capture(self, app);
        crate::inspector_particle_2d::cancel_module_drafts(self);
        if history::cancel_preview(self, app) || !redo && self.tile_brush.cancel("Undo") { return None; }
        self.tile_brush.clear_feedback();
        if let Some(replayed) = crate::unified_history::replay_unified_entry(self, app, redo) {
            if let Some(label) = replayed {
                crate::unified_history::save_persistent_history_if_enabled(self, app);
                self.project_selection.batch.sync_top(app);
                return Some(label);
            }
            return None;
        }
        let effectors = crate::physics_2d::EffectorPresence::capture(self, app);
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let result = if redo {
            log.redo_with_clipboard_and_remap(&mut app.world, self.copied_entity.as_mut())
        } else {
            log.undo_with_clipboard_and_remap(&mut app.world, self.copied_entity.as_mut())
        };
        app.world.insert_resource(log);
        let action = if redo { "Redo" } else { "Undo" };
        let change = self.prefab_history_result(result, action)?;
        let selection = self.history_selection(app, &change, redo);
        let restored_light = (!redo && selection.is_none() && change.label == "delete_entity")
            .then(|| {
                let mut restored: Vec<_> = change.remapped.values().copied().collect();
                restored.sort_unstable_by_key(|e| e.to_bits());
                restored.into_iter().find(|&e| app.world.get::<me_render::Light2D>(e).is_some() || app.world.get::<me_render::ShadowCaster2D>(e).is_some())
            })
            .flatten();
        self.scene_dirty = true;
        self.particle_preview.reset_3d_after_history(app, self.inspected_entity());
        self.sync_after_scene_edit(app);
        self.lod_inspector.cancel();
        crate::inspector_2d::adaptive::after_history(self, app);
        effectors.update_focus(self, app, &change.label, redo);
        if let Some(selection) = selection {
            self.select_entities(selection, app);
            self.script_ui.reveal_hierarchy.set(self.selected);
        } else if let Some(e) = restored_light {
            self.select_entity(Some(e), app);
        }
        if let Some(motion) = motion { motion.restore(self, app); }
        let label = change.label;
        self.log("INFO", format!("{action} `{label}`"));
        crate::inspector_particle_2d::discard_for_history(self, app, &label);
        crate::inspector_panel::prefab::apply::history_published(self, &label);
        self.check_scene_savepoint(app);
        crate::unified_history::save_persistent_history_if_enabled(self, app);
        self.project_selection.batch.sync_top(app);
        Some(label)
    }

    fn prefab_history_result<T>(&mut self, result: Result<T, me_scene::transaction::TxError>, action: &str) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(me_scene::transaction::TxError::PrefabSourceHistory(error)) => {
                self.log("WARN", format!("{action} Prefab source edit blocked. Review Changes or Re-scan. {error}"));
                None
            }
            Err(_) => None,
        }
    }

    pub(crate) fn create_particle_3d(&mut self, app: &mut App) {
        let point = if self.open_menu == crate::state::OpenMenu::SceneContext {
            self.scene_context_position().or(self.scene_ctx_front).unwrap_or(self.cam_target)
        } else {
            self.cam_target
        };
        let local = LocalTransform::from_translation(point);
        let index = crate::canvas_ops::next_sibling(&app.world, None);
        let name = crate::inspector_particle_3d::TITLE;
        let op = parent::authored_node(name.into(), "EditorCreated", local, None, index, |world, root| {
            world.entity_mut(root).insert(me_vfx::ParticleSystem3D::default());
        });
        let batch = TransactionBatch { label: format!("Create {name}"), ops: vec![op] };
        if let Some(root) = self.commit_tx(app, batch).and_then(|entities| entities.first().copied()) {
            self.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
            self.select_entity(Some(root), app);
            self.script_ui.reveal_hierarchy.set(Some(root));
        }
    }

    pub fn select_first_child(&mut self, app: &mut App) {
        if let Some(child) = crate::panels::hierarchy_search::first_child(app, self) {
            audio::actions::select(self, app, Some(child), crate::state::FocusPanel::Hierarchy);
        }
    }

    pub fn copy_hierarchy_path(&mut self, app: &App) {
        self.copy_hierarchy_path_with(app, crate::inspector_panel::script_console::copy_clipboard);
    }

    fn copy_hierarchy_path_with(&mut self, app: &App, write: impl FnOnce(&str) -> bool) {
        if self.block_single_entity_action() { return; }
        let Some(mut cur) = self.selected else { return };
        let mut parts = Vec::new();
        let mut visited = std::collections::HashSet::new();
        loop {
            if !visited.insert(cur) || app.world.get_entity(cur).is_err() {
                self.log("WARN", "Cannot copy a hierarchy path with a cycle or missing object");
                return;
            }
            let n = app.world.get::<SceneName>(cur).map(|s| s.0.clone()).unwrap_or_else(|| format!("Entity#{}", cur.index()));
            parts.push(n);
            match app.world.get::<ParentEntity>(cur) {
                Some(p) => cur = p.0,
                None => break,
            }
        }
        parts.reverse();
        let path = parts.join("/");
        if path.contains('\0') || !write(&path) {
            self.log("WARN", "Could not copy hierarchy path to the system clipboard");
            return;
        }
        self.log("INFO", format!("Copied Hierarchy path: {path}"));
        self.clipboard_text = path;
    }

    pub fn save_selected_as_prefab(&mut self, app: &mut App) {
        if self.block_single_entity_action() { return; }
        let Some(e) = self.selected else { return };
        if self.is_playing || !app.world.contains_resource::<TransactionLog>() { return; }
        let name = app.world.get::<SceneName>(e).map_or("Entity", |name| name.0.as_str());
        if name.contains(['/', '\\']) { self.log("ERR", "Prefab name must be a file name"); return; }
        let out = self.assets_root.join("Prefabs").join(format!("{name}.prefab.ron"));
        let relative = self.rel_path(&out);
        let saved = match save_prefab_subtree(&mut app.world, e, &self.project_root, &relative) {
            Ok(saved) => saved,
            Err(error) => { self.log("ERR", format!("Save Prefab {relative} failed: {error}")); return; }
        };
        let nested_parent = saved.links.iter().any(|(member, _)| app.world.get::<me_scene::PrefabInstanceNode>(*member).is_some());
        let batch = TransactionBatch { label: "Save As Prefab".into(), ops: vec![SceneOp::SetPrefabLinks(saved.links)] };
        if self.commit_tx(app, batch).is_none() { return; }
        self.refresh_assets();
        if nested_parent {
            crate::control_actions::inspect_asset(self, saved.asset.path);
            self.focus_panel = crate::state::FocusPanel::Inspector;
            self.prefab_asset_focus = true;
            self.open_dock_panel("inspector", "Inspector", &["lighting"]);
        } else {
            self.selected_asset = Some(saved.asset.path);
        }
        self.log("INFO", format!("Saved Prefab -> '{relative}'"));
    }

    pub fn reparent_entity(&mut self, child: Entity, new_parent: Option<Entity>, app: &mut App) {
        if new_parent == Some(child) {
            return;
        }
        let batch = TransactionBatch {
            label: if new_parent.is_some() { "reparent".into() } else { "unparent".into() },
            ops: vec![
                SceneOp::SetParent { entity_bits: child.to_bits(), parent_bits: new_parent.map(|p| p.to_bits()) },
                crate::canvas_ops::edit_op(child, me_scene::transaction::CanvasComponentEdit::Sibling(Some(crate::canvas_ops::next_sibling(&app.world, new_parent)))),
            ],
        };
        if self.commit_tx(app, batch).is_some()
            && let Some(p) = new_parent
        {
            self.collapsed_nodes.remove(&p.to_bits());
        }
    }

    pub fn is_entity_active(app: &App, mut entity: Entity) -> bool {
        // A valid path cannot contain more nodes than the entire world.
        for _ in 0..app.world.entities().len() {
            let Ok(node) = app.world.get_entity(entity) else { return false };
            if node.get::<SceneActive>().is_some_and(|active| !active.0) { return false; }
            let Some(parent) = node.get::<ParentEntity>() else { return true };
            entity = parent.0;
        }
        false
    }

    pub fn toggle_active_selected(&mut self, app: &mut App) {
        if self.is_playing { return; }
        use crate::inspector_actions::header;
        header::apply(self, app, header::Change::ToggleActive, true);
    }

    pub(crate) fn toggle_entity_active(&mut self, app: &mut App, entity: Entity) {
        if app.world.get_entity(entity).is_err() { return; }
        let next = app.world.get::<SceneActive>(entity).is_some_and(|active| !active.0);
        if self.is_playing {
            app.world.entity_mut(entity).insert(SceneActive(next));
            if !next {
                me_scene::SceneScriptHost::invalidate_deactivated_particle_targets(&mut app.world, entity);
            }
            app.tick_edit_only();
            return;
        }
        let edit = me_scene::transaction::CanvasComponentEdit::Active(Some(SceneActive(next)));
        let _ = self.commit_tx(app, TransactionBatch {
            label: if next { "Activate GameObject" } else { "Deactivate GameObject" }.into(),
            ops: vec![crate::canvas_ops::edit_op(entity, edit)],
        });
    }

    pub fn begin_rename_selected(&mut self, app: &App) {
        if self.block_single_entity_action() { return; }
        let Some(e) = self.selected else { return };
        let cur = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
        self.rename_entity = Some(e);
        self.rename_draft = cur;
        crate::name_edit::begin(self, FocusedInput::HierarchyRename);
    }

    pub fn commit_rename(&mut self, app: &mut App) {
        let Some(e) = self.rename_entity.take() else { return };
        let new_name = self.rename_draft.trim().to_owned();
        self.focused_input = FocusedInput::None;
        if new_name.is_empty() || self.locked_entities.contains(&e.to_bits())
            || app.world.get::<SceneName>(e).is_some_and(|name| name.0 == new_name) { return; }
        let batch = TransactionBatch {
            label: "rename_entity".into(),
            ops: vec![SceneOp::SetName { entity_bits: e.to_bits(), name: new_name }],
        };
        let _ = self.commit_tx(app, batch);
    }

    pub fn edit_selected_transform(&mut self, app: &mut App, f: impl FnOnce(&mut LocalTransform), label: &str) {
        if self.block_single_entity_action() { return; }
        if let Some(entity) = self.selected {
            self.edit_transform(app, entity, f, label);
        }
    }

    pub(crate) fn edit_transform(&mut self, app: &mut App, e: Entity, f: impl FnOnce(&mut LocalTransform), label: &str) {
        let Some(mut tr) = app.world.get::<LocalTransform>(e).copied() else { return };
        f(&mut tr);
        let mut ops = Vec::new();
        self.append_transform_ops(app, e, tr, &mut ops);
        self.commit_tx(app, TransactionBatch { label: label.into(), ops });
    }

    pub(crate) fn append_transform_ops(&self, app: &App, e: Entity, tr: LocalTransform, ops: &mut Vec<SceneOp>) {
        ops.push(SceneOp::SetTransform {
            entity_bits: e.to_bits(),
            translation: tr.translation,
            rotation: tr.rotation,
            scale: tr.scale,
        });
        // Locked Prefab instances previously recorded only their transform override.
        let auto_key = !self.is_playing && self.tools.tl_auto_key
            && (self.selected == Some(e) || app.world.get::<me_scene::PrefabInstanceNode>(e).is_none());
        if auto_key {
            let timeline = crate::legacy_animation::auto_key(self, app, e, &tr);
            ops.push(crate::legacy_animation::timeline_op(e, Some(&timeline)));
        }
    }

    pub fn add_component_selected(&mut self, app: &mut App, kind: &str) {
        if self.selected.is_none() {
            self.log("WARN", "Select a GameObject first before adding a Component");
            return;
        }
        crate::inspector_actions::multi_components::add(self, app, self.selected_entities().to_vec(), kind);
    }

    #[cfg(test)]
    pub(crate) fn add_component_to(&mut self, app: &mut App, e: Entity, kind: &str) {
        crate::inspector_actions::multi_components::add(self, app, vec![e], kind);
    }
}

#[cfg(test)]
#[path = "scene_physics_3d_tests.rs"]
mod physics_3d_tests;

pub(crate) mod create;
mod duplicate;
pub(crate) mod multi_selection;
mod history;
mod loading;
pub(crate) use loading::EnvironmentHdr;
mod parent;

pub(crate) fn reset_physics_worlds(app: &mut App) {
    reset_physics_3d(&mut app.world, PhysicsSettings3D::default());
    reset_physics_2d(&mut app.world, PhysicsSettings2D::default());
}
