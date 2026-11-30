//! Sprite Atlas authoring and published-page inspection.

use crate::inspector_2d::{action, field, picker};
use crate::kit;
use crate::menu_engine::{MenuEntry, item};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteAtlasManifest, SpriteKey, bake_sprite_atlases};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::{Path, PathBuf};

pub(crate) const ATLAS_VIEW_ID: u32 = 5;

pub(crate) struct AtlasDraft {
    path: PathBuf,
    applied: SpriteAtlas,
    author: SpriteAtlas,
    original: Option<Vec<u8>>,
    packed: Option<SpriteAtlasManifest>,
    selected: Option<SpriteKey>,
    page: u32,
    padding_overlay: bool,
    one_to_one: bool,
    error: Option<String>,
    stale: bool,
}

impl AtlasDraft {
    fn load(path: &Path) -> Self {
        let author = SpriteAtlas::load(path);
        let error = author.as_ref().err().map(ToString::to_string);
        let author = author.unwrap_or_default();
        Self {
            path: path.to_owned(), applied: author.clone(), author, original: std::fs::read(path).ok(), packed: None,
            selected: None, page: 0, padding_overlay: false, one_to_one: false, error, stale: false,
        }
    }

    fn set_manifest(&mut self, packed: Option<SpriteAtlasManifest>) {
        self.packed = packed;
        if let Some(manifest) = &self.packed {
            if let Some(region) = self.selected.and_then(|key| manifest.entries.iter().find(|entry| entry.key == key)) {
                self.page = region.page_index;
            } else {
                self.selected = None;
                self.page = self.page.min(manifest.pages.len().saturating_sub(1) as u32);
            }
        }
    }
}

pub(crate) fn is_atlas(path: &Path) -> bool { SpriteAtlas::is_asset_path(path) }

fn active_path(state: &EditorState) -> Option<PathBuf> { state.selected_asset.as_ref().filter(|path| is_atlas(path)).cloned() }

pub(crate) fn inspect(state: &mut EditorState, path: &Path) {
    if !is_atlas(path) || state.sprite_atlas.as_ref().is_some_and(|draft| draft.path == path) { return; }
    let mut draft = AtlasDraft::load(path);
    if let Ok(index) = SpriteAssetIndex::scan(&state.project_root)
        && let Ok(catalog) = SpriteAtlasCatalog::open(&state.project_root, &index)
        && let Some(meta) = crate::canvas_preview::asset_meta(path)
    {
        draft.set_manifest(catalog.manifest(meta.guid).cloned());
        if let Some(warning) = catalog.warnings().iter().find(|warning| warning.contains(&meta.guid.to_string())) {
            draft.error = Some(warning.clone());
            draft.stale = true;
        }
    }
    state.sprite_atlas = Some(draft);
}

pub(crate) fn preview_atlas_page(state: &EditorState) -> Option<(PathBuf, u32)> {
    let draft = state.sprite_atlas.as_ref()?;
    if draft.packed.is_some() && state.selected_asset.as_deref() == Some(&draft.path) { Some((draft.path.clone(), draft.page)) } else { None }
}

pub(crate) fn preview_page_rect(state: &EditorState, size: [u32; 2], view: [f32; 2]) -> [f32; 4] {
    let size = size.map(|side| side.max(1) as f32);
    let scale = if state.sprite_atlas.as_ref().is_some_and(|draft| draft.one_to_one) { 1.0 } else { (view[0] / size[0]).min(view[1] / size[1]) };
    let [w, h] = size.map(|side| side * scale);
    [(view[0] - w) * 0.5, (view[1] - h) * 0.5, w, h]
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let fallback;
    let draft = if let Some(draft) = state.sprite_atlas.as_ref().filter(|draft| draft.path == path) { draft } else {
        fallback = AtlasDraft::load(path);
        &fallback
    };
    let root = tree.spawn("SpriteAtlasInspector", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true, fill_color: pk::SIDE, ..Default::default() });
    let body = crate::insp_widgets::section_body(tree, "SpriteAtlasBody");
    tree.add_child(root, body);
    text(tree, body, "SpriteAtlasTitle", &path.file_name().unwrap_or_default().to_string_lossy(), pk::HI, w);
    picker(tree, state, body, "SpriteAtlasSizePickBtn", "Max Page Size", &draft.author.max_page_size.to_string());
    field(tree, state, body, "AtlasPadding", "Padding (px)", &draft.author.padding_px.to_string(), 24.0);
    let members = kit::row(tree, "SpriteAtlasMembers", 25.0, 3.0, [0.0; 2]);
    let label = kit::text_grow(tree, "AtlasMemberCount", &format!("Members ({})", draft.author.entries.len()), 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(members, label);
    action(tree, state, members, "SpriteAtlasAddBtn", "Add");
    tree.add_child(body, members);
    for (index, entry) in draft.author.entries.iter().enumerate().skip((state.insp_scroll / 24.0) as usize).take(7) {
        let row = kit::row(tree, format!("AtlasMemberRow{index}"), 24.0, 4.0, [0.0; 2]);
        let (asset, kind) = match entry {
            SpriteAtlasEntry::Folder { path } => (filename(path).to_owned(), "Folder"),
            SpriteAtlasEntry::Sprite { path, slice_id, .. } => (format!("{} #{slice_id}", filename(path)), "Sprite"),
        };
        let label = kit::text_grow(tree, format!("AtlasMemberName{index}"), &format!("{kind} · {asset}"), 11.0, pk::TEXT, FontKind::Sans);
        tree.add_child(row, label);
        if w >= 240.0 { action(tree, state, row, &format!("SpriteAtlasLocate_{index}"), "Locate"); }
        action(tree, state, row, &format!("SpriteAtlasRemove_{index}"), "Remove");
        tree.add_child(body, row);
    }
    let actions = kit::row(tree, "SpriteAtlasActions", 27.0, 3.0, [0.0; 2]);
    action(tree, state, actions, "SpriteAtlasRevertBtn", "Revert");
    action(tree, state, actions, "SpriteAtlasApplyBtn", "Apply");
    action(tree, state, actions, "SpriteAtlasPackBtn", if draft.packed.is_some() { "Repack" } else { "Pack" });
    tree.add_child(body, actions);
    let error = draft.error.as_deref().or_else(|| (!(2..=8).contains(&draft.author.padding_px)).then_some("Padding requires an integer from 2 to 8"));
    let status = if let Some(error) = error { error } else if draft.stale || draft.author != draft.applied { "Out of date · Apply or Repack" }
        else if draft.author.entries.is_empty() { "Add Sprite or Folder" } else if draft.packed.is_none() { "Not packed" } else { "Published" };
    text(tree, body, "AtlasStatus", status, if error.is_some() { pk::WARN } else { pk::MUTED }, (w - 20.0).max(20.0));
    let Some(manifest) = &draft.packed else { return root };
    let Some(page) = manifest.pages.get(draft.page as usize) else { return root };
    let pagers = kit::row(tree, "SpriteAtlasPageControls", 27.0, 4.0, [0.0; 2]);
    action(tree, state, pagers, "SpriteAtlasPrevPageBtn", "‹");
    let page_label = kit::text_grow(tree, "AtlasPageNumber", &format!("Page {} of {}", page.page_index + 1, manifest.pages.len()), 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(pagers, page_label);
    action(tree, state, pagers, "SpriteAtlasNextPageBtn", "›");
    tree.add_child(body, pagers);
    let count = manifest.entries.iter().filter(|entry| entry.page_index == page.page_index).count();
    let usage = page.occupied_pixels as f64 / (f64::from(page.width) * f64::from(page.height)) * 100.0;
    text(tree, body, "AtlasPageSummary", &format!("{} · {} × {} px · {count} entries · {usage:.0}%", if page.srgb { "sRGB" } else { "Linear" }, page.width, page.height), pk::MUTED, w);
    let tools = kit::row(tree, "AtlasPreviewTools", 26.0, 3.0, [0.0; 2]);
    for (id, name) in [("SpriteAtlasFitBtn", "Fit"), ("SpriteAtlasOneToOneBtn", "1:1"), ("SpriteAtlasPaddingToggle", "Padding"), ("SpriteAtlasInspectEntryBtn", "Entries")] {
        action(tree, state, tools, id, name);
    }
    tree.add_child(body, tools);
    let view_w = (w - 30.0).max(24.0);
    let view_h = (h * 0.35).clamp(100.0, 320.0);
    let view = tree.spawn("SpriteAtlasPagePreview", WidgetKind::ViewportSlot { view_id: ATLAS_VIEW_ID, title: "Sprite atlas page".into() }, UiStyle {
        width: Some(view_w), height: Some(view_h), clip_children: true, flex_shrink: 0.0, fill_color: pk::INPUT, ..Default::default()
    });
    let [px, py, pw, ph] = preview_page_rect(state, [page.width, page.height], [view_w, view_h]);
    let [sx, sy] = [pw / page.width as f32, ph / page.height as f32];
    for entry in manifest.entries.iter().filter(|entry| entry.page_index == page.page_index) {
        let selected = Some(entry.key) == draft.selected;
        let pad = if draft.padding_overlay { draft.applied.padding_px as f32 } else if selected { 0.0 } else { continue };
        let [x, y, width, height] = entry.content_rect_px.map(|n| n as f32);
        let size = [(width + 2.0 * pad) * sx, (height + 2.0 * pad) * sy];
        let [w, h] = if selected { size.map(|side| side.max(4.0)) } else { size };
        let outline = tree.spawn("SpriteAtlasPagePreview::region", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([px + (x - pad) * sx + (size[0] - w) * 0.5, py + (y - pad) * sy + (size[1] - h) * 0.5]),
            width: Some(w), height: Some(h), overlay: true, corner_radius: 0.0,
            border_color: if selected { pk::WARN } else { pk::IC_CANVAS }, border_width: 1.0, ..Default::default()
        });
        tree.add_child(view, outline);
    }
    tree.add_child(body, view);
    if let Some(entry) = draft.selected.and_then(|key| manifest.entries.iter().find(|entry| entry.key == key)) {
        let caption = region_name(state, entry.key);
        text(tree, body, "AtlasEntryDetail", &format!("{caption} · {:?} px · {:?}", entry.content_rect_px, entry.filter_mode), pk::HI, w);
    }
    crate::panels::set_scroll_max(state, 1, (draft.author.entries.len().saturating_sub(4) as f32 * 24.0).max(0.0));
    root
}

fn text(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4], width: f32) {
    let label = kit::text(tree, id, value, 11.0, color, FontKind::Sans, Some(width));
    tree.add_child(parent, label);
}

fn filename(path: &str) -> &str { path.rsplit('/').next().unwrap_or(path) }

fn region_name(state: &EditorState, key: SpriteKey) -> String {
    for entry in state.asset_index.iter().filter(|entry| crate::canvas_ops::image_asset(&entry.path)) {
        if let Some(meta) = crate::canvas_preview::asset_meta(&entry.path).filter(|meta| meta.guid == key.guid) {
            let name = meta.sprite.slices.iter().find(|slice| slice.id == key.slice_id).map_or("Whole Sprite", |slice| &slice.name);
            return format!("{} / {name} #{}", entry.name, key.slice_id);
        }
    }
    format!("{} #{}", key.guid, key.slice_id)
}

pub(crate) fn picker_entries(state: &EditorState, id: &str) -> Option<Vec<MenuEntry>> {
    Some(match id {
        "SpriteAtlasSizePickBtn" => [2048, 4096].into_iter().map(|size| item(format!("SpriteAtlasSize_{size}"), None, size.to_string(), "")).collect(),
        "SpriteAtlasAddBtn" => vec![item("SpriteAtlasAddSpriteBtn", None, "Sprite", ""), item("SpriteAtlasAddFolderBtn", None, "Folder", "")],
        "SpriteAtlasAddSpriteBtn" => {
            let choices = crate::inspector_2d_actions::sprite_choices(state);
            let page = state.canvas_picker_page.min(choices.len().saturating_sub(1) / 14);
            let mut entries: Vec<_> = choices.iter().skip(page * 14).take(14).map(|(index, id, name)| item(format!("SpriteAtlasSprite_{index}-{id}"), None, name, "")).collect();
            if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            if (page + 1) * 14 < choices.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
            entries
        }
        "SpriteAtlasAddFolderBtn" => {
            let folders: Vec<_> = state.asset_index.iter().enumerate().filter(|(_, entry)| entry.is_dir).collect();
            let page = state.canvas_picker_page.min(folders.len().saturating_sub(1) / 13);
            let mut entries = vec![item("SpriteAtlasFolder_current", None, "Current Folder", "")];
            entries.extend(folders.iter().skip(page * 13).take(13).map(|(index, entry)| item(format!("SpriteAtlasFolder_{index}"), None, state.rel_path(&entry.path), "")));
            if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            if (page + 1) * 13 < folders.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
            entries
        }
        "SpriteAtlasInspectEntryBtn" => {
            let draft = state.sprite_atlas.as_ref()?;
            let entries: Vec<_> = draft.packed.as_ref()?.entries.iter().enumerate().filter(|(_, entry)| entry.page_index == draft.page).collect();
            let page = state.canvas_picker_page.min(entries.len().saturating_sub(1) / 12);
            let mut items: Vec<_> = entries.iter().skip(page * 12).take(12).map(|(index, entry)| item(format!("SpriteAtlasEntry_{index}"), None, region_name(state, entry.key), "")).collect();
            if page > 0 { items.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            if (page + 1) * 12 < entries.len() { items.push(item("CanvasPickerNext", None, "Next", "")); }
            items
        }
        _ => return None,
    })
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState) -> bool {
    if name == "AssetCreate_SpriteAtlas" { create(state); return true; }
    if !name.starts_with("SpriteAtlas") && name != "CanvasEdit_AtlasPadding" { return false; }
    let Some(path) = active_path(state) else { return false };
    inspect(state, &path);
    if matches!(name, "SpriteAtlasSizePickBtn" | "SpriteAtlasAddBtn" | "SpriteAtlasAddSpriteBtn" | "SpriteAtlasAddFolderBtn" | "SpriteAtlasInspectEntryBtn") {
        state.canvas_picker = Some(name.into());
        state.canvas_picker_page = 0;
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if name == "CanvasEdit_AtlasPadding" {
        if state.focused_input != FocusedInput::InspectorCanvas || state.numeric_field.as_deref() != Some("AtlasPadding") {
            state.focused_input = FocusedInput::InspectorCanvas;
            state.numeric_field = Some("AtlasPadding".into());
            state.numeric_draft = state.sprite_atlas.as_ref().unwrap().author.padding_px.to_string();
            state.canvas_replace_draft = true;
        }
        return true;
    }
    if matches!(name, "SpriteAtlasApplyBtn" | "SpriteAtlasPackBtn") { save(state, name == "SpriteAtlasPackBtn"); return true; }
    if let Some(id) = name.strip_prefix("SpriteAtlasSprite_") && let Some((index, slice)) = pair_index(id)
        && let Some(asset) = state.asset_index.get(index).cloned() {
        add(state, &asset.path, Some(slice));
        return true;
    }
    if let Some(id) = name.strip_prefix("SpriteAtlasFolder_") {
        if id == "current" { add(state, &state.current_dir.clone(), None); }
        else if let Some(entry) = id.parse::<usize>().ok().and_then(|index| state.asset_index.get(index)).cloned() { add(state, &entry.path, None); }
        return true;
    }
    let draft = state.sprite_atlas.as_mut().unwrap();
    if let Some(size) = name.strip_prefix("SpriteAtlasSize_").and_then(|raw| raw.parse::<u32>().ok()).filter(|size| matches!(size, 2048 | 4096)) {
        draft.author.max_page_size = size;
    } else if let Some(index) = name.strip_prefix("SpriteAtlasRemove_").and_then(|raw| raw.parse::<usize>().ok()).filter(|&index| index < draft.author.entries.len()) {
        draft.author.entries.remove(index);
    } else if let Some(index) = name.strip_prefix("SpriteAtlasLocate_").and_then(|raw| raw.parse::<usize>().ok())
        && let Some(entry) = draft.author.entries.get(index) {
        let (relative, slice) = match entry { SpriteAtlasEntry::Folder { path } => (path, None), SpriteAtlasEntry::Sprite { path, slice_id, .. } => (path, Some(*slice_id)) };
        let source = state.project_root.join(relative);
        if slice.is_none() && source.is_dir() { state.open_folder(source); }
        else if let Some(dir) = source.parent() {
            state.open_folder(dir.to_owned());
            state.selected_asset = Some(source);
            state.project_sprite_slice = slice.unwrap_or(0);
            state.focus_panel = FocusPanel::Project;
        }
    } else if let Some(index) = name.strip_prefix("SpriteAtlasEntry_").and_then(|raw| raw.parse::<usize>().ok())
        && let Some(entry) = draft.packed.as_ref().and_then(|manifest| manifest.entries.get(index)) {
        draft.selected = Some(entry.key);
        draft.page = entry.page_index;
    } else {
        match name {
            "SpriteAtlasRevertBtn" => { draft.author = draft.applied.clone(); draft.error = None; }
            "SpriteAtlasPrevPageBtn" => draft.page = draft.page.saturating_sub(1),
            "SpriteAtlasNextPageBtn" => if let Some(manifest) = &draft.packed { draft.page = (draft.page + 1).min(manifest.pages.len().saturating_sub(1) as u32); },
            "SpriteAtlasPaddingToggle" => draft.padding_overlay = !draft.padding_overlay,
            "SpriteAtlasFitBtn" => draft.one_to_one = false,
            "SpriteAtlasOneToOneBtn" => draft.one_to_one = true,
            _ => return false,
        }
    }
    true
}

fn pair_index(id: &str) -> Option<(usize, u32)> {
    let (index, slice) = id.split_once('-')?;
    Some((index.parse().ok()?, slice.parse().ok()?))
}

pub(crate) fn add(state: &mut EditorState, path: &Path, slice: Option<u32>) -> bool {
    let relative = state.rel_path(path);
    let entry = if let Some(slice_id) = slice {
        let Some(meta) = crate::canvas_preview::asset_meta(path).filter(|meta| meta.importer == ImporterKind::Sprite) else {
            if let Some(draft) = state.sprite_atlas.as_mut() { draft.error = Some("Select an imported Sprite with a Sprite sidecar".into()); }
            return false;
        };
        if slice_id != 0 && !meta.sprite.slices.iter().any(|slice| slice.id == slice_id) { return false; }
        SpriteAtlasEntry::Sprite { guid: meta.guid, path: relative, slice_id }
    } else { SpriteAtlasEntry::Folder { path: relative } };
    add_entry(state, entry)
}

pub(crate) fn add_entry(state: &mut EditorState, entry: SpriteAtlasEntry) -> bool {
    let Some(draft) = state.sprite_atlas.as_mut() else { return false };
    if !draft.author.entries.contains(&entry) { draft.author.entries.push(entry); }
    draft.error = None;
    true
}

pub(crate) fn commit_field(state: &mut EditorState, field: &str) -> bool {
    if field != "AtlasPadding" { return false; }
    if let Some(draft) = state.sprite_atlas.as_mut() {
        if let Ok(padding) = state.numeric_draft.trim().parse() { draft.author.padding_px = padding; draft.error = None; }
        else { draft.error = Some("Padding requires an integer from 2 to 8".into()); }
    }
    true
}

fn save(state: &mut EditorState, pack: bool) {
    let Some(draft) = state.sprite_atlas.as_mut() else { return };
    if std::fs::read(&draft.path).ok() != draft.original { draft.error = Some("Atlas changed on disk; select it again to reload".into()); return; }
    if pack && draft.author.entries.is_empty() { draft.error = Some("Add a Sprite or Folder before packing".into()); return; }
    if draft.author != draft.applied {
        if let Err(error) = draft.author.write(&draft.path) { draft.error = Some(error.to_string()); return; }
        draft.original = std::fs::read(&draft.path).ok();
        draft.applied = draft.author.clone();
        draft.stale = true;
    }
    draft.error = None;
    if !pack { return; }
    let path = draft.path.clone();
    match bake_sprite_atlases(&state.project_root, false) {
        Ok(manifests) => {
            let manifest = crate::canvas_preview::asset_meta(&path).and_then(|meta| manifests.into_iter().find(|manifest| manifest.atlas_guid == meta.guid));
            let pages = manifest.as_ref().map_or(0, |manifest| manifest.pages.len());
            draft.set_manifest(manifest);
            draft.stale = false;
            state.refresh_assets();
            state.log("INFO", format!("Packed Sprite Atlas ({} pages): {}", pages, state.rel_path(&path)));
        }
        Err(error) => {
            draft.error = Some(error.to_string());
            draft.stale = true;
            state.log("ERR", format!("Sprite Atlas: {error}"));
        }
    }
}

fn create(state: &mut EditorState) {
    let folder = if state.current_dir.starts_with(&state.assets_root) { &state.current_dir } else { &state.assets_root };
    let Some(path) = (1..=10000).map(|i| folder.join(if i == 1 { "New Sprite Atlas.spriteatlas.ron".into() } else { format!("New Sprite Atlas {i}.spriteatlas.ron") }))
        .find(|path| !path.exists() && !AssetMeta::sidecar_path(path).exists()) else {
        state.log("ERR", "Cannot choose an unused Sprite Atlas name");
        return;
    };
    let meta = AssetMeta::for_path(&state.rel_path(&path), ImporterKind::SpriteAtlas);
    let result = SpriteAtlas::default().write(&path).and_then(|()| {
        if let Err(error) = meta.write(&path) { let _ = std::fs::remove_file(&path); return Err(error); }
        Ok(())
    });
    match result {
        Ok(()) => {
            state.refresh_assets();
            state.selected_asset = Some(path.clone());
            state.project_sprite_slice = 0;
            state.focus_panel = FocusPanel::Project;
            state.open_dock_panel("inspector", "Inspector", &["lighting"]);
            inspect(state, &path);
            state.log("INFO", format!("Created Sprite Atlas {}", state.rel_path(&path)));
        }
        Err(error) => state.log("ERR", format!("Create Sprite Atlas: {error}")),
    }
}
