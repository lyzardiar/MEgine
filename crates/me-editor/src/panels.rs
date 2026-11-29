//! PinK GAME SIDEBAR: `HIERARCHY` (real `ParentEntity` tree, virtualized) + `ASSETS` (asset-DB tree).

use crate::kit::{self, TreeRowSpec, ROW_H};
use crate::state::{DiskAssetEntry, EditorState, FocusPanel, FocusedInput};
use crate::theme_ext::pk;
use crate::workspace::h_splitter;
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::collections::HashMap;
use std::path::Path;

pub const SIDEBAR_HEADER_H: f32 = 36.0;
const SECTION_HDR_H: f32 = 24.0;
const TOOLBAR_H: f32 = 30.0;
/// Sentinel key for the scene root row in `collapsed_nodes`.
pub const SCENE_ROOT_KEY: u64 = u64::MAX;

pub fn build_sidebar(tree: &mut UiTree, app: &mut App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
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
        let hdr = kit::row(tree, "SidebarHeader", SIDEBAR_HEADER_H, 0.0, [14.0, 10.0]);
        let t = kit::text_grow(tree, "SidebarHeader::lbl", "HIERARCHY", 11.0, pk::HI, FontKind::SansSemibold);
        tree.add_child(hdr, t);
        tree.add_child(side, hdr);
        let hier = build_hierarchy_section(tree, app, state, h - SIDEBAR_HEADER_H, false);
        tree.add_child(side, hier);
        return side;
    }

    let hdr = kit::row(tree, "SidebarHeader", SIDEBAR_HEADER_H, 0.0, [14.0, 10.0]);
    let t = kit::text_grow(tree, "SidebarHeader::lbl", "HIERARCHY & ASSETS", 11.0, pk::TEXT, FontKind::SansSemibold);
    tree.add_child(hdr, t);
    tree.add_child(side, hdr);

    let avail = h - SIDEBAR_HEADER_H;
    let (hier_h, assets_h) = match (state.fold_hierarchy, state.fold_assets) {
        (true, true) => (SECTION_HDR_H, SECTION_HDR_H),
        (true, false) => (SECTION_HDR_H, avail - SECTION_HDR_H - 3.0),
        (false, true) => (avail - SECTION_HDR_H - 3.0, SECTION_HDR_H),
        (false, false) => {
            let hh = ((avail - 3.0) * state.left_split_ratio.clamp(0.2, 0.8)).round();
            (hh, avail - 3.0 - hh)
        }
    };

    let hier = build_hierarchy_section(tree, app, state, hier_h, true);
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
    children: Vec<Entity>,
}

fn build_hierarchy_section(tree: &mut UiTree, app: &mut App, state: &EditorState, h: f32, show_fold_hdr: bool) -> UiNodeId {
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
    let search = kit::search_box(tree, "HierarchySearchInput", &state.hierarchy_search, "Search Name", focused, &state.ime_preedit);
    tree.add_child(bar, search);
    let collapse = kit::icon_btn(tree, state, "HierCollapseAll", ic::COPY_MINUS, 24.0, 14.0, false, pk::TEXT);
    tree.add_child(bar, collapse);
    tree.add_child(sec, bar);

    // Gather nodes + real parent/child links.
    let mut nodes: HashMap<Entity, HierNode> = HashMap::new();
    let mut parent_of: Vec<(Entity, Entity)> = Vec::new();
    let mut roots: Vec<Entity> = Vec::new();
    let mut q = app.world.query_filtered::<(
        Entity,
        &SceneName,
        Option<&ParentEntity>,
        Option<&Camera3D>,
        Option<&DirectionalLight>,
        Option<&PointLight>,
        Option<&MeshRenderer>,
    ), me_ecs::With<LocalTransform>>();
    for (e, name, parent, cam, sun, pt, mesh) in q.iter(&app.world) {
        let (icon, color) = if cam.is_some() {
            (ic::VIDEO, pk::IC_CAMERA)
        } else if sun.is_some() {
            (ic::SUN, pk::IC_LIGHT)
        } else if pt.is_some() {
            (ic::LIGHTBULB, pk::IC_LIGHT)
        } else if let Some(m) = mesh {
            let g = match m.mesh_id {
                0 => ic::BOX,
                1 => ic::CIRCLE,
                2 => ic::SQUARE,
                _ => ic::HEXAGON,
            };
            (g, pk::IC_MESH)
        } else {
            (ic::BOX, pk::IC_NODE)
        };
        nodes.insert(e, HierNode { name: name.0.clone(), icon, color, children: Vec::new() });
        match parent {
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
    let order = |v: &mut Vec<Entity>| v.sort_by_key(|e| e.index());
    order(&mut roots);
    for n in nodes.values_mut() {
        n.children.sort_by_key(|e| e.index());
    }

    // Flatten (scene root + DFS of expanded nodes, or flat search results).
    struct Flat {
        e: Option<Entity>,
        depth: usize,
    }
    let mut flat: Vec<Flat> = Vec::new();
    let filter = state.hierarchy_search.trim().to_ascii_lowercase();
    if !filter.is_empty() {
        let mut hits: Vec<Entity> = nodes.iter().filter(|(_, n)| n.name.to_ascii_lowercase().contains(&filter)).map(|(e, _)| *e).collect();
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

    let body_h = (h - hdr_h - TOOLBAR_H).max(0.0);
    let body = kit::grow_col(tree, "HierarchyBody", pk::CLEAR);
    let visible = (body_h / ROW_H).ceil() as usize + 1;
    let max_start = flat.len().saturating_sub((body_h / ROW_H).floor() as usize);
    set_scroll_max(state, 0, max_start as f32 * ROW_H);
    let start = ((state.hier_scroll / ROW_H).floor() as usize).min(max_start);
    let focused_panel = state.focus_panel == FocusPanel::Hierarchy;
    let scene_label = state.active_scene_name.trim_end_matches(".ron").trim_end_matches(".mscene").to_owned();
    for f in flat.iter().skip(start).take(visible) {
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
                    label_color: pk::TEXT,
                    suffix: None,
                    badge: None,
                    selected: false,
                    focused_panel,
                },
            ),
            Some(e) => {
                let Some(n) = nodes.get(&e) else { continue };
                let has_kids = !n.children.is_empty();
                kit::tree_row(
                    tree,
                    state,
                    TreeRowSpec {
                        id: format!("EntityRow_{}", e.to_bits()),
                        depth: f.depth,
                        expanded: has_kids.then(|| !state.collapsed_nodes.contains(&e.to_bits())),
                        fold_id: format!("Fold_Ent_{}", e.to_bits()),
                        icon: n.icon,
                        icon_color: n.color,
                        label: &n.name,
                        label_color: pk::TEXT,
                        suffix: None,
                        badge: None,
                        selected: state.selected == Some(e),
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

pub fn asset_icon(e: &DiskAssetEntry, expanded: bool) -> (char, [f32; 4]) {
    if e.is_dir {
        let tex = e.name.to_ascii_lowercase().contains("textur");
        (if expanded { ic::FOLDER_OPEN } else { ic::FOLDER }, if tex { pk::IC_FOLDER_TEX } else { pk::IC_FOLDER })
    } else if e.name.ends_with(".mscene.ron") || e.ext == "mscene" {
        (ic::FLAME, pk::PINK)
    } else {
        match e.ext.as_str() {
            "glb" | "gltf" | "fbx" | "obj" => (ic::BOX, pk::IC_MODEL),
            "png" | "jpg" | "jpeg" | "ktx2" | "dds" => (ic::IMAGE, pk::IC_IMAGE),
            "hdr" | "exr" => (ic::SUN, pk::IC_LIGHT),
            "rs" | "js" | "ts" => (ic::FILE_CODE_2, pk::OK),
            "ron" | "json" | "toml" | "md" => (ic::FILE_TEXT, pk::TEXT),
            "wav" | "ogg" | "mp3" => (ic::MUSIC, pk::WARN),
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

    // Flatten: root + DFS over expanded dirs (or flat search hits).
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
