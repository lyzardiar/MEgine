//! Sprite metadata editing and texture preview in the Project asset Inspector.

use crate::insp_widgets::checkbox_row;
use crate::inspector_2d::{action, picker};
use crate::sprite_draft_feedback::{FileStamp, edit_field, guarded_action, issue};
use crate::menu_engine::{MenuEntry, item};
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode, SpriteImportSettings, SpriteMode};
use crate::canvas_preview::{PreviewCamera, PreviewTransform};
use me_ui::{FlexDir, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) mod live;
pub(crate) mod native;
pub(crate) mod terrain;
mod validation;
use validation::{ImportSnapshot, InputError, disk_stamps, same_settings, scalar};

const TYPES: &[&str] = &["Sprite (2D and UI)", "Default (3D BC7)", "Normal Map (BC5)"];
const FILTERS: &[&str] = &["Linear", "Nearest"];
const PIVOTS: &[&str] = &["Bottom Left", "Bottom Center", "Bottom Right", "Middle Left", "Center", "Middle Right", "Top Left", "Top Center", "Top Right"];
pub(crate) mod normal_map;
#[cfg(test)]
mod publish_tests;

pub(crate) const VIEW_ID: u32 = 3;
pub(crate) const EDITOR_VIEW_ID: u32 = 4;
const PREVIEW_INSET: f32 = 10.0;

pub(crate) struct SpriteImportDraft {
    path: PathBuf,
    // A capture must not commit across a reload, edit or history change,
    // even if the new sheet has the same path and selected slice ID.
    pub(crate) slice_revision: Arc<()>,
    importer: ImporterKind,
    pub(crate) settings: SpriteImportSettings,
    pub(crate) source_size: [u32; 2],
    pub(crate) selected_slice: u32,
    pub(crate) slice_preview: Option<crate::sprite_slice_editor::generation::Preview>,
    pub(crate) show_border: bool,
    pub(crate) preview: PreviewCamera,
    pub(crate) create_rect: bool,
    pub(crate) error: Option<String>,
    pub(crate) confirm_removed: crate::sprite_slice_editor::removal::Guard,
    pub(crate) undo: Vec<(ImporterKind, SpriteImportSettings)>,
    pub(crate) redo: Vec<(ImporterKind, SpriteImportSettings)>,
    applied: SpriteImportSettings,
    applied_importer: ImporterKind,
    original: Result<ImportSnapshot, String>,
    invalid_fields: BTreeMap<(u32, String), InputError>,
    save_error: Option<String>,
    disk_error: Option<String>,
    disk_stamps: [FileStamp; 2],
}

impl SpriteImportDraft {
    fn load(path: &Path) -> Self {
        let disk_stamps = disk_stamps(path);
        let (original, source_size) = match ImportSnapshot::read(path) {
            Ok((snapshot, size)) => (Ok(snapshot), size),
            Err(reason) => (Err(reason), image::image_dimensions(path).map_or([0, 0], |(w, h)| [w, h])),
        };
        Self::from_snapshot(path, disk_stamps, original, source_size)
    }

    fn from_snapshot(path: &Path, disk_stamps: [FileStamp; 2], original: Result<ImportSnapshot, String>, source_size: [u32; 2]) -> Self {
        let meta = original.as_ref().ok().and_then(|snapshot| snapshot.meta.as_ref());
        let importer = meta.as_ref().map_or(ImporterKind::Sprite, |m| match m.importer {
            ImporterKind::TextureColor | ImporterKind::TextureNormal => m.importer,
            _ => ImporterKind::Sprite,
        });
        let settings = meta.map_or_else(SpriteImportSettings::default, |m| m.sprite.clone());
        let selected_slice = settings.slices.first().map_or(0, |slice| slice.id);
        Self {
            slice_revision: Arc::new(()),
            path: path.to_owned(), importer, applied: settings.clone(), applied_importer: importer, settings, selected_slice, source_size, slice_preview: None, show_border: true,
            preview: PreviewCamera::default(), create_rect: false, error: None, confirm_removed: Default::default(), undo: Vec::new(), redo: Vec::new(),
            original, invalid_fields: BTreeMap::new(), save_error: None, disk_error: None, disk_stamps,
        }
    }

    pub(crate) fn path(&self) -> &Path { &self.path }

    pub(crate) fn checked_source(&self) -> Result<Vec<u8>, String> { self.original.as_ref().map_err(Clone::clone)?.checked_source(self.path()) }

    pub(crate) fn preview_camera(&mut self) -> (&Path, &mut PreviewCamera) { (&self.path, &mut self.preview) }

    pub(crate) fn preview_transform(&self, view: UiRect) -> PreviewTransform { self.preview.transform(view, self.source_size, PREVIEW_INSET) }

    pub(crate) fn zoom_preview(&mut self, view: UiRect, pos: [f32; 2], delta: f32) { self.preview.zoom_at(view, self.source_size, PREVIEW_INSET, pos, delta); }

    pub(crate) fn dirty(&self) -> bool { self.has_field_errors() || !same_settings(&self.settings, &self.applied) || self.importer != self.applied_importer }

    pub(crate) fn original_meta(&self) -> Option<&AssetMeta> { self.original.as_ref().ok()?.meta.as_ref() }
    pub(crate) fn start_reference_check(&mut self) {
        self.error = None;
        self.save_error = None;
    }

    pub(crate) fn disables_slices(&self) -> bool {
        self.applied_importer == ImporterKind::Sprite && self.applied.mode == SpriteMode::Multiple
            && (self.importer != ImporterKind::Sprite || self.settings.mode != SpriteMode::Multiple)
    }
    pub(crate) fn can_apply(&self) -> bool { self.slice_preview.is_none() && !self.confirm_removed.busy() && self.original.is_ok() && !self.has_field_errors() && self.validation_error().is_none() }

    fn has_field_errors(&self) -> bool { self.invalid_fields.keys().any(|(_, field)| !field.starts_with("SliceCell")) }

    fn validation_error(&self) -> Option<String> {
        (self.importer == ImporterKind::Sprite).then(|| self.settings.validate(self.source_size).err()).flatten().map(|err| err.to_string())
    }

    pub(crate) fn diagnostics(&self) -> impl Iterator<Item = String> + '_ {
        let status = self.confirm_removed.busy().then(|| "Checking saved slice references… Apply pending.".to_owned());
        status.or_else(|| self.original.as_ref().err().or(self.disk_error.as_ref()).or(self.save_error.as_ref()).or(self.error.as_ref()).cloned()).into_iter()
            .chain(self.invalid_fields.values().map(|issue| issue.reason.clone()))
            .chain(self.validation_error())
    }

    fn field_key(&self, field: &str) -> (u32, String) {
        (if field.starts_with("Slice") && !field.starts_with("SliceCell") { self.selected_slice } else { 0 }, field.into())
    }

    pub(crate) fn field_raw(&self, field: &str) -> Option<&str> { self.invalid_fields.get(&self.field_key(field)).map(|issue| issue.raw.as_str()) }

    pub(crate) fn field_result(&mut self, field: &str, raw: &str, reason: Option<String>) {
        let key = self.field_key(field);
        if let Some(reason) = reason {
            let reason = if key.0 == 0 { reason } else { format!("Slice #{} · {reason}", key.0) };
            self.invalid_fields.insert(key, InputError { raw: raw.into(), reason });
            self.confirm_removed.clear();
        } else { self.invalid_fields.remove(&key); }
    }

    pub(crate) fn start_slice_preview(&mut self, preview: crate::sprite_slice_editor::generation::Preview) {
        self.dismiss_slice_preview();
        self.slice_revision = Arc::new(());
        self.confirm_removed.clear();
        self.error = None;
        self.create_rect = false;
        self.slice_preview = Some(preview);
    }

    pub(crate) fn dismiss_slice_preview(&mut self) -> bool {
        if self.slice_preview.take().is_none() { return false; }
        self.invalid_fields.retain(|(_, field), _| !field.starts_with("SliceCell"));
        self.error = None;
        true
    }

    pub(crate) fn clear_removed_fields(&mut self) {
        self.invalid_fields.retain(|(id, _), _| *id == 0 || self.settings.slices.iter().any(|slice| slice.id == *id));
    }

    pub(crate) fn step_history(&mut self, redo: bool) {
        if self.slice_preview.is_some() { return; }
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some((previous_importer, mut previous)) = from.pop() {
            self.slice_revision = Arc::new(());
            previous.next_slice_id = previous.next_slice_id.max(self.settings.next_slice_id);
            to.push((
                std::mem::replace(&mut self.importer, previous_importer),
                std::mem::replace(&mut self.settings, previous),
            ));
            self.clear_removed_fields();
            if !self.settings.slices.iter().any(|slice| slice.id == self.selected_slice) { self.selected_slice = self.settings.slices.first().map_or(0, |slice| slice.id); }
            self.confirm_removed.clear();
            self.error = None;
        }
    }

    fn set_field<T: PartialEq>(&mut self, field: fn(&mut Self) -> &mut T, value: T) {
        if *field(self) != value {
            self.checkpoint();
            *field(self) = value;
        }
    }

    pub(crate) fn checkpoint(&mut self) {
        self.slice_revision = Arc::new(());
        self.undo.push((self.importer, self.settings.clone()));
        self.redo.clear();
        self.error = None;
        self.confirm_removed.clear();
    }
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    if state.native_sprite_preview.enabled && state.native_sprite_preview.ready(state, path).is_none() {
        return native::loading(tree, state, path, w, h);
    }
    let live = live::read(state, path);
    let draft = state.sprite_import.as_ref().filter(|draft| draft.path == path)
        .unwrap_or_else(|| live.fallback(path));
    let root = tree.spawn("SpriteImporter", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true, fill_color: pk::SIDE, ..Default::default()
    });
    let body = crate::sprite_authoring_ui::content(tree, state, root, "SpriteImporterBody", w, state.insp_scroll, 8.0);
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let title = if draft.dirty() { format!("{filename} *") } else { filename.into_owned() };
    crate::sprite_authoring_ui::title(tree, state, body, "SpriteImporterName", &title, path);
    let status = normal_map::preview_binding(state, path, &draft.settings);
    if normal_map::referenced(state, path, live.meta.as_deref()) {
        crate::inspector_lighting_2d::note(tree, body, "SpriteNormalReverseReference", "Referenced as 2D Normal Map · keep Sprite (2D and UI) + Linear (sRGB Off)", pk::IC_CANVAS);
    }
    let settings = &draft.settings;
    // While editing slices, keep the overlay in the coordinate space of the draft.
    let live_size = if draft.dirty() { Some(draft.source_size) } else { live.size };
    if let Some([px, py]) = live_size.filter(|size| !size.contains(&0)) {
        let format = if settings.srgb { "sRGB" } else { "Linear" };
        let scale = settings.pixels_per_unit.max(1.0);
        let detail = format!("{px} × {py} px · {format}  /  {:.2} × {:.2} u", px as f32 / scale, py as f32 / scale);
        crate::sprite_authoring_ui::message(tree, body, "SpriteImporterDimensions", &detail, pk::MUTED);
    }
    let type_name = match draft.importer { ImporterKind::TextureColor => TYPES[1], ImporterKind::TextureNormal => TYPES[2], _ => TYPES[0] };
    picker(tree, state, body, "SpriteTexTypePickBtn", "Texture Type", type_name);
    crate::texture_inspector::switch_to_texture(tree, state, body, path);
    if draft.importer == ImporterKind::Sprite {
        picker(tree, state, body, "SpriteModePickBtn", "Sprite Mode", if settings.mode == SpriteMode::Multiple { "Multiple" } else { "Single" });
    }
    import_field(tree, state, body, draft, "ImportPpu", "Pixels Per Unit", settings.pixels_per_unit);
    picker(tree, state, body, "SpriteFilterPickBtn", "Filter Mode", FILTERS[usize::from(settings.filter_mode == SpriteFilterMode::Nearest)]);
    let pivot_name = (0..9).find(|i| settings.pivot == pivot(*i)).map_or("Custom", |i| PIVOTS[i]);
    picker(tree, state, body, "SpritePivotPickBtn", "Pivot", pivot_name);
    for ((field, label), value) in [("ImportPivotX", "Pivot X (0–1)"), ("ImportPivotY", "Pivot Y (0–1)")].into_iter().zip(settings.pivot) {
        import_field(tree, state, body, draft, field, label, value);
    }
    checkbox_row(tree, body, "SpriteSrgbToggle", "sRGB Color", settings.srgb);
    if draft.importer == ImporterKind::Sprite { normal_map::binding(tree, state, body, draft, &status, w); }
    let buttons = crate::kit::row(tree, "SpriteImporterActions", 30.0, 6.0, [0.0; 2]);
    action(tree, state, buttons, "SpriteImportRevertBtn", "Revert");
    guarded_action(tree, state, buttons, "SpriteImportApplyBtn", "Apply", draft.can_apply());
    tree.add_child(body, buttons);
    let upload_error = state.native_sprite_preview.ready(state, path).map(|ready| ready.upload_error.borrow());
    if let Some(error) = upload_error.as_ref().and_then(|e| e.as_ref()).or_else(|| live.preview_error.get()) {
        issue(tree, body, "SpriteImporterPreviewError", error, w - 20.0);
    }
    for (i, error) in draft.diagnostics().enumerate() {
        issue(tree, body, &format!("SpriteImportError_{i}"), &error, w - 20.0);
    }
    if draft.importer == ImporterKind::Sprite {
        action(tree, state, body, "SpriteEditorOpenBtn", "Sprite Editor…");
    }
    terrain::build(tree, state, body, path);
    if draft.importer == ImporterKind::Sprite { normal_map::preview_controls(tree, state, body, w); }
    let preview_w = crate::sprite_authoring_ui::inner_width(tree, body).min((w - 24.0).max(120.0));
    use crate::inspector_components::static_preview;
    let preview_h = state.asset_preview.height((h - 40.0).max(64.0));
    let albedo = draft.importer != ImporterKind::Sprite || state.sprite_normal_preview.mode == normal_map::PreviewMode::Albedo;
    if albedo {
        let transformed = state.sprite_normal_preview.zoom != 1.0 || state.sprite_normal_preview.pan != [0.0; 2];
        let alpha = state.sprite_normal_preview.alpha_only;
        static_preview::toolbar(tree, state, body, if alpha { "Alpha channel" } else { "Texture preview" }, transformed, Some(alpha));
    }
    let preview = tree.spawn("SpritePreviewBox", WidgetKind::ViewportSlot { view_id: VIEW_ID, title: path.to_string_lossy().into_owned() }, UiStyle {
        width: Some(preview_w), height: Some(preview_h), fill_color: pk::INPUT, flex_shrink: 0.0, clip_children: true, ..Default::default()
    });
    if draft.importer == ImporterKind::Sprite {
        if let Some(size) = live_size.filter(|size| !size.contains(&0) && *size == draft.source_size) { normal_map::preview_slices(tree, state, preview, draft, size, [preview_w, preview_h]); }
        normal_map::preview_marker(tree, state, preview, &status, [preview_w, preview_h]);
    }
    tree.add_child(body, preview);
    static_preview::grip(tree, body);
    root
}

fn import_field(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, draft: &SpriteImportDraft, field: &str, label: &str, value: f32) {
    let invalid = draft.field_raw(field);
    edit_field(tree, state, parent, field, label, invalid.unwrap_or(&value.to_string()), invalid.is_some());
}

pub(crate) fn is_sprite(state: &EditorState, path: &Path) -> bool {
    state.sprite_import.as_ref().filter(|draft| draft.path == path).map_or_else(
        || live::read(state, path).meta.as_deref().is_none_or(|meta| meta.importer == ImporterKind::Sprite),
        |draft| draft.importer == ImporterKind::Sprite,
    )
}

pub(crate) fn draft_settings(state: &EditorState, path: &Path) -> SpriteImportSettings {
    state.sprite_import.as_ref().filter(|draft| draft.path == path).map_or_else(
        || live::read(state, path).meta.as_deref().map(|meta| meta.sprite.clone()).unwrap_or_default(), |draft| draft.settings.clone())
}

fn pivot(index: usize) -> [f32; 2] { [(index % 3) as f32 * 0.5, (index / 3) as f32 * 0.5] }

pub(crate) fn preview_image_rect(state: &EditorState, path: &Path, source: [u32; 2], [width, height]: [f32; 2], editor: bool) -> [f32; 4] {
    let view = UiRect { x: 0.0, y: 0.0, width, height };
    let draft = state.sprite_import.as_ref().filter(|draft| editor && draft.path == path);
    let transform = draft.map_or_else(|| PreviewCamera::default().transform(view, source, PREVIEW_INSET), |draft| draft.preview_transform(view));
    let [mut x, mut y, mut w, mut h] = transform.image(source);
    let preview = &state.sprite_normal_preview;
    if !editor && (preview.mode == normal_map::PreviewMode::Albedo || !is_sprite(state, path)) {
        x += (1.0 - preview.zoom) * w * 0.5 + preview.pan[0];
        y += (1.0 - preview.zoom) * h * 0.5 + preview.pan[1];
        w *= preview.zoom;
        h *= preview.zoom;
    }
    [x, y, w, h]
}

pub(crate) fn picker_entries(id: &str) -> Option<Vec<MenuEntry>> {
    if id.starts_with("Terrain") { return terrain::entries(id); }
    let values: &[&str] = match id { "SpriteTexTypePickBtn" => TYPES, "SpriteFilterPickBtn" => FILTERS, "SpritePivotPickBtn" => PIVOTS, "SpriteModePickBtn" => &["Single", "Multiple"], _ => return None };
    Some(values.iter().enumerate().map(|(i, value)| item(format!("SpriteImportPick_{id}_{i}"), None, *value, "")).collect())
}

pub(crate) use crate::sprite_slice_editor::build as build_editor;

pub(crate) fn blocks_slice_command(name: &str, state: &EditorState) -> bool {
    matches!(name, "SpriteSliceCreateTileBtn" | "SpriteSliceCreateRuleTileBtn" | "SpriteSliceCreateAnimTileBtn")
        && state.sprite_import.as_ref().is_some_and(|draft| draft.slice_preview.is_some())
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if crate::sprite_slice_editor::handle_command(name, state, app) { return true; }
    let Some(path) = state.selected_asset.clone().filter(|path| crate::canvas_ops::image_asset(path)) else { return false };
    if terrain::command(name, state, app, &path) { return true; }
    if state.native_sprite_preview.enabled && state.native_sprite_preview.ready(state, &path).is_none()
        && (name.starts_with("CanvasEdit_Import") || name.starts_with("SpriteImportPick_") || picker_entries(name).is_some()
            || matches!(name, "SpriteSrgbToggle" | "SpriteImportApplyBtn" | "SpriteImportRevertBtn")) {
        return true;
    }
    if normal_map::command(name, state, &path) { return true; }
    if name == "SpriteEditorOpenBtn" {
        let slice = state.project_sprite_slice;
        if state.sprite_import.as_ref().is_some_and(|draft| draft.path() != path && draft.dirty()) {
            use crate::sprite_authoring_ui::leave::{self, Leave};
            leave::request(state, Leave::Open { path, slice });
        } else {
            open_editor(state, &path, slice);
        }
        return true;
    }
    if picker_entries(name).is_some() {
        state.canvas_picker = Some(name.into());
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if let Some(key) = name.strip_prefix("CanvasEdit_Import") {
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == name.strip_prefix("CanvasEdit_") { return true; }
        let Some(draft) = draft_mut(state, &path) else { return true };
        let current = match key { "Ppu" => draft.settings.pixels_per_unit, "PivotX" => draft.settings.pivot[0], "PivotY" => draft.settings.pivot[1], _ => return false };
        let value = draft.field_raw(name.strip_prefix("CanvasEdit_").unwrap()).map_or_else(|| current.to_string(), str::to_owned);
        state.focused_input = FocusedInput::InspectorCanvas;
        state.numeric_field = name.strip_prefix("CanvasEdit_").map(str::to_owned);
        state.numeric_draft = value;
        state.canvas_replace_draft = true;
        return true;
    }
    if name == "SpriteImportRevertBtn" {
        if state.sprite_import.as_ref().is_some_and(|draft| draft.path() == path) { revert(state); }
        return true;
    }
    if name == "SpriteImportApplyBtn" {
        draft_mut(state, &path);
        crate::sprite_slice_editor::apply_checked(state, app, &path);
        return true;
    }
    let choice = name.strip_prefix("SpriteImportPick_").and_then(|rest| rest.rsplit_once('_')).and_then(|(picker, index)| Some((picker, index.parse::<usize>().ok()?)));
    if name != "SpriteSrgbToggle" && choice.is_none() { return false; }
    let Some(draft) = draft_mut(state, &path) else { return true };
    match choice {
        Some(("SpriteTexTypePickBtn", index)) => {
            let importer = [ImporterKind::Sprite, ImporterKind::TextureColor, ImporterKind::TextureNormal][index.min(2)];
            draft.set_field(|draft| &mut draft.importer, importer);
        }
        Some(("SpriteFilterPickBtn", index)) => {
            let filter = if index == 1 { SpriteFilterMode::Nearest } else { SpriteFilterMode::Linear };
            draft.set_field(|draft| &mut draft.settings.filter_mode, filter);
        }
        Some(("SpritePivotPickBtn", index)) => {
            draft.set_field(|draft| &mut draft.settings.pivot, pivot(index.min(8)));
            for field in ["ImportPivotX", "ImportPivotY"] { draft.field_result(field, "", None); }
        }
        Some(("SpriteModePickBtn", index)) => {
            let mode = if index == 1 { SpriteMode::Multiple } else { SpriteMode::Single };
            draft.set_field(|draft| &mut draft.settings.mode, mode);
        }
        None => draft.set_field(|draft| &mut draft.settings.srgb, !draft.settings.srgb),
        _ => return false,
    }
    true
}

pub(crate) fn open_editor(state: &mut EditorState, path: &Path, slice: u32) {
    // Explicit authoring can open an image beyond the native Inspector's resident-byte budget.
    if state.native_sprite_preview.enabled && state.sprite_import.as_ref().is_some_and(|draft|
        draft.path == path && !draft.dirty() && draft.original.is_err()) {
        state.sprite_import = None;
    }
    let Some(draft) = draft_mut(state, path) else { return };
    if draft.settings.slices.iter().any(|item| item.id == slice) { draft.selected_slice = slice; }
    if !state.dock.is_tab_active("sprite_editor") { state.open_dock_panel("sprite_editor", "Sprite Editor", &["scene_view", "game_view"]); }
    state.focus_panel = crate::state::FocusPanel::SpriteEditor;
    state.sprite_ui.target = None;
    state.sprite_ui.properties_scroll = 0.0;
    state.sprite_ui.list_scroll = 0.0;
}

pub(crate) fn commit_field(state: &mut EditorState, field: &str) -> bool {
    if crate::sprite_slice_editor::commit_field(state, field) { return true; }
    if !field.starts_with("Import") { return false; }
    let Some(path) = state.selected_asset.clone() else { return true };
    let raw = state.numeric_draft.clone();
    let Some(draft) = draft_mut(state, &path) else { return true };
    let value = match field {
        "ImportPpu" => raw.trim().parse::<f32>().ok().filter(|value| value.is_finite() && *value >= 1.0)
            .ok_or_else(|| "Pixels Per Unit requires a finite value of at least 1 px/unit.".into()),
        "ImportPivotX" => scalar(&raw, "Pivot X", 0.0..=1.0, ""),
        "ImportPivotY" => scalar(&raw, "Pivot Y", 0.0..=1.0, ""),
        _ => return false,
    };
    match value {
        Ok(value) => {
            match field {
                "ImportPpu" => draft.set_field(|draft| &mut draft.settings.pixels_per_unit, value),
                "ImportPivotX" => draft.set_field(|draft| &mut draft.settings.pivot[0], value),
                _ => draft.set_field(|draft| &mut draft.settings.pivot[1], value),
            }
            draft.field_result(field, &raw, None);
        }
        Err(reason) => draft.field_result(field, &raw, Some(reason)),
    }
    true
}

#[cfg(test)]
fn apply_draft(state: &mut EditorState, path: &Path) -> bool {
    let mut app = crate::build_editor_app(true);
    crate::sprite_slice_editor::apply_checked(state, &mut app, path)
}

pub(crate) fn publish_checked(state: &mut EditorState, app: &mut App, path: &Path) -> bool {
    let Some(draft) = state.sprite_import.as_ref().filter(|draft| draft.path == path) else { return false };
    if !draft.can_apply() { return false; }
    let mut settings = draft.settings.clone();
    if draft.importer == ImporterKind::Sprite { normal_map::canonicalize(state, path, &mut settings); }
    if !draft.dirty() && settings == draft.settings && draft.original.as_ref().is_ok_and(|snapshot| snapshot.meta.is_some()) { return true; }
    let result = (|| -> Result<(), String> {
        let snapshot = draft.original.as_ref().map_err(Clone::clone)?;
        let mut meta = snapshot.meta.clone().unwrap_or_else(|| AssetMeta::for_path(&state.rel_path(path), ImporterKind::Sprite));
        meta.importer = draft.importer;
        meta.sprite = settings;
        meta.texture.srgb = draft.settings.srgb && draft.importer != ImporterKind::TextureNormal;
        meta.texture.normal_map = draft.importer == ImporterKind::TextureNormal;
        let sidecar = AssetMeta::sidecar_path(path);
        crate::sprite_draft_feedback::publish_draft(&sidecar, &meta, snapshot.meta.is_some(), || snapshot.check(path))
            .map_err(|err| format!("Save Sprite sidecar {}: {err}. Retry Apply.", sidecar.display()))
    })();
    match result {
        Ok(()) => {
            let selected = draft.selected_slice;
            let mut loaded = SpriteImportDraft::load(path);
            loaded.preview = draft.preview;
            if loaded.settings.slices.iter().any(|slice| slice.id == selected) { loaded.selected_slice = selected; }
            loaded.show_border = draft.show_border;
            state.sprite_import = Some(loaded);
            state.native_sprite_preview.invalidate();
            if state.asset_refresh.native {
                state.cancel_asset_refresh();
                state.request_asset_refresh(app);
            } else {
                state.refresh_assets();
            }
            state.log("INFO", format!("Applied Sprite import settings to {}", state.rel_path(path)));
            true
        }
        Err(err) => {
            let draft = state.sprite_import.as_mut().unwrap();
            draft.save_error = Some(err.clone());
            state.log("ERR", format!("Sprite import settings: {err}"));
            false
        }
    }
}

pub(crate) fn poll_disk(state: &mut EditorState) {
    if state.native_sprite_preview.enabled && state.sprite_import.as_ref().is_none_or(|draft|
        crate::inspector_panel::asset_lock::selected_preview(state) == Some(draft.path()) || !state.dock.is_tab_active("sprite_editor")) { return; }
    let Some(draft) = state.sprite_import.as_mut() else { return };
    let stamps = disk_stamps(draft.path());
    if stamps == draft.disk_stamps { return; }
    if !draft.dirty() && draft.slice_preview.is_none() {
        revert(state);
        return;
    }
    draft.disk_stamps = stamps;
    if let Ok(snapshot) = &draft.original { draft.disk_error = snapshot.check(draft.path()).err(); }
}

pub(crate) fn inspect(state: &mut EditorState, path: &Path) {
    if !crate::canvas_ops::image_asset(path) { return; }
    if state.native_sprite_preview.enabled {
        // The native frame samples the final selection after Project input has finished.
        // Leave an unsaved draft and any open Sprite Editor alone while the new file loads.
        return;
    }
    if state.sprite_import.as_ref().is_some_and(|draft| draft.path() == path) {
        poll_disk(state);
    } else {
        draft_mut(state, path);
    }
}

pub(crate) fn revert(state: &mut EditorState) {
    crate::sprite_slice_editor::dismiss_preview(state);
    let Some(draft) = state.sprite_import.take() else { return };
    let mut loaded = SpriteImportDraft::load(draft.path());
    loaded.preview = draft.preview;
    loaded.show_border = draft.show_border;
    if loaded.settings.slices.iter().any(|slice| slice.id == draft.selected_slice) { loaded.selected_slice = draft.selected_slice; }
    state.sprite_import = Some(loaded);
    state.native_sprite_preview.invalidate();
}

fn draft_mut<'a>(state: &'a mut EditorState, path: &Path) -> Option<&'a mut SpriteImportDraft> {
    if state.sprite_import.as_ref().is_none_or(|draft| draft.path != path) {
        if state.sprite_import.as_ref().is_some_and(SpriteImportDraft::dirty) { return None; }
        state.sprite_import = Some(SpriteImportDraft::load(path));
    }
    state.sprite_import.as_mut()
}
