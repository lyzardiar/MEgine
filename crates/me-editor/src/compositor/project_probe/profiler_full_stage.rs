//! Hardware-timestamp Profiler coverage through the editor's offscreen redraw.
//! Set ME_PROFILER_PROBE_SCENE to sun-temple or bistro for the optional ORCA workloads.
use super::{Frame, Probe, RENDER_STEPS, SIZE};
use crate::{
    controls_ctx::{find_named_rect, hover_name, region_at},
    gpu_profiler_ui::{Frame as GpuFrame, Mode},
    profiler_cpu::Scope,
    theme_ext::OpenMenu,
    tool_state::{CpuStage, MAX_PROFILER_FRAMES, ProfilerViewMode, frame_debugger_actions::Target},
};
use me_ui::UiTree;
use serde_json::{Value, json};
use std::{env, fs, path::Path, time::{Duration, Instant}};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};

const PHASE_FRAMES: usize = 48;
const CPU_PLOT: &str = "ProfCpuChartPlot";
const GPU_PLOT: &str = "ProfGpuChartPlot";
const GPU_BODY: &str = "ProfGpuTableBody";

fn point(tree: &UiTree, id: &str, fraction: f32) -> [f32; 2] {
    let rect = find_named_rect(tree, id).unwrap_or_else(|| panic!("{id} missing"));
    let point = [rect.x + rect.width * fraction, rect.y + rect.height * 0.5];
    assert!(rect.width > 0.0 && rect.height > 0.0 && (0.0..SIZE[0] as f32).contains(&point[0]) && (0.0..SIZE[1] as f32).contains(&point[1]), "{id}: {rect:?}");
    point
}

fn at(probe: &mut Probe, tree: &UiTree, [x, y]: [f32; 2]) -> Duration {
    let started = Instant::now();
    // Match the main window's CursorMoved path for the offscreen tree.
    let hovered = hover_name(tree, x, y);
    probe.input.handle_cursor_moved_with_hover(x, y, Some(tree), Some(&hovered), &mut probe.state, &mut probe.app);
    probe.state.flush_game_pointer(&mut probe.app);
    probe.state.hovered = hovered;
    started.elapsed()
}

fn click(probe: &mut Probe, tree: &UiTree, id: &str) {
    let [x, y] = point(tree, id, 0.5);
    assert_eq!(hover_name(tree, x, y), id, "{id} must be hit through the workspace tree");
    at(probe, tree, [x, y]);
    for edge in [ElementState::Pressed, ElementState::Released] {
        probe.input.handle_mouse_button(MouseButton::Left, edge, tree, &mut probe.state, &mut probe.app, None);
    }
}

fn wheel(probe: &mut Probe, tree: &UiTree, id: &str, dx: f32, dy: f32) -> Duration {
    let [x, y] = point(tree, id, 0.5);
    assert_eq!(region_at(tree, x, y, &[id]).as_deref(), Some(id), "wheel region");
    let motion = at(probe, tree, [x, y]);
    let started = Instant::now();
    probe.input.handle_wheel(MouseScrollDelta::LineDelta(dx, dy), Some(tree), &mut probe.state, &mut probe.app);
    motion + started.elapsed()
}

fn bars(tree: &UiTree, lane: &str, fraction: f32) -> String {
    let [x, y] = point(tree, lane, fraction);
    let id = hover_name(tree, x, y);
    let prefix = if lane == CPU_PLOT { "ProfCpuBar_" } else { "ProfGpuBar_" };
    assert!(id.strip_prefix(prefix).and_then(|s| s.parse::<u64>().ok()).is_some(), "{lane} did not hit a sample: {id}");
    id
}

fn frame(probe: &mut Probe) -> Frame { probe.render_frame_impl(None, true) }

fn scene_probe(root: &Path, preset: &str) -> Probe {
    let (pack, title, min_draws) = match preset {
        "sun-temple" => ("orca-suntemple", "UE4 Sun Temple (Rotunda Interior)", 24),
        "bistro" => ("orca-bistro", "Amazon Lumberyard Bistro (Day)", 128),
        _ => panic!("ME_PROFILER_PROBE_SCENE must be sun-temple or bistro"),
    };
    let path = root.join("assets").join(pack).join("scenes/Main.mscene");
    let mut probe = Probe::new(root);
    probe.state.try_load_mscene_path_into_viewport(&path, &mut probe.app, Some(&mut probe.compositor.scene_renderer))
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert_eq!(probe.state.active_scene_name, title);
    probe.state.mesh_registry_snapshot = probe.compositor.scene_renderer.all_meshes().to_vec();
    let draws = probe.app.world.resource::<me_render::ExtractedScene>().draws.len();
    assert!(draws >= min_draws, "{title} loaded only {draws} extracted draws (minimum {min_draws})");
    println!("profiler_full_stage {}", json!({"scene": title, "path": path, "extracted_draws": draws, "minimum_draws": min_draws}));
    probe
}

fn select(probe: &mut Probe, old: &Frame, id: &str) -> Frame {
    click(probe, &old.tree, id);
    frame(probe)
}

fn distribution(mut samples: Vec<f64>) -> Value {
    if samples.is_empty() { return Value::Null; }
    samples.sort_by(f64::total_cmp);
    let n = samples.len();
    let percentile = |p: usize| samples[(n * p).div_ceil(100) - 1];
    json!({"samples": n, "p50": percentile(50), "p95": percentile(95), "max": samples[n - 1]})
}

fn ms(time: Duration) -> f64 { time.as_secs_f64() * 1_000.0 }

fn phase(probe: &mut Probe, current: &mut Frame, name: &str, mut input: impl FnMut(&mut Probe, &UiTree, usize) -> Duration) {
    const STEPS: [&str; 10] = [
        "input_route", "update", "ui_create", "ui_layout", "ui_finalize", "ui_paint",
        "post_ui_to_submit", "wall_to_submit", "offscreen_gpu_poll", "offscreen_wall",
    ];
    let start_no = probe.state.tools.prof_frame_counter;
    let mut samples: [Vec<f64>; STEPS.len()] = Default::default();
    let mut render: [Vec<f64>; RENDER_STEPS.len()] = Default::default();
    let mut slow = 0;
    let mut longest_slow = 0;
    let mut slow_streak = 0;
    for i in 0..PHASE_FRAMES {
        let routed = input(probe, &current.tree, i);
        let next = frame(probe);
        let [update, create, layout, finalize, paint, post_ui] = next.steps;
        let wall = routed + next.complete;
        if wall >= Duration::from_millis(400) {
            slow += 1;
            slow_streak += 1;
            longest_slow = longest_slow.max(slow_streak);
        } else {
            slow_streak = 0;
        }
        for (bucket, time) in samples.iter_mut().zip([routed, update, create, layout, finalize, paint, post_ui, routed + next.submit, next.gpu_wait, wall]) {
            bucket.push(ms(time));
        }
        for (bucket, time) in render.iter_mut().zip(next.render.times) { bucket.push(ms(time)); }
        *current = next;
    }
    let end_no = probe.state.tools.prof_frame_counter;
    let cpu: Vec<_> = probe.state.tools.prof_frames.iter().filter(|row| (start_no..end_no).contains(&row.frame_no)).collect();
    let cpu_scopes = [
        ("PrepareViewportScenes", Scope::PrepareViewportScenes),
        ("ProfilerBuild", Scope::ProfilerBuild),
        ("LodProfilerBuild", Scope::LodProfilerBuild),
    ].into_iter().map(|(key, scope)| {
        let mut calls = 0;
        let times: Vec<_> = cpu.iter().filter_map(|row| row.times.details.get(scope)).map(|sample| {
            calls += u64::from(sample.calls);
            f64::from(sample.ms)
        }).collect();
        (key.into(), json!({"samples": times.len(), "calls": calls, "ms": distribution(times)}))
    }).collect::<serde_json::Map<String, Value>>();
    let gpu: Vec<_> = probe.state.tools.gpu_profiler.frames.range(start_no..end_no).filter_map(|(_, row)| match &row.data {
        GpuFrame::Ready(ready) if row.target == Target::Scene => ready.envelope_ms,
        _ => None,
    }).collect();
    let stages = STEPS.into_iter().zip(samples).map(|(key, bucket)| (key.into(), distribution(bucket))).collect::<serde_json::Map<String, Value>>();
    let render = RENDER_STEPS.into_iter().zip(render).map(|(key, bucket)| (key.into(), distribution(bucket))).collect::<serde_json::Map<String, Value>>();
    println!("profiler_full_stage {}", json!({"phase": name, "frames": PHASE_FRAMES, "first_frame": start_no, "end_frame_exclusive": end_no,
        "frames_ge_400_ms": slow, "longest_ge_400_ms": longest_slow, "ms": stages, "render_ms": render,
        "cpu_sample_frames": cpu.len(), "cpu_scopes": cpu_scopes, "scene_gpu_sample_frames": gpu.len(), "scene_gpu_envelope_ms": distribution(gpu)}));
}

fn hover_phase(probe: &mut Probe, current: &mut Frame, name: &str, lane: &str) {
    phase(probe, current, name, |probe, tree, i| {
        let fraction = if i % 2 == 0 { 0.29 } else { 0.74 };
        let bar = bars(tree, lane, fraction);
        let routed = at(probe, tree, point(tree, lane, fraction));
        assert_eq!(probe.state.hovered, bar, "pointer must reach the timeline sample");
        routed
    });
}

fn assert_history(probe: &Probe) {
    let tools = &probe.state.tools;
    let cpu = &tools.prof_frames;
    let gpu = &tools.gpu_profiler;
    assert_eq!(cpu.len(), MAX_PROFILER_FRAMES);
    assert_eq!(gpu.mode, Mode::Hardware);
    assert_eq!(gpu.actual, Target::Scene);
    assert!(!gpu.fallback);
    assert!(gpu.frames.len() <= MAX_PROFILER_FRAMES);
    assert!(cpu.iter().all(|row| !row.demo && row.total_ms.is_finite() && row.total_ms > 0.0
        && [CpuStage::Update, CpuStage::Ui, CpuStage::PrepareViews, CpuStage::EncodeSubmit].into_iter().all(|stage| row.times.stage_ms(stage).is_some())
        && row.times.stage_ms(CpuStage::Acquire).is_none() && row.times.stage_ms(CpuStage::Present).is_none()
        && row.times.details.get(Scope::PrepareViewportScenes).is_some_and(|sample| sample.calls == 1 && sample.ms.is_finite() && sample.ms >= 0.0)));
    let ready = cpu.iter().filter(|row| gpu.frame_target(row.frame_no) == Some(Target::Scene)
        && matches!(gpu.frame(row.frame_no), Some(GpuFrame::Ready(ready)) if ready.passes.iter().any(|pass| pass.label == "forward_pbr_pass" && pass.interval_ms.is_some()))).count();
    assert!(ready >= 120, "only {ready} matching measured Scene frames in CPU history");
    assert!(gpu.frames.first_key_value().is_some_and(|(no, _)| *no >= cpu.front().unwrap().frame_no));
}

fn paused(probe: &mut Probe, current: &mut Frame, phase_name: &str) {
    let selected = probe.state.tools.prof_selected_frame_no;
    let cpu_last = probe.state.tools.prof_frames.back().unwrap().frame_no;
    let pause_start = probe.state.tools.prof_frame_counter;
    assert!(!probe.state.profiler_needs_redraw());
    phase(probe, current, phase_name, |probe, tree, i| {
        let x = if i % 2 == 0 { 0.27 } else { 0.68 };
        at(probe, tree, point(tree, CPU_PLOT, x))
    });
    assert_eq!(probe.state.tools.prof_selected_frame_no, selected);
    assert_eq!(probe.state.tools.prof_frames.back().unwrap().frame_no, cpu_last);
    assert_eq!(probe.state.tools.prof_frames.len(), MAX_PROFILER_FRAMES);
    assert!(probe.state.tools.gpu_profiler.frames.range(pause_start..).next().is_none(), "paused redraw must not sample new GPU frames");
}

#[test]
#[ignore = "explicit hardware GPU timestamp and full editor redraw measurement"]
fn profiler_menu_long_history_full_stage() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let preset = env::var("ME_PROFILER_PROBE_SCENE").ok();
    let fixture = preset.is_none().then(|| {
        let work = root.join("tmp/docs-artifacts/profiler");
        fs::create_dir_all(&work).unwrap();
        let fixture = me_project::StagingDir::new(&work).unwrap();
        fs::create_dir(fixture.path().join("assets")).unwrap();
        fixture
    });
    let mut probe = match &fixture {
        Some(fixture) => Probe::new(fixture.path()),
        None => scene_probe(&root, preset.as_deref().unwrap()),
    };
    let caps = &probe.compositor.gpu.caps;
    assert!(caps.supports_timestamp_query && !caps.timestamp_query_disabled_by_config, "enable hardware timestamp queries for this probe");
    println!("profiler_full_stage {}", json!({"adapter": caps.adapter_name.as_str(), "backend": format!("{:?}", caps.backend),
        "size": SIZE, "validation": true, "history_cap": MAX_PROFILER_FRAMES}));
    let closed = probe.state.dock.close_tab("r011", 2).expect("default Profiler tab");
    assert_eq!(closed.id, "profiler");
    probe.state.dock.set_split_ratio("r01", 0.52);
    let mut current = frame(&mut probe);
    assert!(!probe.state.dock.is_tab_present("profiler"));
    assert!(!probe.state.profiler_needs_redraw());
    for _ in 0..12 { current = frame(&mut probe); }
    phase(&mut probe, &mut current, "project_baseline", |_, _, _| Duration::ZERO);
    assert!(probe.state.tools.prof_frames.is_empty() && probe.state.tools.gpu_profiler.frames.is_empty());

    current = select(&mut probe, &current, "Menu_Window");
    assert_eq!(probe.state.open_menu, OpenMenu::Window);
    let [x, y] = point(&current.tree, "MenuSub_win-analysis", 0.5);
    assert_eq!(hover_name(&current.tree, x, y), "MenuSub_win-analysis");
    at(&mut probe, &current.tree, [x, y]);
    assert_eq!(probe.state.submenu_id.as_deref(), Some("win-analysis"));
    current = frame(&mut probe);
    let [x, y] = point(&current.tree, "Win_Profiler", 0.5);
    assert_eq!(region_at(&current.tree, x, y, &["ActiveSubPopoverMenu"]).as_deref(), Some("ActiveSubPopoverMenu"));
    current = select(&mut probe, &current, "Win_Profiler");
    assert_eq!(probe.state.open_menu, OpenMenu::None);
    assert!(probe.state.dock.is_tab_active("profiler") && probe.state.profiler_needs_redraw());
    current = select(&mut probe, &current, "ProfTargetViewportBtn");
    current = select(&mut probe, &current, "ProfTargetVp_Scene");
    assert_eq!(probe.state.tools.gpu_profiler.requested, Target::Scene);
    for _ in 0..MAX_PROFILER_FRAMES + 20 { current = frame(&mut probe); }
    assert_history(&probe);
    let oldest = probe.state.tools.prof_frames.front().unwrap().frame_no;
    assert_eq!(probe.state.tools.prof_view, ProfilerViewMode::Hierarchy);
    assert!(find_named_rect(&current.tree, "ProfColHdr").is_some());
    probe.input.handle_window_cursor_left(&mut probe.state, &mut probe.app);
    phase(&mut probe, &mut current, "cpu_hierarchy_idle", |_, _, _| Duration::ZERO);
    hover_phase(&mut probe, &mut current, "cpu_hierarchy_mouse_move", CPU_PLOT);
    current = select(&mut probe, &current, "ProfView_Timeline");
    assert_eq!(probe.state.tools.prof_view, ProfilerViewMode::Timeline);
    assert!(find_named_rect(&current.tree, "ProfTimelineRuler").is_some());
    bars(&current.tree, CPU_PLOT, 0.50);
    bars(&current.tree, GPU_PLOT, 0.50);
    probe.input.handle_window_cursor_left(&mut probe.state, &mut probe.app);
    phase(&mut probe, &mut current, "cpu_timeline_idle", |_, _, _| Duration::ZERO);
    hover_phase(&mut probe, &mut current, "cpu_timeline_mouse_move", CPU_PLOT);
    current = select(&mut probe, &current, "ProfDetailTab_Gpu");
    assert!(probe.state.tools.gpu_profiler.gpu_tab);
    current = select(&mut probe, &current, "ProfGpuView_Table");
    assert!(find_named_rect(&current.tree, "ProfGpuColHdr::window").is_some());
    probe.input.handle_window_cursor_left(&mut probe.state, &mut probe.app);
    phase(&mut probe, &mut current, "gpu_pass_table_idle", |_, _, _| Duration::ZERO);
    hover_phase(&mut probe, &mut current, "gpu_pass_table_mouse_move", GPU_PLOT);
    current = select(&mut probe, &current, "ProfGpuView_Intervals");
    assert!(find_named_rect(&current.tree, "ProfGpuColHdr::interval").is_some());
    phase(&mut probe, &mut current, "gpu_queue_intervals_idle", |_, _, _| Duration::ZERO);
    let first_row = |tree: &UiTree| tree.iter()
        .filter(|(_, node)| node.name.starts_with("ProfGpuPassRow_") && !node.name.contains("::"))
        .min_by(|(_, a), (_, b)| a.computed_rect.y.total_cmp(&b.computed_rect.y))
        .expect("GPU interval rows").1.name.clone();
    let at_top = first_row(&current.tree);
    wheel(&mut probe, &current.tree, GPU_BODY, 0.0, -4.0);
    current = frame(&mut probe);
    if first_row(&current.tree) == at_top {
        current = select(&mut probe, &current, "ProfShowCulledToggle");
        let at_top = first_row(&current.tree);
        wheel(&mut probe, &current.tree, GPU_BODY, 0.0, -4.0);
        current = frame(&mut probe);
        assert_ne!(first_row(&current.tree), at_top, "GPU rows must scroll with culled passes shown");
    }
    phase(&mut probe, &mut current, "gpu_queue_intervals_wheel", |probe, tree, i| {
        wheel(probe, tree, GPU_BODY, 0.0, if i % 2 == 0 { 2.0 } else { -2.0 })
    });
    current = select(&mut probe, &current, "ProfMod_Audio");
    assert!(probe.state.audio.profiler_open);
    assert!(find_named_rect(&current.tree, "AudioBusMute_Sfx").is_some());
    assert!(find_named_rect(&current.tree, CPU_PLOT).is_none() && find_named_rect(&current.tree, GPU_PLOT).is_none());
    phase(&mut probe, &mut current, "audio_recording", |_, _, _| Duration::ZERO);
    assert_history(&probe);
    assert!(probe.state.tools.prof_frames.front().unwrap().frame_no > oldest);
    assert!(probe.state.tools.gpu_profiler.frame(oldest).is_none());

    current = select(&mut probe, &current, "ProfMod_Cpu");
    let bar = bars(&current.tree, CPU_PLOT, 0.44);
    let selected = bar.strip_prefix("ProfCpuBar_").unwrap().parse::<u64>().unwrap();
    current = select(&mut probe, &current, &bar);
    assert_eq!(probe.state.tools.prof_selected_frame_no, Some(selected));
    paused(&mut probe, &mut current, "paused_history_click_mouse_move");
    current = select(&mut probe, &current, "ProfCurrentBtn");
    assert!(probe.state.profiler_needs_redraw() && probe.state.tools.prof_selected_frame_no.is_none());
    let last = probe.state.tools.prof_frames.back().unwrap().frame_no;
    wheel(&mut probe, &current.tree, GPU_PLOT, 3.0, 0.0);
    assert!(probe.state.tools.prof_selected_frame_no.is_some_and(|no| no < last));
    current = frame(&mut probe);
    paused(&mut probe, &mut current, "paused_history_wheel_mouse_move");
    current = select(&mut probe, &current, "ProfRecordBtn");
    assert!(probe.state.profiler_needs_redraw() && probe.state.tools.prof_selected_frame_no.is_none());
    assert!(probe.state.tools.prof_frames.back().unwrap().frame_no > last);
    current = select(&mut probe, &current, "ProfDetailTab_Cpu");
    phase(&mut probe, &mut current, "cpu_timeline_resumed", |_, _, _| Duration::ZERO);
    current = select(&mut probe, &current, "ProfView_Hier");
    assert_eq!(probe.state.tools.prof_view, ProfilerViewMode::Hierarchy);
    assert!(find_named_rect(&current.tree, "ProfColHdr").is_some());
    assert_history(&probe);
}
