//! Unity-aligned `Scene` (`view_id: 0`) and `Game` (`view_id: 2`) dockable viewport panes:
//! - `Scene` View: breadcrumb, floating Q/W/E/R + Pivot/Space + Snap bar, 2D + 7 Shading modes
//!   (including `Shaded Wireframe`) + Grid/Gizmos/Frame toggles, and live 3D Orientation Gizmo
//! - `Game` View: independent `view_id: 2` (can run simultaneously side-by-side with `Scene`!),
//!   Display 1, Aspect Ratio letterbox framing, Maximize on Play, Mute Audio, Stats HUD, Gizmos toggle.

use crate::controls::tile_brush::toolbar as tile_brush;
use crate::kit;
use crate::state::{EditorState, HandlePivot, HandleSpace, OpenMenu};
use crate::theme_ext::pk;
use me_base::Vec3;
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
    tree.add_child(wrap, crumb);
    let brush_h = if tile_brush::visible(state) { tile_brush::HEIGHT } else { 0.0 };
    let tools_h = if scene_tools_stacked(state, w) { 84.0 } else if w < SCENE_COMPACT_W || brush_h > 0.0 { 48.0 } else { 0.0 };
    let available = (h - CRUMB_H - tools_h - brush_h).max(1.0);
    let preview_h = crate::particle_preview::ui::reserved_height(state, w, available);
    let vp_h = (available - preview_h).max(1.0);
    let scene = app.world.resource::<ExtractedScene>();
    if tools_h > 0.0 {
        let rail = tree.spawn("SceneToolRail", WidgetKind::Panel, UiStyle {
            width: Some(w), height: Some(tools_h), flex_shrink: 0.0, fill_color: pk::EDITOR, clip_children: true, ..Default::default()
        });
        build_scene_tools(tree, rail, scene, state, w);
        tree.add_child(wrap, rail);
    }
    if brush_h > 0.0 {
        let row = tile_brush::row(tree, app, state, w);
        tree.add_child(wrap, row);
    }
    let vp = tree.spawn(
        "scene_view",
        WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() },
        UiStyle { width: Some(w), height: Some(vp_h), corner_radius: 0.0, fill_color: pk::CANVAS, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    if state.tools.frame_dbg.frozen(0) {
        crate::tool_state::frame_debugger_panel::frozen_banner(tree, vp, state, w);
        tree.add_child(wrap, vp);
        return wrap;
    }
    crate::physics_2d::draw(tree, vp, app, state, [w, vp_h]);
    crate::rect_tool::draw(tree, vp, app, state, [w, vp_h]);
    if !state.is_playing && state.tile_brush.mode().is_none() { crate::lighting_2d_gizmos::draw(tree, vp, app, state, [w, vp_h]); }
    if tools_h == 0.0 { build_scene_tools(tree, vp, app.world.resource::<ExtractedScene>(), state, w); }
    if !state.scene_is_2d { build_orientation_gizmo(tree, vp, state, w, if tools_h > 0.0 { 10.0 } else { 50.0 }); }
    if state.sprite_drop_hint {
        let outline = tree.spawn("scene_view::sprite_drop", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([0.0, 0.0]), width: Some(w), height: Some(vp_h), overlay: true,
            border_width: 2.0, border_color: pk::PINK, ..Default::default()
        });
        let message = kit::text(tree, "scene_view::sprite_message", "Drop to spawn Sprite", 12.0, pk::PINK, FontKind::SansSemibold, None);
        tree.set_style(message, UiStyle { absolute_pos: Some([12.0, vp_h - 26.0]), overlay: true, ..tree.get(message).unwrap().style });
        tree.add_child(outline, message);
        tree.add_child(vp, outline);
    }
    tree.add_child(wrap, vp);
    crate::particle_preview::ui::build(tree, state, wrap, vp, w, vp_h, preview_h);
    if brush_h > 0.0 { tile_brush::popup(tree, wrap, app, state, w, CRUMB_H + tools_h + brush_h); }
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
    let has_camera = app.world.resource::<ExtractedScene>().active_camera.is_some();
    let has_overlay = !has_camera && app.world.query::<(me_ecs::Entity, &UiCanvas)>().iter(&app.world)
        .any(|(entity, canvas)| canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay && EditorState::is_entity_active(app, entity));
    let content_h = (h - GAME_BAR_H - 1.0).max(1.0);
    let area_h = if has_overlay { (content_h - GAME_OVERLAY_NO_CAM_H).max(1.0) } else { content_h };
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
    let (gw, gh) = match state.game_aspect.ratio() {
        Some(r) => {
            if w / area_h > r {
                ((area_h * r).floor().max(1.0), area_h)
            } else {
                (w, (w / r).floor().max(1.0))
            }
        }
        None => (w, area_h),
    };
    let display = [gw.round() as u32, gh.round() as u32];
    let pixel = app.world.resource::<ExtractedScene>().pixel_perfect_layout(display, crate::game_input::game_viewport_metrics(&app.world).texture_limit);
    let hidden = app.world.resource::<me_ui_bridge::CanvasRuntime>().frame().diagnostics().iter().filter(|d| d.canvas == d.entity).count();
    let lit = app.world.resource::<ExtractedScene>().lighting_2d.active_lights() > 0;
    let bar = build_game_toolbar(tree, state, &pixel, w, hidden, lit);
    tree.add_child(wrap, bar);
    let l = kit::hline(tree, "GameBar::line");
    tree.add_child(wrap, l);
    if has_overlay {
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
        tree.add_child(wrap, stage);
        return wrap;
    }
    if !has_camera && !has_overlay {
        let warning = build_no_camera_card(tree, state, w, area_h);
        tree.add_child(stage, warning);
    }
    if state.game_input.captured {
        let border = tree.spawn("game_view::capture", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([0.0, 0.0]), width: Some(gw), height: Some(gh), overlay: true,
            corner_radius: 0.0, border_width: 1.5, border_color: pk::PINK, ..Default::default()
        });
        tree.add_child(vp, border);
    }
    if state.game_show_stats {
        build_game_stats_overlay(tree, stage, app, state, w, display, pixel);
    }
    tree.add_child(wrap, stage);
    wrap
}

fn camera_recovery_button(tree: &mut UiTree, state: &EditorState, label: &str, height: f32, available_w: f32) -> UiNodeId {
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

fn build_vp_breadcrumb(tree: &mut UiTree, state: &EditorState, width: f32) -> UiNodeId {
    let crumb = kit::row(tree, "SceneBreadcrumb", CRUMB_H, 5.0, [14.0, 8.0]);
    let path = if state.scene_is_2d {
        let label = if width < SCENE_STACKED_W { "● Clip" } else { "● Mask Clip" };
        let color = if state.scene_mask_clip { crate::canvas_ops::rgba(0x3FB950FF) } else { pk::MUTED };
        let clip = kit::text_btn(tree, state, "Btn_SceneToggleMaskClip", None, label, false, 22.0, false, state.scene_mask_clip, color);
        let path = kit::row(tree, "SceneBreadcrumbPath", CRUMB_H, 5.0, [0.0, 0.0]);
        let max_width = (width - tree.get(clip).unwrap().style.width.unwrap_or(88.0) - 27.0).max(0.0);
        tree.set_style(path, UiStyle { width: Some(max_width), clip_children: true, ..tree.get(path).unwrap().style });
        tree.add_child(crumb, path);
        tree.add_child(crumb, clip);
        path
    } else { crumb };
    let segs: Vec<String> = match &state.active_scene_path {
        Some(path) => state.rel_path(path).split('/').map(str::to_owned).collect(),
        None => vec!["assets".into(), "scenes".into(), state.active_scene_name.clone()],
    };
    for (i, s) in segs.iter().enumerate() {
        let last = i + 1 == segs.len();
        if i > 0 {
            let c = kit::icon(tree, format!("SceneBreadcrumb::sep{i}"), ic::CHEVRON_RIGHT, 12.0, pk::MUTED);
            tree.add_child(path, c);
        }
        if last {
            let fi = kit::icon(tree, "SceneBreadcrumb::ic", ic::FLAME, 12.0, pk::PINK);
            tree.add_child(path, fi);
        }
        let dirty = if last && state.scene_dirty { "*" } else { "" };
        let label = if last { format!("{}{dirty}", s.trim_end_matches(".ron")) } else { s.clone() };
        let t = kit::text(tree, format!("SceneBreadcrumb::s{i}"), &label, 12.0, pk::TEXT, FontKind::Sans, None);
        tree.add_child(path, t);
    }
    crumb
}

fn build_game_toolbar(tree: &mut UiTree, state: &EditorState, pixel: &Result<Option<me_render::PixelPerfectLayout>, &'static str>, width: f32, hidden: usize, lit: bool) -> UiNodeId {
    let has_pixel_status = !matches!(pixel, Ok(None));
    let compact = width < if hidden == 0 { 520.0 } else if has_pixel_status { 720.0 } else { 640.0 };
    let narrow = width < 360.0;
    let gap = if narrow { 4.0 } else if hidden > 0 && width < 440.0 { 5.0 } else { 6.0 };
    let bar = kit::row(tree, "GameToolbar", GAME_BAR_H, gap, [8.0, 8.0]);
    if !compact {
        let disp = kit::text(tree, "GameDisplayLbl", "Display 1", 11.5, pk::MUTED, FontKind::Sans, None);
        tree.add_child(bar, disp);
    }
    let aspect = kit::text_btn(
        tree,
        state,
        "GameAspectBtn",
        None,
        if narrow && state.game_aspect.ratio().is_none() { "Free" } else { state.game_aspect.label() },
        true,
        22.0,
        true,
        state.open_menu == OpenMenu::GameAspect,
        pk::HI,
    );
    tree.add_child(bar, aspect);
    if hidden > 0 {
        let caption = if width < 440.0 { format!("⚠ {hidden}") } else if compact { format!("⚠ {hidden} Hidden") } else { format!("⚠ {hidden} Canvas Hidden") };
        let badge = kit::text_btn(tree, state, "GameCanvasDiagBtn", None, &caption, false, 22.0, true, false, pk::WARN);
        tree.add_child(bar, badge);
    }
    let compact_pixel = if hidden > 0 { compact } else { width < 480.0 };
    let badge = match pixel {
        Ok(Some(layout)) => Some((if compact_pixel { format!("{}×", layout.scale) } else { format!("Pixel Perfect {}×", layout.scale) }, pk::IC_CANVAS)),
        Err(_) => Some((if compact_pixel { "PP unavailable".into() } else { "Pixel Perfect unavailable".into() }, pk::WARN)),
        Ok(None) => None,
    };
    if let Some((caption, color)) = badge.filter(|_| hidden == 0 || width >= 380.0) {
        let label = kit::text(tree, "GamePixelPerfectStatus", &caption, 11.0, color, FontKind::SansSemibold, None);
        if lit && let Ok(Some(layout)) = pixel { state.lighting_game_tooltip.set(Some(layout.reference_resolution)); }
        tree.add_child(bar, label);
    }
    let sp = kit::spacer(tree, "GameToolbar::sp");
    tree.add_child(bar, sp);
    let icon_only = width < if hidden > 0 { 260.0 } else { 220.0 };
    for (id, label, icon, active) in [
        ("GameMaxOnPlayBtn", if compact { "Max" } else { "Maximize On Play" }, narrow.then_some(ic::MAXIMIZE_2), state.game_maximize_on_play),
        ("GameMuteBtn", "Mute Audio", compact.then_some(ic::BELL), state.game_mute_audio),
        ("GameStatsBtn", "Stats", icon_only.then_some(ic::ACTIVITY), state.game_show_stats),
        ("GameGizmosBtn", "Gizmos", icon_only.then_some(ic::EYE), state.game_show_gizmos),
    ] {
        if narrow && id == "GameMuteBtn" { continue; }
        let color = if active { pk::PINK } else { pk::TEXT };
        let b = if let Some(icon) = icon { kit::icon_btn(tree, state, id, icon, 22.0, 13.0, active, color) }
            else { kit::text_btn(tree, state, id, None, label, false, 22.0, true, active, color) };
        tree.add_child(bar, b);
    }
    bar
}

fn build_game_stats_overlay(
    tree: &mut UiTree,
    stage: UiNodeId,
    app: &mut me_app::App,
    state: &EditorState,
    stage_w: f32,
    [gw, gh]: [u32; 2],
    pixel: Result<Option<me_render::PixelPerfectLayout>, &'static str>,
) {
    let box_w = (stage_w - 16.0).clamp(80.0, 224.0);
    let panel = tree.spawn(
        "GameStatsOverlay",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(box_w),
            height: Some(if matches!(pixel, Ok(None)) { 176.0 } else { 222.0 }),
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
    let scene = app.world.resource::<ExtractedScene>();
    let (draws, lights, sprites) = if scene.active_camera.is_some() { (scene.draws.len(), scene.point_lights.len(), scene.sprites.len()) } else { (0, 0, 0) };
    let frame = app.world.resource::<me_ui_bridge::CanvasRuntime>().frame();
    let layout = frame.roots.first().map(|root| root.layout);
    let is_2d = state.scene_is_2d || sprites > 0 || layout.is_some();
    let stats = app.world.get_resource::<crate::compositor::GameFrameStats>().and_then(|stats| stats.0);
    let counts = |stats: Option<me_gpu::OrderedQuadStats>, unit| stats.map_or_else(|| "—".into(), |s| {
        let batches = if s.batches == 1 { "batch" } else { "batches" };
        format!("{} {batches} / {} {unit}", s.batches, s.quads)
    });
    let aspect = if state.game_aspect.ratio().is_none() { "Free" } else { state.game_aspect.label() };
    let mut rows = vec![
        ("Graphics", fps),
        ("Screen", format!("{gw}×{gh} · {aspect}")),
        if is_2d { ("Canvas", layout.map_or("—".into(), |c| format!("{:.0}×{:.0}  {:.2}×", c.logical_size[0], c.logical_size[1], c.scale_factor))) } else { ("Batches", draws.to_string()) },
        if is_2d { ("2D Sprites", counts(stats.map(|s| s.world), "quads")) } else { ("Point Lights", lights.to_string()) },
        if is_2d { ("UI Overlay", counts(stats.map(|s| s.overlay), "prim")) } else { ("Audio", if state.game_mute_audio { "Muted".into() } else { "Active".into() }) },
    ];
    match pixel {
        Ok(Some(layout)) => {
            let [rx, ry] = layout.reference_resolution;
            let [x, y] = layout.offset;
            let [w, h] = layout.world_size;
            let crop = if x < 0 || y < 0 { " · Cropped" } else { "" };
            rows.push(("Reference", format!("{rx}×{ry} · {}×{crop}", layout.scale)));
            rows.push(("World Rect", format!("{x},{y} · {w}×{h}")));
        }
        Err(reason) => { rows.push(("Pixel Perfect", "Unavailable".into())); rows.push(("Reason", reason.into())); }
        Ok(None) => {}
    }
    if is_2d {
        let count = |mode| frame.roots.iter().filter(|root| root.mode == mode).count();
        let hidden = frame.diagnostics().iter().filter(|d| d.canvas == d.entity).count();
        rows.push(("Canvases", format!("{}/{}/{} · {hidden} hidden", count(CanvasRenderMode::ScreenSpaceOverlay), count(CanvasRenderMode::ScreenSpaceCamera), count(CanvasRenderMode::WorldSpace))));
        if state.is_playing {
            let hit = state.game_input.last_hit.and_then(|entity| app.world.get::<me_scene::SceneName>(entity)).map_or("—", |name| name.0.as_str());
            rows.push(("Last hit", hit.into()));
        }
    }
    for (i, (k, v)) in rows.iter().enumerate() {
        let r = kit::row(tree, format!("GameStats::r{i}"), 18.0, 6.0, [0.0, 0.0]);
        let kl = kit::text(tree, format!("GameStats::k{i}"), k, 11.0, pk::MUTED, FontKind::Sans, Some(if is_2d { 62.0 } else { 78.0 }));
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

fn scene_tools_stacked(state: &EditorState, w: f32) -> bool { w < if state.scene_is_2d { 455.0 } else { SCENE_STACKED_W } }

fn build_scene_tools(tree: &mut UiTree, parent: UiNodeId, scene: &ExtractedScene, state: &EditorState, w: f32) {
    let light_icon_only = w < SCENE_COMPACT_W;
    let compact = light_icon_only || state.scene_is_2d && w < 686.0;
    let tool_box = if compact { 22.0 } else { 26.0 };
    let pivot_lbl = match state.handle_pivot { HandlePivot::Pivot => "Pivot", HandlePivot::Center => "Center" };
    let space_lbl = match state.handle_space { HandleSpace::Global => "Global", HandleSpace::Local => "Local" };
    let snap_lbl = format!("{:.2}", state.snap_increment).trim_end_matches('0').trim_end_matches('.').to_owned();
    let pivot_w = 18.0 + kit::measure(pivot_lbl, 12.0, FontKind::Sans) + 21.0;
    let space_w = 18.0 + kit::measure(space_lbl, 12.0, FontKind::Sans) + 21.0;
    let snap_w = 18.0 + kit::measure(&snap_lbl, 12.0, FontKind::Sans);
    let left_w = 6.0 * tool_box + if compact { 44.0 } else { pivot_w + space_w } + snap_w + 30.0;
    let left = float_bar(tree, "SceneToolsOverlay", 12.0, left_w);
    for (id, glyph, mode) in [
        ("GizmoViewBtn", ic::MOUSE_POINTER_2, GizmoMode::View),
        ("GizmoMoveBtn", ic::MOVE, GizmoMode::Translate),
        ("GizmoRotBtn", ic::ROTATE_3D, GizmoMode::Rotate),
        ("GizmoScaleBtn", ic::SCALING, GizmoMode::Scale),
    ] {
        let active = state.gizmo_mode == mode && !state.rect_tool && state.tile_brush.mode().is_none();
        let b = kit::icon_btn(tree, state, id, glyph, tool_box, 14.0, active, if active { pk::PINK } else { pk::TEXT });
        tree.set_style(b, UiStyle { height: Some(24.0), ..tree.get(b).unwrap().style });
        tree.add_child(left, b);
    }
    let rect = kit::icon_btn(tree, state, "GizmoRectBtn", ic::SQUARE_DASHED, tool_box, 14.0, state.rect_tool, if state.rect_tool { pk::PINK } else { pk::TEXT });
    tree.set_style(rect, UiStyle { height: Some(24.0), ..tree.get(rect).unwrap().style });
    tree.add_child(left, rect);
    let s1 = kit::vsep(tree, "SceneTools::s1", 16.0);
    tree.add_child(left, s1);
    let pb = if compact { kit::icon_btn(tree, state, "HandlePivotBtn", ic::LOCATE_FIXED, tool_box, 13.0, false, pk::TEXT) } else { kit::text_btn(tree, state, "HandlePivotBtn", Some(ic::LOCATE_FIXED), pivot_lbl, false, 24.0, false, false, pk::TEXT) };
    tree.add_child(left, pb);
    let local = state.handle_space == HandleSpace::Local;
    let space_color = if local { pk::PINK } else { pk::TEXT };
    let sb = if compact { kit::icon_btn(tree, state, "HandleSpaceBtn", ic::GLOBE, tool_box, 13.0, local, space_color) } else { kit::text_btn(tree, state, "HandleSpaceBtn", Some(ic::GLOBE), space_lbl, false, 24.0, false, local, space_color) };
    tree.add_child(left, sb);
    let s2 = kit::vsep(tree, "SceneTools::s2", 16.0);
    tree.add_child(left, s2);
    let mag = kit::icon_btn(tree, state, "SnapToggleBtn", ic::MAGNET, tool_box, 14.0, state.snap_enabled, if state.snap_enabled { pk::PINK } else { pk::TEXT });
    tree.set_style(mag, UiStyle { height: Some(24.0), ..tree.get(mag).unwrap().style });
    tree.add_child(left, mag);
    let step = kit::text_btn(tree, state, "SnapStepBtn", None, &snap_lbl, false, 24.0, false, false, if state.snap_enabled { pk::HI } else { pk::MUTED });
    tree.add_child(left, step);
    tree.add_child(parent, left);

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
    let lighting_width = if !state.scene_is_2d { 0.0 } else if light_icon_only { tool_box + 2.0 } else { 118.0 };
    let right_w = d2_w + if compact { tool_box } else { shade_w } + 3.0 * tool_box + 18.0 + lighting_width;
    let stack = scene_tools_stacked(state, w);
    let right = float_bar(tree, "SceneViewOverlay", if stack { 12.0 } else { w - right_w - 12.0 }, right_w);
    if stack {
        tree.set_style(right, UiStyle { absolute_pos: Some([12.0, 46.0]), ..tree.get(right).unwrap().style });
    }
    let d2 = kit::text_btn(tree, state, "Scene2DBtn", None, "2D", false, 24.0, false, state.scene_is_2d, if state.scene_is_2d { pk::PINK } else { pk::TEXT });
    tree.add_child(right, d2);
    let sh = if compact { kit::icon_btn(tree, state, "ShadingBtn", ic::SUN, tool_box, 14.0, state.open_menu == OpenMenu::Shading, pk::TEXT) } else { kit::text_btn(tree, state, "ShadingBtn", Some(ic::SUN), shade, true, 24.0, false, state.open_menu == OpenMenu::Shading, pk::TEXT) };
    tree.add_child(right, sh);
    let g = kit::icon_btn(tree, state, "ToggleGridBtn", ic::GRID_3X3, tool_box, 14.0, state.show_grid, if state.show_grid { pk::WHITE } else { pk::MUTED });
    tree.set_style(g, UiStyle { height: Some(24.0), ..tree.get(g).unwrap().style });
    tree.add_child(right, g);
    let gz_btn = kit::icon_btn(tree, state, "ToggleGizmosBtn", ic::EYE, tool_box, 14.0, state.show_gizmos, if state.show_gizmos { pk::WHITE } else { pk::MUTED });
    tree.set_style(gz_btn, UiStyle { height: Some(24.0), ..tree.get(gz_btn).unwrap().style });
    tree.add_child(right, gz_btn);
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
    tree.add_child(parent, right);
}

fn build_orientation_gizmo(tree: &mut UiTree, vp: UiNodeId, state: &EditorState, w: f32, y: f32) {
    let size = 76.0f32;
    let gz = tree.spawn(
        "OrientationGizmo",
        WidgetKind::Panel,
        UiStyle { width: Some(size), height: Some(size + 18.0), overlay: true, absolute_pos: Some([(w - size - 14.0).max(8.0), y]), ..Default::default() },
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
                UiStyle { width: Some(3.0), height: Some(3.0), corner_radius: 1.5, fill_color: *color, absolute_pos: Some([c + dx * t - 1.5, c + dy * t - 1.5]), ..Default::default() },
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
