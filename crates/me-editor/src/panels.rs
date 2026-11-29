//! Hierarchy panel (search + create/duplicate/delete + typed entity badges) and
//! Bottom multi-tab Dock panel (`Assets` real disk browser | `Console` | `Profiler` | `History`).

use crate::state::{AssetFilter, BottomTab, EditorState, FocusedInput};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::{Camera3D, DirectionalLight, ExtractedScene, MeshRenderer, PointLight};
use me_scene::{SceneName, TransactionLog};
use me_ui::{FlexDir, Theme, UiNodeId, UiStyle, UiTree, WidgetKind};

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
            padding: 8.0,
            gap: 5.0,
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );
    let iw = (w - 16.0).max(120.0);

    let header = tree.spawn(
        "HierarchyHeader",
        WidgetKind::Label {
            text: "HIERARCHY".into(),
            font_size: 11.5,
        },
        UiStyle {
            width: Some(iw),
            height: Some(18.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(panel, header);

    // Real Search Box
    let focused = state.focused_input == FocusedInput::HierarchySearch;
    let search = tree.spawn(
        "HierarchySearchInput",
        WidgetKind::TextInput {
            value: state.hierarchy_search.clone(),
            placeholder: "Search entities...".into(),
            focused,
            ime_preedit: if focused { state.ime_preedit.clone() } else { String::new() },
        },
        UiStyle {
            width: Some(iw),
            height: Some(24.0),
            corner_radius: 4.0,
            border_width: 1.0,
            fill_color: [0.07, 0.08, 0.10, 1.0],
            border_color: if focused { theme.accent } else { theme.border },
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(panel, search);

    // Quick Create / Duplicate / Delete Bar
    let bar = tree.spawn(
        "HierCreateBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(iw),
            height: Some(24.0),
            gap: 3.0,
            ..Default::default()
        },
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
            WidgetKind::Button {
                label: lbl.into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(bw),
                height: Some(22.0),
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
    tree.add_child(panel, bar);

    // Filtered Scene Entity List with Type Badges
    let filter = state.hierarchy_search.trim().to_ascii_lowercase();
    let mut entities: Vec<(Entity, String, &'static str)> = Vec::new();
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
        let badge = if cam.is_some() {
            "CAM"
        } else if sun.is_some() {
            "SUN"
        } else if pt.is_some() {
            "LGT"
        } else if mesh.is_some() {
            "MSH"
        } else {
            "EMP"
        };
        entities.push((e, name.0.clone(), badge));
    }
    entities.sort_by(|a, b| a.1.cmp(&b.1));

    let max_rows = (((h - 90.0) / 26.0).floor() as usize).clamp(4, 24);
    for (e, name, badge) in entities.into_iter().take(max_rows) {
        let selected = state.selected == Some(e);
        let row = tree.spawn(
            format!("EntityRow_{}", e.to_bits()),
            WidgetKind::Button {
                label: format!("[{badge}] {name}"),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(iw),
                height: Some(23.0),
                corner_radius: 4.0,
                fill_color: if selected {
                    [0.20, 0.42, 0.78, 1.0]
                } else {
                    theme.bg_surface
                },
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        tree.add_child(panel, row);
    }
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
            padding: 8.0,
            gap: 6.0,
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );
    let iw = (w - 16.0).max(200.0);

    // Tab bar
    let tabs = tree.spawn(
        "BottomTabBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(iw),
            height: Some(24.0),
            gap: 5.0,
            ..Default::default()
        },
    );
    for (id, lbl, tab) in [
        ("Tab_Assets", "Assets", BottomTab::Assets),
        ("Tab_Console", "Console", BottomTab::Console),
        ("Tab_Profiler", "Profiler", BottomTab::Profiler),
        ("Tab_History", "Undo History", BottomTab::History),
    ] {
        let active = state.bottom_tab == tab;
        let btn = tree.spawn(
            id,
            WidgetKind::Button {
                label: lbl.into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(86.0),
                height: Some(22.0),
                corner_radius: 4.0,
                border_width: 1.0,
                fill_color: if active { theme.accent } else { theme.bg_surface },
                border_color: theme.border,
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        tree.add_child(tabs, btn);
    }
    let status = tree.spawn(
        "BottomStatusText",
        WidgetKind::Label {
            text: state.status_message.clone(),
            font_size: 11.5,
        },
        UiStyle {
            width: Some((iw - 370.0).max(80.0)),
            height: Some(22.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(tabs, status);
    tree.add_child(panel, tabs);

    match state.bottom_tab {
        BottomTab::Assets => build_assets_body(tree, theme, state, panel, iw),
        BottomTab::Console => build_console_body(tree, theme, state, panel, iw),
        BottomTab::Profiler => build_profiler_body(tree, theme, app, state, panel, iw),
        BottomTab::History => build_history_body(tree, theme, app, panel, iw),
    }
    panel
}

fn build_assets_body(
    tree: &mut UiTree,
    theme: &Theme,
    state: &EditorState,
    parent: UiNodeId,
    iw: f32,
) {
    let nav = tree.spawn(
        "AssetsNavRow",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(iw),
            height: Some(22.0),
            gap: 4.0,
            ..Default::default()
        },
    );
    let up = tree.spawn(
        "AssetUpBtn",
        WidgetKind::Button { label: ".. Up".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(54.0),
            height: Some(22.0),
            corner_radius: 4.0,
            border_width: 1.0,
            fill_color: theme.bg_surface,
            border_color: theme.border,
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(nav, up);
    for (id, lbl, f) in [
        ("Filter_All", "All", AssetFilter::All),
        ("Filter_Scenes", "Scenes", AssetFilter::Scenes),
        ("Filter_Models", "GLB", AssetFilter::Models),
        ("Filter_Scripts", "Scripts", AssetFilter::Scripts),
        ("Filter_Tex", "Tex", AssetFilter::Textures),
    ] {
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(56.0),
                height: Some(22.0),
                corner_radius: 4.0,
                fill_color: if state.asset_filter == f { theme.accent } else { theme.bg_surface },
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        tree.add_child(nav, b);
    }
    let rel = state
        .current_dir
        .strip_prefix(&state.project_root)
        .unwrap_or(&state.current_dir)
        .to_string_lossy()
        .replace('\\', "/");
    let crumb = tree.spawn(
        "AssetBreadcrumb",
        WidgetKind::Label {
            text: format!("/{rel}"),
            font_size: 11.5,
        },
        UiStyle {
            width: Some((iw - 310.0).max(80.0)),
            height: Some(22.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(nav, crumb);
    tree.add_child(parent, nav);

    // 2 rows of clickable file cards (up to 8 visible)
    let per_row = 4usize;
    let card_w = ((iw - 12.0) / per_row as f32).max(90.0);
    for r_idx in 0..2 {
        let row = tree.spawn(
            format!("AssetGridRow_{r_idx}"),
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Row,
                width: Some(iw),
                height: Some(28.0),
                gap: 4.0,
                ..Default::default()
            },
        );
        for c_idx in 0..per_row {
            let idx = r_idx * per_row + c_idx;
            if let Some(entry) = state.disk_entries.get(idx) {
                let tag = if entry.is_dir { "DIR" } else { entry.ext.as_str() };
                let label: String = format!("[{tag}] {}", entry.name).chars().take(24).collect();
                let card = tree.spawn(
                    format!("AssetEntry_{idx}"),
                    WidgetKind::Button { label, hovered: false, pressed: false },
                    UiStyle {
                        width: Some(card_w),
                        height: Some(26.0),
                        corner_radius: 4.0,
                        border_width: 1.0,
                        fill_color: if entry.is_dir { [0.14, 0.18, 0.25, 1.0] } else { theme.bg_surface },
                        border_color: theme.border,
                        text_color: theme.text_primary,
                        ..Default::default()
                    },
                );
                tree.add_child(row, card);
            }
        }
        tree.add_child(parent, row);
    }
}

fn build_console_body(
    tree: &mut UiTree,
    theme: &Theme,
    state: &EditorState,
    parent: UiNodeId,
    iw: f32,
) {
    for (i, entry) in state.console_logs.iter().rev().take(4).rev().enumerate() {
        let color = match entry.level {
            "ERR" => [0.95, 0.42, 0.40, 1.0],
            "WARN" => [0.95, 0.78, 0.34, 1.0],
            "TX" | "UNDO" | "REDO" => [0.46, 0.85, 0.62, 1.0],
            _ => theme.text_primary,
        };
        let row = tree.spawn(
            format!("ConsoleLog_{i}"),
            WidgetKind::Label {
                text: format!("[{}] {}", entry.level, entry.message),
                font_size: 11.5,
            },
            UiStyle {
                width: Some(iw),
                height: Some(18.0),
                text_color: color,
                ..Default::default()
            },
        );
        tree.add_child(parent, row);
    }
}

fn build_profiler_body(
    tree: &mut UiTree,
    _theme: &Theme,
    app: &mut App,
    state: &EditorState,
    parent: UiNodeId,
    iw: f32,
) {
    let draws = app.world.resource::<ExtractedScene>().draws.len();
    let entities = app
        .world
        .query_filtered::<Entity, me_ecs::With<LocalTransform>>()
        .iter(&app.world)
        .count();
    let fps = if state.last_frame_ms > 0.01 { 1000.0 / state.last_frame_ms } else { 0.0 };
    let stats = tree.spawn(
        "ProfStats",
        WidgetKind::Label {
            text: format!(
                "Frame: {:.2} ms ({:.0} FPS)  |  Scene Entities: {entities}  |  Draws: {draws}  |  Zero-Copy GPU Blit",
                state.last_frame_ms, fps
            ),
            font_size: 12.0,
        },
        UiStyle {
            width: Some(iw),
            height: Some(20.0),
            text_color: [0.55, 0.82, 0.98, 1.0],
            ..Default::default()
        },
    );
    tree.add_child(parent, stats);

    // Live frame-time sparkline bar chart
    let chart = tree.spawn(
        "ProfSparkline",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(iw),
            height: Some(54.0),
            gap: 2.0,
            padding: 4.0,
            corner_radius: 4.0,
            fill_color: [0.06, 0.07, 0.09, 1.0],
            ..Default::default()
        },
    );
    let bw = ((iw - 88.0) / 40.0).max(4.0);
    for (i, &ms) in state.frame_ms_history.iter().enumerate() {
        let h = ((ms / 20.0).clamp(0.08, 1.0)) * 44.0;
        let col = if ms <= 8.3 {
            [0.24, 0.82, 0.48, 1.0]
        } else if ms <= 16.6 {
            [0.92, 0.74, 0.24, 1.0]
        } else {
            [0.94, 0.32, 0.30, 1.0]
        };
        let bar = tree.spawn(
            format!("ProfBar_{i}"),
            WidgetKind::Panel,
            UiStyle {
                width: Some(bw),
                height: Some(h),
                corner_radius: 2.0,
                fill_color: col,
                ..Default::default()
            },
        );
        tree.add_child(chart, bar);
    }
    tree.add_child(parent, chart);
}

fn build_history_body(
    tree: &mut UiTree,
    theme: &Theme,
    app: &App,
    parent: UiNodeId,
    iw: f32,
) {
    let (undo_len, redo_len) = app
        .world
        .get_resource::<TransactionLog>()
        .map(|l| (l.undo_len(), l.redo_len()))
        .unwrap_or((0, 0));
    let info = tree.spawn(
        "HistSummary",
        WidgetKind::Label {
            text: format!(
                "Unified TransactionLog (shared by Editor & AI Agent): {undo_len} undoable tx, {redo_len} redoable tx"
            ),
            font_size: 12.0,
        },
        UiStyle {
            width: Some(iw),
            height: Some(24.0),
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(parent, info);
}
