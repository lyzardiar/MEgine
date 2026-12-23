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
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_physics::{Collider3D, RigidBody3D};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::collections::HashMap;
use std::path::Path;

const SECTION_HDR_H: f32 = 24.0;
const TOOLBAR_H: f32 = 30.0;
/// Sentinel key for the scene root row in `collapsed_nodes` / `hier_drop_target`.
pub const SCENE_ROOT_KEY: u64 = u64::MAX;

pub fn build_hierarchy_pane(tree: &mut UiTree, app: &mut App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let side = tree.spawn(
        "GameSidebar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 0.0,
            corner_radius: 0.0,
            fill_color: pk::SIDE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    if !state.show_sidebar_assets {
        let hier = build_hierarchy_section(tree, app, state, w, h, false);
        tree.add_child(side, hier);
        return side;
    }

    let avail = h;
    let (hier_h, assets_h) = match (state.fold_hierarchy, state.fold_assets) {
        (true, true) => (SECTION_HDR_H, SECTION_HDR_H),
        (true, false) => (SECTION_HDR_H, (avail - SECTION_HDR_H - 3.0).max(SECTION_HDR_H)),
        (false, true) => ((avail - SECTION_HDR_H - 3.0).max(SECTION_HDR_H), SECTION_HDR_H),
        (false, false) => {
            let hh = ((avail - 3.0) * state.left_split_ratio.clamp(0.2, 0.8)).round();
            (hh, (avail - 3.0 - hh).max(SECTION_HDR_H))
        }
    };

    let hier = build_hierarchy_section(tree, app, state, w, hier_h, true);
    tree.add_child(side, hier);
    let sp = h_splitter(tree, "Splitter_LeftV", pk::SIDE);
    tree.add_child(side, sp);
    let assets = build_assets_section(tree, state, assets_h);
    tree.add_child(side, assets);
    side
}

fn section(tree: &mut UiTree, name: &str, h: f32) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, height: Some(h.max(SECTION_HDR_H)), gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    )
}

struct HierNode {
    name: String,
    icon: char,
    color: [f32; 4],
    active: bool,
    prefab: Option<(char, [f32; 4], [f32; 4], f32)>,
    type_tags: String,
    image_mask: bool,
    rect_mask: bool,
    badge: Option<(String, [f32; 4])>,
    camera_follow_badge: bool,
    font_issue: bool,
    lighting_badges: crate::lighting_2d_panel::Badges,
    group_badge: Option<(String, [u32; 3])>,
    row_template: bool,
    controls: Vec<(&'static str, [u32; 3])>,
    children: Vec<Entity>,
}

fn build_hierarchy_section(tree: &mut UiTree, app: &mut App, state: &EditorState, w: f32, h: f32, show_fold_hdr: bool) -> UiNodeId {
    let sec = section(tree, "HierarchySection", h);
    let open = !show_fold_hdr || !state.fold_hierarchy;
    if show_fold_hdr {
        let hdr = kit::section_header(tree, state, "Fold_Hierarchy", "HIERARCHY", open, &[]);
        tree.add_child(sec, hdr);
    }
    if !open {
        return sec;
    }
    let hdr_h = if show_fold_hdr { SECTION_HDR_H } else { 0.0 };

    let bar = kit::row(tree, "HierarchyToolbar", TOOLBAR_H, 6.0, [8.0, 10.0]);
    let add = kit::icon_btn(tree, state, "Hier_Create", ic::PLUS, 24.0, 16.0, state.open_menu == crate::state::OpenMenu::Create, pk::TEXT);
    tree.add_child(bar, add);
    let focused = state.focused_input == FocusedInput::HierarchySearch;
    let search = kit::search_box(tree, "HierarchySearchInput", &state.hierarchy_search, "Search or t:SortingGroup", focused, &state.ime_preedit);
    tree.add_child(bar, search);
    let collapse = kit::icon_btn(tree, state, "HierCollapseAll", ic::COPY_MINUS, 24.0, 14.0, false, pk::TEXT);
    tree.add_child(bar, collapse);
    tree.add_child(sec, bar);

    // Gather nodes + real parent/child links + component types.
    let mut nodes: HashMap<Entity, HierNode> = HashMap::new();
    let mut parent_of: Vec<(Entity, Entity)> = Vec::new();
    let mut roots: Vec<Entity> = Vec::new();
    let entities: Vec<Entity> = app
        .world
        .query_filtered::<Entity, (me_ecs::Or<(me_ecs::With<LocalTransform>, me_ecs::With<me_ecs::tilemap::Tilemap>)>, me_ecs::Without<me_scene::TransientSceneEntity>)>()
        .iter(&app.world)
        .collect();
    let groups = GroupRows::collect(app, state, entities.iter().copied());
    let layout = RowLayout::new(w);
    let row_templates = crate::inspector_virtual_list::templates(&app.world);
    for e in entities {
        let name = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
        let active = EditorState::is_entity_active(app, e);
        let cam = app.world.get::<Camera3D>(e);
        let sun = app.world.get::<DirectionalLight>(e).is_some();
        let pt = app.world.get::<PointLight>(e).is_some();
        let mesh = app.world.get::<MeshRenderer>(e);
        let phys = app.world.get::<RigidBody3D>(e).is_some() || app.world.get::<Collider3D>(e).is_some();
        let audio = app.world.get::<AudioSource>(e).is_some() || app.world.get::<AudioListener>(e).is_some();
        let anim = app.world.get::<TimelinePlayer>(e).is_some();
        let group = app.world.get::<me_render::SortingGroup>(e);
        let sprite = app.world.get::<me_render::SpriteRenderer>(e);
        let tilemap = app.world.get::<me_ecs::tilemap::Tilemap>(e).is_some();
        let particle = app.world.get::<me_vfx::ParticleSystem2D>(e).is_some();
        let (icon, color, type_tags) = if cam.is_some_and(|cam| cam.projection == me_render::CameraProjection::Orthographic) {
            (ic::VIDEO, pk::IC_CAMERA, "camera camera2d")
        } else if cam.is_some() {
            (ic::VIDEO, pk::IC_CAMERA, "camera")
        } else if let Some(light) = app.world.get::<me_render::Light2D>(e) {
            let (glyph, mut color) = crate::lighting_2d_actions::light_icon(light.kind);
            if !light.enabled { color[3] = 0.48; }
            (glyph, color, "light light2d")
        } else if let Some(icon) = canvas_icon(app, e) {
            icon
        } else if sprite.is_some() {
            (ic::IMAGE, pk::IC_IMAGE, "sprite renderer")
        } else if tilemap {
            (ic::LAYOUT_GRID, pk::IC_IMAGE, "tilemap renderer")
        } else if particle {
            (ic::SPARKLES, pk::IC_IMAGE, "particle renderer")
        } else if let Some(group) = group {
            (ic::LAYERS, if group.enabled { pk::IC_IMAGE } else { pk::MUTED }, "sortinggroup group2d")
        } else if sun {
            (ic::SUN, pk::IC_LIGHT, "light directional")
        } else if pt {
            (ic::LIGHTBULB, pk::IC_LIGHT, "light point")
        } else if phys {
            (ic::PACKAGE, pk::IC_PHYSICS, "physics rigidbody collider mesh")
        } else if audio {
            (ic::MUSIC, pk::IC_AUDIO, "audio")
        } else if anim {
            (ic::ACTIVITY, pk::IC_ANIM, "timeline animation")
        } else if let Some(m) = mesh {
            let g = match m.mesh_id {
                0 => ic::BOX,
                1 => ic::CIRCLE,
                2 => ic::SQUARE,
                3 => ic::SHAPES,
                4 => ic::DATABASE,
                5 => ic::MAXIMIZE_2,
                _ => ic::HEXAGON,
            };
            (g, pk::IC_MESH, "mesh renderer")
        } else if app.world.get::<me_render::ShadowCaster2D>(e).is_some() {
            (ic::SQUARE, pk::IC_CANVAS, "shadow caster2d")
        } else {
            (ic::BOX, pk::IC_NODE, "empty")
        };
        let badge = crate::inspector_skinned_3d::badge(app, state, e).or_else(|| crate::canvas_binding_ui::badge(&app.world, e))
            .or_else(|| crate::canvas_nav_ui::badge(app, e).map(|(name, color)| (name.into(), color)));
        let badge = badge.or_else(|| if let Some(sprite) = sprite {
            let layer = match sprite.sorting_layer.as_str() { "Background" => "BG", "Gameplay" => "GP", "Foreground" => "FG", "Overlay2D" => "OV", _ => "DF" };
            Some((format!("{layer}:{}", sprite.order_in_layer), pk::DIM))
        } else if type_tags == "camera camera2d" { Some(("2D".into(), pk::DIM)) }
        else { None });
        let type_tags = if group.is_some() { format!("{type_tags} sortinggroup group2d") } else { type_tags.into() };
        let lighting_badges = crate::lighting_2d_panel::hierarchy_badges(app, state, e, active);
        let group_badge = app.world.get::<me_scene::CanvasGroup>(e).map(|group| crate::inspector_canvas_group::hierarchy_badge(*group, w < 220.0));
        let row_template = row_templates.contains(&e);
        nodes.insert(e, HierNode { name, icon, color, active, prefab: crate::inspector_panel::prefab::hierarchy_mark(app, e), type_tags, image_mask: app.world.get::<me_scene::UiMask>(e).is_some(), rect_mask: app.world.get::<me_scene::RectMask2D>(e).is_some(), badge, lighting_badges, camera_follow_badge: crate::inspector_camera_follow_2d::has_badge(app, e), group_badge, row_template, font_issue: crate::inspector_font_ui::hierarchy_issue(app, e), controls: crate::inspector_canvas_controls::badges(&app.world, e).into_iter().chain(crate::inspector_standard_controls::badges(&app.world, e)).chain(crate::inspector_drag_drop::badges(&app.world, e)).chain(crate::inspector_2d::inspector_sprite_shape_2d::sprites::badge(app, state, e)).collect(), children: Vec::new() });
        match app.world.get::<ParentEntity>(e) {
            Some(p) => parent_of.push((e, p.0)),
            None => roots.push(e),
        }
    }
    for (child, parent) in parent_of {
        if nodes.contains_key(&parent) {
            nodes.get_mut(&parent).unwrap().children.push(child);
        } else {
            roots.push(child);
        }
    }
    roots.sort_by_key(|&e| crate::canvas_ops::order_key(&app.world, e));
    for n in nodes.values_mut() {
        n.children.sort_by_key(|&e| crate::canvas_ops::order_key(&app.world, e));
    }

    // Flatten (scene root + DFS of expanded nodes, or Unity `t:` + name search).
    struct Flat { e: Option<Entity>, depth: usize }
    let mut flat: Vec<Flat> = Vec::new();
    let raw_filter = state.hierarchy_search.trim().to_ascii_lowercase();
    if !raw_filter.is_empty() {
        let (type_q, name_q) = parse_unity_search(&raw_filter);
        let mut hits: Vec<Entity> = nodes
            .iter()
            .filter(|(entity, n)| {
                let type_ok = match type_q.as_str() { "loc" | "missingloc" => crate::localization_ui::badge_state(&app.world, **entity).is_some_and(|status| type_q == "loc" || status != 0), "uimask" => n.image_mask, "mask" => n.image_mask || n.rect_mask, _ => type_q.is_empty() || n.type_tags.contains(&type_q) };
                let name_ok = name_q.is_empty() || n.name.to_ascii_lowercase().contains(&name_q);
                type_ok && name_ok
            })
            .map(|(e, _)| *e)
            .collect();
        hits.sort_by_key(|e| e.index());
        flat.extend(hits.into_iter().map(|e| Flat { e: Some(e), depth: 0 }));
    } else {
        flat.push(Flat { e: None, depth: 0 });
        if !state.collapsed_nodes.contains(&SCENE_ROOT_KEY) {
            let mut stack: Vec<(Entity, usize)> = roots.iter().rev().map(|e| (*e, 1)).collect();
            while let Some((e, d)) = stack.pop() {
                flat.push(Flat { e: Some(e), depth: d });
                if !state.collapsed_nodes.contains(&e.to_bits())
                    && let Some(n) = nodes.get(&e)
                {
                    for c in n.children.iter().rev() {
                        stack.push((*c, d + 1));
                    }
                }
            }
        }
    }

    // Publish visible entity order for Up/Down keyboard navigation.
    {
        let mut ord = state.visible_hier_order.borrow_mut();
        ord.clear();
        ord.extend(flat.iter().filter_map(|f| f.e));
    }

    let body_h = (h - hdr_h - TOOLBAR_H).max(0.0);
    let body = kit::grow_col(tree, "HierarchyBody", pk::CLEAR);
    if let Some(color) = crate::state::audio::overlay::drop_color(state, "HierarchyBody") {
        tree.set_style(body, UiStyle { border_width: 1.0, border_color: color, ..tree.get(body).unwrap().style });
    }
    let visible = (body_h / ROW_H).ceil() as usize + 1;
    let max_start = flat.len().saturating_sub((body_h / ROW_H).floor() as usize);
    set_scroll_max(state, 0, max_start as f32 * ROW_H);
    if let Some(index) = state.script_ui.reveal_hierarchy.take().and_then(|entity| flat.iter().position(|row| row.e == Some(entity))) {
        state.script_ui.hierarchy_scroll.set(Some(index.min(max_start) as f32 * ROW_H));
    }
    let start = ((state.script_ui.hierarchy_scroll.get().unwrap_or(state.hier_scroll) / ROW_H).floor() as usize).min(max_start);
    let focused_panel = state.focus_panel == FocusPanel::Hierarchy;
    let dirty = if state.scene_dirty { "*" } else { "" };
    let scene_label = format!("{}{dirty}", state.active_scene_name.trim_end_matches(".ron").trim_end_matches(".mscene"));
    let count_badge = nodes.len().to_string();

    for (index, f) in flat.iter().enumerate().skip(start).take(visible) {
        let row = match f.e {
            None => kit::tree_row(
                tree,
                state,
                TreeRowSpec {
                    id: "HierSceneRoot".into(),
                    depth: 0,
                    expanded: Some(!state.collapsed_nodes.contains(&SCENE_ROOT_KEY)),
                    fold_id: "Fold_SceneRoot".into(),
                    icon: ic::FLAME,
                    icon_color: pk::PINK,
                    label: &scene_label,
                    label_color: pk::HI,
                    suffix: None,
                    badge: Some((&count_badge, pk::MUTED)),
                    selected: state.hier_drop_target == Some(SCENE_ROOT_KEY),
                    focused_panel: true,
                },
            ),
            Some(e) => {
                let Some(n) = nodes.get(&e) else { continue };
                let next = flat.get(index + 1).and_then(|row| row.e).and_then(|e| groups.row(e));
                build_entity_row(tree, state, e, n, f.depth, focused_panel, app, layout, groups.row(e), next)
            }
        };
        tree.add_child(body, row);
    }
    if nodes.is_empty() && raw_filter.is_empty() {
        let empty = build_empty_hierarchy(tree, state, w);
        tree.add_child(body, empty);
    }
    tree.add_child(sec, body);
    sec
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

fn parse_unity_search(q: &str) -> (String, String) {
    let mut ty = String::new();
    let mut name_parts = Vec::new();
    for tok in q.split_whitespace() {
        if let Some(rest) = tok.strip_prefix("t:") {
            ty = rest.to_owned();
        } else {
            name_parts.push(tok);
        }
    }
    (ty, name_parts.join(" "))
}

fn build_entity_row(
    tree: &mut UiTree,
    state: &EditorState,
    e: Entity,
    n: &HierNode,
    depth: usize,
    focused_panel: bool,
    app: &App,
    layout: RowLayout,
    group: Option<&GroupRow>,
    next_group: Option<&GroupRow>,
) -> UiNodeId {
    let width = layout.width;
    let narrow = width < 220.0;
    let bits = e.to_bits();
    let id = format!("EntityRow_{bits}");
    let hidden = state.hidden_entities.contains(&bits);
    let locked = state.locked_entities.contains(&bits);
    let selected = state.selected_entities().contains(&e);
    let renaming = state.focused_input == FocusedInput::HierarchyRename && state.rename_entity == Some(e);
    let hovered_row = state.hovered == id || state.hovered == format!("HierVis_{bits}") || state.hovered == format!("HierLock_{bits}");
    let has_drag_badge = !renaming && n.controls.iter().any(|(name, _)| matches!(*name, "DRAG" | "DROP"));
    let gap = if narrow && has_drag_badge { 2.0 } else { layout.gap };

    let (fill, bw, bc) = if let Some(color) = crate::state::audio::overlay::drop_color(state, &id) {
        (pk::SEL, 1.0, color)
    } else {
        if state.script_ui.hierarchy_flash.is_some_and(|(entity, time)| entity == e && time.elapsed().as_secs_f32() < 1.2) { (pk::SEL, 1.5, pk::PINK) }
        else { kit::row_fill(state, &id, selected, focused_panel) }
    };
    let r = tree.spawn(
        id.clone(),
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            height: Some(ROW_H),
            gap,
            pad: Some([4.0, 0.0, 2.0 * gap, 0.0]),
            corner_radius: 0.0,
            border_width: bw,
            border_color: bc,
            fill_color: fill,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            clip_children: true,
            ..Default::default()
        },
    );

    // Unity left-gutter: Scene Visibility (Eye) + Picking Lock
    if layout.width >= 200.0 || !locked {
        let vis_col = if hidden { pk::PINK } else if hovered_row { pk::MUTED } else { [0.0; 4] };
        let vis = tree.spawn(
            format!("HierVis_{bits}"),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle { width: Some(layout.gutter), height: Some(ROW_H), align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default() },
        );
        if vis_col[3] > 0.01 {
            let i = kit::icon(tree, format!("HierVis_{bits}::ic"), ic::EYE, 11.0, vis_col);
            tree.add_child(vis, i);
        }
        tree.add_child(r, vis);
    }

    if layout.width >= 200.0 || locked {
        let lock_col = if locked { pk::WARN } else if hovered_row { pk::MUTED } else { [0.0; 4] };
        let lck = tree.spawn(
            format!("HierLock_{bits}"),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle { width: Some(layout.gutter), height: Some(ROW_H), align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default() },
        );
        if lock_col[3] > 0.01 {
            let i = kit::icon(tree, format!("HierLock_{bits}::ic"), if locked { ic::LOCK } else { ic::LOCK_OPEN }, 11.0, lock_col);
            tree.add_child(lck, i);
        }
        tree.add_child(r, lck);
    }

    // Tree indent + chevron
    if depth > 0 {
        let mut indent = depth as f32 * layout.step;
        let list_width = crate::inspector_virtual_list::badge_width(&app.world, e, n.row_template, narrow);
        if n.image_mask || list_width > 0.0 || has_drag_badge {
            let badge_width = |name: &str| crate::inspector_canvas_controls::badge_width(name) + gap;
            let group = n.group_badge.as_ref().map_or(0.0, |(name, _)| badge_width(name));
            let controls: f32 = n.controls.iter().map(|(name, _)| badge_width(name)).sum();
            let mask = if n.image_mask { if narrow { 26.0 } else { 80.0 } } else { 0.0 };
            let row_budget = 112.0 - (4.0 - gap) * 7.0;
            indent = indent.min((width - row_budget - group - controls - mask - list_width).max(0.0));
        }
        let ind = kit::fixed(tree, format!("{id}::ind"), indent, ROW_H);
        if let Some(group) = group { group.draw_rails(tree, &id, ind, depth, layout, next_group); }
        tree.add_child(r, ind);
    }
    if !n.children.is_empty() {
        let open = !state.collapsed_nodes.contains(&bits);
        let chev = tree.spawn(
            format!("Fold_Ent_{bits}"),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle { width: Some(layout.chevron), height: Some(ROW_H), align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default() },
        );
        let g = if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT };
        let ci = kit::icon(tree, format!("Fold_Ent_{bits}::ic"), g, 12.0, pk::TEXT);
        tree.add_child(chev, ci);
        tree.add_child(r, chev);
    } else {
        let pad = kit::fixed(tree, format!("{id}::pad"), layout.chevron, ROW_H);
        tree.add_child(r, pad);
    }

    let ic_col = if !n.active || hidden { pk::DIM } else { n.color };
    let (glyph, color, _, size) = n.prefab.unwrap_or((n.icon, ic_col, pk::TEXT, 13.5));
    let icn = kit::icon(tree, format!("{id}::ic"), glyph, size, color);
    tree.add_child(r, icn);

    if renaming {
        let inp = tree.spawn(
            "HierRenameInput",
            WidgetKind::TextInput {
                value: state.rename_draft.clone(),
                placeholder: "Name".into(),
                focused: true,
                ime_preedit: state.ime_preedit.clone(),
            },
            UiStyle {
                flex_grow: 1.0,
                width: Some(0.0),
                height: Some(19.0),
                corner_radius: 3.0,
                border_width: 1.0,
                border_color: pk::PINK,
                fill_color: pk::INPUT,
                text_color: pk::WHITE,
                text_align: TextAlign::Left,
                font_size: 12.5,
                pad: Some([4.0, 0.0, 4.0, 0.0]),
                ..Default::default()
            },
        );
        tree.add_child(r, inp);
    } else {
        let lbl_col = if let Some((_, _, color, _)) = n.prefab {
            color
        } else if !n.active || hidden {
            pk::MUTED
        } else if selected && focused_panel {
            pk::WHITE
        } else {
            pk::TEXT
        };
        let t = kit::text_grow(tree, format!("{id}::lbl"), &n.name, 12.5, lbl_col, FontKind::Sans);
        tree.add_child(r, t);
        if let Some((name, colors)) = &n.group_badge { crate::inspector_canvas_controls::badge(tree, r, &id, name, *colors); }
        crate::localization_ui::hierarchy_badge(tree, r, &id, &app.world, e, narrow);
        for &(name, colors) in n.controls.iter().filter(|(name, _)| *name == "Mask") { crate::inspector_canvas_controls::badge(tree, r, &id, name, colors); }
        if n.image_mask { crate::inspector_2d::inspector_ui_mask::hierarchy_badge(tree, r, &id, state, app, e, narrow); }
        for &(name, colors) in n.controls.iter().filter(|(name, _)| *name != "Mask") { crate::inspector_canvas_controls::badge(tree, r, &id, name, colors); }
        if n.font_issue { crate::inspector_canvas_controls::badge(tree, r, &id, "!Font", [0x3E1B20, 0xF04D58, 0xFF9EA5]); }
        if n.camera_follow_badge { crate::inspector_camera_follow_2d::badge(tree, r); }
        let group_badge = group.is_some_and(GroupRow::has_badge);
        if !group_badge || layout.width >= 260.0 { crate::lighting_2d_panel::draw_hierarchy_badges(tree, r, &id, &n.lighting_badges); }
        crate::inspector_virtual_list::badge(tree, r, &id, &app.world, e, n.active, n.row_template, narrow);
        if !group_badge && n.lighting_badges.iter().all(Option::is_none) && let Some((badge, color)) = &n.badge {
            let badge = kit::text(tree, format!("{id}::badge"), badge, 10.5, *color, FontKind::Mono, None);
            tree.add_child(r, badge);
        }
        if let Some(group) = group { group.draw_badge(tree, r, &id, state, n.active, hidden, layout, depth); }
    }
    r
}

fn canvas_icon(app: &App, entity: Entity) -> Option<(char, [f32; 4], &'static str)> {
    let world = &app.world;
    Some(if world.get::<me_scene::UiCanvas>(entity).is_some() { (ic::LAYOUT_GRID, pk::IC_CANVAS, "ui canvas") }
    else if world.get::<me_scene::UiButton>(entity).is_some() { (ic::MOUSE_POINTER_2, pk::PINK, "ui button image") }
    else if world.get::<me_scene::UiText>(entity).is_some() { (ic::FILE_TEXT, pk::IC_UI_WIDGET, "ui text") }
    else if world.get::<me_scene::UiImage>(entity).is_some() { (ic::IMAGE, pk::IC_UI_WIDGET, "ui image") }
    else if world.get::<me_scene::RectTransform>(entity).is_some() { (ic::SQUARE, pk::IC_UI_WIDGET, "ui rect") }
    else if world.get::<me_render::SpriteShape2D>(entity).is_some() { (ic::SHAPES, pk::IC_IMAGE, "shape spriteshape2d") } else if world.get::<me_render::SpriteRenderer>(entity).is_some() { (ic::IMAGE, pk::IC_IMAGE, "sprite") }
    else { return None })
}

pub fn asset_icon(e: &DiskAssetEntry, expanded: bool) -> (char, [f32; 4]) {
    if e.is_dir {
        let tex = e.name.to_ascii_lowercase().contains("textur");
        (if expanded { ic::FOLDER_OPEN } else { ic::FOLDER }, if tex { pk::IC_FOLDER_TEX } else { pk::IC_FOLDER })
    } else if e.name.ends_with(".mscene.ron") || e.ext == "mscene" {
        (ic::FLAME, pk::PINK)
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
            "wav" | "ogg" => (ic::MUSIC, pk::IC_AUDIO),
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
    let max_start = flat.len().saturating_sub((body_h / ROW_H).floor() as usize);
    set_scroll_max(state, 1, max_start as f32 * ROW_H);
    let start = ((state.assets_scroll / ROW_H).floor() as usize).min(max_start);
    let focused_panel = state.focus_panel == FocusPanel::Assets;
    for &(idx, depth) in flat.iter().skip(start).take(visible) {
        let row = match idx {
            None => kit::tree_row(
                tree,
                state,
                TreeRowSpec {
                    id: "AssetDir_Root".into(),
                    depth: 0,
                    expanded: Some(state.expanded_dirs.contains(&state.assets_root)),
                    fold_id: "AssetFold_Root".into(),
                    icon: ic::DATABASE,
                    icon_color: pk::IC_DB,
                    label: "assets",
                    label_color: pk::TEXT,
                    suffix: None,
                    badge: None,
                    selected: state.selected_asset.is_none() && state.current_dir == state.assets_root && state.project_favorite.is_none(),
                    focused_panel,
                },
            ),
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
                kit::tree_row(
                    tree,
                    state,
                    TreeRowSpec {
                        id: format!("AssetRow_{i}"),
                        depth,
                        expanded: has_kids.then_some(expanded),
                        fold_id: format!("AssetFold_{i}"),
                        icon: glyph,
                        icon_color: color,
                        label: stem,
                        label_color: pk::TEXT,
                        suffix: (!ext.is_empty()).then_some(ext),
                        badge: None,
                        selected,
                        focused_panel,
                    },
                )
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
