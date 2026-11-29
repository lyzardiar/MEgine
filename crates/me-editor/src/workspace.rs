//! Pure-Rust native `me-editor` workspace layout built 100% on `me-ui`:
//! Top Toolbar + Left Hierarchy/Project + Center Zero-Copy 3D Viewport/Console +
//! Right Inspector + VS Code-style AI Agent Chat Panel.

use crate::agent_panel::build_agent_panel;
use crate::state::EditorState;
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::{DebugViewMode, ExtractedScene, GizmoMode, MeshRenderer};
use me_scene::{SceneName, TransactionLog};
use me_ui::{DockWorkspace, FlexDir, Theme, UiStyle, UiTree, WidgetKind};

pub fn build_editor_ui_tree(
    _dock: &DockWorkspace,
    theme: &Theme,
    app: &mut App,
    state: &EditorState,
    width: f32,
    height: f32,
) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn(
        "EditorRoot",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(width),
            height: Some(height),
            padding: 6.0,
            gap: 6.0,
            fill_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    let usable_w = (width - 12.0).max(320.0);

    // 1. Unified Top Toolbar
    let topbar = tree.spawn(
        "TopToolbar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(usable_w),
            height: Some(38.0),
            padding: 6.0,
            gap: 6.0,
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            ..Default::default()
        },
    );
    let brand = tree.spawn(
        "BrandBadge",
        WidgetKind::Button {
            label: "MEngine v2".into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(98.0),
            height: Some(26.0),
            corner_radius: 5.0,
            fill_color: [0.18, 0.36, 0.68, 1.0],
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(topbar, brand);

    let play_lbl = if state.is_playing { "Stop" } else { "Play" };
    let gizmo_w = state.gizmo_mode == GizmoMode::Translate;
    let gizmo_e = state.gizmo_mode == GizmoMode::Rotate;
    let gizmo_r = state.gizmo_mode == GizmoMode::Scale;
    let debug_mode = app.world.resource::<ExtractedScene>().debug_mode;

    for (name, label, w, active) in [
        ("PlayButton", play_lbl, 64.0, state.is_playing),
        ("GizmoMoveBtn", "Move (W)", 76.0, gizmo_w),
        ("GizmoRotBtn", "Rot (E)", 66.0, gizmo_e),
        ("GizmoScaleBtn", "Scale (R)", 76.0, gizmo_r),
        ("UndoButton", "Undo", 58.0, false),
        ("RedoButton", "Redo", 58.0, false),
        ("ViewLitBtn", "Lit", 46.0, debug_mode == DebugViewMode::Lit),
        ("ViewNormBtn", "Normal", 64.0, debug_mode == DebugViewMode::Normal),
        ("ViewAlbBtn", "Albedo", 64.0, debug_mode == DebugViewMode::Albedo),
        ("CopilotButton", "Chat", 58.0, state.show_agent_panel),
    ] {
        let btn = tree.spawn(
            name,
            WidgetKind::Button {
                label: label.into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(w),
                height: Some(26.0),
                corner_radius: 5.0,
                border_width: 1.0,
                fill_color: if active { theme.accent } else { theme.bg_surface },
                border_color: theme.border,
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        tree.add_child(topbar, btn);
    }

    let fps_str = if state.last_frame_ms > 0.01 {
        format!("{:.1} FPS ({:.2}ms)", 1000.0 / state.last_frame_ms, state.last_frame_ms)
    } else {
        "Vulkan · Zero-Copy".into()
    };
    let stats_lbl = tree.spawn(
        "TopStatsLabel",
        WidgetKind::Label {
            text: fps_str,
            font_size: 12.0,
        },
        UiStyle {
            width: Some(150.0),
            height: Some(24.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(topbar, stats_lbl);
    tree.add_child(root, topbar);

    // 2. Main Dock Body
    let body_h = (height - 56.0).max(200.0);
    let body = tree.spawn(
        "DockBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(usable_w),
            height: Some(body_h),
            gap: 6.0,
            ..Default::default()
        },
    );

    let agent_w = if state.show_agent_panel {
        if state.agent_panel_maximized {
            (usable_w * 0.5).max(380.0)
        } else {
            360.0
        }
    } else {
        0.0
    };
    let left_w = 230.0f32;
    let insp_w = 250.0f32;
    let gaps = if state.show_agent_panel { 18.0 } else { 12.0 };
    let center_w = (usable_w - left_w - insp_w - agent_w - gaps).max(260.0);

    // 2a. Left Column: Hierarchy + Project Assets
    let left_col = tree.spawn(
        "LeftColumn",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(left_w),
            height: Some(body_h),
            gap: 6.0,
            ..Default::default()
        },
    );
    let hier_h = (body_h * 0.62).max(120.0);
    let hier = build_hierarchy_panel(&mut tree, theme, app, state, left_w, hier_h);
    let proj = build_project_panel(&mut tree, theme, left_w, (body_h - hier_h - 6.0).max(80.0));
    tree.add_child(left_col, hier);
    tree.add_child(left_col, proj);
    tree.add_child(body, left_col);

    // 2b. Center Column: Zero-Copy 3D Scene Viewport + Bottom Console
    let center_col = tree.spawn(
        "CenterColumn",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(center_w),
            height: Some(body_h),
            gap: 6.0,
            ..Default::default()
        },
    );
    let console_h = 112.0;
    let vp_h = (body_h - console_h - 6.0).max(160.0);
    let vp_slot = tree.spawn(
        "scene_view",
        WidgetKind::ViewportSlot {
            view_id: 0,
            title: "Scene".into(),
        },
        UiStyle {
            width: Some(center_w),
            height: Some(vp_h),
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: [0.04, 0.05, 0.07, 1.0],
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );
    let console = build_console_panel(&mut tree, theme, app, state, center_w, console_h);
    tree.add_child(center_col, vp_slot);
    tree.add_child(center_col, console);
    tree.add_child(body, center_col);

    // 2c. Inspector Column
    let inspector = build_inspector_panel(&mut tree, theme, app, state, insp_w, body_h);
    tree.add_child(body, inspector);

    // 2d. Right VS Code-style AI Agent Panel
    if state.show_agent_panel {
        let agent_panel = build_agent_panel(&mut tree, state, agent_w, body_h);
        tree.add_child(body, agent_panel);
    }

    tree.add_child(root, body);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn build_hierarchy_panel(
    tree: &mut UiTree,
    theme: &Theme,
    app: &mut App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> me_ui::UiNodeId {
    let panel = tree.spawn(
        "HierarchyPanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            padding: 8.0,
            gap: 4.0,
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );
    let header = tree.spawn(
        "HierarchyHeader",
        WidgetKind::Label {
            text: "HIERARCHY".into(),
            font_size: 11.5,
        },
        UiStyle {
            width: Some(w - 16.0),
            height: Some(20.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(panel, header);

    let mut entities: Vec<(Entity, String)> = Vec::new();
    let mut q = app.world.query_filtered::<(Entity, &SceneName), me_ecs::With<LocalTransform>>();
    for (e, name) in q.iter(&app.world) {
        entities.push((e, name.0.clone()));
    }
    entities.sort_by(|a, b| a.1.cmp(&b.1));

    for (e, name) in entities.into_iter().take(16) {
        let selected = state.selected == Some(e);
        let row = tree.spawn(
            format!("EntityRow_{}", e.to_bits()),
            WidgetKind::Button {
                label: name,
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(w - 16.0),
                height: Some(24.0),
                corner_radius: 4.0,
                fill_color: if selected {
                    [0.20, 0.38, 0.68, 1.0]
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

fn build_project_panel(tree: &mut UiTree, theme: &Theme, w: f32, h: f32) -> me_ui::UiNodeId {
    let panel = tree.spawn(
        "ProjectPanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            padding: 8.0,
            gap: 4.0,
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );
    let hdr = tree.spawn(
        "ProjectHeader",
        WidgetKind::Label {
            text: "PROJECT ASSETS".into(),
            font_size: 11.5,
        },
        UiStyle {
            width: Some(w - 16.0),
            height: Some(20.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(panel, hdr);
    for (id, label) in [
        ("AssetItem_Scene", "scenes/Main.mscene.ron"),
        ("AssetItem_Script", "scripts/main.js"),
        ("AssetItem_SunTemple", "samples-v2/orca-suntemple"),
        ("AssetItem_Sdk", "scripts/sdk/mengine.d.ts"),
    ] {
        let row = tree.spawn(
            id,
            WidgetKind::Label {
                text: label.into(),
                font_size: 12.0,
            },
            UiStyle {
                width: Some(w - 16.0),
                height: Some(22.0),
                corner_radius: 4.0,
                fill_color: theme.bg_surface,
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        tree.add_child(panel, row);
    }
    panel
}

fn build_inspector_panel(
    tree: &mut UiTree,
    theme: &Theme,
    app: &App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> me_ui::UiNodeId {
    let panel = tree.spawn(
        "InspectorPanel",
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
    let hdr = tree.spawn(
        "InspectorHeader",
        WidgetKind::Label {
            text: "INSPECTOR".into(),
            font_size: 11.5,
        },
        UiStyle {
            width: Some(w - 16.0),
            height: Some(20.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(panel, hdr);

    let mut lines: Vec<String> = Vec::new();
    if let Some(e) = state.selected {
        let name = app
            .world
            .get::<SceneName>(e)
            .map(|n| n.0.as_str())
            .unwrap_or("Entity");
        lines.push(format!("Entity: {name}"));
        if let Some(tr) = app.world.get::<LocalTransform>(e) {
            lines.push(format!(
                "Pos: {:.2}, {:.2}, {:.2}",
                tr.translation[0], tr.translation[1], tr.translation[2]
            ));
            lines.push(format!(
                "Scale: {:.2}, {:.2}, {:.2}",
                tr.scale[0], tr.scale[1], tr.scale[2]
            ));
        }
        if let Some(mr) = app.world.get::<MeshRenderer>(e) {
            lines.push(format!("Mesh ID: {}", mr.mesh_id));
            lines.push(format!("Metallic: {:.2}", mr.metallic));
            lines.push(format!("Roughness: {:.2}", mr.roughness));
            lines.push(format!("Albedo Tex: #{}", mr.albedo_tex));
        }
    } else {
        lines.push("No entity selected".into());
        lines.push("Click Hierarchy or Viewport".into());
    }
    let undo_depth = app
        .world
        .get_resource::<TransactionLog>()
        .map(|l| l.undo_len())
        .unwrap_or(0);
    lines.push(format!("Undo Stack: {undo_depth} tx"));
    lines.push(format!("Gizmo: {:?}", state.gizmo_mode));

    for (i, text) in lines.into_iter().enumerate() {
        let row = tree.spawn(
            format!("InspLine_{i}"),
            WidgetKind::Label {
                text,
                font_size: 12.0,
            },
            UiStyle {
                width: Some(w - 16.0),
                height: Some(24.0),
                padding: 4.0,
                corner_radius: 4.0,
                fill_color: theme.bg_surface,
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        tree.add_child(panel, row);
    }
    panel
}

fn build_console_panel(
    tree: &mut UiTree,
    theme: &Theme,
    app: &mut App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> me_ui::UiNodeId {
    let panel = tree.spawn(
        "ConsolePanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            padding: 8.0,
            gap: 4.0,
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );
    let hdr = tree.spawn(
        "ConsoleHeader",
        WidgetKind::Label {
            text: "CONSOLE · PROFILER".into(),
            font_size: 11.5,
        },
        UiStyle {
            width: Some(w - 16.0),
            height: Some(18.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    let status = tree.spawn(
        "ConsoleStatus",
        WidgetKind::Label {
            text: state.status_message.clone(),
            font_size: 12.0,
        },
        UiStyle {
            width: Some(w - 16.0),
            height: Some(24.0),
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    let draws = app.world.resource::<ExtractedScene>().draws.len();
    let entities = {
        let mut q = app.world.query_filtered::<Entity, me_ecs::With<LocalTransform>>();
        q.iter(&app.world).count()
    };
    let telemetry = tree.spawn(
        "ConsoleTelemetry",
        WidgetKind::Label {
            text: format!(
                "Entities: {entities}  |  Draws: {draws}  |  Agent Mode: {}  |  Sessions: {}",
                state.agent.sessions.active().mode.label(),
                state.agent.sessions.sessions.len()
            ),
            font_size: 11.5,
        },
        UiStyle {
            width: Some(w - 16.0),
            height: Some(22.0),
            text_color: [0.52, 0.78, 0.96, 1.0],
            ..Default::default()
        },
    );
    tree.add_child(panel, hdr);
    tree.add_child(panel, status);
    tree.add_child(panel, telemetry);
    panel
}
