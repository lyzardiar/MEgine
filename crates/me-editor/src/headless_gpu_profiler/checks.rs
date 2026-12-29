use super::*;
use crate::{state::FocusPanel, tool_state::frame_debugger_actions::{Status, Target}};
use me_render::gpu_profiler::{FrameGpuState, GpuNotSampled, GpuPassTiming, GpuProfilerCounters,
    LiveGpuTimingMode, ProfilerFrameSample as GpuFrame, TargetViewport};
use me_render::frame_debugger::TimestampUnavailable;

fn ticks(editor: &mut Probe, count: u32) -> Result {
    for _ in 0..count {
        let before = editor.profiler().counters().io;
        editor.frame()?;
        let after = editor.profiler().counters().io;
        require(after.polls - before.polls <= 1 && after.waits == before.waits, "live sampler polled twice or waited in a host tick")?;
    }
    Ok(())
}

pub(super) fn setup(editor: &mut Probe, scene: &str, with_debugger: bool) -> Result {
    editor.load(scene)?;
    editor.workspace(FULL, 280.0, with_debugger);
    editor.state.frame_timing.profiler_recording = true;
    editor.state.tools.prof_selected_frame_no = None;
    editor.state.tools.gpu_profiler.requested = Target::Game;
    if crate::workspace::find_rect(&editor.tree(), "ProfPopupBackdrop").is_some() {
        editor.key(KeyCode::Escape, ModifiersState::empty());
    }
    editor.click("ProfClearBtn")?;
    Ok(())
}

fn labels(frame: &GpuFrame) -> Vec<&str> { frame.passes.iter().map(|pass| pass.label.as_str()).collect() }

fn newest(profiler: &LiveGpuProfiler) -> Result<&GpuFrame> {
    profiler.latest_completed_frame().and_then(|frame| profiler.frame(frame)).ok_or_else(|| "missing ready GPU frame".into())
}

pub(super) fn evidence(profiler: &LiveGpuProfiler) -> Value {
    let counts = profiler.counters();
    let io = counts.io;
    let mode = profiler.timing_mode().map(|mode| format!("{mode:?}"));
    let frames: Vec<_> = profiler.frames().map(|row| {
        let totals = match row.gpu_state {
            FrameGpuState::Ready(report) => json!({
                "gpu_frame_span_ms": report.gpu_frame_span_ms, "gpu_pass_sum_ms": report.gpu_pass_sum_ms,
                "gpu_envelope_span_ms": report.gpu_envelope_span_ms, "gpu_bubble_ms": report.gpu_bubble_ms,
                "truncated_passes": report.truncated_passes, "timestamp_period_ns": report.timestamp_period_ns
            }),
            _ => Value::Null,
        };
        let passes: Vec<_> = row.passes.iter().map(|pass| {
            let raw_ticks = match pass.timing {
                GpuPassTiming::Measured { start_tick, end_tick, .. } => Some([start_tick, end_tick]),
                _ => None,
            };
            json!({"index": pass.pass_index, "label": pass.label.as_str(), "submit": pass.submit_label,
                "category": format!("{:?}", pass.category), "gpu_ms": pass.gpu_ms(), "timing": format!("{:?}", pass.timing), "raw_ticks": raw_ticks})
        }).collect();
        json!({"frame_no": row.identity.frame_no, "epoch": row.identity.session_epoch, "device_generation": row.identity.device_generation,
            "target": format!("{:?}", row.identity.target), "state": format!("{:?}", row.gpu_state),
            "totals": totals, "passes": passes, "culled_graph_passes": row.culled_passes,
            "culled_graph_nodes": row.culled_nodes.iter().map(|node| node.as_str()).collect::<Vec<_>>()})
    }).collect();
    json!({"mode": mode, "epoch": profiler.epoch(), "latest_completed_frame": profiler.latest_completed_frame(),
        "completed": counts.completed_gpu_frames, "late": counts.late_discarded_frames, "slot_exhausted": counts.dropped_slot_exhausted_frames,
        "aborted": counts.aborted_readback_frames, "anomalous": counts.anomalous_counter_frames, "truncated": counts.truncated_pass_frames,
        "allocated": profiler.has_gpu_pool(), "queries": io.query_writes_encoded, "resolves": io.resolves_encoded, "copies": io.copies_encoded,
        "maps": io.maps_requested, "polls": io.polls, "waits": io.waits, "query_sets_created": io.query_sets_created,
        "buffers_created": io.buffers_created, "frames": frames})
}

pub(super) fn lighting(editor: &mut Probe, output: &Path) -> Result<Value> {
    setup(editor, LIGHTING, false)?;
    let before = editor.profiler().counters();
    ticks(editor, 180)?;
    editor.click("ProfRecordBtn")?;
    ticks(editor, 3)?;
    let profiler = editor.profiler();
    let editor_frames = &editor.state.tools.gpu_profiler;
    let ready = profiler.frames().filter_map(|frame| match frame.gpu_state {
        FrameGpuState::Ready(report) => Some((frame, report)),
        _ => None,
    }).collect::<Vec<_>>();
    let cpu_frames = &editor.state.tools.prof_frames;
    let detail = evidence(profiler);
    let anomalous = profiler.counters().anomalous_counter_frames - before.anomalous_counter_frames;
    let mut timestamps = std::collections::HashSet::new();
    let checks = ready.iter().map(|(frame, report)| {
        let passes = labels(frame);
        let frame_no = frame.identity.frame_no;
        let ticks = frame.passes.iter().filter_map(|pass| match pass.timing {
            GpuPassTiming::Measured { start_tick, end_tick, .. } => Some((start_tick, end_tick)),
            _ => None,
        }).collect::<Vec<_>>();
        json!({"frame_no": frame_no, "unique_ticks": timestamps.insert(ticks), "target_game": frame.identity.target == TargetViewport::Game,
            "same_frame_cpu": cpu_frames.iter().any(|cpu| cpu.frame_no == frame_no),
            "lightmap": passes.iter().any(|pass| pass.starts_with("lightmap_")),
            "world_sprites_2d": passes.contains(&"world_sprites_2d"),
            "canvas_overlay_2d": passes.contains(&"canvas_overlay_2d"),
            "positive_span": report.gpu_frame_span_ms.is_some_and(|ms| ms.is_finite() && ms > 0.0)})
    }).collect::<Vec<_>>();
    let projected_drops = profiler.frames().filter_map(|frame| {
        let no = frame.identity.frame_no;
        match editor_frames.frame(no) {
            Some(crate::gpu_profiler_ui::Frame::Dropped(reason)) => Some(json!({"frame_no": no, "reason": reason})),
            _ => None,
        }
    }).collect::<Vec<_>>();
    let count = editor_frames.frames.values().filter(|frame| matches!(frame.data, crate::gpu_profiler_ui::Frame::Ready(_))).count();
    fs::write(output.join("gp-01-frames.json"), serde_json::to_vec_pretty(&json!({
        "expected_frames": 180, "editor_ready": count, "shared_ready": profiler.counters().completed_gpu_frames,
        "cpu_frames": cpu_frames.iter().map(|row| row.frame_no).collect::<Vec<_>>(),
        "editor_dropped": projected_drops, "anomalous_frames_in_check": anomalous, "assertions": checks, "report": detail,
    }))?)?;
    require(editor_frames.frames.len() == 180 && cpu_frames.len() == 180, "GP-01 must retain all 180 sampled frames and CPU rows")?;
    require(profiler.frames().count() == cpu_frames.len() && profiler.frames().all(|row| {
        let id = row.identity;
        id.session_epoch == profiler.epoch() && Some(id.device_generation) == editor_frames.device_generation
            && cpu_frames.iter().any(|cpu| cpu.frame_no == id.frame_no) && editor_frames.frame(id.frame_no).is_some()
    }), "GP-01 raw frame identity differs from the current CPU, Editor, epoch or device window; gp-01-frames.json")?;
    require(count == ready.len() && ready.iter().all(|(row, _)| matches!(editor_frames.frame(row.identity.frame_no), Some(crate::gpu_profiler_ui::Frame::Ready(_)))),
        "GP-01 raw and Editor Ready sets differ; gp-01-frames.json")?;
    require(anomalous == 0, format!("GP-01 rejected {anomalous} anomalous timestamp samples; gp-01-frames.json"))?;
    require(ready.len() >= 176, format!("GP-01 only {} of 180 GPU frames completed", ready.len()))?;
    for frame in &checks {
        for (field, description) in [("target_game", "target is not Game"), ("same_frame_cpu", "CPU row missing"),
            ("lightmap", "lightmap_* missing"), ("world_sprites_2d", "world_sprites_2d missing"),
            ("canvas_overlay_2d", "canvas_overlay_2d missing"), ("positive_span", "GPU span is absent or non-positive"),
            ("unique_ticks", "entire timestamp payload repeats another frame")] {
            require(frame[field] == true, format!("GP-01 frame {}: {description}; gp-01-frames.json", frame["frame_no"]))?;
        }
    }
    Ok(json!({"editor_ready": count, "editor_dropped": projected_drops, "frames_evidence": "gp-01-frames.json"}))
}

fn pbr_workload(editor: &mut Probe) -> Result<Value> {
    use crate::scene_ops::EnvironmentHdr;

    let EnvironmentHdr::Legacy { asset_root, environment } = &editor.state.scene_environment_hdr else {
        return Err("GP-02 missing the authored environment HDR".into());
    };
    let expected_root = editor.state.project_root.join("assets/pbr-showcase");
    require(asset_root == &expected_root && environment.texture == "Assets/Textures/royal_esplanade_2k.hdr",
        format!("GP-02 unexpected HDR source: {} / {}", asset_root.display(), environment.texture))?;
    if let Some(entry) = editor.state.console_logs.iter().rev().find(|entry| entry.message.starts_with("Legacy environment HDR failed")) {
        return Err(format!("GP-02 {}", entry.message).into());
    }
    let hdr_texture = environment.texture.clone();
    let slot = UiRect { x: 0.0, y: 0.0, width: GAME[0] as f32, height: GAME[1] as f32 };
    let (scene, _, _) = editor.compositor.prepare_game_capture(&mut editor.app, &mut editor.state, slot)
        .ok_or("GP-02 missing the prepared Game viewport")?;
    require(scene.active_camera.is_some() && scene.camera.clear_flags == me_render::CameraClearFlags::Skybox
        && scene.env.background_enabled && scene.env.ibl_intensity > 0.0, "GP-02 Game did not use the authored camera and HDR lighting")?;

    let world = &editor.app.world;
    let sun = scene.dir_light.ok_or("GP-02 missing the main light")?;
    let sun_name = sun.source.and_then(|entity| world.get::<me_scene::SceneName>(entity)).map(|name| name.0.as_str());
    require(sun_name == Some("Gallery Key Sun") && sun.intensity > 0.0 && sun.cast_shadows,
        format!("GP-02 expected the Gallery Key Sun with shadows, got {sun_name:?}"))?;

    let renderer = &editor.compositor.scene_renderer;
    let meshes: std::collections::HashSet<_> = scene.draws.iter().filter_map(|draw| {
        renderer.mesh_metadata(draw.mesh_id).filter(|mesh| !mesh.is_builtin && mesh.triangle_count > 0).map(|mesh| mesh.mesh_id)
    }).collect();
    let textured_draws = scene.draws.iter().filter(|draw| world.get::<me_render::MeshRenderer>(draw.entity)
        .is_some_and(|mesh| mesh.albedo_tex > 0 && mesh.normal_tex > 0 && mesh.orm_tex > 0)).count();
    require(scene.draws.len() >= 35 && meshes.len() >= 16 && textured_draws >= 12,
        format!("GP-02 incomplete PBR Gallery: {} draws, {} imported meshes, {textured_draws} textured draws", scene.draws.len(), meshes.len()))?;
    Ok(json!({"scene": PBR, "extracted_draws": scene.draws.len(), "imported_meshes": meshes.len(), "textured_draws": textured_draws,
        "main_light": sun_name, "sun_intensity": sun.intensity, "hdr_texture": hdr_texture, "ibl_intensity": scene.env.ibl_intensity}))
}

pub(super) fn pbr(editor: &mut Probe) -> Result<Value> {
    setup(editor, PBR, false)?;
    // Isolate Game so a different Scene camera cannot replace the sun atlas between ticks.
    if let DockNode::Split { first, .. } = &mut editor.state.dock.main {
        **first = DockNode::Tabs { tabs: vec![DockTab::new("game_view", "Game", true)], active: 0 };
    }
    let workload = pbr_workload(editor)?;
    let geometry = |editor: &Probe| editor.app.world.resource::<crate::compositor::GameFrameStats>().0
        .and_then(|stats| stats.geometry).ok_or("GP-02 missing Game geometry");
    let mut variants = Vec::new();
    for (enabled, fog, frames) in [(true, false, 60), (false, false, 60), (false, true, 8)] {
        editor.click("ProfClearBtn")?;
        editor.compositor.scene_renderer.release_frame_targets();
        editor.pbr_effects = Some((enabled, fog, true));
        ticks(editor, 1)?;
        let first = geometry(editor)?;
        require(first.mesh_instances > 0 && first.mesh_triangles > 0, "GP-02 did not submit PBR Gallery geometry")?;
        require(first.shadow_draws > 0 && first.reused_shadow_views == 0, "GP-02 cold shadow targets were not drawn")?;
        editor.pbr_effects = Some((enabled, fog, false));
        ticks(editor, 1)?;
        let moved = geometry(editor)?;
        require(moved.shadow_draws > 0, "GP-02 changing sun direction did not redraw shadows")?;
        ticks(editor, frames - 2)?;
        let cached = geometry(editor)?;
        require(cached.shadow_draws == 0 && cached.reused_shadow_views > 0, "GP-02 static Game did not reuse shadow views")?;
        editor.click("ProfRecordBtn")?;
        ticks(editor, 3)?;
        let frame = newest(editor.profiler())?;
        let passes = labels(frame);
        require(editor.profiler().frames().any(|row| row.passes.iter().any(|pass| pass.label.as_str().starts_with("shadow_"))),
            "GP-02 missing shadow timestamps for cold or changed light")?;
        require(!passes.iter().any(|pass| pass.starts_with("shadow_")), "GP-02 reused views reported an encoded shadow pass")?;
        for (label, prefix) in [("forward", "forward_pbr"), ("bloom", "bloom_"),
            ("tonemap", "tonemap_"), ("resolve", "resolve_")] {
            require(passes.iter().any(|pass| pass.starts_with(prefix)), format!("GP-02 missing {label} Pass: {passes:?}"))?;
        }
        require(passes.iter().any(|pass| pass.starts_with("ssao_")) == enabled,
            format!("GP-02 SSAO encoded Passes disagree with enabled={enabled}: {passes:?}"))?;
        require(editor.profiler().frames().all(|row| enabled || row.passes.iter().all(|pass| !pass.label.as_str().starts_with("ssao_"))),
            "GP-02 disabled SSAO had an encoded Pass or timestamp query")?;
        let culled_ssao: Vec<_> = frame.culled_nodes.iter().map(|node| node.as_str()).filter(|name| name.starts_with("ssao_")).collect();
        require(enabled || culled_ssao == ["ssao_half", "ssao_blur"],
            format!("GP-02 disabled SSAO nodes were not both culled: {culled_ssao:?}"))?;
        require(passes.contains(&"depth_coverage_pass") == fog, "GP-02 depth coverage is required only for the fog-only variant")?;
        let state = if enabled { "encoded" } else { "culled" };
        variants.push(json!({"ssao": enabled, "fog": fog, "ssao_graph_state": state, "culled_ssao_nodes": culled_ssao,
            "cold_shadow_draws": first.shadow_draws, "moved_shadow_draws": moved.shadow_draws,
            "reused_shadow_views": cached.reused_shadow_views, "mesh_instances": first.mesh_instances, "mesh_triangles": first.mesh_triangles,
            "report": evidence(editor.profiler())}));
        editor.click("ProfCurrentBtn")?;
    }
    Ok(json!({"variants": variants, "workload": workload}))
}

pub(super) fn isolation(editor: &mut Probe) -> Result<Value> {
    setup(editor, LIGHTING, false)?;
    let mut cases = Vec::new();
    for host in [FULL, COMPACT] {
        editor.workspace(host, if host == COMPACT { 180.0 } else { 280.0 }, false);
        editor.click("ProfClearBtn")?;
        ticks(editor, 16)?;
        let frame = newest(editor.profiler())?;
        let passes = labels(frame);
        require(frame.identity.target == TargetViewport::Game && passes.iter().all(|p| !p.contains("me-editor-ui-composite")),
            format!("GP-03 host compositor work reached the {host:?} game frame"))?;
        cases.push(json!({"host": host, "game_size": GAME, "passes": passes,
            "frame_no": frame.identity.frame_no, "epoch": frame.identity.session_epoch}));
    }
    require(cases[0]["passes"] == cases[1]["passes"], "GP-03 resizing the Editor changed the Game Pass sequence")?;
    let original_epoch = editor.profiler().epoch();
    let original_frame = newest(editor.profiler())?.identity.frame_no;
    if let DockNode::Split { first, .. } = &mut editor.state.dock.main {
        **first = DockNode::Tabs { tabs: vec![DockTab::new("scene_view", "Scene", true)], active: 0 };
    }
    ticks(editor, 8)?;
    let fallback_epoch = editor.profiler().epoch();
    require(fallback_epoch == original_epoch && editor.state.tools.gpu_profiler.fallback
        && editor.state.tools.gpu_profiler.requested == Target::Game && newest(editor.profiler())?.identity.target == TargetViewport::Scene,
        "GP-03 hidden Game did not continue recording the Scene fallback")?;
    editor.workspace(FULL, 280.0, false);
    ticks(editor, 8)?;
    let before = editor.profiler().epoch();
    require(before == fallback_epoch && !editor.state.tools.gpu_profiler.fallback && newest(editor.profiler())?.identity.target == TargetViewport::Game,
        "GP-03 visible Game did not resume recording the Game target")?;
    choose(editor, Target::Scene)?;
    ticks(editor, 12)?;
    let profiler = editor.profiler();
    require(profiler.epoch() == before
        && profiler.frame(original_frame).is_some_and(|row| row.identity.target == TargetViewport::Game)
        && editor.state.tools.gpu_profiler.frame_target(original_frame) == Some(Target::Game)
        && editor.state.tools.prof_frames.iter().any(|frame| frame.frame_no == original_frame),
        "GP-03 target switch lost the previously captured CPU or Game GPU frame")?;
    require(newest(profiler)?.identity.target == TargetViewport::Scene, "GP-03 Scene did not resume")?;
    Ok(json!({"cases": cases, "fallback_epoch": fallback_epoch, "resumed_game_epoch": before, "scene_epoch": profiler.epoch()}))
}

fn choose(editor: &mut Probe, target: Target) -> Result {
    editor.click("ProfTargetViewportBtn")?;
    editor.click(if target == Target::Game { "ProfTargetVp_Game" } else { "ProfTargetVp_Scene" })
}

pub(super) fn pause_and_freeze(editor: &mut Probe) -> Result<Value> {
    setup(editor, LIGHTING, false)?;
    ticks(editor, 20)?;
    let ready = newest(editor.profiler())?.identity.frame_no;
    let before = editor.profiler().counters().io;
    editor.click("ProfRecordBtn")?;
    ticks(editor, 20)?;
    let paused = editor.profiler().counters().io;
    require(paused.query_writes_encoded == before.query_writes_encoded && paused.resolves_encoded == before.resolves_encoded
        && paused.maps_requested == before.maps_requested && paused.polls - before.polls <= 3 && editor.profiler().in_flight_count() == 0,
        "GP-04 Pause encoded work or exceeded its three-tick drain")?;
    editor.click(&format!("ProfGpuBar_{ready}"))?;
    require(editor.state.tools.prof_selected_frame_no == Some(ready) && editor.state.focus_panel == FocusPanel::Profiler,
        "GP-04 selected GPU column did not freeze its CPU/GPU frame")?;
    let expected = editor.state.tools.prof_frames.iter().filter(|sample| sample.frame_no < ready).last().ok_or("no previous CPU frame")?.frame_no;
    editor.click("ProfPrevFrameBtn")?;
    require(editor.state.tools.prof_selected_frame_no == Some(expected), "GP-04 Previous did not select its exact frame")?;
    editor.click("ProfNextFrameBtn")?;
    require(editor.state.tools.prof_selected_frame_no == Some(ready), "GP-04 Next did not restore its exact frame")?;
    ticks(editor, 4)?;
    require(editor.profiler().counters().io.query_writes_encoded == paused.query_writes_encoded, "GP-04 frozen view wrote new timestamps")?;
    editor.click("ProfCurrentBtn")?;
    ticks(editor, 8)?;
    require(editor.state.tools.prof_selected_frame_no.is_none() && editor.profiler().counters().io.query_writes_encoded > paused.query_writes_encoded,
        "GP-04 Current did not resume recording")?;
    let old_epoch = editor.profiler().epoch();
    editor.click("ProfClearBtn")?;
    ticks(editor, 8)?;
    let new_epoch = editor.profiler().epoch();
    require(new_epoch > old_epoch && editor.profiler().frames().all(|row| row.identity.session_epoch == new_epoch),
        "GP-04 Clear did not isolate the new epoch")?;
    Ok(json!({"frozen_frame": ready, "previous_frame": expected, "paused_polls": paused.polls - before.polls,
        "clear_epoch": [old_epoch, new_epoch], "report": evidence(editor.profiler())}))
}

pub(super) fn debugger(editor: &mut Probe) -> Result<Value> {
    setup(editor, LIGHTING, true)?;
    ticks(editor, 12)?;
    let before = editor.profiler().counters().io.query_writes_encoded;
    editor.state.tools.frame_dbg.target = Target::Game;
    editor.state.arm_frame_debugger();
    ticks(editor, 1)?;
    require(editor.profiler().counters().io.query_writes_encoded == before && editor.state.tools.frame_dbg.status == Status::Frozen,
        "GP-04 Frame Debugger capture double-wrote live timestamps or failed to freeze")?;
    let capture = editor.profiler().frames().next_back().ok_or("capture has no live history row")?;
    require(capture.gpu_state == FrameGpuState::NotSampled(GpuNotSampled::FrameDebuggerCapture) && capture.passes.is_empty(),
        "GP-04 missing NotSampled placeholder for debugger-owned frame")?;
    let capture_no = capture.identity.frame_no;
    let fd = &editor.state.tools.frame_dbg;
    let old_report = ron::to_string(fd.session.as_ref().and_then(|session| session.shared_report()).ok_or("missing frozen debugger report")?)?;
    let old_preview = crate::headless_frame_debugger::read_preview(&editor.gpu, fd.preview.as_ref().ok_or("missing frozen debugger preview")?)?;
    ticks(editor, 3)?;
    require(editor.profiler().frames().next_back().is_some_and(|frame| frame.identity.frame_no == capture_no)
        && editor.profiler().counters().io.query_writes_encoded == before, "GP-04 frozen replay entered the live stream")?;
    choose(editor, Target::Scene)?;
    ticks(editor, 12)?;
    require(newest(editor.profiler())?.identity.target == TargetViewport::Scene, "GP-04 uncaptured target did not keep sampling")?;
    let fd = &editor.state.tools.frame_dbg;
    let report = ron::to_string(fd.session.as_ref().and_then(|session| session.shared_report()).ok_or("Scene live profiling evicted the frozen report")?)?;
    let preview = crate::headless_frame_debugger::read_preview(&editor.gpu, fd.preview.as_ref().ok_or("Scene live profiling evicted the preview")?)?;
    require(report == old_report && preview == old_preview, "GP-04 alternating profiler work changed the frozen report or RGBA preview")?;
    editor.state.close_frame_debugger(None);
    choose(editor, Target::Game)?;
    ticks(editor, 12)?;
    require(newest(editor.profiler())?.identity.target == TargetViewport::Game, "GP-04 next available Game frames did not resume")?;
    Ok(json!({"capture_frame": capture_no, "capture_live_query_writes": 0, "frozen_report_equal": true,
        "frozen_preview_equal": true, "resumed_frame": newest(editor.profiler())?.identity.frame_no}))
}

pub(super) fn unavailable(editor: &mut Probe, disabled: bool) -> Result<Value> {
    setup(editor, LIGHTING, false)?;
    ticks(editor, 12)?;
    let reason = if disabled { TimestampUnavailable::DisabledByFlag } else { TimestampUnavailable::AdapterFeatureMissing };
    let banner = if disabled { "ProfDisabledBanner" } else { "ProfUnsupportedBanner" };
    let profiler = editor.profiler();
    require(profiler.timing_mode() == Some(LiveGpuTimingMode::Unsupported { reason }) && !profiler.has_gpu_pool()
        && profiler.counters() == GpuProfilerCounters::default() && profiler.window_stats(None).p50.is_none()
        && !editor.gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY),
        "GPU-UE-08 unavailable mode allocated a ring, reported a GPU time or performed profiler IO")?;
    editor.click("ProfDetailTab_Gpu")?;
    let tree = editor.tree();
    rect(&tree, banner)?;
    require(label_contains(&tree, "N/A") && label_contains(&tree, "0 KiB"), "GPU-UE-08 unavailable banner lost its explicit N/A and zero pool text")?;
    rect(&tree, "ProfCpuChartPlot")?;
    editor.click("ProfDetailTab_Cpu")?;
    let frame = editor.state.tools.prof_frames.iter().rev().nth(1).ok_or("CPU history has no previous frame")?.frame_no;
    editor.click("ProfPrevFrameBtn")?;
    require(editor.state.tools.prof_selected_frame_no == Some(frame), "GPU-UE-08 CPU freeze did not work")?;
    rect(&editor.tree(), "ProfilerCallTree")?;
    Ok(json!({"reason": format!("{reason:?}"), "device": device_report(&editor.gpu),
        "cpu_history": editor.state.tools.prof_frames.len(), "frozen_cpu_frame": frame,
        "gpu_frame_span_ms": Value::Null, "report": evidence(editor.profiler())}))
}

pub(super) fn compact(editor: &mut Probe) -> Result<Value> {
    setup(editor, LIGHTING, false)?;
    editor.workspace(COMPACT, 180.0, false);
    ticks(editor, 20)?;
    let ready = newest(editor.profiler())?.identity.frame_no;
    editor.click(&format!("ProfGpuBar_{ready}"))?;
    let tree = editor.tree();
    let panel = rect(&tree, "ProfilerBody")?;
    require((panel.height - 180.0).abs() <= 1.0, format!("GP-08 logical Profiler height is {}", panel.height))?;
    let cpu = rect(&tree, "ProfCpuChartPlot")?;
    let gpu = rect(&tree, "ProfGpuChartPlot")?;
    let header = rect(&tree, "ProfGpuColHdr")?;
    let bottom = panel.y + panel.height + 0.5;
    let mut rows = tree.iter().filter_map(|(_, node)| {
        (node.name.starts_with("ProfGpuPassRow_") && !node.name.contains("::") && node.computed_rect.height > 0.0)
            .then_some(node.computed_rect)
    }).filter(|row| row.y >= header.y + header.height - 0.5 && row.y + row.height <= bottom).collect::<Vec<_>>();
    rows.sort_by(|a, b| a.y.total_cmp(&b.y));
    require(cpu.y + cpu.height <= gpu.y + 0.5 && gpu.y + gpu.height <= header.y + 0.5 && rows.len() >= 2
        && rows[0].y + rows[0].height <= rows[1].y + 0.5, "GP-08 dual plots, header and two data rows do not fit")?;
    for id in ["ProfRecordBtn", "ProfTargetViewportBtn", "ProfMod_Gpu", "ProfGpuSort_Ms"] {
        let hit = hit_rect(&tree, id)?;
        require(hit.x >= panel.x - 0.5 && hit.x + hit.width <= panel.x + panel.width + 0.5
            && hit.y >= panel.y - 0.5 && hit.y + hit.height <= bottom, format!("GP-08 {id} is outside the panel"))?;
    }
    editor.key(KeyCode::ArrowLeft, ModifiersState::empty());
    require(editor.state.tools.prof_selected_frame_no.is_some_and(|frame| frame < ready), "GP-08 Left did not step the frozen cursor")?;
    editor.key(KeyCode::ArrowRight, ModifiersState::empty());
    require(editor.state.tools.prof_selected_frame_no == Some(ready), "GP-08 Right did not restore the frozen cursor")?;
    editor.key(KeyCode::KeyC, ModifiersState::empty());
    rect(&editor.tree(), "ProfilerCallTree")?;
    editor.key(KeyCode::KeyG, ModifiersState::empty());
    rect(&editor.tree(), "ProfGpuColHdr")?;
    editor.click("ProfTargetViewportBtn")?;
    editor.key(KeyCode::Escape, ModifiersState::empty());
    let tree = editor.tree();
    require(crate::workspace::find_rect(&tree, "ProfTargetVp_Game").is_none()
        && editor.state.focus_panel == FocusPanel::Profiler, "GP-08 Esc did not close the popup and return focus")?;
    editor.key(KeyCode::Home, ModifiersState::empty());
    require(editor.state.tools.prof_selected_frame_no.is_none() && editor.state.frame_timing.profiler_recording, "GP-08 Home did not restore live follow")?;
    Ok(json!({"host": COMPACT, "panel_height": panel.height, "visible_pass_rows": rows.len(), "frame_no": ready,
        "centre_hits": 4, "keyboard": ["Left", "Right", "C", "G", "Esc", "Home"]}))
}
