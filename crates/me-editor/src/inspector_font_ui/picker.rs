use super::{Placement, Target, choose, widgets::label};
use crate::{font_watcher::{self, FontChoice}, kit, state::{EditorState, OpenMenu}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

const PAGE: usize = 8;
pub(crate) const POPUP: &str = "ActiveFontPickerPopover";
pub(crate) const SEARCH: &str = "FontPickerSearchInput";

pub(crate) struct Picker {
    target: Target,
    owners: Vec<me_ecs::Entity>,
    anchor: String,
    pub query: String,
    cursor: usize,
    replace_search: bool,
}

pub(crate) fn open(state: &mut EditorState, target: Target, anchor: &str) -> bool {
    state.close_menus();
    let owners = if matches!(target, Target::Text(..)) { state.inspected_entities().to_vec() } else { Vec::new() };
    state.font_ui.picker = Some(Picker { target, owners, anchor: anchor.into(), query: String::new(), cursor: 0, replace_search: false });
    state.canvas_picker = Some(anchor.to_owned());
    state.open_menu = OpenMenu::CanvasPicker;
    state.ime_preedit.clear();
    true
}

pub(crate) fn active(state: &EditorState) -> bool { state.open_menu == OpenMenu::CanvasPicker && state.font_ui.picker.is_some() }

fn placement(target: Target) -> Placement {
    match target { Target::Project(placement) | Target::Text(_, placement) => placement }
}

pub(super) fn matches(face: &FontChoice, query: &str) -> bool {
    let search = format!("{} {} #{} {}", face.fields[0], face.fields[2], face.face, face.reference.path).to_lowercase();
    query.to_lowercase().split_whitespace().all(|term| search.contains(term))
}

fn rows(app: &App, state: &EditorState, picker: &Picker) -> Vec<FontChoice> {
    let Some(backend) = font_watcher::backend(app) else { return Vec::new() };
    let mut choices = backend.choices(app);
    if placement(picker.target) == Placement::Rebind {
        let current = match picker.target {
            Target::Project(_) => if let crate::font_settings_ui::Disk::Saved(value) = &state.font_settings.disk { value.default_font.clone() } else { None },
            Target::Text(entity, _) => font_watcher::text_stack(app, entity).and_then(|value| value.primary),
        };
        choices.retain(|face| current.as_ref().is_some_and(|old| old.path == face.reference.path && old.guid != face.reference.guid));
    }
    choices.retain(|face| face.key().is_some() && matches(face, &picker.query));
    choices.sort_by_cached_key(|face| (face.fields[0].to_lowercase(), face.reference.path.clone(), face.face));
    choices
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &App, width: f32, height: f32) {
    let Some(picker) = state.font_ui.picker.as_ref().filter(|_| active(state)) else { return; };
    let Some(anchor) = find_rect(tree, &picker.anchor) else { return; };
    let choices = rows(app, state, picker);
    let start = picker.cursor.min(choices.len()).saturating_sub(1) / PAGE * PAGE;
    let page = &choices[start..(start + PAGE).min(choices.len())];
    let w = 328.0_f32.min((width - 12.0).max(1.0));
    let h = 68.0 + page.len().max(1) as f32 * 36.0;
    let x = anchor.x.clamp(0.0, (width - w).max(0.0));
    let y = if anchor.y + anchor.height + h <= height { anchor.y + anchor.height } else { (anchor.y - h).max(0.0) };
    let popup = tree.spawn(POPUP, WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), absolute_pos: Some([x, y]), popup: true, overlay: true,
        padding: 6.0, gap: 2.0, corner_radius: 4.0, fill_color: pk::SIDE, border_color: pk::INPUT_BORDER, border_width: 1.0, clip_children: true, ..Default::default() });
    tree.add_child(root, popup);
    let search = kit::search_box(tree, SEARCH, &picker.query, "Family, style, #face or path", true, &state.ime_preedit);
    tree.add_child(popup, search);
    let none = match picker.target {
        Target::Text(_, Placement::Primary) => "None (Use Project Default)",
        Target::Project(Placement::Primary) => "None (Clear Primary Font)",
        Target::Text(_, Placement::Replace(_)) | Target::Project(Placement::Replace(_)) => "None (Remove Fallback Slot)",
        _ => "None",
    };
    choice_row(tree, popup, "FontPickerChoice_0", none, "", picker.cursor == 0);
    for (i, choice) in page.iter().enumerate() {
        let index = start + i + 1;
        let flag = if choice.restricted { " · ⚠ fsType" } else { "" };
        choice_row(tree, popup, &choice_id(choice), &format!("{} · {} glyphs{flag}", choice.label(), choice.fields[6]),
            &choice.reference.path, picker.cursor == index);
    }
    if page.is_empty() { label(tree, popup, "FontPicker::empty", "No matching fonts", pk::MUTED); }
}

fn choice_id(face: &FontChoice) -> String {
    format!("FontPickerChoice_{}_{}", face.reference.guid.unwrap_or_default(), face.face)
}

fn choice_row(tree: &mut UiTree, parent: UiNodeId, id: &str, name: &str, detail: &str, selected: bool) {
    let row = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle { direction: FlexDir::Row, height: Some(if detail.is_empty() { 22.0 } else { 34.0 }), gap: 5.0, align_items: Some(Align::Center),
            pad: Some([3.0, 0.0, 3.0, 0.0]), flex_shrink: 0.0, corner_radius: 0.0, fill_color: if selected { pk::SEL } else { pk::CLEAR },
            border_width: if selected { 1.5 } else { 0.0 }, border_color: pk::PINK, ..Default::default() });
    if !detail.is_empty() {
        let icon = kit::icon(tree, format!("{id}::ic"), '\u{e197}', 14.0, pk::IC_FONT);
        tree.add_child(row, icon);
    }
    let col = tree.spawn(format!("{id}::text"), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(0.0), flex_grow: 1.0, ..Default::default() });
    let title = kit::text_grow(tree, format!("{id}::name"), name, 11.0, pk::HI, FontKind::Sans);
    tree.add_child(col, title);
    if !detail.is_empty() { label(tree, col, &format!("{id}::path"), detail, pk::MUTED); }
    tree.add_child(row, col);
    tree.add_child(parent, row);
}

fn close(state: &mut EditorState) {
    let anchor = state.font_ui.picker.as_ref().map(|picker| picker.anchor.clone());
    state.close_menus();
    state.font_ui.focus = anchor;
    state.ime_preedit.clear();
}

fn select(state: &mut EditorState, app: &mut App, index: usize) {
    let Some(picker) = &state.font_ui.picker else { return; };
    let target = picker.target;
    if matches!(target, Target::Text(..)) && picker.owners != state.inspected_entities() { close(state); return; }
    if index == 0 {
        if !matches!(placement(target), Placement::Add | Placement::Rebind) { choose(state, app, target, None); }
    } else {
        let Some(face) = rows(app, state, picker).get(index - 1).cloned() else { return; };
        choose(state, app, target, Some(face.reference));
    }
    close(state);
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !active(state) { return false; }
    if matches!(id, SEARCH | POPUP) { return true; }
    if id == "FontPickerChoice_0" { select(state, app, 0); return true; }
    if !id.starts_with("FontPickerChoice_") { return false; }
    let picker = state.font_ui.picker.as_ref().expect("active picker");
    if let Some(index) = rows(app, state, picker).iter().position(|face| choice_id(face) == id) { select(state, app, index + 1); }
    true
}

pub(super) fn text(state: &mut EditorState, text: &str) -> bool {
    if !active(state) { return false; }
    let picker = state.font_ui.picker.as_mut().expect("active picker");
    if std::mem::take(&mut picker.replace_search) { picker.query.clear(); }
    picker.query.extend(text.chars().filter(|ch| !ch.is_control()));
    picker.cursor = 0;
    true
}

pub(super) fn key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, text_value: Option<&str>, ctrl: bool) -> bool {
    if !active(state) { return false; }
    let picker = state.font_ui.picker.as_ref().expect("active picker");
    if code == Some(KeyCode::Escape) { close(state); return true; }
    if code == Some(KeyCode::Enter) { select(state, app, picker.cursor); return true; }
    let limit = rows(app, state, picker).len();
    let picker = state.font_ui.picker.as_mut().expect("active picker");
    match code {
        Some(KeyCode::KeyA) if ctrl => picker.replace_search = true,
        Some(KeyCode::ArrowUp) => picker.cursor = picker.cursor.saturating_sub(1),
        Some(KeyCode::ArrowDown | KeyCode::Tab) => picker.cursor = (picker.cursor + 1).min(limit),
        Some(KeyCode::PageUp) => picker.cursor = picker.cursor.saturating_sub(PAGE),
        Some(KeyCode::PageDown) => picker.cursor = (picker.cursor + PAGE).min(limit),
        Some(KeyCode::Backspace) => {
            if std::mem::take(&mut picker.replace_search) { picker.query.clear(); }
            else { picker.query.pop(); }
            picker.cursor = 0;
        }
        _ => if !ctrl && let Some(value) = text_value { text(state, value); },
    }
    true
}

pub(super) fn scroll(state: &mut EditorState, app: &App, lines: f32) {
    let Some(picker) = &state.font_ui.picker else { return; };
    let limit = rows(app, state, picker).len();
    let picker = state.font_ui.picker.as_mut().expect("active picker");
    picker.cursor = picker.cursor.saturating_add_signed((-lines).signum() as isize * PAGE as isize).min(limit);
}
