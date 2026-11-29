//! Unity-aligned Center Viewport Workspace:
//! - `Scene | Game` tabs + scene path breadcrumb (with `*` dirty marker)
//! - `Scene` View: floating Unity toolbars (Q/W/E/R tools, Pivot/Center, Global/Local, Grid Snap,
//!   2D mode, 6 Shading modes, Grid/Gizmos/Frame toggles) + live 3D Orientation Gizmo (`Persp/Iso`)
//! - `Game` View: Unity Game toolbar (Display 1, Aspect Ratio selector with letterbox framing,
//!   Maximize on Play, Mute Audio, Stats overlay toggle, Gizmos toggle) + translucent Stats HUD
//! - Bottom `PROJECT | CONSOLE | PROFILER | TIMELINE` dock panel.

use crate::kit;
use crate::project_panel::build_bottom_panel;
use crate::state::{EditorState, HandlePivot, HandleSpace, OpenMenu, ViewportTab};
use crate::theme_ext::pk;
use crate::workspace::{h_splitter, SPLIT};
use me_app::App;
use me_base::Vec3;
use me_render::{DebugViewMode, ExtractedScene, GizmoMode};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const TABS_H: f32 = 34.0;
const CRUMB_H: f32 = 24.0;
const GAME_BAR_H: f32 = 28.0;

pub fn build_viewport_only(tree: &mut UiTree, scene: &ExtractedScene, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let col = tree.spawn(
        "EditorViewportCol",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: pk::EDITOR, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let tabs = build_vp_tabs(tree, state, w);
    tree.add_child(col, tabs);
    build_active_viewport(tree, col, scene, state, w, (h - TABS_H).max(120.0));
    col
}

pub fn build_editor_column(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let scene = app.world.resource::<ExtractedScene>();
    let col = tree.spawn(
        "EditorColumn",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: pk::EDITOR, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    let tabs = build_vp_tabs(tree, state, w);
    tree.add_child(col, tabs);

    let bottom_h = if state.show_bottom { state.bottom_h.clamp(120.0, (h - TABS_H - 180.0).max(120.0)) } else { 0.0 };
    let vp_area_h = (h - TABS_H - bottom_h - if state.show_bottom { SPLIT } else { 0.0 }).max(140.0);
    build_active_viewport(tree, col, scene, state, w, vp_area_h);

    if state.show_bottom {
        let sp = h_splitter(tree, "Splitter_Bottom", pk::EDITOR);
        tree.add_child(col, sp);
        let bottom = build_bottom_panel(tree, app, state, w, bottom_h);
        tree.add_child(col, bottom);
    }
    col
}

fn build_active_viewport(tree: &mut UiTree, parent: UiNodeId, scene: &ExtractedScene, state: &EditorState, w: f32, h: f32) {
    match state.viewport_tab {
        ViewportTab::Scene => {
            let crumb = build_vp_breadcrumb(tree, state);
            tree.add_child(parent, crumb);
            let vp_h = (h - CRUMB_H).max(100.0);
            let vp = tree.spawn(
                "scene_view",
                WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() },
                UiStyle { width: Some(w), height: Some(vp_h), corner_radius: 0.0, fill_color: pk::CANVAS, clip_children: true, flex_shrink: 0.0, ..Default::default() },
            );
            build_scene_overlays(tree, vp, scene, state, w);
            tree.add_child(parent, vp);
        }
        ViewportTab::Game => {
            let bar = build_game_toolbar(tree, state);
            tree.add_child(parent, bar);
            let l = kit::hline(tree, "GameBar::line");
            tree.add_child(parent, l);
            let area_h = (h - GAME_BAR_H - 1.0).max(100.0);
            let stage = tree.spawn(
                "GameViewportStage",
                WidgetKind::Panel,
                UiStyle {
                    direction: FlexDir::Column,
                    width: Some(w),
                    height: Some(area_h),
                    fill_color: [0.05, 0.05, 0.06, 1.0],
                    align_items: Some(Align::Center),
                    justify: Some(Align::Center),
                    clip_children: true,
                    flex_shrink: 0.0,
                    ..Default::default()
                },
            );
            let (gw, gh) = match state.game_aspect.ratio() {
                Some(r) => {
                    if w / area_h > r {
                        ((area_h * r).floor().max(64.0), area_h)
                    } else {
                        (w, (w / r).floor().max(64.0))
                    }
                }
                None => (w, area_h),
            };
            let vp = tree.spawn(
                "game_view",
                WidgetKind::ViewportSlot { view_id: 0, title: "Game".into() },
                UiStyle { width: Some(gw), height: Some(gh), corner_radius: 0.0, fill_color: pk::CANVAS, clip_children: true, flex_shrink: 0.0, ..Default::default() },
            );
            tree.add_child(stage, vp);
            if state.game_show_stats {
                build_game_stats_overlay(tree, stage, scene, state, w, gw as u32, gh as u32);
            }
            tree.add_child(parent, stage);
        }
    }
}

fn build_vp_tabs(tree: &mut UiTree, state: &EditorState, w: f32) -> UiNodeId {
    let tabs = tree.spawn(
        "EditorTabs",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, height: Some(TABS_H), gap: 0.0, corner_radius: 0.0, fill_color: pk::TITLE, flex_shrink: 0.0, ..Default::default() },
    );
    for (id, glyph, label, tab) in [
        ("VpTab_Scene", ic::GLOBE, "Scene", ViewportTab::Scene),
        ("VpTab_Game", ic::GAMEPAD_2, "Game", ViewportTab::Game),
    ] {
        let active = state.viewport_tab == tab;
        let tab_w = (56.0 + kit::measure(label, 12.5, FontKind::Sans)).max(92.0);
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                width: Some(tab_w),
                height: Some(TABS_H),
                gap: 7.0,
                pad: Some([12.0, 0.0, 12.0, 0.0]),
                corner_radius: 0.0,
                fill_color: if active { pk::EDITOR } else if state.hovered == id { pk::HOVER } else { pk::TITLE },
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let ti = kit::icon(tree, format!("{id}::ic"), glyph, 14.0, if active { pk::PINK } else { pk::MUTED });
        tree.add_child(b, ti);
        let tt = kit::text_grow(tree, format!("{id}::lbl"), label, 12.5, if active { pk::HI } else { pk::MUTED }, FontKind::Sans);
        tree.add_child(b, tt);
        if active {
            let top_bar = tree.spawn(
                format!("{id}::top"),
                WidgetKind::Panel,
                UiStyle { width: Some(tab_w), height: Some(2.0), fill_color: pk::PINK, corner_radius: 0.0, absolute_pos: Some([0.0, 0.0]), ..Default::default() },
            );
            tree.add_child(b, top_bar);
        }
        tree.add_child(tabs, b);
        let sep = tree.spawn(format!("{id}::sep"), WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(TABS_H), fill_color: pk::LINE, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(tabs, sep);
    }
    let fill = tree.spawn("EditorTabs::fill", WidgetKind::Panel, UiStyle { flex_grow: 1.0, height: Some(TABS_H), corner_radius: 0.0, ..Default::default() });
    let fill_line = tree.spawn(
        "EditorTabs::fill_line",
        WidgetKind::Panel,
        UiStyle { height: Some(1.0), fill_color: pk::LINE, corner_radius: 0.0, absolute_pos: Some([0.0, TABS_H - 1.0]), width: Some(w), ..Default::default() },
    );
    tree.add_child(fill, fill_line);
    tree.add_child(tabs, fill);
    tabs
}

fn build_vp_breadcrumb(tree: &mut UiTree, state: &EditorState) -> UiNodeId {
    let crumb = kit::row(tree, "SceneBreadcrumb", CRUMB_H, 5.0, [14.0, 8.0]);
    let segs: Vec<String> = match state.asset_index.iter().find(|e| e.name == state.active_scene_name) {
        Some(e) => state.asset_rel(&e.path).split('/').map(|s| s.to_owned()).collect(),
        None => vec!["scene".into(), state.active_scene_name.clone()],
    };
    for (i, s) in segs.iter().enumerate() {
        let last = i + 1 == segs.len();
        if i > 0 {
            let c = kit::icon(tree, format!("SceneBreadcrumb::sep{i}"), ic::CHEVRON_RIGHT, 12.0, pk::MUTED);
            tree.add_child(crumb, c);
        }
        if last {
            let fi = kit::icon(tree, "SceneBreadcrumb::ic", ic::FLAME, 12.0, pk::PINK);
            tree.add_child(crumb, fi);
        }
        let dirty = if last && state.scene_dirty { "*" } else { "" };
        let label = if last { format!("{}{dirty}", s.trim_end_matches(".ron")) } else { s.clone() };
        let t = kit::text(tree, format!("SceneBreadcrumb::s{i}"), &label, 12.0, pk::TEXT, FontKind::Sans, None);
        tree.add_child(crumb, t);
    }
    crumb
}

fn build_game_toolbar(tree: &mut UiTree, state: &EditorState) -> UiNodeId {
    let bar = kit::row(tree, "GameToolbar", GAME_BAR_H, 6.0, [10.0, 10.0]);
    let disp = kit::text(tree, "GameDisplayLbl", "Display 1", 11.5, pk::MUTED, FontKind::Sans, None);
    tree.add_child(bar, disp);
    let aspect = kit::text_btn(
        tree,
        state,
        "GameAspectBtn",
        None,
        state.game_aspect.label(),
        true,
        22.0,
        true,
        state.open_menu == OpenMenu::GameAspect,
        pk::HI,
    );
    tree.add_child(bar, aspect);
    let sp = kit::spacer(tree, "GameToolbar::sp");
    tree.add_child(bar, sp);
    for (id, label, active) in [
        ("GameMaxOnPlayBtn", "Maximize On Play", state.game_maximize_on_play),
        ("GameMuteBtn", "Mute Audio", state.game_mute_audio),
        ("GameStatsBtn", "Stats", state.game_show_stats),
        ("GameGizmosBtn", "Gizmos", state.game_show_gizmos),
    ] {
        let b = kit::text_btn(tree, state, id, None, label, false, 22.0, true, active, if active { pk::PINK } else { pk::TEXT });
        tree.add_child(bar, b);
    }
    bar
}

fn build_game_stats_overlay(
    tree: &mut UiTree,
    stage: UiNodeId,
    scene: &ExtractedScene,
    state: &EditorState,
    stage_w: f32,
    gw: u32,
    gh: u32,
) {
    let box_w = 220.0f32;
    let panel = tree.spawn(
        "GameStatsOverlay",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(box_w),
            height: Some(152.0),
            gap: 4.0,
            pad: Some([10.0, 8.0, 10.0, 8.0]),
            corner_radius: 6.0,
            border_width: 1.0,
            shadow_blur: 10.0,
            fill_color: [0.10, 0.10, 0.12, 0.90],
            border_color: pk::FLOAT_BORDER,
            overlay: true,
            absolute_pos: Some([(stage_w - box_w - 12.0).max(8.0), 10.0]),
            ..Default::default()
        },
    );
    let hdr = kit::text(tree, "GameStats::hdr", "Statistics", 11.5, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(panel, hdr);
    let sep = kit::hline(tree, "GameStats::sep");
    tree.add_child(panel, sep);
    let fps = if state.fps_ewma > 0.5 { format!("{:.1} FPS ({:.2} ms)", state.fps_ewma, state.render_cpu_ms) } else { "Ready".into() };
    let rows = [
        ("Graphics", fps),
        ("Screen", format!("{gw} x {gh} ({})", state.game_aspect.label())),
        ("Batches", format!("{}", scene.draws.len())),
        ("Point Lights", format!("{}", scene.point_lights.len())),
        ("Audio", if state.game_mute_audio { "Muted".into() } else { "Active".into() }),
    ];
    for (i, (k, v)) in rows.iter().enumerate() {
        let r = kit::row(tree, format!("GameStats::r{i}"), 18.0, 6.0, [0.0, 0.0]);
        let kl = kit::text(tree, format!("GameStats::k{i}"), k, 11.0, pk::MUTED, FontKind::Sans, Some(78.0));
        let vl = kit::text_grow(tree, format!("GameStats::v{i}"), v, 11.0, pk::HI, FontKind::Mono);
        tree.add_child(r, kl);
        tree.add_child(r, vl);
        tree.add_child(panel, r);
    }
    tree.add_child(stage, panel);
}

fn float_bar(tree: &mut UiTree, name: &str, x: f32, w: f32) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(30.0),
            gap: 2.0,
            pad: Some([4.0, 0.0, 4.0, 0.0]),
            corner_radius: 6.0,
            border_width: 1.0,
            shadow_blur: 8.0,
            fill_color: pk::FLOAT_BG,
            border_color: pk::FLOAT_BORDER,
            overlay: true,
            absolute_pos: Some([x, 10.0]),
            align_items: Some(Align::Center),
            ..Default::default()
        },
    )
}

fn build_scene_overlays(tree: &mut UiTree, vp: UiNodeId, scene: &ExtractedScene, state: &EditorState, w: f32) {
    // Top-left Unity Tools + Handle Pivot/Space + Grid Snap floating toolbar.
    let pivot_lbl = match state.handle_pivot { HandlePivot::Pivot => "Pivot", HandlePivot::Center => "Center" };
    let space_lbl = match state.handle_space { HandleSpace::Global => "Global", HandleSpace::Local => "Local" };
    let snap_lbl = format!("{:.2}", state.snap_increment).trim_end_matches('0').trim_end_matches('.').to_owned();
    let pivot_w = 18.0 + kit::measure(pivot_lbl, 12.0, FontKind::Sans) + 21.0;
    let space_w = 18.0 + kit::measure(space_lbl, 12.0, FontKind::Sans) + 21.0;
    let snap_w = 18.0 + kit::measure(&snap_lbl, 12.0, FontKind::Sans);
    let left_w = 4.0 * 28.0 + 10.0 + pivot_w + space_w + 28.0 + snap_w + 26.0;
    let left = float_bar(tree, "SceneToolsOverlay", 12.0, left_w);
    for (id, glyph, mode) in [
        ("GizmoViewBtn", ic::MOUSE_POINTER_2, GizmoMode::View),
        ("GizmoMoveBtn", ic::MOVE, GizmoMode::Translate),
        ("GizmoRotBtn", ic::ROTATE_3D, GizmoMode::Rotate),
        ("GizmoScaleBtn", ic::SCALING, GizmoMode::Scale),
    ] {
        let active = state.gizmo_mode == mode;
        let b = kit::icon_btn(tree, state, id, glyph, 26.0, 14.0, active, if active { pk::PINK } else { pk::TEXT });
        tree.set_style(b, UiStyle { height: Some(24.0), ..tree.get(b).unwrap().style });
        tree.add_child(left, b);
    }
    let s1 = kit::vsep(tree, "SceneTools::s1", 16.0);
    tree.add_child(left, s1);
    let pb = kit::text_btn(tree, state, "HandlePivotBtn", Some(ic::LOCATE_FIXED), pivot_lbl, false, 24.0, false, false, pk::TEXT);
    tree.add_child(left, pb);
    let sb = kit::text_btn(tree, state, "HandleSpaceBtn", Some(ic::GLOBE), space_lbl, false, 24.0, false, state.handle_space == HandleSpace::Local, if state.handle_space == HandleSpace::Local { pk::PINK } else { pk::TEXT });
    tree.add_child(left, sb);
    let s2 = kit::vsep(tree, "SceneTools::s2", 16.0);
    tree.add_child(left, s2);
    let mag = kit::icon_btn(tree, state, "SnapToggleBtn", ic::MAGNET, 26.0, 14.0, state.snap_enabled, if state.snap_enabled { pk::PINK } else { pk::TEXT });
    tree.set_style(mag, UiStyle { height: Some(24.0), ..tree.get(mag).unwrap().style });
    tree.add_child(left, mag);
    let step = kit::text_btn(tree, state, "SnapStepBtn", None, &snap_lbl, false, 24.0, false, false, if state.snap_enabled { pk::HI } else { pk::MUTED });
    tree.add_child(left, step);
    tree.add_child(vp, left);

    // Top-right Unity Scene View controls: 2D | Shading | Grid | Gizmos | Frame.
    let shade = match scene.debug_mode {
        DebugViewMode::Normal => "Normals",
        DebugViewMode::Albedo => "Albedo",
        DebugViewMode::Depth => "Depth",
        DebugViewMode::Wireframe => "Wireframe",
        DebugViewMode::Overdraw => "Overdraw",
        DebugViewMode::Lit => "Shaded",
    };
    let d2_w = 18.0 + kit::measure("2D", 12.0, FontKind::Sans);
    let shade_w = 18.0 + 21.0 + kit::measure(shade, 12.0, FontKind::Sans) + 20.0;
    let right_w = d2_w + shade_w + 3.0 * 28.0 + 18.0;
    let right = float_bar(tree, "SceneViewOverlay", (w - right_w - 12.0).max(120.0), right_w);
    let d2 = kit::text_btn(tree, state, "Scene2DBtn", None, "2D", false, 24.0, false, state.scene_is_2d, if state.scene_is_2d { pk::PINK } else { pk::TEXT });
    tree.add_child(right, d2);
    let sh = kit::text_btn(tree, state, "ShadingBtn", Some(ic::SUN), shade, true, 24.0, false, state.open_menu == OpenMenu::Shading, pk::TEXT);
    tree.add_child(right, sh);
    let g = kit::icon_btn(tree, state, "ToggleGridBtn", ic::GRID_3X3, 26.0, 14.0, state.show_grid, if state.show_grid { pk::WHITE } else { pk::MUTED });
    tree.set_style(g, UiStyle { height: Some(24.0), ..tree.get(g).unwrap().style });
    tree.add_child(right, g);
    let gz_btn = kit::icon_btn(tree, state, "ToggleGizmosBtn", ic::EYE, 26.0, 14.0, state.show_gizmos, if state.show_gizmos { pk::WHITE } else { pk::MUTED });
    tree.set_style(gz_btn, UiStyle { height: Some(24.0), ..tree.get(gz_btn).unwrap().style });
    tree.add_child(right, gz_btn);
    let f = kit::icon_btn(tree, state, "InspFocusBtn", ic::CROSSHAIR, 26.0, 14.0, false, if state.selected.is_some() { pk::TEXT } else { pk::DIM });
    tree.set_style(f, UiStyle { height: Some(24.0), ..tree.get(f).unwrap().style });
    tree.add_child(right, f);
    tree.add_child(vp, right);

    // Orientation gizmo: world axes projected through the live editor camera rotation + Persp/Iso toggle.
    let size = 76.0f32;
    let gz = tree.spawn(
        "OrientationGizmo",
        WidgetKind::Panel,
        UiStyle { width: Some(size), height: Some(size + 18.0), overlay: true, absolute_pos: Some([w - size - 14.0, 50.0]), ..Default::default() },
    );
    let (_, cam_rot) = state.scene_camera_pose();
    let inv = cam_rot.inverse();
    let c = size * 0.5;
    let mut axes: Vec<(&str, &str, [f32; 4], Vec3)> = vec![
        ("CamPreset_X", "X", pk::AXIS_X, inv * Vec3::X),
        ("CamPreset_Y", "Y", pk::AXIS_Y, inv * Vec3::Y),
        ("CamPreset_Z", "Z", pk::AXIS_Z, inv * Vec3::Z),
    ];
    axes.sort_by(|a, b| a.3.z.partial_cmp(&b.3.z).unwrap_or(std::cmp::Ordering::Equal));
    for (id, label, color, d) in &axes {
        let len = 26.0f32;
        let (dx, dy) = (d.x * len, -d.y * len);
        for k in 1..=4 {
            let t = k as f32 / 5.0;
            let dot = tree.spawn(
                format!("{id}::dot{k}"),
                WidgetKind::Panel,
                UiStyle {
                    width: Some(3.0),
                    height: Some(3.0),
                    corner_radius: 1.5,
                    fill_color: *color,
                    absolute_pos: Some([c + dx * t - 1.5, c + dy * t - 1.5]),
                    ..Default::default()
                },
            );
            tree.add_child(gz, dot);
        }
        let ball = tree.spawn(
            *id,
            WidgetKind::Button { label: (*label).into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(17.0),
                height: Some(17.0),
                corner_radius: 8.5,
                fill_color: if state.hovered == *id { pk::WHITE } else { *color },
                text_color: if state.hovered == *id { *color } else { pk::WHITE },
                font: FontKind::SansSemibold,
                font_size: 10.0,
                absolute_pos: Some([c + dx - 8.5, c + dy - 8.5]),
                ..Default::default()
            },
        );
        tree.add_child(gz, ball);
    }
    let hub = tree.spawn(
        "OrientationGizmo::hub",
        WidgetKind::Panel,
        UiStyle { width: Some(7.0), height: Some(7.0), corner_radius: 3.5, fill_color: pk::TEXT, absolute_pos: Some([c - 3.5, c - 3.5]), ..Default::default() },
    );
    tree.add_child(gz, hub);
    let proj_lbl = if state.scene_is_2d { "2D" } else if state.scene_is_iso { "Iso" } else { "Persp" };
    let persp = tree.spawn(
        "CamPreset_Iso",
        WidgetKind::Button { label: proj_lbl.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(size),
            height: Some(16.0),
            corner_radius: 3.0,
            text_color: if state.hovered == "CamPreset_Iso" { pk::HI } else { pk::MUTED },
            text_align: TextAlign::Center,
            font_size: 11.0,
            absolute_pos: Some([0.0, size + 2.0]),
            ..Default::default()
        },
    );
    tree.add_child(gz, persp);
    tree.add_child(vp, gz);
}
