//! Scene viewport floating toolbars (Q/W/E/R, Pivot/Space, Snap, 2D/Shading/Grid/Gizmos)
//! and Unity-aligned 3D Orientation Gizmo.

use crate::kit;
use crate::scene_camera::SCENE_AXIS_VIEWS;
use crate::state::{EditorState, HandlePivot, HandleSpace, OpenMenu};
use crate::theme_ext::{hex, pk, with_alpha};
use crate::tile_anim_scene_preview as tile_anim;
use me_render::{DebugViewMode, ExtractedScene, GizmoMode};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const FLOAT_BAR_H: f32 = 28.0;
const BTN_H: f32 = 22.0;

pub(super) fn scene_tools_stacked(state: &EditorState, w: f32) -> bool {
    w < if state.scene_is_2d { 850.0 } else { 490.0 }
}

pub(super) fn scene_anim_stacked(state: &EditorState, w: f32) -> bool {
    state.scene_is_2d && w < 375.0
}

fn float_bar(tree: &mut UiTree, name: &str, x: f32, w: f32) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(FLOAT_BAR_H),
            gap: 2.0,
            pad: Some([4.0, 0.0, 4.0, 0.0]),
            corner_radius: 3.0,
            border_width: 1.0,
            shadow_blur: 4.0,
            fill_color: with_alpha(pk::SUB_BAR, 0.94),
            border_color: pk::FLOAT_BORDER,
            overlay: true,
            absolute_pos: Some([x, 8.0]),
            align_items: Some(Align::Center),
            ..Default::default()
        },
    )
}

fn set_children_color(tree: &mut UiTree, id: UiNodeId, color: [f32; 4]) {
    let children = tree.get(id).map(|n| n.children.clone()).unwrap_or_default();
    for child in children {
        if let Some(node) = tree.get_mut(child) {
            node.style.text_color = color;
        }
    }
}

/// Unity mode button: blue fill + crisp border + white foreground when active.
fn style_mode_btn(tree: &mut UiTree, id: UiNodeId, active: bool) {
    let mut style = tree.get(id).unwrap().style.clone();
    style.height = Some(BTN_H);
    style.corner_radius = 2.0;
    if active {
        style.fill_color = pk::SEL;
        style.border_width = 1.0;
        style.border_color = pk::SEL_BORDER;
        tree.set_style(id, style);
        set_children_color(tree, id, pk::WHITE);
    } else {
        tree.set_style(id, style);
    }
}

/// Unity always-on toggle (Grid / Gizmos): recessed grey when enabled, transparent when off.
fn style_recessed_btn(tree: &mut UiTree, id: UiNodeId, active: bool) {
    let mut style = tree.get(id).unwrap().style.clone();
    style.height = Some(BTN_H);
    style.corner_radius = 2.0;
    if active {
        style.fill_color = pk::PRESSED;
        style.border_width = 1.0;
        style.border_color = pk::LINE;
        tree.set_style(id, style);
        set_children_color(tree, id, pk::WHITE);
    } else {
        style.border_width = 0.0;
        tree.set_style(id, style);
        set_children_color(tree, id, pk::MUTED);
    }
}

pub(super) fn build_scene_tools(
    tree: &mut UiTree,
    scene: &ExtractedScene,
    state: &EditorState,
    w: f32,
    runtime: me_asset::TileAnimationClock,
) -> [Option<UiNodeId>; 3] {
    let light_icon_only = w < super::SCENE_COMPACT_W;
    let pivot_lbl = match state.handle_pivot { HandlePivot::Pivot => "Pivot", HandlePivot::Center => "Center" };
    let batch_2d = state.scene_is_2d && state.multi_selected();
    let space_lbl = if state.handle_space == HandleSpace::Local && !batch_2d { "Local" } else { "Global" };
    let snap_lbl = state.snap_increment.to_string();
    let pivot_w = 18.0 + kit::measure(pivot_lbl, 12.0, FontKind::Sans) + 21.0;
    let space_w = 18.0 + kit::measure(space_lbl, 12.0, FontKind::Sans) + 21.0;
    let snap_w = 18.0 + kit::measure(&snap_lbl, 12.0, FontKind::Sans);
    let shade = match scene.debug_mode {
        DebugViewMode::Normal => "Normals",
        DebugViewMode::Albedo => "Albedo",
        DebugViewMode::Roughness => "Roughness",
        DebugViewMode::Metallic => "Metallic",
        DebugViewMode::AmbientOcclusion => "AO",
        DebugViewMode::Emission => "Emission",
        DebugViewMode::Depth => "Depth",
        DebugViewMode::Wireframe => "Wireframe",
        DebugViewMode::ShadedWireframe => "Shaded Wire",
        DebugViewMode::Overdraw => "Overdraw",
        DebugViewMode::Lit => "Shaded",
    };
    let d2_w = 18.0 + kit::measure("2D", 12.0, FontKind::Sans);
    let shade_w = 18.0 + 21.0 + kit::measure(shade, 12.0, FontKind::Sans) + 20.0;
    let anim_stacked = scene_anim_stacked(state, w);
    let anim_w = if state.scene_is_2d && !anim_stacked { tile_anim::TOOL_WIDTH + 2.0 } else { 0.0 };
    let inset = if w < 300.0 { 4.0 } else { 12.0 };
    let measure = |compact| {
        // Nine icon buttons at compact widths, two separators, padding and eleven gaps.
        let tool_box = if compact { ((w - 2.0 * inset - snap_w - 34.0) / 9.0).clamp(14.0, 22.0) } else { 26.0 };
        let edit_w = if compact { tool_box } else { kit::text_btn_width("Edit", true, false) };
        let left = 6.0 * tool_box + if compact { 2.0 * tool_box } else { pivot_w + space_w } + snap_w + edit_w + 34.0;
        let nav_w = if !state.scene_is_2d { 0.0 } else if compact { 26.0 } else { 43.0 + kit::measure("Nav Flow", 12.0, FontKind::Sans) };
        let ray_w = if !state.scene_is_2d { 0.0 } else if compact { 24.0 } else { 43.0 + kit::measure("Raycasts", 12.0, FontKind::Sans) };
        let lighting_width = if !state.scene_is_2d { 0.0 } else if light_icon_only { tool_box + 2.0 } else { 118.0 };
        let right = d2_w + if compact { tool_box } else { shade_w } + 3.0 * tool_box + 36.0 + lighting_width + nav_w + ray_w + anim_w;
        (tool_box, left, right)
    };
    let stack = scene_tools_stacked(state, w);
    let full = measure(false);
    let (_, full_left, full_right) = full;
    let compact = light_icon_only || state.scene_is_2d && stack || !stack && full_left + full_right + 2.0 * inset + 2.0 > w;
    let (tool_box, left_w, right_w) = if compact { measure(true) } else { full };

    let left = float_bar(tree, "SceneToolsOverlay", inset, left_w);
    if crate::state::snap_step::toolbar_draft(state) {
        crate::state::snap_step::draw(tree, state, left);
    } else {
        for (id, glyph, mode) in [
            ("GizmoViewBtn", ic::MOUSE_POINTER_2, GizmoMode::View),
            ("GizmoMoveBtn", ic::MOVE, GizmoMode::Translate),
            ("GizmoRotBtn", ic::ROTATE_3D, GizmoMode::Rotate),
            ("GizmoScaleBtn", ic::SCALING, GizmoMode::Scale),
        ] {
            let active = state.gizmo_mode == mode && !state.rect_tool && state.tile_brush.mode().is_none();
            let blocked = state.multi_selected() && matches!(mode, GizmoMode::Rotate | GizmoMode::Scale);
            let fg = if blocked { pk::DIM } else if active { pk::WHITE } else { pk::TEXT };
            let b = kit::icon_btn(tree, state, id, glyph, tool_box, 14.0, active && !blocked, fg);
            style_mode_btn(tree, b, active && !blocked);
            tree.add_child(left, b);
        }
        let rect_active = state.scene_is_2d && state.rect_tool;
        let rect_disabled = !state.scene_is_2d || state.multi_selected();
        let rect_on = rect_active && !rect_disabled;
        let rect_fg = if rect_disabled { pk::DIM } else if rect_on { pk::WHITE } else { pk::TEXT };
        let rect = kit::icon_btn(tree, state, "GizmoRectBtn", ic::SQUARE_DASHED, tool_box, 14.0, rect_on, rect_fg);
        if !state.scene_is_2d { tree.get_mut(rect).unwrap().kind = WidgetKind::Panel; }
        style_mode_btn(tree, rect, rect_on);
        tree.add_child(left, rect);
        let s1 = kit::vsep(tree, "SceneTools::s1", 16.0);
        tree.add_child(left, s1);
        let pb = if compact {
            kit::icon_btn(tree, state, "HandlePivotBtn", ic::LOCATE_FIXED, tool_box, 13.0, false, pk::TEXT)
        } else {
            kit::text_btn(tree, state, "HandlePivotBtn", Some(ic::LOCATE_FIXED), pivot_lbl, false, BTN_H, false, false, pk::TEXT)
        };
        style_mode_btn(tree, pb, false);
        tree.add_child(left, pb);
        let local = state.handle_space == HandleSpace::Local && !batch_2d;
        let space_fg = if batch_2d { pk::DIM } else if local { pk::WHITE } else { pk::TEXT };
        let sb = if compact {
            kit::icon_btn(tree, state, "HandleSpaceBtn", ic::GLOBE, tool_box, 13.0, local, space_fg)
        } else {
            kit::text_btn(tree, state, "HandleSpaceBtn", Some(ic::GLOBE), space_lbl, false, BTN_H, false, local, space_fg)
        };
        style_mode_btn(tree, sb, local);
        tree.add_child(left, sb);
        let s2 = kit::vsep(tree, "SceneTools::s2", 16.0);
        tree.add_child(left, s2);
        let mag = kit::icon_btn(tree, state, "SnapToggleBtn", ic::MAGNET, tool_box, 14.0, state.snap_enabled, if state.snap_enabled { pk::WHITE } else { pk::TEXT });
        style_mode_btn(tree, mag, state.snap_enabled);
        tree.add_child(left, mag);
        let step = kit::text_btn(tree, state, "SnapStepBtn", None, &snap_lbl, false, BTN_H, false, false, if state.snap_enabled { pk::HI } else { pk::MUTED });
        style_mode_btn(tree, step, false);
        tree.get_mut(step).unwrap().accessible_label = Some(format!("Grid step {snap_lbl} m. Click to cycle presets."));
        tree.add_child(left, step);
        let id = crate::state::snap_step::EDIT;
        let edit = if compact {
            kit::icon_btn(tree, state, id, ic::PENCIL, tool_box, 13.0, false, pk::TEXT)
        } else {
            kit::text_btn(tree, state, id, Some(ic::PENCIL), "Edit", false, BTN_H, false, false, pk::TEXT)
        };
        style_mode_btn(tree, edit, false);
        tree.get_mut(edit).unwrap().accessible_label = Some("Edit grid snap step".into());
        tree.add_child(left, edit);
    }

    let right = float_bar(tree, "SceneViewOverlay", if stack { inset } else { w - right_w - inset }, right_w);
    if stack {
        tree.set_style(right, UiStyle { absolute_pos: Some([inset, 42.0]), ..tree.get(right).unwrap().style });
    }
    let d2 = kit::text_btn(tree, state, "Scene2DBtn", None, "2D", false, BTN_H, false, state.scene_is_2d, if state.scene_is_2d { pk::WHITE } else { pk::TEXT });
    style_mode_btn(tree, d2, state.scene_is_2d);
    tree.add_child(right, d2);
    let shading_open = state.open_menu == OpenMenu::Shading;
    let sh = if compact {
        kit::icon_btn(tree, state, "ShadingBtn", ic::SUN, tool_box, 14.0, shading_open, pk::TEXT)
    } else {
        kit::text_btn(tree, state, "ShadingBtn", Some(ic::SUN), shade, true, BTN_H, false, shading_open, pk::TEXT)
    };
    style_mode_btn(tree, sh, shading_open);
    tree.add_child(right, sh);
    let g = kit::icon_btn(tree, state, "ToggleGridBtn", ic::GRID_3X3, tool_box, 14.0, state.show_grid, if state.show_grid { pk::WHITE } else { pk::MUTED });
    style_recessed_btn(tree, g, state.show_grid);
    tree.add_child(right, g);
    if state.scene_is_2d && !anim_stacked {
        let animation = tile_anim::controls(tree, state, runtime);
        tree.add_child(right, animation);
    }
    let gz_btn = kit::icon_btn(tree, state, "ToggleGizmosBtn", ic::EYE, tool_box, 14.0, state.show_gizmos, if state.show_gizmos { pk::WHITE } else { pk::MUTED });
    style_recessed_btn(tree, gz_btn, state.show_gizmos);
    tree.add_child(right, gz_btn);
    let types_open = state.open_menu == OpenMenu::SceneGizmoTypes;
    let types = kit::icon_btn(tree, state, "SceneGizmoTypesBtn", ic::CHEVRON_DOWN, 16.0, 12.0, types_open, pk::TEXT);
    style_mode_btn(tree, types, types_open);
    tree.add_child(right, types);
    if state.scene_is_2d {
        let id = "Btn_SceneToggle2dLighting";
        let enabled = state.scene_lighting_2d;
        let color = if enabled { pk::IC_LIGHT } else { pk::MUTED };
        let button = if light_icon_only {
            kit::icon_btn(tree, state, id, ic::SUN, tool_box, 14.0, false, color)
        } else {
            kit::text_btn(tree, state, id, Some(ic::SUN), if enabled { "2D Light: ON" } else { "2D Light: OFF" }, false, BTN_H, false, false, color)
        };
        let mut style = tree.get(button).unwrap().style.clone();
        style.height = Some(BTN_H);
        style.corner_radius = 2.0;
        if enabled {
            style.fill_color = [0.231, 0.188, 0.086, 1.0];
            style.border_color = pk::IC_LIGHT;
            style.border_width = 1.0;
        }
        tree.set_style(button, style);
        tree.add_child(right, button);
    }
    let f = kit::icon_btn(tree, state, "InspFocusBtn", ic::CROSSHAIR, tool_box, 14.0, false, if state.selected.is_some() { pk::TEXT } else { pk::DIM });
    style_mode_btn(tree, f, false);
    tree.add_child(right, f);
    if state.scene_is_2d {
        let active = state.canvas_nav.visualize;
        let color = if active { pk::WHITE } else { pk::TEXT };
        let id = crate::canvas_nav_actions::FLOW;
        let nav = if compact {
            kit::icon_btn(tree, state, id, ic::COMPASS, 22.0, 14.0, active, color)
        } else {
            kit::text_btn(tree, state, id, Some(ic::COMPASS), "Nav Flow", false, BTN_H, false, active, color)
        };
        style_mode_btn(tree, nav, active);
        tree.add_child(right, nav);
        let ray_active = state.scene_show_raycasts;
        let ray_color = if ray_active { pk::WHITE } else { pk::TEXT };
        let ray = if compact {
            kit::icon_btn(tree, state, "SceneRaycastOverlayBtn", ic::MOUSE_POINTER_2, 22.0, 14.0, ray_active, ray_color)
        } else {
            kit::text_btn(tree, state, "SceneRaycastOverlayBtn", Some(ic::MOUSE_POINTER_2), "Raycasts", false, BTN_H, false, ray_active, ray_color)
        };
        style_recessed_btn(tree, ray, ray_active);
        tree.get_mut(ray).unwrap().accessible_label = Some("Toggle Raycast Target wireframe overlay".into());
        tree.add_child(right, ray);
    }
    let animation_bar = anim_stacked.then(|| {
        let band = float_bar(tree, "SceneTileAnimOverlay", inset, tile_anim::TOOL_WIDTH + 8.0);
        tree.set_style(band, UiStyle { absolute_pos: Some([inset, 76.0]), ..tree.get(band).unwrap().style });
        let animation = tile_anim::controls(tree, state, runtime);
        tree.add_child(band, animation);
        band
    });
    [Some(left), Some(right), animation_bar]
}

fn spawn_cube(tree: &mut UiTree, gz: UiNodeId, c: f32) {
    let cube = tree.spawn("OrientationGizmo::cube", WidgetKind::Panel, UiStyle {
        width: Some(13.0), height: Some(13.0), corner_radius: 2.0,
        fill_color: hex(0x7A7A7A), border_width: 1.0, border_color: hex(0x2B2B2B),
        absolute_pos: Some([c - 6.5, c - 6.5]), hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(gz, cube);
}

fn spawn_dots(tree: &mut UiTree, gz: UiNodeId, id: &str, c: f32, [cx, cy]: [f32; 2], count: u32, sz: f32, color: [f32; 4]) {
    let half = sz * 0.5;
    let denom = (count + 1) as f32;
    for k in 1..=count {
        let t = k as f32 / denom;
        let dot = tree.spawn(format!("{id}::dot{k}"), WidgetKind::Panel, UiStyle {
            width: Some(sz), height: Some(sz), corner_radius: half, fill_color: color,
            absolute_pos: Some([c + (cx - c) * t - half, c + (cy - c) * t - half]),
            hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(gz, dot);
    }
}

pub(super) fn build_orientation_gizmo(tree: &mut UiTree, state: &EditorState, [w, h]: [f32; 2], y: f32) -> UiNodeId {
    let size = 76.0;
    let diagram = h >= y + 94.0;
    let height = if diagram { size + 18.0 } else { 58.0 };
    let gz = tree.spawn("OrientationGizmo", WidgetKind::Panel, UiStyle {
        width: Some(size), height: Some(height), overlay: true,
        absolute_pos: Some([(w - size - 12.0).max(0.0), y.min((h - height).max(0.0))]), ..Default::default()
    });
    let colors = [pk::AXIS_X, pk::AXIS_Y, pk::AXIS_Z];
    let current = state.scene_axis_view().map(|axis| axis.button);
    let proj_lbl = if state.scene_is_iso { "Iso" } else { "Persp" };
    if diagram {
        let (_, cam_rot) = state.scene_camera_pose();
        let inv = cam_rot.inverse();
        let c = size * 0.5;
        let mut axes = std::array::from_fn::<_, 6, _>(|index| {
            let axis = SCENE_AXIS_VIEWS[index];
            (axis, colors[index % 3], index < 3, inv * axis.back)
        });
        axes.sort_by(|a, b| a.3.z.total_cmp(&b.3.z));
        let lateral: Vec<[f32; 2]> = axes
            .iter()
            .filter_map(|(_, _, _, d)| (d.x.hypot(d.y) >= 0.35).then_some([c + d.x * 26.0, c - d.y * 26.0]))
            .collect();
        let rear_pos = [(17.0_f32, -17.0_f32), (-17.0, -17.0), (17.0, 17.0), (-17.0, 17.0)]
            .into_iter()
            .map(|(ox, oy)| [c + ox, c + oy])
            .max_by(|a, b| {
                let min_d2 = |p: [f32; 2]| {
                    lateral
                        .iter()
                        .map(|q| (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2))
                        .fold(f32::INFINITY, f32::min)
                };
                min_d2(*a).total_cmp(&min_d2(*b))
            })
            .unwrap_or([c + 17.0, c - 17.0]);
        let mut cube_drawn = false;
        for (axis, axis_color, pos, d) in axes {
            if !cube_drawn && d.z >= 0.0 {
                spawn_cube(tree, gz, c);
                cube_drawn = true;
            }
            let active = current == Some(axis.button);
            let hovered = state.hovered == axis.button;
            let len_2d = d.x.hypot(d.y);
            let (cx, cy, btn_sz, fill, border, fg, label) = if len_2d >= 0.35 {
                let (cx, cy) = (c + d.x * 26.0, c - d.y * 26.0);
                if pos {
                    spawn_dots(tree, gz, axis.button, c, [cx, cy], 4, 3.0, axis_color);
                    let fg = if hovered { axis_color } else { pk::WHITE };
                    let fill = if hovered { pk::WHITE } else { axis_color };
                    (cx, cy, 16.0, fill, None, fg, axis.label.trim_start_matches('+'))
                } else {
                    spawn_dots(tree, gz, axis.button, c, [cx, cy], 3, 2.5, hex(0x666666));
                    if hovered || active {
                        let fg = if hovered { axis_color } else { pk::WHITE };
                        let fill = if hovered { pk::WHITE } else { axis_color };
                        (cx, cy, 15.0, fill, None, fg, axis.label)
                    } else {
                        (cx, cy, 12.0, hex(0x6E6E6E), Some(hex(0x2B2B2B)), pk::WHITE, "")
                    }
                }
            } else if d.z >= 0.0 {
                let fg = if hovered { axis_color } else { pk::WHITE };
                let fill = if hovered { pk::WHITE } else { axis_color };
                let lbl = if pos { axis.label.trim_start_matches('+') } else { axis.label };
                (c, c, 16.0, fill, None, fg, lbl)
            } else {
                // Place rear end-on pole in the quadrant farthest from lateral axes so it stays clickable.
                let fill = if hovered { pk::WHITE } else if active { axis_color } else { hex(0x4A4A4A) };
                let fg = if hovered { axis_color } else if active { pk::WHITE } else { pk::TEXT };
                let lbl = if hovered || active { axis.label } else { "" };
                (rear_pos[0], rear_pos[1], 14.0, fill, Some(axis_color), fg, lbl)
            };
            let half = btn_sz * 0.5;
            let ball = tree.spawn(axis.button, WidgetKind::Button { label: label.into(), hovered: false, pressed: false }, UiStyle {
                width: Some(btn_sz), height: Some(btn_sz), corner_radius: half, fill_color: fill,
                border_width: if border.is_some() { 1.0 } else { 0.0 }, border_color: border.unwrap_or(pk::CLEAR),
                text_color: fg, text_align: TextAlign::Center, font: FontKind::SansSemibold, font_size: 10.0,
                absolute_pos: Some([cx - half, cy - half]), ..Default::default()
            });
            tree.get_mut(ball).unwrap().accessible_label = Some(axis.label.into());
            tree.add_child(gz, ball);
        }
        if !cube_drawn { spawn_cube(tree, gz, c); }
        let iso_hovered = state.hovered == "CamPreset_Iso";
        let iso_w = 48.0;
        let persp = tree.spawn("CamPreset_Iso", WidgetKind::Button { label: proj_lbl.into(), hovered: false, pressed: false }, UiStyle {
            width: Some(iso_w), height: Some(16.0), corner_radius: 3.0,
            fill_color: if iso_hovered { with_alpha(pk::HOVER, 0.88) } else { with_alpha(pk::TITLE, 0.36) },
            text_color: if iso_hovered { pk::WHITE } else { pk::HI }, text_align: TextAlign::Center,
            font_size: 11.0, absolute_pos: Some([(size - iso_w) * 0.5, size + 1.0]), ..Default::default()
        });
        tree.add_child(gz, persp);
        return gz;
    }

    // Fallback for extremely short viewports (< 102px) so all 6 axes stay accessible.
    for (index, axis) in SCENE_AXIS_VIEWS.into_iter().enumerate() {
        let column = index % 3;
        let active = current == Some(axis.button);
        let hovered = state.hovered == axis.button;
        let color = colors[column];
        let btn = tree.spawn(axis.button, WidgetKind::Button { label: axis.label.into(), hovered: false, pressed: false }, UiStyle {
            width: Some(24.0), height: Some(17.0), corner_radius: 2.0,
            fill_color: if hovered { pk::WHITE } else if active { color } else { pk::FLOAT_BG },
            text_color: if active && !hovered { pk::WHITE } else { color }, text_align: TextAlign::Center,
            font: FontKind::SansSemibold, font_size: 10.0,
            absolute_pos: Some([column as f32 * 26.0, (index / 3) as f32 * 19.0]), ..Default::default()
        });
        tree.add_child(gz, btn);
    }
    let persp = tree.spawn("CamPreset_Iso", WidgetKind::Button { label: proj_lbl.into(), hovered: false, pressed: false }, UiStyle {
        width: Some(size), height: Some(16.0), corner_radius: 2.0,
        text_color: if state.hovered == "CamPreset_Iso" { pk::HI } else { pk::MUTED },
        text_align: TextAlign::Center, font_size: 11.0, absolute_pos: Some([0.0, 40.0]), ..Default::default()
    });
    tree.add_child(gz, persp);
    gz
}
