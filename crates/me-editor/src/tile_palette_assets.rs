//! Tile authoring, identity resolution and Project integration for Tile Palette.

use crate::{menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteKey, SpriteMode, TileAnimation, TileAnimationFrame, TileAnimationLoopMode, TileAsset, TileAssetIndex, TilePhaseMode};
use me_asset::{ResolvedRuleTileVariant, ResolvedTileAsset, RuleTileAsset, RuleTileSpriteRef, RuleTileVariantAsset};
use me_base::AssetGuid;
use me_ecs::tilemap::TileRef;
use me_render::tile_assets::RuleSpriteValidation;
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Arc};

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
    sprite_details_cache: HashMap<(SpriteKey, String), Result<SpriteDetails, String>>,
    rule_validation: RuleSpriteValidation,
}

#[derive(Clone)]
pub(super) struct SpriteDetails {
    pub key: SpriteKey,
    pub path: String,
    pub name: String,
    pub size: [u32; 2],
}

#[derive(Clone)]
pub(super) struct TileDetails {
    pub source: Option<SpriteDetails>,
    pub error: Option<String>,
    pub fallback: Option<PathBuf>,
    pub rule: Option<(usize, usize, String)>,
    pub animation: Option<AnimationDetails>,
    pub source_error: Option<String>,
}

#[derive(Clone)]
pub(super) struct AnimationDetails {
    pub enabled: bool,
    pub frames: usize,
    pub loop_mode: TileAnimationLoopMode,
    pub phase_mode: TilePhaseMode,
    pub missing_frame: Option<usize>,
    available_sprites: Arc<[SpriteKey]>,
}

impl Catalog {
    pub(super) fn update(&mut self, state: &EditorState) {
        if self.revision == Some(state.asset_index_revision) { return; }
        self.revision = Some(state.asset_index_revision);
        let snapshot = me_asset::ProjectFileSnapshot::scan(&state.project_root).ok();
        self.tiles = snapshot.as_ref().map(TileAssetIndex::from_snapshot);
        self.sprites = snapshot.as_ref().and_then(|snapshot| SpriteAssetIndex::from_snapshot(snapshot).ok());
        self.atlases = self.sprites.as_ref().and_then(|sprites| SpriteAtlasCatalog::open(&state.project_root, sprites).ok());
        self.atlas_paths = state.asset_index.iter().filter(|entry| SpriteAtlas::is_asset_path(&entry.path))
            .filter_map(|entry| Some((AssetMeta::read(&entry.path, "", ImporterKind::SpriteAtlas).ok()?.guid, entry.path.clone()))).collect();
        self.pages.clear();
        self.sources.clear();
        self.sprite_details_cache.clear();
        self.rule_validation = RuleSpriteValidation::default();
        self.entries = state.asset_index.iter().filter(|entry| !entry.is_dir)
            .filter_map(|entry| {
                let importer = tile_importer(&entry.path)?;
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
            Some(ResolvedTileAsset::Variant(tile)) => tile.source.relative.clone(),
            None => self.variant_source(reference).map_or_else(|| reference.tile_path.clone(), |source| source.relative.clone()),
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
        if let Some(source) = &details.source {
            details.fallback = self.atlas_fallback(source.key);
        }
        if details.fallback.is_none() && let Some(animation) = &details.animation && animation.enabled {
            details.fallback = animation.available_sprites.iter().find_map(|&key| self.atlas_fallback(key));
        }
        if details.fallback.is_none() && details.rule.is_some() {
            let outputs: Vec<_> = self.rule(reference.tile_guid, &reference.tile_path).into_iter()
                .flat_map(|asset| asset.sprite_dependencies().map(|output| (output.sprite, output.sprite_path.to_owned()))).collect();
            details.fallback = outputs.into_iter().find_map(|(key, path)| self.sprite_details(key, &path).and_then(|_| self.atlas_fallback(key)));
        }
        details
    }

    fn source_details(&mut self, reference: &TileRef) -> TileDetails {
        let mut details = TileDetails { source: None, error: None, fallback: None, rule: None, animation: None, source_error: None };
        let Some(tiles) = &self.tiles else {
            details.error = Some("Tile asset index is unavailable".into());
            return details;
        };
        let tile = match tiles.resolve_tile(reference.tile_guid, &reference.tile_path) {
            Ok(ResolvedTileAsset::Static(tile)) => &tile.source.asset,
            Ok(ResolvedTileAsset::Rule(tile)) => {
                let asset = &tile.source.asset;
                details.rule = Some((asset.rules.iter().filter(|rule| rule.enabled).count(), asset.rules.len(), asset.match_group.clone()));
                let key = asset.default_sprite_key();
                details.source = self.read_sprite_details(key, &asset.default_sprite_path).ok();
                if details.source.is_none() { details.source_error = Some(format!("⊗ Missing Default Slice #{} · {}", key.slice_id, asset.default_sprite_path)); }
                return details;
            }
            Ok(ResolvedTileAsset::Variant(tile)) => {
                let asset = &tile.base.source.asset;
                details.rule = Some((asset.rules.iter().filter(|rule| rule.enabled).count(), asset.rules.len(), asset.match_group().into()));
                if let Some(sprites) = &self.sprites {
                    set_variant_default(&mut details, &mut self.rule_validation, tile, sprites);
                } else { details.source_error = Some("Sprite asset index is unavailable".into()); }
                return details;
            }
            Err(error) => { details.error = Some(error.to_string()); return details; }
        };
        let result = self.sprites.as_ref().ok_or_else(|| "Sprite asset index is unavailable".to_owned())
            .and_then(|sprites| tile.resolve_sprite(sprites).map_err(|error| error.to_string()));
        match result {
            Ok(sprite) => {
                details.source = Some(sprite_details(sprite));
                details.animation = tile.animation.as_ref().map(|animation| {
                    let mut missing_frame = None;
                    let mut available_sprites = Vec::new();
                    for index in 0..animation.frames.len() {
                        let Some(frame) = tile.sprite_reference(Some(index)) else { continue };
                        if frame.sprite == sprite.key && frame.sprite_path == tile.sprite_path { continue; }
                        if self.read_sprite_details(frame.sprite, frame.sprite_path).is_ok() {
                            if !available_sprites.contains(&frame.sprite) { available_sprites.push(frame.sprite); }
                        } else if missing_frame.is_none() { missing_frame = Some(index); }
                    }
                    AnimationDetails { enabled: animation.enabled, frames: animation.frames.len(), loop_mode: animation.loop_mode,
                        phase_mode: animation.phase_mode, missing_frame, available_sprites: available_sprites.into() }
                });
            }
            Err(error) => details.error = Some(format!("Sprite {} #{} · {} · {error}", tile.sprite_guid, tile.sprite_slice_id, tile.sprite_path)),
        }
        details
    }

    pub(super) fn rule(&self, guid: AssetGuid, hint: &str) -> Result<&RuleTileAsset, String> {
        self.tiles.as_ref().ok_or("Tile asset index is unavailable")?.resolve_rule_tile(guid, hint)
            .map(|tile| &tile.source.asset).map_err(|error| error.to_string())
    }

    fn variant_source(&self, reference: &TileRef) -> Option<&me_asset::RuleTileVariantAssetSource> {
        self.tiles.as_ref()?.resolve_rule_tile_variant_source(reference.tile_guid, &reference.tile_path).ok()
    }

    pub(super) fn default_key(&mut self, guid: AssetGuid, path: &str) -> Option<SpriteKey> {
        match self.tiles.as_ref()?.resolve_tile(guid, path).ok()? {
            ResolvedTileAsset::Static(tile) => Some(tile.source.asset.sprite_key()),
            ResolvedTileAsset::Rule(tile) => Some(tile.source.asset.default_sprite_key()),
            ResolvedTileAsset::Variant(_) => self.details(&TileRef { tile_guid: guid, tile_path: path.into() }).source.map(|source| source.key),
        }
    }

    pub(super) fn sprite_details(&mut self, key: SpriteKey, path: &str) -> Option<(SpriteKey, String, String)> {
        self.sprite_details_result(key, path).ok().map(|source| (source.key, source.path, source.name))
    }

    fn sprite_details_result(&mut self, key: SpriteKey, path: &str) -> Result<SpriteDetails, String> {
        let cache_key = (key, path.to_owned());
        if let Some(cached) = self.sprite_details_cache.get(&cache_key) { return cached.clone(); }
        let details = self.read_sprite_details(key, path);
        self.sprite_details_cache.insert(cache_key, details.clone());
        details
    }

    fn read_sprite_details(&self, key: SpriteKey, path: &str) -> Result<SpriteDetails, String> {
        RuleTileSpriteRef { rule_id: None, rule_index: None, sprite: key, sprite_path: path }
            .resolve(self.sprites.as_ref().ok_or("Sprite index is unavailable")?).map(sprite_details).map_err(|error| error.to_string())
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
            Some(ResolvedTileAsset::Variant(tile)) => return Some(tile.source.path.clone()),
            None => {}
        }
        if let Some(source) = self.variant_source(reference) { return Some(source.path.clone()); }
        let path = state.project_root.join(&reference.tile_path);
        let importer = tile_importer(&path)?;
        if importer == ImporterKind::RuleTileVariant {
            let meta = AssetMeta::read(&path, &reference.tile_path, importer).ok()?;
            if meta.importer != importer || meta.guid != reference.tile_guid { return None; }
        }
        (path.starts_with(&state.assets_root) && path.is_file()
            && AssetMeta::read(&path, "", importer).ok().is_none_or(|meta| meta.guid == reference.tile_guid)).then_some(path)
    }
}

fn set_variant_default(details: &mut TileDetails, validation: &mut RuleSpriteValidation, tile: ResolvedRuleTileVariant<'_>, sprites: &SpriteAssetIndex) {
    let base = tile.base.source.asset.sprite_reference(None).expect("RuleTile has a default slot");
    let resolve = |validation: &mut RuleSpriteValidation, output: RuleTileSpriteRef<'_>| {
        validation.validate(output, sprites)?;
        output.resolve(sprites).map(sprite_details).map_err(|error| error.to_string())
    };
    details.source = match resolve(validation, base) {
        Ok(base) => Some(base),
        Err(reason) => { details.source_error = Some(format!("Invalid base sprite · {} #{} · {} · {reason}", base.sprite.guid, base.sprite.slice_id, base.sprite_path)); return; }
    };
    if let Some(slot) = &tile.source.asset.default_override {
        let output = RuleTileSpriteRef { sprite: slot.key(), sprite_path: &slot.path, ..base };
        match resolve(validation, output) {
            Ok(sprite) => details.source = Some(sprite),
            Err(reason) => details.source_error = Some(format!("Fallback · Base Sprite · Missing override {} #{} · {} · {reason}", slot.guid, slot.slice_id, slot.path)),
        }
    }
}

fn sprite_details(sprite: me_asset::ResolvedTileSprite<'_>) -> SpriteDetails {
    let name = if sprite.key.slice_id == 0 { "Whole Sprite" } else {
        sprite.source.meta.sprite.slices.iter().find(|slice| slice.id == sprite.key.slice_id).map_or("Slice", |slice| &slice.name)
    };
    let [_, _, width, height] = sprite.region.rect_px;
    SpriteDetails { key: sprite.key, path: sprite.source.relative.clone(), name: name.into(), size: [width, height] }
}

fn tile_importer(path: &Path) -> Option<ImporterKind> {
    if RuleTileVariantAsset::is_asset_path(path) { Some(ImporterKind::RuleTileVariant) }
    else if RuleTileAsset::is_asset_path(path) { Some(ImporterKind::RuleTile) }
    else if TileAsset::is_asset_path(path) { Some(ImporterKind::Tile) }
    else { None }
}

pub(super) fn variant_path(path: &str) -> bool { RuleTileVariantAsset::is_asset_path(Path::new(path)) }

pub(super) fn published_reference(state: &EditorState, reference: &TileRef) -> TileRef {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    catalog.reference(reference)
}

pub(super) fn tile_name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    [".ruletilevariant.ron", ".ruletile.ron", ".tile.ron"].into_iter().find_map(|suffix| {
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
    pub animation: Option<TileAnimation>,
}

pub(crate) fn project_entry(state: &EditorState) -> Option<MenuEntry> {
    let path = state.selected_asset.as_deref()?;
    let meta = crate::canvas_preview::asset_meta(path)?;
    if meta.importer != ImporterKind::Sprite || !path.starts_with(&state.assets_root) { return None; }
    Some(item_ex("AssetCreateTileBtn", None, "Create Tile…", "", !state.is_playing, false))
}

pub(super) fn begin(state: &mut EditorState, path: &Path, slice_id: u32) {
    begin_with_frames(state, path, slice_id, None);
}

pub(crate) fn begin_animated_create(state: &mut EditorState, path: &Path, slice_ids: &[u32]) {
    begin_with_frames(state, path, 0, Some(slice_ids));
}

fn begin_with_frames(state: &mut EditorState, path: &Path, mut slice_id: u32, frames: Option<&[u32]>) {
    if state.is_playing || !path.starts_with(&state.assets_root) { return; }
    let Some(meta) = crate::canvas_preview::asset_meta(path).filter(|meta| meta.importer == ImporterKind::Sprite) else { return };
    let animation = if let Some(ids) = frames {
        if ids.iter().any(|id| *id != 0 && !meta.sprite.slices.iter().any(|slice| slice.id == *id)) {
            state.log("WARN", "Apply the Sprite slices before creating an Animated Tile");
            return;
        }
        let ids = if ids.is_empty() { &[0][..] } else { ids };
        slice_id = ids[0];
        let mut animation = TileAnimation::from_base_slice(slice_id);
        animation.frames = ids.iter().take(TileAnimation::MAX_FRAMES).map(|&sprite_slice_id| TileAnimationFrame { sprite_slice_id, ..Default::default() }).collect();
        Some(animation)
    } else { None };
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
    state.tile_palette.create = Some(CreateTile { key: SpriteKey { guid: meta.guid, slice_id }, source_path: state.rel_path(path), slice_name, folder, name: stem, error: None, animation });
    state.focused_input = FocusedInput::TileCreateName;
}

/// Resolve a Project image or an applied slice into frames for authoring and Inspector drop.
pub(crate) fn animation_sprite_frames(state: &EditorState, path: &Path, key: Option<SpriteKey>) -> Option<Vec<TileAnimationFrame>> {
    if !path.starts_with(&state.assets_root) { return None; }
    let meta = crate::canvas_preview::asset_meta(path).filter(|meta| meta.importer == ImporterKind::Sprite)?;
    let mut ids = if let Some(key) = key {
        if key.guid != meta.guid || key.slice_id != 0 && !meta.sprite.slices.iter().any(|slice| slice.id == key.slice_id) { return None; }
        vec![key.slice_id]
    } else if meta.sprite.mode == SpriteMode::Multiple {
        meta.sprite.slices.iter().map(|slice| slice.id).collect()
    } else { vec![0] };
    if ids.is_empty() { ids.push(0); }
    ids.sort_unstable();
    let sprite_path = state.rel_path(path);
    Some(ids.into_iter().take(TileAnimation::MAX_FRAMES).map(|sprite_slice_id| TileAnimationFrame {
        sprite_guid: Some(meta.guid), sprite_path: sprite_path.clone(), sprite_slice_id, ..Default::default()
    }).collect())
}

pub(super) fn open_animated_dialog(state: &mut EditorState, name: &str) {
    if state.is_playing { return; }
    if name == "SpriteSliceCreateAnimTileBtn" {
        if let Some(draft) = &state.sprite_import {
            let (path, id) = (draft.path().to_owned(), draft.selected_slice);
            if id != 0 { super::begin_animated_create(state, &path, &[id]); }
        }
        return;
    }
    let first_only = name == "AssetCreate_AnimatedTile";
    let frames = |path: &PathBuf| Some((path.clone(), super::animation_sprite_frames(state, path, None)?));
    let sprite = state.selected_asset.as_ref().and_then(&frames).or_else(|| {
        if !first_only { return None; }
        state.asset_index.iter().filter(|entry| !entry.is_dir && entry.path.parent() == Some(state.current_dir.as_path()))
            .find_map(|entry| frames(&entry.path))
    });
    let Some((path, frames)) = sprite else {
        state.status_message = "Select a Sprite to create an Animated Tile".into();
        return;
    };
    let count = if first_only { 1 } else { frames.len() };
    let ids: Vec<_> = frames.into_iter().take(count).map(|frame| frame.sprite_slice_id).collect();
    super::begin_animated_create(state, &path, &ids);
}

pub(crate) fn cancel_create_for_play(state: &mut EditorState) {
    if state.tile_palette.create.is_some() { cancel(state); }
}

pub(super) fn edit_tile(state: &mut EditorState, path: PathBuf) {
    state.open_dock_panel("inspector", "Inspector", &["lighting", "copilot"]);
    crate::control_actions::inspect_asset(state, path);
    state.inspector_locked = false;
    state.focus_panel = FocusPanel::Inspector;
    state.insp_scroll = 0.0;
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
        let mut tile = TileAsset::new(draft.key, &draft.source_path);
        tile.animation = draft.animation.clone();
        tile.create(&state.project_root, &path).map_err(|error| error.to_string())
    };
    match result {
        Ok(source) => {
            let animated = draft.animation.is_some();
            cancel(state);
            state.refresh_assets();
            super::deactivate_tool(state, "Tile created");
            super::pick_tile(state, Some(TileRef { tile_guid: source.meta.guid, tile_path: source.relative }));
            super::open(state);
            if animated { edit_tile(state, source.path); }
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
    state.inspector_pro.project_ping = Some(crate::inspector_pro::state_ext::ProjectPing {
        path: path.clone(),
        slice_id: None,
        started_at: std::time::Instant::now(),
        pending_scroll: std::cell::Cell::new(true),
    });
    *state.tile_palette.project_reveal.borrow_mut() = Some(path);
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

pub(crate) struct VariantSpritePreview {
    pub path: String,
    pub name: String,
    pub sampling: &'static str,
}

pub(crate) fn variant_sprite_preview(state: &EditorState, key: SpriteKey, path: &str) -> Result<VariantSpritePreview, String> {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    let SpriteDetails { path, name, .. } = catalog.sprite_details_result(key, path)?;
    let sampling = if catalog.atlas_fallback(key).is_some() { "Source Sprite fallback" }
        else if catalog.atlases.as_ref().is_some_and(|atlas| atlas.lookup(key).is_some()) { "Atlas" }
        else { "Source Sprite" };
    Ok(VariantSpritePreview { path, name, sampling })
}

pub(crate) fn variant_sprite_path(state: &EditorState, key: SpriteKey, path: &str) -> Option<PathBuf> {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    catalog.sprites.as_ref()?.resolve(Some(key.guid), path).ok().map(|source| source.path.clone())
}

pub(crate) fn rule_atlas_fallback<'a>(state: &EditorState, outputs: impl IntoIterator<Item = RuleTileSpriteRef<'a>>) -> Option<PathBuf> {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    outputs.into_iter().find_map(|output| {
        catalog.sprite_details(output.sprite, output.sprite_path).and_then(|_| catalog.atlas_fallback(output.sprite))
    })
}
