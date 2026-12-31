//! Native headless capture and fixed-step replay.

mod text_overflow;
mod rect_mask_softness;
mod static_mesh_lod;
mod animator_blend_tree_1d;
pub(crate) use animator_blend_tree_1d::load_cooked_animator_scene;
mod event_trigger;
mod replay_control;
mod replay_counters;
mod replay_sample;

use crate::{animated_tiles_report, animation_capture, begin_player_session, camera_follow_report, load_app, particles_3d_report, physics_joints_capture,
    platformer_benchmark, platformer_capture, presentation, tilemap_capture, write_png};
use crate::animator_step_events::AnimatorStepEvents;
use crate::args::Options;
use crate::StartupProfile;
use crate::canvas::PlayerCanvas;
use crate::canvas_events::{CanvasEvent, EventScript, KeyPhase, ScriptFrame, load_event_script};
use crate::presentation::{HEADLESS_FORMAT, Presentation};
use me_app::App;
use me_ecs::{Entity, World};
use me_gpu::GpuDevice;
use me_platform::KeyCode;
use me_scene::{SceneName, UiText, scene_record_id};
use me_scene::camera_follow_2d::begin_play_camera_follow_2d;
use me_scene::particle_subemitter_evidence;
use me_scene_importer::particle_prewarm_evidence as ppw;
use me_ui_bridge::canvas_text_overflow_report::OUTPUT_ROOT as TEXT_OVERFLOW_OUTPUT;
use std::{path::Path, sync::Arc};

pub(crate) fn begin_offscreen_session(app: &mut App, project: &Path, legacy: Option<&Path>, script_entry: Option<String>, options: &Options, gpu: &Arc<GpuDevice>) -> Result<(PlayerCanvas, Presentation), String> {
    begin_offscreen_session_with(app, project, legacy, script_entry, options, gpu, (None, |_| Ok(())))
}

pub(crate) fn begin_offscreen_session_with(app: &mut App, project: &Path, legacy: Option<&Path>, script_entry: Option<String>, options: &Options, gpu: &Arc<GpuDevice>,
    hooks: (Option<&Path>, impl FnOnce(&mut App) -> Result<(), String>)) -> Result<(PlayerCanvas, Presentation), String> {
    prepare_offscreen_session(app, project, legacy, script_entry, options, gpu, hooks, &mut StartupProfile::default())
}

fn prepare_offscreen_session(app: &mut App, project: &Path, legacy: Option<&Path>, script_entry: Option<String>, options: &Options, gpu: &Arc<GpuDevice>,
    (writable, before_initial_events): (Option<&Path>, impl FnOnce(&mut App) -> Result<(), String>), startup: &mut StartupProfile) -> Result<(PlayerCanvas, Presentation), String> {
    let canvas = PlayerCanvas::new(app, options.width, options.height, 1.0, gpu.device.limits().max_texture_dimension_2d)?;
    let text = Presentation::prepare_canvas_fonts(app, gpu, project);
    if let Some(writable) = writable { crate::begin_player_session_with_roots(app, project, script_entry, None, writable)?; }
    else { begin_player_session(app, project, script_entry)?; }
    if options.capture.is_some() || options.particle_2d_collision_report.is_some() {
        me_scene::particle_collision_evidence::enable(&mut app.world);
    }
    let presentation = Presentation::prepare(app, Arc::clone(gpu), HEADLESS_FORMAT, project, legacy, Some(text), None, startup)?;
    before_initial_events(app)?;
    me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut app.world);
    begin_play_camera_follow_2d(&mut app.world);
    Ok((canvas, presentation))
}

pub(crate) fn advance_offscreen_scene(app: &mut App, canvas: &PlayerCanvas, presentation: &mut Presentation) -> Result<bool, String> {
    let changed = presentation.advance_scene(app)?;
    if changed { canvas.refresh(app); }
    Ok(changed)
}

fn despawn_drag_fixture_source(world: &mut World) -> bool {
    // The DD-04 fixture signals the world operation via its status echo.
    let requested = world.query::<(&SceneName, &UiText)>().iter(world).any(|(name, text)|
        name.0 == "Echo_DragStatus" && text.text == "Fixture:DespawnRequested(#103)");
    if !requested { return false; }
    let target = world.query::<(Entity, &SceneName)>().iter(world).find_map(|(entity, name)|
        (name.0 == "Source_TempScroll" && scene_record_id(world, entity) == Some(103)).then_some(entity));
    target.is_some_and(|entity| world.despawn(entity))
}

pub(crate) fn capture(app: &mut App, project: &Path, scene: Option<&Path>, legacy: Option<&Path>, script_entry: Option<String>, options: &Options, mut startup: StartupProfile) -> Result<(), String> {
    if let Some(report) = &options.canvas_event_trigger_report {
        use me_ui_bridge::canvas_event_trigger_replay::{Replay, Trace};
        let script = options.event_script.as_deref().ok_or("EventTrigger requires an input script")?;
        if let Some(scene) = scene {
            let [events, routes, host] = Trace::paths(report)?;
            if [Some(events.as_path()), Some(routes.as_path()), Some(host.as_path()), options.capture.as_deref()]
                .into_iter().flatten().any(|output| me_project::same_absolute_path(output, scene)) {
                return Err("EventTrigger outputs require paths distinct from the resolved scene".into());
            }
        }
        return event_trigger::run(app, project, legacy, script_entry, options, Replay::load(script)?, report);
    }
    let nav_queries = crate::nav_state_report::read_queries(options.nav_query_plan.as_deref())?;
    if let Some((input, output)) = &options.localization_replay {
        return crate::localization_replay::run(app, project, script_entry, options, input, output);
    }
    if let Some(output) = &options.animator_blend_tree_1d_trace {
        let scene = scene.ok_or("Animator blend tree trace requires a fixture scene")?;
        if options.cooked_animator_override_layer {
            return animator_blend_tree_1d::run_cooked(app, project, scene, script_entry, options, output);
        }
        return animator_blend_tree_1d::run(app, project, scene, script_entry, options, output);
    }
    if let Some(plan) = &options.static_mesh_lod_plan { return static_mesh_lod::run(project, plan, options); }
    let mut animator_events = options.animator_step_events.as_deref().map(|path| AnimatorStepEvents::load(path, options.frames)).transpose()?;
    if let Some(path) = &options.particles_3d_report { particles_3d_report::prepare_output(path)?; }
    let mut subemitter_actions = options.particle_2d_subemitter_actions.as_deref()
        .map(|path| particle_subemitter_evidence::ReplayActions::load(path, u64::from(options.frames))).transpose()?;
    let subemitter_path = options.particle_2d_subemitters_report.as_deref().map(|path| particle_subemitter_evidence::prepare_output(path, "json")).transpose()?;
    let benchmark_scene = scene.is_some_and(|path| path.ends_with(platformer_capture::BENCHMARK_SCENE));
    if options.benchmark.is_some() && !benchmark_scene {
        return Err("benchmark requires assets/canvas-platformer-sample/scenes/BenchmarkRun.mscene.ron".into());
    }
    let report_platformer = options.platformer_state_report.is_some() || (options.capture.is_some()
        && (benchmark_scene || scene.is_some_and(|path| path.ends_with(platformer_capture::MAIN_SCENE))));
    let mut script_exceptions = Vec::new();
    let (frames, softness_probe) = if let Some(script) = &options.event_script {
        match load_event_script(script)? {
            EventScript::Frames(frames) if options.canvas_rect_mask_softness_report.is_some() => {
                let scene = scene.ok_or("RectMask2D fixture replay requires a scene")?;
                let probe = rect_mask_softness::fixture_probe(project, scene, [options.width, options.height], frames)?;
                (Vec::new(), Some((probe, script.as_path())))
            }
            EventScript::Frames(frames) => (frames, None),
            EventScript::RectMaskSoftness(probe) => (Vec::new(), Some((probe, script.as_path()))),
        }
    } else {
        (options.clicks.iter().flat_map(|click| {
            let position = Some(click.to_array());
            [true, false].map(|pressed| ScriptFrame { events: vec![CanvasEvent::left(position, pressed)], ..Default::default() })
        }).collect(), None)
    };
    if softness_probe.is_some() {
        rect_mask_softness::validate(options)?;
    }
    let aspect_probe = frames.first().is_some_and(|frame| frame.aspect.is_some());
    if aspect_probe && options.canvas_aspect_report.is_none() { return Err("AspectRatioProbe requires --canvas-aspect-report".into()); }
    if !aspect_probe && options.canvas_aspect_report.is_some() { return Err("--canvas-aspect-report requires an AspectRatioProbe script".into()); }
    let overflow_probe = frames.first().is_some_and(|frame| frame.text_overflow.is_some());
    if overflow_probe && options.capture.is_none() { return Err("CanvasTextOverflowReplay requires --headless-capture".into()); }
    if !overflow_probe && options.canvas_text_overflow_report.is_some() { return Err("--canvas-text-overflow-report requires a CanvasTextOverflowReplay script".into()); }
    let mut replay_control = if let Some(path) = &options.canvas_replay_control {
        if softness_probe.is_some() || overflow_probe || aspect_probe || frames.iter().any(|frame| frame.observe_stack) {
            return Err("--canvas-replay-control requires the standard Canvas script replay".into());
        }
        Some(replay_control::ReplayControl::load(path, frames.len())?)
    } else { None };
    let gpu = startup.device(options.no_gpu_timestamps).map_err(|err| format!("initialize headless GPU: {err}"))?;
    let probe_animator = animator_events.is_some();
    let mut setup = |app: &mut App, script_entry| -> Result<_, String> {
        if options.dark_room {
            let mut pipeline = app.world.resource_mut::<me_render::RenderPipelineAsset>();
            pipeline.fallback_directional_light = false;
            pipeline.render_scale = 1.0;
            pipeline.additional_light_shadows = true;
        }
        let (canvas, mut presentation) = prepare_offscreen_session(app, project, legacy, script_entry, options, &gpu, (None, |_| Ok(())), &mut startup)?;
        if options.dark_room {
            app.world.resource_mut::<me_render::ExtractedScene>().env = me_render::SceneEnvironment {
                ambient_intensity: 0.0, ibl_intensity: 0.0, bloom_enabled: false, ssao_enabled: false, ..Default::default()
            };
            presentation.clear_project_env();
        }
        if options.frames == 0 || probe_animator || options.camera_follow_report.is_some() || options.animated_tiles_report.is_some()
            || options.particles_3d_report.is_some() || options.particle_2d_trail_evidence { canvas.refresh(app); }
        Ok((canvas, presentation))
    };
    let prewarm_scene = if let Some(report) = &options.particle_2d_prewarm_report {
        let scene = scene.ok_or("PPW report requires a replay scene")?;
        if me_project::same_absolute_path(report, scene) {
            return Err("PPW report and source scene need distinct paths".into());
        }
        app.world.resource_mut::<me_app::Time>().fixed_dt = ppw::DT;
        Some(scene)
    } else { None };
    let (mut canvas, mut presentation) = setup(app, script_entry.clone())?;
    if let (Some(plan), Some(report)) = (&options.camera_polygon_replay, &options.camera_follow_report) {
        return camera_follow_report::replay_polygon(app, &mut canvas, &mut presentation, &gpu, plan, report);
    }
    if let Some((probe, script)) = softness_probe {
        let scene = scene.ok_or("RectMaskSoftnessProbe requires a scene")?;
        return rect_mask_softness::replay(app, &mut canvas, &mut presentation, &gpu, probe, script, scene, options);
    }
    if overflow_probe {
        let default_report = Path::new(TEXT_OVERFLOW_OUTPUT).join(format!("player-{}x{}/frames.json", options.width, options.height));
        let output = options.canvas_text_overflow_report.as_deref().unwrap_or(&default_report);
        let final_png = options.capture.as_deref().ok_or("Canvas text overflow requires --headless-capture")?;
        return text_overflow::replay(app, &mut canvas, &mut presentation, &gpu, frames, output, final_png);
    }
    if let Some(replay) = &options.screen_reader_replay {
        return crate::headless_screen_reader::run(app, canvas, presentation, gpu, project, script_entry, options.frames, replay);
    }
    if let Some(output) = &options.animated_tiles_report {
        return animated_tiles_report::capture(app, &canvas, &mut presentation, &gpu, output);
    }
    if report_platformer && options.benchmark.is_none() { platformer_capture::take_script_exceptions(app, &mut script_exceptions); }
    if let Some(bench) = options.benchmark {
        return platformer_benchmark::run(app, &canvas, &mut presentation, &gpu, options, bench, || {
            let mut replay = load_app(project, scene, true)?;
            let (canvas, presentation) = setup(&mut replay, script_entry)?;
            Ok((replay, canvas, presentation))
        });
    }
    let mut follow_samples = Vec::new();
    let mut sample_follow = |app: &mut App, canvas: &PlayerCanvas| -> Result<(), String> {
        if options.camera_follow_report.is_some() {
            camera_follow_report::check_scripts(app)?;
            follow_samples.push(camera_follow_report::sample(app, canvas.target_size(), gpu.device.limits().max_texture_dimension_2d)?);
        }
        Ok(())
    };
    sample_follow(app, &canvas)?;
    if options.physics_2d_one_way_report.is_some() {
        crate::physics_one_way_capture::install(app);
        crate::physics_one_way_capture::start(app);
    }
    let mut fixed_steps = 0u64;
    let mut navigation = if options.nav_state_report.is_some() {
        Some(crate::nav_state_report::Report::begin(&mut app.world, scene, project, nav_queries)?)
    } else { None };
    let mut particle_frames = Vec::new();
    let mut sample_particles = |app: &App, frame| -> Result<(), String> {
        if options.particle_2d_collision_report.is_some() {
            let sample = me_scene::particle_collision_evidence::sample(&app.world, frame).ok_or("missing ParticleRuntime2D")?;
            particle_frames.push(sample);
        }
        Ok(())
    };
    sample_particles(app, fixed_steps)?;
    let mut prewarm_frames = Vec::new();
    if let Some(scene) = prewarm_scene { prewarm_frames.push(ppw::sample(&app.world, scene, 0)?); }
    let mut particles_3d = if options.particles_3d_report.is_some() {
        let mut report = particles_3d_report::Report::new(&app.world, &gpu, scene, canvas.target_size())?;
        let cameras = presentation.particle_3d_cameras(app, canvas.target_size())?;
        report.sample(&app.world, 0, cameras)?;
        Some(report)
    } else { None };
    let sample_subemitters = |report: &mut particle_subemitter_evidence::Report, app: &mut App, presentation: &mut Presentation,
                              size: [u32; 2], frame, actions: Option<&mut particle_subemitter_evidence::ReplayActions>| -> Result<(), String> {
        let trails = if options.particle_2d_trail_evidence {
            let (rgba, _) = presentation.capture(app, &gpu, size[0], size[1])?;
            let render = presentation.freeze_frame(app, &gpu, size)?;
            Some(particle_subemitter_evidence::trails::sample(&app.world, render.report(), &rgba)?)
        } else { None };
        report.sample_with_trails(&mut app.world, frame, actions, trails)
    };
    let mut subemitters = if subemitter_path.is_some() {
        let mut report = particle_subemitter_evidence::Report::begin(&mut app.world, options.particle_2d_budgets)?;
        sample_subemitters(&mut report, app, &mut presentation, canvas.target_size(), 0, subemitter_actions.as_mut())?;
        Some(report)
    } else { None };
    let mut follow_lifecycle = options.camera_follow_lifecycle_check.then(camera_follow_report::LifecycleCheck::default);
    for step in 1..=options.frames {
        advance_offscreen_scene(app, &canvas, &mut presentation)?;
        if let Some(lifecycle) = follow_lifecycle.as_mut() { lifecycle.before_step(app, step)?; }
        if let Some(events) = animator_events.as_mut() { events.before_step(app, step)?; }
        fixed_steps += u64::from(canvas.tick_fixed_preparing_canvas(app, |app| { presentation.sync_canvas_mask_assets(app); }));
        if let Some(report) = &mut navigation {
            if fixed_steps != u64::from(step) { return Err(format!("Player did not reach navigation fixed step F{step}")); }
            report.sample(&mut app.world, fixed_steps, u64::from(options.frames))?;
        }
        if probe_animator && fixed_steps != u64::from(step) { return Err(format!("Player did not reach animator fixed step F{step}")); }
        sample_follow(app, &canvas)?;
        sample_particles(app, fixed_steps)?;
        if let Some(scene) = prewarm_scene {
            if fixed_steps != u64::from(step) { return Err(format!("Player did not reach PPW F{step}")); }
            prewarm_frames.push(ppw::sample(&app.world, scene, fixed_steps)?);
        }
        if let Some(report) = &mut particles_3d {
            let cameras = presentation.particle_3d_cameras(app, canvas.target_size())?;
            report.sample(&app.world, u64::from(step), cameras)?;
        }
        if let Some(report) = &mut subemitters {
            if fixed_steps != u64::from(step) { return Err(format!("Player did not reach fixed step {step}")); }
            sample_subemitters(report, app, &mut presentation, canvas.target_size(), fixed_steps, subemitter_actions.as_mut())?;
        }
        if report_platformer { platformer_capture::take_script_exceptions(app, &mut script_exceptions); }
    }
    let scripted = options.event_script.is_some();
    if frames.iter().any(|frame| frame.observe_stack) {
        app.world.init_resource::<me_ui_bridge::canvas_text_overflow_report::TextOverflowEventTrace>();
    }
    if frames.iter().any(|frame| frame.checks.iter().any(|check| check.virtual_list.is_some())) {
        app.world.init_resource::<me_ui_bridge::canvas_virtual_list_replay::Probe>();
        let [width, height] = canvas.target_size();
        println!("VirtualList replay {}", serde_json::json!({"host": "player", "resolution": format!("{width}x{height}")}));
    }
    if scripted { canvas.report_step(app, 0); } else { canvas.report_focus(app); }
    let sprite_swap = |app: &mut App, canvas: &PlayerCanvas, presentation: &mut Presentation, step| -> Result<(), String> {
        let Some(output) = &options.canvas_sprite_swap_report else { return Ok(()); };
        std::fs::create_dir_all(output).map_err(|error| error.to_string())?;
        let [width, height] = canvas.target_size();
        let (rgba, _) = presentation.capture(app, &gpu, width, height)?;
        write_png(&output.join(format!("step-{step:02}.png")), &rgba, width, height)?;
        let controls = me_ui_bridge::canvas_sprite_swap_probe::observe(&app.world, |reference| {
            presentation.sprite_sample(reference.guid, &reference.path, reference.slice_id).map(|sample| (sample.sprite.texture, sample.atlas.clone()))
        });
        let adapter = gpu.adapter.get_info();
        platformer_capture::write_json(&output.join(format!("step-{step:02}.json")), &serde_json::json!({
            "step": step, "adapter": adapter.name, "backend": format!("{:?}", adapter.backend), "controls": controls
        }))?;
        println!("SpriteSwap checkpoint: {step}");
        Ok(())
    };
    sprite_swap(app, &canvas, &mut presentation, 0)?;
    let sample_counters = |control: &replay_control::ReplayControl, frame, app: &mut App, presentation: &mut Presentation, size: [u32; 2]| {
        if !control.counter_frame(frame) { return Ok::<_, String>(None); }
        if size.contains(&0) { return Ok(Some(replay_counters::snapshot(&app.world, None))); }
        presentation.prepare_frame(app, &gpu)?;
        Ok(Some(replay_counters::snapshot(&app.world, Some(presentation.scene_renderer()))))
    };
    if let Some(control) = &mut replay_control {
        let counters = sample_counters(control, 0, app, &mut presentation, canvas.target_size())?;
        control.after_step(app, 0, fixed_steps, counters, |_, _| Err("Canvas replay gates require a positive frame".into()))?;
    }
    let mut aspect_frames = Vec::new();
    let mut replay_focus_lost = false;
    for (index, mut frame) in frames.into_iter().enumerate() {
        advance_offscreen_scene(app, &canvas, &mut presentation)?;
        let old_size = canvas.target_size();
        if let Some(aspect) = &mut frame.aspect {
            aspect.replay(app, &mut canvas, &mut presentation)?;
        } else {
            if !frame.before.is_empty() {
                for edit in frame.before { edit.apply(&mut app.world)?; }
                canvas.refresh(app);
            }
            // A legacy FocusLost replay entry interrupts one sample. Replay can also supply an explicit gain.
            if replay_focus_lost && !frame.events.iter().any(|event| matches!(event, CanvasEvent::FocusGained | CanvasEvent::FocusLost)) {
                frame.events.insert(0, CanvasEvent::FocusGained);
            }
            for event in &frame.events {
                match event {
                    CanvasEvent::FocusLost => replay_focus_lost = true,
                    CanvasEvent::FocusGained => replay_focus_lost = false,
                    _ => {}
                }
            }
            let fixture_despawn_key = scripted && frame.events.iter().any(|event| matches!(event,
                CanvasEvent::Key { key: KeyCode::W, phase: KeyPhase::Tap | KeyPhase::Down, .. }));
            canvas.apply_frame(app, frame.events, 0.0, &[], None)?;
            if fixture_despawn_key && despawn_drag_fixture_source(&mut app.world) {
                canvas.refresh(app);
                println!("Fixture replay: step={} despawned_id=103", index + 1);
            }
        }
        let virtual_list = frame.checks.iter().any(|check| check.virtual_list.is_some());
        if virtual_list { fixed_steps += u64::from(canvas.tick_fixed_preparing_canvas(app, |app| { presentation.sync_canvas_mask_assets(app); })); }
        for check in frame.checks { check.verify(app, &canvas, &mut presentation, &gpu, options.capture.as_deref())?; }
        let [width, height] = canvas.target_size();
        if frame.observe_stack {
            let mut row = me_ui_bridge::canvas_stack_probe::snapshot(&mut app.world, [width, height], index + 1);
            row["pointer"] = serde_json::json!(me_ui_bridge::canvas_text_overflow_report::TextOverflowEventTrace::take(&mut app.world));
            println!("Canvas stack: {row}");
        }
        if [width, height] != old_size {
            let [old_width, old_height] = old_size;
            println!("Canvas resize: {old_width}x{old_height} -> {width}x{height}");
        }
        if !virtual_list { fixed_steps += u64::from(canvas.tick_fixed_preparing_canvas(app, |app| { presentation.sync_canvas_mask_assets(app); })); }
        crate::action_input::flush(&mut app.world)?;
        if let Some(aspect) = &frame.aspect { aspect_frames.push(aspect.sample(app, &canvas, &mut presentation, &gpu, options, index + 1)?); }
        sample_follow(app, &canvas)?;
        sample_particles(app, fixed_steps)?;
        if scripted { canvas.report_step(app, index + 1); } else { canvas.report_focus(app); }
        sprite_swap(app, &canvas, &mut presentation, index + 1)?;
        if let Some(control) = &mut replay_control {
            let counters = sample_counters(control, index + 1, app, &mut presentation, [width, height])?;
            control.after_step(app, index + 1, fixed_steps, counters, |app, path| {
                let (rgba, _) = presentation.capture(app, &gpu, width, height)?;
                write_png(path, &rgba, width, height)
            })?;
        }
        if report_platformer { platformer_capture::take_script_exceptions(app, &mut script_exceptions); }
    }
    if let Some(control) = &mut replay_control { control.finish()?; }
    advance_offscreen_scene(app, &canvas, &mut presentation)?;
    crate::action_input::flush(&mut app.world)?;
    let [width, height] = canvas.target_size();
    if let Some(dir) = &options.frame_debug_capture {
        presentation.capture_frame_debug(app, &gpu, [width, height], options.replay_step, dir)?;
    }
    if let Some(path) = &options.physics_2d_one_way_report {
        crate::physics_one_way_capture::write(app, path, options.frames)?;
    }
    let mut render_evidence = None;
    if let Some(path) = &options.particle_2d_prewarm_report {
        platformer_capture::write_json(path, &serde_json::json!({ "frames": prewarm_frames }))?;
    }
    if let Some(path) = &options.capture {
        if width == 0 || height == 0 {
            println!("me-player headless capture suspended ({width}x{height})");
        } else {
            let warmup = std::env::var("MENGINE_CAPTURE_WARMUP_FRAMES").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            for _ in 0..warmup {
                let _ = presentation.capture(app, &gpu, width, height)?;
            }
            let (rgba, stats) = presentation.capture(app, &gpu, width, height)?;
            let occ = presentation.flush_occlusion_stats();
            write_png(path, &rgba, width, height)?;
            let scene = app.world.resource::<me_render::ExtractedScene>();
            tilemap_capture::report_adapter(scene, &gpu);
            tilemap_capture::report_frame(scene, &gpu, &stats);
            if probe_animator { AnimatorStepEvents::report(app); }
            animation_capture::report(app, &presentation);
            if let Some(report) = &options.sprite_skin_report {
                animation_capture::report_skin(app, &presentation, &gpu, report, fixed_steps)?;
            }
            presentation::report_particles(app, fixed_steps);
            println!("me-player headless capture OK -> {} ({width}x{height}, draws={}, mean_luma={:.3})", path.display(), stats.draw_count, stats.mean_luma);
            if let Some(g) = stats.frame_2d.geometry {
                println!("Occlusion culling: mode={} occluded={} tested={} view_culled={} camera_cut={} fallback={:?}",
                    occ.mode, occ.occluded_meshes, occ.tested_meshes, g.culled_meshes, occ.camera_cut, occ.fallback_reason);
            }
            let events = app.world.get_resource::<me_physics::PhysicsEvents2D>();
            println!("Player frame evidence: fixed_steps={fixed_steps} world_batches={} world_quads={} collisions={} triggers={}",
                stats.frame_2d.world.batches, stats.frame_2d.world.quads, events.map_or(0, |e| e.collisions.len()), events.map_or(0, |e| e.triggers.len()));
            if report_platformer {
                let probes = platformer_capture::pixel_probes(app, &rgba, [width, height], gpu.device.limits().max_texture_dimension_2d);
                render_evidence = Some((stats, probes));
            }
        }
    }
    if let Some(path) = &options.physics_2d_joints_state {
        physics_joints_capture::write(app, path, fixed_steps, [width, height])?;
    }
    if let Some(path) = &options.particle_2d_collision_report {
        platformer_capture::write_json(path, &serde_json::json!({ "frames": particle_frames }))?;
    }
    if let (Some(path), Some(report)) = (&options.particles_3d_report, particles_3d) {
        report.write(path)?;
        println!("Particle 3D Player report F0..F{fixed_steps} -> {}", path.display());
    }
    if let (Some(path), Some(report)) = (&options.nav_state_report, navigation) {
        report.write(path)?;
        println!("Navigation Player report F0..F{fixed_steps} -> {}", path.display());
    }
    if let (Some(path), Some(report)) = (subemitter_path, subemitters) {
        let file = std::fs::File::create(&path).map_err(|err| format!("create report {}: {err}", path.display()))?;
        serde_json::to_writer_pretty(file, &report).map_err(|err| format!("write report {}: {err}", path.display()))?;
        println!("Particle 2D Player sub-emitter report F0..F{fixed_steps} -> {}", path.display());
    }
    if let Some(path) = &options.camera_follow_report {
        platformer_capture::write_json(path, &serde_json::json!({"samples": follow_samples}))?;
    }
    if report_platformer {
        let mut state = platformer_capture::snapshot(app)?;
        state["script_exceptions"] = serde_json::json!(script_exceptions);
        if let Some((stats, probes)) = render_evidence {
            platformer_capture::add_render_evidence(&mut state, stats.frame_2d, width, height, f64::from(stats.mean_luma) * 255.0);
            state["render"]["pixel_probes"] = probes;
        }
        if let Some(path) = &options.platformer_state_report { platformer_capture::write_json(path, &state)?; }
        println!("Platformer Player state: {state}");
    }
    if let Some(report) = &options.canvas_aspect_report {
        let adapter = gpu.adapter.get_info();
        let document = serde_json::json!({"schema_version": 1, "host": "player", "adapter": format!("{:?} · {}", adapter.backend, adapter.name), "frames": aspect_frames});
        platformer_capture::write_json(report, &document)?;
        println!("AspectRatioFitter Player: {} frames; {}", aspect_frames.len(), report.display());
    }
    if let Some(control) = replay_control { control.queue_exit(&mut app.world)?; }
    Ok(())
}

pub(crate) fn finish_replay_exit(world: &mut me_ecs::World) -> Result<(), String> { replay_counters::finish_exit(world) }
