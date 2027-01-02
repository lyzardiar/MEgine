//! Unity recursive Dock renderer (`DockNode` -> `UiTree`):
//! - Universal `28px` Unity Dock Tab Header (`Icon + Title + ✕`, contextual lock/column actions, `□` Maximize, `⋮` Tab Menu)
//! - Dynamic `DockSplit_{path}` splitters at arbitrary recursion depth
//! - Floating Dock Windows (`FloatingDockWindow` with draggable title bar, resize grip, and re-docking)
//! - Live 5-way Dock Drop Preview overlay + dragged tab ghost.

use crate::agent_panel::build_docked_chat_panel;
use crate::animator_panel::build_animator_body;
use crate::console_panel::build_console_body;
use crate::inspector_panel::{build_inspector, build_inspector_for_tab};
use crate::kit;
use crate::lighting_panel::build_lighting_panel;
use crate::panels::build_hierarchy_pane;
use crate::profiler_cpu::{self, Scope};
use crate::profiler_panel::build_profiler_body;
use crate::project_panel::build_project_body;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use crate::timeline_panel::build_timeline_body;
use crate::viewport_tabs::{build_game_pane, build_scene_pane};
use me_app::App;
use me_ui::icons::lucide as ic;
use me_ui::{
    Align, DockDropZone, DockNode, DockTab, FloatingDockWindow, FontKind, SplitAxis, TextAlign,
    UiNodeId, UiRect, UiStyle, UiTree, WidgetKind,
};

pub const DOCK_TAB_H: f32 = 24.0;
pub const DOCK_SPLIT_PX: f32 = 3.0;
const FLOAT_TITLE_H: f32 = 24.0;

pub fn panel_icon(id: &str) -> (char, [f32; 4]) {
    match id {
        "scene_view" => (ic::GLOBE, pk::TEXT),
        "game_view" => (ic::GAMEPAD_2, pk::TEXT),
        crate::state::input_actions_editor::ID => (ic::GAMEPAD_2, pk::TEXT),
        "hierarchy" => (ic::LIST, pk::TEXT),
        "project" => (ic::FOLDER, pk::TEXT),
        "console" => (ic::TERMINAL, pk::TEXT),
        "inspector" => (ic::SETTINGS, pk::TEXT),
        "lighting" => (ic::SUN, pk::IC_LIGHT),
        "ai_navigation" => (ic::LAYERS, pk::TEXT),
        "profiler" => (ic::ACTIVITY, pk::TEXT),
        "audio_mixer" => (ic::MUSIC, pk::TEXT),
        "frame_debugger" => (ic::LAYERS, pk::TEXT),
        crate::tile_palette::ID => (ic::LAYOUT_GRID, pk::TEXT),
        "timeline" => (ic::HISTORY, pk::TEXT),
        "animator" => (ic::GIT_BRANCH, pk::TEXT),
        "git_vcs" => (ic::GIT_BRANCH, pk::ACCENT),
        "code_editor" => (ic::FILE_CODE_2, pk::IC_DB),
        "copilot" => (ic::SPARKLES, pk::ACCENT),
        other if me_ui::is_inspector_tab_id(other) => (ic::SETTINGS, pk::TEXT),
        other if other.starts_with("ext:") => (ic::PACKAGE, pk::ACCENT),
        _ => (ic::BOX, pk::TEXT),
    }
}

pub fn build_dock_area(
    tree: &mut UiTree,
    parent: UiNodeId,
    app: &mut App,
    state: &EditorState,
    origin: [f32; 2],
    w: f32,
    h: f32,
) {
    state.dock_leaf_rects.borrow_mut().clear();
    state.dock_split_rects.borrow_mut().clear();
    state.inspector_pro.prune_closed(&state.dock);

    if let Some(ref max_tab) = state.dock.maximized {
        let leaf = build_tabs_group(
            tree,
            app,
            state,
            "r",
            std::slice::from_ref(max_tab),
            0,
            UiRect { x: origin[0], y: origin[1], width: w, height: h },
            true,
        );
        tree.add_child(parent, leaf);
        return;
    }

    let node = build_dock_node(
        tree,
        app,
        state,
        &state.dock.main,
        "r",
        UiRect { x: origin[0], y: origin[1], width: w, height: h },
    );
    tree.add_child(parent, node);
}

fn build_dock_node(
    tree: &mut UiTree,
    app: &mut App,
    state: &EditorState,
    node: &DockNode,
    path: &str,
    rect: UiRect,
) -> UiNodeId {
    match node {
        DockNode::Tabs { tabs, active } => {
            state.dock_leaf_rects.borrow_mut().push((path.to_owned(), rect));
            build_tabs_group(tree, app, state, path, tabs, *active, rect, false)
        }
        DockNode::Split { axis, ratio, first, second } => {
            let r = ratio.clamp(0.10, 0.90);
            state.dock_split_rects.borrow_mut().push((path.to_owned(), *axis, rect));
            let split_id = format!("DockSplit_{path}");
            let hot = state.hovered == split_id;
            match axis {
                SplitAxis::Horizontal => {
                    let w1 = ((rect.width - DOCK_SPLIT_PX) * r).floor().max(80.0);
                    let w2 = (rect.width - DOCK_SPLIT_PX - w1).max(80.0);
                    let wrap = tree.spawn(
                        format!("DockRow_{path}"),
                        WidgetKind::Panel,
                        UiStyle {
                            direction: me_ui::FlexDir::Row,
                            width: Some(rect.width),
                            height: Some(rect.height),
                            gap: 0.0,
                            corner_radius: 0.0,
                            flex_shrink: 0.0,
                            ..Default::default()
                        },
                    );
                    let r1 = UiRect { x: rect.x, y: rect.y, width: w1, height: rect.height };
                    let r2 = UiRect { x: rect.x + w1 + DOCK_SPLIT_PX, y: rect.y, width: w2, height: rect.height };
                    let c1 = build_dock_node(tree, app, state, first, &format!("{path}0"), r1);
                    let sp = spawn_splitter(tree, &split_id, SplitAxis::Horizontal, rect.height, hot);
                    let c2 = build_dock_node(tree, app, state, second, &format!("{path}1"), r2);
                    tree.add_child(wrap, c1);
                    tree.add_child(wrap, sp);
                    tree.add_child(wrap, c2);
                    wrap
                }
                SplitAxis::Vertical => {
                    let h1 = ((rect.height - DOCK_SPLIT_PX) * r).floor().max(64.0);
                    let h2 = (rect.height - DOCK_SPLIT_PX - h1).max(64.0);
                    let wrap = tree.spawn(
                        format!("DockCol_{path}"),
                        WidgetKind::Panel,
                        UiStyle {
                            direction: me_ui::FlexDir::Column,
                            width: Some(rect.width),
                            height: Some(rect.height),
                            gap: 0.0,
                            corner_radius: 0.0,
                            flex_shrink: 0.0,
                            ..Default::default()
                        },
                    );
                    let r1 = UiRect { x: rect.x, y: rect.y, width: rect.width, height: h1 };
                    let r2 = UiRect { x: rect.x, y: rect.y + h1 + DOCK_SPLIT_PX, width: rect.width, height: h2 };
                    let c1 = build_dock_node(tree, app, state, first, &format!("{path}0"), r1);
                    let sp = spawn_splitter(tree, &split_id, SplitAxis::Vertical, rect.width, hot);
                    let c2 = build_dock_node(tree, app, state, second, &format!("{path}1"), r2);
                    tree.add_child(wrap, c1);
                    tree.add_child(wrap, sp);
                    tree.add_child(wrap, c2);
                    wrap
                }
            }
        }
    }
}

fn spawn_splitter(tree: &mut UiTree, id: &str, axis: SplitAxis, span: f32, hot: bool) -> UiNodeId {
    let line_col = if hot { pk::ACCENT } else { pk::TITLE };
    match axis {
        SplitAxis::Horizontal => {
            let s = tree.spawn(
                id,
                WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                UiStyle {
                    width: Some(DOCK_SPLIT_PX),
                    height: Some(span),
                    fill_color: pk::TITLE,
                    corner_radius: 0.0,
                    align_items: Some(Align::Center),
                    justify: Some(Align::Center),
                    flex_shrink: 0.0,
                    ..Default::default()
                },
            );
            let l = tree.spawn(
                format!("{id}::line"),
                WidgetKind::Panel,
                UiStyle { width: Some(if hot { 2.0 } else { 1.0 }), height: Some(span), fill_color: line_col, corner_radius: 0.0, ..Default::default() },
            );
            tree.add_child(s, l);
            s
        }
        SplitAxis::Vertical => {
            let s = tree.spawn(
                id,
                WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                UiStyle {
                    width: Some(span),
                    height: Some(DOCK_SPLIT_PX),
                    fill_color: pk::TITLE,
                    corner_radius: 0.0,
                    align_items: Some(Align::Center),
                    justify: Some(Align::Center),
                    flex_shrink: 0.0,
                    ..Default::default()
                },
            );
            let l = tree.spawn(
                format!("{id}::line"),
                WidgetKind::Panel,
                UiStyle { width: Some(span), height: Some(if hot { 2.0 } else { 1.0 }), fill_color: line_col, corner_radius: 0.0, ..Default::default() },
            );
            tree.add_child(s, l);
            s
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_tabs_group(
    tree: &mut UiTree,
    app: &mut App,
    state: &EditorState,
    path: &str,
    tabs: &[DockTab],
    active_idx: usize,
    rect: UiRect,
    is_maximized: bool,
) -> UiNodeId {
    let active = active_idx.min(tabs.len().saturating_sub(1));
    let active_id = tabs.get(active).map(|t| t.id.as_str()).unwrap_or("scene_view");
    let bg = match active_id {
        "hierarchy" | "lighting" | "copilot" => pk::SIDE,
        id if me_ui::is_inspector_tab_id(id) => pk::SIDE,
        _ => pk::EDITOR,
    };

    let pane = tree.spawn(
        format!("DockPane_{path}"),
        WidgetKind::Panel,
        UiStyle {
            direction: me_ui::FlexDir::Column,
            width: Some(rect.width),
            height: Some(rect.height),
            gap: 0.0,
            corner_radius: 0.0,
            fill_color: bg,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    // Unity Dock Tab Header Bar (24px dark well, active tab merges seamlessly into #383838 panel body)
    let bar = tree.spawn(
        format!("DockTabBar_{path}"),
        WidgetKind::Panel,
        UiStyle {
            direction: me_ui::FlexDir::Row,
            width: Some(rect.width),
            height: Some(DOCK_TAB_H),
            gap: 0.0,
            pad: Some([0.0, 0.0, 4.0, 0.0]),
            corner_radius: 0.0,
            fill_color: pk::TAB_BAR,
            align_items: Some(Align::Center),
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let well_line = tree.spawn(
        format!("DockTabBar_{path}::well_line"),
        WidgetKind::Panel,
        UiStyle {
            width: Some(rect.width),
            height: Some(1.0),
            fill_color: pk::TITLE,
            corner_radius: 0.0,
            hit_test_transparent: true,
            absolute_pos: Some([0.0, DOCK_TAB_H - 1.0]),
            ..Default::default()
        },
    );
    tree.add_child(bar, well_line);

    let headers: Vec<_> = tabs.iter().enumerate().map(|(i, tab)| {
        let can_close = !is_maximized && state.dock.can_close_tab(path, i);
        let font = if i == active { FontKind::SansSemibold } else { FontKind::Sans };
        let title = match tab.id.as_str() {
            "timeline" if !state.anim2d.legacy && state.anim2d.active.is_some() => if state.anim2d.dirty() { "Timeline · Clip *" } else { "Timeline · 2D Clip" },
            "animator" if crate::inspector_anim2d::controller_dirty(state) => "Animator · Clip *",
            _ => tab.title.as_str(),
        };
        let text_width = kit::measure(title, 11.5, font);
        let width = (40.0 + text_width + if can_close { 18.0 } else { 4.0 }).clamp(72.0, 172.0);
        (title, width, can_close, text_width + 8.0)
    }).collect();
    let toolbar_width = match active_id {
        "copilot" => 84.0,
        "project" => 62.0,
        id if me_ui::is_inspector_tab_id(id) => 102.0,
        _ => 42.0,
    };
    let tabs_width = (rect.width - 4.0 - toolbar_width - tabs.len() as f32).max(1.0);
    let compact_width = tabs_width / (tabs.len().max(1) as f32);
    let shrink = headers.iter().map(|(_, width, _, _)| width).sum::<f32>() > tabs_width;
    let compact_chat = shrink && tabs.len() == 2 && tabs.iter().any(|t| t.id == "copilot") && tabs.iter().any(|t| t.id == "inspector");
    let mut chat_widths = [compact_width; 2];
    if compact_chat {
        // Borrow only the spare width of the shorter title before falling back to icons.
        let (left, right) = (headers[0].3, headers[1].3);
        if left + right <= tabs_width {
            let first = compact_width.clamp(left, tabs_width - right);
            chat_widths = [first, tabs_width - first];
        }
    }
    let insp_priority = shrink && !compact_chat && me_ui::is_inspector_tab_id(active_id) && tabs.len() > 1;
    let (insp_active_tw, insp_other_tw) = if insp_priority {
        let inactive = (tabs.len() - 1) as f32;
        let min_inactive = (46.0_f32).min((tabs_width / tabs.len() as f32).max(1.0));
        let max_active = (tabs_width - inactive * min_inactive).max(compact_width);
        let needed = headers[active].3 + 28.0 + if headers[active].2 { 16.0 } else { 0.0 };
        let act_w = needed.clamp(compact_width, max_active);
        let oth_w = ((tabs_width - act_w) / inactive).max(1.0);
        (act_w, oth_w)
    } else {
        (compact_width, compact_width)
    };

    for (i, (tab, (title, width, can_close, title_width))) in tabs.iter().zip(headers).enumerate() {
        let is_act = i == active;
        let tab_node_id = format!("DockTab_{path}_{i}");
        let close_id = format!("DockClose_{path}_{i}");
        let (glyph, ic_col) = panel_icon(&tab.id);
        let tw = if compact_chat {
            chat_widths[i]
        } else if insp_priority {
            if is_act { insp_active_tw } else { insp_other_tw }
        } else if shrink {
            compact_width
        } else {
            width
        };
        let tight = compact_chat || tw < 62.0 || (me_ui::is_inspector_tab_id(active_id) && shrink);
        let font = if is_act { FontKind::SansSemibold } else { FontKind::Sans };
        let icon_only = if compact_chat { tw < title_width } else { me_ui::is_inspector_tab_id(active_id) && tw < 62.0 };
        let hov = state.hovered == tab_node_id || state.hovered == close_id;

        let b = tree.spawn(
            tab_node_id.clone(),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: me_ui::FlexDir::Row,
                width: Some(tw),
                height: Some(DOCK_TAB_H),
                gap: if tight { 2.0 } else { 5.0 },
                pad: Some(if compact_chat && icon_only { [0.0; 4] } else if tight { [4.0, 0.0, 4.0, 0.0] } else { [8.0, 0.0, 4.0, 0.0] }),
                justify: (compact_chat && icon_only).then_some(Align::Center),
                clip_children: true,
                corner_radius: 0.0,
                fill_color: if is_act { bg } else if hov { pk::CANVAS } else { pk::CLEAR },
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        if icon_only || (!compact_chat && tw >= 46.0) {
            let icon = kit::icon(tree, format!("{tab_node_id}::ic"), glyph, 12.0, if is_act { ic_col } else { pk::MUTED });
            tree.add_child(b, icon);
        }
        if icon_only {
            tree.get_mut(b).unwrap().accessible_label = Some(title.into());
        } else {
            let label = kit::text_grow(tree, format!("{tab_node_id}::lbl"), title, 11.5, if is_act { pk::HI } else { pk::MUTED }, font);
            tree.add_child(b, label);
        }

        // In a narrow Chat dock the resting title can use the space reserved for close.
        if can_close && (!compact_chat || (hov && tw >= 40.0)) {
            let show_x = hov;
            let x_btn = tree.spawn(
                close_id.clone(),
                WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                UiStyle {
                    width: Some(15.0),
                    height: Some(15.0),
                    corner_radius: 2.0,
                    fill_color: if state.hovered == close_id { pk::PRESSED } else { pk::CLEAR },
                    align_items: Some(Align::Center),
                    justify: Some(Align::Center),
                    flex_shrink: 0.0,
                    ..Default::default()
                },
            );
            if show_x {
                let xi = kit::icon(tree, format!("{close_id}::ic"), ic::X, 10.0, if state.hovered == close_id { pk::WHITE } else { pk::MUTED });
                tree.add_child(x_btn, xi);
            }
            tree.add_child(b, x_btn);
        }

        if is_act {
            let top_stripe = tree.spawn(
                format!("{tab_node_id}::top"),
                WidgetKind::Panel,
                UiStyle { width: Some(tw), height: Some(2.0), fill_color: pk::ACCENT_FILL, corner_radius: 0.0, hit_test_transparent: true, absolute_pos: Some([0.0, 0.0]), ..Default::default() },
            );
            tree.add_child(b, top_stripe);
        }
        tree.add_child(bar, b);
        let sep = tree.spawn(
            format!("{tab_node_id}::sep"),
            WidgetKind::Panel,
            UiStyle { width: Some(1.0), height: Some(DOCK_TAB_H), fill_color: pk::TITLE, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
        );
        tree.add_child(bar, sep);
    }

    let sp = kit::spacer(tree, format!("DockTabBar_{path}::sp"));
    tree.add_child(bar, sp);

    // Contextual right-side Unity tab-bar tools
    match active_id {
        id if me_ui::is_inspector_tab_id(id) => {
            let is_primary = id == "inspector";
            let is_locked = if is_primary {
                state.inspector_locked
            } else {
                state.inspector_pro.secondary_locked(id)
            };
            let disabled = is_primary && crate::inspector_panel::asset_lock::disabled_reason(state).is_some();
            let lock_id = if is_primary { "InspLockBtn".to_owned() } else { format!("InspSecondaryLockBtn_{id}") };
            let lock = kit::icon_btn(
                tree,
                state,
                &lock_id,
                if is_locked { ic::LOCK } else { ic::LOCK_OPEN },
                20.0,
                12.0,
                is_locked,
                if is_locked { pk::ACCENT } else if disabled { pk::DIM } else { pk::MUTED },
            );
            tree.set_tooltip(lock, if is_locked { "Unlock Inspector" } else { "Lock Inspector" });
            tree.add_child(bar, lock);

            let is_debug = state.inspector_pro.debug_mode_for(id);
            let dbg_id = if is_primary { "InspDebugModeBtn".to_owned() } else { format!("InspDebugModeBtn_{id}") };
            let dbg = kit::icon_btn(
                tree,
                state,
                &dbg_id,
                ic::TERMINAL,
                20.0,
                11.5,
                is_debug,
                if is_debug { pk::ACCENT } else { pk::MUTED },
            );
            tree.set_tooltip(dbg, "Toggle Inspector Debug Mode (Normal / Debug)");
            tree.add_child(bar, dbg);

            let panel_menu_open = state.open_menu == OpenMenu::InspectorPanelMenu
                && (state.inspector_pro.active_tab == id || (is_primary && state.inspector_pro.active_tab.is_empty()));
            let pmenu_id = if is_primary { "InspPanelMenuBtn".to_owned() } else { format!("InspPanelMenuBtn_{id}") };
            let pmenu = kit::icon_btn(
                tree,
                state,
                &pmenu_id,
                ic::MORE_VERTICAL,
                18.0,
                12.0,
                panel_menu_open,
                pk::MUTED,
            );
            tree.set_tooltip(pmenu, "Inspector Options (Add Tab / Debug / Fold / Order)");
            tree.add_child(bar, pmenu);
        }
        "project" => {
            let col = kit::icon_btn(
                tree,
                state,
                "ProjColumnsToggle",
                ic::COLUMNS_2,
                20.0,
                12.0,
                false,
                if state.project_two_column { pk::TEXT } else { pk::MUTED },
            );
            tree.add_child(bar, col);
        }
        "copilot" => {
            let n = kit::icon_btn(tree, state, "AgentNewChatBtn", ic::PLUS, 20.0, 12.5, false, pk::TEXT);
            let hst = kit::icon_btn(tree, state, "AgentHistoryBtn", ic::HISTORY, 20.0, 12.0, state.agent.show_sessions_drawer, pk::TEXT);
            tree.add_child(bar, n);
            tree.add_child(bar, hst);
        }
        _ => {}
    }

    let max_id = format!("DockMax_{path}_{active}");
    let max_btn = kit::icon_btn(
        tree,
        state,
        &max_id,
        ic::MAXIMIZE_2,
        20.0,
        11.0,
        is_maximized,
        if is_maximized { pk::ACCENT } else { pk::MUTED },
    );
    tree.add_child(bar, max_btn);

    let menu_id = format!("DockMenu_{path}_{active}");
    let menu_open = state.open_menu == OpenMenu::DockTabContext && state.context_anchor_id == menu_id;
    let menu_btn = kit::icon_btn(tree, state, &menu_id, ic::MORE_VERTICAL, 20.0, 12.5, menu_open, pk::MUTED);
    tree.add_child(bar, menu_btn);

    tree.add_child(pane, bar);
    // Keep 1px structural bridge so active tab visually fuses into the #383838 panel body.
    let bline = tree.spawn(
        format!("DockPane_{path}::line"),
        WidgetKind::Panel,
        UiStyle { height: Some(1.0), fill_color: bg, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
    );
    tree.add_child(pane, bline);

    let body_h = (rect.height - DOCK_TAB_H - 1.0).max(48.0);
    let content = build_panel_content(tree, app, state, active_id, rect.width, body_h);
    tree.add_child(pane, content);
    pane
}

pub fn build_panel_content(
    tree: &mut UiTree,
    app: &mut App,
    state: &EditorState,
    panel_id: &str,
    w: f32,
    h: f32,
) -> UiNodeId {
    match panel_id {
        "scene_view" => {
            build_scene_pane(tree, app, state, w, h)
        }
        "game_view" => {
            build_game_pane(tree, app, state, w, h)
        }
        "hierarchy" => profiler_cpu::measure(Scope::HierarchyPanel, || build_hierarchy_pane(tree, app, state, w, h)),
        "project" => {
            state.project_selection.batch.sync_top(app);
            build_project_body(tree, state, w, h)
        }
        crate::tile_palette::ID => crate::tile_palette::build(tree, app, state, w, h),
        "console" => build_console_body(tree, app, state, w, h),
        "profiler" => {
            let _profile = profiler_cpu::scope(Scope::ProfilerBuild).or_else(|| profiler_cpu::scope(Scope::LodProfilerBuild));
            build_profiler_body(tree, app, state, w, h)
        },
        "audio_mixer" => crate::audio_mixer_panel::build(tree, app, state, w, h),
        "frame_debugger" => crate::tool_state::frame_debugger_panel::build(tree, app, state, w, h),
        "timeline" => build_timeline_body(tree, app, state, w, h),
        "animator" => build_animator_body(tree, app, state, w, h),
        id if me_ui::is_inspector_tab_id(id) => profiler_cpu::measure(Scope::InspectorPanel, || {
            let root = build_inspector_for_tab(tree, app, state, id, w, h);
            crate::inspector_pro::cache::seal_built_tick(app, id);
            root
        }),
        crate::state::input_actions_editor::ID => crate::state::input_actions_editor::build(tree, app, state, crate::state::input_actions_editor::Surface::Dock, w, h),
        "sprite_editor" => crate::sprite_importer::build_editor(tree, app, state, w, h),
        "lighting" => build_lighting_panel(tree, app, state, w, h),
        "ai_navigation" => crate::nav_panel::build(tree, app, state, w, h),
        "code_editor" => crate::code_editor::build(tree, state, w, h),
        "copilot" => build_docked_chat_panel(tree, state, w, h),
        "git_vcs" => crate::git_vcs_ui::build(tree, state, w, h),
        other if other.starts_with("ext:") => crate::extensions::v2_host::build_extension_panel(tree, app, state, other, w, h),
        _ => build_inspector(tree, app, state, w, h),
    }
}

pub(crate) fn shows_viewport(node: &DockNode, id: &str) -> bool {
    match node {
        DockNode::Tabs { tabs, active } => {
            tabs.get((*active).min(tabs.len().saturating_sub(1))).is_some_and(|tab| tab.id == id)
        }
        DockNode::Split { first, second, .. } => {
            shows_viewport(first, id) || shows_viewport(second, id)
        }
    }
}

fn displaced_by_maximized_viewport(state: &EditorState, root: &DockNode) -> bool {
    state.dock.maximized.as_ref().map(|tab| tab.id.as_str())
        .is_some_and(|id| matches!(id, "scene_view" | "game_view") && shows_viewport(root, id))
}

pub(crate) fn panel_visible(state: &EditorState, id: &str) -> bool {
    panel_visible_on(state, id, true, |wid| state.native_docks.region(wid).is_some())
}

pub(crate) fn panel_visible_on(state: &EditorState, id: &str, main_visible: bool, native_visible: impl Fn(u64) -> bool) -> bool {
    main_visible && state.dock.maximized.as_ref().map_or_else(|| shows_viewport(&state.dock.main, id), |tab| tab.id == id)
        || state.dock.floating.iter().any(|fl| {
            let visible = if state.native_docks.enabled() { native_visible(fl.window_id) } else { main_visible };
            visible && !displaced_by_maximized_viewport(state, &fl.root) && shows_viewport(&fl.root, id)
        })
}

/// Render detached floating Unity Dock windows (`FloatingDockWindow`).
pub fn attach_floating_windows(
    tree: &mut UiTree,
    root: UiNodeId,
    app: &mut App,
    state: &EditorState,
    win_w: f32,
    win_h: f32,
) {
    for fl in &state.dock.floating {
        // The main dock already presents this viewport while maximized.
        // Hide its original floating window so it cannot overlap the maximized controls.
        if displaced_by_maximized_viewport(state, &fl.root) { continue; }
        if state.native_docks.enabled() {
            let wid = fl.window_id;
            let Some(rect) = state.native_docks.logical_region(wid, state.ui_scale_factor) else { continue };
            let card = tree.spawn(
                format!("FloatWin_{wid}"),
                WidgetKind::Panel,
                UiStyle {
                    direction: me_ui::FlexDir::Column,
                    width: Some(rect.width.ceil()),
                    height: Some(rect.height.ceil()),
                    absolute_pos: Some([rect.x, rect.y]),
                    fill_color: pk::SIDE,
                    clip_children: true,
                    ..Default::default()
                },
            );
            let body = build_dock_node(tree, app, state, &fl.root, &format!("f{wid}_r"), rect);
            tree.add_child(card, body);
            tree.add_child(root, card);
            tree.register_surface_root(card);
        } else {
            build_one_floating(tree, root, app, state, fl, win_w, win_h);
        }
    }
}

fn build_one_floating(
    tree: &mut UiTree,
    root: UiNodeId,
    app: &mut App,
    state: &EditorState,
    fl: &FloatingDockWindow,
    win_w: f32,
    win_h: f32,
) {
    let fw = fl.size[0].clamp(260.0, (win_w - 40.0).max(260.0));
    let fh = fl.size[1].clamp(180.0, (win_h - 60.0).max(180.0));
    let fx = fl.position[0].clamp(8.0, (win_w - fw - 8.0).max(8.0));
    let fy = fl.position[1].clamp(44.0, (win_h - fh - 28.0).max(44.0));
    let wid = fl.window_id;

    let card = tree.spawn(
        format!("FloatWin_{wid}"),
        WidgetKind::Panel,
        UiStyle {
            direction: me_ui::FlexDir::Column,
            width: Some(fw),
            height: Some(fh),
            gap: 0.0,
            corner_radius: 4.0,
            border_width: 1.0,
            shadow_blur: 18.0,
            fill_color: pk::SIDE,
            border_color: pk::TITLE,
            overlay: true,
            clip_children: true,
            absolute_pos: Some([fx, fy]),
            ..Default::default()
        },
    );

    let bar = tree.spawn(
        format!("FloatBar_{wid}"),
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: me_ui::FlexDir::Row,
            width: Some(fw),
            height: Some(FLOAT_TITLE_H),
            gap: 6.0,
            pad: Some([10.0, 0.0, 6.0, 0.0]),
            corner_radius: 0.0,
            fill_color: pk::TAB_BAR,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let badge = kit::icon(tree, format!("FloatBar_{wid}::ic"), ic::APP_WINDOW, 12.0, pk::TEXT);
    let lbl = kit::text_grow(tree, format!("FloatBar_{wid}::lbl"), &format!("{} (Floating)", fl.title), 11.5, pk::WHITE, FontKind::SansSemibold);
    let redock = kit::text_btn(tree, state, &format!("FloatRedock_{wid}"), None, "Dock", false, 20.0, true, false, pk::HI);
    for ch in [badge, lbl, redock] {
        tree.add_child(bar, ch);
    }
    if state.dock.can_close_window(wid) {
        let cls = kit::icon_btn(tree, state, &format!("FloatClose_{wid}"), ic::X, 20.0, 12.0, false, pk::TEXT);
        tree.add_child(bar, cls);
    }
    tree.add_child(card, bar);

    let inner_h = (fh - FLOAT_TITLE_H).max(80.0);
    let body = build_dock_node(tree, app, state, &fl.root, &format!("f{wid}_r"), UiRect { x: fx, y: fy + FLOAT_TITLE_H, width: fw, height: inner_h });
    tree.add_child(card, body);

    let grip = tree.spawn(
        format!("FloatResize_{wid}"),
        WidgetKind::Button { label: "◢".into(), hovered: false, pressed: false },
        UiStyle { width: Some(16.0), height: Some(16.0), text_color: pk::MUTED, font_size: 10.0, text_align: TextAlign::Center, absolute_pos: Some([fw - 16.0, fh - 16.0]), ..Default::default() },
    );
    tree.add_child(card, grip);
    tree.add_child(root, card);
}

pub(crate) const DOCK_GHOST_OFFSET: [f32; 2] = [10.0, 8.0];
pub(crate) const DOCK_GHOST_PADDING: f32 = 12.0;

pub(crate) fn dock_ghost_label(title: &str, float_drop: bool) -> String {
    if float_drop { format!("{title}  (Release to Float Window)") } else { title.to_owned() }
}

pub(crate) fn dock_ghost_style(label: &str) -> UiStyle {
    UiStyle {
        width: Some((kit::measure(label, 12.0, FontKind::SansSemibold) + DOCK_GHOST_PADDING * 2.0).max(96.0)),
        height: Some(26.0),
        corner_radius: 5.0,
        border_width: 1.0,
        shadow_blur: 12.0,
        fill_color: pk::PINK,
        border_color: pk::WHITE,
        text_color: pk::TITLE,
        font_size: 12.0,
        font: FontKind::SansSemibold,
        text_align: TextAlign::Center,
        popup: true,
        ..Default::default()
    }
}

/// Live translucent Unity 5-way Dock Drop preview + dragged tab ghost pill.
pub fn attach_dock_drag_overlay(tree: &mut UiTree, root: UiNodeId, state: &EditorState) {
    let Some(ref drag) = state.dock_drag else { return };
    if let Some((_, rect, zone)) = drag.target {
        let (preview, zone_lbl) = match zone {
            DockDropZone::Left => (UiRect { width: rect.width * 0.5, ..rect }, "Split Left"),
            DockDropZone::Right => (UiRect { x: rect.x + rect.width * 0.5, width: rect.width * 0.5, ..rect }, "Split Right"),
            DockDropZone::Top => (UiRect { height: rect.height * 0.5, ..rect }, "Split Top"),
            DockDropZone::Bottom => (UiRect { y: rect.y + rect.height * 0.5, height: rect.height * 0.5, ..rect }, "Split Bottom"),
            DockDropZone::Center | DockDropZone::TabInsert(_) => (rect, "Dock as Tab"),
        };
        let box_node = tree.spawn(
            "DockDropPreviewBox::bg",
            WidgetKind::Panel,
            UiStyle {
                width: Some(preview.width.max(24.0)),
                height: Some(preview.height.max(24.0)),
                corner_radius: 6.0,
                border_width: 2.0,
                fill_color: pk::DOCK_PREVIEW,
                border_color: pk::PINK,
                popup: true,
                align_items: Some(Align::Center),
                justify: Some(Align::Center),
                absolute_pos: Some([preview.x, preview.y]),
                ..Default::default()
            },
        );
        let tag = kit::text(tree, "DockDropPreviewBox::lbl", zone_lbl, 12.5, pk::WHITE, FontKind::SansSemibold, None);
        tree.add_child(box_node, tag);
        tree.add_child(root, box_node);
    }
    if state.native_docks.desktop_drag_preview() { return; }
    let ghost_txt = dock_ghost_label(&drag.label, drag.float_drop);
    let mut style = dock_ghost_style(&ghost_txt);
    style.absolute_pos = Some([drag.cursor[0] + DOCK_GHOST_OFFSET[0], drag.cursor[1] + DOCK_GHOST_OFFSET[1]]);
    let ghost = tree.spawn(
        "DockDragGhost::pill",
        WidgetKind::Label { text: ghost_txt, font_size: style.font_size },
        style,
    );
    tree.add_child(root, ghost);
}
