//! Cocos PinK × Unity Flagship IDE Workspace Shell built 100% on `me-ui`:
//! - 40px Top Bar: Brand pill + `File / Edit / GameObject / Window` dropdown triggers
//!   + centered Scene pill & Play/Undo capsule + `SunTemple 606k` + Theme Accent + AI toggle
//! - 44px Left Activity Rail (`SCN` / `AST` / `LOG` / `PRF` / `AI`) with glowing active bar
//! - Draggable 5px Panel Splitters (`Splitter_Left`, `Splitter_Bottom`, `Splitter_Insp`, `Splitter_Agent`)
//! - Center multi-tab workspace (`Scene | Game | Animator | Timeline`) with frosted-glass 3D HUD
//! - 24px Bottom IDE Status Bar + Floating Overlay Popover Menus.

use crate::agent_panel::build_agent_panel;
use crate::inspector_panel::build_inspector_panel;
use crate::panels::{build_bottom_panel, build_hierarchy_panel};
use crate::state::{EditorState, OpenMenu, RailTab};
use crate::viewport_tabs::{attach_active_popover, build_center_viewport_panel};
use me_app::App;
use me_render::ExtractedScene;
use me_scene::TransactionLog;
use me_ui::{DockWorkspace, FlexDir, Theme, UiNodeId, UiStyle, UiTree, WidgetKind};

const RAIL_BG: [f32; 4] = [0.055, 0.060, 0.080, 1.0];
const STATUS_BG: [f32; 4] = [0.052, 0.058, 0.076, 1.0];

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
            padding: 4.0,
            gap: 4.0,
            fill_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    let usable_w = (width - 8.0).max(400.0);

    // 1. 40px Flagship Top IDE Bar
    let topbar = build_top_bar(&mut tree, theme, state, usable_w);
    tree.add_child(root, topbar);

    // 2. Main IDE Body (Activity Rail + Hierarchy + Splitters + Center + Inspector + Agent)
    let status_h = 24.0;
    let body_h = (height - 8.0 - 40.0 - status_h - 8.0).max(200.0);
    let body = tree.spawn(
        "DockBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(usable_w),
            height: Some(body_h),
            gap: 0.0,
            ..Default::default()
        },
    );

    let rail_w = 44.0f32;
    let rail = build_activity_rail(&mut tree, theme, state, rail_w, body_h);
    tree.add_child(body, rail);

    // Tiny gap after rail
    let rail_gap = tree.spawn(
        "RailSpacer",
        WidgetKind::Panel,
        UiStyle { width: Some(4.0), height: Some(body_h), ..Default::default() },
    );
    tree.add_child(body, rail_gap);

    let agent_w = if state.show_agent_panel {
        if state.agent_panel_maximized {
            (usable_w * 0.44).clamp(360.0, 620.0)
        } else {
            state.agent_w.clamp(240.0, 520.0)
        }
    } else {
        0.0
    };
    let left_w = state.left_w.clamp(165.0, 360.0);
    let insp_w = state.insp_w.clamp(220.0, 420.0);
    let split_total = if state.show_agent_panel { 18.0 } else { 12.0 };
    let center_w = (usable_w - rail_w - 4.0 - left_w - insp_w - agent_w - split_total).max(260.0);

    // 2a. Left Hierarchy
    let hier = build_hierarchy_panel(&mut tree, theme, app, state, left_w, body_h);
    tree.add_child(body, hier);

    // Draggable Left Splitter
    let sp_left = v_splitter(&mut tree, "Splitter_Left", body_h, theme);
    tree.add_child(body, sp_left);

    // 2b. Center Column (Multi-Tab Viewport + Horizontal Splitter + Bottom Dock)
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
    let bottom_h = state.bottom_h.clamp(115.0, (body_h - 190.0).max(120.0));
    let vp_h = (body_h - bottom_h - 6.0).max(180.0);
    let scene_ref = app.world.resource::<ExtractedScene>();
    let center_vp = build_center_viewport_panel(&mut tree, theme, scene_ref, state, center_w, vp_h);
    let sp_bottom = h_splitter(&mut tree, "Splitter_Bottom", center_w, theme);
    let bottom = build_bottom_panel(&mut tree, theme, app, state, center_w, bottom_h);
    tree.add_child(center_col, center_vp);
    tree.add_child(center_col, sp_bottom);
    tree.add_child(center_col, bottom);
    tree.add_child(body, center_col);

    // Draggable Inspector Splitter
    let sp_insp = v_splitter(&mut tree, "Splitter_Insp", body_h, theme);
    tree.add_child(body, sp_insp);

    // 2c. Inspector Column
    let inspector = build_inspector_panel(&mut tree, theme, app, state, insp_w, body_h);
    tree.add_child(body, inspector);

    // 2d. Right VS Code-style AI Agent Column
    if state.show_agent_panel {
        let sp_agent = v_splitter(&mut tree, "Splitter_Agent", body_h, theme);
        let agent_panel = build_agent_panel(&mut tree, state, agent_w, body_h);
        tree.add_child(body, sp_agent);
        tree.add_child(body, agent_panel);
    }
    tree.add_child(root, body);

    // 3. 24px Bottom IDE Status Bar
    let status_bar = build_status_bar(&mut tree, theme, app, state, usable_w, status_h);
    tree.add_child(root, status_bar);

    // 4. Floating Overlay Popover Menus (File / Edit / GameObject / Window / +Add Component)
    attach_active_popover(&mut tree, root, theme, state);

    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn build_top_bar(tree: &mut UiTree, theme: &Theme, state: &EditorState, usable_w: f32) -> UiNodeId {
    let topbar = tree.spawn(
        "TopToolbar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(usable_w),
            height: Some(40.0),
            padding: 6.0,
            gap: 5.0,
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            ..Default::default()
        },
    );

    // Signature Cocos PinK / Accent Brand Pill
    let brand = tree.spawn(
        "BrandBadge",
        WidgetKind::Button { label: "MEngine v2".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(92.0),
            height: Some(26.0),
            corner_radius: 6.0,
            fill_color: theme.accent,
            text_color: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        },
    );
    tree.add_child(topbar, brand);

    // Real Dropdown Menu Triggers (`File`, `Edit`, `GameObject`, `Window`)
    for (id, lbl, mw, menu_kind) in [
        ("Menu_File", "File", 44.0, OpenMenu::File),
        ("Menu_Edit", "Edit", 44.0, OpenMenu::Edit),
        ("Menu_GameObject", "GameObject", 82.0, OpenMenu::GameObject),
        ("Menu_Window", "Window", 60.0, OpenMenu::Window),
    ] {
        let open = state.open_menu == menu_kind;
        let btn = tree.spawn(
            id,
            WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(mw),
                height: Some(26.0),
                corner_radius: 5.0,
                border_width: if open { 1.0 } else { 0.0 },
                fill_color: if open { state.accent.soft_tint() } else { [0.0; 4] },
                border_color: theme.accent,
                text_color: if open { [1.0, 1.0, 1.0, 1.0] } else { theme.text_primary },
                ..Default::default()
            },
        );
        tree.add_child(topbar, btn);
    }

    // Left Flex Spacer to Center the Play / Scene Capsule
    let left_used = 92.0 + 44.0 + 44.0 + 82.0 + 60.0 + 36.0;
    let center_block_w = 152.0 + 76.0 + 54.0 + 54.0 + 18.0;
    let right_block_w = 114.0 + 68.0 + 52.0 + 52.0 + 24.0;
    let flex_l = ((usable_w - left_used - center_block_w - right_block_w) * 0.45).max(8.0);
    let sp_l = tree.spawn(
        "TopSpacerL",
        WidgetKind::Panel,
        UiStyle { width: Some(flex_l), height: Some(26.0), ..Default::default() },
    );
    tree.add_child(topbar, sp_l);

    // Center Scene Pill + Play Capsule + Undo / Redo
    let scene_pill = tree.spawn(
        "ActiveScenePill",
        WidgetKind::Button {
            label: format!("*  {}", state.active_scene_name),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(152.0),
            height: Some(26.0),
            corner_radius: 6.0,
            border_width: 1.0,
            fill_color: [0.055, 0.060, 0.080, 1.0],
            border_color: theme.border,
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    let play_btn = tree.spawn(
        "PlayButton",
        WidgetKind::Button {
            label: if state.is_playing { "[] Stop" } else { "> Play" }.into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(74.0),
            height: Some(26.0),
            corner_radius: 6.0,
            border_width: 1.0,
            fill_color: if state.is_playing { theme.accent } else { [0.12, 0.24, 0.18, 1.0] },
            border_color: if state.is_playing { theme.accent } else { [0.22, 0.68, 0.44, 1.0] },
            text_color: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        },
    );
    let undo_btn = top_pill(tree, "UndoButton", "Undo", 50.0, false, theme);
    let redo_btn = top_pill(tree, "RedoButton", "Redo", 50.0, false, theme);
    tree.add_child(topbar, scene_pill);
    tree.add_child(topbar, play_btn);
    tree.add_child(topbar, undo_btn);
    tree.add_child(topbar, redo_btn);

    let flex_r = (usable_w - left_used - flex_l - center_block_w - right_block_w).max(8.0);
    let sp_r = tree.spawn(
        "TopSpacerR",
        WidgetKind::Panel,
        UiStyle { width: Some(flex_r), height: Some(26.0), ..Default::default() },
    );
    tree.add_child(topbar, sp_r);

    // Right Controls: Save | SunTemple 606k | Accent Theme (`PinK`) | AI Panel Toggle
    let save_btn = top_pill(tree, "SaveSceneBtn", "Save", 48.0, false, theme);
    let sun_btn = top_pill(tree, "LoadSunTempleBtn", "SunTemple 606k", 112.0, false, theme);
    let accent_btn = tree.spawn(
        "AccentBtn",
        WidgetKind::Button {
            label: state.accent.label().into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(58.0),
            height: Some(26.0),
            corner_radius: 6.0,
            border_width: 1.0,
            fill_color: state.accent.soft_tint(),
            border_color: theme.accent,
            text_color: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        },
    );
    let ai_btn = top_pill(tree, "CopilotButton", "AI", 40.0, state.show_agent_panel, theme);
    tree.add_child(topbar, save_btn);
    tree.add_child(topbar, sun_btn);
    tree.add_child(topbar, accent_btn);
    tree.add_child(topbar, ai_btn);
    topbar
}

fn build_activity_rail(
    tree: &mut UiTree,
    theme: &Theme,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let rail = tree.spawn(
        "ActivityRail",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            padding: 4.0,
            gap: 6.0,
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: RAIL_BG,
            border_color: theme.border,
            ..Default::default()
        },
    );
    let items = [
        ("Rail_Scene", "SCN", state.rail_tab == RailTab::Scene),
        ("Rail_Assets", "AST", state.rail_tab == RailTab::Assets),
        ("Rail_Console", "LOG", state.rail_tab == RailTab::Console),
        ("Rail_Profiler", "PRF", state.rail_tab == RailTab::Profiler),
        ("CopilotButton", "AI", state.show_agent_panel),
    ];
    for (id, lbl, active) in items {
        let btn = tree.spawn(
            id,
            WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(w - 8.0),
                height: Some(34.0),
                corner_radius: 6.0,
                border_width: if active { 1.0 } else { 0.0 },
                fill_color: if active { state.accent.soft_tint() } else { [0.0; 4] },
                border_color: theme.accent,
                text_color: if active { [1.0, 1.0, 1.0, 1.0] } else { theme.text_muted },
                clip_children: true,
                ..Default::default()
            },
        );
        if active {
            let bar = tree.spawn(
                format!("{id}_Stripe"),
                WidgetKind::Panel,
                UiStyle {
                    width: Some(3.0),
                    height: Some(22.0),
                    corner_radius: 1.5,
                    fill_color: theme.accent,
                    absolute_pos: Some([0.0, 6.0]),
                    ..Default::default()
                },
            );
            tree.add_child(btn, bar);
        }
        tree.add_child(rail, btn);
    }
    rail
}

fn build_status_bar(
    tree: &mut UiTree,
    theme: &Theme,
    app: &App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let bar = tree.spawn(
        "IdeStatusBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(h),
            padding: 4.0,
            gap: 10.0,
            corner_radius: 5.0,
            border_width: 1.0,
            fill_color: STATUS_BG,
            border_color: theme.border,
            ..Default::default()
        },
    );
    let undo_len = app
        .world
        .get_resource::<TransactionLog>()
        .map(|l| l.undo_len())
        .unwrap_or(0);
    let draws = app.world.resource::<ExtractedScene>().draws.len();

    let dot = tree.spawn(
        "StatusHealthDot",
        WidgetKind::Panel,
        UiStyle {
            width: Some(8.0),
            height: Some(8.0),
            corner_radius: 4.0,
            fill_color: [0.18, 0.82, 0.48, 1.0],
            absolute_pos: Some([8.0, 8.0]),
            ..Default::default()
        },
    );
    let left_lbl = tree.spawn(
        "StatusLeftMsg",
        WidgetKind::Label {
            text: format!("    0 Err · 0 Warn   |   {}", state.status_message),
            font_size: 11.0,
        },
        UiStyle {
            width: Some((w - 390.0).max(120.0)),
            height: Some(16.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    let right_lbl = tree.spawn(
        "StatusRightPerf",
        WidgetKind::Label {
            text: format!(
                "Undo: {undo_len}  |  Draws: {draws}  |  {:.0} FPS ({:.2} ms CPU)  |  Vulkan Zero-Copy",
                state.fps_ewma, state.render_cpu_ms
            ),
            font_size: 11.0,
        },
        UiStyle {
            width: Some(365.0),
            height: Some(16.0),
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(bar, dot);
    tree.add_child(bar, left_lbl);
    tree.add_child(bar, right_lbl);
    bar
}

fn v_splitter(tree: &mut UiTree, id: &str, h: f32, theme: &Theme) -> UiNodeId {
    let sp = tree.spawn(
        id,
        WidgetKind::Panel,
        UiStyle { width: Some(6.0), height: Some(h), ..Default::default() },
    );
    let pill = tree.spawn(
        format!("{id}_Stripe"),
        WidgetKind::Panel,
        UiStyle {
            width: Some(2.0),
            height: Some(38.0),
            corner_radius: 1.0,
            fill_color: theme.border,
            absolute_pos: Some([2.0, (h * 0.5 - 19.0).max(8.0)]),
            ..Default::default()
        },
    );
    tree.add_child(sp, pill);
    sp
}

fn h_splitter(tree: &mut UiTree, id: &str, w: f32, theme: &Theme) -> UiNodeId {
    let sp = tree.spawn(
        id,
        WidgetKind::Panel,
        UiStyle { width: Some(w), height: Some(6.0), ..Default::default() },
    );
    let pill = tree.spawn(
        format!("{id}_Stripe"),
        WidgetKind::Panel,
        UiStyle {
            width: Some(46.0),
            height: Some(2.0),
            corner_radius: 1.0,
            fill_color: theme.border,
            absolute_pos: Some([(w * 0.5 - 23.0).max(8.0), 2.0]),
            ..Default::default()
        },
    );
    tree.add_child(sp, pill);
    sp
}

fn top_pill(tree: &mut UiTree, id: &str, label: &str, w: f32, active: bool, theme: &Theme) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(w),
            height: Some(26.0),
            corner_radius: 5.0,
            border_width: 1.0,
            fill_color: if active { theme.accent } else { theme.bg_surface },
            border_color: if active { theme.accent } else { theme.border },
            text_color: if active { [1.0, 1.0, 1.0, 1.0] } else { theme.text_primary },
            ..Default::default()
        },
    )
}
