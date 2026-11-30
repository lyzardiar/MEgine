//! Sprite metadata editing and texture preview in the Project asset Inspector.

use crate::insp_widgets::{checkbox_row, section_body};
use crate::inspector_2d::{action, number, pair, picker};
use crate::menu_engine::{MenuEntry, item};
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode, SpriteImportSettings};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::{Path, PathBuf};

const TYPES: &[&str] = &["Sprite (2D and UI)", "Default (3D BC7)", "Normal Map (BC5)"];
const FILTERS: &[&str] = &["Linear", "Nearest"];
const PIVOTS: &[&str] = &["Bottom Left", "Bottom Center", "Bottom Right", "Middle Left", "Center", "Middle Right", "Top Left", "Top Center", "Top Right"];
pub(crate) const VIEW_ID: u32 = 3;

pub(crate) struct SpriteImportDraft {
    path: PathBuf,
    importer: ImporterKind,
    settings: SpriteImportSettings,
}

impl SpriteImportDraft {
    fn load(path: &Path) -> Self {
        let meta = crate::canvas_preview::asset_meta(path);
        let importer = meta.as_ref().map_or(ImporterKind::Sprite, |m| match m.importer {
            ImporterKind::TextureColor | ImporterKind::TextureNormal => m.importer,
            _ => ImporterKind::Sprite,
        });
        let settings = meta.map_or_else(SpriteImportSettings::default, |m| m.sprite);
        Self { path: path.to_owned(), importer, settings }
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
    let body = section_body(tree, "SpriteImporterBody");
    tree.add_child(root, body);
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let header = crate::kit::text(tree, "SpriteImporterName", &filename, 13.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(body, header);
    let settings = draft.settings;
    if let Ok((px, py)) = image::image_dimensions(path) {
        let format = if settings.srgb { "sRGB" } else { "Linear" };
        let scale = settings.pixels_per_unit.max(1.0);
        let detail = format!("{px} × {py} px · {format}  /  {:.2} × {:.2} u", px as f32 / scale, py as f32 / scale);
        let banner = crate::kit::text(tree, "SpriteImporterDimensions", &detail, 11.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(body, banner);
    }
    let type_name = match draft.importer { ImporterKind::TextureColor => TYPES[1], ImporterKind::TextureNormal => TYPES[2], _ => TYPES[0] };
    picker(tree, state, body, "SpriteTexTypePickBtn", "Texture Type", type_name);
    number(tree, state, body, "ImportPpu", "Pixels Per Unit", settings.pixels_per_unit);
    picker(tree, state, body, "SpriteFilterPickBtn", "Filter Mode", FILTERS[usize::from(settings.filter_mode == SpriteFilterMode::Nearest)]);
    let pivot_name = (0..9).find(|i| settings.pivot == pivot(*i)).map_or("Custom", |i| PIVOTS[i]);
    picker(tree, state, body, "SpritePivotPickBtn", "Pivot", pivot_name);
    pair(tree, state, body, ["ImportPivotX", "ImportPivotY"], "Pivot X / Y", settings.pivot);
    checkbox_row(tree, body, "SpriteSrgbToggle", "sRGB Color", settings.srgb);
    let buttons = crate::kit::row(tree, "SpriteImporterActions", 30.0, 6.0, [0.0; 2]);
    action(tree, state, buttons, "SpriteImportRevertBtn", "Revert");
    action(tree, state, buttons, "SpriteImportApplyBtn", "Apply");
    tree.add_child(body, buttons);
    let preview = tree.spawn("SpritePreviewBox", WidgetKind::ViewportSlot { view_id: VIEW_ID, title: "Sprite Preview".into() }, UiStyle {
        width: Some((w - 30.0).max(32.0)), height: Some(180.0), fill_color: pk::INPUT, flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(body, preview);
    root
}

fn pivot(index: usize) -> [f32; 2] { [(index % 3) as f32 * 0.5, (index / 3) as f32 * 0.5] }

pub(crate) fn draft_settings(state: &EditorState, path: &Path) -> SpriteImportSettings {
    state.sprite_import.as_ref().filter(|draft| draft.path == path).map_or_else(|| SpriteImportDraft::load(path).settings, |draft| draft.settings)
}

pub(crate) fn picker_entries(id: &str) -> Option<Vec<MenuEntry>> {
    let values = match id { "SpriteTexTypePickBtn" => TYPES, "SpriteFilterPickBtn" => FILTERS, "SpritePivotPickBtn" => PIVOTS, _ => return None };
    Some(values.iter().enumerate().map(|(i, value)| item(format!("SpriteImportPick_{id}_{i}"), None, *value, "")).collect())
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState) -> bool {
    let Some(path) = state.selected_asset.clone().filter(|path| crate::canvas_ops::image_asset(path)) else { return false };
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
        let Some(draft) = state.sprite_import.as_ref().filter(|draft| draft.path == path) else { return true };
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let mut meta = AssetMeta::load_or_create(&path, &state.rel_path(&path), ImporterKind::Sprite)?;
            meta.importer = draft.importer;
            meta.sprite = draft.settings;
            meta.texture.srgb = draft.settings.srgb && draft.importer != ImporterKind::TextureNormal;
            meta.texture.normal_map = draft.importer == ImporterKind::TextureNormal;
            let content = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default())?;
            crate::scene_document::atomic_write(&AssetMeta::sidecar_path(&path), content.as_bytes())?;
            Ok(())
        })();
        match result {
            Ok(()) => { state.sprite_import = None; state.log("INFO", format!("Applied Sprite import settings to {}", state.rel_path(&path))); }
            Err(err) => state.log("ERR", format!("Sprite import settings: {err}")),
        }
        return true;
    }
    let choice = name.strip_prefix("SpriteImportPick_").and_then(|rest| rest.rsplit_once('_')).and_then(|(picker, index)| Some((picker, index.parse::<usize>().ok()?)));
    if name != "SpriteSrgbToggle" && choice.is_none() { return false; }
    let draft = draft_mut(state, &path);
    match choice {
        Some(("SpriteTexTypePickBtn", index)) => {
            draft.importer = [ImporterKind::Sprite, ImporterKind::TextureColor, ImporterKind::TextureNormal][index.min(2)];
        }
        Some(("SpriteFilterPickBtn", index)) => { draft.settings.filter_mode = if index == 1 { SpriteFilterMode::Nearest } else { SpriteFilterMode::Linear }; }
        Some(("SpritePivotPickBtn", index)) => { draft.settings.pivot = pivot(index.min(8)); }
        _ => draft.settings.srgb = !draft.settings.srgb,
    }
    true
}

pub(crate) fn commit_field(state: &mut EditorState, field: &str) -> bool {
    if !field.starts_with("Import") { return false; }
    if let Some(path) = state.selected_asset.clone()
        && let Ok(value) = state.numeric_draft.trim().parse::<f32>() && value.is_finite()
    {
        let draft = draft_mut(state, &path);
        match field {
            "ImportPpu" => draft.settings.pixels_per_unit = value.clamp(1.0, 100000.0),
            "ImportPivotX" => draft.settings.pivot[0] = value.clamp(0.0, 1.0),
            "ImportPivotY" => draft.settings.pivot[1] = value.clamp(0.0, 1.0),
            _ => {}
        }
    }
    true
}

fn draft_mut<'a>(state: &'a mut EditorState, path: &Path) -> &'a mut SpriteImportDraft {
    if state.sprite_import.as_ref().is_none_or(|draft| draft.path != path) {
        state.sprite_import = Some(SpriteImportDraft::load(path));
    }
    state.sprite_import.as_mut().unwrap()
}
