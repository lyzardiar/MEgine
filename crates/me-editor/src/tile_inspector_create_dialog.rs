//! Animated Tile adapters for the existing TileCreate modal.

use super::{EditorState, FocusedInput, TileRef, assets};

pub(crate) fn tile_sprite_details(state: &EditorState, key: me_asset::SpriteKey, path: &str) -> Option<(me_asset::SpriteKey, String, String)> {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    catalog.sprite_details(key, path)
}

pub(crate) fn begin_tile(state: &mut EditorState, path: &std::path::Path, slice: u32) { assets::begin(state, path, slice); }

pub(crate) fn begin_empty_tile(state: &mut EditorState) {
    let folder = if state.current_dir.starts_with(&state.assets_root) && state.current_dir.is_dir() { state.current_dir.clone() } else { state.assets_root.clone() };
    state.close_menus();
    state.tile_palette.replace_text = true;
    state.tile_palette.create = Some(assets::CreateTile { key: me_asset::SpriteKey { guid: Default::default(), slice_id: 0 }, source_path: String::new(), slice_name: String::new(), folder, name: "Animated Tile".into(), error: None, animation: None });
    state.focused_input = FocusedInput::TileCreateName;
}

pub(crate) fn tile_create_name(state: &EditorState) -> Option<(String, std::path::PathBuf)> {
    let draft = state.tile_palette.create.as_ref()?;
    Some((draft.name.clone(), draft.folder.clone()))
}

pub(crate) fn set_tile_create_name(state: &mut EditorState, (name, folder): (String, std::path::PathBuf)) {
    if let Some(draft) = &mut state.tile_palette.create { draft.name = name; draft.folder = folder; }
}

pub(super) fn cancel_create(state: &mut EditorState) {
    crate::inspector_panel::tile_inspector_actions::creation::reset(state);
    assets::cancel(state);
}

pub(super) fn confirm_create(state: &mut EditorState) {
    use crate::inspector_panel::tile_inspector_actions::creation;
    if !creation::active(state) { assets::create(state); return; }
    if state.is_playing { cancel_create(state); return; }
    let Some(draft) = &state.tile_palette.create else { return; };
    match creation::confirm(state, &draft.folder, &draft.name, draft.key, &draft.source_path) {
        Ok(source) => {
            cancel_create(state);
            state.refresh_assets();
            state.tile_palette.chosen = Some(TileRef { tile_guid: source.meta.guid, tile_path: source.relative });
            creation::created(state, source.path);
        }
        Err(e) => {
            state.tile_palette.create.as_mut().unwrap().error = Some(e);
            state.focused_input = FocusedInput::TileCreateName;
        }
    }
}
