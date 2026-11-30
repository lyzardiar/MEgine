//! Optional Game viewport statistics and Canvas focus readout.

use crate::{game_input::GamePixelStatus, kit, state::EditorState, theme_ext::pk};
use me_render::ExtractedScene;
use me_scene::CanvasRenderMode;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(super) fn build(
    tree: &mut UiTree,
    stage: UiNodeId,
    app: &mut me_app::App,
    state: &EditorState,
    stage_w: f32,
    [gw, gh]: [u32; 2],
    pixel: GamePixelStatus,
) {
    let box_w = (stage_w - 16.0).clamp(80.0, 248.0);
    let panel = tree.spawn(
        "GameStatsOverlay",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(box_w),
            flex_shrink: 0.0,
            gap: if pixel == GamePixelStatus::Disabled { 4.0 } else { 2.0 },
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
    let mut rows = vec![("Game Slot", format!("{gw}×{gh} px · {aspect}"))];
    if let GamePixelStatus::Active(layout) = pixel {
        let [rw, rh] = layout.reference_resolution;
        let [x, y, w, h] = layout.world_rect();
        let [left, right, top, bottom] = layout.crop();
        rows.push(("Pixel Perfect", pixel.label().into()));
        rows.push(("Reference RT", format!("{rw}×{rh} px · {}×", layout.scale)));
        rows.push(("World Rect", format!("({x},{y},{w},{h})")));
        rows.push(("Crop L/R/T/B", format!("{left}/{right}/{top}/{bottom} px")));
    } else {
        match pixel {
            GamePixelStatus::NoCamera => rows.push(("Camera", pixel.label().into())),
            GamePixelStatus::Unavailable(_) => rows.push(("Pixel Perfect", "Unavailable".into())),
            GamePixelStatus::Paused => rows.push(("Pixel Perfect", "Paused".into())),
            _ => {}
        }
    }
    rows.extend([
        ("Graphics", fps),
        if is_2d { ("Canvas", layout.map_or("—".into(), |c| format!("{:.0}×{:.0}  {:.2}×", c.logical_size[0], c.logical_size[1], c.scale_factor))) } else { ("Batches", draws.to_string()) },
        if is_2d { ("2D Sprites", counts(stats.map(|s| s.world), "quads")) } else { ("Point Lights", lights.to_string()) },
        if is_2d { ("UI Overlay", counts(stats.map(|s| s.overlay), "prim")) } else { ("Audio", if state.game_mute_audio { "Muted".into() } else { "Active".into() }) },
    ]);
    if is_2d {
        let count = |mode| frame.roots.iter().filter(|root| root.mode == mode).count();
        let hidden = frame.diagnostics().iter().filter(|d| d.canvas == d.entity).count();
        rows.push(("Canvases", format!("{}/{}/{} · {hidden} hidden", count(CanvasRenderMode::ScreenSpaceOverlay), count(CanvasRenderMode::ScreenSpaceCamera), count(CanvasRenderMode::WorldSpace))));
        if state.is_playing {
            let hit = state.game_input.last_hit.and_then(|entity| app.world.get::<me_scene::SceneName>(entity)).map_or("—", |name| name.0.as_str());
            rows.push(("Last hit", hit.into()));
        }
    }
    let narrow = box_w < 218.0;
    for (i, (k, v)) in rows.iter().enumerate() {
        let r = kit::row(tree, format!("GameStats::r{i}"), 16.0, 4.0, [0.0, 0.0]);
        let kl = kit::text(tree, format!("GameStats::k{i}"), k, 11.0, pk::MUTED, FontKind::Sans, Some(if narrow || (pixel == GamePixelStatus::Disabled && is_2d) { 64.0 } else { 76.0 }));
        let vl = kit::text_grow(tree, format!("GameStats::v{i}"), v, if narrow { 10.0 } else { 11.0 }, pk::HI, FontKind::Mono);
        tree.add_child(r, kl);
        tree.add_child(r, vl);
        tree.add_child(panel, r);
        if *k == "Pixel Perfect" && let GamePixelStatus::Unavailable(reason) = pixel {
            crate::canvas_binding_ui::wrapped_label(tree, panel, "GameStats::PixelReason", reason, pk::WARN, box_w - 20.0);
        }
    }
    let focus = kit::text(tree, "GameStats::focus", &crate::game_nav_bridge::game_focus_label(app), 11.0, pk::HI, FontKind::Mono, Some(box_w - 20.0));
    tree.add_child(panel, focus);
    tree.add_child(stage, panel);
}
