//! Unity-aligned Hierarchy + optional Assets sidebar:
//! - Real `ParentEntity` tree with Scene Root dirty `*` & count badge, virtualized rows
//! - Left-gutter Scene Visibility (Eye) & Picking Lock toggles, inactive entity dimming
//! - Unity `t:` type search (`t:Light`, `t:Camera`, `t:Mesh`, `t:Physics`, `t:Audio`, `t:Timeline`)
//! - Inline `F2` Rename input + Drag-and-drop reparent highlight.

use crate::hierarchy_reparent::{GroupRow, GroupRows, RowLayout};
use crate::kit::{self, TreeRowSpec, ROW_H};
use crate::state::{DiskAssetEntry, EditorState, FocusPanel, FocusedInput};
use crate::theme_ext::pk;
use crate::workspace::h_splitter;
use me_anim::TimelinePlayer;
use me_app::App;
use me_audio::{AudioListener, AudioSource};
use me_ecs::Entity;
use me_physics::{Collider3D, RigidBody3D};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;

mod row_status;
#[cfg(test)]
mod sidebar_layout_tests;
pub(crate) mod hierarchy_order;
pub(crate) mod hierarchy_scroll;
pub(crate) mod hierarchy_search;
pub(crate) mod inspector_scroll;
#[cfg(test)]
mod hierarchy_search_tests;

const SECTION_HDR_H: f32 = 24.0;
const TOOLBAR_H: f32 = 30.0;
/// Sentinel key for the scene root row in `collapsed_nodes` / `hier_drop_target`.
pub const SCENE_ROOT_KEY: u64 = u64::MAX;

pub fn build_hierarchy_pane(tree: &mut UiTree, app: &mut App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let side = tree.spawn("GameSidebar", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0,
        fill_color: pk::SIDE, clip_children: true, flex_shrink: 0.0, ..Default::default()
    });
    if !state.show_sidebar_assets {
        let hier = build_hierarchy_section(tree, app, state, w, h, false);
        tree.add_child(side, hier);
        return side;
    }

    let split = !state.fold_hierarchy && !state.fold_assets && h > 2.0 * SECTION_HDR_H + crate::workspace::SPLIT;
    let available = (h - if split { crate::workspace::SPLIT } else { 0.0 }).max(0.0);
    let header = SECTION_HDR_H.min(available / 2.0);
    let hier_h = if state.fold_hierarchy { header } else if state.fold_assets { available - header }
        else { (available * state.left_split_ratio.clamp(0.2, 0.8)).round().clamp(header, available - header) };
    let assets_h = if state.fold_assets { header } else { available - hier_h };

    let hier = build_hierarchy_section(tree, app, state, w, hier_h, true);
    tree.add_child(side, hier);
    if split {
        let sp = h_splitter(tree, "Splitter_LeftV", pk::SIDE);
        tree.add_child(side, sp);
    }
    let assets = build_assets_section(tree, state, assets_h);
    tree.add_child(side, assets);
    side
}

fn section(tree: &mut UiTree, name: &str, h: f32) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, height: Some(h.max(0.0)), gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    )
}

fn build_hierarchy_section(tree: &mut UiTree, app: &mut App, state: &EditorState, w: f32, h: f32, show_fold_hdr: bool) -> UiNodeId {
    let sec = section(tree, "HierarchySection", h);
    let open = !show_fold_hdr || !state.fold_hierarchy;
    if show_fold_hdr {
        let hdr = kit::section_header(tree, state, "Fold_Hierarchy", "HIERARCHY", open, &[]);
        tree.get_mut(hdr).unwrap().style.height = Some(h.min(SECTION_HDR_H));
        tree.add_child(sec, hdr);
    }
    if !open {
        return sec;
    }
    let hdr_h = if show_fold_hdr { SECTION_HDR_H } else { 0.0 };

    let compact = w < 220.0;
    let bar = kit::row(tree, "HierarchyToolbar", TOOLBAR_H, if compact { 2.0 } else { 6.0 }, if compact { [4.0; 2] } else { [8.0, 10.0] });
    tree.set_style(bar, UiStyle { fill_color: pk::SUB_BAR, ..tree.get(bar).unwrap().style });
    let add = kit::icon_btn(tree, state, "Hier_Create", ic::PLUS, 24.0, 16.0, state.open_menu == crate::state::OpenMenu::Create, pk::TEXT);
    tree.add_child(bar, add);
    let focused = state.focused_input == FocusedInput::HierarchySearch;
    let prompt = if compact { "Search" } else { "Search or t:Sprite / t:UI" };
    let search = kit::search_box(tree, "HierarchySearchInput", &state.hierarchy_search, prompt, focused, &state.ime_preedit);
    tree.get_mut(search).unwrap().accessible_label = Some("Search Hierarchy by name or component (Ctrl+F)".into());
    tree.add_child(bar, search);
    let (id, glyph, label) = if state.hierarchy_search.is_empty() {
        ("HierCollapseAll", ic::COPY_MINUS, "Collapse All")
    } else { ("HierClearSearch", ic::X, "Clear Search (Esc)") };
    let action = kit::icon_btn(tree, state, id, glyph, 24.0, 14.0, false, pk::TEXT);
    tree.get_mut(action).unwrap().accessible_label = Some(label.into());
    tree.add_child(bar, action);
    let bar_line = hairline_abs(tree, "HierarchyToolbar::line", 0.0, TOOLBAR_H - 1.0, w);
    tree.add_child(bar, bar_line);
    tree.add_child(sec, bar);
    let refs_h = crate::asset_db::scene_refs::toolbar(tree, sec, app, state, w);

    let raw_filter = state.hierarchy_search.trim();
    let hierarchy = hierarchy_order::rows(app, state);
    let entities = &hierarchy.entities;
    let flat = &hierarchy.flat;
    let body_h = (h - hdr_h - TOOLBAR_H - refs_h).max(0.0);
    let viewport = hierarchy_scroll::Viewport::new(state, flat, w, body_h);
    let visible_rows = flat.iter().enumerate().skip(viewport.start).take(viewport.visible);
    let visible_entities = visible_rows.clone().filter_map(|(_, row)| row.entity);
    let has_entity_rows = visible_entities.clone().next().is_some();
    let next = flat.get(viewport.start.saturating_add(viewport.visible)).and_then(|row| row.entity);
    let groups = GroupRows::collect(app, state, entities, visible_entities, next);
    let layout = RowLayout::new(viewport.row_width);
    let row_templates = has_entity_rows.then(|| crate::inspector_virtual_list::templates(&app.world)).unwrap_or_default();

    // Pointer range selection uses the order displayed by this UI tree.
    {
        let mut order = state.visible_hier_order.borrow_mut();
        order.clear();
        order.extend(flat.iter().filter_map(|row| row.entity));
    }

    let body = kit::grow_col(tree, "HierarchyBody", pk::CLEAR);
    if let Some(color) = crate::state::audio::overlay::drop_color(state, "HierarchyBody") {
        tree.set_style(body, UiStyle { border_width: 1.0, border_color: color, ..tree.get(body).unwrap().style });
    }
    let focused_panel = state.focus_panel == FocusPanel::Hierarchy;
    let dirty = if state.scene_dirty { "*" } else { "" };
    let scene_label = crate::workspace::runtime_scene_name(app, state).map_or_else(
        || format!("{}{dirty}", state.active_scene_name.trim_end_matches(".ron").trim_end_matches(".mscene")),
        |runtime| format!("{runtime} · Play"),
    );
    let count_badge = if state.multi_selected() {
        format!("{} selected", state.selected_entities().len())
    } else { entities.len().to_string() };

    let mut group = flat.get(viewport.start).and_then(|row| row.entity).and_then(|e| groups.row(e));
    for (index, entry) in visible_rows {
        let next_group = flat.get(index + 1).and_then(|row| row.entity).and_then(|e| groups.row(e));
        let row = match entry.entity {
            None => build_scene_root_row(tree, state, &scene_label, &count_badge, viewport.row_width),
            Some(e) => build_entity_row(tree, state, e, entry, index, focused_panel, app, layout, group, next_group, row_templates.contains(&e)),
        };
        tree.add_child(body, row);
        group = next_group;
    }
    if entities.is_empty() && raw_filter.is_empty() {
        let empty = build_empty_hierarchy(tree, state, w);
        tree.add_child(body, empty);
    } else if entities.is_empty() {
        let empty = kit::text(tree, "HierarchyNoResults", "No matches", 12.0, pk::MUTED, FontKind::Sans, Some(w));
        tree.add_child(body, empty);
    }
    viewport.attach(tree, state, sec, body);
    polish_scrollbar(tree, state, sec);
    sec
}

fn hairline_abs(tree: &mut UiTree, name: impl Into<String>, x: f32, y: f32, width: f32) -> UiNodeId {
    tree.spawn(name, WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(width), height: Some(1.0),
        fill_color: pk::LINE, corner_radius: 0.0, hit_test_transparent: true, ..Default::default()
    })
}

fn build_scene_root_row(tree: &mut UiTree, state: &EditorState, label: &str, badge: &str, row_w: f32) -> UiNodeId {
    let drop_target = state.hier_drop_target == Some(SCENE_ROOT_KEY);
    let fill = if drop_target { pk::SEL } else if state.hovered == "HierSceneRoot" { pk::HOVER } else { pk::SCENE_HDR };
    let r = tree.spawn("HierSceneRoot", WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, height: Some(ROW_H), gap: 5.0, pad: Some([8.0, 0.0, 10.0, 0.0]),
        corner_radius: 0.0, fill_color: fill, align_items: Some(Align::Center), flex_shrink: 0.0, clip_children: true, ..Default::default()
    });
    let top_border = hairline_abs(tree, "HierSceneRoot::top_border", 0.0, 0.0, row_w);
    let bot_border = hairline_abs(tree, "HierSceneRoot::bot_border", 0.0, ROW_H - 1.0, row_w);
    tree.add_child(r, top_border);
    tree.add_child(r, bot_border);
    let chev = tree.spawn("Fold_SceneRoot", WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        width: Some(16.0), height: Some(ROW_H), align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default()
    });
    let g = if state.collapsed_nodes.contains(&SCENE_ROOT_KEY) { ic::CHEVRON_RIGHT } else { ic::CHEVRON_DOWN };
    let ci = kit::icon(tree, "Fold_SceneRoot::ic", g, 12.0, pk::TEXT);
    tree.add_child(chev, ci);
    tree.add_child(r, chev);
    let fg = if drop_target { pk::WHITE } else { pk::HI };
    let icn = kit::icon(tree, "HierSceneRoot::ic", ic::BOX, 13.5, fg);
    let lbl = kit::text_grow(tree, "HierSceneRoot::lbl", label, 12.0, fg, FontKind::SansSemibold);
    let bdg = kit::text(tree, "HierSceneRoot::badge", badge, 10.5, if drop_target { pk::WHITE } else { pk::MUTED }, FontKind::Sans, None);
    tree.add_child(r, icn);
    tree.add_child(r, lbl);
    tree.add_child(r, bdg);
    r
}

fn polish_scrollbar(tree: &mut UiTree, state: &EditorState, sec: UiNodeId) {
    let Some(vp) = tree.get(sec).and_then(|n| n.children.last().copied()).filter(|&id| tree.get(id).is_some_and(|n| n.name == "HierarchyViewport")) else { return };
    let Some((track, track_style)) = tree.get(vp)
        .and_then(|n| n.children.last().copied())
        .and_then(|id| tree.get(id).filter(|n| n.name == hierarchy_scroll::TRACK).map(|n| (id, n.style))) else { return };
    tree.set_style(track, UiStyle { fill_color: pk::ZEBRA, ..track_style });
    if let Some((thumb, thumb_style)) = tree.get(track)
        .and_then(|n| n.children.last().copied())
        .and_then(|id| tree.get(id).filter(|n| n.name == hierarchy_scroll::THUMB).map(|n| (id, n.style)))
    {
        let thumb_fill = if state.hovered == hierarchy_scroll::THUMB { pk::BTN_HOVER } else { pk::BTN };
        tree.set_style(thumb, UiStyle { fill_color: thumb_fill, corner_radius: 3.0, ..thumb_style });
    }
}

fn build_empty_hierarchy(tree: &mut UiTree, state: &EditorState, width: f32) -> UiNodeId {
    let empty = tree.spawn("HierarchyEmpty", WidgetKind::Panel, UiStyle {
        gap: 6.0, pad: Some([8.0, 8.0, 8.0, 6.0]), flex_shrink: 0.0, ..Default::default()
    });
    let caption = kit::text(tree, "HierarchyEmpty::label", "Scene is empty", 12.0, pk::MUTED, FontKind::Sans, Some((width - 16.0).max(1.0)));
    tree.add_child(empty, caption);
    let actions = tree.spawn("HierarchyEmpty::actions", WidgetKind::Panel, UiStyle {
        direction: if width >= 192.0 { FlexDir::Row } else { FlexDir::Column }, gap: 4.0,
        align_items: Some(Align::Start), flex_shrink: 0.0, ..Default::default()
    });
    for (id, label) in [("HierEmptyCreateSpriteBtn", "+ 2D Sprite"), ("HierEmptyCreateCanvasBtn", "+ UI Canvas")] {
        let button = kit::text_btn(tree, state, id, None, label, false, 24.0, true, false, pk::TEXT);
        tree.add_child(actions, button);
    }
    tree.add_child(empty, actions);
    empty
}

#[allow(clippy::too_many_arguments)]
fn build_entity_row(
    tree: &mut UiTree,
    state: &EditorState,
    e: Entity,
    row: &hierarchy_order::Row,
    row_idx: usize,
    focused_panel: bool,
    app: &App,
    layout: RowLayout,
    group: Option<&GroupRow>,
    next_group: Option<&GroupRow>,
    row_template: bool,
) -> UiNodeId {
    let width = layout.width;
    let narrow = width < 220.0;
    let depth = row.depth;
    let bits = e.to_bits();
    let id = format!("EntityRow_{bits}");
    let row_key = &id["EntityRow_".len()..];
    let hidden = state.hidden_entities.contains(&bits);
    let locked = state.locked_entities.contains(&bits);
    let selected = state.entity_selected(e);
    let renaming = state.focused_input == FocusedInput::HierarchyRename && state.rename_entity == Some(e);
    let gutter_hover = state.hovered.strip_prefix("HierVis_").or_else(|| state.hovered.strip_prefix("HierLock_"));
    let hovered_row = state.hovered == id || gutter_hover == Some(row_key);
    let mut drag_badges = crate::inspector_drag_drop::badges(&app.world, e);
    let first_drag_badge = if narrow && !renaming { drag_badges.next() } else { None };
    let gap = if first_drag_badge.is_some() { layout.gap.min(2.0) } else { layout.gap };

    let flash_t = state
        .script_ui
        .hierarchy_flash
        .filter(|(entity, _)| *entity == e)
        .map(|(_, time)| time.elapsed().as_secs_f32())
        .filter(|&elapsed| elapsed < 1.2);
    let (mut fill, bw, bc) = if let Some(color) = crate::state::audio::overlay::drop_color(state, &id) {
        (pk::SEL, 1.0, color)
    } else if let Some(elapsed) = flash_t {
        let fade = (1.0 - elapsed / 1.2).clamp(0.0, 1.0);
        let wave = 0.65 + 0.35 * (elapsed * std::f32::consts::TAU * 2.2).cos().abs();
        let pulse = (fade * wave).clamp(0.0, 1.0);
        ([0.98, 0.76, 0.22, 0.08 + 0.20 * pulse], 1.5, [0.98, 0.76, 0.22, 0.35 + 0.65 * pulse])
    } else if state.multi_selected() && state.selected == Some(e) {
        (pk::SEL, 1.0, pk::PINK)
    } else {
        kit::row_fill(state, &id, selected, focused_panel)
    };
    if fill == pk::CLEAR && row_idx % 2 == 1 { fill = pk::ZEBRA; }
    let r = tree.spawn(id.clone(), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, height: Some(ROW_H), gap, pad: Some([4.0, 0.0, 2.0 * gap, 0.0]), corner_radius: 0.0,
        border_width: bw, border_color: bc, fill_color: fill, align_items: Some(Align::Center), flex_shrink: 0.0, clip_children: true, ..Default::default()
    });

    // Unity left-gutter: Scene Visibility (Eye) + Picking Lock
    let gutter_style = UiStyle { width: Some(layout.gutter), height: Some(ROW_H), align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default() };
    if layout.width >= 200.0 || !locked {
        let vis_col = if hidden { pk::PINK } else if hovered_row { pk::MUTED } else { [0.0; 4] };
        let vis = tree.spawn(format!("HierVis_{row_key}"), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, gutter_style);
        if vis_col[3] > 0.01 {
            let i = kit::icon(tree, format!("HierVis_{row_key}::ic"), ic::EYE, 11.0, vis_col);
            tree.add_child(vis, i);
        }
        tree.add_child(r, vis);
    }
    if layout.width >= 200.0 || locked {
        let lock_col = if locked { pk::WARN } else if hovered_row { pk::MUTED } else { [0.0; 4] };
        let lck = tree.spawn(format!("HierLock_{row_key}"), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, gutter_style);
        if lock_col[3] > 0.01 {
            let i = kit::icon(tree, format!("HierLock_{row_key}::ic"), if locked { ic::LOCK } else { ic::LOCK_OPEN }, 11.0, lock_col);
            tree.add_child(lck, i);
        }
        tree.add_child(r, lck);
    }

    // Tree indent + chevron
    let indent_node = if depth > 0 {
        let indent = (depth as f32 * layout.step).min((width - 100.0).max(0.0));
        let ind = kit::fixed(tree, format!("{id}::ind"), indent, ROW_H);
        if let Some(group) = group { group.draw_rails(tree, &id, ind, depth, layout, next_group); }
        tree.get_mut(ind).unwrap().style.clip_children = indent < depth as f32 * layout.step;
        tree.add_child(r, ind);
        Some(ind)
    } else { None };
    if row.has_children {
        let chev = tree.spawn(format!("Fold_Ent_{row_key}"), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            width: Some(layout.chevron), height: Some(ROW_H), align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default()
        });
        let g = if state.collapsed_nodes.contains(&bits) { ic::CHEVRON_RIGHT } else { ic::CHEVRON_DOWN };
        let ci = kit::icon(tree, format!("Fold_Ent_{row_key}::ic"), g, 12.0, pk::TEXT);
        tree.add_child(chev, ci);
        tree.add_child(r, chev);
    } else {
        let pad = kit::fixed(tree, format!("{id}::pad"), layout.chevron, ROW_H);
        tree.add_child(r, pad);
    }

    let hi_sel = selected && focused_panel;
    let active = group.is_some_and(|row| row.active);
    let dim = !active || hidden;
    let cam = app.world.get::<Camera3D>(e);
    let sprite = app.world.get::<me_render::SpriteRenderer>(e);
    let lighten_blue = |c: [f32; 4]| [c[0] + (1.0 - c[0]) * 0.38, c[1] + (1.0 - c[1]) * 0.38, c[2] + (1.0 - c[2]) * 0.38, c[3]];
    let (glyph, color, prefab_lbl, size) = match crate::inspector_panel::prefab::hierarchy_mark(app, e) {
        Some((g, ic_c, lbl_c, sz)) => {
            let ic_c = if dim { [ic_c[0], ic_c[1], ic_c[2], ic_c[3] * 0.5] } else if hi_sel && ic_c == pk::PREFAB_BLUE { lighten_blue(ic_c) } else { ic_c };
            let lbl_c = if dim { pk::MUTED } else if hi_sel { lighten_blue(lbl_c) } else { lbl_c };
            (g, ic_c, Some(lbl_c), sz)
        }
        None => {
            let (glyph, color) = hierarchy_icon(app, e, cam, sprite);
            (glyph, if dim { pk::DIM } else if hi_sel { pk::WHITE } else { color }, None, 13.5)
        }
    };
    let icn = kit::icon(tree, format!("{id}::ic"), glyph, size, color);
    tree.add_child(r, icn);

    if renaming {
        let children = &tree.get(r).unwrap().children;
        let used: f32 = children.iter().filter_map(|&id| tree.get(id)?.style.width).sum();
        let input_width = width - used - gap * children.len() as f32 - 12.0 - 2.0 * gap;
        let inp = crate::name_edit::field(tree, state, crate::name_edit::HIERARCHY, "Name", input_width, UiStyle {
            flex_grow: 1.0, width: Some(0.0), height: Some(19.0), corner_radius: 3.0, border_width: 1.0,
            border_color: pk::PINK, fill_color: pk::INPUT, pad: Some([4.0, 0.0, 4.0, 0.0]), ..Default::default()
        });
        tree.add_child(r, inp);
    } else {
        let lbl_col = prefab_lbl.unwrap_or(if dim { pk::MUTED } else if hi_sel { pk::WHITE } else { pk::TEXT });
        let fallback;
        let name = if let Some(name) = app.world.get::<me_scene::SceneName>(e) { &name.0 } else {
            fallback = hierarchy_search::entity_name(&app.world, e);
            &fallback
        };
        let t = kit::text_grow(tree, format!("{id}::lbl"), name, 12.0, lbl_col, FontKind::Sans);
        tree.add_child(r, t);
        if let Some(field) = crate::asset_db::scene_refs::fields(state, e) {
            let field_width = (width * 0.32).min(130.0);
            let badge = kit::text(tree, format!("{id}::ref"), field, 10.5, pk::HI, FontKind::Sans, Some(field_width));
            tree.add_child(r, badge);
            return r;
        }
        let badges = row_status::strip(tree, &id, gap);
        let world = &app.world;
        if let Some(group) = world.get::<me_scene::CanvasGroup>(e) {
            let (name, colors) = crate::inspector_canvas_group::hierarchy_badge(*group, narrow);
            crate::inspector_canvas_controls::badge(tree, badges, &id, &name, colors);
        }
        crate::localization_ui::hierarchy_badge(tree, badges, &id, world, e, narrow);
        let canvas_badges = crate::inspector_canvas_controls::badges(world, e);
        for &(name, colors) in canvas_badges.iter().filter(|(name, _)| *name == "Mask") { crate::inspector_canvas_controls::badge(tree, badges, &id, name, colors); }
        if world.get::<me_scene::UiMask>(e).is_some() { crate::inspector_2d::inspector_ui_mask::hierarchy_badge(tree, badges, &id, state, app, e, narrow); }
        let controls = canvas_badges.into_iter().filter(|(name, _)| *name != "Mask")
            .chain(crate::inspector_standard_controls::badges(world, e))
            .chain(first_drag_badge).chain(drag_badges)
            .chain(crate::inspector_2d::inspector_sprite_shape_2d::sprites::badge(app, state, e));
        for (name, colors) in controls { crate::inspector_canvas_controls::badge(tree, badges, &id, name, colors); }
        if crate::inspector_font_ui::hierarchy_issue(app, e) { crate::inspector_canvas_controls::badge(tree, badges, &id, "!Font", [0x3E1B20, 0xF04D58, 0xFF9EA5]); }
        if crate::inspector_camera_follow_2d::has_badge(app, e) { crate::inspector_camera_follow_2d::badge(tree, badges); }
        let group_badge = group.is_some_and(GroupRow::has_badge);
        let has_lighting_badge = if !group_badge || width >= 260.0 {
            let lighting = crate::lighting_2d_panel::hierarchy_badges(app, state, e, active);
            crate::lighting_2d_panel::draw_hierarchy_badges(tree, badges, &id, &lighting);
            lighting.iter().any(Option::is_some)
        } else { false };
        crate::inspector_virtual_list::badge(tree, badges, &id, world, e, active, row_template, narrow);
        if !group_badge && !has_lighting_badge {
            let badge = crate::inspector_skinned_3d::badge(app, state, e).or_else(|| crate::canvas_binding_ui::badge(world, e))
                .or_else(|| crate::canvas_nav_ui::badge(app, e).map(|(name, color)| (name.into(), color)));
            let badge = badge.or_else(|| if let Some(sprite) = sprite {
                let layer = match sprite.sorting_layer.as_str() { "Background" => "BG", "Gameplay" => "GP", "Foreground" => "FG", "Overlay2D" => "OV", _ => "DF" };
                Some((format!("{layer}:{}", sprite.order_in_layer), pk::DIM))
            } else if cam.is_some_and(|cam| cam.projection == me_render::CameraProjection::Orthographic) { Some(("2D".into(), pk::DIM)) }
            else { None });
            if let Some((badge, color)) = badge {
                let badge = kit::text(tree, format!("{id}::badge"), &badge, 10.5, color, FontKind::Mono, None);
                tree.add_child(badges, badge);
            }
        }
        if let Some(group) = group { group.draw_badge(tree, badges, &id, state, active, hidden, layout, depth); }
        row_status::fit(tree, r, badges, indent_node, width, &id);
    }
    r
}

fn hierarchy_icon(app: &App, e: Entity, cam: Option<&Camera3D>, sprite: Option<&me_render::SpriteRenderer>) -> (char, [f32; 4]) {
    let world = &app.world;
    if cam.is_some() { (ic::VIDEO, pk::IC_CAMERA) }
    else if let Some(light) = world.get::<me_render::Light2D>(e) {
        let (glyph, mut color) = crate::lighting_2d_actions::light_icon(light.kind);
        if !light.enabled { color[3] = 0.48; }
        (glyph, color)
    } else if let Some(icon) = canvas_icon(app, e) { icon }
    else if sprite.is_some() { (ic::IMAGE, pk::IC_IMAGE) }
    else if world.get::<me_ecs::tilemap::Tilemap>(e).is_some() { (ic::LAYOUT_GRID, pk::IC_IMAGE) }
    else if world.get::<me_vfx::ParticleSystem2D>(e).is_some() { (ic::SPARKLES, pk::IC_IMAGE) }
    else if let Some(group) = world.get::<me_render::SortingGroup>(e) { (ic::LAYERS, if group.enabled { pk::IC_IMAGE } else { pk::MUTED }) }
    else if world.get::<DirectionalLight>(e).is_some() { (ic::SUN, pk::IC_LIGHT) }
    else if world.get::<PointLight>(e).is_some() || world.get::<me_render::SpotLight>(e).is_some() { (ic::LIGHTBULB, pk::IC_LIGHT) }
    else if world.get::<RigidBody3D>(e).is_some() || world.get::<Collider3D>(e).is_some() { (ic::PACKAGE, pk::IC_PHYSICS) }
    else if world.get::<AudioSource>(e).is_some() || world.get::<AudioListener>(e).is_some() { (ic::MUSIC, pk::IC_AUDIO) }
    else if world.get::<TimelinePlayer>(e).is_some() { (ic::ACTIVITY, pk::IC_ANIM) }
    else if let Some(m) = world.get::<MeshRenderer>(e) {
        let g = match m.mesh_id { 0 => ic::BOX, 1 => ic::CIRCLE, 2 => ic::SQUARE, 3 => ic::SHAPES, 4 => ic::DATABASE, 5 => ic::MAXIMIZE_2, _ => ic::HEXAGON };
        (g, pk::IC_MESH)
    } else if world.get::<me_render::ShadowCaster2D>(e).is_some() { (ic::SQUARE, pk::IC_CANVAS) }
    else { (ic::BOX, pk::IC_NODE) }
}

fn canvas_icon(app: &App, entity: Entity) -> Option<(char, [f32; 4])> {
    let world = &app.world;
    Some(if world.get::<me_scene::UiCanvas>(entity).is_some() { (ic::LAYOUT_GRID, pk::IC_CANVAS) }
    else if world.get::<me_scene::UiButton>(entity).is_some() { (ic::MOUSE_POINTER_2, pk::IC_UI_WIDGET) }
    else if world.get::<me_scene::UiText>(entity).is_some() { (ic::FILE_TEXT, pk::IC_UI_WIDGET) }
    else if world.get::<me_scene::UiImage>(entity).is_some() { (ic::IMAGE, pk::IC_UI_WIDGET) }
    else if world.get::<me_scene::RectTransform>(entity).is_some() { (ic::SQUARE, pk::IC_UI_WIDGET) }
    else if world.get::<me_render::SpriteShape2D>(entity).is_some() { (ic::SHAPES, pk::IC_IMAGE) }
    else { return None })
}

pub fn asset_icon(e: &DiskAssetEntry, expanded: bool) -> (char, [f32; 4]) {
    if e.is_dir {
        let tex = e.name.to_ascii_lowercase().contains("textur");
        (if expanded { ic::FOLDER_OPEN } else { ic::FOLDER }, if tex { pk::IC_FOLDER_TEX } else { pk::IC_FOLDER })
    } else if e.name.ends_with(".mscene.ron") || e.ext == "mscene" {
        (ic::FLAME, pk::PINK)
    } else if me_asset::physics_material_2d::is_material_path(&e.path) {
        (ic::SHAPES, pk::IC_PHYSICS)
    } else if e.name.ends_with(".mat.ron") || e.ext == "mat" {
        (ic::CIRCLE, pk::IC_MESH)
    } else if crate::localization_actions::is_table(&e.path) {
        (ic::GLOBE, crate::localization_ui::CYAN)
    } else {
        match e.ext.as_str() {
            "glb" | "gltf" | "fbx" | "obj" => (ic::BOX, pk::IC_MODEL),
            "png" | "jpg" | "jpeg" | "ktx2" | "dds" => (ic::IMAGE, pk::IC_IMAGE),
            "hdr" | "exr" => (ic::SUN, pk::IC_LIGHT),
            "rs" | "js" | "mjs" | "ts" => (ic::FILE_CODE_2, pk::OK),
            "ron" | "json" | "toml" | "md" => (ic::FILE_TEXT, pk::TEXT),
            "ttf" | "otf" | "ttc" | "otc" => ('\u{e197}', pk::IC_FONT),
            _ if me_asset::cooker::audio::AudioSourceKind::from_path(&e.path).is_some() => (ic::MUSIC, pk::IC_AUDIO),
            _ => (ic::FILE, pk::MUTED),
        }
    }
}

/// Split `name.ext` into (`name`, `.ext`) for the dimmed-extension PinK style (`main` `.scene`).
pub fn split_ext(name: &str) -> (&str, &str) {
    if let Some(stem) = name.strip_suffix(".mscene.ron") {
        return (stem, ".mscene");
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

fn build_assets_section(tree: &mut UiTree, state: &EditorState, h: f32) -> UiNodeId {
    let sec = section(tree, "AssetsSection", h);
    let open = !state.fold_assets;
    let hdr = kit::section_header(tree, state, "Fold_Assets", "ASSETS", open, &[("AssetRefreshBtn", ic::REFRESH_CW)]);
    tree.get_mut(hdr).unwrap().style.height = Some(h.min(SECTION_HDR_H));
    tree.add_child(sec, hdr);
    if !open {
        return sec;
    }
    let bar = kit::row(tree, "AssetsToolbar", TOOLBAR_H, 6.0, [8.0, 10.0]);
    let focused = state.focused_input == FocusedInput::AssetSearch;
    let search = kit::search_box(tree, "AssetSearchInput", &state.asset_search, "Search Name", focused, &state.ime_preedit);
    tree.add_child(bar, search);
    let collapse = kit::icon_btn(tree, state, "AssetCollapseAll", ic::COPY_MINUS, 24.0, 14.0, false, pk::TEXT);
    tree.add_child(bar, collapse);
    tree.add_child(sec, bar);

    let mut flat: Vec<(Option<usize>, usize)> = Vec::new();
    let filter = state.asset_search.trim().to_ascii_lowercase();
    if !filter.is_empty() {
        for (i, e) in state.asset_index.iter().enumerate() {
            if e.name.to_ascii_lowercase().contains(&filter) {
                flat.push((Some(i), 0));
            }
        }
    } else {
        flat.push((None, 0));
        if state.expanded_dirs.contains(&state.assets_root) {
            push_dir(state, &state.assets_root, 1, &mut flat, false);
        }
    }

    let body_h = (h - SECTION_HDR_H - TOOLBAR_H).max(0.0);
    let body = kit::grow_col(tree, "AssetsBody", pk::CLEAR);
    let visible = (body_h / ROW_H).ceil() as usize + 1;
    let max_start = flat.len().saturating_sub(((body_h / ROW_H).floor() as usize).max(1));
    set_scroll_max(state, 1, max_start as f32 * ROW_H);
    let start = ((state.assets_scroll / ROW_H).floor() as usize).min(max_start);
    let focused_panel = state.focus_panel == FocusPanel::Assets;
    for &(idx, depth) in flat.iter().skip(start).take(visible) {
        let row = match idx {
            None => kit::tree_row(tree, state, TreeRowSpec {
                id: "AssetDir_Root".into(), depth: 0,
                expanded: Some(state.expanded_dirs.contains(&state.assets_root)),
                fold_id: "AssetFold_Root".into(), icon: ic::DATABASE, icon_color: pk::IC_DB,
                label: "assets", label_color: pk::TEXT, suffix: None, badge: None,
                selected: state.selected_asset.is_none() && state.current_dir == state.assets_root && state.project_favorite.is_none(),
                focused_panel,
            }),
            Some(i) => {
                let e = &state.asset_index[i];
                let expanded = e.is_dir && state.expanded_dirs.contains(&e.path);
                let has_kids = e.is_dir && state.asset_children.get(&e.path).is_some_and(|k| !k.is_empty());
                let (glyph, color) = asset_icon(e, expanded);
                let (stem, ext) = if e.is_dir { (e.name.as_str(), "") } else { split_ext(&e.name) };
                let selected = match &state.selected_asset {
                    Some(p) => *p == e.path,
                    None => e.is_dir && state.current_dir == e.path && state.project_favorite.is_none(),
                };
                kit::tree_row(tree, state, TreeRowSpec {
                    id: format!("AssetRow_{i}"), depth, expanded: has_kids.then_some(expanded),
                    fold_id: format!("AssetFold_{i}"), icon: glyph, icon_color: color,
                    label: stem, label_color: pk::TEXT, suffix: (!ext.is_empty()).then_some(ext),
                    badge: None, selected, focused_panel,
                })
            }
        };
        tree.add_child(body, row);
    }
    tree.add_child(sec, body);
    sec
}

/// Publish a panel's max scroll offset (0 hierarchy, 1 assets, 2 project, 3 inspector).
pub fn set_scroll_max(state: &EditorState, slot: usize, v: f32) {
    let mut m = state.scroll_max.get();
    m[slot] = v.max(0.0);
    state.scroll_max.set(m);
}

/// DFS helper shared by the sidebar tree and the Project folder pane (`dirs_only`).
pub fn push_dir(state: &EditorState, dir: &Path, depth: usize, out: &mut Vec<(Option<usize>, usize)>, dirs_only: bool) {
    let Some(kids) = state.asset_children.get(dir) else { return };
    for &i in kids {
        let e = &state.asset_index[i];
        if dirs_only && !e.is_dir {
            continue;
        }
        out.push((Some(i), depth));
        if e.is_dir && state.expanded_dirs.contains(&e.path) {
            push_dir(state, &e.path, depth + 1, out, dirs_only);
        }
        if out.len() > 50_000 {
            return;
        }
    }
}
