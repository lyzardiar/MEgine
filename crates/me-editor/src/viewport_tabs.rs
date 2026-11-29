//! Center multi-tab workspace views (`Scene` / `Game` / `Animator` / `Timeline`),
//! floating frosted-glass 3D Viewport HUD + 3D Axis orientation buttons,
//! and floating Top-Bar Dropdown Menus & `+ Add Component` popover.

use crate::state::{CenterTab, EditorState, OpenMenu};
use me_render::{DebugViewMode, ExtractedScene, GizmoMode};
use me_ui::{FlexDir, Theme, UiNodeId, UiStyle, UiTree, WidgetKind};

const GLASS_BG: [f32; 4] = [0.075, 0.085, 0.115, 0.84];
const GLASS_BORDER: [f32; 4] = [0.26, 0.30, 0.38, 0.85];
const POPOVER_BG: [f32; 4] = [0.095, 0.105, 0.135, 0.98];

/// Build the Center Viewport container with Tab bar (`Scene | Game | Animator | Timeline`)
/// and either the zero-copy 3D Viewport + floating HUD or visual Animator / Timeline panels.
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
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );

    // Panel Tab Strip (`Scene | Game | Animator | Timeline`)
    let tab_bar = tree.spawn(
        "ViewportTabBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(30.0),
            padding: 4.0,
            gap: 4.0,
            fill_color: [0.058, 0.064, 0.084, 1.0],
            ..Default::default()
        },
    );
    for (id, label, tab, tw) in [
        ("CenterTab_Scene", "Scene", CenterTab::Scene, 68.0),
        ("CenterTab_Game", "Game", CenterTab::Game, 64.0),
        ("CenterTab_Animator", "Animator", CenterTab::Animator, 82.0),
        ("CenterTab_Timeline", "Timeline", CenterTab::Timeline, 82.0),
    ] {
        let active = state.center_tab == tab;
        let btn = tree.spawn(
            id,
            WidgetKind::Button {
                label: label.into(),
                hovered: false,
                pressed: false,
            },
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
        tree.add_child(tab_bar, btn);
    }
    let hint = tree.spawn(
        "ViewportHint",
        WidgetKind::Label {
            text: "RMB Orbit · MMB Pan · Wheel Zoom · F Focus".into(),
            font_size: 11.0,
        },
        UiStyle {
            width: Some((w - 320.0).max(60.0)),
            height: Some(22.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(tab_bar, hint);
    tree.add_child(container, tab_bar);

    let inner_h = (h - 30.0).max(120.0);
    match state.center_tab {
        CenterTab::Scene | CenterTab::Game => {
            let vp_slot = tree.spawn(
                "scene_view",
                WidgetKind::ViewportSlot {
                    view_id: 0,
                    title: if state.center_tab == CenterTab::Game {
                        "Game".into()
                    } else {
                        "Scene".into()
                    },
                },
                UiStyle {
                    width: Some(w),
                    height: Some(inner_h),
                    fill_color: [0.02, 0.025, 0.04, 1.0],
                    clip_children: true,
                    ..Default::default()
                },
            );

            // Floating Frosted-Glass HUD OVERLAY (renders ABOVE the blitted 3D Viewport!)
            if state.center_tab == CenterTab::Scene {
                let top_menu_open = matches!(
                    state.open_menu,
                    OpenMenu::File | OpenMenu::Edit | OpenMenu::GameObject | OpenMenu::Window
                );
                if !top_menu_open {
                    let left_hud = tree.spawn(
                        "ViewportHudLeft",
                        WidgetKind::Panel,
                        UiStyle {
                            direction: FlexDir::Row,
                            width: Some(274.0),
                            height: Some(30.0),
                            padding: 3.0,
                            gap: 3.0,
                            corner_radius: 7.0,
                            border_width: 1.0,
                            shadow_blur: 8.0,
                            fill_color: GLASS_BG,
                            border_color: GLASS_BORDER,
                            overlay: true,
                            absolute_pos: Some([10.0, 10.0]),
                            ..Default::default()
                        },
                    );
                    for (id, lbl, bw, active) in [
                        ("GizmoMoveBtn", "W Move", 58.0, state.gizmo_mode == GizmoMode::Translate),
                        ("GizmoRotBtn", "E Rot", 50.0, state.gizmo_mode == GizmoMode::Rotate),
                        ("GizmoScaleBtn", "R Scale", 56.0, state.gizmo_mode == GizmoMode::Scale),
                        ("ToggleGridBtn", "Grid", 44.0, state.show_grid),
                        ("InspFocusBtn", "F", 26.0, false),
                    ] {
                        let b = hud_pill(tree, id, lbl, bw, active, theme);
                        tree.add_child(left_hud, b);
                    }
                    tree.add_child(vp_slot, left_hud);
                }

                // Top-Right Floating Render View + 3D Axis Orientation HUD
                let right_w = 278.0f32;
                let right_hud = tree.spawn(
                    "ViewportHudRight",
                    WidgetKind::Panel,
                    UiStyle {
                        direction: FlexDir::Row,
                        width: Some(right_w),
                        height: Some(30.0),
                        padding: 3.0,
                        gap: 3.0,
                        corner_radius: 7.0,
                        border_width: 1.0,
                        shadow_blur: 8.0,
                        fill_color: GLASS_BG,
                        border_color: GLASS_BORDER,
                        overlay: true,
                        absolute_pos: Some([(w - right_w - 10.0).max(292.0), 10.0]),
                        ..Default::default()
                    },
                );
                for (id, lbl, bw, active) in [
                    ("ViewLitBtn", "Lit", 36.0, scene.debug_mode == DebugViewMode::Lit),
                    ("ViewNormBtn", "Norm", 44.0, scene.debug_mode == DebugViewMode::Normal),
                    ("ViewAlbBtn", "Alb", 36.0, scene.debug_mode == DebugViewMode::Albedo),
                ] {
                    let b = hud_pill(tree, id, lbl, bw, active, theme);
                    tree.add_child(right_hud, b);
                }
                for (id, lbl, col) in [
                    ("CamPreset_X", "+X", [0.82, 0.22, 0.24, 1.0]),
                    ("CamPreset_Y", "+Y", [0.18, 0.72, 0.36, 1.0]),
                    ("CamPreset_Z", "+Z", [0.22, 0.48, 0.92, 1.0]),
                    ("CamPreset_Persp", "3D", [0.24, 0.27, 0.34, 1.0]),
                ] {
                    let b = tree.spawn(
                        id,
                        WidgetKind::Button {
                            label: lbl.into(),
                            hovered: false,
                            pressed: false,
                        },
                        UiStyle {
                            width: Some(32.0),
                            height: Some(22.0),
                            corner_radius: 4.0,
                            fill_color: col,
                            text_color: [1.0, 1.0, 1.0, 1.0],
                            ..Default::default()
                        },
                    );
                    tree.add_child(right_hud, b);
                }
                tree.add_child(vp_slot, right_hud);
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
        WidgetKind::Label {
            text: "ANIMATOR STATE MACHINE  (me-anim · Cross-Fade Blend Graph)".into(),
            font_size: 12.0,
        },
        UiStyle {
            width: Some(w - 32.0),
            height: Some(22.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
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
            WidgetKind::Button {
                label: lbl.into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(152.0),
                height: Some(54.0),
                corner_radius: 8.0,
                border_width: if active { 2.0 } else { 1.0 },
                shadow_blur: 10.0,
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
        WidgetKind::Label {
            text: "TIMELINE SEQUENCER  00:00.00 ──── 00:01.00 ──── 00:02.00 ──── 00:03.00".into(),
            font_size: 12.0,
        },
        UiStyle {
            width: Some(w - 24.0),
            height: Some(22.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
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
                height: Some(32.0),
                corner_radius: 5.0,
                border_width: 1.0,
                fill_color: theme.bg_panel,
                border_color: theme.border,
                ..Default::default()
            },
        );
        let lbl = tree.spawn(
            format!("TlLbl_{i}"),
            WidgetKind::Label {
                text: track_name.into(),
                font_size: 11.5,
            },
            UiStyle {
                width: Some(150.0),
                height: Some(30.0),
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        let clip = tree.spawn(
            format!("TlClip_{i}"),
            WidgetKind::Button {
                label: "◆ Keyframe Clip ◆".into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(clip_w),
                height: Some(22.0),
                corner_radius: 4.0,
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
pub fn attach_active_popover(
    tree: &mut UiTree,
    root: UiNodeId,
    theme: &Theme,
    state: &EditorState,
) {
    let (x, y, items): (f32, f32, Vec<(&str, &str)>) = match state.open_menu {
        OpenMenu::None => return,
        OpenMenu::File => (
            106.0,
            44.0,
            vec![
                ("SaveSceneBtn", "Save Scene (Ctrl+S)"),
                ("LoadSunTempleBtn", "Open UE4 Sun Temple (606k)"),
                ("ResetDefaultSceneBtn", "New Default Scene"),
            ],
        ),
        OpenMenu::Edit => (
            154.0,
            44.0,
            vec![
                ("UndoButton", "Undo (Ctrl+Z)"),
                ("RedoButton", "Redo (Ctrl+Y)"),
                ("HierDupBtn", "Duplicate Entity (Ctrl+D)"),
                ("HierDelBtn", "Delete Entity (Del)"),
            ],
        ),
        OpenMenu::GameObject => (
            204.0,
            44.0,
            vec![
                ("CreateCubeBtn", "3D Cube"),
                ("CreateSphereBtn", "3D Sphere"),
                ("CreatePlaneBtn", "Ground Plane"),
                ("CreateLightBtn", "Point Light"),
            ],
        ),
        OpenMenu::Window => (
            286.0,
            44.0,
            vec![
                ("CenterTab_Scene", "Scene Viewport"),
                ("CenterTab_Game", "Game View"),
                ("CenterTab_Animator", "Animator Graph"),
                ("CenterTab_Timeline", "Timeline Sequencer"),
                ("CopilotButton", "Toggle AI Agent Panel"),
            ],
        ),
        OpenMenu::AddComponent => (
            state.last_add_comp_pos[0],
            (state.last_add_comp_pos[1] - 110.0).max(52.0),
            vec![
                ("AddComp_Mesh", "MeshRenderer (PBR/Toon)"),
                ("AddComp_Light", "PointLight"),
            ],
        ),
    };

    let h = 12.0 + items.len() as f32 * 28.0;
    let menu = tree.spawn(
        "ActivePopoverMenu",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(218.0),
            height: Some(h),
            padding: 6.0,
            gap: 4.0,
            corner_radius: 7.0,
            border_width: 1.0,
            shadow_blur: 14.0,
            fill_color: POPOVER_BG,
            border_color: GLASS_BORDER,
            overlay: true,
            absolute_pos: Some([x, y]),
            ..Default::default()
        },
    );
    for (id, label) in items {
        let item = tree.spawn(
            id,
            WidgetKind::Button {
                label: label.into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(206.0),
                height: Some(24.0),
                corner_radius: 4.0,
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

fn hud_pill(
    tree: &mut UiTree,
    id: &str,
    label: &str,
    w: f32,
    active: bool,
    theme: &Theme,
) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::Button {
            label: label.into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(w),
            height: Some(22.0),
            corner_radius: 5.0,
            fill_color: if active { theme.accent } else { [0.14, 0.16, 0.21, 0.9] },
            text_color: [0.95, 0.96, 0.99, 1.0],
            ..Default::default()
        },
    )
}
