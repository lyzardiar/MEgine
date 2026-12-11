//! Searchable stable-ID picker with inert hierarchy-invalid rows.

use super::{actions, geometry, PICK};
use crate::{kit, menu_engine::{MenuEntry, item_ex}, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_ecs::{Entity, LocalTransform, With};
use me_render::CameraFollow2D;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use winit::keyboard::KeyCode;

pub(crate) const POPUP: &str = "CamFollowTargetPickerPopup";
pub(crate) const SEARCH: &str = "CamFollowTargetSearchInput";
const ROWS: usize = 8;

pub(crate) struct Picker {
    camera: Entity,
    anchor: &'static str,
    query: String,
    scroll: usize,
    current: Option<Option<Entity>>,
    replace: bool,
}

struct Row { entity: Entity, id: u64, name: String, allowed: bool }

pub(crate) fn open(state: &mut EditorState, camera: Entity, anchor: &'static str) {
    if is_open(state) && state.camera_follow.picker.as_ref().is_some_and(|picker| picker.anchor == anchor && picker.camera == camera) {
        state.close_menus();
        return;
    }
    state.camera_follow.picker = Some(Picker { camera, anchor, query: String::new(), scroll: 0, current: None, replace: false });
    state.canvas_picker = Some(PICK.into());
    state.open_menu = OpenMenu::CanvasPicker;
    state.focus_panel = FocusPanel::Inspector;
    state.focused_input = FocusedInput::CameraFollowTargetSearch;
}

pub(crate) fn is_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(PICK) && state.camera_follow.picker.is_some()
}

fn candidates(app: &mut App, picker: &Picker) -> Vec<Row> {
    let needle = picker.query.trim().to_lowercase();
    let mut query = app.world.query_filtered::<(Entity, Option<&me_scene::SceneName>), With<LocalTransform>>();
    let mut rows: Vec<_> = query.iter(&app.world).filter_map(|(entity, name)| {
        let name = name.map_or_else(|| "GameObject".into(), |name| name.0.clone());
        let id = me_scene::scene_record_id(&app.world, entity).unwrap_or(entity.to_bits());
        let matched = needle.is_empty() || if let Some(id_text) = needle.strip_prefix('#') { id.to_string().starts_with(id_text) } else { name.to_lowercase().contains(&needle) };
        matched.then_some(Row { entity, id, name, allowed: me_scene::is_camera_follow_target_allowed(&app.world, picker.camera, entity) })
    }).collect();
    rows.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)).then(a.entity.cmp(&b.entity)));
    rows
}

pub(crate) fn menu_entries(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    let camera = state.inspected_entity();
    let follow = camera.and_then(|camera| app.world.get::<CameraFollow2D>(camera));
    let editable = camera.is_some_and(|camera| !state.locked_entities.contains(&camera.to_bits())) && !state.is_playing;
    let align = camera.zip(follow).is_some_and(|(camera, follow)| geometry::align(app, camera, follow).is_some());
    let pin = camera.is_some() && camera == state.camera_follow.pinned;
    vec![
        item_ex("CamFollow2DCtx_Pin", Some(ic::PIN), "Pin Scene Guides", "", camera.is_some(), pin),
        item_ex("CamFollow2DCtx_Reset", Some(ic::ROTATE_CCW), "Reset", "", editable && follow.is_some(), false),
        item_ex("CamFollow2DCtx_AlignNow", Some(ic::CROSSHAIR), "Align Camera to Target Now", "", editable && align, false),
        item_ex("CamFollow2DCtx_Remove", Some(ic::TRASH_2), "Remove Component", "", editable && follow.is_some(), false),
    ]
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &mut App, size: [f32; 2]) {
    let Some(picker) = state.camera_follow.picker.as_ref().filter(|_| is_open(state)) else { return; };
    let Some(anchor) = find_rect(tree, picker.anchor) else { return; };
    let rows = candidates(app, picker);
    let start = picker.scroll.min(rows.len().saturating_sub(ROWS));
    let visible = &rows[start..(start + ROWS).min(rows.len())];
    let width = 328.0_f32.min((size[0] - 16.0).max(1.0));
    let height = 40.0 + (1 + visible.len().max(1)) as f32 * 24.0;
    let x = anchor.x.clamp(0.0, (size[0] - width).max(0.0));
    let y = if anchor.y + anchor.height + height + 6.0 <= size[1] { anchor.y + anchor.height + 3.0 } else { (anchor.y - height - 3.0).max(0.0) };
    let popup = tree.spawn(POPUP, WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(height), absolute_pos: Some([x, y]), popup: true, overlay: true, padding: 6.0,
        gap: 0.0, corner_radius: 4.0, fill_color: pk::SIDE, border_color: pk::INPUT_BORDER, border_width: 1.0, clip_children: true, ..Default::default()
    });
    tree.add_child(root, popup);
    let search_row = kit::row(tree, "CamFollowTargetPickerPopup::search", 28.0, 0.0, [0.0; 2]);
    let search = kit::search_box(tree, SEARCH, &picker.query, "Search name or #ID", true, &state.ime_preedit);
    tree.add_child(search_row, search);
    tree.add_child(popup, search_row);
    row(tree, popup, "CamFollowPick_None".into(), "None (Unassigned)", "", true, picker.current == Some(None));
    for entry in visible {
        row(tree, popup, format!("CamFollowPick_{}", entry.entity.to_bits()), &format!("{} (#{})", entry.name, entry.id),
            if entry.allowed { "" } else { "Self / Child of Camera" }, entry.allowed, picker.current == Some(Some(entry.entity)));
    }
    if visible.is_empty() { row(tree, popup, "CamFollowTargetPickerPopup::empty".into(), "No matching targets", "", false, false); }
    if rows.len() > ROWS {
        let track = ROWS as f32 * 24.0;
        let thumb = (track * ROWS as f32 / rows.len() as f32).max(8.0);
        let top = 58.0 + (track - thumb) * start as f32 / rows.len().saturating_sub(ROWS) as f32;
        let indicator = tree.spawn("CamFollowTargetPickerPopup::scrollbar", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([width - 6.0, top]), width: Some(4.0), height: Some(thumb), corner_radius: 0.0, fill_color: pk::MUTED, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(popup, indicator);
    }
}

fn row(tree: &mut UiTree, parent: UiNodeId, id: String, label: &str, reason: &str, allowed: bool, current: bool) {
    let kind = if allowed { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel };
    let row = tree.spawn(id.clone(), kind, UiStyle { direction: FlexDir::Row, height: Some(24.0), flex_shrink: 0.0, gap: 4.0, pad: Some([5.0, 0.0, 8.0, 0.0]),
        align_items: Some(Align::Center), corner_radius: 0.0, fill_color: if current { pk::SEL } else { pk::CLEAR }, border_color: pk::PINK,
        border_width: if current { 1.5 } else { 0.0 }, ..Default::default() });
    let label = kit::text_grow(tree, format!("{id}::lbl"), label, 11.0, if allowed { pk::HI } else { pk::DIM }, FontKind::Sans);
    tree.add_child(row, label);
    if !reason.is_empty() {
        let note = kit::text(tree, format!("{id}::reason"), reason, 10.0, pk::DIM, FontKind::Sans, Some(112.0));
        tree.add_child(row, note);
    }
    tree.add_child(parent, row);
}

pub(crate) fn click(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !is_open(state) { return false; }
    if matches!(id, SEARCH | POPUP) || id.starts_with("CamFollowTargetPickerPopup::") { return true; }
    let Some(value) = id.strip_prefix("CamFollowPick_") else { return false; };
    let target = if value == "None" { None } else {
        let Some(entity) = value.parse::<u64>().ok().and_then(Entity::try_from_bits) else { return true; };
        if !me_scene::is_camera_follow_target_allowed(&app.world, state.camera_follow.picker.as_ref().unwrap().camera, entity) { return true; }
        Some(entity)
    };
    choose(state, app, target);
    true
}

fn choose(state: &mut EditorState, app: &mut App, target: Option<Entity>) {
    let Some(picker) = state.camera_follow.picker.take() else { return; };
    if state.inspected_entity() == Some(picker.camera) { actions::bind(state, app, picker.camera, target); }
    state.close_menus();
    state.camera_follow.focus = Some(PICK.into());
    state.camera_follow.reveal.set(Some(PICK.into()));
}

pub(crate) fn text(state: &mut EditorState, input: &str) -> bool {
    if !is_open(state) { return false; }
    let picker = state.camera_follow.picker.as_mut().unwrap();
    if std::mem::take(&mut picker.replace) { picker.query.clear(); }
    picker.query.extend(input.chars().filter(|c| !c.is_control()));
    picker.scroll = 0;
    picker.current = None;
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, text_value: Option<&str>, ctrl: bool, alt: bool) -> bool {
    if !is_open(state) { return false; }
    let picker = state.camera_follow.picker.as_mut().unwrap();
    match code {
        Some(KeyCode::Escape) => { state.close_menus(); }
        Some(KeyCode::KeyA) if ctrl => picker.replace = true,
        Some(KeyCode::Backspace) => {
            if std::mem::take(&mut picker.replace) { picker.query.clear(); } else { picker.query.pop(); }
            picker.scroll = 0; picker.current = None;
        }
        Some(KeyCode::ArrowDown | KeyCode::ArrowUp) => {
            let rows = candidates(app, picker);
            let selectable: Vec<_> = std::iter::once((None, 0)).chain(rows.iter().enumerate().filter(|(_, row)| row.allowed).map(|(i, row)| (Some(row.entity), i))).collect();
            let current = selectable.iter().position(|entry| Some(entry.0) == picker.current);
            let next = if code == Some(KeyCode::ArrowUp) { current.unwrap_or(1).saturating_sub(1) } else { (current.unwrap_or(0) + 1).min(selectable.len() - 1) };
            if next == 0 && current.is_none() && code == Some(KeyCode::ArrowDown) { return true; }
            let (entity, row) = selectable[next];
            picker.current = Some(entity);
            if row < picker.scroll { picker.scroll = row; }
            if row >= picker.scroll + ROWS { picker.scroll = row + 1 - ROWS; }
        }
        Some(KeyCode::Enter) => {
            if let Some(target) = picker.current && target.is_none_or(|target| me_scene::is_camera_follow_target_allowed(&app.world, picker.camera, target)) {
                choose(state, app, target);
            }
        }
        _ if !ctrl && !alt => { if let Some(input) = text_value { text(state, input); } }
        _ => {}
    }
    true
}

pub(crate) fn wheel(tree: &UiTree, state: &mut EditorState, app: &mut App, at: [f32; 2], lines: f32) -> bool {
    if !is_open(state) || !find_rect(tree, POPUP).is_some_and(|rect: UiRect| me_ui::rect_layout::contains_pixel(rect, at)) { return false; }
    let picker = state.camera_follow.picker.as_mut().unwrap();
    picker.scroll = picker.scroll.saturating_add_signed((-lines).round() as isize).min(candidates(app, picker).len().saturating_sub(ROWS));
    true
}
