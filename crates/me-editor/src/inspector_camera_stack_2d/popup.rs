//! Search and mask popovers. Selection and layer toggles only mutate their drafts.

use super::*;
use crate::{canvas_binding_ui::wrapped_label, kit, physics_2d::popup::popup_panel, theme_ext::pk};
use me_ecs::With;
use me_ui::{FontKind, UiNodeId, UiStyle, WidgetKind, icons::lucide as ic};

const PANEL: &str = "CameraStack2D_Popup";
const LIST: &str = "CameraStack2D_PopupList";
pub(crate) const SEARCH: &str = "CameraStack2D_Search";
const PICK: &str = "CameraStack2D_Pick_";
const CLOSE: &str = "CameraStack2D_PickerClose";
const LAYER: &str = "CameraStack2D_MaskLayer_";
const ALL: &str = "CameraStack2D_MaskEverything";
const NONE: &str = "CameraStack2D_MaskNothing";
const APPLY: &str = "CameraStack2D_MaskApply";
const CANCEL: &str = "CameraStack2D_MaskCancel";
const ACTIONS: [&str; 4] = [ALL, NONE, CANCEL, APPLY];
const HEIGHT: f32 = 24.0;
const PICK_HEIGHT: f32 = 36.0;

pub(super) struct Draft {
    pub(super) anchor: String,
    base: Entity,
    row: Option<usize>,
    before: CameraStack2D,
    scroll: usize,
    visible: Cell<usize>,
    kind: Kind,
}

enum Kind {
    Mask { value: u32, focus: usize },
    Picker { query: String, select_all: bool, current: Option<(Entity, u64)> },
}

struct Candidate { entity: Entity, id: u64, name: String, issue: Option<Issue> }

pub(crate) fn mask_changed(state: &EditorState) -> bool {
    let Some(draft) = &state.camera_stack.popup else { return false; };
    let Kind::Mask { value, .. } = &draft.kind else { return false; };
    *value != draft.row.map_or(draft.before.base_layer_mask, |row| draft.before.overlays[row].layer_mask)
}

pub(super) fn open_mask(state: &mut EditorState, base: Entity, row: Option<usize>, before: CameraStack2D) {
    let value = row.map_or(before.base_layer_mask, |row| before.overlays[row].layer_mask);
    let focus = if value == 0 { 0 } else { value.trailing_zeros() as usize };
    let anchor = row.map_or_else(|| MASK_BASE.into(), |row| format!("{MASK}{row}"));
    state.close_menus();
    state.open_menu = OpenMenu::CameraStack2D;
    state.camera_stack.popup = Some(Draft { anchor, base, row, before, scroll: focus.saturating_sub(3), visible: Cell::new(6), kind: Kind::Mask { value, focus } });
}

pub(super) fn open_picker(state: &mut EditorState, base: Entity, row: Option<usize>, before: CameraStack2D) {
    let anchor = row.map_or_else(|| ADD_OVERLAY.into(), |row| format!("{REPLACE}{row}"));
    let current = row.and_then(|row| match before.overlays[row].camera {
        RuntimeEntityBinding::Entity { entity, stable_id } => Some((entity, stable_id)),
        _ => None,
    });
    state.close_menus();
    state.open_menu = OpenMenu::CameraStack2D;
    state.focused_input = FocusedInput::CameraStackSearch;
    state.camera_stack.popup = Some(Draft { anchor, base, row, before, scroll: 0, visible: Cell::new(6), kind: Kind::Picker { query: String::new(), select_all: false, current } });
}

fn valid(state: &EditorState, app: &App, draft: &Draft) -> bool {
    edit_allowed(state, draft.base) && app.world.get::<CameraStack2D>(draft.base) == Some(&draft.before)
}

fn pick_issue(world: &World, draft: &Draft, entity: Entity, id: u64) -> Option<Issue> {
    if draft.before.overlays.iter().enumerate().any(|(i, row)| Some(i) != draft.row && id_of(row.camera) == Some(id)) { return Some(Issue::DuplicateReference); }
    issue(world, draft.base, entity)
}

fn candidates(app: &mut App, draft: &Draft, query: &str) -> Vec<Candidate> {
    let needle = query.trim().to_lowercase();
    let mut query = app.world.query_filtered::<Entity, With<Camera3D>>();
    let authored = draft.row.and_then(|row| live(&app.world, draft.before.overlays[row].camera));
    let mut entities: Vec<_> = query.iter(&app.world).collect();
    if let Some(entity) = authored.filter(|entity| !entities.contains(entity)) { entities.push(entity); }
    let mut rows: Vec<_> = entities.into_iter().filter_map(|entity| {
        let id = stable_id(&app.world, entity);
        let name = name(&app.world, entity).to_owned();
        let matches = name.to_lowercase().contains(&needle) || id.to_string().starts_with(needle.trim_start_matches('#'));
        matches.then(|| Candidate { entity, id, name, issue: pick_issue(&app.world, draft, entity, id) })
    }).collect();
    rows.sort_by_cached_key(|row| (row.issue.is_some(), row.name.to_lowercase(), row.id, row.entity.to_bits()));
    rows
}

fn choose(state: &mut EditorState, app: &mut App, entity: Entity, id: u64) {
    let Some(draft) = state.camera_stack.popup.as_ref() else { return; };
    if !valid(state, app, draft) { dismiss_popup(state); return; }
    if stable_id(&app.world, entity) != id || pick_issue(&app.world, draft, entity, id).is_some() { return; }
    let Some(binding) = camera_stack_overlay_binding(&app.world, draft.base, entity) else { return; };
    let base = draft.base;
    let mut stack = draft.before.clone();
    let row = draft.row.unwrap_or(stack.overlays.len());
    if row < stack.overlays.len() {
        if stack.overlays[row].camera == binding { dismiss_popup(state); return; }
        stack.overlays[row].camera = binding;
    } else { stack.overlays.push(CameraStackOverlay2D { camera: binding, ..Default::default() }); }
    if write(state, app, base, stack) {
        dismiss_popup(state);
        focus(state, format!("{REF}{row}"), true);
    }
}

pub(super) fn press(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(draft) = state.camera_stack.popup.as_ref() else { return false; };
    if !valid(state, app, draft) { dismiss_popup(state); return true; }
    if matches!(id, SEARCH | PANEL | LIST) { return true; }
    if matches!(id, CLOSE | CANCEL) { dismiss_popup(state); return true; }
    if let Some((entity, stable)) = id.strip_prefix(PICK).and_then(|text| text.split_once('_'))
        && let Some(entity) = entity.parse().ok().and_then(Entity::try_from_bits) && let Ok(stable) = stable.parse()
    {
        choose(state, app, entity, stable);
        return true;
    }
    let draft = state.camera_stack.popup.as_mut().unwrap();
    let Kind::Mask { value, focus } = &mut draft.kind else { return false; };
    if let Some(layer) = index(id, LAYER).filter(|&layer| layer < 32) {
        *value ^= 1u32 << layer;
        *focus = layer;
        return true;
    }
    match id {
        ALL => { *value = u32::MAX; *focus = 32; }
        NONE => { *value = 0; *focus = 33; }
        APPLY => {
            let mut next = draft.before.clone();
            if let Some(row) = draft.row { next.overlays[row].layer_mask = *value; } else { next.base_layer_mask = *value; }
            let base = draft.base;
            dismiss_popup(state);
            write(state, app, base, next);
        }
        _ => return false,
    }
    true
}

pub(crate) fn text(state: &mut EditorState, value: &str) {
    let Some(draft) = state.camera_stack.popup.as_mut() else { return; };
    let Kind::Picker { query, select_all, current } = &mut draft.kind else { return; };
    if std::mem::take(select_all) { query.clear(); }
    query.extend(value.chars().filter(|c| !c.is_control()));
    draft.scroll = 0;
    *current = None;
}

pub(super) fn key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, input: Option<&str>, ctrl: bool, shift: bool, alt: bool, repeat: bool) -> bool {
    let Some(draft) = state.camera_stack.popup.as_ref() else { return false; };
    if code == Some(KeyCode::Escape) || !valid(state, app, draft) { dismiss_popup(state); return true; }
    if let Kind::Picker { query, current, .. } = &draft.kind {
        if matches!(code, Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Enter | KeyCode::Tab)) && !ctrl && !alt {
            let rows = candidates(app, draft, query);
            let eligible: Vec<_> = rows.iter().enumerate().filter(|(_, row)| row.issue.is_none()).collect();
            if eligible.is_empty() { return true; }
            let at = current.and_then(|current| eligible.iter().position(|(_, row)| current == (row.entity, row.id)));
            if code == Some(KeyCode::Enter) {
                if !repeat && let Some(i) = at { let row = eligible[i].1; choose(state, app, row.entity, row.id); }
                return true;
            }
            let backwards = code == Some(KeyCode::ArrowUp) || (code == Some(KeyCode::Tab) && shift);
            let next = match (at, backwards) {
                (Some(i), true) => i.saturating_sub(1),
                (Some(i), false) => (i + 1).min(eligible.len() - 1),
                (None, true) => eligible.len() - 1,
                (None, false) => 0,
            };
            let (index, row) = eligible[next];
            let draft = state.camera_stack.popup.as_mut().unwrap();
            if let Kind::Picker { current, .. } = &mut draft.kind { *current = Some((row.entity, row.id)); }
            reveal_row(draft, index);
            return true;
        }
        let draft = state.camera_stack.popup.as_mut().unwrap();
        let Kind::Picker { query, select_all, current } = &mut draft.kind else { unreachable!(); };
        match code {
            Some(KeyCode::KeyA) if ctrl => *select_all = true,
            Some(KeyCode::Backspace) if !alt => {
                if std::mem::take(select_all) { query.clear(); } else { query.pop(); }
                draft.scroll = 0;
                *current = None;
            }
            _ if !ctrl && !alt => { if let Some(input) = input { text(state, input); } }
            _ => {}
        }
        return true;
    }
    let draft = state.camera_stack.popup.as_mut().unwrap();
    let Kind::Mask { focus, .. } = &mut draft.kind else { unreachable!(); };
    match code {
        Some(KeyCode::Tab) => *focus = (*focus + if shift { 35 } else { 1 }) % 36,
        Some(KeyCode::ArrowUp) => *focus = (*focus).min(31).saturating_sub(1),
        Some(KeyCode::ArrowDown) => *focus = (*focus + 1).min(31),
        Some(KeyCode::Space | KeyCode::Enter) => {
            let action = if *focus < 32 { format!("{LAYER}{focus}") } else { ACTIONS[*focus - 32].into() };
            if !repeat { press(&action, state, app); }
            return true;
        }
        _ => return true,
    }
    if *focus < 32 { let row = *focus; reveal_row(draft, row); }
    true
}

fn reveal_row(draft: &mut Draft, row: usize) {
    let visible = draft.visible.get().max(1);
    draft.scroll = draft.scroll.clamp(row.saturating_add(1).saturating_sub(visible), row);
}

pub(crate) fn wheel(tree: &UiTree, state: &mut EditorState, app: &mut App, cursor: [f32; 2], delta: f32) -> bool {
    let Some(draft) = state.camera_stack.popup.as_ref().filter(|_| state.open_menu == OpenMenu::CameraStack2D) else { return false; };
    if !find_rect(tree, PANEL).is_some_and(|rect| rect.contains(cursor[0], cursor[1])) {
        dismiss_popup(state);
        return false;
    }
    let total = match &draft.kind { Kind::Mask { .. } => 32, Kind::Picker { query, .. } => candidates(app, draft, query).len() };
    let limit = total.saturating_sub(draft.visible.get());
    let draft = state.camera_stack.popup.as_mut().unwrap();
    draft.scroll = draft.scroll.min(limit).saturating_add_signed((-delta).signum() as isize * 2).min(limit);
    true
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &mut App, size: [f32; 2]) {
    let Some(draft) = state.camera_stack.popup.as_ref().filter(|draft| valid(state, app, draft)) else { return; };
    let Some(anchor) = find_rect(tree, &draft.anchor) else { return; };
    let is_mask = matches!(draft.kind, Kind::Mask { .. });
    let header = if is_mask { 160.0 } else { 114.0 };
    let width = size[0].min(if is_mask { 254.0 } else { 332.0 }).max(1.0);
    let row_height = if is_mask { HEIGHT } else { PICK_HEIGHT };
    let visible = (((size[1] - header).max(0.0) / row_height).floor() as usize).clamp(1, 8);
    draft.visible.set(visible);
    let panel = popup_panel(tree, PANEL, anchor, size, width, (visible as f32 * row_height + header).min(size[1]));
    let title = if is_mask { "Culling Mask · 32 Layers".to_owned() }
        else { draft.row.map_or_else(|| "Add Overlay Camera".into(), |row| format!("Replace Overlay {}", row + 1)) };
    let style = tree.get(panel).unwrap().style;
    tree.set_style(panel, UiStyle { clip_children: true, ..style });
    let label = kit::text(tree, "CameraStack2D_Popup::title", &title, 12.0, pk::TEXT, FontKind::Sans, None);
    tree.add_child(panel, label);
    match &draft.kind {
        Kind::Mask { value, focus } => {
            let width = (width - 14.0).max(1.0);
            wrapped_label(tree, panel, "CameraStack2D_Popup::help", "Filters 2D world and WorldSpace Canvas layers. ScreenSpace Canvas keeps its camera assignment.", pk::MUTED, width);
            let label = kit::text(tree, "CameraStack2D_Popup::summary", &panel::summary(*value), 11.0, pk::TEXT, FontKind::Sans, None);
            tree.add_child(panel, label);
            action_row(tree, panel, state, width, [(ALL, "Everything", *focus == 32), (NONE, "Nothing", *focus == 33)]);
            let list = list(tree, panel, visible, row_height);
            let start = draft.scroll.min(32usize.saturating_sub(visible));
            for layer in start..(start + visible).min(32) {
                let label = crate::state::tag_layers::layer_label(state, layer as u8);
                option(tree, list, state, &format!("{LAYER}{layer}"), &label, (*value & (1u32 << layer) != 0).then_some(ic::CHECK), width, *focus == layer, true);
            }
            scrollbar(tree, list, width, row_height, start, visible, 32);
            action_row(tree, panel, state, width, [(CANCEL, "Cancel", *focus == 34), (APPLY, "Apply", *focus == 35)]);
        }
        Kind::Picker { query, current, .. } => {
            let search_row = kit::row(tree, "CameraStack2D_Popup::search", 26.0, 0.0, [0.0; 2]);
            let search = kit::search_box(tree, SEARCH, query, "Search camera name or #ID", true, &state.ime_preedit);
            tree.add_child(search_row, search);
            tree.add_child(panel, search_row);
            let rows = candidates(app, draft, query);
            let list = list(tree, panel, visible, row_height);
            let width = (width - 14.0).max(1.0);
            let start = draft.scroll.min(rows.len().saturating_sub(visible));
            for row in rows.iter().skip(start).take(visible) {
                picker_option(tree, list, state, row, width, *current == Some((row.entity, row.id)));
            }
            scrollbar(tree, list, width, row_height, start, visible, rows.len());
            if rows.iter().all(|row| row.issue.is_some()) {
                let label = kit::text(tree, "CameraStack2D_Popup::empty", "No eligible cameras", 11.0, pk::MUTED, FontKind::Sans, None);
                tree.add_child(panel, label);
            } else if let Some(id) = draft.row.and_then(|row| {
                let binding = draft.before.overlays[row].camera;
                live(&app.world, binding).is_none().then(|| id_of(binding)).flatten()
            }) {
                let label = kit::text(tree, "CameraStack2D_Popup::missing", &format!("Missing (#{id}) · Target deleted"), 11.0, pk::WARN, FontKind::Sans, None);
                tree.add_child(panel, label);
            }
            option(tree, panel, state, CLOSE, "Close", None, width, false, true);
        }
    }
    tree.add_child(root, panel);
}

fn list(tree: &mut UiTree, panel: UiNodeId, rows: usize, row_height: f32) -> UiNodeId {
    let list = tree.spawn(LIST, WidgetKind::Panel, UiStyle {
        height: Some(rows as f32 * row_height), gap: 0.0, flex_shrink: 0.0, clip_children: true, corner_radius: 0.0, fill_color: pk::INPUT, ..Default::default()
    });
    tree.add_child(panel, list);
    list
}

fn scrollbar(tree: &mut UiTree, list: UiNodeId, width: f32, height: f32, start: usize, visible: usize, total: usize) {
    if total <= visible { return; }
    let track = height * visible as f32;
    let thumb = (track * visible as f32 / total as f32).max(8.0);
    let y = (track - thumb) * start as f32 / (total - visible) as f32;
    let bar = tree.spawn("CameraStack2D_PopupList::scroll", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([(width - 2.0).max(0.0), y]), width: Some(3.0), height: Some(thumb),
        hit_test_transparent: true, corner_radius: 1.0, fill_color: pk::MUTED, ..Default::default()
    });
    tree.add_child(list, bar);
}

fn picker_option(tree: &mut UiTree, list: UiNodeId, state: &EditorState, candidate: &Candidate, width: f32, current: bool) {
    let id = format!("{PICK}{}_{}", candidate.entity.to_bits(), candidate.id);
    let kind = if candidate.issue.is_some() { WidgetKind::Panel } else { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } };
    let row = tree.spawn(id.clone(), kind, UiStyle {
        direction: me_ui::FlexDir::Column, width: Some(width), height: Some(PICK_HEIGHT), flex_shrink: 0.0, padding: 3.0,
        fill_color: if current { pk::SEL } else if state.hovered == id && candidate.issue.is_none() { pk::HOVER } else { pk::CLEAR },
        border_width: f32::from(current), border_color: pk::PINK, ..Default::default()
    });
    let title = kit::row(tree, format!("{id}::title"), 16.0, 4.0, [2.0, 2.0]);
    let label = kit::text_grow(tree, format!("{id}::name"), &candidate.name, 11.0, if candidate.issue.is_some() { pk::MUTED } else { pk::TEXT }, FontKind::Sans);
    let stable = kit::text(tree, format!("{id}::stable"), &format!("#{}", candidate.id), 10.0, pk::MUTED, FontKind::Sans, None);
    tree.add_child(title, label);
    tree.add_child(title, stable);
    tree.add_child(row, title);
    if let Some(issue) = candidate.issue {
        let label = kit::text(tree, format!("{id}::reason"), reason(issue), 10.0, pk::WARN, FontKind::Sans, None);
        tree.add_child(row, label);
    }
    tree.add_child(list, row);
}

fn option(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, text: &str, glyph: Option<char>, width: f32, focused: bool, enabled: bool) {
    let node = kit::text_btn(tree, state, id, glyph, text, false, HEIGHT, false, focused, if enabled { pk::TEXT } else { pk::MUTED });
    let style = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { width: Some(width), border_width: f32::from(focused), border_color: pk::PINK, ..style });
    tree.add_child(parent, node);
}

fn action_row(tree: &mut UiTree, panel: UiNodeId, state: &EditorState, width: f32, actions: [(&str, &str, bool); 2]) {
    let row = kit::row(tree, format!("{}::row", actions[0].0), HEIGHT, 4.0, [0.0; 2]);
    for (id, text, focus) in actions { option(tree, row, state, id, text, None, ((width - 4.0) * 0.5).max(1.0), focus, true); }
    tree.add_child(panel, row);
}
