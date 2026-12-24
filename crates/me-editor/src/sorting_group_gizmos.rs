//! Scene-only SortingGroup bounds, stack preview and selection.

#[path = "sorting_group_scene_data.rs"]
mod data;
#[path = "scene_sprite_pick.rs"]
mod sprite_pick;
#[path = "sorting_group_scene_input.rs"]
mod input;
#[cfg(test)]
#[path = "sorting_group_gizmos_tests.rs"]
mod tests;

use crate::{kit, rect_tool, state::EditorState, theme_ext::{pk, with_alpha}};
use data::{Bounds, Scope, Slot};
use me_app::App;
use me_base::{Vec2, Vec3};
use me_ecs::{Entity, World};
use me_render::{SortingGroup, World2dSortStep, World2dStepKind};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::cell::{Cell, RefCell};

const SELECT: &str = "Btn_SgPillSelectGroup";
const TOGGLE: &str = "Btn_SgPillToggle";
const ROW: &str = "Btn_SgPillRow_";
pub(crate) const SCROLL: &str = "SortingStackScroll";
const ROW_H: f32 = 20.0;
const MAX_ROWS: usize = 5;
const INSET: f32 = 12.0;
const WIDE: f32 = 480.0;
const PILL_H: f32 = 24.0;
type Color = [f32; 4];

#[derive(Default)]
pub(crate) struct SceneSortingUi {
    pub(crate) samples: sprite_pick::Samples,
    last_pick: Option<(Entity, Vec2)>,
    collapsed: bool,
    group: Cell<Option<Entity>>,
    pub(crate) viewport: Cell<Option<[f32; 2]>>,
    rows: RefCell<Vec<Entity>>,
    scroll: Cell<f32>,
    scroll_max: Cell<f32>,
    pub(crate) status: RefCell<Option<String>>,
}

use input::enabled;
pub(crate) use input::{clear_view, command, finish_sprite_click, focus, pick_before_tools, pick_click, remember_view, scroll, shortcut};

pub(crate) use data::{pick_sprite, selected_sprite_contains};

fn panel(tree: &mut UiTree, parent: UiNodeId, id: impl Into<String>, style: UiStyle) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Panel, style);
    tree.add_child(parent, node);
    node
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: impl Into<String>, text: &str, color: Color, width: f32) {
    let node = kit::text(tree, id, text, 11.0, color, FontKind::Sans, Some(width.max(0.0)));
    tree.set_style(node, UiStyle { ellipsis: true, ..tree.get(node).unwrap().style });
    tree.add_child(parent, node);
}

fn button(tree: &mut UiTree, parent: UiNodeId, id: &str, state: &EditorState, style: UiStyle) -> UiNodeId {
    let hovered = state.hovered == id;
    let node = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered, pressed: false },
        UiStyle { fill_color: if hovered { pk::HOVER } else { style.fill_color }, ..style });
    tree.add_child(parent, node);
    node
}

#[derive(Clone, Copy)]
enum Mark { Root, Nested, Escaped, Disabled }

impl Mark {
    fn style(self) -> (Color, f32, f32, f32) {
        match self {
            Self::Root => (pk::IC_IMAGE, 6.0, 6.0, 0.0),
            Self::Nested => (pk::INFO, 6.0, 6.0, 0.0),
            Self::Escaped => (pk::IC_LIGHT, 8.0, 4.0, 0.0),
            Self::Disabled => (pk::MUTED, 2.0, 6.0, 4.0),
        }
    }
}

fn clipped_segments(start: f32, end: f32, clip: f32, mark: Mark) -> impl Iterator<Item = (f32, f32)> {
    let (_, dash, gap, opening) = mark.style();
    let start = start + opening;
    let end = end - opening;
    let phase = (-start / (dash + gap)).floor().max(0.0) * (dash + gap);
    std::iter::successors(Some(start + phase), move |x| Some(x + dash + gap))
        .take_while(move |&x| x < end.min(clip))
        .filter_map(move |x| { let hi = (x + dash).min(end).min(clip); (hi > x.max(0.0)).then_some((x.max(0.0), hi - x.max(0.0))) })
}

fn stroke(tree: &mut UiTree, parent: UiNodeId, id: &str, [x, y, w, h]: [f32; 4], color: Color) {
    panel(tree, parent, id, UiStyle { absolute_pos: Some([x, y]), width: Some(w), height: Some(h), corner_radius: 0.0, fill_color: color, overlay: true, ..Default::default() });
}

fn draw_bounds(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, viewport: UiRect, group: Entity, bounds: Option<Bounds>, origin: Vec3, mark: Mark, title: &str, warning: Color) {
    let key = format!("SortingGroupBounds_{}", group.to_bits());
    let root = panel(tree, parent, &key, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(viewport.width), height: Some(viewport.height), ..Default::default() });
    let (ink, _, _, _) = mark.style();
    let color = if state.selected == Some(group) { ink } else { with_alpha(ink, 0.65) };
    let thickness = match mark { Mark::Disabled => 1.0, Mark::Escaped => 1.5, _ if state.selected == Some(group) => 1.5, _ => 1.0 };
    let project = |p: Vec2| rect_tool::screen_at(state, p.extend(origin.z), viewport);
    let mut corner = project(origin.truncate()) - Vec2::splat(6.0);
    if let Some(bounds) = bounds {
        let min = project(Vec2::new(bounds.min.x, bounds.max.y)) - Vec2::splat(3.0);
        let max = project(Vec2::new(bounds.max.x, bounds.min.y)) + Vec2::splat(3.0);
        corner = min;
        let line = format!("{key}::dash");
        for y in [min.y, max.y] {
            if (0.0..viewport.height).contains(&y) { for (x, w) in clipped_segments(min.x, max.x, viewport.width, mark) { stroke(tree, root, &line, [x, y, w, thickness], color); } }
        }
        for x in [min.x, max.x] {
            if (0.0..viewport.width).contains(&x) { for (y, h) in clipped_segments(min.y, max.y, viewport.height, mark) { stroke(tree, root, &line, [x, y, thickness, h], color); } }
        }
        if matches!(mark, Mark::Escaped) {
            let id = format!("{key}::corner");
            for (x, h0) in [(min.x, min.x), (max.x, max.x - 6.0 + thickness)] {
                for (y, v0) in [(min.y, min.y), (max.y, max.y - 6.0 + thickness)] {
                    stroke(tree, root, &id, [h0, y, 6.0, thickness], color);
                    stroke(tree, root, &id, [x, v0, thickness, 6.0], color);
                }
            }
        }
    } else {
        let id = format!("{key}::target");
        stroke(tree, root, &id, [corner.x, corner.y + 5.5, 12.0, 1.0], color);
        stroke(tree, root, &id, [corner.x + 5.5, corner.y, 1.0, 12.0], color);
    }
    tag(tree, root, &format!("{key}::label"), corner - Vec2::new(0.0, 20.0), title, warning, [viewport.width, viewport.height]);
}

fn tag(tree: &mut UiTree, parent: UiNodeId, id: &str, p: Vec2, title: &str, color: Color, [w, h]: [f32; 2]) {
    if !p.is_finite() || p.x >= w || p.y >= h { return; }
    let p = p.max(Vec2::ZERO);
    let width = (title.chars().count() as f32 * 7.0 + 12.0).min(w - p.x);
    if width < 12.0 { return; }
    let row = panel(tree, parent, id, UiStyle { absolute_pos: Some(p.to_array()), width: Some(width), height: Some(18.0),
        overlay: true, fill_color: with_alpha(pk::FLOAT_BG, 0.90), padding: 3.0, ..Default::default() });
    label(tree, row, format!("{id}::lbl"), title, color, width - 6.0);
}

fn reason(a: World2dSortStep, b: World2dSortStep) -> (String, Color) {
    let (layer, order, z, hierarchy) = b.key;
    if a.key.0 != layer { ("Layer".into(), pk::INFO) }
    else if a.key.1 != order { ("Order".into(), pk::OK) }
    else if a.key.2 != z { ("Z".into(), pk::IC_MESH) }
    else if a.key.3 != hierarchy { (format!("Hierarchy #{hierarchy}"), pk::WARN) }
    else if a.entity_bits != b.entity_bits { ("Entity".into(), pk::MUTED) }
    else { (format!("Kind: {}", match b.kind { World2dStepKind::Tilemap => "Map", World2dStepKind::Sprite => "Spr", World2dStepKind::Particle => "Ptc", World2dStepKind::Group => "Grp", World2dStepKind::SpriteShape => "Shape", World2dStepKind::Trail => "Trail", World2dStepKind::LineRenderer2D => "Line" }), pk::PINK) }
}

fn row_labels(tree: &mut UiTree, row: UiNodeId, id: &str, world: &World, slots: &[Slot], i: usize, width: f32, hovered: bool) {
    let slot = &slots[i];
    let chosen = i == slots.len() - 1;
    let name = data::name(world, slot.entity);
    let detail = if slot.is_self { " (Self)" } else { "" };
    let lead = format!("#{} {name}{detail}", i + 1);
    let (mut label_text, color) = i.checked_sub(1).map_or(("—".into(), pk::MUTED), |j| reason(slots[j].step, slot.step));
    if hovered && label_text == "Z" { label_text = format!("Z · z_q={}", slot.step.key.2); }
    let layer_width = (width * 0.25).min(105.0);
    let reason_width = (width * 0.32).min(112.0);
    label(tree, row, format!("{id}::name"), &lead, if chosen { pk::PINK } else { pk::TEXT }, width - layer_width - reason_width);
    label(tree, row, format!("{id}::slot"), &slot.caption, pk::TEXT, layer_width);
    label(tree, row, format!("{id}::reason"), &label_text, color, reason_width);
}

fn row_style(w: f32, h: f32) -> UiStyle {
    UiStyle { width: Some(w), height: Some(h), direction: FlexDir::Row, gap: 0.0, align_items: Some(Align::Center), flex_shrink: 0.0, ..Default::default() }
}

fn stack(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [w, h]: [f32; 2], group: Entity, title: &str, color: Color, slots: &[Slot], bottom_hint: bool) {
    let ui = &state.sorting_scene;
    let compact = format!("⧉ {} · {} ({})", data::name(&app.world, group), data::group_slot(&app.world, group), slots.len());
    if w < 180.0 || h < 96.0 { *ui.status.borrow_mut() = Some(compact); return; }
    let base_y = h - INSET - if bottom_hint { 28.0 } else { 0.0 };
    let collapsed = w < WIDE || ui.collapsed;
    let width = if collapsed { (w - 2.0 * INSET).min(340.0) } else { (w - 2.0 * INSET).min(WIDE) };
    let x = w - INSET - width;
    let style = |height| UiStyle { absolute_pos: Some([x, base_y - height]), width: Some(width), height: Some(height),
        overlay: true, fill_color: with_alpha(pk::FLOAT_BG, 0.90), clip_children: true, gap: 0.0, ..Default::default() };
    let max_rows = MAX_ROWS.min(((base_y - PILL_H) / ROW_H).max(0.0) as usize);
    let shown = slots.len().min(max_rows);
    let list_h = shown as f32 * ROW_H;
    let root = panel(tree, parent, if collapsed { "SortingStackPill" } else { "SortingStackOverlay" }, style(PILL_H + if collapsed { 0.0 } else { list_h }));
    let header = panel(tree, root, "SortingStack::header", row_style(width, PILL_H));
    let show_toggle = w >= WIDE;
    let select_width = if collapsed { 50.0 } else { 64.0 };
    label(tree, header, "SortingStack::title", if collapsed { &compact } else { title }, color, width - select_width - if show_toggle { PILL_H } else { 0.0 });
    let select = button(tree, header, SELECT, state, row_style(select_width, PILL_H));
    label(tree, select, "Btn_SgPillSelectGroup::lbl", if collapsed { "↑ Grp" } else { "↑ Group" }, pk::TEXT, select_width);
    if show_toggle {
        let toggle = button(tree, header, TOGGLE, state, row_style(PILL_H, PILL_H));
        label(tree, toggle, "Btn_SgPillToggle::lbl", if collapsed { "▸" } else { "▾" }, pk::TEXT, PILL_H);
    }
    let tooltip = collapsed && matches!(state.hovered.as_str(), "SortingStackPill" | "SortingStackTooltip" | SELECT | TOGGLE | SCROLL)
        || collapsed && state.hovered.starts_with(ROW);
    if collapsed && !tooltip { return; }
    let list = if collapsed {
        let tooltip = panel(tree, parent, "SortingStackTooltip", UiStyle { absolute_pos: Some([x, base_y - PILL_H - list_h]),
            ..style(list_h) });
        tooltip
    } else { root };
    let view = panel(tree, list, SCROLL, UiStyle { height: Some(list_h), clip_children: true, gap: 0.0, ..Default::default() });
    let max = (slots.len() - shown) as f32;
    ui.scroll_max.set(max);
    let offset = ui.scroll.get().min(max) as usize;
    for i in offset..(offset + shown) {
        let id = format!("{ROW}{i}");
        let row = button(tree, view, &id, state, row_style(width, ROW_H));
        row_labels(tree, row, &id, &app.world, slots, i, width, state.hovered == id);
    }
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, size @ [w, h]: [f32; 2]) {
    if !enabled(state) || !state.show_gizmos || !matches!(tree.get(parent).map(|n| &n.kind), Some(WidgetKind::ViewportSlot { view_id: 0, .. })) { return; }
    let Some(group) = state.selected.filter(|&entity| data::visible(app, state, entity)).and_then(|entity| data::display_group(&app.world, entity))
        .filter(|&entity| data::visible(app, state, entity)) else { return };
    let Some(origin) = data::origin(&app.world, group) else {
        tag(tree, parent, &format!("SortingGroupBounds_{}::invalid", group.to_bits()), Vec2::new(12.0, 22.0), "Invalid group transform · Culled", pk::ERR, size);
        return;
    };
    let component = app.world.get::<SortingGroup>(group).unwrap();
    let name = data::name(&app.world, group);
    let slot = data::group_slot(&app.world, group);
    let (mark, title) = if !component.enabled { (Mark::Disabled, format!("⊘ {name} [Disabled · Pass-through]")) }
        else if component.sort_at_root { (Mark::Escaped, format!("⇪ ^{name} [Root Escape] · {slot}")) }
        else if let Some(parent) = data::parent_group(&app.world, group, true) { (Mark::Nested, format!("⧉ ·{name} · {slot} (in {})", data::name(&app.world, parent))) }
        else { (Mark::Root, format!("⧉ {name} · {slot}")) };
    let viewport = UiRect { x: 0.0, y: 0.0, width: w, height: h };
    let Scope { bounds, escaped, slots } = data::scope(app, state, group);
    let unknown = !data::known_layer(&component.sorting_layer);
    let color = if unknown { pk::WARN } else { mark.style().0 };
    let title = if unknown { format!("{title} · Unknown Layer → Default") } else { title };
    draw_bounds(tree, parent, state, viewport, group, bounds, origin, mark, &title, color);
    for entity in escaped {
        if let Some(origin) = data::origin(&app.world, entity) {
            let text = format!("⇪ Escaped: {}", data::name(&app.world, entity));
            tag(tree, parent, &format!("SortingGroupBounds_{}::escaped_{}", group.to_bits(), entity.to_bits()), rect_tool::screen_at(state, origin, viewport), &text, pk::IC_LIGHT, size);
        }
    }
    let ui = &state.sorting_scene;
    if ui.group.replace(Some(group)) != Some(group) { ui.scroll.set(0.0); }
    *ui.rows.borrow_mut() = slots.iter().map(|slot| slot.entity).collect();
    stack(tree, parent, app, state, size, group, &title, color, &slots, state.sprite_drop_hint);
}
