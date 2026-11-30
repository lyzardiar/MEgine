//! Sprite metadata editing and texture preview in the Project asset Inspector.

use crate::kit;
use crate::sprite_slice_layout::{INSPECTOR_FORM, button, message, property_checkbox, property_field, property_picker, scale_ui, scroll_content};
use crate::menu_engine::{MenuEntry, item};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode, SpriteImportSettings, SpriteMode};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::{Path, PathBuf};

const TYPES: &[&str] = &["Sprite (2D and UI)", "Default (3D BC7)", "Normal Map (BC5)"];
const FILTERS: &[&str] = &["Linear", "Nearest"];
const PIVOTS: &[&str] = &["Bottom Left", "Bottom Center", "Bottom Right", "Middle Left", "Center", "Middle Right", "Top Left", "Top Center", "Top Right"];
pub(crate) const VIEW_ID: u32 = 3;
pub(crate) const EDITOR_VIEW_ID: u32 = 4;

pub(crate) struct SpriteImportDraft {
    path: PathBuf,
    importer: ImporterKind,
    pub(crate) settings: SpriteImportSettings,
    pub(crate) source_size: [u32; 2],
    pub(crate) selected_slice: u32,
    pub(crate) grid: Option<[u32; 2]>,
    pub(crate) show_border: bool,
    pub(crate) editor_view: SpritePreview,
    pub(crate) inspector_view: SpritePreview,
    pub(crate) property_scroll: f32,
    pub(crate) property_scroll_max: std::cell::Cell<f32>,
    pub(crate) list_scroll: f32,
    pub(crate) list_scroll_max: std::cell::Cell<f32>,
    pub(crate) search: String,
    pub(crate) create_rect: bool,
    pub(crate) error: Option<String>,
    pub(crate) confirm_removed: bool,
    pub(crate) undo: Vec<SpriteImportSettings>,
    pub(crate) redo: Vec<SpriteImportSettings>,
    original_settings: SpriteImportSettings,
    original_importer: ImporterKind,
    original_meta: Option<Vec<u8>>,
    invalid_fields: std::collections::BTreeMap<(u32, String), String>,
    source_modified: Option<std::time::SystemTime>,
}

impl SpriteImportDraft {
    pub(crate) fn load(path: &Path) -> Self {
        let meta = crate::canvas_preview::asset_meta(path);
        let importer = meta.as_ref().map_or(ImporterKind::Sprite, |m| match m.importer {
            ImporterKind::TextureColor | ImporterKind::TextureNormal => m.importer,
            _ => ImporterKind::Sprite,
        });
        let settings = meta.map_or_else(SpriteImportSettings::default, |m| m.sprite);
        let source_size = image::image_dimensions(path).map_or([0, 0], |(w, h)| [w, h]);
        let selected_slice = settings.slices.first().map_or(0, |slice| slice.id);
        Self {
            path: path.to_owned(), importer, original_importer: importer, original_settings: settings.clone(), settings, selected_slice, source_size, grid: None, show_border: true,
            editor_view: SpritePreview::default(), inspector_view: SpritePreview::default(), property_scroll: 0.0,
            property_scroll_max: Default::default(), list_scroll: 0.0, list_scroll_max: Default::default(),
            search: String::new(), invalid_fields: Default::default(), create_rect: false, error: None, confirm_removed: false, undo: Vec::new(), redo: Vec::new(),
            original_meta: std::fs::read(AssetMeta::sidecar_path(path)).ok(), source_modified: source_modified(path),
        }
    }

    pub(crate) fn path(&self) -> &Path { &self.path }

    pub(crate) fn dirty(&self) -> bool {
        self.importer != self.original_importer || self.settings != self.original_settings || self.invalid_fields.keys().any(|(_, field)| !field.starts_with("SliceCell"))
    }

    pub(crate) fn validation(&self) -> Option<String> {
        if self.source_size.contains(&0) { return Some(format!("Source image is unavailable: {}", self.path.display())); }
        if let Some(((slice, field), value)) = self.invalid_fields.iter().find(|((_, field), _)| !field.starts_with("SliceCell")) {
            let owner = if *slice == 0 { String::new() } else { format!("Slice #{slice} · ") };
            return Some(format!("{owner}Enter a valid value for {} (received {value:?}).", crate::sprite_slice_layout::field_label(field)));
        }
        (self.importer == ImporterKind::Sprite).then(|| self.settings.validate(self.source_size).err()).flatten().map(|error| error.to_string())
    }

    fn field_key(&self, field: &str) -> (u32, String) {
        (if field.starts_with("Slice") && !field.starts_with("SliceCell") { self.selected_slice } else { 0 }, field.to_owned())
    }

    pub(super) fn field_error(&self, field: &str) -> Option<&str> { self.invalid_fields.get(&self.field_key(field)).map(String::as_str) }

    pub(super) fn set_field_error(&mut self, field: &str, value: Option<&str>) {
        let key = self.field_key(field);
        if let Some(text) = value { self.invalid_fields.insert(key, text.to_owned()); }
        else { self.invalid_fields.remove(&key); }
    }

    pub(super) fn drop_removed_errors(&mut self) {
        self.invalid_fields.retain(|(slice, _), _| *slice == 0 || self.settings.slices.iter().any(|item| item.id == *slice));
    }

    pub(crate) fn preview(&self, editor: bool) -> SpritePreview {
        if editor { self.editor_view } else { self.inspector_view }
    }

    pub(crate) fn preview_mut(&mut self, editor: bool) -> &mut SpritePreview {
        if editor { &mut self.editor_view } else { &mut self.inspector_view }
    }

    pub(crate) fn checkpoint(&mut self) {
        self.undo.push(self.settings.clone());
        self.redo.clear();
        self.error = None;
        self.confirm_removed = false;
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SpritePreview {
    pub(crate) zoom: Option<f32>,
    pub(crate) pan: [f32; 2],
}

fn source_modified(path: &Path) -> Option<std::time::SystemTime> { std::fs::metadata(path).and_then(|meta| meta.modified()).ok() }

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, width: f32, height: f32) -> UiNodeId {
    let fallback;
    let draft = if let Some(draft) = state.sprite_import.as_ref().filter(|draft| draft.path == path) { draft }
    else { fallback = SpriteImportDraft::load(path); &fallback };
    let dpi = state.sprite_dpi.get();
    let (w, h) = (width / dpi, height / dpi);
    let stacked = w < 260.0;
    let root = tree.spawn("SpriteImporter", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), gap: 0.0, clip_children: true, fill_color: pk::SIDE, ..Default::default() });
    let header = kit::row(tree, "SpriteImporterHeader", 28.0, 6.0, [8.0; 2]);
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let title = kit::text_grow(tree, "SpriteImporterName", &filename, 13.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(header, title);
    tree.add_child(root, header);
    let settings = &draft.settings;
    let [px, py] = draft.source_size;
    let format = if settings.srgb { "sRGB" } else { "Linear" };
    let banner = kit::row(tree, "SpriteImporterDimensionsRow", 22.0, 0.0, [8.0; 2]);
    let detail = kit::text_grow(tree, "SpriteImporterDimensions", &format!("{px} × {py} px · {format}"), 11.0, pk::MUTED, FontKind::Sans);
    tree.add_child(banner, detail);
    tree.add_child(root, banner);

    let show_editor = draft.importer == ImporterKind::Sprite;
    let action_height = if stacked && show_editor { 56.0 } else { 28.0 };
    let preview_h = ((h - 50.0 - action_height - 28.0) * 0.38).clamp(0.0, 180.0);
    let preview_tools = if preview_h >= 32.0 { 28.0 } else { 0.0 };
    let form_h = (h - 50.0 - action_height - preview_tools - if preview_tools > 0.0 { preview_h } else { 0.0 }).max(0.0);
    let body = scroll_content(tree, root, INSPECTOR_FORM, w, form_h, 0.0);
    tree.set_style(body, UiStyle { pad: Some([8.0, 0.0, 8.0, 0.0]), ..tree.get(body).unwrap().style });
    let error = draft.validation().or_else(|| draft.error.clone());
    let mut content_h = error.as_ref().map_or(0.0, |error| message(tree, body, "SpriteImportValidation", error, w - 16.0, pk::WARN));
    let type_name = match draft.importer { ImporterKind::TextureColor => TYPES[1], ImporterKind::TextureNormal => TYPES[2], _ => TYPES[0] };
    content_h += property_picker(tree, state, body, "SpriteTexTypePickBtn", "Texture Type", type_name, stacked);
    if show_editor {
        content_h += property_picker(tree, state, body, "SpriteModePickBtn", "Sprite Mode", if settings.mode == SpriteMode::Multiple { "Multiple" } else { "Single" }, stacked);
    }
    content_h += property_field(tree, state, body, "ImportPpu", "Pixels Per Unit", &settings.pixels_per_unit.to_string(), stacked);
    content_h += property_picker(tree, state, body, "SpriteFilterPickBtn", "Filter Mode", FILTERS[usize::from(settings.filter_mode == SpriteFilterMode::Nearest)], stacked);
    let pivot_name = (0..9).find(|i| settings.pivot == pivot(*i)).map_or("Custom", |i| PIVOTS[i]);
    content_h += property_picker(tree, state, body, "SpritePivotPickBtn", "Pivot", pivot_name, stacked);
    for (id, label, value) in [("ImportPivotX", "Pivot X", settings.pivot[0]), ("ImportPivotY", "Pivot Y", settings.pivot[1])] {
        content_h += property_field(tree, state, body, id, label, &value.to_string(), stacked);
    }
    content_h += property_checkbox(tree, state, body, "SpriteSrgbToggle", "sRGB Color", settings.srgb);
    let limit = (content_h - form_h).max(0.0);
    state.sprite_import_scroll_max.set(limit);
    tree.set_style(body, UiStyle { absolute_pos: Some([0.0, -state.sprite_import_scroll.clamp(0.0, limit)]), ..tree.get(body).unwrap().style });

    let actions = kit::row(tree, "SpriteImporterActions", 28.0, 4.0, [8.0; 2]);
    button(tree, state, actions, "SpriteImportRevertBtn", "Revert", true);
    button(tree, state, actions, "SpriteImportApplyBtn", "Apply", draft.validation().is_none());
    tree.add_child(root, actions);
    if show_editor {
        let row = if stacked {
            let row = kit::row(tree, "SpriteEditorOpenRow", 28.0, 4.0, [8.0; 2]);
            tree.add_child(root, row);
            row
        } else { actions };
        button(tree, state, row, "SpriteEditorOpenBtn", "Sprite Editor…", true);
    }
    if preview_tools > 0.0 {
        let toolbar = kit::row(tree, "SpritePreviewToolbar", 28.0, 4.0, [8.0; 2]);
        button(tree, state, toolbar, "SpriteImportFitBtn", "Fit", true);
        button(tree, state, toolbar, "SpriteImportOneToOneBtn", "1:1", true);
        tree.add_child(root, toolbar);
        let preview = tree.spawn("SpritePreviewBox", WidgetKind::ViewportSlot { view_id: VIEW_ID, title: "Sprite Preview".into() }, UiStyle { width: Some(w), height: Some(preview_h), fill_color: pk::INPUT, flex_shrink: 0.0, clip_children: true, ..Default::default() });
        tree.add_child(root, preview);
    }
    scale_ui(tree, root, dpi);
    root
}

fn pivot(index: usize) -> [f32; 2] { [(index % 3) as f32 * 0.5, (index / 3) as f32 * 0.5] }

pub(crate) fn draft_settings(state: &EditorState, path: &Path) -> SpriteImportSettings {
    state.sprite_import.as_ref().filter(|draft| draft.path == path).map_or_else(|| SpriteImportDraft::load(path).settings, |draft| draft.settings.clone())
}

/// View size and return value are logical pixels. Physical texture, input and
/// guide positions all derive from this same rectangle.
pub(crate) fn preview_image_rect(state: &EditorState, path: &Path, source: [u32; 2], view: [f32; 2], editor: bool) -> [f32; 4] {
    let dpi = state.sprite_dpi.get();
    let source = source.map(|side| side.max(1) as f32);
    let fit = ((view[0] - 20.0).max(1.0) / source[0]).min((view[1] - 20.0).max(1.0) / source[1]);
    let preview = state.sprite_import.as_ref().filter(|draft| draft.path == path).map_or(SpritePreview::default(), |draft| draft.preview(editor));
    let scale = preview.zoom.map_or(fit, |physical| physical / dpi);
    let [w, h] = source.map(|side| side * scale);
    let mut offset = [(view[0] - w) * 0.5 + preview.pan[0], (view[1] - h) * 0.5 + preview.pan[1]];
    if preview.zoom == Some(1.0) { offset = offset.map(|v| (v * dpi).round() / dpi); }
    [offset[0], offset[1], w, h]
}

pub(crate) fn physical_image_rect(state: &EditorState, path: &Path, source: [u32; 2], view: [f32; 2], editor: bool) -> [f32; 4] {
    let dpi = state.sprite_dpi.get();
    preview_image_rect(state, path, source, view.map(|v| v / dpi), editor).map(|v| v * dpi)
}

pub(crate) fn zoom_preview(state: &mut EditorState, view: me_ui::UiRect, pos: [f32; 2], lines: f32, editor: bool) {
    let dpi = state.sprite_dpi.get();
    let Some(path) = preview_path(state, editor).map(Path::to_owned) else { return };
    let source = draft_mut(state, &path).source_size;
    if source.contains(&0) { return; }
    let [x, y, w, h] = physical_image_rect(state, &path, source, [view.width, view.height], editor);
    let old = w / source[0] as f32;
    let next = (old * (lines * 0.13).exp()).clamp(0.02, 96.0);
    let preview = draft_mut(state, &path).preview_mut(editor);
    let cursor = [pos[0] - view.x, pos[1] - view.y];
    let center = [view.width * 0.5, view.height * 0.5];
    for (i, (offset, size)) in [(x, w), (y, h)].into_iter().enumerate() {
        preview.pan[i] = (cursor[i] + (offset + size * 0.5 - cursor[i]) * (next / old) - center[i]) / dpi;
    }
    preview.zoom = Some(next);
}

pub(crate) fn inspector_has_sprite(state: &EditorState) -> bool {
    !state.inspector_locked && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets | FocusPanel::SpriteEditor | FocusPanel::SpriteImporter)
        && preview_path(state, false).is_some()
}

pub(super) fn preview_path(state: &EditorState, editor: bool) -> Option<&Path> {
    if editor { state.sprite_import.as_ref().map(|draft| draft.path()) }
    else { state.selected_asset.as_deref().filter(|path| crate::canvas_ops::image_asset(path)) }
}

pub(crate) fn picker_entries(id: &str) -> Option<Vec<MenuEntry>> {
    let values: &[&str] = match id { "SpriteTexTypePickBtn" => TYPES, "SpriteFilterPickBtn" => FILTERS, "SpritePivotPickBtn" => PIVOTS, "SpriteModePickBtn" => &["Single", "Multiple"], _ => return None };
    Some(values.iter().enumerate().map(|(i, value)| item(format!("SpriteImportPick_{id}_{i}"), None, *value, "")).collect())
}

pub(crate) use crate::sprite_slice_editor::build as build_editor;

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if crate::sprite_slice_editor::handle_command(name, state, app) { return true; }
    if !name.starts_with("SpriteImport") && !name.starts_with("SpriteTexType") && !name.starts_with("SpriteMode")
        && !name.starts_with("SpriteFilter") && !name.starts_with("SpritePivot") && !name.starts_with("SpriteSrgb")
        && !name.starts_with("CanvasEdit_Import") && name != "SpriteEditorOpenBtn"
    { return false; }
    let Some(path) = preview_path(state, false).map(Path::to_owned) else { return false };
    if name == "SpriteEditorOpenBtn" {
        crate::sprite_draft_navigation::request(state, app, None, crate::sprite_draft_navigation::PendingAction::OpenEditor(path));
        return true;
    }
    if !name.starts_with("SpriteImportPick_") {
        state.focus_panel = FocusPanel::SpriteImporter;
        state.sprite_focus = Some(name.into());
    }
    if matches!(name, "SpriteImportFitBtn" | "SpriteImportOneToOneBtn") {
        let view = draft_mut(state, &path).preview_mut(false);
        *view = SpritePreview { zoom: (name == "SpriteImportOneToOneBtn").then_some(1.0), ..Default::default() };
        return true;
    }
    if picker_entries(name).is_some() {
        state.canvas_picker = Some(name.into());
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if let Some(key) = name.strip_prefix("CanvasEdit_Import") {
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == name.strip_prefix("CanvasEdit_") { return true; }
        let settings = draft_settings(state, &path);
        let current = match key { "Ppu" => settings.pixels_per_unit, "PivotX" => settings.pivot[0], "PivotY" => settings.pivot[1], _ => return false };
        state.focused_input = FocusedInput::InspectorCanvas;
        state.numeric_field = name.strip_prefix("CanvasEdit_").map(str::to_owned);
        state.numeric_draft = state.sprite_import.as_ref().and_then(|draft| draft.field_error(&format!("Import{key}"))).map_or_else(|| current.to_string(), str::to_owned);
        state.canvas_replace_draft = true;
        return true;
    }
    if name == "SpriteImportRevertBtn" {
        revert_draft(state, &path);
        return true;
    }
    if name == "SpriteImportApplyBtn" {
        crate::sprite_slice_editor::apply_checked(state, app, &path);
        return true;
    }
    let choice = name.strip_prefix("SpriteImportPick_").and_then(|rest| rest.rsplit_once('_')).and_then(|(picker, index)| Some((picker, index.parse::<usize>().ok()?)));
    if name != "SpriteSrgbToggle" && choice.is_none() { return false; }
    let draft = draft_mut(state, &path);
    draft.checkpoint();
    match choice {
        Some(("SpriteTexTypePickBtn", index)) => {
            draft.importer = [ImporterKind::Sprite, ImporterKind::TextureColor, ImporterKind::TextureNormal][index.min(2)];
        }
        Some(("SpriteFilterPickBtn", index)) => { draft.settings.filter_mode = if index == 1 { SpriteFilterMode::Nearest } else { SpriteFilterMode::Linear }; }
        Some(("SpritePivotPickBtn", index)) => { draft.settings.pivot = pivot(index.min(8)); }
        Some(("SpriteModePickBtn", index)) => { draft.settings.mode = if index == 1 { SpriteMode::Multiple } else { SpriteMode::Single }; }
        _ => draft.settings.srgb = !draft.settings.srgb,
    }
    true
}

pub(crate) fn commit_field(state: &mut EditorState, field: &str) -> bool {
    if crate::sprite_slice_editor::commit_field(state, field) { return true; }
    if !field.starts_with("Import") { return false; }
    if let Some(path) = preview_path(state, false).map(Path::to_owned) {
        let text = state.numeric_draft.trim().to_owned();
        let draft = draft_mut(state, &path);
        if let Ok(value) = text.parse::<f32>() && value.is_finite() && (if field == "ImportPpu" { value >= 1.0 } else { (0.0..=1.0).contains(&value) }) {
            let current = match field { "ImportPpu" => draft.settings.pixels_per_unit, "ImportPivotX" => draft.settings.pivot[0], "ImportPivotY" => draft.settings.pivot[1], _ => return false };
            let was_invalid = draft.field_error(field).is_some();
            if current != value || was_invalid {
                if was_invalid { draft.set_field_error(field, None); }
                draft.checkpoint();
                match field {
                    "ImportPpu" => draft.settings.pixels_per_unit = value,
                    "ImportPivotX" => draft.settings.pivot[0] = value,
                    "ImportPivotY" => draft.settings.pivot[1] = value,
                    _ => unreachable!(),
                }
            }
        } else {
            draft.set_field_error(field, Some(&text));
            state.sprite_import_scroll = 0.0;
        }
    }
    true
}

pub(crate) fn open_editor(state: &mut EditorState, path: &Path) {
    let id = state.project_sprite_slice;
    let draft = draft_mut(state, path);
    if draft.settings.slices.iter().any(|slice| slice.id == id) { draft.selected_slice = id; }
    state.open_dock_panel("sprite_editor", "Sprite Editor", &["scene_view", "game_view"]);
    if state.game_input.captured { state.release_game_input(); }
    state.focus_panel = FocusPanel::SpriteEditor;
    state.sprite_focus = None;
}

pub(super) fn revert_draft(state: &mut EditorState, path: &Path) {
    let mut loaded = SpriteImportDraft::load(path);
    if let Some(draft) = state.sprite_import.as_ref().filter(|draft| draft.path == path) {
        loaded.editor_view = draft.editor_view;
        loaded.inspector_view = draft.inspector_view;
        loaded.show_border = draft.show_border;
        if loaded.settings.slices.iter().any(|slice| slice.id == draft.selected_slice) { loaded.selected_slice = draft.selected_slice; }
    }
    state.sprite_import = Some(loaded);
    state.sprite_import_scroll = 0.0;
}

pub(crate) fn apply_draft(state: &mut EditorState, path: &Path) -> bool {
    let Some(draft) = state.sprite_import.as_ref().filter(|draft| draft.path == path) else { return false };
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        if let Some(error) = draft.validation() { return Err(error.into()); }
        if draft.source_modified.is_none() || source_modified(path) != draft.source_modified {
            return Err(format!("Source changed on disk: {}. Discard or Revert to reload it.", state.rel_path(path)).into());
        }
        if std::fs::read(AssetMeta::sidecar_path(path)).ok() != draft.original_meta {
            return Err(format!("Sprite sidecar changed on disk: {}. Discard or Revert to reload it.", state.rel_path(path)).into());
        }
        let mut meta = crate::canvas_preview::asset_meta(path).unwrap_or_else(|| AssetMeta::for_path(&state.rel_path(path), ImporterKind::Sprite));
        meta.importer = draft.importer;
        meta.sprite = draft.settings.clone();
        meta.texture.srgb = draft.settings.srgb && draft.importer != ImporterKind::TextureNormal;
        meta.texture.normal_map = draft.importer == ImporterKind::TextureNormal;
        meta.write(path)?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            let draft = state.sprite_import.as_mut().unwrap();
            draft.original_settings = draft.settings.clone();
            draft.original_importer = draft.importer;
            draft.original_meta = std::fs::read(AssetMeta::sidecar_path(path)).ok();
            draft.error = None;
            draft.confirm_removed = false;
            draft.undo.clear();
            draft.redo.clear();
            state.refresh_assets();
            state.log("INFO", format!("Applied Sprite import settings to {}", state.rel_path(path)));
            true
        }
        Err(err) => {
            let draft = state.sprite_import.as_mut().unwrap();
            draft.error = Some(err.to_string());
            draft.property_scroll = 0.0;
            state.sprite_import_scroll = 0.0;
            state.log("ERR", format!("Sprite import settings: {err}"));
            false
        }
    }
}

pub(super) fn draft_mut<'a>(state: &'a mut EditorState, path: &Path) -> &'a mut SpriteImportDraft {
    if state.sprite_import.as_ref().is_none_or(|draft| draft.path != path) {
        state.sprite_import = Some(SpriteImportDraft::load(path));
    }
    state.sprite_import.as_mut().unwrap()
}
