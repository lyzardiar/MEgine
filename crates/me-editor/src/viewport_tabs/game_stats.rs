//! Optional Game viewport statistics and Canvas focus readout.

use std::time::Instant;

use crate::{game_input::GamePixelStatus, gpu_profiler_ui::{self, Frame, Mode}, kit, state::{EditorState, audio}, theme_ext::pk,
    tool_state::frame_debugger_actions::Target};
use me_render::Frame2dStats;
use me_scene::CanvasRenderMode;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const UNAVAILABLE: &str = "Unavailable";
type Row = (&'static str, &'static str, String);

pub(super) fn build(
    tree: &mut UiTree,
    stage: UiNodeId,
    app: &me_app::App,
    state: &EditorState,
    stage_w: f32,
    [gw, gh]: [u32; 2],
    pixel: GamePixelStatus,
    hidden: usize,
) {
    let stage_h = tree.get(stage).and_then(|node| node.style.height).unwrap_or(f32::INFINITY);
    let box_w = (stage_w - 16.0).clamp(0.0, 276.0);
    if box_w < 76.0 || stage_h < 56.0 { return; }
    let panel = tree.spawn(
        "GameStatsOverlay",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(box_w),
            flex_shrink: 0.0,
            gap: 1.0,
            pad: Some([8.0, 6.0, 8.0, 6.0]),
            corner_radius: 2.0,
            border_width: 1.0,
            shadow_blur: 4.0,
            fill_color: crate::theme_ext::with_alpha(pk::POPOVER, 0.94),
            border_color: pk::FLOAT_BORDER,
            overlay: true,
            absolute_pos: Some([(stage_w - box_w - 10.0).max(8.0), 8.0]),
            ..Default::default()
        },
    );
    let frozen = state.tools.frame_dbg.frozen(2);
    let heading = if frozen { "Statistics · Frozen" } else { "Statistics" };
    let hdr = kit::text(tree, "GameStats::hdr", heading, 11.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(panel, hdr);
    let sep = kit::hline(tree, "GameStats::sep");
    tree.add_child(panel, sep);
    let frame = app.world.get_resource::<crate::compositor::GameFrameStats>().filter(|_| !frozen);
    let stats = frame.and_then(|frame| frame.0);
    let aspect = if state.game_aspect.ratio().is_none() { "Free" } else { state.game_aspect.label() };
    let mut rows = Vec::with_capacity(20);
    rows.push(("slot", "Game Slot", format!("{gw}×{gh} px · {aspect}")));
    if matches!(state.game_aspect, crate::state::GameAspect::Fixed(_)) {
        let size = frame.and_then(|frame| frame.1);
        rows.push(("target", "Last Game target", size.map_or_else(|| UNAVAILABLE.to_owned(), |[w, h]| format!("{w}×{h} px"))));
    }
    push_render_rows(&mut rows, stats);
    let audio = audio::host(app).filter(|host| host.device_status(app).is_some()).map(|host| host.bus(app, audio::Bus::Master));
    rows.push(("audio", "Scene audio", audio_value(audio, state.game_mute_audio)));
    rows.push(("gpu", "Game GPU sample", game_gpu(state, stats.is_some())));
    state.with_frame_status_label(Instant::now(), |label| {
        rows.push(("editor", "Editor redraw", label.unwrap_or(UNAVAILABLE).to_owned()));
    });

    if let GamePixelStatus::Active(layout) = pixel {
        let [rw, rh] = layout.reference_resolution;
        let [x, y, w, h] = layout.world_rect();
        let [left, right, top, bottom] = layout.crop();
        rows.push(("pixel", "Pixel Perfect", pixel.label().into()));
        rows.push(("reference", "Reference RT", format!("{rw}×{rh} px · {}×", layout.scale)));
        rows.push(("worldRect", "World Rect", format!("({x},{y},{w},{h})")));
        rows.push(("crop", "Crop L/R/T/B", format!("{left}/{right}/{top}/{bottom} px")));
    } else {
        match pixel {
            GamePixelStatus::NoCamera => rows.push(("camera", "Camera", pixel.label().into())),
            GamePixelStatus::Unavailable(_) => rows.push(("pixel", "Pixel Perfect", UNAVAILABLE.into())),
            GamePixelStatus::Paused => rows.push(("pixel", "Pixel Perfect", "Paused".into())),
            _ => {}
        }
    }
    let frame = app.world.resource::<me_ui_bridge::CanvasRuntime>().frame();
    if let Some(layout) = frame.roots.first().map(|root| root.layout) {
        rows.push(("layout", "First Canvas", format!("{:.0}×{:.0}  {:.2}×", layout.logical_size[0], layout.logical_size[1], layout.scale_factor)));
    }
    if !frame.roots.is_empty() || !frame.diagnostics().is_empty() {
        let (mut overlay, mut camera, mut world) = (0, 0, 0);
        for root in &frame.roots {
            match root.mode {
                CanvasRenderMode::ScreenSpaceOverlay => overlay += 1,
                CanvasRenderMode::ScreenSpaceCamera => camera += 1,
                CanvasRenderMode::WorldSpace => world += 1,
            }
        }
        rows.push(("roots", "Canvas roots", format!("O{overlay} / C{camera} / W{world} · {hidden} hidden")));
    }
    let m = frame.perf_metrics();
    let total = m.rebuild_count + m.cache_hit_count;
    let hit_rate = if total > 0 { m.cache_hit_count as f32 * 100.0 / total as f32 } else { 0.0 };
    rows.push(("ui_layout", "UI layout", format!("{} µs · {} nodes", m.last_layout_us, m.node_count)));
    rows.push(("ui_cache", "UI cache", format!("{hit_rate:.0}% hit ({} rebuilds)", m.rebuild_count)));
    if state.is_playing {
        let hit = state.game_input.last_hit.and_then(|entity| app.world.get::<me_scene::SceneName>(entity)).map_or("—", |name| name.0.as_str());
        rows.push(("hit", "Last hit", hit.into()));
    }
    let reserve = if matches!(pixel, GamePixelStatus::Unavailable(_)) { 54.0 } else { 0.0 };
    let compact = stage_h < 270.0 || 56.0 + reserve + 18.0 * rows.len() as f32 > stage_h;
    let row_h = if compact { 12.0 } else { 16.0 };
    if compact { compact_rows(&mut rows, stage_h, row_h); }
    let narrow = box_w < 260.0;
    let label_w = if narrow { (box_w * 0.41).min(75.0) } else { 94.0 };
    for (id, key, value) in rows {
        let r = kit::row(tree, format!("GameStats::{id}"), row_h, 4.0, [0.0, 0.0]);
        let kl = kit::text(tree, format!("GameStats::{id}::name"), key, if compact { 9.0 } else { 10.5 }, pk::MUTED, FontKind::Sans, Some(label_w));
        let vl = kit::text_grow(tree, format!("GameStats::{id}::value"), &value, if compact { 9.0 } else if narrow { 10.0 } else { 11.0 }, pk::HI, FontKind::Mono);
        tree.add_child(r, kl);
        tree.add_child(r, vl);
        tree.add_child(panel, r);
        if !compact && id == "pixel" && let GamePixelStatus::Unavailable(reason) = pixel {
            crate::canvas_binding_ui::wrapped_label(tree, panel, "GameStats::PixelReason", reason, pk::WARN, box_w - 20.0);
        }
    }
    let focus = kit::text(tree, "GameStats::focus", &crate::game_nav_bridge::game_focus_label(app), 11.0, pk::HI, FontKind::Mono, Some(box_w - 20.0));
    tree.add_child(panel, focus);
    tree.add_child(stage, panel);
}

// Keep the active camera status and its diagnostic values discoverable in a short Game view.
// Preserve the normal ordering among all other rows; enlarging the view restores them.
fn compact_rows(rows: &mut Vec<Row>, stage_h: f32, row_h: f32) {
    rows.sort_by_key(|(id, _, _)| match *id {
        "slot" => 0,
        "pixel" | "camera" => 1,
        "reference" => 2,
        "worldRect" => 3,
        "crop" => 4,
        _ => 5,
    });
    rows.truncate(((stage_h - 56.0) / (row_h + 2.0)).max(0.0) as usize);
}

fn push_render_rows(rows: &mut Vec<Row>, stats: Option<Frame2dStats>) {
    let geometry = stats.and_then(|stats| stats.geometry);
    let missing_3d = if stats.is_some() { "No 3D pass" } else { UNAVAILABLE };
    let counts = |stats: Option<me_gpu::OrderedQuadStats>| stats.map_or_else(|| UNAVAILABLE.into(), |stats| {
        let unit = if stats.batches == 1 { "draw" } else { "draws" };
        format!("{} {unit} · {} prim", stats.batches, stats.quads)
    });
    rows.push(("mesh", "3D mesh draws", geometry.map_or_else(|| missing_3d.into(), |stats| stats.mesh_draws.to_string())));
    if let Some(g) = geometry {
        let saved = g.saved_mesh_draws();
        let draw = if saved == 1 { "draw" } else { "draws" };
        let shadow = match (g.shadow_instances, g.reused_shadow_views) {
            (n, 0) => format!("{} · {n} {}", g.shadow_draws, if n == 1 { "instance" } else { "instances" }),
            (0, n) => format!("0 · {n} {} reused", if n == 1 { "view" } else { "views" }),
            (n, views) => format!("{} · {n} inst · {views} reused", g.shadow_draws),
        };
        rows.extend([
            ("instances", "3D instances", format!("{} · {saved} {draw} saved", g.mesh_instances)),
            ("triangles", "3D triangles", g.mesh_triangles.to_string()),
            ("shadow", "Shadow draws", shadow),
            ("culled", "Culled", if g.occluded_meshes > 0 {
                format!("{} view ({} occ) · {} shadow", g.culled_meshes, g.occluded_meshes, g.culled_shadow_instances)
            } else {
                format!("{} view · {} shadow", g.culled_meshes, g.culled_shadow_instances)
            }),
        ]);
    }
    rows.extend([
        ("world2d", "2D world", stats.filter(|stats| stats.gpu_particle_indirect).map_or_else(
            || counts(stats.map(|stats| stats.world)),
            |stats| format!("{} draws · {} CPU prim + GPU", stats.world.batches, stats.world.quads),
        )),
        ("canvas", "Canvas draws", counts(stats.map(|stats| stats.overlay))),
        ("lights3d", "3D local lights", geometry.map_or_else(|| missing_3d.into(), |stats| format!("{} uploaded", stats.local_lights_uploaded))),
        ("lights2d", "2D light map", stats.map_or_else(|| UNAVAILABLE.into(), |stats| {
            format!("{} classes", stats.lighting.lightmap_slices)
        })),
    ]);
}

fn audio_value(bus: Option<audio::BusView>, editor_muted: bool) -> String {
    let Some(bus) = bus else { return UNAVAILABLE.into() };
    if editor_muted || bus.muted { format!("{} voices · muted", bus.voices) } else { format!("{} voices", bus.voices) }
}

fn game_gpu(state: &EditorState, rendered: bool) -> String {
    if !rendered { return UNAVAILABLE.into(); }
    let view = &state.tools.gpu_profiler;
    if let Some((no, frame)) = view.frames.iter().rev().find(|(_, frame)| {
        frame.target == Target::Game && matches!(&frame.data, Frame::Ready(ready) if ready.span_ms.is_some())
    }) && let Frame::Ready(data) = &frame.data {
        return format!("{} · #{no}", gpu_profiler_ui::ms(data.span_ms));
    }
    match view.mode {
        Mode::Disabled => "Disabled".into(),
        Mode::Unsupported => "Unsupported".into(),
        _ => UNAVAILABLE.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_profiler_ui::Ready;
    use me_gpu::OrderedQuadStats;
    use me_render::{GeometryFrameStats, Lighting2DStats};

    #[test]
    fn compact_stats_prioritize_pixel_status_and_crop_within_short_view() {
        let mut rows = ["slot", "mesh", "audio", "pixel", "reference", "worldRect", "crop", "hit"]
            .into_iter().map(|id| (id, id, String::new())).collect::<Vec<_>>();
        compact_rows(&mut rows, 135.0, 12.0);
        assert_eq!(rows.iter().map(|(id, _, _)| *id).collect::<Vec<_>>(), ["slot", "pixel", "reference", "worldRect", "crop"]);
        let mut shorter = ["slot", "mesh", "pixel", "crop"].into_iter().map(|id| (id, id, String::new())).collect::<Vec<_>>();
        compact_rows(&mut shorter, 84.0, 12.0);
        assert_eq!(shorter.iter().map(|(id, _, _)| *id).collect::<Vec<_>>(), ["slot", "pixel"]);
    }

    #[test]
    fn game_stats_report_3d_and_2d_in_the_same_frame() {
        let stats = Frame2dStats {
            geometry: Some(GeometryFrameStats {
                mesh_draws: 2, mesh_instances: 5, mesh_triangles: 1524, culled_meshes: 13,
                shadow_draws: 3, shadow_instances: 9, culled_shadow_instances: 17, reused_shadow_views: 0, local_lights_uploaded: 7,
                ..Default::default()
            }),
            world: OrderedQuadStats { batches: 1, quads: 8 },
            overlay: OrderedQuadStats { batches: 3, quads: 11 },
            lighting: Lighting2DStats { lightmap_slices: 2, ..Default::default() },
            ..Default::default()
        };
        let mut rows = Vec::new();
        push_render_rows(&mut rows, Some(stats));
        let values: Vec<_> = rows.iter().map(|(_, _, value)| value.as_str()).collect();
        assert_eq!(values, ["2", "5 · 3 draws saved", "1524", "3 · 9 instances", "13 view · 17 shadow",
            "1 draw · 8 prim", "3 draws · 11 prim", "7 uploaded", "2 classes"]);
        for (draws, count, expected) in [(0, 0, "0 · 2 views reused"), (2, 5, "2 · 5 inst · 2 reused")] {
            let mut cached = stats;
            let g = cached.geometry.as_mut().unwrap();
            g.shadow_draws = draws;
            g.shadow_instances = count;
            g.reused_shadow_views = 2;
            rows.clear();
            push_render_rows(&mut rows, Some(cached));
            assert_eq!(rows.iter().find(|row| row.0 == "shadow").unwrap().2, expected);
        }
        rows.clear();
        push_render_rows(&mut rows, None);
        assert_eq!(rows.len(), 5);
        assert!(rows.iter().all(|(_, _, value)| value == UNAVAILABLE));
        rows.clear();
        push_render_rows(&mut rows, Some(Frame2dStats::default()));
        assert_eq!(rows[0].2, "No 3D pass");
        assert_eq!(rows.len(), 5);
    }

    #[test]
    fn game_stats_fit_the_stage_and_hide_live_geometry_while_frozen() {
        use crate::{compositor::GameFrameStats, tool_state::frame_debugger_actions::Status, workspace::find_rect};
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        state.game_show_stats = true;
        state.game_aspect = crate::state::GameAspect::Fixed([1280, 720]);
        let geometry = GeometryFrameStats { mesh_draws: 612, mesh_instances: 613, mesh_triangles: 123456, ..Default::default() };
        app.world.insert_resource(GameFrameStats(Some(Frame2dStats { geometry: Some(geometry), ..Default::default() }), Some([1280, 720])));
        for (width, height, frozen) in [(640.0, 480.0, false), (260.0, 300.0, false), (190.0, 180.0, false), (640.0, 480.0, true)] {
            state.tools.frame_dbg.status = if frozen { Status::Frozen } else { Status::Disabled };
            let mut tree = UiTree::new();
            let pane = crate::viewport_tabs::build_game_pane(&mut tree, &mut app, &state, width, height);
            tree.set_root(pane);
            tree.compute_layout(width, height);
            let stage = find_rect(&tree, "GameViewportStage").unwrap();
            let panel = find_rect(&tree, "GameStatsOverlay").unwrap();
            assert!(panel.x >= stage.x && panel.x + panel.width <= stage.x + stage.width + 0.1);
            assert!(panel.y >= stage.y && panel.y + panel.height <= stage.y + stage.height + 0.1);
            let text = |name: &str| tree.iter().find_map(|(_, node)| match &node.kind {
                WidgetKind::Label { text, .. } if node.name == name => Some(text.as_str()),
                _ => None,
            });
            assert_eq!(text("GameStats::mesh::value"), Some(if frozen { UNAVAILABLE } else { "612" }));
            if frozen {
                assert_eq!(text("GameStats::hdr"), Some("Statistics · Frozen"));
                assert_eq!(text("GameStats::instances::value"), None);
            } else if height >= 300.0 {
                assert_eq!(text("GameStats::instances::value"), Some("613 · 1 draw saved"));
                assert_eq!(text("GameStats::triangles::value"), Some("123456"));
            }
        }
    }

    #[test]
    fn game_stats_editor_redraw_uses_status_label_availability() {
        use std::time::Duration;
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        state.game_show_stats = true;
        let start = Instant::now();
        let ms = Duration::from_millis;
        let mut last = None;
        state.record_present(&mut last, start, ms(11), ms(0), true);
        state.record_present(&mut last, start + ms(50), ms(11), ms(0), true);

        let readout = |app: &mut me_app::App, state: &EditorState| {
            let mut tree = UiTree::new();
            crate::viewport_tabs::build_game_pane(&mut tree, app, state, 640.0, 480.0);
            tree.iter().find_map(|(_, node)| match &node.kind {
                WidgetKind::Label { text, .. } if node.name == "GameStats::editor::value" => Some(text.clone()),
                _ => None,
            }).unwrap()
        };
        assert_eq!(readout(&mut app, &state), "20 FPS  11.00 ms CPU");
        state.record_primary_present_miss(last, start + ms(1050));
        assert_eq!(readout(&mut app, &state), UNAVAILABLE);
        state.record_present(&mut last, start + ms(1100), ms(11), ms(0), true);
        assert_eq!(readout(&mut app, &state), "0.95 FPS  11.00 ms CPU");
    }

    #[test]
    fn game_stats_gpu_and_audio_show_only_their_recorded_data() {
        let mut state = EditorState::default();
        let ready = |ms| Frame::Ready(Ready { span_ms: Some(ms), ..Default::default() });
        state.tools.gpu_profiler.record(1, Target::Game, ready(2.0));
        state.tools.gpu_profiler.record(2, Target::Scene, ready(40.0));
        assert_eq!(game_gpu(&state, true), "2.000 ms · #1");
        assert_eq!(game_gpu(&state, false), UNAVAILABLE);
        let bus = audio::BusView { voices: 3, ..Default::default() };
        assert_eq!(audio_value(Some(bus), false), "3 voices");
        assert_eq!(audio_value(Some(bus), true), "3 voices · muted");
        assert_eq!(audio_value(None, false), UNAVAILABLE);
    }
}
