//! Explicit, scrollable group and member selections. Only Apply changes the scene.

use super::{composite as ids, composite_form::display, popup::popup_panel};
use crate::{kit, state::{EditorState, FocusPanel, OpenMenu}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_ecs::Entity;
use me_physics::{Collider2D, CompositeCollider2D, RuntimeBodyBinding, TilemapCollider2D};
use me_ui::{Align, FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::{cell::RefCell, collections::BTreeMap};
use winit::keyboard::KeyCode;

pub(crate) const PANEL: &str = "P2CompositePicker";
pub(crate) const LIST: &str = "P2CompositePickerList";
pub(crate) const OPTION: &str = "P2CompositeOption_";
pub(crate) const APPLY: &str = "P2CompositeApply";
pub(crate) const CANCEL: &str = "P2CompositeCancel";

struct Row {
    entity: Entity,
    id: String,
    label: String,
    reason: Option<String>,
    enabled: bool,
    was_member: bool,
    binding: RuntimeBodyBinding,
}

enum Draft {
    Group(Option<Entity>),
    Members(BTreeMap<usize, bool>),
}

#[derive(Default)]
struct Layout {
    rows: Vec<(String, Option<(f32, f32)>)>,
    view_height: f32,
    content_height: f32,
}

pub(super) struct Picker {
    owner: Entity,
    original: RuntimeBodyBinding,
    rows: Vec<Row>,
    draft: Draft,
    scroll: f32,
    focus: Option<String>,
    layout: RefCell<Layout>,
}

impl Picker {
    fn members(&self) -> bool { matches!(self.draft, Draft::Members(_)) }

    fn apply_enabled(&self) -> bool { !matches!(self.draft, Draft::Group(None)) }

    fn checked(&self, index: usize) -> bool {
        let row = &self.rows[index];
        match &self.draft {
            Draft::Group(target) => *target == Some(row.entity),
            Draft::Members(changes) => changes.get(&index).copied().unwrap_or(row.was_member),
        }
    }

    fn reveal(&mut self, id: &str) {
        let layout = self.layout.borrow();
        if let Some((_, Some((top, height)))) = layout.rows.iter().find(|(name, _)| name == id) {
            self.scroll = self.scroll.min(*top).max(top + height - layout.view_height).max(0.0);
        }
    }
}

pub(super) fn open(state: &mut EditorState, app: &App, owner: Entity, members: bool) {
    if state.is_playing || members && app.world.get::<CompositeCollider2D>(owner).is_none() { return; }
    let world = &app.world;
    let original = ids::binding(world, owner);
    let mut rows = Vec::new();
    let mut add = |entity, reason, binding, enabled| rows.push(Row {
        entity, id: format!("{OPTION}{}", ids::stable_id(world, entity)), label: ids::entity_label(world, entity), reason, enabled,
        was_member: members && ids::resolve_group(world, binding) == Some(owner), binding,
    });
    if members {
        for entity in ids::entities_with::<Collider2D>(world).chain(ids::entities_with::<TilemapCollider2D>(world).filter(|&e| world.get::<Collider2D>(e).is_none()))
            .chain(ids::members(world, owner).into_iter().filter(|&e| world.get::<Collider2D>(e).is_none() && world.get::<TilemapCollider2D>(e).is_none())) {
            let binding = ids::binding(world, entity);
            let issue = ids::source_issue(world, entity);
            let enabled = ids::resolve_group(world, binding) == Some(owner) || issue.is_none();
            let reason = issue.map(|issue| ids::reason(world, entity, issue)).or_else(|| ids::resolve_group(world, binding)
                .filter(|&group| group != owner).map(|group| format!("Current group · {}", ids::entity_label(world, group))));
            add(entity, reason, binding, enabled);
        }
    } else {
        for entity in ids::entities_with::<CompositeCollider2D>(world) {
            let issue = ids::group_allowed(world, entity).err();
            add(entity, issue.map(str::to_owned), RuntimeBodyBinding::Unassigned, issue.is_none());
        }
    }
    rows.sort_by(|a, b| a.label.cmp(&b.label).then(a.entity.cmp(&b.entity)));
    let draft = if members { Draft::Members(BTreeMap::new()) } else { Draft::Group(ids::resolve_group(world, original)) };
    state.close_menus();
    state.open_menu = OpenMenu::Composite2DPicker;
    state.focus_panel = FocusPanel::Inspector;
    state.physics_ui.composite_picker = Some(Picker { owner, original, rows, draft, scroll: 0.0, focus: None, layout: RefCell::default() });
}

fn active(state: &EditorState) -> Option<&Picker> {
    state.physics_ui.composite_picker.as_ref().filter(|picker| state.open_menu == OpenMenu::Composite2DPicker && !state.is_playing && state.inspected_entity() == Some(picker.owner))
}

pub(super) fn press(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if active(state).is_none() { return false; }
    match name {
        PANEL | LIST => true,
        CANCEL => { state.close_menus(); true }
        APPLY => { apply(state, app); true }
        _ if name.starts_with(OPTION) => {
            let picker = state.physics_ui.composite_picker.as_mut().unwrap();
            if let Some(index) = picker.rows.iter().position(|row| row.id == name && row.enabled) {
                let value = !picker.checked(index);
                let row = &picker.rows[index];
                match &mut picker.draft {
                    Draft::Group(target) => *target = Some(row.entity),
                    Draft::Members(changes) => {
                        if value == row.was_member { changes.remove(&index); }
                        else { changes.insert(index, value); }
                    }
                }
                picker.focus = Some(name.into());
            }
            true
        }
        _ => false,
    }
}

fn apply(state: &mut EditorState, app: &mut App) {
    if !active(state).is_some_and(Picker::apply_enabled) { return; }
    let picker = state.physics_ui.composite_picker.take().unwrap();
    state.close_menus();
    let world = &app.world;
    match picker.draft {
        Draft::Group(Some(group)) => {
            if ids::binding(world, picker.owner) != picker.original {
                ids::reject(state, picker.owner, "Source binding changed while the picker was open");
                return;
            }
            ids::apply_membership(state, app, picker.owner, Some(group), [(picker.owner, true)], "Change Composite Group");
        }
        Draft::Members(changes) => {
            if let Some(row) = changes.keys().map(|&index| &picker.rows[index]).find(|row| ids::binding(world, row.entity) != row.binding) {
                ids::reject(state, picker.owner, format!("{} · Source binding changed while the picker was open", row.label));
                return;
            }
            let changes = changes.into_iter().map(|(index, assign)| (picker.rows[index].entity, assign));
            ids::apply_membership(state, app, picker.owner, Some(picker.owner), changes, "Edit Composite Members");
        }
        Draft::Group(None) => {}
    }
}

pub(super) fn key(code: KeyCode, reverse: bool, state: &mut EditorState, app: &mut App) -> bool {
    let Some(picker) = active(state) else { return false; };
    match code {
        KeyCode::Escape => { state.close_menus(); true }
        KeyCode::Space | KeyCode::Enter => {
            if let Some(name) = picker.focus.clone() { press(&name, state, app); }
            true
        }
        KeyCode::Tab | KeyCode::ArrowUp | KeyCode::ArrowDown => {
            let next = {
                let layout = picker.layout.borrow();
                let count = layout.rows.len();
                let backwards = code == KeyCode::ArrowUp || code == KeyCode::Tab && reverse;
                let current = layout.rows.iter().position(|(name, _)| picker.focus.as_ref() == Some(name));
                let index = match current {
                    Some(i) if backwards => (i + count - 1) % count,
                    Some(i) => (i + 1) % count,
                    None if backwards => count.saturating_sub(1),
                    None => 0,
                };
                layout.rows.get(index).map(|(name, _)| name.clone())
            };
            let picker = state.physics_ui.composite_picker.as_mut().unwrap();
            if let Some(next) = next {
                picker.reveal(&next);
                picker.focus = Some(next);
            }
            true
        }
        _ => false,
    }
}

pub(super) fn scroll(state: &mut EditorState, tree: &UiTree, at: [f32; 2], lines: f32) -> bool {
    if active(state).is_none() || !find_rect(tree, PANEL).is_some_and(|rect| rect.contains(at[0], at[1])) { return false; }
    let picker = state.physics_ui.composite_picker.as_mut().unwrap();
    let layout = picker.layout.borrow();
    picker.scroll = (picker.scroll - lines * 24.0).clamp(0.0, (layout.content_height - layout.view_height).max(0.0));
    true
}

pub(super) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, window: [f32; 2]) {
    let Some(picker) = active(state) else { return; };
    let anchor = find_rect(tree, if picker.members() { ids::MEMBERS } else { ids::CHANGE }).unwrap_or_default();
    let width = 280.0_f32.min(window[0]);
    let view_height = (window[1] - 72.0).clamp(48.0, 256.0);
    let panel = popup_panel(tree, PANEL, anchor, window, width, view_height + 90.0);
    display(tree, panel, "P2CompositePickerTitle", if picker.members() { "Select Members" } else { "Change Group" }, pk::HI, width - 12.0);
    let list = tree.spawn(LIST, WidgetKind::Panel, UiStyle { height: Some(view_height), flex_shrink: 0.0, clip_children: true, fill_color: pk::INPUT, ..Default::default() });
    tree.add_child(panel, list);
    let width = width - 12.0;
    let content = tree.spawn("P2CompositePickerList::content", WidgetKind::Panel, UiStyle { width: Some(width), direction: FlexDir::Column, gap: 0.0, ..Default::default() });
    tree.add_child(list, content);
    let mut layout = Layout { view_height, ..Default::default() };
    for (index, row) in picker.rows.iter().enumerate() {
        let focus = picker.focus.as_deref() == Some(&row.id);
        let node = tree.spawn(&row.id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            direction: FlexDir::Row, width: Some(width), gap: 5.0, pad: Some([6.0, 3.0, 6.0, 3.0]), align_items: Some(Align::Center), flex_shrink: 0.0,
            fill_color: if row.enabled && focus { pk::PRESSED } else if row.enabled && state.hovered == row.id { pk::HOVER } else { pk::CLEAR },
            hit_test_transparent: !row.enabled, ..Default::default()
        });
        let checked = picker.checked(index);
        let glyph = if checked { ic::CHECK } else { ic::SQUARE };
        let icon = kit::icon(tree, format!("{}::check", row.id), glyph, 12.0, if checked { pk::HI } else { pk::MUTED });
        tree.add_child(node, icon);
        let label_width = width - 32.0;
        let text = tree.spawn(format!("{}::text", row.id), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(label_width), gap: 0.0, ..Default::default() });
        tree.add_child(node, text);
        let mut text_height = display(tree, text, &format!("{}::name", row.id), &row.label, if row.enabled { pk::TEXT } else { pk::MUTED }, label_width);
        if let Some(reason) = &row.reason {
            text_height += display(tree, text, &format!("{}::reason", row.id), reason, pk::MUTED, label_width);
        }
        let style = tree.get(node).unwrap().style;
        let [_, top, _, bottom] = style.padding_sides();
        let height = (text_height + top + bottom).max(24.0);
        tree.set_style(node, UiStyle { height: Some(height), ..style });
        tree.add_child(content, node);
        if row.enabled { layout.rows.push((row.id.clone(), Some((layout.content_height, height)))); }
        layout.content_height += height;
    }
    if picker.rows.is_empty() { display(tree, content, "P2CompositeNoOptions", "No candidates in this scene", pk::MUTED, width); }
    let scroll = picker.scroll.clamp(0.0, (layout.content_height - view_height).max(0.0));
    tree.set_style(content, UiStyle { absolute_pos: Some([0.0, -scroll]), ..tree.get(content).unwrap().style });
    for (id, label, enabled) in [(APPLY, "Apply", picker.apply_enabled()), (CANCEL, "Cancel", true)] {
        let button = kit::text_btn(tree, state, id, None, label, false, 24.0, true, enabled && picker.focus.as_deref() == Some(id), if enabled { pk::TEXT } else { pk::MUTED });
        let style = tree.get(button).unwrap().style;
        tree.set_style(button, UiStyle { width: None, hit_test_transparent: !enabled, fill_color: if enabled { style.fill_color } else { pk::CLEAR }, ..style });
        tree.add_child(panel, button);
        if enabled { layout.rows.push((id.into(), None)); }
    }
    picker.layout.replace(layout);
    tree.add_child(root, panel);
}
