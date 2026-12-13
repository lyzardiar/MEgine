//! Sprite Atlas author rows, source expansion, and validated member edits.

use super::{AtlasDraft, active_path};
use crate::kit;
use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use crate::theme_ext::pk;
use me_asset::{SpriteAssetIndex, SpriteAtlasEntry, SpriteKey, SpriteMode};
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::cell::{Ref, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const ROW_HEIGHT: f32 = 22.0;
const MENU: &str = "SpriteAtlasMemberMenu_";
const CHILD: &str = "SpriteAtlasMemberChild_";
const FOLD: &str = "SpriteAtlasFold_";

#[derive(Default)]
pub(super) struct MemberView {
    snapshot: RefCell<Option<MemberSnapshot>>,
    expanded: BTreeSet<usize>,
    error: Option<String>,
}

struct MemberSnapshot {
    revision: u64,
    index: Result<SpriteAssetIndex, String>,
    rows: Vec<Result<Vec<SpriteKey>, String>>,
    origins: BTreeMap<SpriteKey, Vec<usize>>,
}

impl MemberView {
    pub(super) fn update(&self, project: &Path, revision: u64, entries: &[SpriteAtlasEntry], index: Result<SpriteAssetIndex, String>) {
        let mut origins = BTreeMap::<_, Vec<_>>::new();
        let rows = entries.iter().enumerate().map(|(row, entry)| {
            let index = index.as_ref().map_err(Clone::clone)?;
            let mut keys = entry.resolve_keys(project, index).map_err(|error| error.to_string())?;
            keys.sort_unstable();
            keys.dedup();
            for &key in &keys { origins.entry(key).or_default().push(row); }
            Ok(keys)
        }).collect();
        self.snapshot.replace(Some(MemberSnapshot { revision, index, rows, origins }));
    }

    fn snapshot(&self, state: &EditorState, entries: &[SpriteAtlasEntry]) -> Ref<'_, MemberSnapshot> {
        if self.snapshot.borrow().as_ref().is_none_or(|snapshot| snapshot.revision != state.asset_index_revision) {
            self.update(&state.project_root, state.asset_index_revision, entries, SpriteAssetIndex::scan(&state.project_root).map_err(|error| error.to_string()));
        }
        Ref::map(self.snapshot.borrow(), |snapshot| snapshot.as_ref().unwrap())
    }
}

impl MemberSnapshot {
    fn sprite(&self, key: SpriteKey) -> Option<&me_asset::SpriteAssetSource> {
        self.index.as_ref().ok()?.resolve(Some(key.guid), "").ok()
    }

    fn caption(&self, key: SpriteKey) -> String {
        let Some(source) = self.sprite(key) else { return format!("{} #{}", key.guid, key.slice_id) };
        sprite_caption(&source.relative, &source.meta.sprite, key.slice_id)
    }
}

fn sprite_caption(path: &str, settings: &me_asset::SpriteImportSettings, id: u32) -> String {
    let name = settings.slices.iter().find(|slice| slice.id == id).map_or("Whole Sprite", |slice| &slice.name);
    format!("{} / {name} #{id}", path.rsplit('/').next().unwrap_or(path))
}

fn member_path(entry: &SpriteAtlasEntry) -> &str {
    match entry { SpriteAtlasEntry::Folder { path } | SpriteAtlasEntry::Sprite { path, .. } => path }
}

fn author_caption(entry: &SpriteAtlasEntry, snapshot: &MemberSnapshot) -> String {
    match entry {
        SpriteAtlasEntry::Folder { path } => format!("Folder · {}", path.rsplit('/').next().unwrap_or(path)),
        SpriteAtlasEntry::Sprite { guid, path, slice_id } => {
            let key = SpriteKey { guid: *guid, slice_id: *slice_id };
            let source = if snapshot.sprite(key).is_some() { snapshot.caption(key) } else { format!("{} #{slice_id}", path.rsplit('/').next().unwrap_or(path)) };
            format!("Sprite · {source}")
        }
    }
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, body: UiNodeId, draft: &AtlasDraft, [w, _]: [f32; 2]) {
    let area = tree.spawn("SpriteAtlasMembers", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 2.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(body, area);
    let header = kit::row(tree, "SpriteAtlasMembers::Header", ROW_HEIGHT, 3.0, [0.0; 2]);
    let label = kit::text_grow(tree, "AtlasMemberCount", &format!("Members ({})", draft.author.entries.len()), 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(header, label);
    let (add_id, color) = if draft.packing() { ("SpriteAtlasAddBtn::disabled", pk::DIM) } else { ("SpriteAtlasAddBtn", pk::TEXT) };
    let add = kit::text_btn(tree, state, add_id, None, "Add", true, ROW_HEIGHT, false, false, color);
    tree.add_child(header, add);
    tree.add_child(area, header);

    let snapshot = draft.members.snapshot(state, &draft.author.entries);
    let list = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, clip_children: true, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(area, list);

    let rows = draft.author.entries.iter().enumerate().flat_map(|(row, entry)| {
        let keys = snapshot.rows[row].as_ref().ok().filter(|_| draft.members.expanded.contains(&row));
        std::iter::once((row, entry, None)).chain(keys.into_iter().flatten().enumerate().map(move |(child, key)| (row, entry, Some((child, *key)))))
    });
    for (row, entry, child) in rows {
        let row_node = kit::row(tree, format!("AtlasMemberRow{row}{}", child.map_or_else(String::new, |(id, _)| format!("_{id}"))), ROW_HEIGHT, 2.0, [0.0; 2]);
        let folder = child.is_none() && matches!(entry, SpriteAtlasEntry::Folder { .. });
        let fold_id = format!("{FOLD}{row}");
        if folder {
            let glyph = if draft.members.expanded.contains(&row) { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT };
            let fold = kit::icon_btn(tree, state, &fold_id, glyph, ROW_HEIGHT, 12.0, false, pk::MUTED);
            tree.add_child(row_node, fold);
        } else if child.is_some() {
            let indent = kit::fixed(tree, "AtlasMember::indent", ROW_HEIGHT, 1.0);
            tree.add_child(row_node, indent);
        }
        let (id, label, error) = if let Some((_, key)) = child {
            (format!("{CHILD}{row}-{}-{}", key.slice_id, key.guid), snapshot.caption(key), false)
        } else {
            (format!("{MENU}{row}"), author_caption(entry, &snapshot), snapshot.rows[row].is_err())
        };
        let source = child.and_then(|(_, key)| snapshot.sprite(key)).map_or(member_path(entry), |sprite| &sprite.relative);
        crate::sprite_authoring_ui::hint(state, &id, &label, &state.project_root.join(source));
        let active = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(&id);
        let (fill_color, _, _) = kit::row_fill(state, &id, active, true);
        let button = tree.spawn(&id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            direction: FlexDir::Row, width: Some(0.0), height: Some(ROW_HEIGHT), flex_grow: 1.0, gap: 4.0, pad: Some([4.0, 0.0, 4.0, 0.0]), align_items: Some(me_ui::Align::Center),
            fill_color, border_width: if active { 1.0 } else { 0.0 }, border_color: pk::PINK, ..Default::default()
        });
        if error {
            let icon = kit::icon(tree, format!("{id}::warning"), ic::TRIANGLE_ALERT, 12.0, pk::WARN);
            tree.add_child(button, icon);
        }
        let label = kit::text_grow(tree, format!("{id}::label"), &label, 11.0, if error { pk::WARN } else { pk::TEXT }, FontKind::Sans);
        tree.add_child(button, label);
        let more = kit::icon(tree, format!("{id}::more"), ic::MORE_VERTICAL, 12.0, pk::MUTED);
        tree.add_child(button, more);
        tree.add_child(row_node, button);
        tree.add_child(list, row_node);
    }

    let unique = snapshot.origins.len();
    let shared = snapshot.origins.values().filter(|rows| rows.len() > 1).count();
    let count = if shared == 0 { format!("{unique} unique keys") } else { format!("{unique} unique keys · {shared} shared") };
    super::text(tree, area, "AtlasUniqueMemberCount", &count, pk::MUTED, (w - 30.0).max(20.0));
    if let Some(message) = draft.members.error.as_deref().or_else(|| snapshot.index.as_ref().err().map(String::as_str)) {
        let width = (w - 30.0).max(20.0);
        let message = crate::inspector_canvas_controls::wrap_caption(&format!("⚠ {message}"), width);
        let mut line_number = 0;
        for line in message.lines() {
            let mut remaining = line;
            while !remaining.is_empty() {
                let len = if kit::measure(remaining, 11.0, FontKind::Sans) + 3.0 <= width { remaining.len() } else {
                    remaining.char_indices().skip(1).map(|(end, _)| end).take_while(|&end| kit::measure(&remaining[..end], 11.0, FontKind::Sans) + 3.0 <= width)
                        .last().unwrap_or_else(|| remaining.chars().next().unwrap().len_utf8())
                };
                super::text(tree, area, &format!("AtlasMemberError{line_number}"), &remaining[..len], pk::WARN, width);
                remaining = &remaining[len..];
                line_number += 1;
            }
        }
    }
}

pub(crate) fn attach_tooltip(tree: &mut UiTree, root: UiNodeId, state: &EditorState, [w, h]: [f32; 2]) -> bool {
    if state.open_menu != OpenMenu::None { return false; }
    let id = state.hovered.as_str();
    let target = if let Some(row) = id.strip_prefix(MENU).or_else(|| id.strip_prefix(FOLD)) {
        row.parse::<usize>().ok().map(|row| (row, None))
    } else {
        id.strip_prefix(CHILD).and_then(keyed_row).map(|(row, key)| (row, Some(key)))
    };
    let Some((row, child)) = target else { return false };
    let Some(rect) = crate::workspace::find_rect(tree, id) else { return false };
    let Some(draft) = state.sprite_atlas.as_ref() else { return false };
    let Some(entry) = draft.author.entries.get(row) else { return false };
    let snapshot = draft.members.snapshot(state, &draft.author.entries);
    let caption = child.map_or_else(|| author_caption(entry, &snapshot), |key| snapshot.caption(key));
    let path = child.or_else(|| match entry {
        SpriteAtlasEntry::Sprite { guid, slice_id, .. } => Some(SpriteKey { guid: *guid, slice_id: *slice_id }),
        _ => None,
    }).and_then(|key| snapshot.sprite(key)).map_or(member_path(entry), |source| &source.relative);
    let labels = [caption.as_str(), path];
    let width = (labels.iter().map(|label| kit::measure(label, 11.0, FontKind::Sans)).fold(0.0, f32::max) + 16.0).min((w - 12.0).max(1.0));
    let height = 42.0;
    let below = rect.y + rect.height + 4.0;
    let [x, y] = if rect.x >= width + 8.0 { [rect.x - width - 4.0, rect.y.min((h - height).max(0.0))] } else {
        [rect.x.min((w - width - 6.0).max(0.0)), if below + height < h { below } else { (rect.y - height - 4.0).max(0.0) }]
    };
    let tip = tree.spawn("AtlasMemberTooltip", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(width), height: Some(height), padding: 4.0, gap: 0.0,
        popup: true, hit_test_transparent: true, fill_color: pk::POPOVER, border_width: 1.0, border_color: pk::LINE, ..Default::default()
    });
    for (line, label) in labels.into_iter().enumerate() {
        super::text(tree, tip, &format!("AtlasMemberTooltip::{line}"), label, pk::HI, (width - 8.0).max(1.0));
    }
    tree.add_child(root, tip);
    true
}

pub(super) fn keyed_row(id: &str) -> Option<(usize, SpriteKey)> {
    let (row, target) = id.split_once('-')?;
    let (slice, guid) = target.split_once('-')?;
    Some((row.parse().ok()?, SpriteKey { guid: guid.parse().ok()?, slice_id: slice.parse().ok()? }))
}

fn row_target(snapshot: &MemberSnapshot, row: usize, child: Option<SpriteKey>) -> Option<SpriteKey> {
    let keys = snapshot.rows.get(row)?.as_ref().ok()?;
    if let Some(key) = child { keys.binary_search(&key).ok().map(|index| keys[index]) } else { keys.first().copied() }
}

fn paginate(state: &EditorState, choices: Vec<MenuEntry>, size: usize) -> Vec<MenuEntry> {
    let page = state.canvas_picker_page.min(choices.len().saturating_sub(1) / size);
    let next = (page + 1) * size < choices.len();
    let mut entries: Vec<_> = choices.into_iter().skip(page * size).take(size).collect();
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if next { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    entries
}

fn info(label: impl Into<String>) -> MenuEntry { item_ex("", None, label, "", false, false) }

pub(super) fn picker_entries(state: &EditorState, id: &str) -> Option<Vec<MenuEntry>> {
    if id == "SpriteAtlasAddBtn" {
        return Some(vec![item("SpriteAtlasAddSpriteBtn", None, "Sprite", ""), item("SpriteAtlasAddFolderBtn", None, "Folder", "")]);
    }
    if !matches!(id, "SpriteAtlasAddSpriteBtn" | "SpriteAtlasAddFolderBtn") && !id.starts_with(MENU) && !id.starts_with(CHILD) { return None; }
    let draft = state.sprite_atlas.as_ref()?;
    if id == "SpriteAtlasAddFolderBtn" {
        let mut entries = vec![item("SpriteAtlasFolder_current", None, "Current Folder", "")];
        let choices = state.asset_index.iter().enumerate().filter(|(_, entry)| entry.is_dir)
            .map(|(row, entry)| item(format!("SpriteAtlasFolder_{}~{row}", state.asset_index_revision), None, state.rel_path(&entry.path), "")).collect();
        entries.extend(paginate(state, choices, 13));
        return Some(entries);
    }
    let snapshot = draft.members.snapshot(state, &draft.author.entries);
    if id == "SpriteAtlasAddSpriteBtn" {
        let mut entries = Vec::new();
        if let Ok(index) = &snapshot.index {
            for (row, entry) in state.asset_index.iter().enumerate() {
                if entry.is_dir || !crate::canvas_ops::image_asset(&entry.path) { continue; }
                let relative = state.rel_path(&entry.path);
                let Ok(source) = index.resolve(None, &relative) else { continue };
                let guid = source.meta.guid;
                if guid.is_zero() || index.resolve(Some(guid), &relative).is_err() { continue; }
                let settings = &source.meta.sprite;
                let ids = std::iter::once(0).chain(settings.slices.iter().filter(|_| settings.mode == SpriteMode::Multiple).map(|slice| slice.id));
                entries.extend(ids.map(|id| item(format!("SpriteAtlasSprite_{row}-{id}-{guid}"), None, sprite_caption(&relative, settings, id), &relative)));
            }
        }
        if entries.is_empty() { entries.push(info("No imported Sprites")); }
        return Some(paginate(state, entries, 14));
    }
    let (row, child) = if let Some(row) = id.strip_prefix(MENU) { (row.parse::<usize>().ok()?, None) }
        else if let Some((row, child)) = id.strip_prefix(CHILD).and_then(keyed_row) { (row, Some(child)) } else { return None };
    let entry = draft.author.entries.get(row)?;
    let folder = child.is_none() && matches!(entry, SpriteAtlasEntry::Folder { .. });
    let key = (!folder).then(|| row_target(&snapshot, row, child)).flatten();
    let path = key.and_then(|key| snapshot.sprite(key)).map_or(member_path(entry), |source| &source.relative);
    let mut items = vec![info(path)];
    if let Some(key) = key { items.push(info(snapshot.caption(key))); }
    let target = child.map_or_else(|| row.to_string(), |key| format!("{row}-{}-{}", key.slice_id, key.guid));
    if key.is_some() || folder && snapshot.rows[row].is_ok() {
        items.push(item(format!("SpriteAtlasLocate_{target}"), None, "Locate Source", ""));
    } else if let Err(error) = &snapshot.rows[row] {
        items.push(info(error));
    }
    if child.is_none() { items.push(item(format!("SpriteAtlasRemove_{row}"), None, "Remove", "")); }
    if folder && let Ok(keys) = &snapshot.rows[row] {
        items.push(info(format!("{} resolved keys", keys.len())));
    }
    if let Some(key) = key && let Some(origins) = snapshot.origins.get(&key).filter(|rows| rows.len() > 1) {
        items.push(info(format!("{} author entries share this key", origins.len())));
        let entries = origins.iter().map(|&row| {
            let entry = &draft.author.entries[row];
            let kind = if matches!(entry, SpriteAtlasEntry::Folder { .. }) { "Folder" } else { "Sprite" };
            info(format!("{kind} · {}", member_path(entry)))
        }).collect();
        items.extend(paginate(state, entries, 9));
    }
    Some(items)
}

pub(super) fn handle_command(name: &str, state: &mut EditorState) -> bool {
    if matches!(name, "SpriteAtlasAddBtn" | "SpriteAtlasAddSpriteBtn" | "SpriteAtlasAddFolderBtn") || name.starts_with(MENU) || name.starts_with(CHILD) {
        state.canvas_picker = Some(name.into());
        state.canvas_picker_page = 0;
        state.open_menu = OpenMenu::CanvasPicker;
    } else if let Some(value) = name.strip_prefix("SpriteAtlasSprite_") {
        if let Some((row, key)) = keyed_row(value) && let Some(asset) = state.asset_index.get(row) {
            add_entry(state, SpriteAtlasEntry::Sprite { guid: key.guid, path: state.rel_path(&asset.path), slice_id: key.slice_id });
        }
    } else if let Some(value) = name.strip_prefix("SpriteAtlasFolder_") {
        if value == "current" { add(state, &state.current_dir.clone(), None); }
        else if let Some((revision, row)) = value.split_once('~')
            && revision.parse::<u64>().ok() == Some(state.asset_index_revision)
            && let Some(path) = row.parse::<usize>().ok().and_then(|row| state.asset_index.get(row))
                .filter(|entry| entry.is_dir).map(|entry| entry.path.clone())
        {
            add(state, &path, None);
        }
    } else if let Some(row) = name.strip_prefix(FOLD).and_then(|id| id.parse::<usize>().ok()) {
        let draft = state.sprite_atlas.as_mut().unwrap();
        if matches!(draft.author.entries.get(row), Some(SpriteAtlasEntry::Folder { .. })) {
            if !draft.members.expanded.remove(&row) { draft.members.expanded.insert(row); }
            draft.members.snapshot.take();
        }
    } else if let Some(row) = name.strip_prefix("SpriteAtlasRemove_").and_then(|id| id.parse::<usize>().ok()) {
        let draft = state.sprite_atlas.as_mut().unwrap();
        if row < draft.author.entries.len() {
            draft.checkpoint();
            draft.author.entries.remove(row);
            draft.members.expanded = draft.members.expanded.iter().filter(|&&other| other != row).map(|&other| other - usize::from(other > row)).collect();
            draft.members.snapshot.take();
            draft.members.error = None;
            draft.error = None;
        }
    } else if let Some(value) = name.strip_prefix("SpriteAtlasLocate_") {
        if let Some((row, child)) = keyed_row(value) { locate(state, row, Some(child)); }
        else if let Ok(row) = value.parse() { locate(state, row, None); }
    } else {
        return false;
    }
    true
}

fn locate(state: &mut EditorState, row: usize, child: Option<SpriteKey>) {
    let draft = state.sprite_atlas.as_ref().unwrap();
    let Some(entry) = draft.author.entries.get(row) else { return };
    draft.members.snapshot.take();
    let snapshot = draft.members.snapshot(state, &draft.author.entries);
    let target = if let SpriteAtlasEntry::Folder { path } = entry && child.is_none() {
        snapshot.rows[row].as_ref().ok().map(|_| (state.project_root.join(path), None))
    } else {
        row_target(&snapshot, row, child).and_then(|key| snapshot.sprite(key).map(|source| (source.path.clone(), Some(key))))
    };
    drop(snapshot);
    let Some((source, key)) = target else {
        state.sprite_atlas.as_mut().unwrap().members.error = Some(format!("Cannot locate {}", member_path(entry)));
        return;
    };
    let location = SourceLocation { path: source, key };
    if !crate::sprite_draft_leave::guard_atlas_locate(state, location.clone()) {
        location.reveal(state);
    }
}

#[derive(Clone)]
pub(crate) struct SourceLocation {
    path: PathBuf,
    key: Option<SpriteKey>,
}

impl SourceLocation {
    pub(crate) fn is_current(&self, state: &EditorState) -> bool {
        if let Some(key) = self.key {
            return crate::canvas_preview::resolve_sprite_source(
                state, Some(key.guid), &state.rel_path(&self.path),
            ).as_ref() == Some(&self.path)
                && (key.slice_id == 0 || state.project_slice_is_current(&self.path, key));
        }
        self.path.starts_with(&state.assets_root) && self.path.is_dir()
            && self.path.canonicalize().ok().zip(state.assets_root.canonicalize().ok())
                .is_some_and(|(path, root)| path.starts_with(root))
    }

    pub(crate) fn reveal(self, state: &mut EditorState) {
        state.project_search.clear();
        state.focus_panel = FocusPanel::Project;
        if let Some(key) = self.key && let Some(dir) = self.path.parent() {
            state.open_folder(dir.to_owned());
            state.selected_asset = Some(self.path);
            state.project_sprite_slice = key.slice_id;
            if key.slice_id != 0 { state.expanded_project_sprites.insert(key.guid); }
            state.script_ui.project_reveal.set(true);
        } else {
            state.open_folder(self.path);
        }
    }
}

pub(crate) fn add(state: &mut EditorState, path: &Path, slice: Option<u32>) -> bool {
    if active_path(state).is_none() { return false; }
    let relative = path.strip_prefix(&state.project_root).ok().and_then(Path::to_str).map(|path| path.replace('\\', "/"));
    let Some(relative) = relative else {
        return reject(state, format!("{} must be relative to the project assets directory", path.display()));
    };
    validate_and_add(state, &relative, slice, None)
}

pub(crate) fn add_entry(state: &mut EditorState, entry: SpriteAtlasEntry) -> bool {
    match entry {
        SpriteAtlasEntry::Folder { path } => validate_and_add(state, &path, None, None),
        SpriteAtlasEntry::Sprite { guid, path, slice_id } => validate_and_add(state, &path, Some(slice_id), Some(guid)),
    }
}

fn validate_and_add(state: &mut EditorState, path: &str, slice: Option<u32>, guid: Option<me_base::AssetGuid>) -> bool {
    let Some(atlas) = active_path(state) else { return false };
    super::inspect(state, &atlas);
    if state.sprite_atlas.as_ref().is_none_or(|draft| draft.path() != atlas || draft.packing()) { return false; }
    let path = path.replace('\\', "/");
    let canonical = path.split('/').next() == Some("assets") && !path.contains(':') && path.split('/').all(|part| !part.is_empty() && !part.starts_with('.'));
    if !canonical { return reject(state, format!("Expected a relative assets path: {path:?}")); }
    let index = match SpriteAssetIndex::scan(&state.project_root) { Ok(index) => index, Err(error) => return reject(state, error.to_string()) };
    let entry = if let Some(slice_id) = slice {
        let source = match index.resolve(None, &path) { Ok(source) => source, Err(error) => return reject(state, error.to_string()) };
        let actual = source.meta.guid;
        if let Some(expected) = guid.filter(|&guid| guid != actual) {
            return reject(state, format!("{path}: expected Sprite GUID {expected}, found {actual}"));
        }
        if slice_id != 0 && source.meta.sprite.mode != SpriteMode::Multiple {
            return reject(state, format!("{path}: slice #{slice_id} requires an applied Multiple Sprite"));
        }
        SpriteAtlasEntry::Sprite { guid: actual, path, slice_id }
    } else {
        SpriteAtlasEntry::Folder { path }
    };
    if let Err(error) = entry.resolve_keys(&state.project_root, &index) { return reject(state, error.to_string()); }
    let draft = state.sprite_atlas.as_mut().unwrap();
    let duplicate = draft.author.entries.iter().any(|existing| match (&entry, existing) {
        (SpriteAtlasEntry::Sprite { guid, slice_id, .. }, SpriteAtlasEntry::Sprite { guid: other, slice_id: id, .. }) => (guid, slice_id) == (other, id),
        _ => &entry == existing,
    });
    if !duplicate { draft.checkpoint(); draft.author.entries.push(entry); }
    draft.members.update(&state.project_root, state.asset_index_revision, &draft.author.entries, Ok(index));
    draft.members.error = None;
    draft.error = None;
    true
}

fn reject(state: &mut EditorState, error: String) -> bool {
    if let Some(draft) = state.sprite_atlas.as_mut() { draft.members.error = Some(error); }
    false
}
