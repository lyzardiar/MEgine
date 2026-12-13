//! Project picker and asset-only operations for Normal Map.

use super::{Preview, PreviewMode, PICK, RESET};
use crate::{canvas_ops::image_asset, canvas_preview::asset_meta, menu_engine::{MenuEntry, item}, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_asset::{AssetMeta, ImporterKind, SpriteImportSettings};
use me_base::AssetGuid;
use std::path::{Path, PathBuf};
use winit::keyboard::KeyCode;

mod status;
pub(crate) use status::*;

const SEARCH: &str = "SpriteNormalPickerSearch";
const CHOICE: &str = "SpriteNormalChoice_";
const PAGE: usize = 12;

pub(crate) fn picker_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(PICK)
}

fn open(state: &mut EditorState) {
    state.canvas_picker = Some(PICK.into());
    state.canvas_picker_page = 0;
    state.sprite_normal_search.clear();
    state.open_menu = OpenMenu::CanvasPicker;
}

pub(crate) fn keep_menu(state: &EditorState, id: &str) -> bool {
    picker_open(state) && matches!(id, SEARCH | "CanvasPickerNext" | "CanvasPickerPrevious")
}

pub(crate) fn choice_name(state: &EditorState, row: usize) -> String {
    format!("{CHOICE}{}~{row}", state.asset_index_revision)
}

pub(crate) fn picker_entries(state: &EditorState) -> Option<Vec<MenuEntry>> {
    if !picker_open(state) { return None; }
    let albedo = state.selected_asset.as_deref()?;
    let own_guid = asset_meta(albedo).map(|meta| meta.guid);
    let query = state.sprite_normal_search.trim().to_lowercase();
    let mut choices: Vec<_> = state.asset_index.iter().enumerate().filter_map(|(index, entry)| {
        if entry.is_dir || entry.path == albedo || !image_asset(&entry.path) { return None; }
        let relative = state.rel_path(&entry.path);
        if !relative.to_lowercase().contains(&query) || own_guid.is_some_and(|guid| asset_meta(&entry.path).is_some_and(|m| m.guid == guid)) { return None; }
        Some((index, relative))
    }).collect();
    choices.sort_by_cached_key(|(_, path)| path.to_lowercase());
    let page = state.canvas_picker_page.min(choices.len().saturating_sub(1) / PAGE);
    let mut entries = vec![item(format!("{CHOICE}none"), None, "None (Unpaired)", ""),
        item(SEARCH, Some(me_ui::icons::lucide::SEARCH), if query.is_empty() { "Search textures…".into() } else { state.sprite_normal_search.clone() }, "")];
    entries.extend(choices.iter().skip(page * PAGE).take(PAGE).map(|(i, label)| item(choice_name(state, *i), None, label, "")));
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if (page + 1) * PAGE < choices.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    Some(entries)
}

pub(crate) fn picker_key(state: &mut EditorState, code: Option<KeyCode>, input: Option<&str>, ctrl: bool, alt: bool) -> bool {
    if !picker_open(state) { return false; }
    match code {
        Some(KeyCode::Tab | KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Enter) => return false,
        Some(KeyCode::Escape) => state.close_menus(),
        Some(KeyCode::Backspace) if !ctrl && !alt => { state.sprite_normal_search.pop(); state.canvas_picker_page = 0; }
        Some(KeyCode::KeyA) if ctrl => { state.sprite_normal_search.clear(); state.canvas_picker_page = 0; }
        _ if !ctrl && !alt => if let Some(text) = input { picker_text(state, text); },
        _ => {}
    }
    true
}

pub(crate) fn picker_text(state: &mut EditorState, text: &str) -> bool {
    if !picker_open(state) { return false; }
    state.sprite_normal_search.extend(text.chars().filter(|ch| !ch.is_control()));
    state.canvas_picker_page = 0;
    true
}

fn selected(state: &EditorState) -> Option<PathBuf> {
    (!state.inspector_locked && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets | FocusPanel::SpriteAssetInspector)).then_some(())?;
    state.selected_asset.as_ref().filter(|path| image_asset(path)).cloned()
}

fn set_binding(state: &mut EditorState, albedo: &Path, guid: Option<AssetGuid>, relative: &str) -> bool {
    let Some(draft) = super::super::draft_mut(state, albedo).filter(|draft| draft.importer == ImporterKind::Sprite) else { return false; };
    if draft.settings.normal_map_guid == guid && draft.settings.normal_map_path == relative { return true; }
    draft.checkpoint();
    draft.settings.normal_map_guid = guid;
    draft.settings.normal_map_path = relative.into();
    true
}

pub(crate) fn bind(state: &mut EditorState, albedo: &Path, path: &Path) -> bool {
    if state.is_playing || !super::super::is_sprite(state, albedo) || path == albedo || !image_asset(path) || !safe_image(state, path) { return false; }
    let relative = state.rel_path(path);
    let own = asset_meta(albedo).map(|m| m.guid).unwrap_or_else(|| AssetMeta::for_path(&state.rel_path(albedo), ImporterKind::Sprite).guid);
    let imported = AssetMeta::sidecar_path(path).is_file();
    let meta = match if imported { AssetMeta::read(path, &relative, ImporterKind::Sprite) }
        else { Ok(AssetMeta::for_path(&relative, ImporterKind::Sprite)) }
    {
        Ok(meta) if !meta.guid.is_zero() && meta.guid != own => meta,
        Ok(_) => return false,
        Err(error) => { state.log("WARN", error.to_string()); return false; }
    };
    set_binding(state, albedo, Some(meta.guid), &relative)
}

pub(crate) fn drop_texture(state: &mut EditorState, path: &Path) {
    if let Some(albedo) = selected(state) { bind(state, &albedo, path); }
}

pub(crate) fn history(state: &mut EditorState, redo: bool) -> bool {
    if state.is_playing || state.focused_input != FocusedInput::None { return false; }
    let Some(path) = selected(state) else { return false; };
    if let Some(draft) = state.sprite_import.as_mut().filter(|draft| draft.path() == path) {
        draft.step_history(redo);
        return true;
    }
    super::super::is_sprite(state, &path)
}

pub(crate) fn canonicalize(state: &EditorState, albedo: &Path, settings: &mut SpriteImportSettings) {
    if let Some(path) = resolve(state, albedo, settings) { settings.normal_map_path = state.rel_path(&path); }
}

pub(crate) fn command(name: &str, state: &mut EditorState, albedo: &Path) -> bool {
    if state.is_playing && !name.starts_with("Seg_SpritePreviewMode_") && name != RESET && name != "SpriteNormalPingBtn" { return false; }
    if let Some(choice) = name.strip_prefix(CHOICE) {
        if choice == "none" { set_binding(state, albedo, None, ""); }
        else if let Some((revision, row)) = choice.split_once('~')
            && revision.parse::<u64>().ok() == Some(state.asset_index_revision)
            && let Some(path) = row.parse::<usize>().ok().and_then(|row| state.asset_index.get(row))
                .filter(|entry| !entry.is_dir).map(|entry| entry.path.clone())
        {
            bind(state, albedo, &path);
        }
        return true;
    }
    match name {
        PICK | "Btn_SpriteNormalPickMatching" | "Btn_SpriteNormalRebind" => open(state),
        SEARCH => {}
        "SpriteNormalClearBtn" | "Btn_SpriteNormalClearSize" | "Btn_SpriteNormalClearMissing" => { set_binding(state, albedo, None, ""); }
        "SpriteNormalPingBtn" | "Btn_SpriteNormalLocateSize" => {
            if let Some(path) = resolve(state, albedo, &super::super::draft_settings(state, albedo)) { crate::tile_palette::reveal_path(state, path); }
        }
        "Btn_SpriteNormalOpenAtlas" => {
            if let Binding::SourceFallback { atlas, .. } = for_importer(state, albedo, &super::super::draft_settings(state, albedo)) { crate::sprite_draft_leave::reveal_asset(state, atlas); }
        }
        "Btn_SpriteNormalFixLinear" => {
            let settings = super::super::draft_settings(state, albedo);
            if let Binding::Color { path, .. } = for_importer(state, albedo, &settings) {
                if let Err(error) = fix_linear(state, &path, settings.normal_map_guid) { state.log("ERR", error.to_string()); }
            }
        }
        "Seg_SpritePreviewMode_Albedo" => state.sprite_normal_preview.mode = PreviewMode::Albedo,
        "Seg_SpritePreviewMode_Normal" => state.sprite_normal_preview.mode = PreviewMode::Normal,
        "Seg_SpritePreviewMode_LitOrbit" => state.sprite_normal_preview.mode = PreviewMode::LitOrbit,
        RESET => {
            let initial = Preview::default();
            state.sprite_normal_preview.angle = initial.angle;
            state.sprite_normal_preview.height = initial.height;
        }
        _ => return false,
    }
    true
}
