//! Render texture authoring and transaction entry points.

use crate::{canvas_ops::edit_components, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, RenderTextureAsset, RenderTextureAssetIndex, RenderTextureRef, SpriteFilterMode};
use me_ecs::Entity;
use me_scene::{CameraTargetTexture, UiImage, transaction::CanvasComponentEdit as Edit};
use std::{path::{Path, PathBuf}, io::Write};

mod picker;
pub(crate) use picker::{attach, click, dismiss, is_open, key, scroll, text, SEARCH};

pub(crate) const CAMERA_MENU_MAIN_DISPLAY: &str = "CompCtx_CameraMainDisplay";
pub(crate) const CAMERA: &str = "CamTargetTexPickBtn";
pub(crate) const IMAGE: &str = "UiImgRtPickBtn";
const FIELDS: [&str; 3] = ["RtName", "RtWidth", "RtHeight"];
pub(crate) const PLAY_NOTICE: &str = "Read-only while playing";

#[derive(Default)]
pub(crate) struct Authoring {
    pub index: RenderTextureAssetIndex,
    pub draft: Option<Draft>,
    picker: Option<picker::Picker>,
    pub hover: Option<(&'static str, bool)>,
    pub one_to_one: bool,
    pub preview_zoom: f32,
    pub camera_preview: bool,
}

pub(crate) struct Draft {
    pub path: PathBuf,
    pub applied: RenderTextureAsset,
    pub fields: [String; 3],
    pub filter: SpriteFilterMode,
    pub depth: bool,
}

impl Draft {
    fn new(path: PathBuf, applied: RenderTextureAsset) -> Self {
        Self { path, fields: [applied.name.clone(), applied.width.to_string(), applied.height.to_string()], filter: applied.filter_mode, depth: applied.has_depth, applied }
    }

    pub fn candidate(&self, state: &EditorState) -> (RenderTextureAsset, Option<String>, bool) {
        let [name, width, height] = [&self.fields[0], &self.fields[1], &self.fields[2]];
        let mut values = [name.as_str(), width.as_str(), height.as_str()];
        if state.focused_input == FocusedInput::InspectorCanvas && let Some(i) = field_index(state.numeric_field.as_deref().unwrap_or("")) {
            values[i] = &state.numeric_draft;
        }
        let [name, width, height] = values;
        let (w, h) = (width.trim().parse::<u32>().unwrap_or(0), height.trim().parse::<u32>().unwrap_or(0));
        let asset = RenderTextureAsset { name: name.trim().into(), width: w, height: h, filter_mode: self.filter, has_depth: self.depth, ..self.applied.clone() };
        let bad_size = ![w, h].into_iter().all(|n| (1..=me_asset::render_texture::MAX_RENDER_TEXTURE_DIM).contains(&n));
        let index = &state.render_texture.index;
        let name_error = if asset.name.is_empty() || asset.name.len() > me_asset::render_texture::MAX_RENDER_TEXTURE_NAME_LEN || asset.name.chars().any(char::is_control) {
            Some("Name must contain 1–128 bytes and no control characters.".into())
        } else if index.name_in_use(&asset.name, Some(&state.rel_path(&self.path))) {
            Some(format!("Duplicate RenderTexture name '{}'", asset.name))
        } else { None };
        (asset, name_error, bad_size)
    }
}

pub(crate) fn is_asset(path: &Path) -> bool { path.to_str().is_some_and(|path| path.ends_with(me_asset::render_texture::RENDER_TEXTURE_SUFFIX)) }

pub(crate) fn refresh(state: &mut EditorState) {
    state.render_texture.index = RenderTextureAssetIndex::scan(&state.project_root).unwrap_or_default();
}

pub(crate) fn inspect(state: &mut EditorState, path: &Path) {
    if state.selected_asset.as_deref() == Some(path) && state.render_texture.draft.as_ref().is_some_and(|d| d.path == path) { return; }
    state.render_texture.draft = is_asset(path).then(|| load(path).ok()).flatten().map(|descriptor| Draft::new(path.into(), descriptor));
    if is_asset(path) { state.insp_scroll = 0.0; }
}

fn load(path: &Path) -> Result<RenderTextureAsset, Box<dyn std::error::Error>> {
    Ok(ron::from_str(&std::fs::read_to_string(path)?)?)
}

fn bytes(asset: &RenderTextureAsset) -> Result<String, ron::Error> {
    ron::ser::to_string_pretty(asset, ron::ser::PrettyConfig::default())
}

fn create(state: &mut EditorState) -> Result<(), Box<dyn std::error::Error>> {
    refresh(state);
    let dir = if state.current_dir.starts_with(&state.assets_root) && state.current_dir.is_dir() { &state.current_dir } else { &state.assets_root };
    let canonical = dir.canonicalize()?;
    if !canonical.starts_with(state.assets_root.canonicalize()?) || !canonical.starts_with(state.project_root.canonicalize()?) {
        return Err("Render Texture must be created inside the current project's assets directory".into());
    }
    let (path, asset) = (0..).map(|i| {
        let name = if i == 0 { "New Render Texture".into() } else { format!("New Render Texture {i}") };
        let path = dir.join(format!("{name}{}", me_asset::render_texture::RENDER_TEXTURE_SUFFIX));
        (path, RenderTextureAsset { name, ..Default::default() })
    }).find(|(p, a)| !p.exists() && !AssetMeta::sidecar_path(p).exists() && !state.render_texture.index.name_in_use(&a.name, None)).unwrap();
    let meta = AssetMeta::for_path(&state.rel_path(&path), ImporterKind::RenderTexture);
    let descriptor = bytes(&asset)?;
    let sidecar_bytes = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default())?;
    let sidecar = AssetMeta::sidecar_path(&path);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&sidecar)?;
    let result = file.write_all(sidecar_bytes.as_bytes()).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| crate::scene_document::atomic_write(&path, descriptor.as_bytes()));
    if let Err(error) = result { std::fs::remove_file(sidecar)?; return Err(error.into()); }
    state.refresh_assets();
    crate::control_actions::inspect_asset(state, path);
    state.focus_panel = FocusPanel::Project;
    Ok(())
}

fn field_index(field: &str) -> Option<usize> { FIELDS.iter().position(|&id| id == field) }

fn current_draft(state: &EditorState) -> Option<&Draft> {
    state.render_texture.draft.as_ref().filter(|d| state.selected_asset.as_ref() == Some(&d.path))
}

pub(crate) fn commit_field(state: &mut EditorState, field: &str) -> bool {
    let Some(i) = field_index(field) else { return false; };
    if !state.is_playing && current_draft(state).is_some() {
        state.render_texture.draft.as_mut().unwrap().fields[i].clone_from(&state.numeric_draft);
    }
    true
}

fn apply(state: &mut EditorState) -> Result<(), Box<dyn std::error::Error>> {
    refresh(state);
    let Some(draft) = current_draft(state) else { return Ok(()); };
    let (asset, name_error, bad_size) = draft.candidate(state);
    if name_error.is_some() || bad_size || asset == draft.applied { return Ok(()); }
    asset.validate()?;
    if load(&draft.path)? != draft.applied { return Err("Render Texture changed on disk. Revert to reload the current file.".into()); }
    let path = draft.path.clone();
    crate::scene_document::atomic_write(&path, bytes(&asset)?.as_bytes())?;
    state.render_texture.draft = Some(Draft::new(path, asset));
    state.refresh_assets();
    Ok(())
}

pub(crate) fn edit_allowed(state: &EditorState, entity: Entity) -> bool {
    !state.is_playing && state.script_debug.paused.is_none() && !state.locked_entities.contains(&entity.to_bits())
}

fn write_binding(state: &mut EditorState, app: &mut App, entity: Entity, picker: &str, reference: RenderTextureRef, main: bool) {
    if !edit_allowed(state, entity) { return; }
    let (edit, label) = match picker {
        CAMERA if app.world.get::<me_render::Camera3D>(entity).is_some() => {
            let mut target = CameraTargetTexture::default();
            target.set_target(reference);
            let label = if main { "Switch Camera to Main Display" } else if target.target().is_unbound() { "Unbind Camera Target Texture" } else { "Bind Camera Target Texture" };
            (Edit::CameraTargetTexture((!main).then_some(target)), label)
        }
        IMAGE if app.world.get::<UiImage>(entity).is_some() => {
            let label = if reference.is_unbound() { "Clear UI Image Render Texture" } else { "Set UI Image Render Texture" };
            (Edit::ImageRenderTexture(reference), label)
        }
        _ => return,
    };
    edit_components(state, app, entity, label, [edit]);
}

fn binding(app: &App, entity: Entity, picker: &str) -> Option<RenderTextureRef> {
    if picker == CAMERA { app.world.get::<CameraTargetTexture>(entity).map(CameraTargetTexture::target) }
    else { app.world.get::<UiImage>(entity).map(UiImage::render_texture) }
}

pub(crate) fn target_available(tree: &me_ui::UiTree) -> bool {
    tree.iter().any(|(_, node)| matches!(node.name.as_str(), CAMERA | IMAGE))
}

pub(crate) fn target_at(tree: &me_ui::UiTree, point: [f32; 2]) -> Option<&'static str> {
    let hit = crate::controls_ctx::hover_name(tree, point[0], point[1]);
    [CAMERA, IMAGE].into_iter().find(|id| hit == *id)
}

fn drop_reference(state: &EditorState, path: &Path) -> Option<RenderTextureRef> {
    if !is_asset(path) { return None; }
    state.render_texture.index.resolve(None, &state.rel_path(path)).ok().flatten().map(|asset| asset.reference())
}

pub(crate) fn drop_asset(state: &mut EditorState, app: &mut App, tree: &me_ui::UiTree, at: [f32; 2], path: &Path) -> bool {
    state.render_texture.hover = None;
    let Some(id) = target_at(tree, at) else { return false; };
    drop_on(state, app, id, path);
    true
}

pub(crate) fn drop_on(state: &mut EditorState, app: &mut App, id: &str, path: &Path) -> bool {
    let Some(entity) = state.inspected_entity().filter(|&entity| edit_allowed(state, entity)) else { return false; };
    refresh(state);
    let Some(reference) = drop_reference(state, path) else { return false; };
    write_binding(state, app, entity, id, reference, false);
    true
}

pub(crate) fn drag_hover(state: &mut EditorState, tree: Option<&me_ui::UiTree>, at: [f32; 2], path: Option<&Path>) {
    let editable = state.inspected_entity().is_some_and(|entity| edit_allowed(state, entity));
    state.render_texture.hover = tree.zip(path).and_then(|(tree, path)| target_at(tree, at).map(|id| (id, editable && drop_reference(state, path).is_some())));
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    // The popup entry is owner-checked by the dispatcher before sharing the inline action.
    let id = if id == CAMERA_MENU_MAIN_DISPLAY { "CamRemoveTargetCompBtn" } else { id };
    if picker::command(id, state, app) { return true; }
    if let Some(field) = id.strip_prefix("CanvasEdit_") && let Some(i) = field_index(field) {
        if !state.is_playing && let Some(value) = current_draft(state).map(|draft| draft.fields[i].clone()) {
            state.focused_input = FocusedInput::InspectorCanvas;
            state.numeric_field = Some(field.into());
            state.numeric_draft = value;
            state.canvas_replace_draft = true;
        }
        return true;
    }
    if id == "AssetCreate_RenderTexture" {
        if !state.is_playing && let Err(error) = create(state) { state.log("ERROR", error.to_string()); }
        return true;
    }
    if matches!(id, "RtApplyBtn" | "RtRevertBtn" | "RtDepthToggle" | "RtFilterPickBtn") || id.starts_with("RtPreset_") {
        if state.is_playing { return true; }
        if state.focused_input == FocusedInput::InspectorCanvas { crate::inspector_2d_actions::commit_field(state, app); }
        if id == "RtApplyBtn" {
            if let Err(error) = apply(state) { state.log("ERROR", error.to_string()); }
        } else if current_draft(state).is_some() {
            let draft = state.render_texture.draft.as_mut().unwrap();
            match id {
                "RtRevertBtn" => {
                    if let Ok(applied) = load(&draft.path) { *draft = Draft::new(draft.path.clone(), applied); }
                }
                "RtDepthToggle" => draft.depth = !draft.depth,
                "RtFilterPickBtn" => draft.filter = if draft.filter == SpriteFilterMode::Linear { SpriteFilterMode::Nearest } else { SpriteFilterMode::Linear },
                _ => if let Some(value @ ("128" | "256" | "512" | "1024" | "2048")) = id.strip_prefix("RtPreset_") {
                    draft.fields[1] = value.into(); draft.fields[2] = value.into();
                },
            }
        }
        return true;
    }
    match id {
        "RtPreviewFitBtn" | "RtPreviewOneToOneBtn" => { state.render_texture.one_to_one = id == "RtPreviewOneToOneBtn"; state.render_texture.preview_zoom = 1.0; }
        "Fold_CamRtPreview" => state.render_texture.camera_preview = !state.render_texture.camera_preview,
        CAMERA | IMAGE | "CamRtRebindBtn" | "UiImgRtRebindBtn" => {
            if let Some(e) = state.inspected_entity().filter(|&e| edit_allowed(state, e)) {
                picker::open(state, e, if matches!(id, CAMERA | "CamRtRebindBtn") { CAMERA } else { IMAGE });
            }
        }
        "CamUnbindRtRefBtn" | "CamRemoveTargetCompBtn" | "UiImgClearRtBtn" => {
            if let Some(e) = state.inspected_entity() {
                write_binding(state, app, e, if id == "UiImgClearRtBtn" { IMAGE } else { CAMERA }, RenderTextureRef::default(), id == "CamRemoveTargetCompBtn");
            }
        }
        "CamPingRtBtn" | "UiImgPingRtBtn" => {
            if let Some(asset) = state.inspected_entity().and_then(|e| binding(app, e, if id == "CamPingRtBtn" { CAMERA } else { IMAGE }))
                .and_then(|r| state.render_texture.index.resolve_ref(&r).ok().flatten()) {
                let path = state.project_root.join(&asset.path);
                if let Some(parent) = path.parent() { state.open_folder(parent.into()); }
                crate::control_actions::inspect_asset(state, path);
                state.focus_panel = FocusPanel::Project;
            }
        }
        "CamSelectWinnerBtn" | "UiImgLocateProducerBtn" => {
            if let Some(e) = state.inspected_entity()
                && let Some(producer) = crate::render_texture_ui::producer(app, state, e, id == "CamSelectWinnerBtn") {
                crate::canvas_binding_ui::select_in_hierarchy(state, app, producer);
            }
        }
        _ => return false,
    }
    true
}
