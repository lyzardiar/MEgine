//! Editor scene paths and the shared RON snapshot open/save workflow.

pub(crate) mod open_recent;
pub(crate) mod prefab;
pub(crate) mod save_as;
pub(crate) mod savepoint;
#[cfg(test)]
mod savepoint_tests;
#[cfg(test)]
mod play_shortcut_tests;

#[cfg(test)]
mod tests;

use crate::state::{EditorState, SceneMetaIdentity};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_scene::{PrefabSourceRegistry, SceneAsset, TransactionLog, capture_scene_document};
use me_scene::format::{PreparedSceneRestore, SceneFormatError, SceneLoadDiagnostics, prepare_scene_restore};
use me_scene_importer::format::{load_scene_bin_bytes_with_diagnostics, load_scene_ron_bytes_with_diagnostics};
use me_scene::prefab_diff::{PrefabReconcileReport, reconcile_scene_prefabs};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) const CANVAS_SAMPLE: &str = "assets/canvas-2d-mvp/scenes/Main.mscene.ron";

pub(crate) fn is_scene_document(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(".mscene.ron") || name.ends_with(".mscene.bin"))
}

fn is_binary_scene(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(".mscene.bin"))
}

fn decode_document(path: &Path, bytes: &[u8]) -> Result<(SceneAsset, SceneLoadDiagnostics), String> {
    let load = if is_binary_scene(path) { load_scene_bin_bytes_with_diagnostics } else { load_scene_ron_bytes_with_diagnostics };
    load(path, bytes).map_err(|err| format!("Open {} failed: {err}", path.display()))
}

#[derive(Default)]
pub(crate) struct SceneDocumentState {
    pub(crate) legacy_scene_source: Option<PathBuf>,
    pub(crate) prefab_document: Option<prefab::Document>,
    pub(crate) opened_scene_title: Option<(PathBuf, String)>,
    pub(crate) scene_disk_revision: Option<(PathBuf, blake3::Hash)>,
    pub(crate) scene_meta_identity: Option<(PathBuf, SceneMetaIdentity)>,
    pub(crate) scene_savepoint: Option<savepoint::Savepoint>,
    pub(crate) recent_scenes: open_recent::History,
    pub(crate) scene_open: Option<open_recent::Picker>,
    pub(crate) scene_save_as: Option<save_as::Draft>,
    pub(crate) scene_save_conflict: Option<&'static str>,
    pub(crate) scene_recovery: crate::scene_recovery::Recovery,
    pub(crate) pending_scene_leave: Option<crate::scene_leave::Pending>,
    pub(crate) inspector_discard_confirmed: bool,
}

pub(crate) struct DocumentOrigin {
    pub(crate) path: PathBuf,
    pub(crate) revision: blake3::Hash,
    pub(crate) identity: SceneMetaIdentity,
}

struct PreparedSceneContent<'a> {
    scene: &'a SceneAsset,
    restore: PreparedSceneRestore<'a>,
    registry: PrefabSourceRegistry,
    reconciliation: Option<PrefabReconcileReport>,
}

pub(crate) fn check_probe_bake_source(root: &Path, relative: &Path, revision: blake3::Hash, identity: SceneMetaIdentity) -> Result<(), String> {
    let path = root.join(relative);
    let relative = relative.to_string_lossy().replace('\\', "/");
    check_scene_revision(&path, revision).and_then(|()| check_scene_meta_revision(&path, &relative, identity)).map_err(|error| error.to_string())
}

impl EditorState {
    pub(crate) fn probe_bake_source(&self) -> Result<(&Path, blake3::Hash, SceneMetaIdentity), &'static str> {
        if self.is_playing { return Err("Exit Play Mode to bake."); }
        if self.scene_document.pending_scene_leave.is_some() || self.external_projects.routed() { return Err("Finish the current editor action."); }
        if self.scene_document.scene_save_conflict.is_some() { return Err("Resolve the scene conflict."); }
        if self.scene_dirty { return Err("Save the scene to bake."); }
        let path = self.active_scene_path.as_ref().filter(|path| is_scene_document(path)).ok_or("Open a saved scene to bake.")?;
        let relative = path.strip_prefix(&self.project_root).map_err(|_| "Open a scene in this project.")?;
        if !relative.components().all(|part| matches!(part, std::path::Component::Normal(_))) { return Err("Open a scene in this project."); }
        let (_, revision) = self.scene_document.scene_disk_revision.as_ref().filter(|(tracked, _)| tracked == path).ok_or("Reload the scene to bake.")?;
        let (_, identity) = self.scene_document.scene_meta_identity.as_ref().filter(|(tracked, _)| tracked == path).ok_or("Reload the scene to bake.")?;
        if *identity == SceneMetaIdentity::Invalid { return Err("Repair the scene sidecar."); }
        Ok((relative, *revision, *identity))
    }

    pub fn select_entity(&mut self, entity: Option<me_ecs::Entity>, app: &App) {
        self.select_entities(crate::selection::Selection::single(entity), app);
    }

    pub(crate) fn select_entities(&mut self, selection: crate::selection::Selection, app: &App) {
        let entity = selection.active();
        let changed = self.selected_entities() != selection.entities();
        if self.selected != entity { crate::timeline_2d_actions::events::finish_input(self); }
        if changed
            && (crate::menus::hierarchy_menu(self.open_menu) || self.open_menu == crate::state::OpenMenu::Component)
        {
            self.close_menus();
        }
        self.prefab_asset_focus = false;
        crate::asset_db::material_inspector::leave(self);
        if !self.inspector_locked && matches!(self.focus_panel, crate::state::FocusPanel::Scene | crate::state::FocusPanel::Hierarchy) { self.render_texture.draft = None; }
        if matches!(self.focus_panel, crate::state::FocusPanel::Scene | crate::state::FocusPanel::Hierarchy) { self.rule_tile.show_inspector = false; self.skin2d.inspect_asset = false; crate::inspector_panel::tile_inspector_actions::input::leave_inspector(self); }
        let discard_bounds = changed && self.camera_follow.polygon.as_ref().is_some_and(|draft| draft.changed(self));
        if changed {
            crate::legacy_animation::reset_selection(self);
            crate::inspector_camera_follow_2d::polygon::discard(self, false);
            self.nav.link.mode = None;
            self.nav.link.drag = None;
            self.nav.link.draft = None;
            self.nav.link.focus = None;
            self.nav.link.direction = None;
            self.nav.link.error = None;
            crate::inspector_panel::line_renderer_2d::reset(self);
            if !self.inspector_locked || self.locked_entity.is_none() {
                crate::inspector_particle_2d::on_selection(self);
                crate::inspector_particle_3d::discard(self);
                self.particle_preview.reset_3d_context(app, self.selected);
                self.particle_preview.reset_3d_context(app, entity);
            }
            self.skin2d.brush.cancel();
            self.clear_lod_scene_preview();
            self.composite_scene.clear_authored_source();
            crate::inspector_sprite_mask::cancel_authoring(self);
            crate::inspector_camera_stack_2d::cancel(self);
            crate::inspector_virtual_camera_2d::reset(self);
            crate::polygon_vertices::close(self);
            crate::inspector_image_fill::gradient::cancel(self);
            crate::inspector_graphic_effects::cancel(self);
            if !self.inspector_locked || self.locked_entity.is_none() || self.locked_asset.is_some() { self.lod_inspector.cancel(); }
            crate::lighting_2d_input::clear_selection(self);
        }
        if changed && !self.inspector_locked {
            self.ssm3d = Default::default();
            if self.localization_authoring.picker.is_some() { self.close_menus(); }
            crate::state::audio::input::leave_entity(self);
            crate::inspector_components::animator::graph::leave(self);
            self.tools.clear_timeline_selection();
            self.tools.tl_preview = None;
            self.tools.tl_scroll = 0.0;
            if matches!(self.open_menu, crate::state::OpenMenu::AnimationPick(_) | crate::state::OpenMenu::AnchorPreset | crate::state::OpenMenu::CompContext)
                || self.open_menu == crate::state::OpenMenu::ColorPicker && matches!(self.color_target, Some(crate::state::ColorTarget::Canvas(_))) { self.close_menus(); }
            if self.open_menu == crate::state::OpenMenu::ColorPicker && matches!(self.color_target, Some(crate::state::ColorTarget::BaseColor | crate::state::ColorTarget::Emissive)) {
                self.skin_ui.mesh_menu_owner = None;
                self.color_target = None;
                self.close_menus();
            }
            crate::inspector_2d::adaptive::cancel(self);
            if self.open_menu == crate::state::OpenMenu::CanvasPicker
                && self.canvas_picker.as_deref().is_some_and(|id| crate::inspector_canvas_sprite_swap::tab_control(id) || crate::canvas_binding_ui::owns_picker(id)
                    || crate::canvas_layout_actions::picker_entries(id).is_some() || crate::inspector_image_fill_actions::is_picker(id) || matches!(id, "CompMenu_UiImage" | "UiAlignHPickBtn" | "UiAlignVPickBtn" | "SpriteAssetPickBtn" | "UiImgSpritePickBtn" | "SortingLayerPickBtn" | crate::inspector_2d_actions::button::PICK)) { self.close_menus(); }
            self.canvas_swap.inspect(entity);
            crate::inspector_skin2d::swap::leave_binding(self);
            crate::canvas_layout_actions::aspect::cancel_ratio(self);
            crate::inspector_canvas_control_actions::leave(self);
            if crate::canvas_layout_actions::aspect::picked(self) { self.close_menus(); }
            if crate::inspector_2d::text_overflow::picked(self) || crate::inspector_tilemap::picked(self)
                || crate::inspector_event_trigger::picker_open(self) { self.close_menus(); }
            if crate::inspector_raw_image::texture_picker::active(self) || crate::physics_2d::interpolation::is_open(self) { self.close_menus(); }
            if crate::physics_2d::popup::area_popup_panel(self).is_some() { self.close_menus(); }
            if self.open_menu == crate::state::OpenMenu::CanvasPicker
                && self.canvas_picker.as_deref().is_some_and(crate::inspector_standard_control_actions::owns_picker) { self.close_menus(); }
            crate::inspector_panel::prefab::prefab_ops::on_selection(self, app);
            if matches!(self.open_menu, crate::state::OpenMenu::PhysicsBodies | crate::state::OpenMenu::Physics3dLayers | crate::state::OpenMenu::Composite2DPicker | crate::state::OpenMenu::Skin3dPicker | crate::state::OpenMenu::MeshPick) || crate::physics_2d::material::picker::is_open(self) || crate::render_texture_actions::is_open(self) || crate::inspector_camera_follow_2d::picker::is_open(self) || crate::inspector_font_ui::picker::active(self) { self.close_menus(); }
            if self.focused_input == crate::state::FocusedInput::InspectorNumber
                && self.numeric_field.as_deref().is_some_and(crate::inspector_actions::material::uv_field) {
                self.focused_input = crate::state::FocusedInput::None;
                self.numeric_field = None;
                self.canvas_replace_draft = false;
                self.skin_ui.uv_number = None;
            }
            self.insp_scroll = 0.0;
            self.canvas_controls.focus = None;
            self.font_ui.focus = None;
            self.script_ui.reveal.set(None);
            self.script_ui.focus_reveal.set(false);
            self.script_ui.reveal_scroll.set(None);
            self.script_ui.keyboard = None;
            crate::inspector_components::physics_3d::cancel_field(self);
            self.physics_3d_ui.keyboard_target = None;
            crate::physics_2d::cancel_draft(self);
            crate::physics_2d::cancel_buoyancy_draft(self);
            self.physics_ui.clear_composite_error();
            self.physics_ui.keyboard_target = None;
            if matches!(self.focused_input, crate::state::FocusedInput::InspectorCanvas | crate::state::FocusedInput::InspectorNumber | crate::state::FocusedInput::InspectorName) {
                self.focused_input = crate::state::FocusedInput::None;
                self.numeric_field = None;
            }
        }
        crate::inspector_sorting_group::actions::selection_changed(self);
        self.selected = entity;
        self.selections.current = selection;
        self.render_target_layers_inspector.invalidate_changed_targets(self.inspected_entities());
        self.texture_inspector.invalidate_changed_target(self);
        if self.canvas_color_owner.is_some_and(|(target, owner)| {
            self.color_target == Some(crate::state::ColorTarget::Canvas(target)) && self.inspected_entity() != Some(owner)
        }) {
            self.close_menus();
        }
        crate::inspector_actions::components::selection_changed(self);
        if self.inspector_folds.menu_targets.as_deref().is_some_and(|targets| targets != self.inspected_entities()) {
            self.inspector_folds.menu_targets = None;
        }
        if let Some(e) = entity {
            if app.world.get::<me_scene::RectTransform>(e).is_some() {
                self.set_rect_tool(true);
            } else if app.world.get::<me_render::MeshRenderer>(e).is_some() {
                self.set_rect_tool(false);
            }
            let name = app
                .world
                .get::<me_scene::SceneName>(e)
                .map(|n| n.0.clone())
                .unwrap_or_else(|| format!("Entity#{}", e.index()));
            self.agent.orchestrator.sessions.active_mut().attach(me_agent::ContextAttachment::Entity {
                name: name.clone(),
                entity_bits: e.to_bits(),
            });
            self.status_message = match self.selected_entities().len() {
                1 => format!("Selected '{name}'"),
                count => format!("{count} GameObjects selected"),
            };
        }
        if discard_bounds { self.log("INFO", "Unapplied bounds changes discarded"); }
        crate::tile_palette::select_from_hierarchy(self, &app.world, entity);
        crate::timeline_2d_actions::sync(self, app);
    }

    pub(crate) fn remap_scene_selection(&mut self, ids: &std::collections::HashMap<u64, me_ecs::Entity>) {
        for set in [&mut self.hidden_entities, &mut self.locked_entities, &mut self.collapsed_nodes] {
            *set = set.drain().filter_map(|bits| {
                if bits == crate::panels::SCENE_ROOT_KEY { Some(bits) } else { ids.get(&bits).map(|e| e.to_bits()) }
            }).collect();
        }
        self.remap_groups(ids);
        self.particle_inspector.prefab.remap(ids);
        self.tools.sprite_shape.remap(ids);
        self.camera_follow.pinned = self.camera_follow.pinned.and_then(|e| ids.get(&e.to_bits()).copied());
    }

    pub(crate) fn absolute_scene_path(&self, path: &Path) -> PathBuf {
        if path.is_absolute() { path.to_owned() } else { self.project_root.join(path) }
    }

    pub(crate) fn open_scene_document(&mut self, path: &Path, app: &mut App) -> Result<(), String> {
        if crate::state::audio::importer::guard(self, crate::state::audio::importer::Deferred::Scene(path.to_owned())) { return Ok(()); }
        let path = self.absolute_scene_path(path);
        let bytes = std::fs::read(&path).map_err(|err| format!("Open {} failed: {err}", path.display()))?;
        self.restore_document(app, path, bytes)
    }

    fn validate_document(&mut self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let (mut scene, _) = decode_document(path, bytes)?;
        let _ = self.reconcile_document_prefabs(&mut scene);
        me_scene::format::validate_scene_for_restore(&scene).map_err(|err| format!("Open {} failed: {err}", path.display()))
    }

    fn reconcile_document_prefabs(&mut self, scene: &mut SceneAsset) -> (PrefabSourceRegistry, Option<PrefabReconcileReport>) {
        let mut registry = PrefabSourceRegistry::default();
        if scene.entities.iter().any(|record| record.prefab_link.is_some()) {
            match PrefabSourceRegistry::scan(&self.project_root) {
                Ok(scanned) => registry = scanned,
                Err(error) => self.log("WARN", format!("Prefab source scan failed: {error}")),
            }
        }
        let reconciliation = match reconcile_scene_prefabs(scene, &mut registry) {
            Ok(report) => Some(report),
            Err(error) => { self.log("WARN", format!("Prefab reconciliation failed: {error}")); None }
        };
        (registry, reconciliation)
    }

    fn restore_document(&mut self, app: &mut App, path: PathBuf, bytes: Vec<u8>) -> Result<(), String> {
        crate::scene_leave::check_replacement(self, app)?;
        let mut timer = crate::project_startup::LoadTimer::start();
        let (mut scene, diagnostics) = decode_document(&path, &bytes)?;
        let mut revision = blake3::hash(&bytes);
        drop(bytes);
        timer.mark("document_decode");
        // Keep the disk upgrade independent of in-memory Prefab reconciliation.
        let upgrade = (diagnostics.upgraded_from_legacy() && self.auto_convert_legacy_scenes_on_load && !crate::scene_recovery::pending(self)).then(|| {
            if is_binary_scene(&path) {
                me_scene::format::encode_scene_bin(&scene)
            } else {
                me_scene::format::prepare_scene_ron_canonical(&path, &scene).map(String::into_bytes)
            }
        });
        let content = self.prepare_scene_content(&mut scene, &mut timer).map_err(|err| format!("Open {} failed: {err}", path.display()))?;
        let mut auto_convert_dirty = false;
        let mut auto_converted = None;
        if let Some(encoded) = upgrade {
            let old_ver = diagnostics.source_schema_version;
            match encoded
                .map_err(io::Error::other)
                .and_then(|out| with_scene_writer(&self.project_root, &path, || {
                    atomic_write_checked(&path, &out, true, || check_scene_revision(&path, revision))?;
                    Ok(out)
                }))
            {
                Ok(out) => {
                    revision = blake3::hash(&out);
                    auto_converted = Some(old_ver);
                }
                Err(error) => {
                    auto_convert_dirty = true;
                    self.log(
                        "WARN",
                        format!(
                            "Failed to auto-convert legacy scene '{}' from v{old_ver} to v{}: {error}",
                            self.rel_path(&path),
                            me_scene::SCENE_SCHEMA_VERSION
                        ),
                    );
                }
            }
        }
        let origin = DocumentOrigin { path: path.clone(), revision, identity: read_scene_meta_identity(&path, &self.rel_path(&path)) };
        self.restore_scene_content(app, Some(origin), content, diagnostics, auto_convert_dirty, false, &mut timer);
        open_recent::remember(self);
        self.log("INFO", format!("Opened scene '{}'", self.rel_path(&path)));
        if let Some(old_ver) = auto_converted {
            let msg = format!(
                "Auto-converted legacy scene '{}' from v{old_ver} to v{}",
                self.rel_path(&path),
                me_scene::SCENE_SCHEMA_VERSION
            );
            self.log("INFO", msg.clone());
            self.status_message = msg;
        }
        Ok(())
    }

    pub(crate) fn restore_recovered_scene(&mut self, app: &mut App, origin: Option<DocumentOrigin>, mut scene: SceneAsset, diagnostics: SceneLoadDiagnostics, is_2d: bool, renderer: Option<&mut me_render::SceneRenderer>) -> Result<(), String> {
        crate::scene_leave::check_replacement(self, app)?;
        let mut timer = crate::project_startup::LoadTimer::start();
        let content = self.prepare_scene_content(&mut scene, &mut timer).map_err(|err| err.to_string())?;
        self.restore_scene_content(app, origin, content, diagnostics, true, is_2d, &mut timer);
        let environment_path = self.active_scene_path.clone().unwrap_or_else(|| self.project_root.join(&self.active_scene_name));
        self.sync_opened_scene_document(&environment_path, app, renderer);
        Ok(())
    }

    fn prepare_scene_content<'a>(&mut self, scene: &'a mut SceneAsset, timer: &mut crate::project_startup::LoadTimer) -> Result<PreparedSceneContent<'a>, SceneFormatError> {
        let (registry, reconciliation) = self.reconcile_document_prefabs(scene);
        let restore = prepare_scene_restore(scene)?;
        timer.mark("document_prepare");
        Ok(PreparedSceneContent { scene, restore, registry, reconciliation })
    }

    fn restore_scene_content(&mut self, app: &mut App, origin: Option<DocumentOrigin>, content: PreparedSceneContent<'_>, diagnostics: SceneLoadDiagnostics, dirty: bool, is_2d: bool, timer: &mut crate::project_startup::LoadTimer) {
        let PreparedSceneContent { scene, restore, mut registry, reconciliation } = content;
        let warnings = registry.take_warnings();
        if self.is_playing { self.exit_play_mode(app); }
        self.close_scene_audio(app);
        self.warn_scene_replacement(app);
        app.world.insert_resource(registry);
        restore.restore(&mut app.world);
        self.reset_scene_editor_state(app);
        self.project_textures.invalidate();
        self.physics_ui.archive_diagnostics = diagnostics;
        for warning in warnings { self.log("WARN", warning); }
        self.scene_dirty = dirty;
        if let Some(report) = reconciliation.filter(|report| report.has_effective_change) {
            self.scene_dirty = true;
            self.log("INFO", format!("Updated Prefab instances from source ({} added, {} removed, {} attachments rescued)",
                report.added_entities, report.removed_entities, report.rescued_entities));
        }
        crate::state::audio::input::index_project(self, app);
        timer.mark("document_restore");
        self.sync_skinning_3d(app, None);
        timer.mark("document_models");
        self.active_scene_path = origin.as_ref().map(|origin| origin.path.clone());
        self.scene_document.opened_scene_title = None;
        if let Some(DocumentOrigin { path, revision, identity }) = origin {
            self.active_scene_name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            self.scene_document.scene_disk_revision = Some((path.clone(), revision));
            self.scene_document.scene_meta_identity = Some((path.clone(), identity));
            self.scene_document.opened_scene_title = (!is_binary_scene(&path)).then_some((path, scene.name.clone()));
        } else {
            let name = scene.name.trim().replace(['/', '\\', ':'], "_");
            self.active_scene_name = format!("{}.mscene.ron", if name.is_empty() { "RecoveredScene" } else { &name });
        }
        crate::lighting_panel::probe::open_document(self);
        if let Some(record) = scene.entities.iter().find(|record| record.camera.as_ref().is_some_and(|camera| camera.projection == me_render::CameraProjection::Orthographic)) {
            self.frame_2d_scene();
            self.select_by_name(app, &record.name);
        } else if self.canvas_project && !scene.entities.iter().any(|record| record.camera.is_some()) {
            self.frame_canvas_document(app);
        } else if is_2d {
            self.frame_2d_scene();
        }
        if let Some(dir) = self.active_scene_path.as_deref().and_then(Path::parent).filter(|dir| dir.starts_with(&self.assets_root)) {
            self.open_folder(dir.to_owned());
        }
        app.tick_edit_only();
        crate::physics_2d::report_diagnostics(self, app);
        crate::inspector_components::physics_3d::report_diagnostics(self, app);
        // Reconciled Prefabs are already unsaved. Never treat their edited state as the file.
        if !self.scene_dirty {
            self.scene_document.scene_savepoint = savepoint::Savepoint::loaded(app);
        }
        crate::unified_history::restore_persistent_history_if_enabled(self, app);
        timer.mark("document_savepoint");
    }

    pub(crate) fn close_scene_audio(&mut self, app: &mut App) {
        use crate::state::audio::{self, Lifecycle};
        audio::input::cancel_drag(self, app);
        self.audio.number = None;
        audio::importer::invalidate_preview(self, app);
        audio::lifecycle(app, Lifecycle::SceneChanging);
        self.mixer_group_picker = None;
        if self.mixer.asset.scene_load_policy == me_project::audio_mixer::SceneLoadMixerPolicy::ResetToStartupSnapshot {
            self.mixer.selected = self.mixer.asset.default_snapshot;
            self.mixer.solo.clear();
            if let Err(error) = self.mixer.sync(app) { self.log("WARN", error); }
        }
    }

    pub(crate) fn warn_scene_replacement(&mut self, app: &mut App) {
        crate::color_picker::cancel_canvas_picker(app, self);
        crate::color_picker::finish_input_color_drag(app, self, false);
        crate::prefab_input::finish(app, self, false);
        crate::color_picker::cancel_linked_color_drag(app, self);
        crate::controls::scene_2d_gizmo_input::cancel_sprite_shape(self, app);
        crate::controls::terrain_brush::cancel(&mut self.tools.terrain_brush, Some(&mut app.world));
        crate::physics_2d::joints_gizmo::finish(self, app, false);
        self.close_frame_debugger(Some("Scene changed"));
        if self.scene_dirty {
            self.log("WARN", format!("Replacing unsaved scene '{}'", self.active_scene_name));
        }
    }

    pub(crate) fn reset_scene_editor_state(&mut self, app: &mut App) {
        self.tools.lightmap_gi.reset_for_scene_change();
        crate::controls::terrain_brush::cancel(&mut self.tools.terrain_brush, None);
        crate::lighting_panel::probe::clear_document(self);
        crate::rig_3d::reset(self);
        crate::scene_recovery::clear(self);
        self.scene_document.prefab_document = None;
        self.scene_document.legacy_scene_source = None;
        crate::preview_lighting::reset_scene_environment(self, app);
        self.audio.draft = None;
        self.audio.deferred = None;
        // Only a completed replacement severs external clipboard bindings. Save As,
        // a cancelled dirty-scene prompt and Play/Stop keep the same document.
        if let Some(clipboard) = &mut self.copied_entity { clipboard.detach_scene(); }
        self.cancel_agent("Stopped because the scene changed. Send a new request for this scene.");
        self.scene_document.scene_disk_revision = None;
        self.scene_document.scene_meta_identity = None;
        self.scene_document.scene_savepoint = None;
        self.clear_scene_save_conflict();
        crate::asset_db::scene_refs::clear(self);
        crate::gpu_profiler_ui::clear_history(self);
        crate::controls::scene_2d_gizmo_input::cancel_sprite_shape(self, app);
        crate::inspector_camera_follow_2d::polygon::discard(self, true);
        app.world.insert_resource(crate::game_input::GameCameraFrame::default());
        crate::inspector_ik2d::reset_console(&mut app.world);
        self.canvas_controls.sprite_shape = Default::default();
        crate::inspector_panel::line_renderer_2d::reset(self);
        self.skin2d.brush.exit();
        crate::nav_actions::finish_field(self, app, false);
        self.nav.reset_document();
        self.lod_views = Default::default();
        crate::inspector_sprite_mask::cancel_authoring(self);
        crate::inspector_camera_stack_2d::cancel(self);
        crate::inspector_virtual_camera_2d::reset(self);
        crate::polygon_vertices::close(self);
        crate::inspector_graphic_effects::cancel(self);
        self.lod_inspector.cancel();
        me_scene::skinning_3d::replace_skinning_document(&mut app.world, &self.project_root);
        crate::physics_2d::joints_gizmo::finish(self, app, false);
        crate::inspector_panel::prefab::apply::reset_scene(self);
        crate::inspector_skin2d::swap::leave_binding(self);
        self.close_menus();
        self.tile_brush.replace_scene();
        crate::inspector_particle_2d::discard(self);
        crate::inspector_particle_3d::discard(self);
        self.particle_inspector = Default::default();
        self.particle_preview.reset();
        me_vfx::reset_particle_simulation_2d(&mut app.world);
        me_vfx::reset_particle_simulation_3d(&mut app.world);
        crate::physics_2d::cancel_draft(self);
        crate::inspector_components::physics_3d::cancel_field(self);
        self.physics_3d_ui.keyboard_target = None;
        crate::tile_palette::reset_scene(self);
        self.physics_ui = Default::default();
        crate::physics_material_2d::refresh(self, app);
        self.composite_scene = Default::default();
        self.close_frame_debugger(Some("Scene changed"));
        app.world.insert_resource(TransactionLog::default());
        crate::unified_history::clear_for_scene_switch(app);
        self.project_selection.batch.sync_top(app);
        self.release_game_input();
        app.world.insert_resource(me_ui_bridge::CanvasRuntime::default());
        let defer_mask_warnings = self.game_input.pending_mask_checks.is_some();
        self.set_mask_checks(app, defer_mask_warnings);
        self.game_canvas_warnings = Default::default();
        self.scene_dirty = false;
        self.scene_is_2d = false;
        crate::lighting_2d_input::reset_document(self);
        self.camera_follow = Default::default();
        self.camera_follow_gizmo = Default::default();
        self.tools.sprite_shape = Default::default();
        self.scene_is_iso = false;
        self.rect_tool = false;
        self.canvas_controls = Default::default();
        self.hidden_entities.clear();
        self.locked_entities.clear();
        self.collapsed_nodes.clear();
        self.locked_entity = None;
        self.selections = Default::default();
        self.visible_hier_order.borrow_mut().clear();
        crate::inspector_panel::prefab::prefab_ops::on_selection(self, app);
        self.selected = None;
        crate::timeline_2d_actions::activate(self, None, None, false);
        self.anim2d.legacy = false;
        self.select_entity(None, app);
        self.selected_asset = None;
    }

    pub(crate) fn reload_prefab_sources(&mut self, app: &mut App) {
        self.reload_indexed_prefabs(app, None);
    }

    pub(crate) fn reload_indexed_prefabs(&mut self, app: &mut App, index: Option<me_asset::PrefabAssetIndex>) {
        if self.is_playing {
            self.pending_prefab_reload = true;
            return;
        }
        if crate::inspector_panel::prefab::apply::writing(self) { return; }
        if let Err(error) = self.reload_prefab_registry(app, None, index) { self.log("WARN", error); }
    }

    pub(crate) fn try_reload_prefab_sources(&mut self, app: &mut App, published: Option<&me_scene::transaction::PrefabApplyPreview>) -> Result<(), String> {
        self.reload_prefab_registry(app, published, None)
    }

    fn reload_prefab_registry(&mut self, app: &mut App, published: Option<&me_scene::transaction::PrefabApplyPreview>, index: Option<me_asset::PrefabAssetIndex>) -> Result<(), String> {
        let expected = published.map(me_scene::transaction::PrefabApplyPreview::source);
        if app.world.query::<&me_scene::PrefabInstanceNode>().iter(&app.world).next().is_none() && expected.is_none() { return Ok(()); }
        crate::color_picker::finish_input_color_drag(app, self, false);
        crate::inspector_image_fill_actions::cancel_drag(self, app);
        let registry = app.world.get_resource_or_insert_with(PrefabSourceRegistry::default);
        let registry = registry.into_inner();
        let previous = expected.map(|_| registry.clone());
        let index = match index {
            Some(index) => index,
            None => me_asset::PrefabAssetIndex::scan(&self.project_root).map_err(|error| format!("Prefab source scan failed: {error}"))?,
        };
        registry.reload_from_index(index, |source, resolved| crate::inspector_panel::prefab::apply::preserve_source(self, source, resolved, expected));
        if let Some(expected) = expected {
            let source = &registry.register(expected).state;
            if source.resolved_source().is_none_or(|found| found.guid != expected.guid) {
                let error = format!("{} · {source:?}", expected.path);
                *registry = previous.expect("targeted refresh retains its old templates");
                return Err(error);
            }
        }
        let result = match published {
            Some(confirmed) => me_scene::transaction::reconcile_live_prefabs_after_apply(&mut app.world, confirmed),
            None => me_scene::transaction::reconcile_live_prefabs(&mut app.world),
        };
        if result.is_err() && let Some(previous) = previous { app.world.insert_resource(previous); }
        if let Some(mut registry) = app.world.get_resource_mut::<PrefabSourceRegistry>() {
            for warning in registry.take_warnings() { self.log("WARN", warning); }
        }
        match result {
            Ok(report) if report.has_effective_change => {
                self.scene_dirty = true;
                if self.selected.is_some_and(|entity| app.world.get_entity(entity).is_err()) { self.select_entity(None, app); }
                self.sync_after_scene_edit(app);
                self.log("INFO", format!("Updated Prefab instances from source ({} added, {} removed, {} attachments rescued)",
                    report.added_entities, report.removed_entities, report.rescued_entities));
            }
            Ok(_) => {}
            Err(error) => return Err(format!("Prefab reconciliation failed: {error}")),
        }
        Ok(())
    }

    pub fn save_current_scene(&mut self, app: &mut App) {
        if !self.is_playing && self.active_scene_path.is_none() && self.scene_document.legacy_scene_source.is_some() {
            save_as::open_imported(self, app);
        } else {
            let _ = self.try_save_current_scene(app);
        }
    }

    fn clear_scene_save_conflict(&mut self) {
        if let Some(message) = self.scene_document.scene_save_conflict.take() && self.status_message == message {
            self.status_message = "Ready".into();
        }
    }

    fn report_scene_save_error(&mut self, relative: &str, error: &io::Error) {
        self.log("ERR", format!("Save {relative} failed: {error}"));
        if let Some(conflict) = error.get_ref().and_then(|cause| cause.downcast_ref::<SceneDiskConflict>()) {
            self.scene_document.scene_save_conflict = Some(conflict.0);
            self.status_message = conflict.0.into();
        }
    }

    // A cancelled preview, a Play-mode save and an I/O failure must all veto navigation.
    pub(crate) fn try_save_current_scene(&mut self, app: &mut App) -> bool {
        self.try_save_scene_to(app, None, None)
    }

    pub(crate) fn try_save_scene_before_open(&mut self, app: &mut App, target: &Path) -> bool {
        self.try_save_scene_to(app, None, Some(target))
    }

    // Save As publishes a fresh asset. Only an in-place save may depend on the old file.
    fn try_save_scene_to(&mut self, app: &mut App, save_as: Option<PathBuf>, open_target: Option<&Path>) -> bool {
        if self.scene_document.prefab_document.is_some() {
            return save_as.is_none() && prefab::save(self, app);
        }
        let creating = save_as.is_some();
        let tracked = self.scene_document.scene_disk_revision.as_ref().filter(|(path, _)| !creating && self.active_scene_path.as_ref() == Some(path));
        let tracked_meta = self.scene_document.scene_meta_identity.as_ref().filter(|(path, _)| !creating && self.active_scene_path.as_ref() == Some(path));
        let revision = tracked.map(|(_, revision)| *revision);
        let meta_identity = tracked_meta.map(|(_, identity)| *identity);
        if !self.is_playing && let Some((path, revision)) = tracked {
            let relative = self.rel_path(path);
            if let Err(error) = check_scene_revision(path, *revision).and_then(|()| {
                check_scene_meta_revision(path, &relative, meta_identity.unwrap_or(SceneMetaIdentity::Invalid))
            }) {
                self.report_scene_save_error(&relative, &error);
                return false;
            }
        }
        crate::color_picker::cancel_canvas_picker(app, self);
        crate::controls::scene_2d_gizmo_input::cancel_sprite_shape(self, app);
        if crate::inspector_ik2d::cancel(self, app) | crate::scene_ik2d_overlay::finish(self, app, false) { return false; }
        crate::rig_3d::reset(self);
        if self.is_playing {
            self.log("WARN", "Cannot save scene during Play Mode; exit Play Mode first");
            return false;
        }
        crate::legacy_animation::cancel_drag(self);
        crate::physics_2d::joints_gizmo::finish(self, app, false);
        crate::inspector_canvas_control_actions::cancel_scalar_preview(self, app);
        crate::state::audio::input::cancel_drag(self, app);
        crate::inspector_actions::material::cancel(self, app);
        self.reload_prefab_sources(app);
        let stem = self.active_scene_name.trim_end_matches(".ron").trim_end_matches(".bin").trim_end_matches(".mscene");
        let path = if let Some(new_path) = save_as { new_path } else if let Some(path) = &self.active_scene_path { path.clone() } else {
            let file_stem = if self.scene_document.legacy_scene_source.is_some() { save_as::imported_copy_stem(self, stem) } else { stem };
            // The selected scene may have disappeared while the confirmation was open.
            match crate::asset_db::creation::available_except(&self.assets_root.join("scenes"), file_stem, "mscene.ron", open_target) {
                Ok(path) => path,
                Err(error) => { self.log("ERR", format!("Choose scene name failed: {error}")); return false; }
            }
        };
        let title = if creating {
            path.file_name().and_then(|name| name.to_str()).unwrap_or(stem)
                .trim_end_matches(".mscene.ron").trim_end_matches(".mscene.bin")
        } else {
            self.scene_document.opened_scene_title.as_ref().filter(|(opened, _)| self.active_scene_path.as_ref() == Some(opened))
                .map_or(stem, |(_, title)| title.as_str())
        };
        crate::physics_2d::refresh_auto_anchors(&mut app.world);
        let mut snapshot = capture_scene_document(&mut app.world, title);
        let savepoint = savepoint::Savepoint::saved(app, &snapshot);
        me_scene::ProjectTextures::refresh_document_maps(&self.project_root, &mut snapshot);
        canonicalize_sprite_references(&self.project_root, &mut snapshot);
        let _ = me_scene::sprite_shape_references::normalize_sprite_shape_references_for_save(&self.project_root, &mut snapshot.entities);
        crate::state::audio::production::canonicalize_paths(app, &self.project_root, &mut snapshot);
        crate::inspector_audio_routing::update_name_hints(&self.mixer, &mut snapshot);
        if let Ok(index) = me_asset::ScriptAssetIndex::scan(&self.project_root) { snapshot.refresh_script_paths(&index); }
        if let Some(registry) = app.world.get_resource::<PrefabSourceRegistry>() {
            registry.refresh_document_links(&mut snapshot);
        }
        let relative = self.rel_path(&path);
        let result = if let Some(revision) = revision {
            with_scene_writer(&self.project_root, &path, || {
                let target = SceneWriteTarget::Tracked(revision, meta_identity.unwrap_or(SceneMetaIdentity::Invalid));
                write_scene_document(&path, &relative, &snapshot, target).map(|written| written.unwrap_or(revision))
            })
        } else if !creating && self.active_scene_path.is_some() {
            // Headless replays can supply an explicit export path outside the asset tree.
            write_scene_document(&path, &relative, &snapshot, SceneWriteTarget::NewOutput)
                .and_then(|written| written.ok_or_else(|| io::Error::other("Existing scene output was not overwritten")))
        } else {
            create_scene_document(self, &path, &snapshot)
        };
        match result {
            Ok(revision) => {
                self.active_scene_name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.scene_document.opened_scene_title = (!is_binary_scene(&path)).then(|| (path.clone(), snapshot.name));
                self.scene_document.scene_disk_revision = Some((path.clone(), revision));
                self.scene_document.scene_meta_identity = Some((path.clone(), read_scene_meta_identity(&path, &relative)));
                if self.active_scene_path.is_none() && self.scene_document.legacy_scene_source.take().is_some() {
                    // Rebind the authored environment without clearing the viewport preview.
                    crate::preview_lighting::set_scene_environment(self, me_render::SceneEnvironment::default(), 1.0);
                    self.apply_project_environment_for_scene(&path, None);
                    self.log("WARN", save_as::LEGACY_NOTICE.join(" "));
                }
                let path_changed = self.active_scene_path.as_ref() != Some(&path);
                self.active_scene_path = Some(path);
                if path_changed { crate::lighting_panel::probe::open_document(self); }
                else { self.tools.reflection_probe.advance(); }
                self.clear_scene_save_conflict();
                self.scene_dirty = false;
                self.scene_document.scene_savepoint = savepoint;
                crate::scene_recovery::clear(self);
                self.refresh_assets();
                open_recent::remember(self);
                self.log("INFO", format!("Saved scene -> {relative}"));
                if crate::inspector_particle_2d::curve_changed(self) || crate::inspector_particle_3d::curve_changed(self) {
                    self.log("INFO", "Saved applied particle settings only. Apply the curve or gradient to include it.");
                }
                if self.camera_follow.polygon.is_some() { self.log("INFO", "Saved applied bounds only"); }
                true
            }
            Err(err) => {
                self.report_scene_save_error(&relative, &err);
                false
            }
        }
    }

    pub(crate) fn create_2d_scene_asset(&mut self) {
        let mut template = crate::canvas_ops::new_2d_template();
        let folder = if self.current_dir.is_dir() { &self.current_dir } else { &self.assets_root };
        let path = match crate::asset_db::creation::available(folder, &template.name, "mscene.ron") {
            Ok(path) => path,
            Err(error) => { self.log("ERR", format!("Create scene failed: {error}")); return; }
        };
        template.name = path.file_name().unwrap_or_default().to_string_lossy().trim_end_matches(".mscene.ron").into();
        match create_scene_document(self, &path, &template) {
            Ok(_) => {
                self.refresh_assets();
                self.log("INFO", format!("Created scene {}", self.rel_path(&path)));
                self.selected_asset = Some(path);
            }
            Err(err) => self.log("ERR", format!("Create scene failed: {err}")),
        }
    }
}

fn canonicalize_sprite_references(project: &Path, scene: &mut SceneAsset) {
    let mut references = scene.entities.iter_mut().flat_map(|record| {
        let sprite = record.sprite.as_mut().map(|sprite| (&mut sprite.sprite_guid, &mut sprite.sprite_path));
        let image = record.ui_image.as_mut().map(|image| (&mut image.sprite_guid, &mut image.sprite_path));
        sprite.into_iter().chain(image)
    }).filter(|(guid, path)| guid.is_some() || !path.is_empty()).peekable();
    if references.peek().is_none() { return; }
    let Ok(index) = me_asset::SpriteAssetIndex::scan(project) else { return; };
    for (guid, path) in references {
        if let Ok(source) = index.resolve(*guid, path) {
            *guid = Some(source.meta.guid);
            path.clone_from(&source.relative);
        }
    }
}

fn create_scene_document(state: &EditorState, path: &Path, scene: &SceneAsset) -> io::Result<blake3::Hash> {
    let folder = path.parent().ok_or_else(|| io::Error::other("Missing scene directory"))?;
    if folder == state.assets_root.join("scenes") && !folder.exists() {
        let _root = me_project::pin_plain_directory(&state.assets_root)?;
        std::fs::create_dir(folder)?;
    }
    let content = scene_save_bytes(path, scene)?.ok_or_else(|| io::Error::other("Scene already exists"))?;
    crate::asset_db::creation::create(state, path, &content, ImporterKind::Scene)?;
    Ok(blake3::hash(&content))
}

#[derive(Debug)]
struct SceneDiskConflict(&'static str);

impl std::fmt::Display for SceneDiskConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.0) }
}

impl std::error::Error for SceneDiskConflict {}

fn with_scene_writer<T>(root: &Path, path: &Path, write: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let _writer = me_project::SceneWriter::try_lock(root, &path.canonicalize()?).map_err(|error| match error.kind() {
        io::ErrorKind::WouldBlock => io::Error::other(SceneDiskConflict("Another editor is saving this scene. Retry when it finishes.")),
        _ => error,
    })?;
    write()
}

fn check_scene_revision(path: &Path, expected: blake3::Hash) -> io::Result<()> {
    let current = std::fs::File::open(path).and_then(|file| {
        Ok(blake3::Hasher::new().update_reader(file)?.finalize())
    });
    let message = match current {
        Ok(revision) if revision == expected => return Ok(()),
        Ok(_) => "Scene changed on disk. Use Save Scene As or Reload Scene.",
        Err(error) if error.kind() == io::ErrorKind::NotFound => "Scene was deleted on disk. Use Save Scene As or restore the file.",
        Err(_) => "Scene could not be read. Use Save Scene As or check the file.",
    };
    Err(io::Error::other(SceneDiskConflict(message)))
}

fn read_scene_meta_identity(path: &Path, relative: &str) -> SceneMetaIdentity {
    let sidecar = AssetMeta::sidecar_path(path);
    match std::fs::symlink_metadata(&sidecar) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => SceneMetaIdentity::Missing,
        Ok(metadata) if metadata.is_file() && !me_project::cache_paths::is_reparse_or_symlink(&metadata) => {
            match AssetMeta::read(path, relative, ImporterKind::Scene) {
                Ok(meta) if meta.importer == ImporterKind::Scene && !meta.guid.is_zero() => SceneMetaIdentity::Valid(meta.guid),
                _ => SceneMetaIdentity::Invalid,
            }
        }
        _ => SceneMetaIdentity::Invalid,
    }
}

pub(crate) fn check_scene_meta_revision(path: &Path, relative: &str, expected: SceneMetaIdentity) -> io::Result<()> {
    if expected == SceneMetaIdentity::Invalid {
        return Err(io::Error::other(SceneDiskConflict("Scene sidecar was invalid when opened. Repair it and reload before saving.")));
    }
    let actual = read_scene_meta_identity(path, relative);
    if actual == expected { return Ok(()); }
    let message = match actual {
        SceneMetaIdentity::Missing => "Scene sidecar was removed on disk. Restore it or use Save Scene As.",
        SceneMetaIdentity::Invalid => "Scene sidecar is malformed or has the wrong importer. Repair it and reload before saving.",
        SceneMetaIdentity::Valid(_) => "Scene GUID changed on disk. Reload the scene or use Save Scene As.",
    };
    Err(io::Error::other(SceneDiskConflict(message)))
}

fn scene_save_bytes(path: &Path, scene: &SceneAsset) -> io::Result<Option<Vec<u8>>> {
    if is_binary_scene(path) {
        me_scene::format::encode_scene_bin(scene).map(Some).map_err(io::Error::other)
    } else {
        me_scene_importer::format::prepare_scene_ron_save(path, scene).map(|bytes| bytes.map(String::into_bytes)).map_err(io::Error::other)
    }
}

pub(crate) fn save_scene_document(path: &Path, relative: &str, scene: &SceneAsset) -> io::Result<()> {
    write_scene_document(path, relative, scene, SceneWriteTarget::Unchecked).map(|_| ())
}

#[derive(Clone, Copy)]
enum SceneWriteTarget { Tracked(blake3::Hash, SceneMetaIdentity), NewOutput, Unchecked }

fn write_scene_document(path: &Path, relative: &str, scene: &SceneAsset, target: SceneWriteTarget) -> io::Result<Option<blake3::Hash>> {
    let check = || check_scene_write(path, relative, target);
    check()?;
    let bytes = scene_save_bytes(path, scene)?;
    check()?;
    let Some(bytes) = bytes else { return Ok(None); };
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Scene has no parent directory"))?;
    std::fs::create_dir_all(parent)?;
    if matches!(target, SceneWriteTarget::NewOutput) {
        crate::asset_db::creation::export_new_scene(path, relative, &bytes).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                io::Error::other(SceneDiskConflict("Scene or sidecar already exists. Use another path or reload the scene."))
            } else { error }
        })?;
        return Ok(Some(blake3::hash(&bytes)));
    }
    let meta = AssetMeta::sidecar_path(path);
    if !meta.exists() {
        if matches!(target, SceneWriteTarget::Tracked(_, expected) if expected != SceneMetaIdentity::Missing) {
            return Err(io::Error::other(SceneDiskConflict("Scene sidecar was removed on disk. Restore it or use Save Scene As.")));
        }
        let value = AssetMeta::for_path(relative, ImporterKind::Scene);
        let text = ron::ser::to_string_pretty(&value, ron::ser::PrettyConfig::default()).map_err(io::Error::other)?;
        atomic_write_checked(&meta, text.as_bytes(), false, || check_scene_write(path, relative, target))?;
        if let SceneWriteTarget::Tracked(revision, SceneMetaIdentity::Missing) = target {
            let target = SceneWriteTarget::Tracked(revision, SceneMetaIdentity::Valid(value.guid));
            atomic_write_checked(path, &bytes, true, || check_scene_write(path, relative, target))?;
            return Ok(Some(blake3::hash(&bytes)));
        }
    }
    atomic_write_checked(path, &bytes, true, check)?;
    Ok(Some(blake3::hash(&bytes)))
}

fn check_scene_write(path: &Path, relative: &str, target: SceneWriteTarget) -> io::Result<()> {
    match target {
        SceneWriteTarget::Tracked(revision, identity) => {
            check_scene_revision(path, revision)?;
            check_scene_meta_revision(path, relative, identity)
        }
        SceneWriteTarget::NewOutput => {
            for candidate in [path.to_owned(), AssetMeta::sidecar_path(path)] {
                match std::fs::symlink_metadata(&candidate) {
                    Ok(_) => return Err(io::Error::other(SceneDiskConflict("Scene or sidecar already exists. Use another path or reload the scene."))),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(())
        }
        SceneWriteTarget::Unchecked => Ok(()),
    }
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    atomic_write_checked(path, bytes, true, || Ok(()))
}

pub(crate) fn atomic_write_checked(path: &Path, bytes: &[u8], replace: bool, check: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!(".{filename}.{}.{serial}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let replaced = written.and_then(|()| check()).and_then(|()| {
        if replace { std::fs::rename(&temp, path) } else { me_project::rename_exclusive(&temp, path) }
    });
    if replaced.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    replaced
}
