//! Scene CRUD, Play/Pause/Step simulation control, Unity GameObject factory (all 6 primitives,
//! lights, camera, audio, timeline), entity Cut/Copy/Paste/Paste-As-Child clipboard, Prefab export,
//! and Component ops for `EditorState`.

use crate::asset_import;
use crate::state::{EditorState, FocusedInput, ViewportTab};
use me_ecs::bevy_ecs::system::RunSystemOnce;
use me_anim::TimelinePlayer;
use me_app::{App, Time};
use me_audio::{AudioListener, AudioSource};
use crate::state::audio::{self, Lifecycle};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_physics::{BodyKind, Collider3D, ColliderShape3D, PhysicsSettings2D, PhysicsSettings3D, RigidBody3D, reset_physics_2d, reset_physics_3d, sync_bodies_and_colliders_2d, sync_bodies_and_colliders_3d};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SceneRenderer};
use me_scene::{
    capture_scene_document, capture_scene_snapshot, restore_scene_snapshot, save_prefab_subtree, scene_record_id, SceneActive, SceneName, SceneOp, TransactionBatch, TransactionLog,
};
use me_ui::DockTab;

pub(crate) enum PlayStartup {
    Scripts(me_script::ScriptSessionOptions),
    AnimationEvents,
}

impl EditorState {
    pub fn select_by_name(&mut self, app: &mut App, target: &str) {
        let mut q = app.world.query::<(Entity, &SceneName)>();
        if let Some((e, _)) = q.iter(&app.world).find(|(_, n)| n.0 == target) {
            self.select_entity(Some(e), app);
        }
    }

    pub fn reset_default_scene(&mut self, app: &mut App) {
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
        crate::inspector_ik2d::cancel(self, app); crate::scene_ik2d_overlay::finish(self, app, false);
        crate::canvas_layout_actions::aspect::cancel_ratio(self);
        if crate::canvas_layout_actions::aspect::picked(self) { self.close_menus(); }
        crate::inspector_image_fill::gradient::cancel(self);
        crate::inspector_graphic_effects::cancel(self);
        crate::inspector_panel::tile_inspector_actions::input::suspend(self);
        crate::prefab_input::finish(app, self, false);
        crate::color_picker::cancel_linked_color_drag(app, self); crate::inspector_2d::inspector_sprite_shape_2d::actions::cancel_preview(self, app);
        if self.is_playing || crate::inspector_panel::prefab::apply::writing(self) { return 0.0; }
        crate::inspector_panel::prefab::apply::blur(self);
        crate::inspector_components::physics_3d::joint_tool::cancel(self, app);
        if self.is_playing || audio::importer::guard(self, audio::importer::Deferred::Play) { return 0.0; }
        crate::inspector_particle_2d::cancel_ring_input(self);
        crate::inspector_particle_3d::discard(self);
        self.lod_inspector.cancel();
        crate::inspector_camera_stack_2d::cancel(self);
        crate::inspector_virtual_camera_2d::enter_play(self);
        crate::polygon_vertices::close(self);
        crate::inspector_panel::line_renderer_2d::reset(self);
        audio::overlay::gizmos::finish(self, app, false);
        audio::input::cancel_drag(self, app);
        audio::input::finish_number(self, app, false);
        audio::importer::invalidate_preview(self, app);
        crate::controls::scene_2d_gizmo_input::cancel_camera(self, app);
        crate::physics_2d::joints_gizmo::finish(self, app, false);
        crate::inspector_canvas_control_actions::cancel_range_previews(self, app);
        crate::lighting_2d_input::finish(self, app, false);
        self.sprite_normal_preview.drag = None;
        self.rule_tile.play_inspector = self.rule_tile.show_inspector;
        self.rule_tile.play_brush = crate::tile_palette::rule_play_brush(self);
        if self.rule_tile.create.is_some() { crate::rule_tile_actions::cancel(self); }
        crate::rule_tile_variant::clear_input(self);
        crate::rule_tile_actions::commit_text(self);
        crate::physics_2d::cancel_relative_draft(self);
        if self.focused_input == crate::state::FocusedInput::InspectorCanvas {
            crate::keyboard::finish_text_focus(self, app);
        }
        crate::inspector_skin2d::swap::leave_binding(self);
        self.close_menus();
        self.tile_brush.deactivate("Play Mode");
        self.tile_preview_clock.hold();
        crate::tile_palette::cancel_create_for_play(self);
        let t0 = std::time::Instant::now();
        self.close_frame_debugger(Some("Play mode changed"));
        crate::inspector_particle_2d::discard(self);
        self.tile_palette.deactivate();
        crate::inspector_tilemap::commit_field(self, app);
        if self.console_clear_on_play { self.clear_console(); }
        crate::nav_actions::finish_field(self, app, true);
        crate::inspector_components::physics_3d::commit_field(self, app, false);
        crate::physics_2d::commit_field(self, app, false);
        crate::inspector_panel::script_actions::prepare_play(self, app);
        let snapshot = capture_scene_document(&mut app.world, "EditWorldBackup");
        let authored_ids = app.world.query_filtered::<Entity, me_ecs::With<LocalTransform>>().iter(&app.world)
            .filter_map(|entity| scene_record_id(&app.world, entity).map(|id| (entity.to_bits(), id))).collect();
        reset_physics_2d(&mut app.world, snapshot.physics_2d);
        reset_physics_3d(&mut app.world, snapshot.physics_3d);
        me_scene::tilemap_physics::set_tilemap_physics_project(&mut app.world, &self.project_root, self.asset_index_revision);
        sync_bodies_and_colliders_2d(&mut app.world);
        sync_bodies_and_colliders_3d(&mut app.world);
        self.edit_snapshot = Some((snapshot, authored_ids));
        self.edit_transactions = app.world.remove_resource::<TransactionLog>();
        app.world.insert_resource(TransactionLog::default());
        self.pre_play_dirty = self.scene_dirty;
        self.pre_play_insp_scroll = self.insp_scroll;
        self.release_game_input();
        self.game_input.pointer.clear();
        self.particle_preview.reset_3d_context(app, self.selected);
        self.particle_preview.suspend();
        me_scene::camera_follow_2d::end_play_camera_follow_2d(&mut app.world);
        app.world.resource_mut::<Time>().reset();
        crate::tile_anim_scene_preview::reset_runtime(app);
        me_render::TrailRuntime2D::begin_session(&mut app.world);
        self.tools.play_backup = Some(crate::tool_state::PlayModeRuntimeBackup::capture(app, self.selected));
        crate::animator_sub_state_machine::begin_play(self, app);
        me_scene::skinning_3d::restart_skinning_3d(&mut app.world, &self.project_root);
        let project = me_project::Project::open(&self.project_root);
        let script_entry = match &project {
            Ok(project) => Some(project.manifest.script_entry.clone()),
            Err(error) if error.code == "ManifestMissing" => me_project::conventional_script_entry(&self.project_root),
            Err(error) => {
                self.log("ERR", error.to_string());
                None
            }
        };
        let scripts = self.script_debug.configure(me_script::ScriptSessionOptions::editor(&self.project_root, script_entry).with_adapter(me_scene::SceneScriptHost));
        if let Ok(project) = project {
            crate::play_scene_switch::begin(self, &mut app.world, &project, &scripts);
        }
        self.pre_play_viewport_tab = self.viewport_tab;
        self.viewport_tab = ViewportTab::Game;
        if self.game_maximize_on_play {
            self.dock.maximized = Some(DockTab::new("game_view", "Game", true));
        } else if !self.dock.is_tab_active("game_view") {
            self.open_dock_panel("game_view", "Game", &["scene_view"]);
        }
        self.lod_views = Default::default();
        self.skin2d.brush.cancel();
        self.is_playing = true;
        crate::localization_preview::install(self, &mut app.world);
        self.set_play_paused(false);
        app.world.insert_resource(self.particle_pause_2d.clone());
        if let Err(error) = self.game_input.actions.start(app, &self.project_root) { self.log("WARN", error); }
        self.input_actions.sync_runtime(app);
        self.script_debug.play_changed(true);
        crate::inspector_virtual_list_actions::hide_play_templates(&mut app.world);
        self.prepare_startup_game_layout(app);
        me_vfx::begin_particle_script_emit_session_2d(&mut app.world);
        let script_ready = match run(self, app, PlayStartup::Scripts(scripts)) {
            Ok(()) => true,
            Err(error) => { me_vfx::reset_particle_simulation_2d(&mut app.world); self.log("ERR", error.to_string()); false }
        };
        if self.script_debug.action == Some(crate::script_debug_ui::DebugAction::Stop) || app.world.get_non_send::<me_script::ScriptHost>().is_some_and(me_script::ScriptHost::debugger_stopped) { me_vfx::reset_particle_simulation_2d(&mut app.world); return 0.0; }
        crate::script_hot_reload::poll(self, app);
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<me_ui_bridge::CanvasRuntime>| canvas.begin_play(world));
        for mut tl in app.world.query::<&mut TimelinePlayer>().iter_mut(&mut app.world) { tl.playing = true; }
        crate::inspector_anim2d::blend::reset(self);
        crate::timeline_2d_actions::begin_play(self, app);
        if script_ready && let Err(error) = run(self, app, PlayStartup::AnimationEvents) { self.log("ERR", error.to_string()); }
        if self.script_debug.action == Some(crate::script_debug_ui::DebugAction::Stop) || app.world.get_non_send::<me_script::ScriptHost>().is_some_and(me_script::ScriptHost::debugger_stopped) { me_vfx::reset_particle_simulation_2d(&mut app.world); return 0.0; }
        app.world.run_system_once(me_ecs::propagate_transforms_system).expect("propagate the initial Play hierarchy");
        sync_bodies_and_colliders_2d(&mut app.world);
        sync_bodies_and_colliders_3d(&mut app.world);
        audio::production::enter_play(self, app);
        if let Err(error) = me_vfx::initialize_particle_simulation_2d(&mut app.world) { self.log("ERR", error.to_string()); }
        if let Err(error) = me_vfx::initialize_particle_simulation_3d(&mut app.world) { self.log("ERR", error.to_string()); }
        me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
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
        if self.script_debug.queue_play_request(crate::script_debug_ui::PlayRequest::Step) { return; }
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
        tick(self, app);
        audio::lifecycle(app, Lifecycle::AfterStep);
        if self.script_debug.action == Some(crate::script_debug_ui::DebugAction::Stop) { return; }
        crate::script_ui::consume_diagnostics(self, app);
        self.play_step_count += 1;
        crate::inspector_skin2d::swap::observe(self, app);
        self.log("INFO", format!("Stepped 1 frame ({:.2} ms, step #{})", step_dt * 1000.0, self.play_step_count));
    }
    pub fn exit_play_mode(&mut self, app: &mut App) -> f64 {
        crate::canvas_layout_actions::aspect::cancel_ratio(self);
        if crate::canvas_layout_actions::aspect::picked(self) { self.close_menus(); }
        self.script_reload.stop();
        crate::inspector_canvas_control_actions::cancel_range_previews(self, app);
        crate::lighting_2d_input::finish(self, app, false);
        self.sprite_normal_preview.drag = None;
        self.tile_brush.deactivate("Stop");
        if !self.is_playing {
            return 0.0;
        }
        let t0 = std::time::Instant::now();
        self.stop_game_input(app);
        self.close_frame_debugger(Some("Play mode changed"));
        audio::input::cancel_drag(self, app);
        self.audio.number = None;
        audio::importer::invalidate_preview(self, app);
        audio::production::exit_play(self, app);
        me_scene::animation_2d::AnimationRuntime2D::report_event_summary(&app.world);
        me_vfx::reset_particle_simulation_2d(&mut app.world);
        me_scene::scene_switch::unload_additive_for_stop(&mut app.world);
        me_script::end_play_session(&mut app.world);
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
        let id_map = self
            .edit_snapshot
            .take()
            .map(|(snapshot, authored_ids)| {
                let restored = restore_scene_snapshot(&mut app.world, &snapshot);
                authored_ids.into_iter().filter_map(|(bits, id)| restored.get(&id).map(|&entity| (bits, entity))).collect()
            })
            .unwrap_or_else(|| { reset_physics_worlds(app); Default::default() });
        me_scene::rebind_navmesh_editor_surface_3d(&mut app.world);
        if let Some(mut transactions) = self.edit_transactions.take() {
            transactions.rebind_scene_entities(&id_map);
            app.world.insert_resource(transactions);
        }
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
        self.tile_preview_clock.reset();
        self.script_debug.play_changed(false);
        self.set_play_paused(false);
        app.world.remove_resource::<me_vfx::ParticlePause2D>();
        self.play_clock = None;
        self.release_game_input();
        self.game_input.frozen = false;
        self.game_input.pointer.clear();
        self.scene_dirty = self.pre_play_dirty;
        self.viewport_tab = self.pre_play_viewport_tab;
        if self.game_maximize_on_play {
            self.dock.maximized = None;
        }
        if self.pre_play_viewport_tab == ViewportTab::Scene && !self.dock.is_tab_active("scene_view") {
            self.open_dock_panel("scene_view", "Scene", &["game_view"]);
        }
        let same_selection = self.selected.and_then(|entity| id_map.get(&entity.to_bits()).copied()) == restored_sel;
        let part_focus = self.canvas_controls.focus.clone().filter(|id| crate::inspector_skin2d::swap::tab_control(id));
        let toolbar_focus = self.canvas_controls.focus.as_deref() == Some("PlayButton");
        self.selected = None;
        self.select_entity(restored_sel, app);
        crate::animator_sub_state_machine::end_play(self, app);
        if toolbar_focus { self.canvas_controls.focus = Some("PlayButton".into()); }
        else if self.focus_panel == crate::state::FocusPanel::Inspector {
            if same_selection { self.canvas_controls.focus = part_focus; }
            else if part_focus.is_some() { self.skin2d.stop_focus_first = true; }
        }
        crate::inspector_skin2d::swap::end_session(self, same_selection);
        self.rule_tile.show_inspector = self.rule_tile.play_inspector;
        crate::tile_palette::restore_rule_play_brush(self, app, &id_map);
        self.particle_preview.restore(&id_map);
        self.insp_scroll = self.pre_play_insp_scroll;
        crate::inspector_skin2d::refresh_rigs(self, app);
        if std::mem::take(&mut self.pending_prefab_reload) { self.reload_prefab_sources(app); }
        crate::timeline_2d_actions::refresh_shared_parts(self, app);
        app.tick_edit_only();
        crate::particle_preview::sync(self, app, std::time::Instant::now());
        self.particle_preview.reset_clock();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.log("INFO", format!("Exited Play Mode & restored ({ms:.2} ms)"));
        ms
    }
    pub fn commit_tx(&mut self, app: &mut App, batch: TransactionBatch) -> Option<Vec<Entity>> {
        if self.is_playing && batch.ops.iter().any(|op| matches!(op, SceneOp::RevertPrefabField { .. } | SceneOp::RevertPrefabComponent { .. }
            | SceneOp::RevertPrefabInstance { .. } | SceneOp::RevertPrefabInstanceWithOrigin { .. } | SceneOp::UnpackPrefabInstance { .. })) { return None; }
        crate::physics_2d::joints_gizmo::finish(self, app, false);
        let label = batch.label.clone();
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = crate::physics_2d::relative::apply(&mut log, &mut app.world, batch, self.is_playing);
        app.world.insert_resource(log);
        match res {
            Ok((tx_id, spawned)) if tx_id == me_scene::transaction::NOOP_TRANSACTION_ID => Some(spawned),
            Ok((tx_id, spawned)) => {
                self.scene_dirty = true;
                self.sync_after_scene_edit(app);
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
    pub fn undo(&mut self, app: &mut App) -> Option<String> {
        crate::inspector_particle_2d::cancel_ring_input(self);
        if crate::inspector_ik2d::cancel(self, app) | crate::scene_ik2d_overlay::finish(self, app, false) { return None; }
        crate::inspector_panel::line_renderer_2d::scene::cancel(self);
        crate::inspector_particle_3d::discard(self);
        crate::polygon_vertices::before_history(self);
        if crate::prefab_input::finish(app, self, false) { return None; }
        if crate::physics_2d::joints_gizmo::finish(self, app, false) { return None; }
        if crate::inspector_canvas_control_actions::cancel_range_previews(self, app) | crate::inspector_2d::inspector_sprite_shape_2d::actions::cancel_preview(self, app) { return None; }
        audio::input::cancel_drag(self, app);
        audio::importer::invalidate_preview(self, app);
        if self.tile_brush.cancel("Undo") { return None; }
        self.tile_brush.clear_feedback();
        let constant_force = self.inspected_entity().is_some_and(|entity| crate::physics_2d::constant_force::get(&app.world, entity).is_some());
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let result = log.undo_with_restored(&mut app.world);
        app.world.insert_resource(log);
        let (res, restored) = match self.prefab_history_result(result, "Undo") {
            Some((label, restored)) => (Some(label), restored),
            None => (None, Vec::new()),
        };
        if let Some(ref label) = res {
            self.scene_dirty = true;
            self.particle_preview.reset_3d_context(app, self.selected);
            self.sync_after_scene_edit(app);
            crate::physics_2d::constant_force::on_add_history(self, app, constant_force, label, false);
            if label == "delete_entity" && let Some(e) = restored.into_iter().find(|&e| app.world.get::<me_render::Light2D>(e).is_some() || app.world.get::<me_render::ShadowCaster2D>(e).is_some()) {
                self.select_entity(Some(e), app);
            }
            self.log("INFO", format!("Undo `{label}`"));
            crate::inspector_particle_2d::discard_for_history(self, app);
        }
        if let Some(label) = &res { crate::inspector_panel::prefab::apply::history_published(self, label); }
        res
    }
    pub fn redo(&mut self, app: &mut App) -> Option<String> {
        crate::inspector_particle_2d::cancel_ring_input(self);
        if crate::inspector_ik2d::cancel(self, app) | crate::scene_ik2d_overlay::finish(self, app, false) { return None; }
        crate::inspector_panel::line_renderer_2d::scene::cancel(self);
        crate::inspector_particle_3d::discard(self);
        crate::polygon_vertices::before_history(self);
        if crate::prefab_input::finish(app, self, false) { return None; }
        if crate::physics_2d::joints_gizmo::finish(self, app, false) { return None; }
        if crate::inspector_canvas_control_actions::cancel_range_previews(self, app) | crate::inspector_2d::inspector_sprite_shape_2d::actions::cancel_preview(self, app) { return None; }
        audio::input::cancel_drag(self, app);
        audio::importer::invalidate_preview(self, app);
        self.tile_brush.clear_feedback();
        let constant_force = self.inspected_entity().is_some_and(|entity| crate::physics_2d::constant_force::get(&app.world, entity).is_some());
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let result = log.redo(&mut app.world);
        app.world.insert_resource(log);
        let res = self.prefab_history_result(result, "Redo");
        if let Some(ref label) = res {
            self.scene_dirty = true;
            self.particle_preview.reset_3d_context(app, self.selected);
            self.sync_after_scene_edit(app);
            crate::physics_2d::constant_force::on_add_history(self, app, constant_force, label, true);
            self.log("INFO", format!("Redo `{label}`"));
            crate::inspector_particle_2d::discard_for_history(self, app);
        }
        if let Some(label) = &res { crate::inspector_panel::prefab::apply::history_published(self, label); }
        res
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

    /// Unity-complete GameObject factory: Empty, Child, 6 3D Primitives, Lights, Camera, Audio, Timeline, Physics.
    pub fn spawn_gameobject(&mut self, kind: &str, parent: Option<Entity>, app: &mut App) {
        let count = app.world.entities().len();
        let offset_x = ((count % 5) as f32 - 2.0) * 1.1;
        let translation = if parent.is_some() {
            [0.0, 0.5, 0.0]
        } else if let Some((_, hit_pt)) = self.scene_ctx_hit.take() {
            [hit_pt.x, hit_pt.y + 0.5, hit_pt.z]
        } else {
            [offset_x, if kind == "physics_box" { 3.0 } else { 1.0 }, 0.0]
        };
        if matches!(kind, "audio_source" | "audio_listener") {
            if self.is_playing { return; }
            if audio::host(app).is_some() {
                let source = (kind == "audio_source").then(audio::Source::default);
                let name = if source.is_some() { "Audio Source" } else { "Audio Listener" };
                audio::actions::create(self, app, name.into(), parent, source, translation);
                return;
            }
        }
        let (name, mesh, point_light) = match kind {
            "empty" | "child" => (format!("GameObject_{count}"), None, None),
            "sphere" => (format!("Sphere_{count}"), Some((1, [0.92, 0.45, 0.24, 1.0], 0.5, 0.25, 0)), None),
            "plane" => (format!("Plane_{count}"), Some((2, [0.42, 0.46, 0.52, 1.0], 0.05, 0.8, 0)), None),
            "capsule" => (format!("Capsule_{count}"), Some((3, [0.40, 0.82, 0.65, 1.0], 0.2, 0.32, 0)), None),
            "cylinder" => (format!("Cylinder_{count}"), Some((4, [0.76, 0.58, 0.92, 1.0], 0.25, 0.35, 0)), None),
            "quad" => (format!("Quad_{count}"), Some((5, [0.88, 0.88, 0.92, 1.0], 0.05, 0.6, 0)), None),
            "light" | "point_light" => (format!("PointLight_{count}"), None, Some(([1.0, 0.82, 0.52], 12.0, 14.0))),
            "spot_light" => (format!("SpotLight_{count}"), None, Some(([0.75, 0.88, 1.0], 18.0, 18.0))),
            "dir_light" => (format!("DirectionalLight_{count}"), None, None),
            "camera" => (format!("Camera_{count}"), None, None),
            "audio_source" => (format!("AudioSource_{count}"), None, None),
            "audio_listener" => (format!("AudioListener_{count}"), None, None),
            "timeline_director" => (format!("TimelineDirector_{count}"), None, None),
            "physics_box" => (format!("PhysicsCube_{count}"), Some((0, [0.30, 0.78, 0.62, 1.0], 0.15, 0.4, 0)), None),
            _ => (format!("Cube_{count}"), Some((0, [0.28, 0.62, 0.96, 1.0], 0.2, 0.35, 0)), None),
        };
        let batch = TransactionBatch {
            label: format!("create_{kind}"),
            ops: vec![SceneOp::Spawn {
                name,
                tag: "EditorCreated".into(),
                translation,
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
                mesh,
                point_light,
            }],
        };
        if let Some(spawned) = self.commit_tx(app, batch)
            && let Some(&e) = spawned.first()
        {
            if let Some(p) = parent {
                let reparent = TransactionBatch {
                    label: "set_parent".into(),
                    ops: vec![SceneOp::SetParent { entity_bits: e.to_bits(), parent_bits: Some(p.to_bits()) }],
                };
                let _ = self.commit_tx(app, reparent);
            }
            match kind {
                "dir_light" => { app.world.entity_mut(e).insert(DirectionalLight::default()); }
                "camera" => { app.world.entity_mut(e).insert(Camera3D { active: false, ..Default::default() }); }
                "audio_source" => { app.world.entity_mut(e).insert(AudioSource { clip_id: "chime".into(), ..Default::default() }); }
                "audio_listener" => { app.world.entity_mut(e).insert(AudioListener::default()); }
                "timeline_director" => { app.world.entity_mut(e).insert(TimelinePlayer { duration: 5.0, looping: true, ..Default::default() }); }
                "physics_box" => { app.world.entity_mut(e).insert((RigidBody3D::default(), Collider3D::default())); }
                _ => {}
            }
            app.tick_edit_only();
            self.select_entity(Some(e), app);
        }
    }

    /// Unity `Create Empty Parent`: wraps selected entity under a new parent at its current origin.
    pub fn create_empty_parent_selected(&mut self, app: &mut App) {
        let Some(child) = self.selected else { return };
        let tr = app.world.get::<LocalTransform>(child).copied().unwrap_or(LocalTransform::IDENTITY);
        let old_parent = app.world.get::<ParentEntity>(child).map(|p| p.0);
        let cname = app.world.get::<SceneName>(child).map(|n| n.0.clone()).unwrap_or_else(|| "Object".into());
        let batch = TransactionBatch {
            label: "create_empty_parent".into(),
            ops: vec![SceneOp::Spawn {
                name: format!("{cname}_Parent"),
                tag: "Untagged".into(),
                translation: tr.translation,
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
                mesh: None,
                point_light: None,
            }],
        };
        if let Some(spawned) = self.commit_tx(app, batch)
            && let Some(&parent_e) = spawned.first()
        {
            if let Some(op) = old_parent {
                self.reparent_entity(parent_e, Some(op), app);
            }
            if let Some(mut c_tr) = app.world.get_mut::<LocalTransform>(child) {
                c_tr.translation = [0.0; 3];
            }
            self.reparent_entity(child, Some(parent_e), app);
            self.select_entity(Some(parent_e), app);
        }
    }

    pub fn select_first_child(&mut self, app: &App) {
        let Some(sel) = self.selected else { return };
        for arch in app.world.archetypes().iter() {
            for er in arch.entities() {
                let e = er.id();
                if app.world.get::<ParentEntity>(e).is_some_and(|p| p.0 == sel) {
                    self.collapsed_nodes.remove(&sel.to_bits());
                    self.select_entity(Some(e), app);
                    return;
                }
            }
        }
    }

    pub fn copy_hierarchy_path(&mut self, app: &App) {
        let Some(mut cur) = self.selected else { return };
        let mut parts = Vec::new();
        for _ in 0..32 {
            let n = app.world.get::<SceneName>(cur).map(|s| s.0.clone()).unwrap_or_else(|| format!("Entity#{}", cur.index()));
            parts.push(n);
            match app.world.get::<ParentEntity>(cur) {
                Some(p) => cur = p.0,
                None => break,
            }
        }
        parts.reverse();
        let path = parts.join("/");
        self.clipboard_text = path.clone();
        self.log("INFO", format!("Copied Hierarchy path: {path}"));
    }

    pub fn copy_selected_entity(&mut self, app: &mut App) {
        let Some(e) = self.selected else { return };
        let snap = capture_scene_snapshot(&mut app.world, "Clipboard");
        if let Some(rec) = snap.entities.into_iter().find(|r| r.stable_id == e.to_bits()) {
            let name = rec.name.clone();
            self.copied_entity = Some(rec);
            self.log("INFO", format!("Copied GameObject '{name}'"));
        }
    }

    pub fn cut_selected_entity(&mut self, app: &mut App) {
        if let Some(entity) = self.selected.filter(|&entity| crate::inspector_panel::prefab::prefab_ops::child_locked(app, entity)) {
            crate::inspector_panel::prefab::prefab_ops::topology_feedback(self, entity);
            return;
        }
        self.copy_selected_entity(app);
        self.delete_selected(app);
    }

    pub fn paste_entity(&mut self, as_child: bool, app: &mut App) {
        let Some(rec) = self.copied_entity.clone() else { return };
        let parent = if as_child { self.selected } else { None };
        let offset = if as_child { [0.0, 0.0, 0.0] } else { [rec.translation[0] + 0.8, rec.translation[1], rec.translation[2]] };
        let mesh = rec.mesh.as_ref().map(|m| (m.mesh_id, m.base_color, m.metallic, m.roughness, m.shading_model));
        let point_light = rec.point_light.as_ref().map(|l| (l.color, l.intensity, l.range));
        let batch = TransactionBatch {
            label: "paste_entity".into(),
            ops: vec![SceneOp::Spawn {
                name: format!("{}_Paste", rec.name),
                tag: rec.tag.clone(),
                translation: offset,
                rotation: rec.rotation,
                scale: rec.scale,
                mesh,
                point_light,
            }],
        };
        if let Some(spawned) = self.commit_tx(app, batch)
            && let Some(&ne) = spawned.first()
        {
            if let Some(p) = parent {
                self.reparent_entity(ne, Some(p), app);
            }
            self.select_entity(Some(ne), app);
        }
    }

    pub fn save_selected_as_prefab(&mut self, app: &mut App) {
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

    pub fn unparent_selected(&mut self, app: &mut App) {
        let Some(e) = self.selected else { return };
        if app.world.get::<ParentEntity>(e).is_none() {
            return;
        }
        self.reparent_entity(e, None, app);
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

    pub fn is_entity_active(app: &App, e: Entity) -> bool {
        let mut cur = Some(e);
        let mut guard = 0usize;
        while let Some(id) = cur {
            if app.world.get::<SceneActive>(id).is_some_and(|a| !a.0) {
                return false;
            }
            cur = app.world.get::<ParentEntity>(id).map(|p| p.0);
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        true
    }

    pub fn toggle_active_selected(&mut self, app: &mut App) {
        let Some(e) = self.selected else { return };
        let next = !app.world.get::<SceneActive>(e).map(|a| a.0).unwrap_or(true);
        app.world.entity_mut(e).insert(SceneActive(next));
        if !next && self.is_playing { me_scene::SceneScriptHost::invalidate_deactivated_particle_targets(&mut app.world, e); }
        self.scene_dirty = true;
        app.tick_edit_only();
        self.log("INFO", if next { "Activated GameObject" } else { "Deactivated GameObject" });
    }

    pub fn begin_rename_selected(&mut self, app: &App) {
        let Some(e) = self.selected else { return };
        let cur = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
        self.rename_entity = Some(e);
        self.rename_draft = cur;
        self.focused_input = FocusedInput::HierarchyRename;
    }

    pub fn commit_rename(&mut self, app: &mut App) {
        let Some(e) = self.rename_entity.take() else { return };
        let new_name = self.rename_draft.trim().to_owned();
        self.focused_input = FocusedInput::None;
        if new_name.is_empty() {
            return;
        }
        let batch = TransactionBatch {
            label: "rename_entity".into(),
            ops: vec![SceneOp::SetName { entity_bits: e.to_bits(), name: new_name }],
        };
        let _ = self.commit_tx(app, batch);
    }

    pub fn step_hierarchy_selection(&mut self, delta: i32, app: &mut App) {
        let order = self.visible_hier_order.borrow().clone();
        if order.is_empty() {
            return;
        }
        let next = match self.selected.and_then(|s| order.iter().position(|&e| e == s)) {
            Some(idx) => order[(idx as i32 + delta).clamp(0, order.len() as i32 - 1) as usize],
            None => order[0],
        };
        audio::actions::select(self, app, Some(next), crate::state::FocusPanel::Hierarchy);
    }

    pub fn duplicate_selected(&mut self, app: &mut App) {
        let Some(e) = self.selected else { return };
        let Some(tr) = app.world.get::<LocalTransform>(e).copied() else { return };
        if duplicate::with_scene_records(self, app, e) { return; }
        if crate::timeline_2d_actions::duplicate_animated_subtree(self, app, e) { return; }
        let name = app.world.get::<SceneName>(e).map(|n| format!("{}_Copy", n.0)).unwrap_or_else(|| "Entity_Copy".into());
        let mesh = app.world.get::<MeshRenderer>(e).map(|m| (m.mesh_id, m.base_color, m.metallic, m.roughness, m.shading_model));
        let point_light = app.world.get::<PointLight>(e).map(|l| (l.color, l.intensity, l.range));
        let batch = TransactionBatch {
            label: format!("duplicate_{name}"),
            ops: vec![SceneOp::Spawn {
                name,
                tag: "Duplicate".into(),
                translation: [tr.translation[0] + 1.2, tr.translation[1], tr.translation[2]],
                rotation: tr.rotation,
                scale: tr.scale,
                mesh,
                point_light,
            }],
        };
        if let Some(spawned) = self.commit_tx(app, batch)
            && let Some(&ne) = spawned.first()
        {
            self.select_entity(Some(ne), app);
        }
    }

    pub fn delete_selected(&mut self, app: &mut App) {
        audio::importer::invalidate_preview(self, app);
        let Some(e) = self.selected else { return };
        if self.is_playing && crate::physics_2d::has_physics(&app.world, e) { return; }
        let ik_host = crate::scene_ik2d_overlay::host_for_deleted_target(self, app, e);
        let batch = TransactionBatch {
            label: "delete_entity".into(),
            ops: vec![SceneOp::Despawn { entity_bits: e.to_bits() }],
        };
        if self.commit_tx(app, batch).is_some() {
            if let Some(host) = ik_host.filter(|&host| app.world.get_entity(host).is_ok()) { self.select_entity(Some(host), app); } else { self.selected = None; }
        }
    }
    pub fn edit_selected_transform(&mut self, app: &mut App, mut f: impl FnMut(&mut LocalTransform), label: &str) {
        let Some(e) = self.selected else { return };
        let Some(mut tr) = app.world.get::<LocalTransform>(e).copied() else { return };
        f(&mut tr);
        let batch = TransactionBatch {
            label: label.into(),
            ops: vec![SceneOp::SetTransform {
                entity_bits: e.to_bits(),
                translation: tr.translation,
                rotation: tr.rotation,
                scale: tr.scale,
            }],
        };
        let _ = self.commit_tx(app, batch);
        if self.tools.tl_auto_key {
            if app.world.get::<TimelinePlayer>(e).is_none() {
                app.world.entity_mut(e).insert(TimelinePlayer { duration: 4.0, looping: true, ..Default::default() });
            }
            if let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e) {
                tl.record_transform(&tr);
                let kt = tl.time;
                self.log("INFO", format!("Auto-Key recorded Transform @ {kt:.2}s"));
            }
        }
    }

    pub fn add_component_selected(&mut self, app: &mut App, kind: &str) {
        let Some(e) = self.selected else {
            self.log("WARN", "Select a GameObject first before adding a Component");
            return;
        };
        if matches!(kind, "audio_source" | "audio_listener") && audio::host(app).is_some() {
            audio::actions::add(self, app, e, kind == "audio_listener");
            return;
        }
        let mut em = app.world.entity_mut(e);
        let label = match kind {
            "mesh" => { em.insert(MeshRenderer::default()); "MeshFilter + MeshRenderer" }
            "camera" => { em.insert(Camera3D { active: false, ..Default::default() }); "Camera" }
            "dir_light" => { em.insert(DirectionalLight::default()); "DirectionalLight" }
            "light" | "point_light" => { em.insert(PointLight::default()); "PointLight" }
            "rigidbody" => { em.insert(RigidBody3D::default()); "RigidBody3D" }
            "rigidbody_static" => { em.insert(RigidBody3D { kind: BodyKind::Fixed, ..Default::default() }); "RigidBody3D (Static)" }
            "collider_box" => { em.insert(Collider3D::default()); "BoxCollider3D" }
            "collider_sphere" => { em.insert(Collider3D { shape: ColliderShape3D::Ball { radius: 0.5 }, ..Default::default() }); "SphereCollider3D" }
            "collider_capsule" => { em.insert(Collider3D { shape: ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.35 }, ..Default::default() }); "CapsuleCollider3D" }
            "audio_source" => { em.insert(AudioSource { clip_id: "chime".into(), ..Default::default() }); "AudioSource" }
            "audio_listener" => { em.insert(AudioListener::default()); "AudioListener" }
            "timeline" => { em.insert(TimelinePlayer { duration: 4.0, looping: true, ..Default::default() }); "TimelinePlayer" }
            "animator" => { em.insert(me_anim::AnimatorController::default_locomotion()); "AnimatorController" }
            _ => return,
        };
        self.scene_dirty = true;
        app.tick_edit_only();
        self.log("INFO", format!("Added {label} component"));
    }

    /// Mount a project's `assets/` folder as the Project browser root and expand `assets/scenes`.
    pub fn open_project_assets_dir(&mut self, assets_dir: std::path::PathBuf) {
        if !assets_dir.is_dir() {
            return;
        }
        self.assets_root = assets_dir.clone();
        self.expanded_dirs.clear();
        self.expanded_dirs.insert(assets_dir.clone());
        let scenes_dir = assets_dir.join("scenes");
        if scenes_dir.is_dir() {
            self.expanded_dirs.insert(scenes_dir.clone());
        }
        self.project_favorite = None;
        self.selected_asset = None;
        self.assets_scroll = 0.0;
        self.project_scroll = 0.0;
        self.current_dir = if scenes_dir.is_dir() { scenes_dir } else { assets_dir };
        self.refresh_assets();
        self.log("INFO", format!("Mounted project assets -> {}", self.assets_root.display()));
    }

    pub(crate) fn apply_loaded_orca_scene(&mut self, app: &mut App, loaded: asset_import::LoadedOrcaScene) {
        self.warn_scene_replacement(app);
        reset_physics_worlds(app);
        self.reset_scene_editor_state(app);
        me_scene::skinning_3d::clear_skinning_document(&mut app.world);
        self.active_scene_name = loaded.title.clone();
        self.active_scene_path = None;
        self.scene_dirty = false;
        // Keep the root `assets` directory mounted whenever it already encloses the loaded scene;
        // only re-root if opening an external folder outside `assets/`.
        if !loaded.assets_dir.starts_with(&self.assets_root) {
            self.open_project_assets_dir(loaded.assets_dir.clone());
        } else {
            let scenes_dir = loaded.assets_dir.join("scenes");
            if scenes_dir.is_dir() {
                self.open_folder(scenes_dir);
            }
        }
        self.selected_asset = None;
        self.tools.ambient_intensity = loaded.ambient_intensity;
        self.tools.ibl_intensity = loaded.ibl_intensity;
        self.tools.exposure_ev = loaded.exposure_ev;
        self.tools.bloom_enabled = true;
        self.tools.bloom_intensity = loaded.bloom_intensity;
        self.tools.bloom_threshold = loaded.bloom_threshold;
        self.tools.ssao_enabled = true;
        self.tools.ssao_radius = loaded.ssao_radius;
        self.tools.fog_enabled = loaded.fog_enabled;
        self.tools.fog_color = loaded.fog_color;
        self.tools.fog_density = loaded.fog_density;
        self.scene_is_2d = false;
        self.scene_is_iso = false;
        self.scene_cam_fov = loaded.cam_fov;

        // Align Scene View camera 1:1 with the scene's Main Camera pose
        let forward = (loaded.cam_rot * Vec3::NEG_Z).normalize_or_zero();
        let orbit_dist = 6.0f32;
        self.cam_yaw = (-forward.x).atan2(-forward.z);
        self.cam_pitch = forward.y.clamp(-0.98, 0.98).asin();
        self.cam_distance = orbit_dist;
        self.cam_target = loaded.cam_pos + forward * orbit_dist;
        self.apply_camera_to_world(app);
        self.selected = None;
        if let Some(ref first) = loaded.first_mesh_name {
            self.select_by_name(app, first);
        }
        self.log(
            "INFO",
            format!(
                "Loaded '{}' in {:.0} ms ({} meshes, {} tris, {} point lights)",
                loaded.title, loaded.load_ms, loaded.count, loaded.total_tris, loaded.point_light_count
            ),
        );
    }

    pub fn load_suntemple_into_viewport(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let Some(r) = renderer else { return };
        self.close_scene_audio(app);
        match asset_import::load_suntemple_scene(&self.project_root, app, r) {
            Ok(loaded) => self.apply_loaded_orca_scene(app, loaded),
            Err(err) => self.log("WARN", err),
        }
    }

    pub fn load_suntemple_exterior_into_viewport(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let Some(r) = renderer else { return };
        self.close_scene_audio(app);
        match asset_import::load_suntemple_exterior_scene(&self.project_root, app, r) {
            Ok(loaded) => self.apply_loaded_orca_scene(app, loaded),
            Err(err) => self.log("WARN", err),
        }
    }

    pub fn load_bistro_day_into_viewport(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let Some(r) = renderer else { return };
        self.close_scene_audio(app);
        match asset_import::load_bistro_day_scene(&self.project_root, app, r) {
            Ok(loaded) => self.apply_loaded_orca_scene(app, loaded),
            Err(err) => self.log("WARN", err),
        }
    }

    pub fn load_bistro_night_into_viewport(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let Some(r) = renderer else { return };
        self.close_scene_audio(app);
        match asset_import::load_bistro_night_scene(&self.project_root, app, r) {
            Ok(loaded) => self.apply_loaded_orca_scene(app, loaded),
            Err(err) => self.log("WARN", err),
        }
    }

    pub fn load_mscene_path_into_viewport(&mut self, scene_path: &std::path::Path, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if let Err(err) = self.try_load_mscene_path_into_viewport(scene_path, app, renderer) {
            self.log("ERR", err);
        }
    }

    pub(crate) fn try_load_mscene_path_into_viewport(
        &mut self,
        scene_path: &std::path::Path,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) -> Result<(), String> {
        if audio::importer::guard(self, audio::importer::Deferred::Scene(scene_path.to_owned())) { return Ok(()); }
        if crate::scene_document::is_scene_document(scene_path) {
            self.open_scene_document(scene_path, app)?;
            if self.sync_skinning_3d(app, renderer) { app.tick_edit_only(); }
            return Ok(());
        }
        let r = renderer.ok_or_else(|| "legacy scene requires a renderer".to_owned())?;
        if self.is_playing {
            self.exit_play_mode(app);
        }
        let scene_path = self.absolute_scene_path(scene_path);
        self.close_scene_audio(app);
        let loaded = asset_import::load_mscene_file(&self.project_root, &scene_path, app, r)?;
        self.apply_loaded_orca_scene(app, loaded);
        Ok(())
    }

    pub fn load_sample_preset(&mut self, rel_scene: &str, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let p = self.project_root.join(rel_scene);
        self.load_mscene_path_into_viewport(&p, app, renderer);
    }
}

#[cfg(test)]
#[path = "scene_physics_3d_tests.rs"]
mod physics_3d_tests;

mod duplicate;

pub(crate) fn reset_physics_worlds(app: &mut App) {
    reset_physics_3d(&mut app.world, PhysicsSettings3D::default());
    reset_physics_2d(&mut app.world, PhysicsSettings2D::default());
}
