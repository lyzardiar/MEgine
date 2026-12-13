//! Sprite Atlas authoring and published-page inspection.

use crate::canvas_preview::{PreviewCamera, PreviewTransform};
use me_ui::UiRect;
use crate::inspector_2d::{action, picker};
use crate::sprite_draft_feedback::{FileStamp, edit_field, file_stamp, issue, read_optional};
use crate::kit;
use crate::menu_engine::{MenuEntry, item};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteAtlasManifest, SpriteKey};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

mod draft;
pub(crate) use draft::{commit_field, history, poll_pack, save};

mod members;
pub(crate) use members::{SourceLocation, add, add_entry, attach_tooltip};

pub(crate) const ATLAS_VIEW_ID: u32 = 5;
pub(crate) const PAGE_PREV: &str = "AtlasPagePrevBtn";
pub(crate) const PAGE_NEXT: &str = "AtlasPageNextBtn";

pub(crate) struct AtlasDraft {
    path: PathBuf,
    applied: SpriteAtlas,
    author: SpriteAtlas,
    history: draft::History,
    members: members::MemberView,
    original: Option<Vec<u8>>,
    original_meta: Option<Vec<u8>>,
    load_error: Option<String>,
    invalid_padding: Option<String>,
    page_errors: BTreeMap<u32, String>,
    publication_error: Option<String>,
    pack_job: Option<Receiver<Result<SpriteAtlasManifest, String>>>,
    watched_inputs: BTreeMap<PathBuf, FileStamp>,
    packed: Option<SpriteAtlasManifest>,
    selected: Option<SpriteKey>,
    page: u32,
    padding_overlay: bool,
    preview: PreviewCamera,
    error: Option<String>,
    stale: bool,
}

impl AtlasDraft {
    fn load(path: &Path) -> Self {
        let original = read_optional(path);
        let original_meta = read_optional(&AssetMeta::sidecar_path(path));
        let author = (|| -> Result<SpriteAtlas, String> {
            let bytes = original.as_ref().map_err(ToString::to_string)?.as_ref().ok_or("author file is missing")?;
            let text = std::str::from_utf8(bytes).map_err(|err| err.to_string())?;
            ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|err| err.to_string())
        })();
        let load_error = author.as_ref().err().map(|err| format!("Read Atlas {}: {err}", path.display()))
            .or_else(|| original_meta.as_ref().err().map(ToString::to_string))
            .or_else(|| original_meta.as_ref().is_ok_and(Option::is_none).then(|| format!("Atlas sidecar {} is missing", AssetMeta::sidecar_path(path).display())));
        let author = author.unwrap_or_default();
        let invalid_padding = (!SpriteAtlas::is_valid_padding(author.padding_px)).then(|| author.padding_px.to_string());
        Self {
            path: path.to_owned(), applied: author.clone(), author, history: Default::default(), members: Default::default(), original: original.ok().flatten(), original_meta: original_meta.ok().flatten(),
            load_error, invalid_padding, page_errors: BTreeMap::new(), packed: None, publication_error: None, pack_job: None, watched_inputs: BTreeMap::new(),
            selected: None, page: 0, padding_overlay: false, preview: PreviewCamera::default(), error: None, stale: false,
        }
    }

    pub(crate) fn path(&self) -> &Path { &self.path }

    pub(crate) fn dirty(&self) -> bool {
        self.author != self.applied || self.invalid_padding.as_ref().is_some_and(|raw| *raw != self.applied.padding_px.to_string())
    }

    pub(crate) fn packing(&self) -> bool { self.pack_job.is_some() }

    pub(crate) fn can_apply(&self) -> bool { !self.packing() && self.invalid_padding.is_none() && self.load_error.is_none() }

    pub(crate) fn leave_error(&self) -> Option<String> {
        self.load_error.clone().or_else(|| self.invalid_padding.as_ref().map(|_| "Padding requires 0 or an integer from 2 to 8 px.".into())).or_else(|| self.error.clone())
    }

    fn padding_value(&self) -> String { self.invalid_padding.clone().unwrap_or_else(|| self.author.padding_px.to_string()) }

    pub(crate) fn preview_camera(&mut self) -> (&Path, &mut PreviewCamera) { (&self.path, &mut self.preview) }

    pub(crate) fn preview_transform(&self, view: UiRect) -> Option<PreviewTransform> {
        Some(self.preview.transform(view, self.page_size()?, 0.0))
    }

    fn page_size(&self) -> Option<[u32; 2]> {
        let page = self.packed.as_ref()?.pages.get(self.page as usize)?;
        Some([page.width, page.height])
    }

    pub(crate) fn page_preview_error(&self, page_index: u32) -> Option<&str> {
        self.page_errors.get(&page_index).map(String::as_str)
    }

    fn set_manifest(&mut self, packed: Option<SpriteAtlasManifest>) {
        if self.packed != packed { self.page_errors.clear(); }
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
    if !is_atlas(path) || state.selected_asset.as_deref() == Some(path) && state.sprite_atlas.as_ref().is_some_and(|draft| draft.path == path) { return; }
    if state.sprite_atlas.as_ref().is_some_and(|draft| draft.dirty() || draft.packing()) { return; }
    let mut draft = AtlasDraft::load(path);
    if let Some(previous) = state.sprite_atlas.take().filter(|previous| previous.path == path) {
        draft.selected = previous.selected;
        draft.page = previous.page;
        draft.padding_overlay = previous.padding_overlay;
        draft.preview = previous.preview;
        if draft.author.entries == previous.author.entries { draft.members = previous.members; }
    }
    draft.read_publication(&state.project_root);
    state.sprite_atlas = Some(draft);
}

impl AtlasDraft {
    fn read_publication(&mut self, project: &Path) {
        let Some(meta) = crate::canvas_preview::asset_meta(&self.path) else { return };
        let open = SpriteAssetIndex::scan(project).and_then(|index| SpriteAtlasCatalog::open(project, &index).map(|catalog| (index, catalog)));
        match open {
            Ok((index, catalog)) => {
                self.set_manifest(catalog.manifest(meta.guid).cloned());
                self.stale = self.packed.is_some() && !catalog.is_current(meta.guid);
                self.publication_error = catalog.warnings().iter().find(|warning| warning.contains(&meta.guid.to_string())).cloned();
                self.watch_inputs(project, &index);
            }
            Err(err) => { self.publication_error = Some(format!("Read published Atlas catalog: {err}. Retry Pack.")); }
        }
    }

    fn watch_inputs(&mut self, project: &Path, index: &SpriteAssetIndex) {
        let mut paths = vec![self.path.clone(), AssetMeta::sidecar_path(&self.path)];
        for entry in &self.applied.entries {
            if let SpriteAtlasEntry::Folder { path } = entry { paths.push(project.join(path)); }
        }
        if let Some(manifest) = &self.packed {
            let guids: std::collections::BTreeSet<_> = manifest.entries.iter().map(|entry| entry.key.guid).collect();
            for guid in guids {
                if let Ok(source) = index.resolve(Some(guid), "") {
                    paths.extend([source.path.clone(), AssetMeta::sidecar_path(&source.path)]);
                    if let Some(dir) = source.path.parent() { paths.push(dir.to_owned()); }
                }
            }
        }
        self.watched_inputs = paths.into_iter().map(|path| {
            let stamp = file_stamp(&path);
            (path, stamp)
        }).collect();
    }
}

pub(crate) fn inputs_changed(state: &mut EditorState) -> bool {
    let Some(draft) = state.sprite_atlas.as_mut().filter(|draft| state.selected_asset.as_deref() == Some(draft.path())) else { return false };
    let mut changed = false;
    for (path, previous) in &mut draft.watched_inputs {
        let stamp = file_stamp(path);
        changed |= stamp != *previous;
        *previous = stamp;
    }
    changed
}

pub(crate) fn set_preview_publication(state: &mut EditorState, manifest: &SpriteAtlasManifest, stale_reason: Option<&str>) {
    let Some(draft) = state.sprite_atlas.as_mut() else { return };
    if draft.packed.as_ref().is_none_or(|old| old.content_key != manifest.content_key) {
        draft.set_manifest(Some(manifest.clone()));
    }
    if let Some(reason) = stale_reason {
        draft.stale = true;
        if draft.publication_error.as_deref() != Some(reason) { draft.publication_error = Some(reason.into()); }
    } else if draft.publication_error.take().is_some() {
        draft.stale = false;
    }
}

pub(crate) fn revert(state: &mut EditorState) {
    if state.sprite_atlas.as_ref().is_some_and(AtlasDraft::packing) { return; }
    let Some(draft) = state.sprite_atlas.take() else { return };
    let mut reloaded = AtlasDraft::load(&draft.path);
    reloaded.selected = draft.selected;
    reloaded.page = draft.page;
    reloaded.padding_overlay = draft.padding_overlay;
    reloaded.preview = draft.preview;
    reloaded.read_publication(&state.project_root);
    state.sprite_atlas = Some(reloaded);
}

pub(crate) fn preview_atlas_page(state: &EditorState) -> Option<(PathBuf, u32)> {
    let draft = state.sprite_atlas.as_ref()?;
    if draft.packed.is_some() && state.selected_asset.as_deref() == Some(&draft.path) { Some((draft.path.clone(), draft.page)) } else { None }
}

pub(crate) fn set_page_preview_error(state: &mut EditorState, path: &Path, page_index: u32, error: Option<String>) {
    let Some(draft) = state.sprite_atlas.as_mut().filter(|draft| draft.path == path) else { return };
    if let Some(error) = error { draft.page_errors.insert(page_index, error); } else { draft.page_errors.remove(&page_index); }
}

pub(crate) fn zoom_preview(state: &mut EditorState, view: UiRect, pos: [f32; 2], delta: f32) {
    let Some(draft) = &mut state.sprite_atlas else { return };
    if let Some(size) = draft.page_size() { draft.preview.zoom_at(view, size, 0.0, pos, delta); }
}

pub(crate) fn select_preview_entry(state: &mut EditorState, view: UiRect, pos: [f32; 2]) {
    let Some(draft) = &mut state.sprite_atlas else { return };
    let Some(transform) = draft.preview_transform(view) else { return };
    let [px, py] = transform.to_source(pos);
    let Some(manifest) = &draft.packed else { return };
    if let Some(entry) = manifest.entries.iter().find(|entry| {
        let [x, y, w, h] = entry.content_rect_px.map(|side| side as f32);
        entry.page_index == draft.page && px >= x && px < x + w && py >= y && py < y + h
    }) { draft.selected = Some(entry.key); }
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let fallback;
    let draft = if let Some(draft) = state.sprite_atlas.as_ref().filter(|draft| draft.path == path) { draft } else {
        fallback = AtlasDraft::load(path);
        &fallback
    };
    let root = tree.spawn("SpriteAtlasInspector", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true, fill_color: pk::SIDE, ..Default::default() });
    use crate::sprite_authoring_ui as layout;
    let body = layout::content(tree, state, root, "SpriteAtlasBody", w, state.insp_scroll, 8.0);
    layout::title(tree, state, body, "SpriteAtlasTitle", &path.file_name().unwrap_or_default().to_string_lossy(), path);
    let width = layout::inner_width(tree, body);
    picker(tree, state, body, "SpriteAtlasSizePickBtn", "Max Page Size", &draft.author.max_page_size.to_string());
    edit_field(tree, state, body, "AtlasPadding", "Padding (px)", &draft.padding_value(), draft.invalid_padding.is_some());
    members::build(tree, state, body, draft, [w, h]);
    if let Some(manifest) = &draft.packed {
        let summary = manifest.normal_summary;
        layout::message(tree, body, "SpriteAtlasNormalSummary", &format!("Paired Normal Textures: {} · Auto-derived Slices: {}", summary.paired_normal_textures, summary.derived_slices), pk::MUTED);
    }
    let can_submit = draft.can_apply();
    let pack_label = if draft.packing() { "Packing…" } else if draft.packed.is_some() { "Repack" } else { "Pack" };
    draft.history.build(tree, state, body, width, draft.packing());
    layout::buttons_enabled(tree, state, body, "SpriteAtlasActions", width, [
        ("SpriteAtlasRevertBtn", "Revert", !draft.packing()), ("SpriteAtlasApplyBtn", "Apply", can_submit),
        ("SpriteAtlasPackBtn", pack_label, can_submit && !draft.author.entries.is_empty()),
    ]);
    if let Some(error) = draft_diagnostic(draft) {
        issue(tree, body, "AtlasError", error, width);
        if error.contains("Ownership conflict:") {
            action(tree, state, body, "SpriteAtlasLocateConflictBtn", "Locate Other Atlas");
        } else if normal_conflict_paths(error).is_some() {
            layout::buttons(tree, state, body, "SpriteAtlasNormalConflictActions", width, &[("SpriteAtlasConflictLocate_0", "Locate first albedo"), ("SpriteAtlasConflictLocate_1", "Locate second albedo")]);
        }
    }
    if draft.invalid_padding.is_some() { issue(tree, body, "AtlasPaddingError", "Padding requires 0 or an integer from 2 to 8 px.", width); }
    let Some(manifest) = &draft.packed else {
        let missing = draft.watched_inputs.get(path) == Some(&None);
        let sample = !missing && draft.load_error.is_none() && !draft.applied.entries.is_empty();
        let status = if missing { "Saved atlas file is unavailable" }
            else if draft.packing() { "Packing… · Saved member sample" }
            else if sample { "Not packed · Saved member sample" }
            else if draft.author.entries.is_empty() { "Add Sprite or Folder" }
            else { "Not packed" };
        layout::message(tree, body, "AtlasStatus", status, if missing || draft.dirty() { pk::WARN } else { pk::MUTED });
        if !missing && draft.author.entries != draft.applied.entries {
            layout::message(tree, body, "AtlasSampleDraftHint", "Apply to preview member changes.", pk::WARN);
        }
        if sample {
            // The same path-backed slot as the Project detail drawer. Its worker samples the
            // on-disk document and tracks member textures, sidecars and folder dependencies.
            crate::inspector_components::static_preview::attach(tree, body, state, path, width, h);
        }
        return root;
    };
    let status = if draft.packing() { "Packing…" } else if draft.stale || draft.dirty() || draft.error.is_some() || draft.page_errors.contains_key(&draft.page) {
        if draft.stale || draft.dirty() { "Last successful pack · Out of date · Apply or Repack" } else { "Last successful pack" }
    } else if draft.author.entries.is_empty() { "Add Sprite or Folder" } else { "Published" };
    layout::message(tree, body, "AtlasStatus", status, if draft.stale || draft.dirty() { pk::WARN } else { pk::MUTED });
    let Some(page) = manifest.pages.get(draft.page as usize) else { return root };
    let pagers = kit::row(tree, "SpriteAtlasPageControls", 27.0, 4.0, [0.0; 2]);
    page_button(tree, state, pagers, PAGE_PREV, "‹");
    let page_label = kit::text_grow(tree, "AtlasPageNumber", &format!("Page {} of {}", page.page_index + 1, manifest.pages.len()), 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(pagers, page_label);
    page_button(tree, state, pagers, PAGE_NEXT, "›");
    tree.add_child(body, pagers);
    let count = manifest.entries.iter().filter(|entry| entry.page_index == page.page_index).count();
    let usage = page.occupied_pixels as f64 / (f64::from(page.width) * f64::from(page.height)) * 100.0;
    let format = if page.srgb { "sRGB (Albedo · Clear Transparent)" } else { "Linear (Normal · Clear Flat #8080FF)" };
    layout::message(tree, body, "SpriteAtlasPageInfo", &format!("Page {:02} / {:02} · {}×{} · {format}", page.page_index, manifest.pages.len(), page.width, page.height), pk::HI);
    layout::message(tree, body, "AtlasPageSummary", &format!("{count} entries · {usage:.0}% occupied"), pk::MUTED);
    layout::buttons(tree, state, body, "AtlasPreviewTools", width, &[("SpriteAtlasFitBtn", "Fit"), ("SpriteAtlasOneToOneBtn", "1:1"), ("SpriteAtlasPaddingToggle", "Padding"), ("SpriteAtlasInspectEntryBtn", "Entries")]);
    if let Some(reason) = draft.page_preview_error(page.page_index) {
        issue(tree, body, "AtlasPageFallback", &format!("Source fallback · page_index {} · {count} affected entries (see Entries). {reason}", page.page_index), width);
    } else if draft.stale && draft.publication_error.is_some() {
        issue(tree, body, "AtlasPageFallback", &format!("Runtime Source fallback · page_index {} · {count} entries (see Entries).", page.page_index), width);
    }
    let view_w = width.round().max(1.0);
    let view_h = (h * 0.35).clamp(100.0, 320.0).round();
    let view = tree.spawn("SpriteAtlasPagePreview", WidgetKind::ViewportSlot { view_id: ATLAS_VIEW_ID, title: "Sprite atlas page".into() }, UiStyle {
        width: Some(view_w), height: Some(view_h), clip_children: true, flex_shrink: 0.0, fill_color: pk::INPUT, ..Default::default()
    });
    let transform = draft.preview_transform(UiRect { x: 0.0, y: 0.0, width: view_w, height: view_h }).unwrap();
    let entries = || manifest.entries.iter().filter(|entry| entry.page_index == page.page_index);
    if draft.padding_overlay {
        let pad = draft.applied.padding_px as f32;
        for entry in entries() {
            let [x, y, w, h] = entry.content_rect_px.map(|side| side as f32);
            preview_outline(tree, view, "Padding", transform.rect([x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad]), pk::IC_CANVAS);
        }
    }
    if let Some(entry) = entries().find(|entry| Some(entry.key) == draft.selected) {
        let [x, y, w, h] = transform.rect(entry.content_rect_px.map(|side| side as f32));
        if draft.preview.is_fit() && (w < 4.0 || h < 4.0) {
            // Fit can reduce a small entry to a fraction of a pixel. Keep its locator visible.
            let [marked_w, marked_h] = [w.max(4.0), h.max(4.0)];
            preview_outline(tree, view, "region", [x + (w - marked_w) * 0.5, y + (h - marked_h) * 0.5, marked_w, marked_h], pk::WARN);
            preview_outline(tree, view, "SelectedContent", [x, y, w, h], pk::WARN);
        } else {
            preview_outline(tree, view, "region", [x, y, w, h], pk::WARN);
        }
    }
    tree.add_child(body, view);
    if let Some(entry) = draft.selected.and_then(|key| manifest.entries.iter().find(|entry| entry.key == key)) {
        let caption = region_name(state, entry.key);
        layout::message(tree, body, "AtlasEntryDetail", &format!("{caption} · {:?} px · {:?}", entry.content_rect_px, entry.filter_mode), pk::HI);
    }
    root
}

fn draft_diagnostic(draft: &AtlasDraft) -> Option<&str> { draft.load_error.as_deref().or(draft.error.as_deref()).or(draft.publication_error.as_deref()) }

fn normal_conflict_paths(error: &str) -> Option<[&str; 2]> {
    let (_, conflict) = error.split_once(" has conflicting rectangles ")?;
    let (_, origins) = conflict.split_once(" from ")?;
    let (first, second) = origins.split_once(" and [")?;
    let (_, second) = second.split_once(" from ")?;
    Some([first, second])
}

fn preview_outline(tree: &mut UiTree, view: UiNodeId, name: &str, [x, y, w, h]: [f32; 4], color: [f32; 4]) {
    let size = &tree.get(view).unwrap().style;
    if x + w <= 0.0 || y + h <= 0.0 || x >= size.width.unwrap() || y >= size.height.unwrap() { return; }
    let outline = tree.spawn(format!("SpriteAtlasPagePreview::{name}"), WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(w), height: Some(h), overlay: true, corner_radius: 0.0,
        border_color: color, border_width: 1.0, ..Default::default()
    });
    tree.add_child(view, outline);
}

fn text(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4], width: f32) {
    let label = kit::text(tree, id, value, 11.0, color, FontKind::Sans, Some(width));
    tree.add_child(parent, label);
}

fn region_name(state: &EditorState, key: SpriteKey) -> String {
    for entry in state.asset_index.iter().filter(|entry| crate::canvas_ops::image_asset(&entry.path)) {
        if let Some(meta) = crate::canvas_preview::asset_meta(&entry.path).filter(|meta| meta.guid == key.guid) {
            let name = meta.sprite.slices.iter().find(|slice| slice.id == key.slice_id).map_or("Whole Sprite", |slice| &slice.name);
            return format!("{} / {name} #{}", entry.name, key.slice_id);
        }
    }
    format!("{} #{}", key.guid, key.slice_id)
}

pub(crate) fn entry_choice(index: usize, key: SpriteKey) -> String {
    format!("SpriteAtlasEntry_{index}-{}-{}", key.slice_id, key.guid)
}

pub(crate) fn picker_entries(state: &EditorState, id: &str) -> Option<Vec<MenuEntry>> {
    if let Some(entries) = members::picker_entries(state, id) { return Some(entries); }
    Some(match id {
        "SpriteAtlasSizePickBtn" => [2048, 4096].into_iter().map(|size| item(format!("SpriteAtlasSize_{size}"), None, size.to_string(), "")).collect(),
        "SpriteAtlasInspectEntryBtn" => {
            let draft = state.sprite_atlas.as_ref()?;
            let entries: Vec<_> = draft.packed.as_ref()?.entries.iter().enumerate().filter(|(_, entry)| entry.page_index == draft.page).collect();
            let page = state.canvas_picker_page.min(entries.len().saturating_sub(1) / 12);
            let mut items: Vec<_> = entries.iter().skip(page * 12).take(12).map(|(index, entry)| item(entry_choice(*index, entry.key), None, region_name(state, entry.key), if draft.stale || draft.page_errors.contains_key(&draft.page) { "Source fallback" } else { "" })).collect();
            if page > 0 { items.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            if (page + 1) * 12 < entries.len() { items.push(item("CanvasPickerNext", None, "Next", "")); }
            items
        }
        _ => return None,
    })
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState) -> bool {
    if name == "AssetCreate_SpriteAtlas" { create(state); return true; }
    if !name.starts_with("SpriteAtlas") && !matches!(name, "CanvasEdit_AtlasPadding" | PAGE_PREV | PAGE_NEXT) { return false; }
    let Some(path) = active_path(state) else { return false };
    inspect(state, &path);
    if state.sprite_atlas.as_ref().is_none_or(|draft| draft.path != path) { return true; }
    if state.sprite_atlas.as_ref().is_some_and(AtlasDraft::packing)
        && !matches!(name, PAGE_PREV | PAGE_NEXT | "SpriteAtlasFitBtn" | "SpriteAtlasOneToOneBtn" | "SpriteAtlasPaddingToggle" | "SpriteAtlasInspectEntryBtn")
        && !name.starts_with("SpriteAtlasEntry_") { return true; }
    if members::handle_command(name, state) { return true; }
    if matches!(name, "SpriteAtlasSizePickBtn" | "SpriteAtlasInspectEntryBtn") {
        state.canvas_picker = Some(name.into());
        state.canvas_picker_page = 0;
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if name == "CanvasEdit_AtlasPadding" {
        if state.focused_input != FocusedInput::InspectorCanvas || state.numeric_field.as_deref() != Some("AtlasPadding") {
            state.focused_input = FocusedInput::InspectorCanvas;
            state.numeric_field = Some("AtlasPadding".into());
            state.numeric_draft = state.sprite_atlas.as_ref().unwrap().padding_value();
            state.canvas_replace_draft = true;
        }
        return true;
    }
    if matches!(name, "SpriteAtlasApplyBtn" | "SpriteAtlasPackBtn") { save(state, name == "SpriteAtlasPackBtn"); return true; }
    if name == "SpriteAtlasRevertBtn" { revert(state); return true; }
    if matches!(name, "SpriteAtlasUndoBtn" | "SpriteAtlasRedoBtn") { return history(state, name == "SpriteAtlasRedoBtn"); }
    if let Some(index) = name.strip_prefix("SpriteAtlasConflictLocate_").and_then(|raw| raw.parse::<usize>().ok()) {
        if let Some(relative) = state.sprite_atlas.as_ref().and_then(draft_diagnostic).and_then(normal_conflict_paths).and_then(|paths| paths.get(index).copied()) {
            let source = state.project_root.join(relative);
            if source.is_file() && source.starts_with(&state.assets_root) { crate::tile_palette::reveal_path(state, source); }
        }
        return true;
    }
    if name == "SpriteAtlasLocateConflictBtn" {
        let draft = state.sprite_atlas.as_ref().unwrap();
        if let Some(reason) = &draft.error
            && let Some(other) = state.asset_index.iter().find(|entry| entry.path != path && is_atlas(&entry.path)
                && reason.contains(&format!("{} (", state.rel_path(&entry.path))))
        {
            let other = other.path.clone();
            if let Some(dir) = other.parent() { state.open_folder(dir.to_owned()); }
        }
        return true;
    }
    let draft = state.sprite_atlas.as_mut().unwrap();
    if draft.path != path { return true; }
    if let Some(size) = name.strip_prefix("SpriteAtlasSize_").and_then(|raw| raw.parse::<u32>().ok()).filter(|size| matches!(size, 2048 | 4096)) {
        if size != draft.author.max_page_size { draft.checkpoint(); }
        draft.author.max_page_size = size;
        draft.error = None;
    } else if let Some(row) = name.strip_prefix("SpriteAtlasEntry_") {
        if let Some((index, key)) = members::keyed_row(row)
            && let Some(entry) = draft.packed.as_ref().and_then(|manifest| manifest.entries.get(index))
            && entry.key == key && entry.page_index == draft.page
        {
            draft.selected = Some(entry.key);
        }
    } else {
        match name {
            PAGE_PREV | PAGE_NEXT => draft.turn_page(name == PAGE_NEXT),
            "SpriteAtlasPaddingToggle" => draft.padding_overlay = !draft.padding_overlay,
            "SpriteAtlasFitBtn" => draft.preview = PreviewCamera::default(),
            "SpriteAtlasOneToOneBtn" => draft.preview = PreviewCamera::one_to_one(),
            _ => return false,
        }
    }
    true
}

fn page_button(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, label: &str) {
    let btn = kit::text_btn(tree, state, id, None, label, false, 24.0, true, false, pk::TEXT);
    tree.set_style(btn, UiStyle { width: Some(24.0), flex_shrink: 0.0, ..tree.get(btn).unwrap().style });
    tree.add_child(row, btn);
}

fn create_path(state: &EditorState) -> std::io::Result<PathBuf> {
    use crate::asset_db::creation;
    use std::io::{Error, ErrorKind};
    let folder = if state.current_dir.starts_with(&state.assets_root) { &state.current_dir } else { &state.assets_root };
    let content = ron::ser::to_string_pretty(&SpriteAtlas::default(), ron::ser::PrettyConfig::default()).map_err(Error::other)?;
    for index in 1..=10000 {
        let name = if index == 1 { "New Sprite Atlas.spriteatlas.ron".into() } else { format!("New Sprite Atlas {index}.spriteatlas.ron") };
        let path = folder.join(name);
        match creation::create(state, &path, content.as_bytes(), ImporterKind::SpriteAtlas) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(Error::other("Cannot choose an unused Sprite Atlas name"))
}

fn create(state: &mut EditorState) {
    match create_path(state) {
        Ok(path) => {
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

#[cfg(test)]
mod guard_tests;

#[cfg(test)]
#[path = "sprite_atlas_ui/menu_review_tests.rs"]
mod menu_review_tests;
