use crate::{inspector_skinned_3d as ui, menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, FocusPanel, OpenMenu}};
use me_anim::{AnimatorStateMachine, Skeleton, SkinMatrices};
use me_app::App;
use me_asset::ModelSource;
use me_ecs::Entity;
use me_render::{SceneRenderer, SkinnedMesh3D};
use me_scene::{SceneOp, SerializedSkinnedMesh3D, TransactionBatch, skinning_3d};
use std::path::Path;

pub(crate) mod static_mesh;
pub(crate) use static_mesh::static_source;

pub(crate) fn drop_gltf_model(tree: &me_ui::UiTree, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>, [x, y]: [f32; 2], hit: &str, path: &Path) -> bool {
    if !ui::is_model(path) { return false; }
    if hit == "InspMeshField" {
        static_mesh::assign(state, app, renderer, path);
        return true;
    }
    if hit == "Slot_Skin3dModel" && let Some(entity) = state.inspected_entity() {
        if !state.is_playing { rebind(state, app, renderer, entity, path); }
        return true;
    }
    if hit != "scene_view" && crate::controls_ctx::region_at(tree, x, y, &["HierarchyBody", "HierarchySection"]).is_none() { return false; }
    let Some(renderer) = renderer else { return false; };
    let parent = hit.strip_prefix("EntityRow_").and_then(|bits| bits.parse().ok()).and_then(Entity::try_from_bits);
    let position = if hit == "scene_view" && !state.scene_is_2d {
        let point = crate::controls_ctx::find_named_rect(tree, "scene_view")
            .and_then(|rect| crate::scene_camera::placement_point(app, state, [x, y], rect, Some(renderer)));
        let Some(point) = point else { state.log("WARN", "No valid model placement point"); return true; };
        Some(point)
    } else { None };
    state.instantiate_model_3d_at(app, renderer, path, parent, position);
    true
}

impl EditorState {
    pub(crate) fn instantiate_model_3d(&mut self, app: &mut App, renderer: &mut SceneRenderer, path: &Path, parent: Option<Entity>) {
        self.instantiate_model_3d_at(app, renderer, path, parent, None);
    }

    fn instantiate_model_3d_at(&mut self, app: &mut App, renderer: &mut SceneRenderer, path: &Path, parent: Option<Entity>, position: Option<me_base::Vec3>) {
        match crate::asset_import::import_single_glb(self, path, app, renderer, parent, position) {
            Ok((entity, name, tris)) => {
                self.focus_panel = FocusPanel::Hierarchy;
                self.select_entity(Some(entity), app);
                if position.is_none() { self.focus_selected(app); }
                self.log("INFO", format!("Imported '{name}' ({tris} tris) into scene"));
            }
            Err(error) => self.log("ERR", format!("GLB import failed: {error}")),
        }
    }

    pub(crate) fn sync_skinning_3d(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) -> bool {
        let changed = skinning_3d::sync_skinning_3d(&mut app.world, &self.project_root, renderer);
        for issue in skinning_3d::take_skinning_issues(&mut app.world) {
            self.log(if issue.fatal { "ERR" } else { "WARN" }, issue.to_string());
        }
        changed
    }

    /// The Inspector and Animator use this operation for one authored edit and immediate sampling.
    pub fn edit_skinned_mesh_3d(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>, entity: Entity, binding: SerializedSkinnedMesh3D, label: &str) -> Result<(), String> {
        let current = app.world.get::<SkinnedMesh3D>(entity).ok_or("entity has no SkinnedMesh3D")?;
        if SerializedSkinnedMesh3D::from(current) == binding { return Ok(()); }
        let ops = vec![SceneOp::SetSkinnedMesh3D { entity_bits: entity.to_bits(), binding: Box::new(binding) }];
        self.commit_tx(app, TransactionBatch { label: label.into(), ops }).ok_or("skinning edit transaction failed")?;
        if self.sync_skinning_3d(app, renderer) { app.tick_edit_only(); }
        Ok(())
    }

    pub fn rebind_skinned_mesh_3d(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>, entity: Entity, path: &Path, skin_index: u32) -> Result<(), String> {
        let mut binding = app.world.get::<SkinnedMesh3D>(entity).map(SerializedSkinnedMesh3D::from).ok_or("entity has no SkinnedMesh3D")?;
        let source = ModelSource::from_file(&self.project_root, &self.absolute_scene_path(path))?;
        let cooked = skinning_3d::load_gltf_import(&mut app.world, &self.project_root, &source, skin_index)?;
        match &cooked.skin {
            Some(Ok(_)) => {}
            Some(Err(error)) => return Err(error.to_string()),
            None => return Err("model has no matching skin".into()),
        }
        binding.model_guid = source.guid;
        binding.model_path = source.relative.clone();
        binding.skin_index = skin_index;
        skinning_3d::stage_gltf_import(&mut app.world, &self.project_root, &source, skin_index, cooked);
        self.edit_skinned_mesh_3d(app, renderer, entity, binding, "Rebind Skinned Mesh 3D")
    }

    pub fn reimport_skinned_model_3d(&mut self, app: &mut App, renderer: &mut SceneRenderer, path: &Path) -> Result<(), String> {
        let source = ModelSource::from_file(&self.project_root, &self.absolute_scene_path(path))?;
        if self.tools.frame_dbg.session.is_some() { self.close_frame_debugger(Some("Model reimport requested")); }
        skinning_3d::reimport_skinning_model(&mut app.world, &self.project_root, renderer, &source)?;
        ui::invalidate_importer(self);
        self.sync_skinning_3d(app, None);
        app.tick_edit_only();
        Ok(())
    }
}

fn rebind(state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>, entity: Entity, path: &Path) {
    if let Err(error) = state.rebind_skinned_mesh_3d(app, renderer, entity, path, 0) { state.log("ERR", error); }
}

pub(crate) fn clip_names(app: &App, entity: Entity) -> Vec<String> {
    let mut names: Vec<String> = app.world.get::<AnimatorStateMachine>(entity).map(|sampler| sampler.clips.keys().cloned().collect()).unwrap_or_default();
    names.sort_unstable();
    names.insert(0, String::new());
    names
}

fn model_paths(state: &EditorState) -> impl Iterator<Item = &Path> {
    state.asset_index.iter().filter(|entry| !entry.is_dir && ui::is_model(&entry.path)).map(|entry| entry.path.as_path())
}

fn model_picker(anchor: &str) -> bool {
    matches!(anchor, "Slot_Skin3dModel" | "Btn_Skin3dRebind" | "SkinMenu_Rebind")
}

fn model_entry_id(relative: &str) -> String {
    format!("SkinModel_{}", me_base::AssetGuid::from_hash(relative.as_bytes()))
}

pub(crate) fn picker_row(id: &str) -> bool {
    matches!(id, "SkinMenu_Rebind" | "SkinMenu_Locate" | "SkinMenu_Inspect")
        || ["SkinModel_", "SkinClip_", "SkinPage_"].iter().any(|prefix| id.starts_with(prefix))
}

pub(crate) fn open_picker(state: &mut EditorState, entity: Entity, anchor: &str) {
    state.skin_ui.picker = Some((anchor.into(), entity, 0));
    state.open_menu = OpenMenu::Skin3dPicker;
}

pub(crate) fn picker_entries<'a>(state: &'a EditorState, app: &App, height: f32) -> Option<(&'a str, Vec<MenuEntry>)> {
    let (anchor, entity, start) = state.skin_ui.picker.as_ref()?;
    if state.open_menu != OpenMenu::Skin3dPicker || state.inspected_entity() != Some(*entity) || state.is_playing { return None; }
    let binding = app.world.get::<SkinnedMesh3D>(*entity)?;
    let mut entries = if anchor == "CompMenu_SkinnedMesh3D" {
        vec![item("SkinMenu_Rebind", None, "Rebind Model…", ""), item("SkinMenu_Locate", None, "Locate Model", ""), item("SkinMenu_Inspect", None, "Open Model Importer", "")]
    } else if model_picker(anchor) {
        // The asset index can refresh between rendering a row and activating it.
        model_paths(state).map(|path| {
            let relative = state.rel_path(path);
            item(model_entry_id(&relative), None, relative, "")
        }).collect()
    } else {
        let current = if anchor == "Pick_AnimStateMotion3D" { crate::animator_skin3d_ext::motion(state, app, *entity)? } else { &binding.clip_name };
        clip_names(app, *entity).iter().enumerate().map(|(i, name)| item_ex(format!("SkinClip_{i}"), None, ui::label_for_clip(name), "", true, name == current)).collect()
    };
    if entries.is_empty() { entries.push(item_ex("SkinNone", None, "No glTF models in Project", "", false, false)); }
    let visible = ((height - 60.0) / 25.0).floor().clamp(3.0, 14.0) as usize - 2;
    let start = (*start).min(entries.len().saturating_sub(1));
    let end = (start + visible).min(entries.len());
    let more = end < entries.len();
    let mut page: Vec<_> = entries.drain(start..end).collect();
    if start > 0 { page.insert(0, item(format!("SkinPage_{}", start.saturating_sub(visible)), None, "Previous page", "")); }
    if more { page.push(item(format!("SkinPage_{end}"), None, "Next page", "")); }
    Some((if anchor == "SkinMenu_Rebind" { "CompMenu_SkinnedMesh3D" } else { anchor }, page))
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App, mut renderer: Option<&mut SceneRenderer>) -> bool {
    if static_mesh::command(state, app, name, renderer.as_deref_mut()) { return true; }
    if ui::preview_command(state, name) || crate::animator_skin3d_ext::command(name, state) { return true; }
    match name {
        "Fold_SkinnedMesh3D" => { state.skin_ui.folded = !state.skin_ui.folded; return true; }
        "Btn_GlbReimport" | "Btn_GlbReimportFault" | "Btn_Skin3dReimport" => {
            if state.is_playing || state.is_paused {
                state.status_message = "Stop Play mode before reimporting a model".into();
                return true;
            }
            let path = if name == "Btn_Skin3dReimport" {
                state.inspected_entity().and_then(|entity| app.world.get::<SkinnedMesh3D>(entity)).map(|skin| state.absolute_scene_path(Path::new(&skin.model_path)))
            } else { ui::selected_model(state).map(Path::to_owned) };
            if let Some(path) = path {
                let Some(renderer) = renderer else {
                    state.log("WARN", "Model reimport needs a renderer");
                    return true;
                };
                match state.reimport_skinned_model_3d(app, renderer, &path) {
                    Ok(()) => state.log("INFO", format!("Reimported {}", state.rel_path(&path))),
                    Err(error) => state.log("ERR", format!("Model reimport failed: {error}")),
                }
            }
            return true;
        }
        "Btn_Skin3dOpenGraph" => {
            state.focus_panel = FocusPanel::Animator;
            state.open_dock_panel("animator", "Animator", &["scene_view", "timeline"]);
            return true;
        }
        _ => {}
    }
    if state.open_menu != OpenMenu::Skin3dPicker && picker_row(name) { return true; }
    // Inline buttons share the action, but a stale popup must never resolve
    // against a newly inspected object via the inline command route.
    if name.starts_with("SkinMenu_") && !state.skin_ui.picker.as_ref().is_some_and(|(anchor, target, _)|
        anchor == "CompMenu_SkinnedMesh3D" && state.inspected_entity() == Some(*target)
    ) { return true; }
    let name = match name {
        "SkinMenu_Locate" => "Btn_Skin3dLocate",
        "SkinMenu_Inspect" => "Btn_Skin3dInspect",
        _ => name,
    };
    if state.is_playing { return false; }
    let Some(entity) = state.inspected_entity() else { return false };
    let Some(skin) = app.world.get::<SkinnedMesh3D>(entity) else { return false };
    let mut binding = SerializedSkinnedMesh3D::from(skin);
    let label = match name {
        "Slot_Skin3dModel" | "Btn_Skin3dRebind" | "CompMenu_SkinnedMesh3D" | "Pick_Skin3dClip" | "Pick_AnimStateMotion3D" => {
            open_picker(state, entity, name);
            return true;
        }
        "SkinMenu_Rebind" => { open_picker(state, entity, "SkinMenu_Rebind"); return true; }
        "Btn_Skin3dLocate" | "Btn_Skin3dInspect" => {
            if !crate::inspector_panel::script_assets::locate(state, &binding.model_path) {
                state.log("WARN", format!("Cannot locate model '{}'", binding.model_path));
            } else if name == "Btn_Skin3dLocate" {
                state.focus_panel = FocusPanel::Inspector;
            } else {
                state.inspector_locked = false;
                state.locked_entity = None;
                state.insp_scroll = 0.0;
            }
            return true;
        }
        "Chk_Skin3dEnabled" => { binding.enabled = !binding.enabled; "Toggle Skinned Mesh 3D" }
        "Chk_Skin3dPlaying" => { binding.playing = !binding.playing; "Set Skin Playing" }
        "Chk_Skin3dLoop" => { binding.looping = !binding.looping; "Set Skin Loop Time" }
        "Btn_Skin3dSpeedReset" => { binding.speed = 1.0; "Set Skin Speed" }
        _ => {
            let Some((anchor, target, _)) = state.skin_ui.picker.clone().filter(|(_, target, _)| *target == entity) else { return false };
            if let Some(index) = name.strip_prefix("SkinPage_").and_then(|value| value.parse().ok()) {
                state.skin_ui.picker = Some((anchor, target, index));
                state.open_menu = OpenMenu::Skin3dPicker;
                return true;
            }
            if name.starts_with("SkinModel_") {
                if model_picker(&anchor) {
                    let selected = model_paths(state)
                        .find(|path| model_entry_id(&state.rel_path(path)) == name)
                        .map(Path::to_owned);
                    if let Some(path) = selected {
                        rebind(state, app, renderer, entity, &path);
                    }
                }
                state.skin_ui.picker = None;
                return true;
            }
            let Some(index) = name.strip_prefix("SkinClip_").and_then(|value| value.parse::<usize>().ok()) else { return false };
            let Some(clip) = clip_names(app, entity).into_iter().nth(index) else { return true };
            state.skin_ui.picker = None;
            if anchor == "Pick_AnimStateMotion3D" { crate::animator_skin3d_ext::set_motion(state, app, entity, clip); return true; }
            binding.clip_name = clip;
            binding.initial_time = 0.0;
            "Set Skin Clip"
        }
    };
    if let Err(error) = state.edit_skinned_mesh_3d(app, renderer, entity, binding, label) { state.log("ERR", error); }
    true
}

pub(crate) fn edit_slider(state: &mut EditorState, app: &mut App, name: &str, fraction: f32) -> bool {
    if name == "Slider_GlbPrevTime" { ui::preview_scrub(state, fraction); return true; }
    let time = name == "Slider_Skin3dTime";
    if !time && name != "Slider_Skin3dSpeed" { return false; }
    if state.is_playing || !fraction.is_finite() { return true; }
    let Some(entity) = state.inspected_entity() else { return true };
    if state.skin_ui.draft.is_some_and(|(target, field, _)| target != entity || field != time)
        || app.world.get::<SkinnedMesh3D>(entity).is_none() { return true; }
    let fraction = fraction.clamp(0.0, 1.0);
    let value = if time {
        let duration = app.world.get::<AnimatorStateMachine>(entity).and_then(|animator| animator.clips.get(&animator.current_state)).map_or(0.0, |clip| clip.duration);
        if duration <= 0.0 { return true; }
        fraction * duration
    } else { -4.0 + 8.0 * fraction };
    if state.skin_ui.draft == Some((entity, time, value)) { return true; }
    if time { sample_scrub(app, entity, value); }
    state.skin_ui.draft = Some((entity, time, value));
    true
}

fn sample_scrub(app: &mut App, entity: Entity, time: f32) {
    let mut query = app.world.query::<(&Skeleton, &mut SkinMatrices, &mut AnimatorStateMachine)>();
    if let Ok((skeleton, mut palette, mut animator)) = query.get_mut(&mut app.world, entity) {
        animator.seek(time);
        animator.sample_skin(skeleton, &mut palette);
        app.tick_edit_only();
    }
}

pub(crate) fn finish_slider(state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>, commit: bool) -> bool {
    let Some((entity, time, value)) = state.skin_ui.draft.take() else { return false };
    let Some(skin) = app.world.get::<SkinnedMesh3D>(entity) else { return true };
    let mut binding = SerializedSkinnedMesh3D::from(skin);
    if commit && !state.is_playing && state.inspected_entity() == Some(entity) {
        let label = if time { binding.initial_time = value; "Scrub Skin Initial Time" } else { binding.speed = value; "Set Skin Speed" };
        if let Err(error) = state.edit_skinned_mesh_3d(app, renderer, entity, binding, label) { state.log("ERR", error); }
    } else if time && !state.is_playing { sample_scrub(app, entity, binding.initial_time); }
    true
}

pub(crate) fn hover_status(state: &EditorState, app: &App) -> Option<String> {
    if state.hovered != "Slot_Skin3dModel" { return None; }
    let skin = app.world.get::<SkinnedMesh3D>(state.inspected_entity()?)?;
    Some(format!("{} · GUID {}", skin.model_path, skin.model_guid.map_or_else(|| "—".into(), |guid| guid.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_anim::{AnimatorController, SkinMatrices};
    use me_asset::{CookedMesh, gltf_skin::{CookedAnimChannel, CookedAnimClip, CookedAnimInterpolation, CookedGltfModel, CookedJoint, CookedJointPose, CookedJointTrack, CookedSkin}};
    use me_base::Mat4;
    use me_render::MeshRenderer;
    use me_scene::{TransactionLog, scene_record_id};
    use std::sync::Arc;

    #[test]
    fn skinning_3d_play_pause_step_stop_restores_editor_authoring() {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        std::fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let project = stage.path();
        let assets = project.join("assets");
        std::fs::create_dir(&assets).unwrap();
        let file = assets.join("Arm.gltf");
        std::fs::write(&file, "{}").unwrap();
        let source = ModelSource::from_file(project, &file).unwrap();
        let joint = CookedJoint { name: "Root".into(), parent: None, inverse_bind_matrix: Mat4::IDENTITY.to_cols_array_2d(),
            rest_pose: CookedJointPose { translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] } };
        let track = CookedJointTrack { translation: Some(CookedAnimChannel { times: vec![0.0, 1.0], values: vec![[0.0; 3], [1.0, 0.0, 0.0]],
            interpolation: CookedAnimInterpolation::Linear }), ..Default::default() };
        let clip = CookedAnimClip { name: "Move".into(), duration: 1.0, tracks: vec![track], source_animation_index: 0, cubic_spline_downgraded: false };
        let model = CookedGltfModel {
            material: Default::default(),
            mesh: CookedMesh { vertices: Vec::new(), indices: Vec::new(), aabb_min: [0.0; 3], aabb_max: [0.0; 3], sphere_center: [0.0; 3], sphere_radius: 0.0 },
            skin: Some(Ok(CookedSkin { vertices: Vec::new(), joints: vec![joint], clips: vec![clip] })), warnings: Vec::new(),
        };
        let mut app = crate::build_editor_app(true);
        let mut edit = EditorState::default();
        edit.project_root = project.to_owned();
        edit.assets_root = assets.clone();
        edit.current_dir = assets;
        let mut binding = skinning_3d::imported_skin_binding(&source, 0, &model).unwrap();
        binding.initial_time = 0.25;
        skinning_3d::stage_gltf_import(&mut app.world, project, &source, 0, Arc::new(model));
        let ops = vec![SceneOp::SpawnGltfModel { name: "Arm".into(), mesh: MeshRenderer::default(), skin: Some(Box::new(binding.clone())), parent: None, triangle_count: 0, translation: [0.0; 3] }];
        let entity = edit.commit_tx(&mut app, TransactionBatch { label: "Import".into(), ops }).unwrap()[0];
        let mut controller = AnimatorController::default();
        controller.states[0].motion = "Move".into();
        controller.current_state.clone_from(&controller.default_state);
        let controller_name = controller.controller_name.clone();
        app.world.entity_mut(entity).insert(controller);
        edit.select_entity(Some(entity), &app);
        edit.scene_dirty = false;
        let id = scene_record_id(&app.world, entity).unwrap();
        let palette = |app: &App, entity| app.world.get::<SkinMatrices>(entity).unwrap().palette[0].cols[3][0];

        edit.enter_play_mode(&mut app);
        assert_eq!(palette(&app, entity), 0.25);
        edit.toggle_pause();
        app.tick_edit_only();
        assert_eq!(palette(&app, entity), 0.25);
        edit.step_play_frame(&mut app);
        assert!((palette(&app, entity) - (0.25 + 1.0 / 60.0)).abs() < 1e-6);
        app.world.get_mut::<AnimatorController>(entity).unwrap().controller_name = "Runtime".into();
        edit.exit_play_mode(&mut app);

        let selected = edit.selected.unwrap();
        assert_eq!(scene_record_id(&app.world, selected), Some(id));
        assert_eq!(palette(&app, selected), 0.25);
        assert_eq!(SerializedSkinnedMesh3D::from(app.world.get::<SkinnedMesh3D>(selected).unwrap()), binding);
        assert_eq!(app.world.get::<AnimatorController>(selected).unwrap().controller_name, controller_name);
        assert!(!edit.scene_dirty);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
        assert_eq!(edit.undo(&mut app).as_deref(), Some("Import"));
        assert!(app.world.get_entity(selected).is_err());
    }
}
