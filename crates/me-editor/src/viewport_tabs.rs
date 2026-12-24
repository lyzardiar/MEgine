//! Unity-aligned `Scene` (`view_id: 0`) and `Game` (`view_id: 2`) dockable viewport panes:
//! - `Scene` View: breadcrumb, floating Q/W/E/R + Pivot/Space + Snap bar, 2D + 7 Shading modes
//!   (including `Shaded Wireframe`) + Grid/Gizmos/Frame toggles, and live 3D Orientation Gizmo
//! - `Game` View: independent `view_id: 2` (can run simultaneously side-by-side with `Scene`!),
//!   Display 1, Aspect Ratio letterbox framing, Maximize on Play, Mute Audio, Stats HUD, Gizmos toggle.

mod game_stats;
#[cfg(test)]
mod toolbar_tests;
pub(crate) mod canvas_warnings;
pub(crate) mod scene_path;
mod overdraw_legend;

use crate::controls::tile_brush::toolbar as tile_brush;
use crate::game_input::{GamePixelStatus, game_pixel_status_for_slot};
use crate::kit;
use crate::scene_camera::SCENE_AXIS_VIEWS;
use crate::state::{EditorState, HandlePivot, HandleSpace, OpenMenu};
use crate::theme_ext::pk;
use crate::tile_anim_scene_preview as tile_anim;
use me_render::{DebugViewMode, ExtractedScene, GizmoMode};
use me_scene::{CanvasRenderMode, UiCanvas};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const CRUMB_H: f32 = 24.0;
const GAME_BAR_H: f32 = 28.0;
const GAME_CAMERA_WARNING_H: f32 = 76.0;
const GAME_OVERLAY_NO_CAM_H: f32 = 26.0;
pub(crate) const SCENE_COMPACT_W: f32 = 580.0;
const SCENE_STACKED_W: f32 = 420.0;
pub(crate) const GAME_STAGE_COLOR: [f32; 4] = [0.05, 0.05, 0.06, 1.0];

#[path = "canvas_image_mask_gizmos.rs"]
pub(crate) mod canvas_image_mask_gizmos;

pub fn build_scene_pane(
    tree: &mut UiTree,
    app: &mut me_app::App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let wrap = tree.spawn(
        "ScenePane",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: pk::EDITOR, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let crumb = build_vp_breadcrumb(tree, state, w);
    let crumb_height = tree.get(crumb).unwrap().style.height.unwrap_or(CRUMB_H);
    tree.add_child(wrap, crumb);
    crate::script_debug_ui::build_paused_banner(tree, wrap, state, w);
    let brush_h = if tile_brush::visible(state) { tile_brush::HEIGHT } else { 0.0 };
    let tools_h = if scene_anim_stacked(state, w) { 120.0 } else if scene_tools_stacked(state, w) { 84.0 } else if w < SCENE_COMPACT_W || brush_h > 0.0 { 48.0 } else { 0.0 };
    let available = (h - crumb_height - tools_h - brush_h - crate::script_debug_ui::paused_height(state, w)).max(1.0);
    let preview_h = crate::particle_preview::ui::reserved_height(state, w, available);
    let vp_h = (available - preview_h).max(1.0);
    let scene = app.world.resource::<ExtractedScene>();
    let show_overdraw = !state.scene_is_2d && scene.debug_mode == DebugViewMode::Overdraw;
    let runtime = tile_anim::runtime_clock(app);
    let frozen = state.tools.frame_dbg.frozen(0);
    if frozen && tools_h + brush_h > 0.0 {
        // Keep the captured viewport's geometry, without leaving a live tool or
        // brush row above it on narrow windows. Resume stays on the viewport.
        let rail = tree.spawn("SceneFrozenRail", WidgetKind::Panel, UiStyle {
            width: Some(w), height: Some(tools_h + brush_h), flex_shrink: 0.0, fill_color: pk::EDITOR,
            align_items: Some(Align::Center), justify: Some(Align::Center), clip_children: true, ..Default::default()
        });
        let label = kit::text(tree, "SceneToolsPaused", "Scene tools paused", 12.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(rail, label);
        tree.add_child(wrap, rail);
    } else if tools_h > 0.0 {
        let rail = tree.spawn("SceneToolRail", WidgetKind::Panel, UiStyle {
            width: Some(w), height: Some(tools_h), flex_shrink: 0.0, fill_color: pk::EDITOR, clip_children: true, ..Default::default()
        });
        for control in build_scene_tools(tree, scene, state, w, runtime).into_iter().flatten() {
            tree.add_child(rail, control);
        }
        tree.add_child(wrap, rail);
    }
    if !frozen && brush_h > 0.0 {
        let row = tile_brush::row(tree, app, state, w);
        tree.add_child(wrap, row);
    }
    let vp = tree.spawn(
        "scene_view",
        WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() },
        UiStyle { width: Some(w), height: Some(vp_h), corner_radius: 0.0, fill_color: pk::CANVAS, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    if frozen {
        crate::tool_state::frame_debugger_panel::frozen_banner(tree, vp, state, w);
        tree.add_child(wrap, vp);
        return wrap;
    }
    let bars = if tools_h == 0.0 { build_scene_tools(tree, scene, state, w, runtime) } else { [None; 3] };
    let orientation = (!state.scene_is_2d).then(|| build_orientation_gizmo(tree, state, [w, vp_h], if tools_h > 0.0 { 10.0 } else { 50.0 }));
    state.scene_gizmo_types.remember_overlays(tree, [bars[0], bars[1], orientation]);
    crate::sorting_group_gizmos::remember_view(state, [w, vp_h]);
    crate::sorting_group_gizmos::draw(tree, vp, app, state, [w, vp_h]);
    crate::controls::scene_2d_gizmo_input::draw_scene_guides(tree, vp, app, state, [w, vp_h], tools_h == 0.0);
    crate::gizmo_drag::draw_batch_move_2d(tree, vp, app, state, [w, vp_h]);
    for control in bars.into_iter().flatten().chain(orientation) {
        tree.add_child(vp, control);
    }
    crate::controls::scene_2d_gizmo_input::draw_scene_drop_hint(tree, vp, state, [w, vp_h]);
    if show_overdraw {
        overdraw_legend::build(tree, vp, w, vp_h);
    }
    tree.add_child(wrap, vp);
    crate::particle_preview::collision_overlay::draw(tree, vp, state, [w, vp_h]);
    crate::particle_preview::ui::build(tree, state, wrap, vp, w, vp_h, preview_h);
    if brush_h > 0.0 { tile_brush::popup(tree, wrap, app, state, w, crumb_height + tools_h + brush_h); }
    wrap
}

pub fn build_game_pane(
    tree: &mut UiTree,
    app: &mut me_app::App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let wrap = tree.spawn(
        "GamePane",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: pk::EDITOR, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let preview = crate::game_input::camera::reconcile(app, 1.0);
    let has_camera = preview.is_some() || app.world.resource::<ExtractedScene>().active_camera.is_some();
    let has_overlay = !has_camera && app.world.query::<(me_ecs::Entity, &UiCanvas)>().iter(&app.world)
        .any(|(entity, canvas)| canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay && EditorState::is_entity_active(app, entity));
    let content_h = (h - GAME_BAR_H - 1.0 - crate::script_debug_ui::paused_height(state, w)).max(0.0);
    // An Overlay is a complete presentation for a Canvas2D project.
    // Keep the missing-camera guidance for ordinary 3D scenes.
    let camera_warning = has_overlay && !state.canvas_project;
    let area_h = if camera_warning { (content_h - GAME_OVERLAY_NO_CAM_H).max(0.0) } else { content_h };
    let stage = tree.spawn(
        "GameViewportStage",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(area_h),
            fill_color: GAME_STAGE_COLOR,
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    crate::game_input::resolution::sync(&mut app.world, state.game_aspect);
    let size = game_content_size([w, area_h], state.game_aspect.ratio());
    let [gw, gh] = if matches!(state.game_aspect, crate::state::GameAspect::Fixed(_)) && w >= 1.0 && area_h >= 1.0 {
        size.map(|side| side.max(1.0))
    } else { size };
    let slot = me_ui::UiRect { width: gw, height: gh, ..Default::default() };
    let display = crate::game_input::physical_game_slot(slot).map_or([0; 2], |slot| [slot.width as u32, slot.height as u32]);
    let pixel = match game_pixel_status_for_slot(&app.world, slot) {
        GamePixelStatus::NoCamera if has_overlay && state.canvas_project => GamePixelStatus::Disabled,
        status => status,
    };
    let hidden = canvas_warnings::present_badge(app, state);
    let lit = app.world.resource::<ExtractedScene>().lighting_2d.active_lights() > 0;
    let bar = build_game_toolbar(tree, state, pixel, w, hidden, lit);
    tree.add_child(wrap, bar);
    let l = kit::hline(tree, "GameBar::line");
    tree.add_child(wrap, l);
    crate::script_debug_ui::build_paused_banner(tree, wrap, state, w);
    if camera_warning {
        let warning = build_overlay_camera_warning(tree, state, w);
        tree.add_child(wrap, warning);
    }
    let vp = tree.spawn(
        "game_view",
        WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
        UiStyle { width: Some(gw), height: Some(gh), corner_radius: 0.0, fill_color: pk::CANVAS, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    tree.add_child(stage, vp);
    if state.tools.frame_dbg.frozen(2) {
        crate::tool_state::frame_debugger_panel::frozen_banner(tree, vp, state, gw);
        if state.game_show_stats { game_stats::build(tree, stage, app, state, w, display, pixel); }
        tree.add_child(wrap, stage);
        return wrap;
    }
    if !has_camera && !has_overlay {
        let warning = build_no_camera_card(tree, state, w, area_h);
        tree.add_child(stage, warning);
    }
    if state.game_captured() {
        let border = tree.spawn("game_view::capture", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([0.0, 0.0]), width: Some(gw), height: Some(gh), overlay: true,
            corner_radius: 0.0, border_width: 1.5, border_color: pk::PINK, ..Default::default()
        });
        tree.add_child(vp, border);
    }
    if state.game_show_stats {
        game_stats::build(tree, stage, app, state, w, display, pixel);
    }
    tree.add_child(wrap, stage);
    wrap
}

fn game_content_size([width, height]: [f32; 2], aspect: Option<f32>) -> [f32; 2] {
    match aspect {
        Some(ratio) if width > height * ratio => [(height * ratio).floor(), height],
        Some(ratio) => [width, (width / ratio).floor()],
        None => [width, height],
    }
}

fn camera_recovery_button(tree: &mut UiTree, state: &EditorState, label: &str, height: f32, available_w: f32) -> UiNodeId {
    if state.is_playing {
        let caption = if available_w < 110.0 { "Stop to add" } else { "Stop Play to add a camera" };
        return kit::text(tree, "GameCameraStopHint", caption, 11.0, pk::WARN, FontKind::Sans, Some(available_w));
    }
    let create = kit::text_btn(tree, state, "GameCreateCam2DBtn", None, label, false, height, true, false, pk::WARN);
    let style = tree.get(create).unwrap().style;
    if style.width.is_some_and(|width| width > available_w) {
        let pad = (available_w * 0.15).min(6.0);
        tree.set_style(create, UiStyle { width: Some(available_w), pad: Some([pad, 0.0, pad, 0.0]), ..style });
    }
    create
}

fn build_overlay_camera_warning(tree: &mut UiTree, state: &EditorState, width: f32) -> UiNodeId {
    let show_icon = width >= 120.0;
    let warning = tree.spawn("GameNoCameraWarning", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, width: Some(width), height: Some(GAME_OVERLAY_NO_CAM_H),
        pad: Some([8.0, 2.0, 8.0, 2.0]), gap: 6.0, align_items: Some(Align::Center), justify: Some(Align::End),
        corner_radius: 0.0, fill_color: [0.16, 0.13, 0.09, 1.0], clip_children: true, flex_shrink: 0.0, ..Default::default()
    });
    if show_icon {
        let icon = kit::icon(tree, "GameNoCameraIcon", ic::VIDEO, 13.0, pk::WARN);
        tree.add_child(warning, icon);
    }
    let (title, label) = match width {
        w if w >= 460.0 => (Some("Overlay UI active · No scene camera for world layers"), "+ Create 2D Camera"),
        w if w >= 280.0 => (Some("Overlay active · No camera"), "+ Create 2D Camera"),
        w if w >= 210.0 => (Some("No camera"), "+ 2D Camera"),
        w if w >= 180.0 => (None, "+ 2D Camera"),
        _ => (None, "+ Cam"),
    };
    if let Some(title) = title {
        let title = kit::text_grow(tree, "GameNoCameraTitle", title, 11.0, pk::WARN, FontKind::Sans);
        tree.add_child(warning, title);
    } else if show_icon {
        let spacer = kit::spacer(tree, "GameNoCameraWarning::spacer");
        tree.add_child(warning, spacer);
    }
    let button_w = (width - 16.0 - if show_icon { 17.0 + 12.0 } else { 0.0 }).max(1.0);
    let create = camera_recovery_button(tree, state, label, 20.0, button_w);
    tree.add_child(warning, create);
    warning
}

fn build_no_camera_card(tree: &mut UiTree, state: &EditorState, pane_w: f32, area_h: f32) -> UiNodeId {
    let width = (pane_w - 16.0).clamp(1.0, 400.0);
    let height = if area_h < 84.0 { area_h.max(28.0) } else { GAME_CAMERA_WARNING_H };
    let pos = [(pane_w - width) * 0.5, ((area_h - height) * 0.5).max(0.0)];
    let warning = tree.spawn("GameNoCameraWarning", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(width), height: Some(height), gap: 3.0,
        align_items: Some(Align::Center), justify: Some(Align::Center), absolute_pos: Some(pos), overlay: true,
        corner_radius: 6.0, fill_color: [0.17, 0.13, 0.09, 1.0], clip_children: true,
        flex_shrink: 0.0, ..Default::default()
    });
    let content_w = (width - 16.0).max(1.0);
    if height >= 46.0 {
        let title_row = kit::row(tree, "GameNoCameraTitleRow", 19.0, 5.0, [0.0, 0.0]);
        tree.set_style(title_row, UiStyle { width: Some(content_w), justify: Some(Align::Center), ..tree.get(title_row).unwrap().style });
        let icon = kit::icon(tree, "GameNoCameraIcon", ic::VIDEO, 14.0, pk::WARN);
        let title = kit::text(tree, "GameNoCameraTitle", "Display 1 — No cameras rendering", 12.0, pk::WARN, FontKind::SansSemibold, Some((content_w - 23.0).clamp(1.0, 210.0)));
        tree.add_child(title_row, icon);
        tree.add_child(title_row, title);
        tree.add_child(warning, title_row);
    }
    if height >= 66.0 {
        let prompt = kit::text(tree, "GameNoCameraHelp", "Add or activate a Camera to render this view", 11.0, pk::TEXT, FontKind::Sans, Some(content_w));
        tree.set_style(prompt, UiStyle { text_align: TextAlign::Center, ..tree.get(prompt).unwrap().style });
        tree.add_child(warning, prompt);
    }
    let label = if width < 242.0 { "+ Create 2D Camera" } else { "+ Create Orthographic 2D Camera" };
    let create = camera_recovery_button(tree, state, label, 24.0, content_w);
    tree.add_child(warning, create);
    warning
}

pub(crate) fn build_vp_breadcrumb(tree: &mut UiTree, state: &EditorState, width: f32) -> UiNodeId {
    let crumb = kit::row(tree, "SceneBreadcrumb", CRUMB_H, 5.0, [14.0, 8.0]);
    let path = if state.scene_is_2d {
        let label = if width < SCENE_STACKED_W { "● Clip" } else { "● Mask Clip" };
        let color = if state.scene_mask_clip { crate::canvas_ops::rgba(0x3FB950FF) } else { pk::MUTED };
        let clip = kit::text_btn(tree, state, "Btn_SceneToggleMaskClip", None, label, false, 22.0, false, state.scene_mask_clip, color);
        let aperture = canvas_image_mask_gizmos::toolbar_button(tree, state, width);
        let locale = crate::localization_preview::toolbar(tree, state, width, false);
        let path = kit::row(tree, "SceneBreadcrumbPath", CRUMB_H, 5.0, [0.0, 0.0]);
        let button_width = |id| tree.get(id).unwrap().style.width.unwrap_or(88.0);
        let max_width = (width - button_width(clip) - button_width(aperture) - button_width(locale) - 37.0).max(0.0);
        tree.set_style(path, UiStyle { width: Some(max_width), clip_children: true, ..tree.get(path).unwrap().style });
        tree.add_child(crumb, path);
        tree.add_child(crumb, locale);
        tree.add_child(crumb, clip);
        tree.add_child(crumb, aperture);
        path
    } else { crumb };
    let space = if state.scene_is_2d {
        tree.get(path).unwrap().style.width.unwrap_or_default()
    } else {
        (width - 22.0).max(0.0)
    };
    if state.prefab_document.is_some() {
        let back = kit::text_btn(tree, state, "BackToHostSceneBtn", Some(ic::ARROW_LEFT),
            "Back to Scene", false, 22.0, true, false, pk::PREFAB_BLUE);
        let occupied = tree.get(back).unwrap().style.width.unwrap() + 5.0;
        if state.scene_is_2d && space < occupied {
            let group = tree.spawn("PrefabBreadcrumbRows", WidgetKind::Panel, UiStyle {
                direction: FlexDir::Column, height: Some(CRUMB_H * 2.0), flex_shrink: 0.0, ..Default::default()
            });
            let navigation = kit::row(tree, "PrefabNavigation", CRUMB_H, 5.0, [14.0, 8.0]);
            tree.add_child(navigation, back);
            scene_path::build(tree, state, navigation, (width - 22.0 - occupied).max(0.0));
            tree.add_child(group, navigation);
            tree.add_child(group, crumb);
            return group;
        }
        tree.add_child(path, back);
        scene_path::build(tree, state, path, (space - occupied).max(0.0));
    } else {
        scene_path::build(tree, state, path, space);
    }
    crumb
}

pub(crate) fn build_game_toolbar(tree: &mut UiTree, state: &EditorState, pixel: GamePixelStatus, width: f32, hidden: usize, lit: bool) -> UiNodeId {
    let has_pixel_status = pixel != GamePixelStatus::Disabled;
    let narrow = width < 360.0 || hidden > 0 && width < 560.0;
    let tight = width < 250.0 && has_pixel_status;
    let dense_diagnostics = width < 240.0 || width < 300.0 && hidden > 0;
    let gap = if dense_diagnostics { 2.0 } else if tight { 3.0 } else if narrow { 4.0 } else if hidden > 0 && width < 440.0 { 5.0 } else { 6.0 };
    let padding = if tight || dense_diagnostics { [6.0, 6.0] } else { [8.0, 8.0] };
    let bar = kit::row(tree, "GameToolbar", GAME_BAR_H, gap, padding);
    let size_label;
    let label = match state.game_aspect {
        crate::state::GameAspect::Fixed(_) if narrow => "Fixed",
        crate::state::GameAspect::Fixed([w, h]) => { size_label = format!("{w}×{h}"); size_label.as_str() }
        crate::state::GameAspect::Free if narrow => "Free",
        other => other.label(),
    };
    let aspect_open = state.open_menu == OpenMenu::GameAspect;
    let aspect = if dense_diagnostics && hidden > 0 {
        let button = kit::icon_btn(tree, state, "GameAspectBtn", ic::SQUARE_DASHED, 22.0, 13.0, aspect_open, pk::HI);
        tree.get_mut(button).unwrap().accessible_label = Some(format!("Game aspect: {label}"));
        button
    } else {
        kit::text_btn(tree, state, "GameAspectBtn", None, label, !dense_diagnostics, 22.0, true, aspect_open, pk::HI)
    };
    if let crate::state::GameAspect::Fixed([w, h]) = state.game_aspect {
        tree.get_mut(aspect).unwrap().accessible_label = Some(format!("Game resolution {w} × {h} pixels"));
    }
    let locale = crate::localization_preview::toolbar(tree, state, width, true);
    let action_labels = ["Maximize On Play", "Mute Audio", "Stats", "Gizmos"];
    let full_diagnostic = (hidden > 0).then(|| format!("⚠ {hidden} Canvas Hidden"));
    let fixed_width = |id| tree.get(id).unwrap().style.width.unwrap_or(0.0);
    // Display, aspect, locale and spacer add three gaps to the action buttons' count.
    let full_gaps = action_labels.len() + 3 + usize::from(full_diagnostic.is_some());
    let full_width = padding.iter().sum::<f32>() + gap * full_gaps as f32
        + kit::text_btn_width("Camera", false, true) + fixed_width(aspect) + fixed_width(locale)
        + action_labels.iter().map(|label| kit::text_btn_width(label, false, false)).sum::<f32>()
        + full_diagnostic.as_deref().map_or(0.0, |label| kit::text_btn_width(label, false, false));
    let pixel_labels = (has_pixel_status && (hidden == 0 || width >= 380.0)).then(|| match pixel {
        GamePixelStatus::Active(layout) => {
            let prefix = if layout.crop() != [0; 4] { "Crop " } else { "" };
            (format!("Pixel Perfect · {} {}×", pixel.label(), layout.scale), format!("{prefix}{}×", layout.scale), pk::IC_CANVAS)
        }
        GamePixelStatus::Unavailable(_) => (pixel.label().into(), if dense_diagnostics { "PP error" } else { "PP unavailable" }.into(), pk::WARN),
        GamePixelStatus::NoCamera => (pixel.label().into(), "No camera".into(), pk::WARN),
        GamePixelStatus::Paused => (pixel.label().into(), "Paused".into(), pk::MUTED),
        GamePixelStatus::Disabled => unreachable!(),
    });
    let reserve = pixel_labels.as_ref().map_or(0.0, |(_, short, _)| kit::measure(short, 11.0, FontKind::SansSemibold) + 2.0 + gap);
    let show_display = width >= if hidden == 0 { 660.0 } else if has_pixel_status { 720.0 } else { 640.0 };
    let compact = !show_display || width < full_width + reserve;
    if show_display && !compact {
        let disp = kit::text_btn(tree, state, "GameDisplayLbl", None, "Camera", true, 22.0, true, state.open_menu == OpenMenu::GameCamera, pk::HI);
        tree.get_mut(disp).unwrap().accessible_label = Some("Game preview camera".into());
        tree.add_child(bar, disp);
    }
    tree.add_child(bar, aspect);
    tree.add_child(bar, locale);
    if let Some(full) = full_diagnostic {
        let caption = if width < 440.0 { format!("⚠ {hidden}") } else if compact { format!("⚠ {hidden} Hidden") } else { full };
        let showing = state.open_menu == OpenMenu::GameCanvasWarnings;
        let badge = if dense_diagnostics {
            kit::icon_btn(tree, state, canvas_warnings::BADGE, ic::TRIANGLE_ALERT, 22.0, 13.0, showing, pk::WARN)
        } else {
            kit::text_btn(tree, state, canvas_warnings::BADGE, None, &caption, false, 22.0, true, showing, pk::WARN)
        };
        let node = tree.get_mut(badge).unwrap();
        node.accessible_label = Some(if hidden == 1 { "Locate hidden Canvas".into() }
            else { format!("Choose among {hidden} hidden Canvases") });
        if narrow && !dense_diagnostics {
            let mut style = node.style.clone();
            style.flex_shrink = 2.0;
            tree.set_style(badge, style);
        }
        tree.add_child(bar, badge);
    }
    let leading = &tree.get(bar).unwrap().children;
    let fixed = leading.iter().map(|&id| tree.get(id).unwrap().style.width.unwrap_or(0.0)).sum::<f32>() + padding.iter().sum::<f32>() + gap * (leading.len() + action_labels.len()) as f32;
    let short_actions = 22.0 + ["Max", "Stats", "Gizmos"].iter().map(|s| kit::text_btn_width(s, false, false)).sum::<f32>();
    let icon_actions = width < 440.0 || compact && fixed + short_actions + reserve > width;
    let actions = [
        ("GameMaxOnPlayBtn", if compact { "Max" } else { action_labels[0] }, icon_actions.then_some(ic::MAXIMIZE_2), state.game_maximize_on_play),
        ("GameMuteBtn", action_labels[1], compact.then_some(ic::BELL), state.game_mute_audio),
        ("GameStatsBtn", action_labels[2], icon_actions.then_some(ic::ACTIVITY), state.game_show_stats),
        ("GameGizmosBtn", action_labels[3], icon_actions.then_some(ic::EYE), state.game_show_gizmos),
    ].into_iter().map(|(id, label, icon, active)| {
        let color = if active { pk::PINK } else { pk::TEXT };
        if let Some(icon) = icon {
            let button = kit::icon_btn(tree, state, id, icon, 22.0, 13.0, active, color);
            tree.get_mut(button).unwrap().accessible_label = Some(match id {
                "GameMaxOnPlayBtn" => "Maximize On Play", "GameMuteBtn" => "Mute Audio",
                "GameStatsBtn" => "Stats", _ => "Gizmos",
            }.into());
            button
        } else { kit::text_btn(tree, state, id, None, label, false, 22.0, true, active, color) }
    }).collect::<Vec<_>>();
    if lit && let GamePixelStatus::Active(layout) = pixel { state.lighting_game_tooltip.set(Some(layout.reference_resolution)); }
    if let Some((full, short, color)) = pixel_labels {
        let actions_width = actions.iter().map(|&id| tree.get(id).unwrap().style.width.unwrap_or(0.0)).sum::<f32>();
        let available = width - fixed - actions_width - gap;
        let compact_pixel = width < if hidden > 0 { 720.0 } else { 520.0 };
        if let Some(caption) = [(!compact_pixel).then_some(full.as_str()), Some(short.as_str())].into_iter().flatten()
            .find(|caption| kit::measure(caption, 11.0, FontKind::SansSemibold) + 2.0 <= available) {
            let label = kit::text(tree, "GamePixelPerfectStatus", caption, 11.0, color, FontKind::SansSemibold, None);
            tree.add_child(bar, label);
        }
    }
    let sp = kit::spacer(tree, "GameToolbar::sp");
    tree.add_child(bar, sp);
    for button in actions { tree.add_child(bar, button); }
    bar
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

fn scene_tools_stacked(state: &EditorState, w: f32) -> bool { w < if state.scene_is_2d { 850.0 } else { 490.0 } }
fn scene_anim_stacked(state: &EditorState, w: f32) -> bool { state.scene_is_2d && w < 375.0 }

fn build_scene_tools(tree: &mut UiTree, scene: &ExtractedScene, state: &EditorState, w: f32, runtime: me_asset::TileAnimationClock) -> [Option<UiNodeId>; 3] {
    let light_icon_only = w < SCENE_COMPACT_W;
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
        let lighting_width = if !state.scene_is_2d { 0.0 } else if light_icon_only { tool_box + 2.0 } else { 118.0 };
        let right = d2_w + if compact { tool_box } else { shade_w } + 3.0 * tool_box + 36.0 + lighting_width + nav_w + anim_w;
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
            let b = kit::icon_btn(tree, state, id, glyph, tool_box, 14.0, active, if blocked { pk::DIM } else if active { pk::PINK } else { pk::TEXT });
            tree.set_style(b, UiStyle { height: Some(24.0), ..tree.get(b).unwrap().style });
            tree.add_child(left, b);
        }
        let rect_active = state.scene_is_2d && state.rect_tool;
        let rect_color = if !state.scene_is_2d || state.multi_selected() { pk::DIM } else if rect_active { pk::PINK } else { pk::TEXT };
        let rect = kit::icon_btn(tree, state, "GizmoRectBtn", ic::SQUARE_DASHED, tool_box, 14.0, rect_active, rect_color);
        if !state.scene_is_2d { tree.get_mut(rect).unwrap().kind = WidgetKind::Panel; }
        tree.set_style(rect, UiStyle { height: Some(24.0), ..tree.get(rect).unwrap().style });
        tree.add_child(left, rect);
        let s1 = kit::vsep(tree, "SceneTools::s1", 16.0);
        tree.add_child(left, s1);
        let pb = if compact { kit::icon_btn(tree, state, "HandlePivotBtn", ic::LOCATE_FIXED, tool_box, 13.0, false, pk::TEXT) } else { kit::text_btn(tree, state, "HandlePivotBtn", Some(ic::LOCATE_FIXED), pivot_lbl, false, 24.0, false, false, pk::TEXT) };
        tree.add_child(left, pb);
        let local = state.handle_space == HandleSpace::Local && !batch_2d;
        let space_color = if batch_2d { pk::DIM } else if local { pk::PINK } else { pk::TEXT };
        let sb = if compact { kit::icon_btn(tree, state, "HandleSpaceBtn", ic::GLOBE, tool_box, 13.0, local, space_color) } else { kit::text_btn(tree, state, "HandleSpaceBtn", Some(ic::GLOBE), space_lbl, false, 24.0, false, local, space_color) };
        tree.add_child(left, sb);
        let s2 = kit::vsep(tree, "SceneTools::s2", 16.0);
        tree.add_child(left, s2);
        let mag = kit::icon_btn(tree, state, "SnapToggleBtn", ic::MAGNET, tool_box, 14.0, state.snap_enabled, if state.snap_enabled { pk::PINK } else { pk::TEXT });
        tree.set_style(mag, UiStyle { height: Some(24.0), ..tree.get(mag).unwrap().style });
        tree.add_child(left, mag);
        let step = kit::text_btn(tree, state, "SnapStepBtn", None, &snap_lbl, false, 24.0, false, false, if state.snap_enabled { pk::HI } else { pk::MUTED });
        tree.add_child(left, step);
        tree.get_mut(step).unwrap().accessible_label = Some(format!("Grid step {snap_lbl} m. Click to cycle presets."));
        let id = crate::state::snap_step::EDIT;
        let edit = if compact { kit::icon_btn(tree, state, id, ic::PENCIL, tool_box, 13.0, false, pk::TEXT) }
            else { kit::text_btn(tree, state, id, Some(ic::PENCIL), "Edit", false, 24.0, false, false, pk::TEXT) };
        tree.set_style(edit, UiStyle { height: Some(24.0), ..tree.get(edit).unwrap().style });
        tree.get_mut(edit).unwrap().accessible_label = Some("Edit grid snap step".into());
        tree.add_child(left, edit);
    }

    let right = float_bar(tree, "SceneViewOverlay", if stack { inset } else { w - right_w - inset }, right_w);
    if stack {
        tree.set_style(right, UiStyle { absolute_pos: Some([inset, 46.0]), ..tree.get(right).unwrap().style });
    }
    let d2 = kit::text_btn(tree, state, "Scene2DBtn", None, "2D", false, 24.0, false, state.scene_is_2d, if state.scene_is_2d { pk::PINK } else { pk::TEXT });
    tree.add_child(right, d2);
    let sh = if compact { kit::icon_btn(tree, state, "ShadingBtn", ic::SUN, tool_box, 14.0, state.open_menu == OpenMenu::Shading, pk::TEXT) } else { kit::text_btn(tree, state, "ShadingBtn", Some(ic::SUN), shade, true, 24.0, false, state.open_menu == OpenMenu::Shading, pk::TEXT) };
    tree.add_child(right, sh);
    let g = kit::icon_btn(tree, state, "ToggleGridBtn", ic::GRID_3X3, tool_box, 14.0, state.show_grid, if state.show_grid { pk::WHITE } else { pk::MUTED });
    tree.set_style(g, UiStyle { height: Some(24.0), ..tree.get(g).unwrap().style });
    tree.add_child(right, g);
    if state.scene_is_2d && !anim_stacked {
        let animation = tile_anim::controls(tree, state, runtime);
        tree.add_child(right, animation);
    }
    let gz_btn = kit::icon_btn(tree, state, "ToggleGizmosBtn", ic::EYE, tool_box, 14.0, state.show_gizmos, if state.show_gizmos { pk::WHITE } else { pk::MUTED });
    tree.set_style(gz_btn, UiStyle { height: Some(24.0), ..tree.get(gz_btn).unwrap().style });
    tree.add_child(right, gz_btn);
    let types = kit::icon_btn(tree, state, "SceneGizmoTypesBtn", ic::CHEVRON_DOWN, 16.0, 12.0,
        state.open_menu == OpenMenu::SceneGizmoTypes, pk::TEXT);
    tree.set_style(types, UiStyle { height: Some(24.0), ..tree.get(types).unwrap().style });
    tree.add_child(right, types);
    if state.scene_is_2d {
        let id = "Btn_SceneToggle2dLighting";
        let enabled = state.scene_lighting_2d;
        let color = if enabled { pk::IC_LIGHT } else { pk::MUTED };
        let button = if light_icon_only { kit::icon_btn(tree, state, id, ic::SUN, tool_box, 14.0, false, color) }
            else { kit::text_btn(tree, state, id, Some(ic::SUN), if enabled { "2D Light: ON" } else { "2D Light: OFF" }, false, 24.0, false, false, color) };
        if enabled { tree.set_style(button, UiStyle { fill_color: [0.231, 0.188, 0.086, 1.0], border_color: pk::IC_LIGHT, border_width: 1.0, ..tree.get(button).unwrap().style }); }
        tree.add_child(right, button);
    }
    let f = kit::icon_btn(tree, state, "InspFocusBtn", ic::CROSSHAIR, tool_box, 14.0, false, if state.selected.is_some() { pk::TEXT } else { pk::DIM });
    tree.set_style(f, UiStyle { height: Some(24.0), ..tree.get(f).unwrap().style });
    tree.add_child(right, f);
    if state.scene_is_2d {
        let active = state.canvas_nav.visualize;
        let color = if active { pk::PINK } else { pk::TEXT };
        let id = crate::canvas_nav_actions::FLOW;
        let nav = if compact { kit::icon_btn(tree, state, id, ic::COMPASS, 22.0, 14.0, active, color) }
            else { kit::text_btn(tree, state, id, Some(ic::COMPASS), "Nav Flow", false, 24.0, false, active, color) };
        tree.add_child(right, nav);
    }
    let animation_bar = anim_stacked.then(|| {
        let band = float_bar(tree, "SceneTileAnimOverlay", 12.0, tile_anim::TOOL_WIDTH + 8.0);
        tree.set_style(band, UiStyle { absolute_pos: Some([12.0, 82.0]), ..tree.get(band).unwrap().style });
        let animation = tile_anim::controls(tree, state, runtime);
        tree.add_child(band, animation);
        band
    });
    [Some(left), Some(right), animation_bar]
}

fn build_orientation_gizmo(tree: &mut UiTree, state: &EditorState, [w, h]: [f32; 2], y: f32) -> UiNodeId {
    let size = 76.0;
    let diagram = h >= y + 134.0;
    let controls_y = if diagram { size } else { 0.0 };
    let height = controls_y + 58.0;
    let gz = tree.spawn(
        "OrientationGizmo",
        WidgetKind::Panel,
        UiStyle {
            width: Some(size),
            height: Some(height),
            overlay: true,
            absolute_pos: Some([(w - size - 14.0).max(0.0), y.min((h - height).max(0.0))]),
            ..Default::default()
        },
    );
    let colors = [pk::AXIS_X, pk::AXIS_Y, pk::AXIS_Z];
    if diagram {
        let (_, cam_rot) = state.scene_camera_pose();
        let inv = cam_rot.inverse();
        let c = size * 0.5;
        let mut axes = std::array::from_fn::<_, 3, _>(|index| {
            let axis = SCENE_AXIS_VIEWS[index];
            (axis, colors[index], inv * axis.back)
        });
        axes.sort_by(|a, b| a.2.z.total_cmp(&b.2.z));
        for (axis, color, d) in axes {
            let (dx, dy) = (d.x * 26.0, -d.y * 26.0);
            let id = format!("{}_Diagram", axis.button);
            let hovered = state.hovered == id;
            for k in 1..=4 {
                let t = k as f32 / 5.0;
                let dot = tree.spawn(
                    format!("{id}::dot{k}"),
                    WidgetKind::Panel,
                    UiStyle { width: Some(3.0), height: Some(3.0), corner_radius: 1.5, fill_color: color, absolute_pos: Some([c + dx * t - 1.5, c + dy * t - 1.5]), hit_test_transparent: true, ..Default::default() },
                );
                tree.add_child(gz, dot);
            }
            let ball = tree.spawn(
                id,
                WidgetKind::Button { label: axis.label.trim_start_matches('+').into(), hovered: false, pressed: false },
                UiStyle {
                    width: Some(17.0),
                    height: Some(17.0),
                    corner_radius: 8.5,
                    fill_color: if hovered { pk::WHITE } else { color },
                    text_color: if hovered { color } else { pk::WHITE },
                    text_align: TextAlign::Center,
                    font: FontKind::SansSemibold,
                    font_size: 10.0,
                    absolute_pos: Some([c + dx - 8.5, c + dy - 8.5]),
                    ..Default::default()
                },
            );
            tree.add_child(gz, ball);
        }
    }

    let current = state.scene_axis_view().map(|axis| axis.button);
    // Fixed targets keep both ends of each axis accessible when viewed end-on.
    for (index, axis) in SCENE_AXIS_VIEWS.into_iter().enumerate() {
        let column = index % 3;
        let active = current == Some(axis.button);
        let hovered = state.hovered == axis.button;
        let color = colors[column];
        let btn = tree.spawn(
            axis.button,
            WidgetKind::Button { label: axis.label.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(24.0),
                height: Some(17.0),
                corner_radius: 3.0,
                fill_color: if hovered { pk::WHITE } else if active { color } else { pk::FLOAT_BG },
                text_color: if active && !hovered { pk::WHITE } else { color },
                text_align: TextAlign::Center,
                font: FontKind::SansSemibold,
                font_size: 10.0,
                absolute_pos: Some([column as f32 * 26.0, controls_y + (index / 3) as f32 * 19.0]),
                ..Default::default()
            },
        );
        tree.add_child(gz, btn);
    }
    let proj_lbl = if state.scene_is_iso { "Iso" } else { "Persp" };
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
            absolute_pos: Some([0.0, controls_y + 40.0]),
            ..Default::default()
        },
    );
    tree.add_child(gz, persp);
    gz
}
