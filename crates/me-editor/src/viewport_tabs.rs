//! Unity-aligned `Scene` (`view_id: 0`) and `Game` (`view_id: 2`) dockable viewport panes:
//! - `Scene` View: breadcrumb, floating Q/W/E/R + Pivot/Space + Snap bar, 2D + 7 Shading modes
//!   (including `Shaded Wireframe`) + Grid/Gizmos/Frame toggles, and live 3D Orientation Gizmo
//! - `Game` View: independent `view_id: 2` (can run simultaneously side-by-side with `Scene`!),
//!   Display 1, Aspect Ratio letterbox framing, Maximize on Play, Mute Audio, Stats HUD, Gizmos toggle.

mod game_stats;
mod game_toolbar;
pub(crate) mod game_zoom;
mod scene_overlays;
#[cfg(test)]
mod toolbar_tests;
pub(crate) mod canvas_warnings;
pub(crate) mod scene_path;
mod overdraw_legend;

pub(crate) use game_toolbar::build_game_toolbar;
use scene_overlays::{build_orientation_gizmo, build_scene_tools, scene_anim_stacked, scene_tools_stacked};

use crate::controls::tile_brush::toolbar as tile_brush;
use crate::game_input::{GamePixelStatus, game_pixel_status_for_slot};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use crate::tile_anim_scene_preview as tile_anim;
use me_render::{DebugViewMode, ExtractedScene};
use me_scene::{CanvasRenderMode, UiCanvas};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const CRUMB_H: f32 = 24.0;
const GAME_BAR_H: f32 = 26.0;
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
    let show_crumb = state.scene_document.prefab_document.is_some() || state.scene_is_2d;
    let crumb_height = if show_crumb {
        let crumb = build_vp_breadcrumb(tree, state, w);
        let h = tree.get(crumb).unwrap().style.height.unwrap_or(CRUMB_H);
        tree.add_child(wrap, crumb);
        h
    } else {
        0.0
    };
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
            width: Some(w), height: Some(tools_h + brush_h), flex_shrink: 0.0, fill_color: pk::SUB_BAR,
            align_items: Some(Align::Center), justify: Some(Align::Center), clip_children: true, ..Default::default()
        });
        let label = kit::text(tree, "SceneToolsPaused", "Scene tools paused", 12.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(rail, label);
        tree.add_child(wrap, rail);
    } else if tools_h > 0.0 {
        let rail = tree.spawn("SceneToolRail", WidgetKind::Panel, UiStyle {
            width: Some(w), height: Some(tools_h), flex_shrink: 0.0, fill_color: pk::SUB_BAR, clip_children: true, ..Default::default()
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
    let orientation = (!state.scene_is_2d).then(|| build_orientation_gizmo(tree, state, [w, vp_h], if tools_h > 0.0 { 8.0 } else { 42.0 }));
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
    let zoomed = game_zoom::apply_zoom(game_content_size([w, area_h], state.game_aspect.ratio()), state.game_zoom);
    let clamped = zoomed[0] > w || zoomed[1] > area_h;
    let [gw, gh] = [zoomed[0].min(w.max(0.0)), zoomed[1].min(area_h.max(0.0))];
    let [gw, gh] = if matches!(state.game_aspect, crate::state::GameAspect::Fixed(_)) && w >= 1.0 && area_h >= 1.0 {
        [gw.max(1.0), gh.max(1.0)]
    } else { [gw, gh] };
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
    if clamped {
        tree.get_mut(vp).unwrap().accessible_label = Some(format!("Game view ({} clamped to fit)", game_zoom::label(state.game_zoom)));
    }
    tree.add_child(stage, vp);
    if state.tools.frame_dbg.frozen(2) {
        crate::tool_state::frame_debugger_panel::frozen_banner(tree, vp, state, gw);
        if state.game_show_stats { game_stats::build(tree, stage, app, state, w, display, pixel, hidden); }
        tree.add_child(wrap, stage);
        return wrap;
    }
    if !has_camera && !has_overlay {
        let warning = build_no_camera_card(tree, state, w, area_h);
        tree.add_child(stage, warning);
    }
    crate::game_input::safe_area::draw_game_guides(tree, vp, app, slot);
    if state.game_captured() {
        let border = tree.spawn("game_view::capture", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([0.0, 0.0]), width: Some(gw), height: Some(gh), overlay: true,
            corner_radius: 0.0, border_width: 1.5, border_color: pk::PINK, ..Default::default()
        });
        tree.add_child(vp, border);
    }
    if state.game_show_stats {
        game_stats::build(tree, stage, app, state, w, display, pixel, hidden);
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
        corner_radius: 0.0, fill_color: pk::POPOVER, clip_children: true, flex_shrink: 0.0, ..Default::default()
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
        corner_radius: 3.0, fill_color: pk::POPOVER, border_width: 1.0, border_color: pk::FLOAT_BORDER, clip_children: true,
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
    let crumb_bg = if state.scene_document.prefab_document.is_some() { pk::TITLE_PLAY } else { pk::SUB_BAR };
    let crumb = kit::row(tree, "SceneBreadcrumb", CRUMB_H, 5.0, [14.0, 8.0]);
    tree.get_mut(crumb).unwrap().style.fill_color = crumb_bg;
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
    if state.scene_document.prefab_document.is_some() {
        let back = kit::text_btn(tree, state, "BackToHostSceneBtn", Some(ic::ARROW_LEFT),
            "Back to Scene", false, 22.0, true, false, pk::PREFAB_BLUE);
        let occupied = tree.get(back).unwrap().style.width.unwrap() + 5.0;
        if state.scene_is_2d && space < occupied {
            let group = tree.spawn("PrefabBreadcrumbRows", WidgetKind::Panel, UiStyle {
                direction: FlexDir::Column, height: Some(CRUMB_H * 2.0), flex_shrink: 0.0, ..Default::default()
            });
            let navigation = kit::row(tree, "PrefabNavigation", CRUMB_H, 5.0, [14.0, 8.0]);
            tree.get_mut(navigation).unwrap().style.fill_color = crumb_bg;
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
