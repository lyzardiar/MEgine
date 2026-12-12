use super::*;
use crate::menu_engine::{MenuEntry, item};
use me_base::AssetGuid;
use std::{cell::Cell, collections::HashMap};

pub(super) const PREFIX: &str = "RawImageTextureChoice_";
pub(super) const NONE: &str = "RawImageTexturePickNone";

struct Choice {
    project_index: usize,
    guid: AssetGuid,
    path: String,
}

pub(crate) struct Picker {
    owner: Entity,
    session: u64,
    choices: Vec<Choice>,
    // Requested page and its displayed range. Resizing keeps the first visible texture in view.
    page: Cell<(usize, usize, usize)>,
    window: Cell<[f32; 2]>,
}

pub(super) fn open(state: &mut EditorState, owner: Entity) {
    let project_rows: HashMap<_, _> = state.asset_index.iter().enumerate()
        .map(|(i, entry)| (entry.path.as_path(), i)).collect();
    let choices = ColorTextureIndex::scan(&state.project_root).map(|catalog| catalog.iter().filter_map(|src| {
        Some(Choice { project_index: *project_rows.get(src.path.as_path())?, guid: src.meta.guid, path: src.relative.clone() })
    }).collect()).unwrap_or_default();
    static NEXT_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let session = NEXT_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    state.raw_image_picker = Some(Picker { owner, session, choices, page: Cell::new((0, 0, 0)), window: Cell::new([640.0, 640.0]) });
    state.canvas_picker = Some(PICK.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
}

pub(crate) fn active(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(PICK)
}

fn current(state: &EditorState) -> Option<&Picker> {
    let picker = state.raw_image_picker.as_ref()?;
    (active(state) && state.inspected_entity() == Some(picker.owner)
        && editable(state, picker.owner)).then_some(picker)
}

const MARKER: &str = "RawImageTextureSession::";

pub(crate) fn marker(state: &EditorState) -> Option<String> {
    let picker = current(state)?;
    let (_, first, end) = picker.page.get();
    Some(format!("{MARKER}{}:{first}:{end}", picker.session))
}

pub(crate) fn stale_tree(state: &EditorState, tree: &UiTree) -> bool {
    let rendered = tree.iter().find_map(|(_, node)| node.name.starts_with(MARKER).then_some(node.name.as_str()));
    rendered != marker(state).as_deref()
}

pub(crate) fn size(state: &EditorState, window: [f32; 2]) {
    if let Some(picker) = current(state) { picker.window.set(window); }
}

pub(super) fn entries(state: &EditorState) -> Vec<MenuEntry> {
    let Some(picker) = current(state) else { return Vec::new(); };
    let [width, height] = picker.window.get();
    let rows = (((height - 16.0) / 25.0).floor() as usize).saturating_sub(3).clamp(1, 16);
    let (previous, start, _) = picker.page.get();
    let requested = state.canvas_picker_page;
    let last_page = picker.choices.len().saturating_sub(1) / rows;
    let page = (start / rows).saturating_add(requested.saturating_sub(previous))
        .saturating_sub(previous.saturating_sub(requested)).min(last_page);
    let start = page * rows;
    let end = (start + rows).min(picker.choices.len());
    picker.page.set((requested, start, end));

    let mut result = vec![item(NONE, None, "None", "")];
    for choice in &picker.choices[start..end] {
        let (folder, name) = choice.path.rsplit_once('/').unwrap_or(("", &choice.path));
        let room = (width - 95.0 - kit::measure(name, 12.0, FontKind::Sans)).max(width * 0.25).max(12.0);
        let hint = crate::inspector_canvas_controls::middle_ellipsis(folder, room);
        result.push(item(format!("{PREFIX}{}", choice.project_index), None, name, &hint));
    }
    if page < last_page { result.push(item("CanvasPickerNext", None, "Next", "")); }
    if page > 0 { result.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    result
}

fn displayed<'a>(picker: &'a Picker, id: &str) -> Option<&'a Choice> {
    let index = id.strip_prefix(PREFIX)?.parse::<usize>().ok()?;
    let (_, start, end) = picker.page.get();
    picker.choices[start..end].iter().find(|choice| choice.project_index == index)
}

pub(crate) fn choice_tip<'a>(state: &EditorState, id: &'a str) -> Option<(&'a str, String)> {
    Some((id, displayed(current(state)?, id)?.path.clone()))
}

pub(super) fn choose(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if id != NONE && !id.starts_with(PREFIX) { return false; }
    let Some(picker) = current(state) else { return true; };
    let owner = picker.owner;
    if id == NONE {
        edit(state, app, owner, "Clear Raw Image Texture", |raw| raw.texture = RawImageTexture::default());
    } else if let Some(choice) = displayed(picker, id) {
        let guid = choice.guid;
        let path = choice.path.clone();
        bind_reference(state, app, owner, Some(guid), &path);
    } else { return true; }
    state.close_menus();
    true
}

#[cfg(test)]
mod tests;
