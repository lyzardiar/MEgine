//! PinK editor column: scene tab + breadcrumb, 3D viewport with floating overlay toolbars and a live
//! camera-driven orientation gizmo, then the bottom `PROJECT | CONSOLE` panel.

use crate::kit;
use crate::project_panel::build_bottom_panel;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use crate::workspace::{h_splitter, SPLIT};
use me_base::{Quat, Vec3};
use me_render::{DebugViewMode, ExtractedScene, GizmoMode};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const TABS_H: f32 = 36.0;
const CRUMB_H: f32 = 24.0;

pub fn build_viewport_only(tree: &mut UiTree, scene: &ExtractedScene, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let col = tree.spawn(
        "EditorViewportCol",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: pk::EDITOR, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let tabs = build_vp_tabs(tree, state, w);
    tree.add_child(col, tabs);
    let crumb = build_vp_breadcrumb(tree, state);
    tree.add_child(col, crumb);
    let vp_h = (h - TABS_H - CRUMB_H).max(120.0);
    let vp = tree.spawn(
        "scene_view",
        WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() },
        UiStyle { width: Some(w), height: Some(vp_h), corner_radius: 0.0, fill_color: pk::CANVAS, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    build_scene_overlays(tree, vp, scene, state, w);
    tree.add_child(col, vp);
    col
}

pub fn build_editor_column(tree: &mut UiTree, scene: &ExtractedScene, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let col = tree.spawn(
        "EditorColumn",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: pk::EDITOR, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    let tabs = build_vp_tabs(tree, state, w);
    tree.add_child(col, tabs);
    let crumb = build_vp_breadcrumb(tree, state);
    tree.add_child(col, crumb);

    // 3. Viewport + floating overlays.
    let bottom_h = if state.show_bottom { state.bottom_h.clamp(120.0, (h - TABS_H - CRUMB_H - 160.0).max(120.0)) } else { 0.0 };
    let vp_h = (h - TABS_H - CRUMB_H - bottom_h - if state.show_bottom { SPLIT } else { 0.0 }).max(120.0);
    let vp = tree.spawn(
        "scene_view",
        WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() },
        UiStyle { width: Some(w), height: Some(vp_h), corner_radius: 0.0, fill_color: pk::CANVAS, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    build_scene_overlays(tree, vp, scene, state, w);
    tree.add_child(col, vp);

    if state.show_bottom {
        let sp = h_splitter(tree, "Splitter_Bottom", pk::EDITOR);
        tree.add_child(col, sp);
        let bottom = build_bottom_panel(tree, state, w, bottom_h);
        tree.add_child(col, bottom);
    }
    col
}

fn build_vp_tabs(tree: &mut UiTree, state: &EditorState, w: f32) -> UiNodeId {
    let tabs = tree.spawn(
        "EditorTabs",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, height: Some(TABS_H), gap: 0.0, corner_radius: 0.0, fill_color: pk::TITLE, flex_shrink: 0.0, ..Default::default() },
    );
    for (id, glyph, label, tab) in [
        ("VpTab_Scene", ic::GLOBE, "Scene", crate::state::ViewportTab::Scene),
        ("VpTab_Game", ic::GAMEPAD_2, "Game", crate::state::ViewportTab::Game),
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

fn float_bar(tree: &mut UiTree, name: &str, x: f32, w: f32) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(30.0),
            gap: 1.0,
            pad: Some([3.0, 0.0, 3.0, 0.0]),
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
    // Left: transform tools.
    let left = float_bar(tree, "SceneToolsOverlay", 12.0, 3.0 * 27.0 + 6.0);
    for (id, glyph, mode) in [
        ("GizmoMoveBtn", ic::MOVE, GizmoMode::Translate),
        ("GizmoRotBtn", ic::ROTATE_3D, GizmoMode::Rotate),
        ("GizmoScaleBtn", ic::SCALING, GizmoMode::Scale),
    ] {
        let active = state.gizmo_mode == mode;
        let b = kit::icon_btn(tree, state, id, glyph, 26.0, 14.0, active, if active { pk::WHITE } else { pk::TEXT });
        tree.set_style(b, UiStyle { height: Some(24.0), ..tree.get(b).unwrap().style });
        tree.add_child(left, b);
    }
    tree.add_child(vp, left);

    // Right: shading picker, grid toggle, frame selected.
    let shade = match scene.debug_mode {
        DebugViewMode::Normal => "Normal",
        DebugViewMode::Albedo => "Albedo",
        DebugViewMode::Depth => "Depth",
        DebugViewMode::Wireframe => "Wireframe",
        DebugViewMode::Overdraw => "Overdraw",
        DebugViewMode::Lit => "Lit",
    };
    let shade_w = 18.0 + 21.0 + kit::measure(shade, 12.0, FontKind::Sans) + 20.0;
    let right_w = shade_w + 2.0 * 27.0 + 8.0;
    let right = float_bar(tree, "SceneViewOverlay", (w - right_w - 12.0).max(120.0), right_w);
    let sb = kit::text_btn(tree, state, "ShadingBtn", Some(ic::SUN), shade, true, 24.0, false, state.open_menu == OpenMenu::Shading, pk::TEXT);
    tree.add_child(right, sb);
    let g = kit::icon_btn(tree, state, "ToggleGridBtn", ic::GRID_3X3, 26.0, 14.0, state.show_grid, if state.show_grid { pk::WHITE } else { pk::TEXT });
    tree.add_child(right, g);
    let f = kit::icon_btn(tree, state, "InspFocusBtn", ic::CROSSHAIR, 26.0, 14.0, false, if state.selected.is_some() { pk::TEXT } else { pk::DIM });
    tree.add_child(right, f);
    tree.add_child(vp, right);

    // Orientation gizmo: world axes projected through the live editor camera rotation.
    let size = 76.0f32;
    let gz = tree.spawn(
        "OrientationGizmo",
        WidgetKind::Panel,
        UiStyle { width: Some(size), height: Some(size + 18.0), overlay: true, absolute_pos: Some([w - size - 14.0, 50.0]), ..Default::default() },
    );
    let rot = Quat::from_rotation_y(state.cam_yaw) * Quat::from_rotation_x(state.cam_pitch.clamp(-1.45, 1.45));
    let inv = rot.inverse();
    let c = size * 0.5;
    let mut axes: Vec<(&str, &str, [f32; 4], Vec3)> = vec![
        ("CamPreset_X", "X", pk::AXIS_X, inv * Vec3::X),
        ("CamPreset_Y", "Y", pk::AXIS_Y, inv * Vec3::Y),
        ("CamPreset_Z", "Z", pk::AXIS_Z, inv * Vec3::Z),
    ];
    // Paint far axes first so the nearest ball is on top.
    axes.sort_by(|a, b| a.3.z.partial_cmp(&b.3.z).unwrap_or(std::cmp::Ordering::Equal));
    for (id, label, color, d) in &axes {
        let len = 26.0f32;
        let (dx, dy) = (d.x * len, -d.y * len);
        // dotted shaft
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
    let persp = tree.spawn(
        "CamPreset_Persp",
        WidgetKind::Button { label: "Persp".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(size),
            height: Some(16.0),
            corner_radius: 3.0,
            text_color: if state.hovered == "CamPreset_Persp" { pk::HI } else { pk::MUTED },
            text_align: TextAlign::Center,
            font_size: 11.0,
            absolute_pos: Some([0.0, size + 2.0]),
            ..Default::default()
        },
    );
    tree.add_child(gz, persp);
    tree.add_child(vp, gz);
}
