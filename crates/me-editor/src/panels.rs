//! Cocos PinK × Unity Hierarchy panel (Scene root tree + colored type pills + PinK selection bar)
//! and Bottom Multi-Tab Dock (`Assets` two-column browser | `Console` | `Profiler` | `History`).

use crate::state::{AssetFilter, BottomTab, EditorState, FocusedInput};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::{Camera3D, DirectionalLight, ExtractedScene, MeshRenderer, PointLight};
use me_scene::{SceneName, TransactionLog};
use me_ui::{FlexDir, Theme, UiNodeId, UiStyle, UiTree, WidgetKind};

const HEADER_STRIP: [f32; 4] = [0.058, 0.064, 0.084, 1.0];
const SLOT_BG: [f32; 4] = [0.048, 0.054, 0.072, 1.0];

pub fn build_hierarchy_panel(
    tree: &mut UiTree,
    theme: &Theme,
    app: &mut App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let panel = tree.spawn(
        "HierarchyPanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );

    // Tab Header Strip (`Hierarchy` + `+` GameObject menu button)
    let tab_bar = tree.spawn(
        "HierarchyTabBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(30.0),
            padding: 4.0,
            gap: 4.0,
            fill_color: HEADER_STRIP,
            ..Default::default()
        },
    );
    let tab_pill = tree.spawn(
        "HierarchyTabLabel",
        WidgetKind::Button { label: "Hierarchy".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(82.0),
            height: Some(22.0),
            corner_radius: 5.0,
            border_width: 1.0,
            fill_color: theme.bg_surface,
            border_color: theme.accent,
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    let spacer = tree.spawn(
        "HierHdrSpacer",
        WidgetKind::Panel,
        UiStyle { width: Some((w - 122.0).max(4.0)), height: Some(22.0), ..Default::default() },
    );
    let add_btn = tree.spawn(
        "Menu_GameObject",
        WidgetKind::Button { label: "+".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(24.0),
            height: Some(22.0),
            corner_radius: 5.0,
            fill_color: theme.accent,
            text_color: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        },
    );
    tree.add_child(tab_bar, tab_pill);
    tree.add_child(tab_bar, spacer);
    tree.add_child(tab_bar, add_btn);
    tree.add_child(panel, tab_bar);

    let body = tree.spawn(
        "HierarchyBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some((h - 30.0).max(100.0)),
            padding: 7.0,
            gap: 5.0,
            clip_children: true,
            ..Default::default()
        },
    );
    let iw = (w - 14.0).max(120.0);

    // Search Input
    let focused = state.focused_input == FocusedInput::HierarchySearch;
    let search = tree.spawn(
        "HierarchySearchInput",
        WidgetKind::TextInput {
            value: state.hierarchy_search.clone(),
            placeholder: "Search scene...".into(),
            focused,
            ime_preedit: if focused { state.ime_preedit.clone() } else { String::new() },
        },
        UiStyle {
            width: Some(iw),
            height: Some(24.0),
            corner_radius: 5.0,
            border_width: 1.0,
            fill_color: SLOT_BG,
            border_color: if focused { theme.accent } else { theme.border },
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(body, search);

    // Quick Create / Duplicate / Delete Toolbar
    let bar = tree.spawn(
        "HierCreateBar",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(iw), height: Some(22.0), gap: 3.0, ..Default::default() },
    );
    let bw = ((iw - 12.0) / 5.0).max(32.0);
    for (id, lbl) in [
        ("CreateCubeBtn", "+Box"),
        ("CreateSphereBtn", "+Sph"),
        ("CreateLightBtn", "+Lgt"),
        ("HierDupBtn", "Dup"),
        ("HierDelBtn", "Del"),
    ] {
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(bw),
                height: Some(21.0),
                corner_radius: 4.0,
                border_width: 1.0,
                fill_color: theme.bg_surface,
                border_color: theme.border,
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        tree.add_child(bar, b);
    }
    tree.add_child(body, bar);

    // Filtered Scene Entities
    let filter = state.hierarchy_search.trim().to_ascii_lowercase();
    let mut entities: Vec<(Entity, String, &'static str, [f32; 4])> = Vec::new();
    let mut q = app.world.query_filtered::<(
        Entity,
        &SceneName,
        Option<&Camera3D>,
        Option<&DirectionalLight>,
        Option<&PointLight>,
        Option<&MeshRenderer>,
    ), me_ecs::With<LocalTransform>>();
    for (e, name, cam, sun, pt, mesh) in q.iter(&app.world) {
        if !filter.is_empty() && !name.0.to_ascii_lowercase().contains(&filter) {
            continue;
        }
        let (badge, bcol) = if cam.is_some() {
            ("CAM", [0.16, 0.78, 0.68, 1.0])
        } else if sun.is_some() {
            ("SUN", [0.95, 0.74, 0.24, 1.0])
        } else if pt.is_some() {
            ("LGT", [0.96, 0.56, 0.22, 1.0])
        } else if mesh.is_some() {
            ("MSH", [0.28, 0.58, 0.96, 1.0])
        } else {
            ("EMP", theme.text_muted)
        };
        entities.push((e, name.0.clone(), badge, bcol));
    }
    entities.sort_by(|a, b| a.1.cmp(&b.1));

    // Scene Root Node Header (`v Main.mscene.ron (6)`)
    let scene_root = tree.spawn(
        "HierSceneRoot",
        WidgetKind::Label {
            text: format!("v  {}  ({})", state.active_scene_name, entities.len()),
            font_size: 11.5,
        },
        UiStyle {
            width: Some(iw),
            height: Some(22.0),
            padding: 3.0,
            corner_radius: 4.0,
            fill_color: HEADER_STRIP,
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(body, scene_root);

    let max_rows = (((h - 130.0) / 25.0).floor() as usize).clamp(4, 24);
    for (e, name, badge, bcol) in entities.into_iter().take(max_rows) {
        let selected = state.selected == Some(e);
        let row = tree.spawn(
            format!("EntityRow_{}", e.to_bits()),
            WidgetKind::Button {
                label: format!("  {badge}   {name}"),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(iw),
                height: Some(23.0),
                corner_radius: 4.0,
                border_width: if selected { 1.0 } else { 0.0 },
                fill_color: if selected { state.accent.soft_tint() } else { [0.0; 4] },
                border_color: if selected { theme.accent } else { theme.border },
                text_color: if selected { [1.0, 1.0, 1.0, 1.0] } else { theme.text_primary },
                clip_children: true,
                text_align_left: true,
                ..Default::default()
            },
        );
        // Left tree guide bar (glowing PinK when selected, type color dot otherwise)
        let stripe = tree.spawn(
            format!("EntityRow_{}_Stripe", e.to_bits()),
            WidgetKind::Panel,
            UiStyle {
                width: Some(if selected { 3.0 } else { 2.0 }),
                height: Some(if selected { 23.0 } else { 14.0 }),
                fill_color: if selected { theme.accent } else { bcol },
                absolute_pos: Some([if selected { 0.0 } else { 6.0 }, if selected { 0.0 } else { 4.5 }]),
                ..Default::default()
            },
        );
        tree.add_child(row, stripe);
        tree.add_child(body, row);
    }

    tree.add_child(panel, body);
    panel
}

pub fn build_bottom_panel(
    tree: &mut UiTree,
    theme: &Theme,
    app: &mut App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let panel = tree.spawn(
        "BottomDockPanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );

    // Tab Header Strip
    let tabs = tree.spawn(
        "BottomTabBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(28.0),
            padding: 3.0,
            gap: 4.0,
            fill_color: HEADER_STRIP,
            ..Default::default()
        },
    );
    for (id, lbl, tab, tw) in [
        ("Tab_Assets", "Project Assets", BottomTab::Assets, 102.0),
        ("Tab_Console", "Console", BottomTab::Console, 72.0),
        ("Tab_Profiler", "Profiler", BottomTab::Profiler, 70.0),
        ("Tab_History", "Undo History", BottomTab::History, 92.0),
    ] {
        let active = state.bottom_tab == tab;
        let btn = tree.spawn(
            id,
            WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(tw),
                height: Some(22.0),
                corner_radius: 5.0,
                border_width: if active { 1.0 } else { 0.0 },
                fill_color: if active { theme.bg_surface } else { [0.0; 4] },
                border_color: if active { theme.accent } else { theme.border },
                text_color: if active { theme.text_primary } else { theme.text_muted },
                ..Default::default()
            },
        );
        tree.add_child(tabs, btn);
    }
    tree.add_child(panel, tabs);

    let body = tree.spawn(
        "BottomDockBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some((h - 28.0).max(80.0)),
            padding: 6.0,
            gap: 5.0,
            clip_children: true,
            ..Default::default()
        },
    );
    let iw = (w - 12.0).max(200.0);
    let bh = (h - 40.0).max(60.0);

    match state.bottom_tab {
        BottomTab::Assets => build_assets_two_col(tree, theme, state, body, iw, bh),
        BottomTab::Console => build_console_body(tree, theme, state, body, iw),
        BottomTab::Profiler => build_profiler_body(tree, theme, app, state, body, iw),
        BottomTab::History => build_history_body(tree, theme, app, body, iw),
    }
    tree.add_child(panel, body);
    panel
}

fn build_assets_two_col(
    tree: &mut UiTree,
    theme: &Theme,
    state: &EditorState,
    parent: UiNodeId,
    iw: f32,
    bh: f32,
) {
    let split = tree.spawn(
        "AssetsTwoCol",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(iw), height: Some(bh), gap: 6.0, ..Default::default() },
    );

    // Left Directory Tree Column
    let tree_w = 138.0f32;
    let dir_col = tree.spawn(
        "AssetDirTree",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(tree_w),
            height: Some(bh),
            padding: 4.0,
            gap: 3.0,
            corner_radius: 5.0,
            border_width: 1.0,
            fill_color: SLOT_BG,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );
    let rel_cur = state
        .current_dir
        .strip_prefix(&state.project_root)
        .unwrap_or(&state.current_dir)
        .to_string_lossy()
        .replace('\\', "/");
    for (id, label, target_rel) in [
        ("AssetDir_Root", "Workspace /", ""),
        ("AssetDir_Samples", "  samples-v2", "samples-v2"),
        ("AssetDir_Sun", "    orca-suntemple", "samples-v2/orca-suntemple"),
        ("AssetDir_Crates", "  crates", "crates"),
        ("AssetDir_Plugins", "  plugins", "plugins"),
    ] {
        let active = rel_cur == target_rel;
        let btn = tree.spawn(
            id,
            WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(tree_w - 8.0),
                height: Some(20.0),
                corner_radius: 4.0,
                fill_color: if active { state.accent.soft_tint() } else { [0.0; 4] },
                text_color: if active { [1.0, 1.0, 1.0, 1.0] } else { theme.text_muted },
                text_align_left: true,
                ..Default::default()
            },
        );
        tree.add_child(dir_col, btn);
    }
    tree.add_child(split, dir_col);

    // Right Content Area (Filter Bar + Color-Coded Asset Cards)
    let rw = (iw - tree_w - 6.0).max(160.0);
    let right_col = tree.spawn(
        "AssetGridArea",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(rw), height: Some(bh), gap: 5.0, ..Default::default() },
    );
    let nav = tree.spawn(
        "AssetsNavRow",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(rw), height: Some(22.0), gap: 4.0, ..Default::default() },
    );
    let up = tree.spawn(
        "AssetUpBtn",
        WidgetKind::Button { label: ".. Up".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(46.0),
            height: Some(21.0),
            corner_radius: 4.0,
            border_width: 1.0,
            fill_color: theme.bg_surface,
            border_color: theme.border,
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(nav, up);
    for (id, lbl, f, fw) in [
        ("Filter_All", "All", AssetFilter::All, 36.0),
        ("Filter_Scenes", "Scenes", AssetFilter::Scenes, 54.0),
        ("Filter_Models", "GLB", AssetFilter::Models, 40.0),
        ("Filter_Scripts", "Code", AssetFilter::Scripts, 44.0),
        ("Filter_Tex", "Tex", AssetFilter::Textures, 36.0),
    ] {
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(fw),
                height: Some(21.0),
                corner_radius: 4.0,
                fill_color: if state.asset_filter == f { theme.accent } else { theme.bg_surface },
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        tree.add_child(nav, b);
    }
    let crumb = tree.spawn(
        "AssetBreadcrumb",
        WidgetKind::Label { text: format!("/{rel_cur}"), font_size: 11.0 },
        UiStyle { width: Some((rw - 285.0).max(50.0)), height: Some(21.0), text_color: theme.text_muted, ..Default::default() },
    );
    tree.add_child(nav, crumb);
    tree.add_child(right_col, nav);

    // 2 rows × 4 asset cards with color-coded top type strips
    let per_row = 4usize;
    let card_w = ((rw - 12.0) / per_row as f32).max(80.0);
    for r_idx in 0..2 {
        let row = tree.spawn(
            format!("AssetGridRow_{r_idx}"),
            WidgetKind::Panel,
            UiStyle { direction: FlexDir::Row, width: Some(rw), height: Some(36.0), gap: 4.0, ..Default::default() },
        );
        for c_idx in 0..per_row {
            let idx = r_idx * per_row + c_idx;
            if let Some(entry) = state.disk_entries.get(idx) {
                let (tag, accent_col) = if entry.is_dir {
                    ("DIR", [0.94, 0.70, 0.24, 1.0])
                } else if entry.name.ends_with(".mscene.ron") {
                    ("SCN", theme.accent)
                } else if entry.ext == "glb" || entry.ext == "gltf" {
                    ("GLB", [0.24, 0.56, 0.96, 1.0])
                } else if matches!(entry.ext.as_str(), "rs" | "js" | "ts") {
                    ("SRC", [0.18, 0.78, 0.48, 1.0])
                } else {
                    ("DOC", [0.62, 0.44, 0.92, 1.0])
                };
                let label: String = format!("[{tag}] {}", entry.name).chars().take(21).collect();
                let card = tree.spawn(
                    format!("AssetEntry_{idx}"),
                    WidgetKind::Button { label, hovered: false, pressed: false },
                    UiStyle {
                        width: Some(card_w),
                        height: Some(34.0),
                        corner_radius: 5.0,
                        border_width: 1.0,
                        fill_color: theme.bg_surface,
                        border_color: theme.border,
                        text_color: theme.text_primary,
                        clip_children: true,
                        ..Default::default()
                    },
                );
                let top_bar = tree.spawn(
                    format!("AssetEntry_{idx}_Stripe"),
                    WidgetKind::Panel,
                    UiStyle {
                        width: Some(card_w),
                        height: Some(3.0),
                        fill_color: accent_col,
                        absolute_pos: Some([0.0, 0.0]),
                        ..Default::default()
                    },
                );
                tree.add_child(card, top_bar);
                tree.add_child(row, card);
            }
        }
        tree.add_child(right_col, row);
    }
    tree.add_child(split, right_col);
    tree.add_child(parent, split);
}

fn build_console_body(tree: &mut UiTree, theme: &Theme, state: &EditorState, parent: UiNodeId, iw: f32) {
    for (i, entry) in state.console_logs.iter().rev().take(5).rev().enumerate() {
        let color = match entry.level {
            "ERR" => [0.95, 0.42, 0.40, 1.0],
            "WARN" => [0.95, 0.78, 0.34, 1.0],
            "TX" | "UNDO" | "REDO" => [0.46, 0.85, 0.62, 1.0],
            _ => theme.text_primary,
        };
        let row = tree.spawn(
            format!("ConsoleLog_{i}"),
            WidgetKind::Label { text: format!("[{}] {}", entry.level, entry.message), font_size: 11.5 },
            UiStyle { width: Some(iw), height: Some(18.0), text_color: color, ..Default::default() },
        );
        tree.add_child(parent, row);
    }
}

fn build_profiler_body(tree: &mut UiTree, _theme: &Theme, app: &mut App, state: &EditorState, parent: UiNodeId, iw: f32) {
    let draws = app.world.resource::<ExtractedScene>().draws.len();
    let entities = app.world.query_filtered::<Entity, me_ecs::With<LocalTransform>>().iter(&app.world).count();
    let stats = tree.spawn(
        "ProfStats",
        WidgetKind::Label {
            text: format!(
                "Display: {:.0} FPS  |  CPU Render: {:.2} ms  |  Entities: {entities}  |  Draws: {draws}  |  Vulkan Zero-Copy",
                state.fps_ewma, state.render_cpu_ms
            ),
            font_size: 11.5,
        },
        UiStyle { width: Some(iw), height: Some(20.0), text_color: [0.55, 0.84, 0.98, 1.0], ..Default::default() },
    );
    tree.add_child(parent, stats);

    let chart = tree.spawn(
        "ProfSparkline",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(iw),
            height: Some(64.0),
            gap: 2.0,
            padding: 4.0,
            corner_radius: 5.0,
            fill_color: SLOT_BG,
            ..Default::default()
        },
    );
    let bw = ((iw - 88.0) / 40.0).max(4.0);
    for (i, &ms) in state.frame_ms_history.iter().enumerate() {
        let h = ((ms / 16.6).clamp(0.08, 1.0)) * 54.0;
        let col = if ms <= 4.0 { [0.20, 0.82, 0.50, 1.0] } else if ms <= 12.0 { [0.94, 0.72, 0.24, 1.0] } else { [0.94, 0.30, 0.32, 1.0] };
        let bar = tree.spawn(
            format!("ProfBar_{i}"),
            WidgetKind::Panel,
            UiStyle { width: Some(bw), height: Some(h), corner_radius: 2.0, fill_color: col, ..Default::default() },
        );
        tree.add_child(chart, bar);
    }
    tree.add_child(parent, chart);
}

fn build_history_body(tree: &mut UiTree, theme: &Theme, app: &App, parent: UiNodeId, iw: f32) {
    let (undo_len, redo_len) = app
        .world
        .get_resource::<TransactionLog>()
        .map(|l| (l.undo_len(), l.redo_len()))
        .unwrap_or((0, 0));
    let info = tree.spawn(
        "HistSummary",
        WidgetKind::Label {
            text: format!("Unified TransactionLog (Editor + AI Agent): {undo_len} undoable tx · {redo_len} redoable tx"),
            font_size: 12.0,
        },
        UiStyle { width: Some(iw), height: Some(24.0), text_color: theme.text_primary, ..Default::default() },
    );
    tree.add_child(parent, info);
}
