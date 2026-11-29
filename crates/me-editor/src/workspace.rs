//! Pure-Rust native `me-editor` workspace layout built 100% on `me-ui`:
//! Unified Top Bar (Save / Load SunTemple 606k / Play / Gizmo / Grid / Undo / Views / FPS / Chat)
//! + Left Hierarchy + Center 3D Viewport (with floating HUD) + Bottom Multi-Tab Dock
//! + Editable Inspector + Right VS Code-style AI Agent Panel.

use crate::agent_panel::build_agent_panel;
use crate::inspector_panel::build_inspector_panel;
use crate::panels::{build_bottom_panel, build_hierarchy_panel};
use crate::state::EditorState;
use me_app::App;
use me_render::{DebugViewMode, ExtractedScene, GizmoMode};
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
            gap: 5.0,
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
            width: Some(88.0),
            height: Some(26.0),
            corner_radius: 5.0,
            fill_color: [0.18, 0.38, 0.72, 1.0],
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(topbar, brand);

    let play_lbl = if state.is_playing { "Stop" } else { "Play" };
    let debug_mode = app.world.resource::<ExtractedScene>().debug_mode;

    for (name, label, w, active) in [
        ("SaveSceneBtn", "Save", 48.0, false),
        ("LoadSunTempleBtn", "SunTemple 606k", 112.0, false),
        ("PlayButton", play_lbl, 52.0, state.is_playing),
        ("GizmoMoveBtn", "Move(W)", 64.0, state.gizmo_mode == GizmoMode::Translate),
        ("GizmoRotBtn", "Rot(E)", 54.0, state.gizmo_mode == GizmoMode::Rotate),
        ("GizmoScaleBtn", "Scale(R)", 64.0, state.gizmo_mode == GizmoMode::Scale),
        ("ToggleGridBtn", "Grid", 46.0, state.show_grid),
        ("UndoButton", "Undo", 48.0, false),
        ("RedoButton", "Redo", 48.0, false),
        ("ViewLitBtn", "Lit", 38.0, debug_mode == DebugViewMode::Lit),
        ("ViewNormBtn", "Norm", 48.0, debug_mode == DebugViewMode::Normal),
        ("ViewAlbBtn", "Alb", 38.0, debug_mode == DebugViewMode::Albedo),
        ("CopilotButton", "Chat", 48.0, state.show_agent_panel),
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
        format!(
            "{:.0} FPS ({:.2}ms)",
            1000.0 / state.last_frame_ms,
            state.last_frame_ms
        )
    } else {
        "Vulkan · Zero-Copy".into()
    };
    let stats_lbl = tree.spawn(
        "TopStatsLabel",
        WidgetKind::Label {
            text: fps_str,
            font_size: 11.5,
        },
        UiStyle {
            width: Some(130.0),
            height: Some(24.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(topbar, stats_lbl);
    tree.add_child(root, topbar);

    // 2. Main 4-Column Dock Body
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
            (usable_w * 0.45).max(380.0)
        } else {
            345.0
        }
    } else {
        0.0
    };
    let left_w = 225.0f32;
    let insp_w = 275.0f32;
    let gaps = if state.show_agent_panel { 18.0 } else { 12.0 };
    let center_w = (usable_w - left_w - insp_w - agent_w - gaps).max(260.0);

    // 2a. Left Hierarchy
    let hier = build_hierarchy_panel(&mut tree, theme, app, state, left_w, body_h);
    tree.add_child(body, hier);

    // 2b. Center: 3D Scene Viewport + Multi-Tab Bottom Dock (Assets / Console / Profiler / History)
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
    let bottom_h = 148.0;
    let vp_h = (body_h - bottom_h - 6.0).max(180.0);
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
            fill_color: [0.03, 0.04, 0.06, 1.0],
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );
    let bottom = build_bottom_panel(&mut tree, theme, app, state, center_w, bottom_h);
    tree.add_child(center_col, vp_slot);
    tree.add_child(center_col, bottom);
    tree.add_child(body, center_col);

    // 2c. Editable Inspector Column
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
