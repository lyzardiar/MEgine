//! Animated Tile entry points and the shared Tile creation payload.

use crate::{state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use crate::inspector_panel::tile_inspector_actions::{PLAY_NOTICE, picker};
use me_asset::{ImporterKind, SpriteKey, TileAnimation, TileAnimationFrame, TileAsset};
use std::path::Path;

pub(crate) struct Mode { slices: Vec<u32> }

pub(crate) fn sprite_ids(path: &Path) -> Vec<u32> {
    let Some(meta) = crate::canvas_preview::asset_meta(path).filter(|meta| meta.importer == ImporterKind::Sprite) else { return Vec::new() };
    let mut ids: Vec<_> = meta.sprite.slices.iter().map(|slice| slice.id).collect();
    ids.sort_unstable();
    if ids.is_empty() { ids.push(0); }
    ids
}

pub(crate) fn active(state: &EditorState) -> bool { state.tile_asset_draft.creation.is_some() }

pub(crate) fn reset(state: &mut EditorState) { state.tile_asset_draft.creation = None; }

fn asset(state: &EditorState, base: SpriteKey, source: &str) -> TileAsset {
    let mut asset = TileAsset::new(base, source);
    if let Some(mode) = &state.tile_asset_draft.creation {
        let mut animation = TileAnimation::from_base_slice(base.slice_id);
        animation.frames = mode.slices.iter().map(|&sprite_slice_id| TileAnimationFrame { sprite_slice_id, ..Default::default() }).collect();
        asset.animation = Some(animation);
    }
    asset
}

pub(crate) fn confirm(state: &EditorState, folder: &Path, name: &str, key: SpriteKey, source: &str) -> Result<me_asset::TileAssetSource, String> {
    if key.guid.is_zero() { return Err("Choose a Base Sprite".into()); }
    let name = name.trim();
    let name = name.strip_suffix(".tile.ron").unwrap_or(name);
    if name.is_empty() || name.ends_with(['.', ' ']) || name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*']) || name.chars().any(char::is_control) {
        return Err("Enter a valid Tile file name".into());
    }
    let path = state.rel_path(&folder.join(format!("{name}.tile.ron")));
    asset(state, key, source).create(&state.project_root, &path).map_err(|e| e.to_string())
}

pub(crate) fn created(state: &mut EditorState, path: std::path::PathBuf) {
    crate::control_actions::inspect_asset(state, path);
    state.open_dock_panel("inspector", "Inspector", &["lighting", "copilot"]);
    state.inspector_locked = false;
    state.focus_panel = FocusPanel::Inspector;
    state.insp_scroll = 0.0;
}

fn begin(state: &mut EditorState, path: &Path, mut slices: Vec<u32>) {
    if !path.starts_with(&state.assets_root) || slices.is_empty() { return; }
    let truncated = slices.len() > TileAnimation::MAX_FRAMES;
    slices.truncate(TileAnimation::MAX_FRAMES);
    crate::tile_palette::begin_tile(state, path, slices[0]);
    if state.focused_input == FocusedInput::TileCreateName {
        state.tile_asset_draft.creation = Some(Mode { slices });
        if truncated { state.status_message = "Frame count capped at 64".into(); }
    }
}

pub(super) fn pick_source(state: &mut EditorState, path: &Path, slice: u32) {
    let name = crate::tile_palette::tile_create_name(state);
    begin(state, path, vec![slice]);
    if let Some(name) = name { crate::tile_palette::set_tile_create_name(state, name); }
}

pub(crate) fn command(name: &str, state: &mut EditorState) -> bool {
    if name == "TileCreateSpritePick" && active(state) {
        picker::open(state, name);
        return true;
    }
    if name.starts_with("CanvasPick_TileCreateSpritePick_") && active(state) {
        return picker::command(name, state);
    }
    if !matches!(name, "AssetCreate_AnimatedTile" | "AssetCreateAnimTileBtn" | "SpriteSliceCreateAnimTileBtn") { return false; }
    if state.is_playing { state.status_message = PLAY_NOTICE.into(); return true; }
    match name {
        "SpriteSliceCreateAnimTileBtn" => {
            if let Some(draft) = &state.sprite_import {
                if !crate::sprite_slice_editor::applied(draft) { state.status_message = "Apply the Sprite slices before creating an Animated Tile".into(); }
                else {
                    let path = draft.path().to_owned();
                    let slices = crate::sprite_slice_editor::animation_selection(state, draft);
                    begin(state, &path, slices);
                }
            }
        }
        "AssetCreateAnimTileBtn" => if let Some(path) = state.selected_asset.clone() { begin(state, &path, sprite_ids(&path)); },
        _ => {
            let sprite = state.selected_asset.as_ref().filter(|path| !sprite_ids(path).is_empty()).cloned().or_else(|| {
                state.asset_index.iter().filter(|e| !e.is_dir && e.path.parent() == Some(state.current_dir.as_path()) && !sprite_ids(&e.path).is_empty())
                    .min_by_key(|e| &e.path).map(|e| e.path.clone())
            });
            if let Some(path) = sprite {
                let ids = sprite_ids(&path);
                let slice = if state.selected_asset.as_ref() == Some(&path) && ids.contains(&state.project_sprite_slice) { state.project_sprite_slice } else { ids[0] };
                begin(state, &path, vec![slice]);
            } else {
                crate::tile_palette::begin_empty_tile(state);
                state.tile_asset_draft.creation = Some(Mode { slices: Vec::new() });
            }
        }
    }
    true
}

pub(crate) fn escape(state: &mut EditorState) -> bool {
    if active(state) && state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some("TileCreateSpritePick") {
        state.close_menus();
        state.focused_input = FocusedInput::TileCreateName;
        return true;
    }
    false
}
