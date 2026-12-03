//! Shared RuleTile creation dialog actions.

use super::{command, edit_rules, sprite};
use crate::inspector_2d_actions::handle_command;
use crate::state::{EditorState, FocusedInput, OpenMenu};
use me_app::App;
use me_asset::{RuleTileAsset, RuleTileBaseRef, RuleTileVariantAsset, SpriteKey};
use std::path::PathBuf;
use winit::event::MouseButton;

pub(crate) struct CreateDialog {
    pub folder: PathBuf,
    pub sprite: Option<(SpriteKey, String)>,
    pub variant: bool,
    pub base: Option<RuleTileBaseRef>,
    pub name: String,
    pub error: Option<String>,
}

pub(super) fn begin(state: &mut EditorState, name: &str) {
    let variant = name == "AssetCreate_RuleTileVariant";
    let requested = if name == "SpriteSliceCreateRuleTileBtn" {
        state.sprite_import.as_ref().filter(|draft| draft.selected_slice != 0).and_then(|draft| sprite(state, draft.path(), draft.selected_slice))
    } else { state.selected_asset.as_deref().and_then(|path| sprite(state, path, 0)) };
    let picked = requested.filter(|_| !variant).or_else(|| {
        if name != "AssetCreate_RuleTile" { return None; }
        crate::inspector_2d_actions::sprite_choices(state).into_iter().filter(|(_, slice, _)| *slice == 0)
            .find_map(|(index, _, _)| sprite(state, &state.asset_index[index].path, 0))
    });
    let folder = if state.current_dir.starts_with(&state.assets_root) && state.current_dir.is_dir() { state.current_dir.clone() } else { state.assets_root.clone() };
    let (sprite, name) = picked.map_or((None, if variant { "New Rule Tile Variant".into() } else { "New Rule Tile".into() }), |(key, path, name)| (Some((key, path)), name));
    let base = variant.then(|| {
        let path = state.selected_asset.as_deref().filter(|path| RuleTileAsset::is_asset_path(path))?;
        let relative = state.rel_path(path);
        crate::tile_palette::with_tile_assets(state, |index| index.iter_rule_tiles().find(|source| source.relative == relative)
            .map(|source| RuleTileBaseRef { guid: source.meta.guid, path: source.relative.clone() })).flatten()
    }).flatten();
    state.close_menus();
    state.rule_tile.create = Some(CreateDialog { folder, sprite, variant, base, name, error: None });
    state.focused_input = FocusedInput::RuleTileCreateName;
    state.rule_tile.replace = true;
}

pub(crate) fn cancel(state: &mut EditorState) {
    state.rule_tile.create = None;
    state.focused_input = FocusedInput::None;
    state.close_menus();
}

pub(super) fn create(state: &mut EditorState) {
    let Some(dialog) = &state.rule_tile.create else { return };
    let result = (|| {
        let extension = if dialog.variant { ".ruletilevariant.ron" } else { ".ruletile.ron" };
        let name = dialog.name.trim();
        let name = name.len().checked_sub(extension.len()).filter(|&end| {
            name.get(end..).is_some_and(|suffix| suffix.eq_ignore_ascii_case(extension))
        }).map_or(name, |end| &name[..end]);
        let device = name.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ["COM", "LPT"].iter().any(|prefix| device.strip_prefix(prefix).is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")));
        if name.is_empty() || reserved || name.ends_with(['.', ' ']) || name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*']) || name.chars().any(char::is_control) {
            return Err("Enter a valid Rule Tile file name".into());
        }
        let path = state.rel_path(&dialog.folder.join(format!("{name}{extension}")));
        if dialog.variant {
            let base = dialog.base.clone().ok_or("Choose a Base Rule Tile before creating a variant")?;
            let source = RuleTileVariantAsset::new(base).create(&state.project_root, &path).map_err(|error| error.to_string())?;
            return Ok((source.path, None));
        }
        let (key, source) = dialog.sprite.as_ref().ok_or("Choose a default Sprite before creating a Rule Tile")?;
        let source = RuleTileAsset::new(*key, source).create(&state.project_root, &path).map_err(|error| error.to_string())?;
        Ok((source.path, Some(me_ecs::tilemap::TileRef { tile_guid: source.meta.guid, tile_path: source.relative })))
    })();
    match result {
        Ok((path, reference)) => {
            cancel(state);
            state.refresh_assets();
            if let Some(reference) = reference { crate::tile_palette::choose_created_rule(state, reference); }
            edit_rules(state, path);
        }
        Err(error) => {
            state.rule_tile.create.as_mut().unwrap().error = Some(error);
            state.focused_input = FocusedInput::RuleTileCreateName;
        }
    }
}

pub(crate) fn press(button: MouseButton, name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.rule_tile.create.is_none() { return button == MouseButton::Left && crate::rule_tile_variant::command(name, state, app); }
    if button == MouseButton::Left && !create_press(name, state, app) && state.open_menu == OpenMenu::CanvasPicker && matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious") {
        handle_command(name, state, app);
    }
    true
}

fn create_press(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if matches!(name, "RuleTileCreateBackdrop" | "RuleTileCreateDialog" | "ActivePopoverMenu") {
        if state.open_menu != OpenMenu::None && name != "ActivePopoverMenu" { state.close_menus(); state.focused_input = FocusedInput::RuleTileCreateName; }
        return true;
    }
    let handled = command(name, state, app);
    if handled && name.starts_with("CanvasPick_RuleTileCreate") { state.close_menus(); }
    handled
}
