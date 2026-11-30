use super::*;
use crate::tool_state::frame_debugger_actions::{AttachmentInfo, Report, Target, Timing};
use serde::Serialize;
use std::ops::Range;

#[derive(Serialize)]
pub(super) struct EventOrder {
    passes: Vec<(usize, String, Option<String>, Range<usize>)>,
    events: Vec<(usize, String, String)>,
}

pub(super) fn canvas(editor: &mut Editor, out: &Path) -> Result<EventOrder> {
    editor.load(CANVAS)?;
    workspace_checks::preflight(editor, &out.join("ui"))?;
    let live = editor.live_game()?;
    live.save(out.join("canvas_live.png"))?;
    editor.click_child("Btn_FdEmptyCapture::Label", "Btn_FdEmptyCapture")?;
    editor.frozen()?;
    let (order, world, ui, passes, events) = {
        let report = report(editor)?;
        let order = accept_report(editor, report, &out.join("canvas_report.ron"))?;
        require(report.culled == 0 && report.submits.len() == 1 && report.passes.iter().map(|p| p.label.as_str())
            .eq(["clear_2d_target", "world_sprites_2d", "canvas_overlay_2d"]), "unexpected Canvas pass or submit order")?;
        let clear = pass(report, "clear_2d_target")?;
        let world = pass(report, "world_sprites_2d")?;
        let ui = pass(report, "canvas_overlay_2d")?;
        require(clear == (0..1) && report.events[0].kind.starts_with("ClearPass"), "Canvas step 0 must be the actual clear")?;
        require_draws(report, world.clone(), "world_sprite_batch")?;
        require_draws(report, ui.clone(), "canvas_quad_batch")?;
        (order, world, ui, report.passes.len(), report.events.len())
    };
    let clear = editor.replay(0, Attachment::Color, &out.join("canvas_clear.png"))?;
    let clear_color = image::Rgba([20, 26, 38, 255]);
    require(clear.pixels().all(|p| *p == clear_color), format!("Canvas clear did not produce a uniform sRGB {clear_color:?}; first={:?}", clear.get_pixel(0, 0)))?;
    let sprites = editor.replay(world.end - 1, Attachment::Color, &out.join("canvas_world_last.png"))?;
    let first = editor.replay(ui.start, Attachment::Color, &out.join("canvas_first.png"))?;
    let last = editor.replay(ui.end - 1, Attachment::Color, &out.join("canvas_last.png"))?;
    let [w, h] = [sprites.width(), sprites.height()];
    let sample_world = |dx: f32, dy: f32| ((w as f32 * 0.5 + dx * h as f32 / 720.0) as u32, (h as f32 * 0.5 + dy * h as f32 / 720.0) as u32);
    let (hero_x, hero_y) = sample_world(0.0, 0.0);
    let (badge_x, badge_y) = sample_world(39.0, 47.0);
    let [r, g, b, _] = sprites.get_pixel(hero_x, hero_y).0;
    require(g > r && b > r && b > 140, format!("missing cyan world sprite at ({hero_x}, {hero_y}): [{r}, {g}, {b}]"))?;
    let [r, g, b, _] = sprites.get_pixel(badge_x, badge_y).0;
    require(r > 160 && r > g && g > b, format!("missing gold world badge at ({badge_x}, {badge_y}): [{r}, {g}, {b}]"))?;
    let hud = canvas_sample(editor, "TopLeft_HeaderCard", [0.19, 0.29])?;
    let button = canvas_sample(editor, "BottomCenter_SwapBtn", [0.20, 0.50])?;
    for [x, y] in [hud, button] {
        require(*sprites.get_pixel(x, y) == clear_color && sprites.get_pixel(x, y) != last.get_pixel(x, y),
            format!("Canvas overlay at ({x}, {y}) must appear only after the world pass"))?;
    }
    let (first_changed, _) = pixel_delta(&sprites, &first)?;
    let (remaining_changed, _) = pixel_delta(&first, &last)?;
    require(first_changed > 0 && (ui.len() == 1 || remaining_changed > 0), "Canvas first or later draws did not change the output")?;
    let (_, final_delta) = pixel_delta(&live, &last)?;
    require(final_delta == 0, format!("Canvas final replay differs from live output by {final_delta}"))?;
    println!("Canvas passes={passes} events={events} world_last={} canvas_first={} canvas_last={} first_changed={first_changed} remaining_changed={remaining_changed} final_max_delta={final_delta}",
        world.end - 1, ui.start, ui.end - 1);
    Ok(order)
}

fn canvas_sample(editor: &mut Editor, name: &str, f: [f32; 2]) -> Result<[u32; 2]> {
    let slot = editor.slot("game_view")?;
    let (_, view) = crate::game_input::sync_game_view(&mut editor.app, &editor.state, slot);
    let world = &mut editor.app.world;
    let entity = world.query::<(me_ecs::Entity, &me_scene::SceneName)>().iter(world)
        .find_map(|(e, n)| (n.0 == name).then_some(e)).ok_or_else(|| format!("missing Canvas fixture node {name}"))?;
    let mut canvas = me_ui_bridge::CanvasRuntime::default();
    let frame = canvas.layout_frame(world, view);
    let rect = frame.node(entity).ok_or_else(|| format!("missing Canvas layout node {name}"))?.target_rect;
    let sample = [(rect.x + rect.width * f[0]) as u32, (rect.y + rect.height * f[1]) as u32];
    require(sample.into_iter().zip(view.viewport.target_size).all(|(x, end)| x < end), format!("Canvas sample outside target for {name}"))?;
    Ok(sample)
}

pub(super) fn pbr(editor: &mut Editor, out: &Path) -> Result<EventOrder> {
    editor.load(PBR)?;
    require(editor.state.tools.frame_dbg.status == Status::Disabled, "loading PBR did not invalidate the Canvas session")?;
    let live = editor.live_game()?;
    live.save(out.join("pbr_live.png"))?;
    editor.click("Btn_FdToggleEnable")?;
    editor.frozen()?;
    let (order, shadow, forward, last, passes, events, transparent) = {
        let report = report(editor)?;
        let order = accept_report(editor, report, &out.join("pbr_report.ron"))?;
        let mut nodes: Vec<_> = report.passes.iter().filter_map(|pass| pass.graph.as_deref()).collect();
        nodes.dedup();
        require(nodes == ["shadow_csm", "forward_pbr", "ssao_half", "ssao_blur", "bloom_5mip_kawase", "tonemap_agx", "resolve_cas_fxaa"], "unexpected PBR graph order")?;
        require(report.passes.iter().filter(|p| p.graph.as_deref() == Some("bloom_5mip_kawase")).map(|p| p.label.as_str())
            .eq(["bloom_prefilter", "bloom_down1", "bloom_down2", "bloom_down3", "bloom_down4", "bloom_up3", "bloom_up2", "bloom_up1", "bloom_up0"]),
            "unexpected PBR Bloom pass order")?;
        let shadow = pass(report, "shadow_csm_pass")?;
        let forward = pass(report, "forward_pbr_pass")?;
        let resolve = pass(report, "resolve_cas_fxaa_pass")?;
        require(resolve.end == report.events.len(), "PBR Game resolve must be the last event")?;
        let geometry = &report.events[forward.clone()];
        let opaque = geometry.iter().take_while(|e| e.stage == "pbr_opaque").count();
        let transparent = geometry.len() - opaque;
        require(opaque > 0 && transparent > 0 && geometry[opaque..].iter().all(|e| e.stage == "pbr_transparent")
            && geometry.iter().all(|e| e.kind.starts_with("DrawIndexed")), "Forward must encode actual opaque draws followed by actual transparent draws")?;
        (order, shadow.end - 1, forward, resolve.end - 1, report.passes.len(), report.events.len(), transparent)
    };
    let depth = editor.replay(shadow, Attachment::Depth, &out.join("pbr_shadow_depth.png"))?;
    let depth_min = depth.pixels().map(|p| p[0]).min();
    let depth_max = depth.pixels().map(|p| p[0]).max();
    require(depth_min < depth_max && depth.pixels().all(|p| p[0] == p[1] && p[1] == p[2]), "main shadow must contain nonuniform grayscale depth")?;
    let first = editor.replay(forward.start, Attachment::Color, &out.join("pbr_forward_first.png"))?;
    let full = editor.replay(forward.end - 1, Attachment::Color, &out.join("pbr_forward_last.png"))?;
    let (mesh_changed, _) = pixel_delta(&first, &full)?;
    let background = *first.get_pixel(0, 0);
    require(mesh_changed > 0 && first.pixels().any(|p| p != &background), "Forward first mesh must be visible before later draws")?;
    let opaque_end = forward.end - transparent - 1;
    let opaque = editor.replay(opaque_end, Attachment::Color, &out.join("pbr_forward_opaque_last.png"))?;
    let (transparent_changed, _) = pixel_delta(&opaque, &full)?;
    require(transparent_changed > 0, "PBR transparent draws did not affect Forward color")?;
    let last_image = editor.replay(last, Attachment::Color, &out.join("pbr_last.png"))?;
    let (_, final_delta) = pixel_delta(&live, &last_image)?;
    require(final_delta == 0, format!("PBR final replay differs from live output by {final_delta}"))?;
    println!("PBR passes={passes} events={events} shadow={shadow} forward={}..{} transparent={transparent} transparent_changed={transparent_changed} mesh_changed={mesh_changed} final_max_delta={final_delta}",
        forward.start, forward.end - 1);
    Ok(order)
}

fn report(editor: &Editor) -> Result<&Report> {
    editor.state.tools.frame_dbg.report().ok_or_else(|| "missing frozen capture report".into())
}

fn pass(report: &Report, label: &str) -> Result<Range<usize>> {
    report.passes.iter().find(|p| p.label == label && !p.range.is_empty()).map(|p| p.range.clone())
        .ok_or_else(|| format!("capture lacks nonempty {label}").into())
}

fn require_draws(report: &Report, range: Range<usize>, stage: &str) -> Result {
    require(report.events[range].iter().all(|e| e.kind.starts_with("Draw") && e.stage == stage), format!("unexpected {stage} draw metadata"))
}

fn accept_report(editor: &Editor, report: &Report, path: &Path) -> Result<EventOrder> {
    let mut next = 0;
    let mut submit = 0;
    for (index, pass) in report.passes.iter().enumerate() {
        require(pass.range.start == next && pass.range.end >= next && pass.range.end <= report.events.len() && pass.submit >= submit && pass.submit < report.submits.len(),
            format!("invalid event range or submit index for {}", pass.label))?;
        require(report.events[pass.range.clone()].iter().all(|e| e.pass == index && e.cpu_us.is_finite() && e.cpu_us >= 0.0),
            format!("invalid event ownership or CPU time for {}", pass.label))?;
        submit = pass.submit;
        next = pass.range.end;
    }
    require(next == report.events.len() && report.cpu_us.is_finite() && report.cpu_us > 0.0, "missing event coverage or measured CPU encoding time")?;
    require(editor.state.tools.frame_dbg.target == Target::Game
        && report.submits.iter().all(|label| label != "me-editor-ui-composite" && label != "me-render-overlay-enc"),
        "capture must contain only the target Game viewport")?;
    let caps = &editor.gpu.caps;
    let measured = |ms: f64| ms.is_finite() && ms >= 0.0;
    let device_timestamps = editor.gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY);
    require(caps.supports_timestamp_query == device_timestamps, "timestamp capability differs from enabled device feature")?;
    let timing_ok = match report.timing {
        Timing::Hardware { period_ns, total_ms } => caps.supports_timestamp_query && period_ns.is_finite() && period_ns > 0.0
            && total_ms.is_some_and(measured) && report.passes.iter().take(128).all(|p| p.gpu_ms.is_some_and(measured))
            && report.passes.iter().skip(128).all(|p| p.gpu_ms.is_none()),
        Timing::Unsupported => !caps.supports_timestamp_query && !caps.timestamp_query_disabled_by_config && report.passes.iter().all(|p| p.gpu_ms.is_none()),
        Timing::Disabled => caps.timestamp_query_disabled_by_config && report.passes.iter().all(|p| p.gpu_ms.is_none()),
    };
    require(timing_ok, "GPU timing report is inconsistent with real adapter/flag state")?;
    write_ron(path, &ReportFile::from_editor(report))?;
    Ok(EventOrder {
        passes: report.passes.iter().map(|p| (p.submit, p.label.clone(), p.graph.clone(), p.range.clone())).collect(),
        events: report.events.iter().enumerate().map(|(i, e)| (i, e.kind.clone(), e.stage.clone())).collect(),
    })
}

#[derive(Serialize)]
struct ReportFile<'a> {
    schema_version: u32,
    target_viewport: &'static str,
    target_size: [u32; 2],
    adapter_name: &'a str,
    backend: &'a str,
    bindless_slots_per_page: u32,
    culled_graph_passes: usize,
    gpu_timing_mode: TimingFile,
    total_gpu_time_ms: Option<f64>,
    total_cpu_encode_us: f64,
    submits: &'a [String],
    passes: Vec<PassFile<'a>>,
    events: Vec<EventFile<'a>>,
}

#[derive(Serialize)]
enum TimingFile { Hardware { timestamp_period_ns: f32 }, Unsupported { reason: UnsupportedReason } }

#[derive(Serialize)]
enum UnsupportedReason { AdapterFeatureMissing, DisabledByFlag }

#[derive(Serialize)]
struct PassFile<'a> {
    pass_index: usize,
    submit_index: usize,
    pass_label: &'a str,
    graph_node: Option<&'a str>,
    event_range: (usize, usize),
    color_target: Option<AttachmentFile<'a>>,
    depth_target: Option<AttachmentFile<'a>>,
    gpu_time_ms: Option<f64>,
    reads: &'a [String],
    writes: &'a [String],
}

#[derive(Serialize)]
struct AttachmentFile<'a> {
    name: &'a str,
    size: [u32; 2],
    format: String,
}

impl<'a> From<&'a AttachmentInfo> for AttachmentFile<'a> {
    fn from(info: &'a AttachmentInfo) -> Self {
        Self { name: &info.name, size: info.size, format: format!("{:?}", info.format) }
    }
}

#[derive(Serialize)]
struct EventFile<'a> {
    event_id: usize,
    pass_index: usize,
    submit_index: usize,
    kind: &'a str,
    stage_tag: &'a str,
    pipeline_label: &'a str,
    cpu_encode_us: f64,
    source: &'a [String],
    pipeline_state: &'a [String],
    bindings: &'a [String],
}

impl<'a> ReportFile<'a> {
    fn from_editor(report: &'a Report) -> Self {
        let (gpu_timing_mode, total_gpu_time_ms) = match report.timing {
            Timing::Hardware { period_ns, total_ms } => (TimingFile::Hardware { timestamp_period_ns: period_ns }, total_ms),
            Timing::Unsupported => (TimingFile::Unsupported { reason: UnsupportedReason::AdapterFeatureMissing }, None),
            Timing::Disabled => (TimingFile::Unsupported { reason: UnsupportedReason::DisabledByFlag }, None),
        };
        Self { schema_version: 1, target_viewport: "GameView", target_size: report.target_size, adapter_name: &report.adapter,
            backend: &report.backend, bindless_slots_per_page: report.slots_per_page, culled_graph_passes: report.culled,
            gpu_timing_mode, total_gpu_time_ms, total_cpu_encode_us: report.cpu_us, submits: &report.submits,
            passes: report.passes.iter().enumerate().map(|(i, p)| PassFile { pass_index: i, submit_index: p.submit, pass_label: &p.label,
                graph_node: p.graph.as_deref(), event_range: (p.range.start, p.range.end), gpu_time_ms: p.gpu_ms,
                color_target: p.attachments[0].as_ref().map(Into::into), depth_target: p.attachments[1].as_ref().map(Into::into),
                reads: &p.reads, writes: &p.writes }).collect(),
            events: report.events.iter().enumerate().map(|(i, e)| EventFile { event_id: i, pass_index: e.pass,
                submit_index: report.passes[e.pass].submit, kind: &e.kind, stage_tag: &e.stage, pipeline_label: &e.pipeline,
                cpu_encode_us: e.cpu_us, source: &e.source, pipeline_state: &e.pipeline_state, bindings: &e.bindings }).collect(),
        }
    }
}
