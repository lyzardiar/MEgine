//! Reference-matched Cocos PinK × Unity Flagship IDE Workspace Shell (keeping OLED + PinK palette):
//! - Row 1 (28px Menu Bar): PinK `M` mark + `MEngine v2` + `File/Edit/Assets/GameObject/Component/Window/Help`
//! - Row 2 (32px Tool Strip): Gizmo tools (`Select/Move/Rotate/Scale`) + `Pivot`/`Local` + green `Play/Pause/Step` + `Layers/Layout`
//! - Flush Docked Body: 38px Activity Rail + Left split (`Hierarchy` top / `Assets` bottom)
//!   + Center (`Scene/Game/Animator/Timeline` + 28px docked viewport toolbar + 3D viewport + `Console/Profiler/Undo`)
//!   + Right (`Inspector | Agent` tabs + live 3D GPU Material `Preview` sphere)
//! - 22px Bottom IDE Status Bar + Floating Overlay Popover Menus.

use crate::agent_panel::build_agent_panel;
use crate::console_panel::build_bottom_console_panel;
use crate::inspector_panel::build_right_inspector_dock;
use crate::panels::{build_assets_tree_panel, build_hierarchy_panel};
use crate::state::{EditorState, OpenMenu, RailTab};
use crate::viewport_tabs::{attach_active_popover, build_center_viewport_panel};
use me_app::App;
use me_render::{ExtractedScene, GizmoMode};
use me_ui::{DockWorkspace, FlexDir, Theme, UiNodeId, UiStyle, UiTree, WidgetKind};

const MENU_BG: [f32; 4] = [0.052, 0.056, 0.074, 1.0];
const RAIL_BG: [f32; 4] = [0.058, 0.064, 0.084, 1.0];
const STATUS_BG: [f32; 4] = [0.048, 0.052, 0.068, 1.0];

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
            padding: 0.0,
            gap: 0.0,
            fill_color: theme.bg_canvas,
            ..Default::default()
        },
    );

    // 1. Two-Tier Top IDE Chrome (28px Menu Bar + 32px Main Tool Strip)
    let menubar = build_menu_bar(&mut tree, theme, state, width);
    let toolbar = build_tool_strip(&mut tree, theme, state, width);
    tree.add_child(root, menubar);
    tree.add_child(root, toolbar);

    // 2. Main Flush Docked Body
    let status_h = 22.0;
    let body_h = (height - 28.0 - 32.0 - status_h).max(200.0);
    let body = tree.spawn(
        "DockBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(width),
            height: Some(body_h),
            gap: 0.0,
            ..Default::default()
        },
    );

    // 2a. Slim 38px Left Activity Rail
    let rail_w = 38.0f32;
    let rail = build_activity_rail(&mut tree, theme, state, rail_w, body_h);
    tree.add_child(body, rail);

    let agent_w = if state.show_agent_panel {
        state.agent_w.clamp(250.0, 460.0)
    } else {
        0.0
    };
    let left_w = state.left_w.clamp(175.0, 360.0);
    let insp_w = state.insp_w.clamp(260.0, 420.0);
    let split_total = if state.show_agent_panel { 9.0 } else { 6.0 };
    let center_w = (width - rail_w - left_w - insp_w - agent_w - split_total).max(320.0);

    // 2b. Left Column: Top Hierarchy Tree + Bottom Assets Tree (just like reference!)
    let left_col = tree.spawn(
        "LeftTreeColumn",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(left_w),
            height: Some(body_h),
            gap: 0.0,
            ..Default::default()
        },
    );
    let hier_h = ((body_h - 3.0) * state.left_split_ratio.clamp(0.32, 0.78)).round();
    let asset_h = (body_h - hier_h - 3.0).max(120.0);
    let hier = build_hierarchy_panel(&mut tree, theme, app, state, left_w, hier_h);
    let sp_left_v = h_splitter(&mut tree, "Splitter_LeftV", left_w, theme);
    let assets = build_assets_tree_panel(&mut tree, theme, state, left_w, asset_h);
    tree.add_child(left_col, hier);
    tree.add_child(left_col, sp_left_v);
    tree.add_child(left_col, assets);
    tree.add_child(body, left_col);

    // Vertical Splitter between Left Trees and Center
    let sp_left = v_splitter(&mut tree, "Splitter_Left", body_h, theme);
    tree.add_child(body, sp_left);

    // 2c. Center Column: Scene/Game/Animator/Timeline Viewport + Bottom Console/Profiler/Undo
    let center_col = tree.spawn(
        "CenterColumn",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(center_w),
            height: Some(body_h),
            gap: 0.0,
            ..Default::default()
        },
    );
    let bottom_h = state.bottom_h.clamp(120.0, (body_h - 220.0).max(130.0));
    let vp_h = (body_h - bottom_h - 3.0).max(200.0);
    let scene_ref = app.world.resource::<ExtractedScene>();
    let center_vp = build_center_viewport_panel(&mut tree, theme, scene_ref, state, center_w, vp_h);
    let sp_bottom = h_splitter(&mut tree, "Splitter_Bottom", center_w, theme);
    let bottom = build_bottom_console_panel(&mut tree, theme, app, state, center_w, bottom_h);
    tree.add_child(center_col, center_vp);
    tree.add_child(center_col, sp_bottom);
    tree.add_child(center_col, bottom);
    tree.add_child(body, center_col);

    // Vertical Splitter between Center and Right Inspector/Agent Dock
    let sp_insp = v_splitter(&mut tree, "Splitter_Insp", body_h, theme);
    tree.add_child(body, sp_insp);

    // 2d. Right Column: Tabbed `Inspector | Agent` + Live 3D GPU Material `Preview` Sphere
    let right_dock = build_right_inspector_dock(&mut tree, theme, app, state, insp_w, body_h);
    tree.add_child(body, right_dock);

    // Optional Split Side-by-Side AI Agent Panel (when toggled via Layout -> Split AI)
    if state.show_agent_panel {
        let sp_agent = v_splitter(&mut tree, "Splitter_Agent", body_h, theme);
        let agent_panel = build_agent_panel(&mut tree, state, agent_w, body_h);
        tree.add_child(body, sp_agent);
        tree.add_child(body, agent_panel);
    }
    tree.add_child(root, body);

    // 3. 22px Bottom Full-Width Status Bar
    let status_bar = build_status_bar(&mut tree, theme, state, width, status_h);
    tree.add_child(root, status_bar);

    // 4. Floating Overlay Popover Menus
    attach_active_popover(&mut tree, root, theme, state);

    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn build_menu_bar(tree: &mut UiTree, theme: &Theme, state: &EditorState, w: f32) -> UiNodeId {
    let bar = tree.spawn(
        "TopMenuBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(28.0),
            padding: 4.0,
            gap: 2.0,
            border_width: 1.0,
            fill_color: MENU_BG,
            border_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    // Signature PinK `M` Logo Mark + `MEngine v2`
    let mark = tree.spawn(
        "BrandLogoMark",
        WidgetKind::Button { label: "M".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(20.0),
            height: Some(20.0),
            corner_radius: 4.0,
            fill_color: theme.accent,
            text_color: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        },
    );
    let brand_txt = tree.spawn(
        "BrandTitle",
        WidgetKind::Label { text: "MEngine v2".into(), font_size: 12.0 },
        UiStyle { width: Some(74.0), height: Some(20.0), text_color: theme.text_primary, ..Default::default() },
    );
    tree.add_child(bar, mark);
    tree.add_child(bar, brand_txt);

    for (id, lbl, mw, menu_kind) in [
        ("Menu_File", "File", 38.0, OpenMenu::File),
        ("Menu_Edit", "Edit", 38.0, OpenMenu::Edit),
        ("Menu_Assets", "Assets", 52.0, OpenMenu::Assets),
        ("Menu_GameObject", "GameObject", 82.0, OpenMenu::GameObject),
        ("Menu_Component", "Component", 78.0, OpenMenu::Component),
        ("Menu_Window", "Window", 58.0, OpenMenu::Window),
        ("Menu_Help", "Help", 42.0, OpenMenu::Help),
    ] {
        let open = state.open_menu == menu_kind;
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(mw),
                height: Some(20.0),
                corner_radius: 3.0,
                fill_color: if open { state.accent.soft_tint() } else { [0.0; 4] },
                text_color: if open { [1.0, 1.0, 1.0, 1.0] } else { [0.80, 0.83, 0.89, 1.0] },
                ..Default::default()
            },
        );
        tree.add_child(bar, b);
    }

    let left_used = 20.0 + 74.0 + 388.0 + 32.0;
    let right_used = 174.0;
    let mid_w = (w - left_used - right_used).max(120.0);
    let title = tree.spawn(
        "WindowSceneTitle",
        WidgetKind::Button {
            label: format!("{}  ·  Scene Editor", state.active_scene_name),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(mid_w),
            height: Some(20.0),
            fill_color: [0.0; 4],
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(bar, title);

    let sun_btn = tree.spawn(
        "LoadSunTempleBtn",
        WidgetKind::Button { label: "SunTemple 606k".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(106.0),
            height: Some(20.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: theme.bg_surface,
            border_color: theme.border,
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    let accent_btn = tree.spawn(
        "AccentBtn",
        WidgetKind::Button { label: state.accent.label().into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(52.0),
            height: Some(20.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: state.accent.soft_tint(),
            border_color: theme.accent,
            text_color: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        },
    );
    tree.add_child(bar, sun_btn);
    tree.add_child(bar, accent_btn);
    bar
}

fn build_tool_strip(tree: &mut UiTree, theme: &Theme, state: &EditorState, w: f32) -> UiNodeId {
    let bar = tree.spawn(
        "MainToolStrip",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(32.0),
            padding: 4.0,
            gap: 4.0,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    // Left Gizmo Tool Cluster (`Hand`, `Move`, `Rot`, `Scale`) + `Pivot v` + `Local v`
    for (id, lbl, tw, active) in [
        ("GizmoMoveBtn", "Move", 48.0, state.gizmo_mode == GizmoMode::Translate),
        ("GizmoRotBtn", "Rot", 40.0, state.gizmo_mode == GizmoMode::Rotate),
        ("GizmoScaleBtn", "Scale", 46.0, state.gizmo_mode == GizmoMode::Scale),
        ("ToggleGridBtn", "Grid", 42.0, state.show_grid),
    ] {
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(tw),
                height: Some(22.0),
                corner_radius: 3.0,
                border_width: if active { 0.0 } else { 1.0 },
                fill_color: if active { theme.accent } else { theme.bg_surface },
                border_color: theme.border,
                text_color: if active { [1.0, 1.0, 1.0, 1.0] } else { theme.text_primary },
                ..Default::default()
            },
        );
        tree.add_child(bar, b);
    }
    let pivot_btn = flat_dd_btn(tree, "TogglePivotBtn", if state.pivot_center { "Center v" } else { "Pivot v" }, 66.0, theme);
    let space_btn = flat_dd_btn(tree, "ToggleSpaceBtn", if state.space_world { "World v" } else { "Local v" }, 66.0, theme);
    tree.add_child(bar, pivot_btn);
    tree.add_child(bar, space_btn);

    let left_used = 176.0 + 144.0 + 28.0;
    let center_w = 186.0;
    let right_w = 166.0;
    let sp_l_w = ((w - left_used - center_w - right_w) * 0.45).max(8.0);
    let sp_l = tree.spawn("ToolSpacerL", WidgetKind::Panel, UiStyle { width: Some(sp_l_w), height: Some(22.0), ..Default::default() });
    tree.add_child(bar, sp_l);

    // Center Green Play / Stop + Pause + Undo / Redo Capsule
    let play_btn = tree.spawn(
        "PlayButton",
        WidgetKind::Button {
            label: if state.is_playing { "[] Stop" } else { "> Play" }.into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(66.0),
            height: Some(22.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: if state.is_playing { theme.accent } else { [0.11, 0.24, 0.16, 1.0] },
            border_color: if state.is_playing { theme.accent } else { [0.22, 0.72, 0.44, 1.0] },
            text_color: if state.is_playing { [1.0, 1.0, 1.0, 1.0] } else { [0.35, 0.94, 0.56, 1.0] },
            ..Default::default()
        },
    );
    let undo_btn = flat_dd_btn(tree, "UndoButton", "Undo", 48.0, theme);
    let redo_btn = flat_dd_btn(tree, "RedoButton", "Redo", 48.0, theme);
    tree.add_child(bar, play_btn);
    tree.add_child(bar, undo_btn);
    tree.add_child(bar, redo_btn);

    let sp_r_w = (w - left_used - sp_l_w - center_w - right_w).max(8.0);
    let sp_r = tree.spawn("ToolSpacerR", WidgetKind::Panel, UiStyle { width: Some(sp_r_w), height: Some(22.0), ..Default::default() });
    tree.add_child(bar, sp_r);

    // Right: Save + `Layout v` (Default / Split AI)
    let save_btn = flat_dd_btn(tree, "SaveSceneBtn", "Save", 48.0, theme);
    let layout_btn = flat_dd_btn(tree, "Menu_Layout", if state.show_agent_panel { "Split AI v" } else { "Layout v" }, 84.0, theme);
    tree.add_child(bar, save_btn);
    tree.add_child(bar, layout_btn);
    bar
}

fn build_activity_rail(tree: &mut UiTree, theme: &Theme, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let rail = tree.spawn(
        "ActivityRail",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            padding: 3.0,
            gap: 5.0,
            border_width: 1.0,
            fill_color: RAIL_BG,
            border_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    for (id, lbl, active) in [
        ("Rail_Scene", "SCN", state.rail_tab == RailTab::Scene),
        ("Rail_Assets", "AST", state.rail_tab == RailTab::Assets),
        ("Rail_Console", "LOG", state.rail_tab == RailTab::Console),
        ("Rail_Profiler", "PRF", state.rail_tab == RailTab::Profiler),
        ("CopilotButton", "AI", state.show_agent_panel || state.right_tab == crate::state::RightTab::Agent),
    ] {
        let btn = tree.spawn(
            id,
            WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(w - 6.0),
                height: Some(32.0),
                corner_radius: 4.0,
                fill_color: if active { state.accent.soft_tint() } else { [0.0; 4] },
                text_color: if active { theme.accent } else { theme.text_muted },
                clip_children: true,
                ..Default::default()
            },
        );
        if active {
            let stripe = tree.spawn(
                format!("{id}_Stripe"),
                WidgetKind::Panel,
                UiStyle {
                    width: Some(2.5),
                    height: Some(20.0),
                    fill_color: theme.accent,
                    absolute_pos: Some([0.0, 6.0]),
                    ..Default::default()
                },
            );
            tree.add_child(btn, stripe);
        }
        tree.add_child(rail, btn);
    }
    rail
}

fn build_status_bar(tree: &mut UiTree, theme: &Theme, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let bar = tree.spawn(
        "IdeStatusBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(h),
            padding: 3.0,
            gap: 8.0,
            border_width: 1.0,
            fill_color: STATUS_BG,
            border_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    let dot = tree.spawn(
        "StatusHealthDot",
        WidgetKind::Panel,
        UiStyle {
            width: Some(7.0),
            height: Some(7.0),
            corner_radius: 3.5,
            fill_color: [0.22, 0.84, 0.50, 1.0],
            absolute_pos: Some([10.0, 7.5]),
            ..Default::default()
        },
    );
    let left_lbl = tree.spawn(
        "StatusLeftMsg",
        WidgetKind::Label {
            text: format!("     Ready   |   {}", state.status_message),
            font_size: 11.0,
        },
        UiStyle { width: Some((w - 260.0).max(160.0)), height: Some(16.0), text_color: theme.text_muted, ..Default::default() },
    );
    let right_lbl = tree.spawn(
        "StatusRightPerf",
        WidgetKind::Label {
            text: format!("{:.0} FPS ({:.2} ms CPU)   |   Vulkan", state.fps_ewma, state.render_cpu_ms),
            font_size: 11.0,
        },
        UiStyle { width: Some(235.0), height: Some(16.0), text_color: theme.text_muted, ..Default::default() },
    );
    tree.add_child(bar, dot);
    tree.add_child(bar, left_lbl);
    tree.add_child(bar, right_lbl);
    bar
}

fn flat_dd_btn(tree: &mut UiTree, id: &str, label: &str, w: f32, theme: &Theme) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(w),
            height: Some(22.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: theme.bg_surface,
            border_color: theme.border,
            text_color: theme.text_primary,
            ..Default::default()
        },
    )
}

fn v_splitter(tree: &mut UiTree, id: &str, h: f32, theme: &Theme) -> UiNodeId {
    tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(3.0), height: Some(h), fill_color: theme.bg_canvas, ..Default::default() })
}

fn h_splitter(tree: &mut UiTree, id: &str, w: f32, theme: &Theme) -> UiNodeId {
    tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(w), height: Some(3.0), fill_color: theme.bg_canvas, ..Default::default() })
}
