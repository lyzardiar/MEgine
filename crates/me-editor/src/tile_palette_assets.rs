//! Tile authoring, identity resolution and Project integration for Tile Palette.

use crate::{menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteKey, TileAsset, TileAssetIndex};
use me_asset::{ResolvedTileAsset, RuleTileAsset, RuleTileSpriteRef};
use me_base::AssetGuid;
use me_ecs::tilemap::TileRef;
use std::{collections::HashMap, path::{Path, PathBuf}};

#[derive(Default)]
pub(super) struct Catalog {
    revision: Option<u64>,
    pub(super) tiles: Option<TileAssetIndex>,
    sprites: Option<SpriteAssetIndex>,
    atlases: Option<SpriteAtlasCatalog>,
    atlas_paths: Vec<(AssetGuid, PathBuf)>,
    pages: HashMap<(AssetGuid, u32), bool>,
    sources: HashMap<(AssetGuid, String), TileDetails>,
    entries: Vec<TileRef>,
    sprite_details_cache: HashMap<(SpriteKey, String), Option<(SpriteKey, String, String)>>,
}

#[derive(Clone)]
pub(super) struct TileDetails {
    pub source: Option<(SpriteKey, String, String)>,
    pub error: Option<String>,
    pub fallback: Option<PathBuf>,
    pub rule: Option<(usize, usize, String)>,
    pub source_error: Option<String>,
}

impl Catalog {
    pub(super) fn update(&mut self, state: &EditorState) {
        if self.revision == Some(state.asset_index_revision) { return; }
        self.revision = Some(state.asset_index_revision);
        self.tiles = TileAssetIndex::scan(&state.project_root).ok();
        self.sprites = SpriteAssetIndex::scan(&state.project_root).ok();
        self.atlases = self.sprites.as_ref().and_then(|sprites| SpriteAtlasCatalog::open(&state.project_root, sprites).ok());
        self.atlas_paths = state.asset_index.iter().filter(|entry| SpriteAtlas::is_asset_path(&entry.path))
            .filter_map(|entry| Some((AssetMeta::read(&entry.path, "", ImporterKind::SpriteAtlas).ok()?.guid, entry.path.clone()))).collect();
        self.pages.clear();
        self.sources.clear();
        self.sprite_details_cache.clear();
        self.entries = state.asset_index.iter().filter(|entry| !entry.is_dir)
            .filter_map(|entry| {
                let rule = RuleTileAsset::is_asset_path(&entry.path);
                if !rule && !TileAsset::is_asset_path(&entry.path) { return None; }
                let importer = if rule { ImporterKind::RuleTile } else { ImporterKind::Tile };
                let meta = AssetMeta::read(&entry.path, "", importer).ok()?;
                if meta.importer != importer || meta.guid.is_zero() { return None; }
                let relative = state.rel_path(&entry.path);
                Some(TileRef { tile_guid: meta.guid, tile_path: relative })
            }).collect();
        self.entries.sort_by(|a, b| tile_name(&a.tile_path).to_lowercase().cmp(&tile_name(&b.tile_path).to_lowercase()).then_with(|| a.tile_path.cmp(&b.tile_path)));
        let mut seen = std::collections::HashSet::new();
        self.entries.retain(|entry| seen.insert(entry.tile_guid));
    }

    pub(super) fn reference(&self, reference: &TileRef) -> TileRef {
        let path = match self.tiles.as_ref().and_then(|tiles| tiles.resolve_tile(reference.tile_guid, &reference.tile_path).ok()) {
            Some(ResolvedTileAsset::Static(tile)) => tile.source.relative.clone(),
            Some(ResolvedTileAsset::Rule(tile)) => tile.source.relative.clone(),
            None => reference.tile_path.clone(),
        };
        TileRef { tile_guid: reference.tile_guid, tile_path: path }
    }

    pub(super) fn entries(&self, filter: &str) -> Vec<TileRef> {
        let filter = filter.trim().to_lowercase();
        self.entries.iter().filter(|entry| entry.tile_path.to_lowercase().contains(&filter)).cloned().collect()
    }

    pub(super) fn empty(&self) -> bool { self.entries.is_empty() }

    pub(super) fn details(&mut self, reference: &TileRef) -> TileDetails {
        let key = (reference.tile_guid, reference.tile_path.clone());
        let mut details = if let Some(cached) = self.sources.get(&key) { cached.clone() } else {
            let details = self.source_details(reference);
            self.sources.insert(key, details.clone());
            details
        };
        if let Some((key, _, _)) = &details.source {
            details.fallback = self.atlas_fallback(*key);
        }
        if details.fallback.is_none() && details.rule.is_some() {
            let outputs: Vec<_> = self.rule(reference.tile_guid, &reference.tile_path).into_iter()
                .flat_map(|asset| asset.sprite_dependencies().map(|output| (output.sprite, output.sprite_path.to_owned()))).collect();
            details.fallback = outputs.into_iter().find_map(|(key, path)| self.sprite_details(key, &path).and_then(|_| self.atlas_fallback(key)));
        }
        details
    }

    fn source_details(&self, reference: &TileRef) -> TileDetails {
        let mut details = TileDetails { source: None, error: None, fallback: None, rule: None, source_error: None };
        if RuleTileAsset::is_asset_path(Path::new(&reference.tile_path)) || self.rule(reference.tile_guid, &reference.tile_path).is_ok() {
            let asset = match self.rule(reference.tile_guid, &reference.tile_path) {
                Ok(asset) => asset,
                Err(error) => { details.error = Some(error); return details; }
            };
            details.rule = Some((asset.rules.iter().filter(|rule| rule.enabled).count(), asset.rules.len(), asset.match_group.clone()));
            let key = asset.default_sprite_key();
            details.source = self.read_sprite_details(key, &asset.default_sprite_path);
            if details.source.is_none() { details.source_error = Some(format!("⊗ Missing Default Slice #{} · {}", key.slice_id, asset.default_sprite_path)); }
            return details;
        }
        let Some(tiles) = &self.tiles else {
            details.error = Some("Tile asset index is unavailable".into());
            return details;
        };
        let tile = match tiles.resolve(reference.tile_guid, &reference.tile_path) {
            Ok(tile) => &tile.source.asset,
            Err(error) => { details.error = Some(error.to_string()); return details; }
        };
        let result = self.sprites.as_ref().ok_or_else(|| "Sprite asset index is unavailable".to_owned())
            .and_then(|sprites| tile.resolve_sprite(sprites).map_err(|error| error.to_string()));
        match result {
            Ok(sprite) => {
                let name = if sprite.key.slice_id == 0 { "Whole Sprite" } else {
                    sprite.source.meta.sprite.slices.iter().find(|slice| slice.id == sprite.key.slice_id).map_or("Slice", |slice| &slice.name)
                };
                details.source = Some((sprite.key, sprite.source.relative.clone(), name.into()));

            }
            Err(error) => details.error = Some(format!("Sprite {} #{} · {} · {error}", tile.sprite_guid, tile.sprite_slice_id, tile.sprite_path)),
        }
        details
    }

    pub(super) fn rule(&self, guid: AssetGuid, hint: &str) -> Result<&RuleTileAsset, String> {
        self.tiles.as_ref().ok_or("Tile asset index is unavailable")?.resolve_rule_tile(guid, hint)
            .map(|tile| &tile.source.asset).map_err(|error| error.to_string())
    }

    pub(super) fn default_key(&self, guid: AssetGuid, path: &str) -> Option<SpriteKey> {
        if let Ok(asset) = self.rule(guid, path) { return Some(asset.default_sprite_key()); }
        self.tiles.as_ref()?.resolve(guid, path).ok().map(|tile| tile.source.asset.sprite_key())
    }

    pub(super) fn sprite_details(&mut self, key: SpriteKey, path: &str) -> Option<(SpriteKey, String, String)> {
        let cache_key = (key, path.to_owned());
        if let Some(cached) = self.sprite_details_cache.get(&cache_key) { return cached.clone(); }
        let details = self.read_sprite_details(key, path);
        self.sprite_details_cache.insert(cache_key, details.clone());
        details
    }

    fn read_sprite_details(&self, key: SpriteKey, path: &str) -> Option<(SpriteKey, String, String)> {
        let source = RuleTileSpriteRef { rule_id: None, rule_index: None, sprite: key, sprite_path: path }.resolve(self.sprites.as_ref()?).ok()?.source;
        let name = if key.slice_id == 0 { "Whole Sprite" } else { &source.meta.sprite.slices.iter().find(|slice| slice.id == key.slice_id)?.name };
        Some((key, source.relative.clone(), name.into()))
    }

    pub(super) fn atlas_fallback(&mut self, sprite: SpriteKey) -> Option<PathBuf> {
        let atlases = self.atlases.as_ref()?;
        if let Some((manifest, region)) = atlases.lookup(sprite) {
            let key = (manifest.atlas_guid, region.page_index);
            let page = atlases.page_path(manifest, region.page_index)?;
            let available = page.is_file() && *self.pages.entry(key).or_insert_with(|| atlases.load_page(manifest, region.page_index).is_ok());
            if available { return None; }
            return self.atlas_paths.iter().find(|(guid, _)| *guid == key.0).map(|(_, path)| path.clone());
        }
        self.atlas_paths.iter().find(|(guid, _)| atlases.manifest(*guid).is_some_and(|manifest| manifest.entries.iter().any(|entry| entry.key == sprite)))
            .map(|(_, path)| path.clone())
    }

    pub(super) fn ping_path(&self, state: &EditorState, reference: &TileRef) -> Option<PathBuf> {
        match self.tiles.as_ref().and_then(|tiles| tiles.resolve_tile(reference.tile_guid, &reference.tile_path).ok()) {
            Some(ResolvedTileAsset::Static(tile)) => return Some(tile.source.path.clone()),
            Some(ResolvedTileAsset::Rule(tile)) => return Some(tile.source.path.clone()),
            None => {}
        }
        let path = state.project_root.join(&reference.tile_path);
        let importer = if RuleTileAsset::is_asset_path(&path) { ImporterKind::RuleTile } else if TileAsset::is_asset_path(&path) { ImporterKind::Tile } else { return None };
        (path.starts_with(&state.assets_root) && path.is_file()
            && AssetMeta::read(&path, "", importer).ok().is_none_or(|meta| meta.guid == reference.tile_guid)).then_some(path)
    }
}

pub(super) fn tile_name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    [".ruletile.ron", ".tile.ron"].into_iter().find_map(|suffix| {
        let end = name.len().checked_sub(suffix.len())?;
        name.get(end..)?.eq_ignore_ascii_case(suffix).then(|| &name[..end])
    }).unwrap_or(name)
}

pub(super) struct CreateTile {
    pub key: SpriteKey,
    pub source_path: String,
    pub slice_name: String,
    pub folder: PathBuf,
    pub name: String,
    pub error: Option<String>,
}

pub(crate) fn project_entry(state: &EditorState) -> Option<MenuEntry> {
    let path = state.selected_asset.as_deref()?;
    let meta = crate::canvas_preview::asset_meta(path)?;
    if meta.importer != ImporterKind::Sprite || !path.starts_with(&state.assets_root) { return None; }
    Some(item_ex("AssetCreateTileBtn", None, "Create Tile…", "", !state.is_playing, false))
}

pub(super) fn begin(state: &mut EditorState, path: &Path, slice_id: u32) {
    if state.is_playing || !path.starts_with(&state.assets_root) { return; }
    let Some(meta) = crate::canvas_preview::asset_meta(path).filter(|meta| meta.importer == ImporterKind::Sprite) else { return };
    let (slice_name, stem) = if slice_id == 0 {
        ("Whole Sprite".into(), path.file_stem().unwrap_or_default().to_string_lossy().into_owned())
    } else {
        let Some(slice) = meta.sprite.slices.iter().find(|slice| slice.id == slice_id) else {
            state.log("WARN", "Apply the Sprite slice before creating a Tile");
            return;
        };
        (slice.name.clone(), slice.name.clone())
    };
    let folder = if state.current_dir.starts_with(&state.assets_root) && state.current_dir.is_dir() { state.current_dir.clone() } else { state.assets_root.clone() };
    state.close_menus();
    state.tile_palette.replace_text = true;
    state.tile_palette.create = Some(CreateTile { key: SpriteKey { guid: meta.guid, slice_id }, source_path: state.rel_path(path), slice_name, folder, name: stem, error: None });
    state.focused_input = FocusedInput::TileCreateName;
}

pub(super) fn cancel(state: &mut EditorState) {
    state.tile_palette.create = None;
    state.focused_input = FocusedInput::None;
    state.close_menus();
}

pub(super) fn create(state: &mut EditorState) {
    if state.is_playing { cancel(state); return; }
    let Some(draft) = &state.tile_palette.create else { return };
    let name = draft.name.trim();
    let name = name.strip_suffix(".tile.ron").unwrap_or(name);
    let result = if name.is_empty() || name.ends_with(['.', ' ']) || name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*']) || name.chars().any(char::is_control) {
        Err("Enter a valid Tile file name".to_owned())
    } else {
        let path = state.rel_path(&draft.folder.join(format!("{name}.tile.ron")));
        TileAsset::new(draft.key, &draft.source_path).create(&state.project_root, &path).map_err(|error| error.to_string())
    };
    match result {
        Ok(source) => {
            cancel(state);
            state.refresh_assets();
            state.tile_palette.chosen = Some(TileRef { tile_guid: source.meta.guid, tile_path: source.relative });
            state.tile_palette.deactivate();
            super::open(state);
        }
        Err(error) => {
            if let Some(draft) = &mut state.tile_palette.create { draft.error = Some(error); }
            state.focused_input = FocusedInput::TileCreateName;
        }
    }
}

pub(super) fn folders(state: &EditorState) -> Vec<MenuEntry> {
    let entries: Vec<_> = state.asset_index.iter().enumerate().filter(|(_, entry)| entry.is_dir && entry.path.starts_with(&state.assets_root)).collect();
    let page = state.canvas_picker_page.min(entries.len().saturating_sub(1) / 12);
    let mut result = vec![item("TileCreateFolderRoot", None, state.rel_path(&state.assets_root), "")];
    result.extend(entries.iter().skip(page * 12).take(12).map(|(index, entry)| item(format!("TileCreateFolder_{index}"), None, state.rel_path(&entry.path), "")));
    if page != 0 { result.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if entries.len() > (page + 1) * 12 { result.push(item("CanvasPickerNext", None, "Next", "")); }
    result
}

pub(super) fn folder_command(state: &mut EditorState, name: &str) -> bool {
    let folder = if name == "TileCreateFolderRoot" { Some(state.assets_root.clone()) }
        else { name.strip_prefix("TileCreateFolder_").and_then(|index| index.parse::<usize>().ok()).and_then(|index| state.asset_index.get(index))
            .filter(|entry| entry.is_dir && entry.path.starts_with(&state.assets_root)).map(|entry| entry.path.clone()) };
    let Some(folder) = folder else { return false };
    if let Some(draft) = &mut state.tile_palette.create { draft.folder = folder; draft.error = None; }
    state.focused_input = FocusedInput::TileCreateName;
    true
}

pub(super) fn open_folder_picker(state: &mut EditorState) {
    state.tile_palette.picker_focus = None;
    state.canvas_picker = Some("TileCreateFolderPick".into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
    state.focused_input = FocusedInput::None;
}

pub(crate) fn ping(state: &mut EditorState, path: PathBuf) {
    reveal(state, path.clone());
    state.focus_panel = FocusPanel::Project;
    crate::control_actions::inspect_asset(state, path);
}

pub(crate) fn reveal(state: &mut EditorState, path: PathBuf) {
    state.open_dock_panel("project", "Project", &["tile_palette", "console"]);
    if let Some(folder) = path.parent() { state.open_folder(folder.to_owned()); }
    state.project_search.clear();
    state.project_favorite = None;
    state.project_scroll = 0.0;
    *state.tile_palette.project_reveal.borrow_mut() = Some(path.clone());
    state.project_type_filter = crate::state::AssetTypeFilter::All;
}

pub(crate) fn resolve_rule(state: &EditorState, guid: me_base::AssetGuid, hint: &str) -> Result<me_asset::RuleTileAsset, String> {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    catalog.rule(guid, hint).cloned()
}

pub(crate) fn with_tile_assets<T>(state: &EditorState, use_index: impl FnOnce(&me_asset::TileAssetIndex) -> T) -> Option<T> {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    catalog.tiles.as_ref().map(use_index)
}

pub(crate) fn rule_default_key(state: &EditorState, guid: me_base::AssetGuid, path: &str) -> Option<me_asset::SpriteKey> {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    catalog.default_key(guid, path)
}

pub(crate) fn rule_sprite_available(state: &EditorState, key: me_asset::SpriteKey, path: &str) -> bool {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    catalog.sprite_details(key, path).is_some()
}

pub(crate) fn rule_atlas_fallback<'a>(state: &EditorState, outputs: impl IntoIterator<Item = RuleTileSpriteRef<'a>>) -> Option<PathBuf> {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    outputs.into_iter().find_map(|output| {
        catalog.sprite_details(output.sprite, output.sprite_path).and_then(|_| catalog.atlas_fallback(output.sprite))
    })
}
