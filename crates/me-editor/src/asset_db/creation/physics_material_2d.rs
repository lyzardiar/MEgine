//! Project creation, presentation and selection for shared Physics Material 2D assets.

use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{AssetTypeFilter, EditorState, FocusPanel};
use me_app::App;
use me_asset::{
    AssetMeta, ImporterKind,
    physics_material_2d::{PHYSICS_MATERIAL_2D_EXTENSION, PhysicsMaterial2DAsset, encode, is_material_path},
};
use me_ui::icons::lucide as ic;
use std::{io::ErrorKind, path::{Path, PathBuf}};

pub(crate) const COMMAND: &str = "AssetCreate_PhysicsMaterial2D";
pub(crate) const LABEL: &str = "Physics Material 2D";
const STEM: &str = "New Physics Material 2D";
const PLAY_NOTICE: &str = "Read-only while playing";

pub(crate) fn menu_entry(is_playing: bool) -> MenuEntry {
    item_ex(COMMAND, Some(ic::SHAPES), LABEL, if is_playing { PLAY_NOTICE } else { "" }, !is_playing, false)
}

/// The picker uses the same paired publication without leaving the inspected entity.
pub(crate) fn create(state: &mut EditorState, app: &mut App) -> Result<PathBuf, String> {
    if state.is_playing { return Err(PLAY_NOTICE.into()); }
    let folder = &state.current_dir;
    let (folder, pins) = match super::pin_folder(state, folder) {
        Ok(pins) => (folder.clone(), pins),
        Err(_) => (state.assets_root.clone(), super::pin_folder(state, &state.assets_root).map_err(|e| e.to_string())?),
    };
    let bytes = encode(&PhysicsMaterial2DAsset::default())?;
    for index in 0..u32::MAX {
        let stem = if index == 0 { STEM.to_owned() } else { format!("{STEM} {index}") };
        let path = folder.join(format!("{stem}{PHYSICS_MATERIAL_2D_EXTENSION}"));
        if super::occupied(&path).map_err(|e| e.to_string())?
            || super::occupied(&AssetMeta::sidecar_path(&path)).map_err(|e| e.to_string())?
        {
            continue;
        }
        match super::create(state, &path, &bytes, ImporterKind::PhysicsMaterial2D) {
            Ok(()) => {
                drop(pins);
                state.refresh_assets();
                crate::physics_material_2d::refresh(state, app);
                return Ok(path);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("No available Physics Material 2D name".into())
}

pub(crate) fn create_and_select(state: &mut EditorState, app: &mut App) {
    use crate::state::audio::importer::{Deferred, guard};
    if !state.is_playing && guard(state, Deferred::Command(COMMAND.into())) { return; }
    let path = match create(state, app) {
        Ok(path) => path,
        Err(error) => {
            state.log("WARN", error);
            return;
        }
    };
    crate::project_panel::hit::Context::asset(path.clone(), false, [0.0; 2]).select(state, app);
    if state.selected_asset.as_ref() != Some(&path) { return; }
    state.open_folder(path.parent().expect("material asset directory").to_owned());
    state.project_search.clear();
    if !matches!(state.project_type_filter, AssetTypeFilter::All | AssetTypeFilter::Materials) {
        state.project_type_filter = AssetTypeFilter::All;
    }
    state.focus_panel = FocusPanel::Project;
    state.insp_scroll = 0.0;
    let cursor = crate::project_panel::rows::Cursor::Asset(path);
    crate::project_panel::selection::clear(state);
    state.project_keyboard_cursor = Some(cursor);
    state.script_ui.project_reveal.set(true);
}

pub(crate) fn diagnostic(state: &EditorState, path: &Path) -> Option<String> {
    if !is_material_path(path) { return None; }
    match crate::physics_material_2d::index(state).as_ref() {
        Ok(index) => index.resolve(None, &state.rel_path(path)).err(),
        Err(error) => Some(error.clone()),
    }
}

pub(crate) fn hover_status(state: &EditorState) -> Option<String> {
    let row = state.hovered.strip_prefix("ProjItem_")?.parse::<usize>().ok()?;
    let item = state.project_item(row)?;
    if item.is_dir { return None; }
    diagnostic(state, &item.path)
}
