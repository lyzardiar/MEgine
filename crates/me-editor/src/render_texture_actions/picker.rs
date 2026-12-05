//! Searchable, paged Project texture picker.

use super::*;
use crate::{kit, theme_ext::pk, workspace::find_rect};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

const POPUP: &str = "RtAssetPickerPopup";
pub(crate) const SEARCH: &str = "RtAssetPickerSearch";
const PAGE: usize = 6;

pub(super) struct Picker {
    entity: Entity,
    anchor: &'static str,
    query: String,
    page: usize,
    replace: bool,
}

pub(super) fn open(state: &mut EditorState, entity: Entity, anchor: &'static str) {
    state.close_menus();
    refresh(state);
    state.render_texture.picker = Some(Picker { entity, anchor, query: String::new(), page: 0, replace: false });
    state.canvas_picker = Some(anchor.into());
    state.open_menu = OpenMenu::CanvasPicker;
    state.focused_input = FocusedInput::RenderTextureSearch;
}

pub(crate) fn is_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.render_texture.picker.as_ref().is_some_and(|p| state.canvas_picker.as_deref() == Some(p.anchor))
}

pub(crate) fn dismiss(state: &mut EditorState) {
    state.render_texture.picker = None;
    if state.focused_input == FocusedInput::RenderTextureSearch {
        state.focused_input = FocusedInput::None;
        state.ime_preedit.clear();
    }
}

pub(crate) fn click(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !is_open(state) { return false; }
    if command(id, state, app) { return true; }
    state.close_menus();
    false
}

pub(crate) fn text(state: &mut EditorState, value: &str) {
    let Some(picker) = state.render_texture.picker.as_mut() else { return; };
    if std::mem::take(&mut picker.replace) { picker.query.clear(); }
    picker.query.extend(value.chars().filter(|ch| !ch.is_control()));
    picker.page = 0;
}

pub(crate) fn key(state: &mut EditorState, key: Option<KeyCode>, ctrl: bool) -> bool {
    if !is_open(state) { return false; }
    if key == Some(KeyCode::Escape) { state.close_menus(); return true; }
    let picker = state.render_texture.picker.as_mut().unwrap();
    match key {
        Some(KeyCode::KeyA) if ctrl => picker.replace = true,
        Some(KeyCode::Backspace) => {
            if std::mem::take(&mut picker.replace) { picker.query.clear(); } else { picker.query.pop(); }
            picker.page = 0;
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => return true,
        _ => return ctrl,
    }
    true
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !is_open(state) { return false; }
    let p = state.render_texture.picker.as_ref().unwrap();
    if matches!(id, SEARCH | POPUP) { state.focused_input = FocusedInput::RenderTextureSearch; return true; }
    if state.inspected_entity() != Some(p.entity) || !edit_allowed(state, p.entity) { state.close_menus(); return false; }
    let (entity, anchor) = (p.entity, p.anchor);
    if id == anchor { state.close_menus(); return true; }
    let Some(value) = id.strip_prefix("RtPick_") else { return false; };
    if matches!(value, "Previous" | "Next") {
        let next = value == "Next";
        let p = state.render_texture.picker.as_mut().unwrap();
        p.page = if next { p.page.saturating_add(1) } else { p.page.saturating_sub(1) };
        return true;
    }
    refresh(state);
    if matches!(value, "Unbound" | "MainDisplay" | "None") {
        write_binding(state, app, entity, anchor, RenderTextureRef::default(), value == "MainDisplay");
    } else if let Ok(guid) = value.parse() && let Ok(Some(asset)) = state.render_texture.index.resolve(Some(guid), "") {
        let reference = asset.reference();
        write_binding(state, app, entity, anchor, reference, false);
    }
    state.close_menus();
    true
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, size: [f32; 2]) {
    let Some(p) = state.render_texture.picker.as_ref().filter(|_| is_open(state)) else { return; };
    let Some(anchor) = find_rect(tree, p.anchor) else { return; };
    let query = p.query.trim().to_lowercase();
    let mut matches: Vec<_> = state.render_texture.index.sources().filter(|asset|
        asset.descriptor.name.to_lowercase().contains(&query) || asset.path.to_lowercase().contains(&query)).collect();
    matches.sort_by(|a, b| a.descriptor.name.cmp(&b.descriptor.name).then_with(|| a.path.cmp(&b.path)));
    let last_page = matches.len().saturating_sub(1) / PAGE;
    let page = p.page.min(last_page);
    let w = (size[0] - 12.0).clamp(20.0, 320.0);
    let fixed_rows = if p.anchor == CAMERA { 2 } else { 1 };
    let h = 40.0 + 26.0 * (matches.len().saturating_sub(page * PAGE).clamp(1, PAGE) + fixed_rows + usize::from(last_page > 0)) as f32;
    let x = anchor.x.clamp(0.0, (size[0] - w).max(0.0));
    let y = if anchor.y + anchor.height + h <= size[1] { anchor.y + anchor.height } else { (anchor.y - h).max(0.0) };
    let popup = tree.spawn(POPUP, WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(w), height: Some(h),
        popup: true, overlay: true, padding: 6.0, fill_color: pk::SIDE, border_color: pk::INPUT_BORDER, border_width: 1.0, clip_children: true, ..Default::default() });
    tree.add_child(root, popup);
    let search = kit::search_box(tree, SEARCH, &p.query, "Search name or path", state.focused_input == FocusedInput::RenderTextureSearch, &state.ime_preedit);
    tree.add_child(popup, search);
    if p.anchor == CAMERA {
        crate::render_texture_ui::button(tree, state, popup, "RtPick_MainDisplay", "Main Display (No Target Texture)", true);
        crate::render_texture_ui::button(tree, state, popup, "RtPick_Unbound", "None (Offscreen Standby)", true);
    } else {
        crate::render_texture_ui::button(tree, state, popup, "RtPick_None", "None (Use Source Image)", true);
    }
    for asset in matches.iter().skip(page * PAGE).take(PAGE) {
        let d = &asset.descriptor;
        crate::render_texture_ui::button(tree, state, popup, &format!("RtPick_{}", asset.guid), &format!("{}  ({} × {})", d.name, d.width, d.height), true);
    }
    if matches.is_empty() {
        let empty = kit::text(tree, "RtAssetPickerPopup::empty", "No matching textures", 12.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(popup, empty);
    }
    if last_page > 0 {
        let row = kit::row(tree, "RtPickPages", 26.0, 4.0, [0.0, 0.0]);
        tree.add_child(popup, row);
        crate::render_texture_ui::button(tree, state, row, "RtPick_Previous", "Previous", page > 0);
        crate::render_texture_ui::button(tree, state, row, "RtPick_Next", "Next", page < last_page);
    }
}

pub(crate) fn scroll(tree: &UiTree, state: &mut EditorState, point: [f32; 2], lines: f32) -> bool {
    if !is_open(state) || crate::controls_ctx::region_at(tree, point[0], point[1], &[POPUP]).is_none() { return false; }
    let id = if lines < 0.0 { "RtPick_Next" } else { "RtPick_Previous" };
    if tree.iter().any(|(_, n)| n.name == id && matches!(n.kind, WidgetKind::Button { .. })) {
        let picker = state.render_texture.picker.as_mut().unwrap();
        picker.page = if lines < 0.0 { picker.page.saturating_add(1) } else { picker.page.saturating_sub(1) };
    }
    true
}
