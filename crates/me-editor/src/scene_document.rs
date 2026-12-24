//! Editor scene paths and the shared RON snapshot open/save workflow.

#[cfg(test)]
mod tests;

use crate::state::EditorState;
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_scene::{PrefabSourceRegistry, SceneAsset, TransactionLog, capture_scene_document};
use me_scene::format::{load_scene_bin_with_diagnostics, load_scene_ron_with_diagnostics};
use me_scene::prefab_diff::reconcile_scene_prefabs;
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

impl EditorState {
    pub fn select_entity(&mut self, entity: Option<me_ecs::Entity>, app: &App) {
        self.select_entities(crate::selection::Selection::single(entity), app);
    }

    pub(crate) fn select_entities(&mut self, selection: crate::selection::Selection, app: &App) {
        let entity = selection.active();
        let changed = self.selected_entities() != selection.entities();
        self.prefab_asset_focus = false;
        crate::asset_db::material_inspector::leave(self);
        if !self.inspector_locked && matches!(self.focus_panel, crate::state::FocusPanel::Scene | crate::state::FocusPanel::Hierarchy) { self.render_texture.draft = None; }
        if matches!(self.focus_panel, crate::state::FocusPanel::Scene | crate::state::FocusPanel::Hierarchy) { self.rule_tile.show_inspector = false; self.skin2d.inspect_asset = false; crate::inspector_panel::tile_inspector_actions::input::leave_inspector(self); }
        let discard_bounds = changed && self.camera_follow.polygon.as_ref().is_some_and(|draft| draft.changed(self));
        if changed {
            crate::inspector_camera_follow_2d::polygon::discard(self, false);
            self.nav.link.mode = None;
            self.nav.link.drag = None;
            self.nav.link.draft = None;
            self.nav.link.focus = None;
            self.nav.link.direction = None;
            self.nav.link.error = None;
            crate::inspector_panel::line_renderer_2d::reset(self);
            self.particle_preview.reset_3d_context(app, self.selected);
            self.particle_preview.reset_3d_context(app, entity);
            self.skin2d.brush.cancel();
            self.clear_lod_scene_preview();
            self.composite_scene.clear_authored_source();
            crate::inspector_sprite_mask::cancel_authoring(self);
            crate::inspector_camera_stack_2d::cancel(self);
            crate::inspector_virtual_camera_2d::reset(self);
            crate::polygon_vertices::close(self);
            crate::inspector_image_fill::gradient::cancel(self);
            crate::inspector_graphic_effects::cancel(self);
            crate::inspector_particle_2d::on_selection(self);
            crate::inspector_particle_3d::discard(self);
            self.lod_inspector.cancel();
            crate::lighting_2d_input::clear_selection(self);
        }
        if changed && !self.inspector_locked {
            crate::state::audio::input::leave_entity(self);
            crate::inspector_components::animator::graph::leave(self);
            self.tools.tl_selected_key = None;
            self.tools.tl_preview = None;
            self.tools.tl_scroll = 0.0;
            if matches!(self.open_menu, crate::state::OpenMenu::AnimationPick(_) | crate::state::OpenMenu::AnchorPreset | crate::state::OpenMenu::CompContext)
                || self.open_menu == crate::state::OpenMenu::ColorPicker && matches!(self.color_target, Some(crate::state::ColorTarget::Canvas(_))) { self.close_menus(); }
            crate::inspector_2d::adaptive::cancel(self);
            if self.open_menu == crate::state::OpenMenu::CanvasPicker
                && self.canvas_picker.as_deref().is_some_and(|id| crate::inspector_canvas_sprite_swap::tab_control(id) || crate::canvas_binding_ui::owns_picker(id)
                    || crate::canvas_layout_actions::picker_entries(id).is_some() || crate::inspector_image_fill_actions::is_picker(id) || matches!(id, "CompMenu_UiImage" | "UiAlignHPickBtn" | "UiAlignVPickBtn" | "SpriteAssetPickBtn" | "UiImgSpritePickBtn" | "SortingLayerPickBtn" | crate::inspector_2d_actions::button::PICK)) { self.close_menus(); }
            self.canvas_swap.inspect(entity);
            crate::inspector_skin2d::swap::leave_binding(self);
            crate::canvas_layout_actions::aspect::cancel_ratio(self);
            crate::inspector_canvas_control_actions::leave(self);
            if crate::canvas_layout_actions::aspect::picked(self) { self.close_menus(); }
            if crate::inspector_2d::text_overflow::picked(self) || crate::inspector_tilemap::picked(self) { self.close_menus(); }
            if crate::physics_2d::interpolation::is_open(self) { self.close_menus(); }
            if crate::physics_2d::popup::area_popup_panel(self).is_some() { self.close_menus(); }
            if self.open_menu == crate::state::OpenMenu::CanvasPicker
                && self.canvas_picker.as_deref().is_some_and(crate::inspector_standard_control_actions::owns_picker) { self.close_menus(); }
            crate::inspector_panel::prefab::prefab_ops::on_selection(self, app);
            if matches!(self.open_menu, crate::state::OpenMenu::PhysicsBodies | crate::state::OpenMenu::Physics3dLayers | crate::state::OpenMenu::Composite2DPicker | crate::state::OpenMenu::Skin3dPicker | crate::state::OpenMenu::MeshPick) || crate::render_texture_actions::is_open(self) || crate::inspector_camera_follow_2d::picker::is_open(self) || crate::inspector_font_ui::picker::active(self) { self.close_menus(); }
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
            self.agent.sessions.active_mut().attach(me_agent::ContextAttachment::Entity {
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
        let load = if is_binary_scene(&path) { load_scene_bin_with_diagnostics } else { load_scene_ron_with_diagnostics };
        let (mut scene, diagnostics) = load(&path).map_err(|err| format!("Open {} failed: {err}", path.display()))?;
        if self.is_playing {
            self.exit_play_mode(app);
        }
        self.close_scene_audio(app);
        self.warn_scene_replacement(app);
        let mut registry = PrefabSourceRegistry::default();
        if scene.entities.iter().any(|record| record.prefab_link.is_some()) {
            match PrefabSourceRegistry::scan(&self.project_root) {
                Ok(scanned) => registry = scanned,
                Err(error) => self.log("WARN", format!("Prefab source scan failed: {error}")),
            }
        }
        let reconciliation = match reconcile_scene_prefabs(&mut scene, &mut registry) {
            Ok(report) => Some(report),
            Err(error) => { self.log("WARN", format!("Prefab reconciliation failed: {error}")); None }
        };
        let warnings = registry.take_warnings();
        let previous = app.world.remove_resource::<PrefabSourceRegistry>();
        app.world.insert_resource(registry);
        if let Err(error) = me_scene::format::try_restore_scene_snapshot(&mut app.world, &scene) {
            app.world.remove_resource::<PrefabSourceRegistry>();
            if let Some(previous) = previous { app.world.insert_resource(previous); }
            return Err(format!("Open {} failed: {error}", path.display()));
        }
        self.reset_scene_editor_state(app);
        self.project_textures.invalidate();
        self.physics_ui.archive_diagnostics = diagnostics;
        for warning in warnings { self.log("WARN", warning); }
        if let Some(report) = reconciliation.filter(|report| report.has_effective_change) {
            self.scene_dirty = true;
            self.log("INFO", format!("Updated Prefab instances from source ({} added, {} removed, {} attachments rescued)",
                report.added_entities, report.removed_entities, report.rescued_entities));
        }
        crate::state::audio::input::index_project(self, app);
        self.sync_skinning_3d(app, None);
        self.active_scene_name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.active_scene_path = Some(path.clone());
        self.opened_scene_title = (!is_binary_scene(&path)).then(|| (path.clone(), scene.name.clone()));
        if let Some(record) = scene.entities.iter().find(|record| record.camera.as_ref().is_some_and(|camera| camera.projection == me_render::CameraProjection::Orthographic)) {
            self.frame_2d_scene();
            self.select_by_name(app, &record.name);
        }
        if let Some(dir) = path.parent().filter(|dir| dir.starts_with(&self.assets_root)) {
            self.open_folder(dir.to_owned());
        }
        app.tick_edit_only();
        crate::physics_2d::report_diagnostics(self, app);
        crate::inspector_components::physics_3d::report_diagnostics(self, app);
        self.log("INFO", format!("Opened scene '{}'", self.rel_path(&path)));
        Ok(())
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
        self.audio.draft = None;
    }

    pub(crate) fn warn_scene_replacement(&mut self, app: &mut App) {
        crate::color_picker::finish_input_color_drag(app, self, false);
        crate::controls::scene_2d_gizmo_input::cancel_sprite_shape(self, app);
        crate::physics_2d::joints_gizmo::finish(self, app, false);
        self.close_frame_debugger(Some("Scene changed"));
        if self.scene_dirty {
            self.log("WARN", format!("Replacing unsaved scene '{}'", self.active_scene_name));
        }
    }

    pub(crate) fn reset_scene_editor_state(&mut self, app: &mut App) {
        if let Some(clipboard) = &mut self.copied_entity { clipboard.detach_scene(); }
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
        crate::tile_palette::reset_scene(self);
        self.physics_ui = Default::default();
        self.composite_scene = Default::default();
        self.close_frame_debugger(Some("Scene changed"));
        app.world.insert_resource(TransactionLog::default());
        self.release_game_input();
        app.world.insert_resource(me_ui_bridge::CanvasRuntime::default());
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
        if self.is_playing {
            self.pending_prefab_reload = true;
            return;
        }
        if crate::inspector_panel::prefab::apply::writing(self) { return; }
        if let Err(error) = self.try_reload_prefab_sources(app, None) { self.log("WARN", error); }
    }

    pub(crate) fn try_reload_prefab_sources(&mut self, app: &mut App, published: Option<&me_scene::transaction::PrefabApplyPreview>) -> Result<(), String> {
        let expected = published.map(me_scene::transaction::PrefabApplyPreview::source);
        if app.world.query::<&me_scene::PrefabInstanceNode>().iter(&app.world).next().is_none() && expected.is_none() { return Ok(()); }
        crate::color_picker::finish_input_color_drag(app, self, false);
        crate::inspector_image_fill_actions::cancel_drag(self, app);
        let registry = app.world.get_resource_or_insert_with(PrefabSourceRegistry::default);
        let registry = registry.into_inner();
        let previous = expected.map(|_| registry.clone());
        registry.reload_preserving(&self.project_root, |source, resolved| crate::inspector_panel::prefab::apply::preserve_source(self, source, resolved, expected))
            .map_err(|error| format!("Prefab source scan failed: {error}"))?;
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
        crate::controls::scene_2d_gizmo_input::cancel_sprite_shape(self, app);
        if crate::inspector_ik2d::cancel(self, app) | crate::scene_ik2d_overlay::finish(self, app, false) { return; }
        if self.is_playing {
            self.log("WARN", "Cannot save scene during Play Mode; exit Play Mode first");
            return;
        }
        crate::physics_2d::joints_gizmo::finish(self, app, false);
        crate::inspector_canvas_control_actions::cancel_scalar_preview(self, app);
        crate::state::audio::input::cancel_drag(self, app);
        self.reload_prefab_sources(app);
        let stem = self.active_scene_name.trim_end_matches(".ron").trim_end_matches(".bin").trim_end_matches(".mscene");
        let path = self.active_scene_path.clone().unwrap_or_else(|| available_scene_path(&self.assets_root.join("scenes"), stem));
        let title = self.opened_scene_title.as_ref().filter(|(opened, _)| self.active_scene_path.as_ref() == Some(opened))
            .map_or(stem, |(_, title)| title.as_str());
        crate::physics_2d::refresh_auto_anchors(&mut app.world);
        let mut snapshot = capture_scene_document(&mut app.world, title);
        let limit_save_point = crate::inspector_particle_2d::limit_save_point(self, &snapshot);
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
        match save_scene_document(&path, &relative, &snapshot) {
            Ok(()) => {
                self.active_scene_name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.opened_scene_title = (!is_binary_scene(&path)).then(|| (path.clone(), snapshot.name));
                self.active_scene_path = Some(path);
                self.scene_dirty = false;
                crate::inspector_particle_2d::set_limit_save_point(self, limit_save_point);
                self.refresh_assets();
                self.log("INFO", format!("Saved scene -> {relative}"));
                if self.camera_follow.polygon.is_some() { self.log("INFO", "Saved applied bounds only"); }
            }
            Err(err) => self.log("ERR", format!("Save {relative} failed: {err}")),
        }
    }

    pub(crate) fn create_2d_scene_asset(&mut self) {
        let mut template = crate::canvas_ops::new_2d_template();
        let folder = if self.current_dir.is_dir() { &self.current_dir } else { &self.assets_root };
        let path = available_scene_path(folder, &template.name);
        template.name = path.file_name().unwrap_or_default().to_string_lossy().trim_end_matches(".mscene.ron").into();
        match save_scene_document(&path, &self.rel_path(&path), &template) {
            Ok(()) => {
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

fn available_scene_path(folder: &Path, stem: &str) -> PathBuf {
    let path = folder.join(format!("{stem}.mscene.ron"));
    if !path.exists() { return path; }
    (2..).map(|index| folder.join(format!("{stem}_{index}.mscene.ron"))).find(|path| !path.exists()).unwrap()
}

pub(crate) fn save_scene_document(path: &Path, relative: &str, scene: &SceneAsset) -> io::Result<()> {
    let bytes = if is_binary_scene(path) {
        Some(me_scene::format::encode_scene_bin(scene).map_err(io::Error::other)?)
    } else {
        me_scene::format::prepare_scene_ron_save(path, scene).map_err(io::Error::other)?.map(String::into_bytes)
    };
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Scene has no parent directory"))?;
    std::fs::create_dir_all(parent)?;
    let meta = AssetMeta::sidecar_path(path);
    if !meta.exists() {
        let value = AssetMeta::for_path(relative, ImporterKind::Scene);
        let text = ron::ser::to_string_pretty(&value, ron::ser::PrettyConfig::default()).map_err(io::Error::other)?;
        atomic_write(&meta, text.as_bytes())?;
    }
    if let Some(bytes) = bytes { atomic_write(path, &bytes)?; }
    Ok(())
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!(".{filename}.{}.{serial}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let replaced = written.and_then(|()| std::fs::rename(&temp, path));
    if replaced.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    replaced
}
