//! Center multi-tab workspace (`Scene` / `Game` / `Animator` / `Timeline`),
//! docked 28px Viewport Sub-Toolbar (`Shaded v | Grid 1.0 | Snap 0.5 | Gizmos`),
//! sleek top-right 3D Axis Orientation HUD (`+X/+Y/+Z/3D`), and floating Dropdown Popovers.

use crate::state::{CenterTab, EditorState, OpenMenu};
use me_render::{DebugViewMode, ExtractedScene};
use me_ui::{FlexDir, Theme, UiNodeId, UiStyle, UiTree, WidgetKind};

const TAB_BAR_BG: [f32; 4] = [0.056, 0.062, 0.082, 1.0];
const SUB_BAR_BG: [f32; 4] = [0.088, 0.096, 0.124, 1.0];
const GLASS_BG: [f32; 4] = [0.065, 0.072, 0.098, 0.78];
const POPOVER_BG: [f32; 4] = [0.092, 0.100, 0.132, 0.98];

pub fn build_center_viewport_panel(
    tree: &mut UiTree,
    theme: &Theme,
    scene: &ExtractedScene,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let container = tree.spawn(
        "CenterViewportCard",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            fill_color: theme.bg_panel,
            clip_children: true,
            ..Default::default()
        },
    );

    // 1. 28px Scene Tab Bar with crisp 2px TOP PinK indicator (matching reference!)
    let tab_bar = tree.spawn(
        "ViewportTabBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(28.0),
            gap: 1.0,
            fill_color: TAB_BAR_BG,
            ..Default::default()
        },
    );
    let scene_tab_lbl = format!("{}  x", state.active_scene_name);
    for (id, label, tab, tw) in [
        ("CenterTab_Scene", scene_tab_lbl.as_str(), CenterTab::Scene, 148.0),
        ("CenterTab_Game", "Game", CenterTab::Game, 68.0),
        ("CenterTab_Animator", "Animator", CenterTab::Animator, 82.0),
        ("CenterTab_Timeline", "Timeline", CenterTab::Timeline, 82.0),
    ] {
        let active = state.center_tab == tab;
        let btn = top_accent_tab(tree, id, label, tw, 28.0, active, theme);
        tree.add_child(tab_bar, btn);
    }
    tree.add_child(container, tab_bar);

    // 2. 28px Docked Viewport Sub-Toolbar ABOVE the 3D canvas (zero clutter on 3D view!)
    let sub_bar = tree.spawn(
        "ViewportSubToolbar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(28.0),
            padding: 3.0,
            gap: 5.0,
            border_width: 1.0,
            fill_color: SUB_BAR_BG,
            border_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    let shade_lbl = match scene.debug_mode {
        DebugViewMode::Lit => "Shaded v",
        DebugViewMode::Normal => "Normal v",
        DebugViewMode::Albedo => "Albedo v",
        _ => "Shaded v",
    };
    let shade_btn = sub_pill(tree, "CycleShadingBtn", shade_lbl, 76.0, false, theme);
    let lit_btn = sub_pill(tree, "ViewLitBtn", "Lit", 34.0, scene.debug_mode == DebugViewMode::Lit, theme);
    let norm_btn = sub_pill(tree, "ViewNormBtn", "Norm", 44.0, scene.debug_mode == DebugViewMode::Normal, theme);
    let alb_btn = sub_pill(tree, "ViewAlbBtn", "Alb", 34.0, scene.debug_mode == DebugViewMode::Albedo, theme);
    let grid_btn = sub_pill(tree, "ToggleGridBtn", &format!("Grid  {:.1}", state.grid_step), 66.0, state.show_grid, theme);
    let snap_btn = sub_pill(tree, "CycleSnapBtn", &format!("Snap  {:.1}", state.snap_step), 66.0, false, theme);
    let sp_w = (w - 360.0 - 118.0).max(8.0);
    let sp = tree.spawn("VpSubSpacer", WidgetKind::Panel, UiStyle { width: Some(sp_w), height: Some(20.0), ..Default::default() });
    let gizmo_btn = sub_pill(tree, "InspFocusBtn", "Focus (F)", 66.0, false, theme);
    let giz_lbl = sub_pill(tree, "GizmoMoveBtn", "Gizmos", 54.0, true, theme);
    for child in [shade_btn, lit_btn, norm_btn, alb_btn, grid_btn, snap_btn, sp, gizmo_btn, giz_lbl] {
        tree.add_child(sub_bar, child);
    }
    tree.add_child(container, sub_bar);

    let inner_h = (h - 56.0).max(140.0);
    match state.center_tab {
        CenterTab::Scene | CenterTab::Game => {
            let vp_slot = tree.spawn(
                "scene_view",
                WidgetKind::ViewportSlot {
                    view_id: 0,
                    title: if state.center_tab == CenterTab::Game { "Game".into() } else { "Scene".into() },
                },
                UiStyle {
                    width: Some(w),
                    height: Some(inner_h),
                    fill_color: [0.02, 0.025, 0.04, 1.0],
                    clip_children: true,
                    ..Default::default()
                },
            );

            // Compact Top-Right 3D Axis Orientation Widget ONLY (clean unobstructed 3D viewport!)
            if state.center_tab == CenterTab::Scene {
                let axis_w = 132.0f32;
                let axis_hud = tree.spawn(
                    "ViewportAxisHud",
                    WidgetKind::Panel,
                    UiStyle {
                        direction: FlexDir::Row,
                        width: Some(axis_w),
                        height: Some(26.0),
                        padding: 3.0,
                        gap: 3.0,
                        corner_radius: 5.0,
                        border_width: 1.0,
                        fill_color: GLASS_BG,
                        border_color: theme.border,
                        overlay: true,
                        absolute_pos: Some([(w - axis_w - 10.0).max(12.0), 10.0]),
                        ..Default::default()
                    },
                );
                for (id, lbl, col) in [
                    ("CamPreset_X", "+X", [0.84, 0.24, 0.26, 0.92]),
                    ("CamPreset_Y", "+Y", [0.20, 0.74, 0.38, 0.92]),
                    ("CamPreset_Z", "+Z", [0.24, 0.50, 0.94, 0.92]),
                    ("CamPreset_Persp", "3D", [0.20, 0.22, 0.28, 0.92]),
                ] {
                    let b = tree.spawn(
                        id,
                        WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
                        UiStyle {
                            width: Some(29.0),
                            height: Some(18.0),
                            corner_radius: 3.0,
                            fill_color: col,
                            text_color: [1.0, 1.0, 1.0, 1.0],
                            ..Default::default()
                        },
                    );
                    tree.add_child(axis_hud, b);
                }
                tree.add_child(vp_slot, axis_hud);
            }
            tree.add_child(container, vp_slot);
        }
        CenterTab::Animator => {
            let canvas = build_animator_view(tree, theme, w, inner_h);
            tree.add_child(container, canvas);
        }
        CenterTab::Timeline => {
            let canvas = build_timeline_view(tree, theme, w, inner_h);
            tree.add_child(container, canvas);
        }
    }
    container
}

pub fn top_accent_tab(
    tree: &mut UiTree,
    id: &str,
    label: &str,
    w: f32,
    h: f32,
    active: bool,
    theme: &Theme,
) -> UiNodeId {
    let tab = tree.spawn(
        id,
        WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(w),
            height: Some(h),
            fill_color: if active { theme.bg_panel } else { [0.0; 4] },
            text_color: if active { theme.text_primary } else { theme.text_muted },
            clip_children: true,
            ..Default::default()
        },
    );
    if active {
        let bar = tree.spawn(
            format!("{id}_Stripe"),
            WidgetKind::Panel,
            UiStyle {
                width: Some(w),
                height: Some(2.0),
                fill_color: theme.accent,
                absolute_pos: Some([0.0, 0.0]),
                ..Default::default()
            },
        );
        tree.add_child(tab, bar);
    }
    tab
}

fn sub_pill(tree: &mut UiTree, id: &str, label: &str, w: f32, active: bool, theme: &Theme) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(w),
            height: Some(20.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: if active { theme.bg_surface } else { [0.068, 0.074, 0.096, 1.0] },
            border_color: if active { theme.accent } else { theme.border },
            text_color: if active { theme.text_primary } else { theme.text_muted },
            ..Default::default()
        },
    )
}

fn build_animator_view(tree: &mut UiTree, theme: &Theme, w: f32, h: f32) -> UiNodeId {
    let canvas = tree.spawn(
        "AnimatorGraphCanvas",
        WidgetKind::Panel,
        UiStyle {
            width: Some(w),
            height: Some(h),
            padding: 16.0,
            fill_color: [0.055, 0.060, 0.078, 1.0],
            clip_children: true,
            ..Default::default()
        },
    );
    let title = tree.spawn(
        "AnimGraphTitle",
        WidgetKind::Label { text: "ANIMATOR STATE MACHINE  (me-anim · Cross-Fade Blend Graph)".into(), font_size: 12.0 },
        UiStyle { width: Some(w - 32.0), height: Some(22.0), text_color: theme.text_muted, ..Default::default() },
    );
    tree.add_child(canvas, title);

    for (id, lbl, x, y, border, active) in [
        ("AnimNode_Entry", "Entry", 36.0, 120.0, [0.22, 0.80, 0.46, 1.0], false),
        ("AnimNode_Idle", "Idle  [Active]", 210.0, 120.0, theme.accent, true),
        ("AnimNode_Walk", "Walk  (fade 0.2s)", 430.0, 80.0, [0.28, 0.56, 0.96, 1.0], false),
        ("AnimNode_Jump", "Jump  (0.45s)", 430.0, 190.0, [0.92, 0.68, 0.22, 1.0], false),
    ] {
        let card = tree.spawn(
            id,
            WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(152.0),
                height: Some(50.0),
                corner_radius: 6.0,
                border_width: if active { 2.0 } else { 1.0 },
                shadow_blur: 8.0,
                fill_color: if active { [0.16, 0.12, 0.18, 1.0] } else { theme.bg_surface },
                border_color: border,
                text_color: theme.text_primary,
                absolute_pos: Some([x, y]),
                ..Default::default()
            },
        );
        tree.add_child(canvas, card);
    }
    canvas
}

fn build_timeline_view(tree: &mut UiTree, theme: &Theme, w: f32, h: f32) -> UiNodeId {
    let panel = tree.spawn(
        "TimelineCanvas",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            padding: 12.0,
            gap: 8.0,
            fill_color: [0.055, 0.060, 0.078, 1.0],
            clip_children: true,
            ..Default::default()
        },
    );
    let hdr = tree.spawn(
        "TimelineHeader",
        WidgetKind::Label { text: "TIMELINE SEQUENCER  00:00.00 ──── 00:01.00 ──── 00:02.00 ──── 00:03.00".into(), font_size: 12.0 },
        UiStyle { width: Some(w - 24.0), height: Some(22.0), text_color: theme.text_muted, ..Default::default() },
    );
    tree.add_child(panel, hdr);

    for (i, (track_name, bar_col, clip_x, clip_w)) in [
        ("HeroSphere · Position", [0.91, 0.24, 0.54, 0.78], 180.0, 220.0),
        ("HeroSphere · Rotation", [0.23, 0.51, 0.96, 0.78], 240.0, 180.0),
        ("WarmKeyLight · Intensity", [0.94, 0.72, 0.22, 0.78], 160.0, 290.0),
        ("MainCamera · Orbit", [0.16, 0.76, 0.54, 0.78], 150.0, 340.0),
    ]
    .into_iter()
    .enumerate()
    {
        let row = tree.spawn(
            format!("TlTrack_{i}"),
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Row,
                width: Some(w - 24.0),
                height: Some(30.0),
                corner_radius: 4.0,
                border_width: 1.0,
                fill_color: theme.bg_panel,
                border_color: theme.border,
                ..Default::default()
            },
        );
        let lbl = tree.spawn(
            format!("TlLbl_{i}"),
            WidgetKind::Label { text: track_name.into(), font_size: 11.5 },
            UiStyle { width: Some(150.0), height: Some(28.0), text_color: theme.text_primary, ..Default::default() },
        );
        let clip = tree.spawn(
            format!("TlClip_{i}"),
            WidgetKind::Button { label: "Keyframe Clip".into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(clip_w),
                height: Some(20.0),
                corner_radius: 3.0,
                fill_color: bar_col,
                text_color: [1.0, 1.0, 1.0, 1.0],
                absolute_pos: Some([clip_x, 4.0]),
                ..Default::default()
            },
        );
        tree.add_child(row, lbl);
        tree.add_child(row, clip);
        tree.add_child(panel, row);
    }
    panel
}

/// Render active Top-Bar Dropdown Menu OR `+ Add Component` Floating Popover on the overlay layer.
pub fn attach_active_popover(tree: &mut UiTree, root: UiNodeId, theme: &Theme, state: &EditorState) {
    let (x, y, items): (f32, f32, Vec<(&str, &str)>) = match state.open_menu {
        OpenMenu::None => return,
        OpenMenu::File => (100.0, 29.0, vec![
            ("SaveSceneBtn", "Save Scene (Ctrl+S)"),
            ("LoadSunTempleBtn", "Open UE4 Sun Temple (606k)"),
            ("ResetDefaultSceneBtn", "New Default Scene"),
        ]),
        OpenMenu::Edit => (140.0, 29.0, vec![
            ("UndoButton", "Undo (Ctrl+Z)"),
            ("RedoButton", "Redo (Ctrl+Y)"),
            ("HierDupBtn", "Duplicate Entity (Ctrl+D)"),
            ("HierDelBtn", "Delete Entity (Del)"),
        ]),
        OpenMenu::Assets => (182.0, 29.0, vec![
            ("AssetDir_Root", "Browse Workspace Root"),
            ("AssetDir_Samples", "Open /samples-v2"),
            ("AssetDir_Sun", "Open /orca-suntemple"),
            ("LoadSunTempleBtn", "Import Sun Temple GLB"),
        ]),
        OpenMenu::GameObject => (236.0, 29.0, vec![
            ("CreateCubeBtn", "3D Cube"),
            ("CreateSphereBtn", "3D Sphere"),
            ("CreatePlaneBtn", "Ground Plane"),
            ("CreateLightBtn", "Point Light"),
        ]),
        OpenMenu::Component => (320.0, 29.0, vec![
            ("AddComp_Mesh", "MeshRenderer (PBR / Toon)"),
            ("AddComp_Light", "PointLight"),
        ]),
        OpenMenu::Window => (400.0, 29.0, vec![
            ("CenterTab_Scene", "Scene Viewport"),
            ("CenterTab_Game", "Game View"),
            ("CenterTab_Animator", "Animator Graph"),
            ("CenterTab_Timeline", "Timeline Sequencer"),
            ("RightTab_Agent", "AI Agent Tab"),
            ("CopilotButton", "Toggle Split AI Sidebar"),
        ]),
        OpenMenu::Help => (458.0, 29.0, vec![
            ("AccentBtn", "Cycle Accent Theme (PinK/Cobalt/Mint)"),
            ("ResetDefaultSceneBtn", "Reset Studio Workspace"),
        ]),
        OpenMenu::Layout => (1360.0, 60.0, vec![
            ("Layout_Default", "Default (Tabbed Inspector / Agent)"),
            ("Layout_SplitAI", "Wide Split (Side-by-Side AI Agent)"),
            ("RightTab_Inspector", "Focus Inspector Tab"),
            ("RightTab_Agent", "Focus AI Agent Tab"),
        ]),
        OpenMenu::AddComponent => (
            state.last_add_comp_pos[0].min(1360.0),
            (state.last_add_comp_pos[1] - 90.0).max(62.0),
            vec![
                ("AddComp_Mesh", "MeshRenderer (PBR / Toon)"),
                ("AddComp_Light", "PointLight"),
            ],
        ),
    };

    let h = 10.0 + items.len() as f32 * 26.0;
    let menu = tree.spawn(
        "ActivePopoverMenu",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(228.0),
            height: Some(h),
            padding: 5.0,
            gap: 2.0,
            corner_radius: 5.0,
            border_width: 1.0,
            shadow_blur: 14.0,
            fill_color: POPOVER_BG,
            border_color: theme.border,
            overlay: true,
            absolute_pos: Some([x, y]),
            ..Default::default()
        },
    );
    for (id, label) in items {
        let item = tree.spawn(
            id,
            WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(218.0),
                height: Some(24.0),
                corner_radius: 3.0,
                fill_color: theme.bg_surface,
                text_color: theme.text_primary,
                text_align_left: true,
                ..Default::default()
            },
        );
        tree.add_child(menu, item);
    }
    tree.add_child(root, menu);
}
