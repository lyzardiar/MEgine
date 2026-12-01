//! Sprite metadata editing and texture preview in the Project asset Inspector.

use crate::insp_widgets::{checkbox_row, section_body};
use crate::inspector_2d::{action, number, pair, picker};
use crate::menu_engine::{MenuEntry, item};
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode, SpriteImportSettings, SpriteMode};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::{Path, PathBuf};

const TYPES: &[&str] = &["Sprite (2D and UI)", "Default (3D BC7)", "Normal Map (BC5)"];
const FILTERS: &[&str] = &["Linear", "Nearest"];
const PIVOTS: &[&str] = &["Bottom Left", "Bottom Center", "Bottom Right", "Middle Left", "Center", "Middle Right", "Top Left", "Top Center", "Top Right"];
pub(crate) mod normal_map;
pub(crate) mod tile_normal;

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
    pub(crate) zoom: Option<f32>,
    pub(crate) pan: [f32; 2],
    pub(crate) create_rect: bool,
    pub(crate) error: Option<String>,
    pub(crate) confirm_removed: bool,
    pub(crate) undo: Vec<SpriteImportSettings>,
    pub(crate) redo: Vec<SpriteImportSettings>,
    original_meta: Option<Vec<u8>>,
    applied_settings: SpriteImportSettings,
    applied_importer: ImporterKind,
}

impl SpriteImportDraft {
    fn load(path: &Path) -> Self {
        let meta = crate::canvas_preview::asset_meta(path);
        let importer = meta.as_ref().map_or(ImporterKind::Sprite, |m| match m.importer {
            ImporterKind::TextureColor | ImporterKind::TextureNormal => m.importer,
            _ => ImporterKind::Sprite,
        });
        let settings = meta.map_or_else(SpriteImportSettings::default, |m| m.sprite);
        let source_size = image::image_dimensions(path).map_or([0, 0], |(w, h)| [w, h]);
        let selected_slice = settings.slices.first().map_or(0, |slice| slice.id);
        Self {
            path: path.to_owned(), importer, applied_settings: settings.clone(), applied_importer: importer, settings, selected_slice, source_size, grid: None, show_border: true,
            zoom: None, pan: [0.0; 2], create_rect: false, error: None, confirm_removed: false, undo: Vec::new(), redo: Vec::new(),
            original_meta: std::fs::read(AssetMeta::sidecar_path(path)).ok(),
        }
    }

    pub(crate) fn path(&self) -> &Path { &self.path }

    pub(crate) fn step_history(&mut self, redo: bool) {
        let (source, target) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(mut settings) = source.pop() {
            settings.next_slice_id = settings.next_slice_id.max(self.settings.next_slice_id);
            target.push(std::mem::replace(&mut self.settings, settings));
            if !self.settings.slices.iter().any(|slice| slice.id == self.selected_slice) {
                self.selected_slice = self.settings.slices.first().map_or(0, |slice| slice.id);
            }
            self.error = None;
            self.confirm_removed = false;
        }
    }

    fn dirty(&self) -> bool { self.settings != self.applied_settings || self.importer != self.applied_importer }

    pub(crate) fn checkpoint(&mut self) {
        self.undo.push(self.settings.clone());
        self.redo.clear();
        self.error = None;
        self.confirm_removed = false;
    }
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let fallback;
    let draft = if let Some(draft) = state.sprite_import.as_ref().filter(|draft| draft.path == path) {
        draft
    } else {
        fallback = SpriteImportDraft::load(path);
        &fallback
    };
    let root = tree.spawn("SpriteImporter", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true, fill_color: pk::SIDE, ..Default::default()
    });
    let body = asset_scroll(tree, root, state, "SpriteImporterBody", w, h);
    let status = normal_map::for_importer(state, path, &draft.settings);
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let title = if draft.dirty() { format!("{filename} *") } else { filename.into_owned() };
    let header = crate::kit::text(tree, "SpriteImporterName", &title, 13.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(body, header);
    if normal_map::referenced(state, path) {
        crate::inspector_lighting_2d::note(tree, body, "SpriteNormalReverseReference", "Referenced as 2D Normal Map · keep Sprite (2D and UI) + Linear (sRGB Off)", pk::IC_CANVAS);
    }
    let settings = &draft.settings;
    let live_size = image::image_dimensions(path).ok();
    if let Some((px, py)) = live_size {
        let format = if settings.srgb { "sRGB" } else { "Linear" };
        let scale = settings.pixels_per_unit.max(1.0);
        let detail = format!("{px} × {py} px · {format}  /  {:.2} × {:.2} u", px as f32 / scale, py as f32 / scale);
        let banner = crate::kit::text(tree, "SpriteImporterDimensions", &detail, 11.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(body, banner);
    }
    let type_name = match draft.importer { ImporterKind::TextureColor => TYPES[1], ImporterKind::TextureNormal => TYPES[2], _ => TYPES[0] };
    picker(tree, state, body, "SpriteTexTypePickBtn", "Texture Type", type_name);
    if draft.importer == ImporterKind::Sprite {
        picker(tree, state, body, "SpriteModePickBtn", "Sprite Mode", if settings.mode == SpriteMode::Multiple { "Multiple" } else { "Single" });
    }
    number(tree, state, body, "ImportPpu", "Pixels Per Unit", settings.pixels_per_unit);
    picker(tree, state, body, "SpriteFilterPickBtn", "Filter Mode", FILTERS[usize::from(settings.filter_mode == SpriteFilterMode::Nearest)]);
    let pivot_name = (0..9).find(|i| settings.pivot == pivot(*i)).map_or("Custom", |i| PIVOTS[i]);
    picker(tree, state, body, "SpritePivotPickBtn", "Pivot", pivot_name);
    pair(tree, state, body, ["ImportPivotX", "ImportPivotY"], "Pivot X / Y", settings.pivot);
    checkbox_row(tree, body, "SpriteSrgbToggle", "sRGB Color", settings.srgb);
    if draft.importer == ImporterKind::Sprite { normal_map::binding(tree, state, body, draft, &status, w); }
    if let Some(error) = &draft.error { crate::inspector_lighting_2d::note(tree, body, "SpriteImportError", error, pk::ERR); }
    let buttons = crate::kit::row(tree, "SpriteImporterActions", 30.0, 6.0, [0.0; 2]);
    crate::inspector_lighting_2d::button(tree, state, buttons, "SpriteImportRevertBtn", "Revert", false, pk::TEXT, draft.dirty());
    let path_changed = status.path().is_some_and(|normal| state.rel_path(normal) != draft.settings.normal_map_path);
    crate::inspector_lighting_2d::button(tree, state, buttons, "SpriteImportApplyBtn", "Apply", false, pk::TEXT, draft.dirty() || path_changed);
    tree.add_child(body, buttons);
    if draft.importer == ImporterKind::Sprite {
        action(tree, state, body, "SpriteEditorOpenBtn", "Sprite Editor…");
    }
    if draft.importer == ImporterKind::Sprite { normal_map::preview_controls(tree, state, body, w); }
    let preview_w = (w - 24.0).max(120.0);
    let preview = tree.spawn("SpritePreviewBox", WidgetKind::ViewportSlot { view_id: VIEW_ID, title: "Sprite Preview".into() }, UiStyle {
        width: Some(preview_w), height: Some(180.0), fill_color: pk::INPUT, flex_shrink: 0.0, clip_children: true, ..Default::default()
    });
    if draft.importer == ImporterKind::Sprite {
        if let Some((px, py)) = live_size { normal_map::preview_slices(tree, state, preview, draft, [px, py], [preview_w, 180.0]); }
        normal_map::preview_marker(tree, state, preview, &status, [preview_w, 180.0]);
    }
    tree.add_child(body, preview);
    root
}

pub(crate) fn asset_scroll(tree: &mut UiTree, root: UiNodeId, state: &EditorState, id: &str, w: f32, h: f32) -> UiNodeId {
    let viewport = tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), clip_children: true, flex_shrink: 0.0, ..Default::default() });
    let body = section_body(tree, "AssetInspectorContent");
    tree.set_style(body, UiStyle { width: Some(w), absolute_pos: Some([0.0, -state.insp_scroll]), pad: Some([12.0, 2.0, 12.0, 10.0]), ..tree.get(body).unwrap().style });
    tree.add_child(viewport, body);
    tree.add_child(root, viewport);
    body
}

fn pivot(index: usize) -> [f32; 2] { [(index % 3) as f32 * 0.5, (index / 3) as f32 * 0.5] }

pub(crate) fn is_sprite(state: &EditorState, path: &Path) -> bool {
    state.sprite_import.as_ref().filter(|draft| draft.path == path).map_or_else(
        || crate::canvas_preview::asset_meta(path).is_none_or(|meta| meta.importer == ImporterKind::Sprite),
        |draft| draft.importer == ImporterKind::Sprite,
    )
}

pub(crate) fn draft_settings(state: &EditorState, path: &Path) -> SpriteImportSettings {
    state.sprite_import.as_ref().filter(|draft| draft.path == path).map_or_else(|| SpriteImportDraft::load(path).settings, |draft| draft.settings.clone())
}

pub(crate) fn preview_image_rect(state: &EditorState, path: &Path, source: [u32; 2], view: [f32; 2], editor: bool) -> [f32; 4] {
    let source = source.map(|side| side.max(1) as f32);
    let fit = ((view[0] - 20.0).max(1.0) / source[0]).min((view[1] - 20.0).max(1.0) / source[1]);
    let draft = state.sprite_import.as_ref().filter(|draft| editor && draft.path == path);
    let zoom = if !editor && state.sprite_normal_preview.mode == normal_map::PreviewMode::Albedo && is_sprite(state, path) { state.sprite_normal_preview.zoom } else { 1.0 };
    let scale = draft.and_then(|draft| draft.zoom).unwrap_or(fit * zoom);
    let [pan_x, pan_y] = draft.map_or_else(|| {
        if !editor && state.sprite_normal_preview.mode == normal_map::PreviewMode::Albedo && is_sprite(state, path) { state.sprite_normal_preview.pan } else { [0.0; 2] }
    }, |draft| draft.pan);
    let [w, h] = source.map(|side| side * scale);
    [(view[0] - w) * 0.5 + pan_x, (view[1] - h) * 0.5 + pan_y, w, h]
}

pub(crate) fn picker_entries(id: &str) -> Option<Vec<MenuEntry>> {
    let values: &[&str] = match id { "SpriteTexTypePickBtn" => TYPES, "SpriteFilterPickBtn" => FILTERS, "SpritePivotPickBtn" => PIVOTS, "SpriteModePickBtn" => &["Single", "Multiple"], _ => return None };
    Some(values.iter().enumerate().map(|(i, value)| item(format!("SpriteImportPick_{id}_{i}"), None, *value, "")).collect())
}

pub(crate) use crate::sprite_slice_editor::build as build_editor;

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if crate::sprite_slice_editor::handle_command(name, state, app) { return true; }
    let Some(path) = state.selected_asset.clone().filter(|path| crate::canvas_ops::image_asset(path)) else { return false };
    if normal_map::command(name, state, &path) { return true; }
    if name == "SpriteEditorOpenBtn" {
        let id = state.project_sprite_slice;
        let draft = draft_mut(state, &path);
        if draft.settings.slices.iter().any(|slice| slice.id == id) { draft.selected_slice = id; }
        state.open_dock_panel("sprite_editor", "Sprite Editor", &["scene_view", "game_view"]);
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
        state.numeric_draft = current.to_string();
        state.canvas_replace_draft = true;
        return true;
    }
    if name == "SpriteImportRevertBtn" {
        state.sprite_import = None;
        return true;
    }
    if name == "SpriteImportApplyBtn" {
        draft_mut(state, &path);
        apply_draft(state, &path);
        return true;
    }
    let choice = name.strip_prefix("SpriteImportPick_").and_then(|rest| rest.rsplit_once('_')).and_then(|(picker, index)| Some((picker, index.parse::<usize>().ok()?)));
    if name != "SpriteSrgbToggle" && choice.is_none() { return false; }
    let draft = draft_mut(state, &path);
    if !matches!(choice, Some(("SpriteTexTypePickBtn", _))) { draft.checkpoint(); }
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
    if let Some(path) = state.selected_asset.clone()
        && let Ok(value) = state.numeric_draft.trim().parse::<f32>() && value.is_finite()
    {
        let draft = draft_mut(state, &path);
        let before = draft.settings.clone();
        match field {
            "ImportPpu" => draft.settings.pixels_per_unit = value.clamp(1.0, 100000.0),
            "ImportPivotX" => draft.settings.pivot[0] = value.clamp(0.0, 1.0),
            "ImportPivotY" => draft.settings.pivot[1] = value.clamp(0.0, 1.0),
            _ => {}
        }
        if draft.settings != before { draft.undo.push(before); draft.redo.clear(); }
    }
    true
}

pub(crate) fn apply_draft(state: &mut EditorState, path: &Path) -> bool {
    let Some(draft) = state.sprite_import.as_ref().filter(|draft| draft.path == path) else { return false };
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let (width, height) = image::image_dimensions(path)?;
        if std::fs::read(AssetMeta::sidecar_path(path)).ok() != draft.original_meta { return Err("Sprite sidecar changed on disk; reload the draft before applying".into()); }
        if draft.importer == ImporterKind::Sprite { draft.settings.validate([width, height])?; }
        let mut meta = crate::canvas_preview::asset_meta(path).unwrap_or_else(|| AssetMeta::for_path(&state.rel_path(path), ImporterKind::Sprite));
        meta.importer = draft.importer;
        meta.sprite = draft.settings.clone();
        normal_map::canonicalize(state, path, &mut meta.sprite);
        meta.texture.srgb = draft.settings.srgb && draft.importer != ImporterKind::TextureNormal;
        meta.texture.normal_map = draft.importer == ImporterKind::TextureNormal;
        meta.write(path)?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            let selected = draft.selected_slice;
            let mut loaded = SpriteImportDraft::load(path);
            if loaded.settings.slices.iter().any(|slice| slice.id == selected) { loaded.selected_slice = selected; }
            state.sprite_import = Some(loaded);
            state.refresh_assets();
            state.log("INFO", format!("Applied Sprite import settings to {}", state.rel_path(path)));
            true
        }
        Err(err) => {
            state.sprite_import.as_mut().unwrap().error = Some(err.to_string());
            state.log("ERR", format!("Sprite import settings: {err}"));
            false
        }
    }
}

fn draft_mut<'a>(state: &'a mut EditorState, path: &Path) -> &'a mut SpriteImportDraft {
    if state.sprite_import.as_ref().is_none_or(|draft| draft.path != path) {
        state.sprite_import = Some(SpriteImportDraft::load(path));
    }
    state.sprite_import.as_mut().unwrap()
}
