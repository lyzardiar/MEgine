//! Replay the particle trail fixture in the production Scene and Inspector.

use super::*;
use crate::{headless_particles_2d::{PT2_DT, pt2_fixture}, particle_preview::{self, Playback}};
use me_app::Time;
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_scene::SceneName;
use me_vfx::{ParticleBurst, ParticleRuntime2D, ParticleSystem2D};
use std::time::{Duration, Instant};

mod author;

const EMITTER: &str = "PT2 Emitter";
const STRIP: &str = "ParticlePreview";
const PLAY: &str = "ParticlePreviewPlay";
const STEP: &str = "ParticlePreviewStep";
const RESTART: &str = "ParticlePreviewRestart";
const TIMELINE: &str = "ParticlePreviewTimeline";
const FRAME: &str = "ParticlePreviewFrame";
const DETAILS: &str = "ParticlePreviewDetails";

pub(in crate::headless_particles_2d) fn run(path: &Path) -> Result {
    let output = evidence_dir(path)?;
    let project = output.join("project");
    fs::create_dir_all(project.join("assets/scenes"))?;
    let contract: Contract = serde_json::from_slice(&fs::read(Path::new(super::super::PACK).join("contract.json"))?)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let adapter = gpu.adapter.get_info();
    let mut probe = Probe { editor: Editor::new(project, output.clone(), contract, gpu)?, input: EditorInputController::default(),
        size: SIZES[0], prefix: "pt2".into(), frames: Vec::new(), checks: Vec::new() };
    probe.record("PT2-U01/U04 Scene layout, fixed-step transport and toolbar", Probe::pt2_transport);
    probe.record("PT2-U06 production budget and full Details", Probe::pt2_full_budget);
    probe.record("PT2-U07 Rendering sort and blend", Probe::pt2_sort_blend);
    for width in [360.0, WIDTH] {
        probe.prefix = format!("pt2-{width}px");
        probe.record("PT2-U01/U02/U03/U05 Inspector route and archive", |p| p.pt2_author(width));
    }
    let failed = probe.checks.iter().filter(|check| check["passed"] == false).count();
    let passed = probe.checks.len() - failed;
    let executable = std::env::current_exe()?;
    let sha256 = crate::headless_physics_3d::evidence::sha256(fs::File::open(executable)?)?;
    let report = json!({ "engine_version": me_project::ENGINE_VERSION, "build_id": me_project::BUILD_ID,
        "editor_sha256": sha256,
        "adapter": { "name": adapter.name, "backend": format!("{:?}", adapter.backend), "vendor": adapter.vendor, "device": adapter.device },
        "dpi_scale": 1, "fixed_dt": PT2_DT, "passed": passed, "failed": failed, "checks": probe.checks, "frames": probe.frames });
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("Particle 2D trails: {passed} passed, {failed} failed");
    require(failed == 0, format!("see {}", output.join("summary.json").display()))
}

impl Probe {
    fn pt2_setup(&mut self, width: f32, config: ParticleSystem2D) -> Entity {
        let editor = &mut self.editor;
        if editor.state.is_playing { editor.state.exit_play_mode(&mut editor.app); }
        editor.state.new_2d_scene(&mut editor.app);
        editor.state.apply_layout(EditorLayout::Default);
        editor.state.show_activity_bar = false;
        editor.app.world.resource_mut::<Time>().fixed_dt = PT2_DT as f32;
        let entity = editor.app.world.spawn((SceneName(EMITTER.into()), LocalTransform::default(), WorldTransform::IDENTITY, config)).id();
        editor.state.select_entity(Some(entity), &editor.app);
        self.input = EditorInputController::default();
        self.set_inspector_width(width);
        self.pt2_sync(Instant::now());
        entity
    }

    fn pt2_sync(&mut self, now: Instant) { particle_preview::sync(&mut self.editor.state, &mut self.editor.app, now); }

    fn pt2_click(&mut self, name: &str) -> Result {
        let tree = self.tree();
        self.click(&tree, name)
    }

    fn pt2_submit_frame(&mut self, target: u32) -> Result {
        self.pt2_click(FRAME)?;
        self.key(KeyCode::Digit1, false, Some(&target.to_string()));
        self.key(KeyCode::Enter, false, None);
        Ok(())
    }

    fn pt2_wait(&mut self, target: u64, now: Instant) -> Result {
        for _ in 0..200 {
            self.pt2_sync(now);
            let p = &self.editor.state.particle_preview;
            if p.frame() == target && p.playback() == Playback::Paused { return Ok(()); }
        }
        Err(format!("PT2 seek did not complete: expected paused F{target}").into())
    }

    fn pt2_draw(&mut self) -> Result<me_render::particle_2d_frame::ParticleDrawFrame2D> {
        let tree = self.tree();
        let editor = &mut self.editor;
        let paint = editor.compositor.collect_ui_paint(&tree);
        let (scene, _, _) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
        scene.map(|(scene, _, _)| scene.particle_draws_2d).ok_or_else(|| "missing PT2 prepared Scene draw".into())
    }

    fn pt2_segments(&mut self) -> Result<usize> {
        Ok(self.pt2_draw()?.trail_segments())
    }

    fn pt2_snapshot(&mut self) -> Result<Value> {
        let state = &self.editor.state;
        let p = &state.particle_preview;
        let (sim, key) = p.sampled_emitter(state.selected.ok_or("PT2 emitter not selected")?).ok_or("missing PT2 completed emitter")?;
        let points = sim.trails(key).map_or_else(Vec::new, |trails| trails.particles().map(|trail| json!({
            "ordinal": trail.ordinal, "points": trail.points.map(|p| (p.completed_step, p.center.to_array())).collect::<Vec<_>>(),
        })).collect());
        let stats = sim.trail_stats();
        let quads = particle_preview::scene_quads(state, &self.editor.app, 0).map_or(0, |draw| draw.quads.len());
        let (frame, seed) = (p.frame(), p.seed());
        Ok(json!({ "frame": frame, "seed": seed, "retained": stats.retained_points, "dropped": stats.points_dropped_budget,
            "quads": quads, "segments": self.pt2_segments()?, "histories": points }))
    }

    pub(super) fn pt2_transport(&mut self) -> Result<Value> {
        self.pt2_setup(WIDTH, pt2_fixture());
        let now = Instant::now();
        let author = self.editor.snapshot();
        let history = self.editor.history();
        let dirty = self.editor.state.scene_dirty;
        let camera = self.editor.state.cam_target;
        self.pt2_click(DETAILS)?;
        let ready = self.tree();
        let scene = rect(&ready, "scene_view")?;
        let strip = rect(&ready, STRIP)?;
        require(scene.width == WIDTH && strip.width == WIDTH
            && self.editor.state.particle_preview.trail_stats().is_none()
            && !text_lines(&ready, "ParticlePreview::Details", strip)?.join(" ").contains("Trail "), "Ready exposed a trail session or the Scene missed 200 px")?;
        self.pt2_click(PLAY)?;
        self.pt2_sync(now);
        self.pt2_click(PLAY)?;
        let mut frames = vec![self.pt2_snapshot()?];
        require(frames[0]["frame"] == 0 && frames[0]["seed"] == 7 && frames[0]["retained"] == 0
            && frames[0]["quads"] == 0 && frames[0]["segments"] == 0, "PT2 F0 differs from empty session")?;
        let mut f3_image = None;
        for expected in 1..=4 {
            self.pt2_click(STEP)?;
            let frame = self.pt2_snapshot()?;
            require(frame["frame"] == expected && frame["seed"] == 7 && frame["quads"] == 1
                && frame["retained"] == expected.min(3) && frame["dropped"] == 0 && frame["segments"] == expected.min(3) - 1,
                format!("unexpected PT2 F{expected}: {frame}"))?;
            if expected == 3 {
                let image = self.editor.scene_preview()?;
                self.pt2_sync(now + Duration::from_secs(2));
                require(self.pt2_snapshot()? == frame && self.editor.scene_preview()? == image, "Pause changed the completed F3")?;
                f3_image = Some(image);
            }
            frames.push(frame);
        }
        self.pt2_click(RESTART)?;
        require(self.pt2_snapshot()? == frames[0], "Restart did not replay F0")?;
        self.pt2_submit_frame(1)?;
        self.pt2_wait(1, now)?;
        require(self.pt2_snapshot()? == frames[1], "Scrub did not recreate F1")?;
        self.pt2_submit_frame(3)?;
        require(self.editor.state.particle_preview.playback() == Playback::Seeking(3) && self.pt2_snapshot()? == frames[1],
            "in-flight seek replaced completed F1 data")?;
        self.pt2_wait(3, now)?;
        let image = f3_image.ok_or("missing PT2 initial F3 capture")?;
        require(self.pt2_snapshot()? == frames[3] && self.editor.scene_preview()? == image, "Scrub did not recreate F3")?;

        let mut focus = Vec::new();
        for (shift, id) in [(false, DETAILS), (false, PLAY), (false, STEP), (false, RESTART), (false, TIMELINE), (false, FRAME), (true, TIMELINE)] {
            self.key(KeyCode::Tab, shift, None);
            let tree = self.tree();
            require(focused(&tree, STRIP)? == id, format!("PT2 Scene Tab missed {id}"))?;
            focus.push(json!({ "control": id, "shift": shift, "center_hit": hit(&tree, id)? }));
        }
        self.key(KeyCode::Home, false, None);
        self.pt2_wait(0, now)?;
        require(self.pt2_snapshot()? == frames[0], "timeline Home did not restore F0")?;
        self.pt2_submit_frame(3)?;
        self.pt2_wait(3, now)?;
        let tree = self.tree();
        let strip = rect(&tree, STRIP)?;
        let details = text_lines(&tree, "ParticlePreview::Details", strip)?;
        let detail = details.join(" ");
        require(detail.contains("Trail points: 3 / 65,536") && detail.contains("Trail samples dropped: 0"), format!("unexpected F3 Details: {details:?}"))?;
        let controls = [PLAY, STEP, RESTART, TIMELINE, FRAME, DETAILS];
        let hits: Vec<_> = controls.into_iter().map(|name| -> Result<Value> {
            let control = rect(&tree, name)?;
            visible(&tree, node(&tree, name)?, strip)?;
            Ok(json!({ "control": name, "rect": bounds(control), "center_hit": hit(&tree, name)? }))
        }).collect::<Result<_>>()?;
        require(rect(&tree, PLAY)?.y < rect(&tree, TIMELINE)?.y && rect(&tree, FRAME)?.y == rect(&tree, TIMELINE)?.y,
            "200 px timeline and frame input are not below the transport")?;
        self.shot(&tree, "pt2-paused-f3")?;

        self.pt2_click("PlayButton")?;
        require(self.editor.state.particle_preview.playback() == Playback::Suspended && self.editor.state.particle_preview.trail_stats().is_none()
            && particle_preview::scene_quads(&self.editor.state, &self.editor.app, 0).is_none(), "toolbar Play did not suspend local resources")?;
        self.pt2_click("PauseButton")?;
        require(self.editor.state.is_paused, "toolbar Pause did not pause global Play")?;
        let mut global_frames = Vec::new();
        for (step, expected) in frames.iter().enumerate() {
            if step > 0 { self.pt2_click("StepButton")?; }
            let slot = self.editor.slot();
            let (image, draws) = self.editor.compositor.capture_game_with_particles(&mut self.editor.app, &mut self.editor.state, slot)?;
            let render = self.editor.compositor.freeze_game_capture(&mut self.editor.app, &mut self.editor.state, slot)?;
            let sample = me_scene::particle_subemitter_evidence::trails::sample(&self.editor.app.world, render.report(), image.as_raw())?;
            let draw = draws.first().ok_or("missing global PT2 emitter")?;
            let runtime = self.editor.app.world.resource::<ParticleRuntime2D>().simulation();
            let histories: Vec<_> = runtime.trails(draw.entity.to_bits()).ok_or("missing global PT2 histories")?.particles().map(|trail| json!({
                "ordinal": trail.ordinal, "points": trail.points.map(|p| (p.completed_step, p.center.to_array())).collect::<Vec<_>>(),
            })).collect();
            let actual = serde_json::to_value(sample)?;
            require(draw.frame == step as u64 && draw.seed == Some(7) && Some(&histories) == expected["histories"].as_array()
                && actual["quads"] == expected["quads"] && actual["segments"] == expected["segments"]
                && actual["retained"] == expected["retained"] && actual["dropped"] == expected["dropped"], format!("global Play disagrees with Scene at F{step}: {actual}"))?;
            global_frames.push(actual);
        }
        self.pt2_click("PlayButton")?;
        self.pt2_sync(now);
        require(self.editor.state.particle_preview.playback() == Playback::Paused && self.pt2_snapshot()? == frames[3]
            && !self.editor.app.world.contains_resource::<ParticleRuntime2D>() && self.editor.scene_preview()? == image,
            "Stop did not restore paused F3 and release Play runtime")?;
        require(self.editor.history() == history && self.editor.snapshot() == author && self.editor.state.scene_dirty == dirty
            && self.editor.state.cam_target == camera && self.input.active_drag.is_none(), "Scene transport changed authoring or viewport navigation")?;
        Ok(json!({ "scene": bounds(scene), "strip": bounds(strip), "center_hits": hits, "focus": focus, "f3_details": details, "frames": frames,
            "f3_scene_rgba_blake3": blake3::hash(image.as_raw()).to_hex().to_string(),
            "global_step": global_frames[1]["emitters"][0]["step"], "global_frames": global_frames,
            "history_before_after": [history, self.editor.history()], "dirty_before_after": [dirty, self.editor.state.scene_dirty] }))
    }

    fn pt2_full_budget(&mut self) -> Result<Value> {
        let mut config = pt2_fixture();
        config.duration = 130.0 * PT2_DT;
        config.lifetime = [130.0 * PT2_DT; 2];
        config.max_particles = 1025;
        config.bursts = vec![ParticleBurst { time_seconds: 0.0, count: 1024 }, ParticleBurst { time_seconds: 64.0 * PT2_DT, count: 1 }];
        config.trails.as_mut().unwrap().max_points_per_particle = 64;
        self.pt2_setup(WIDTH, config);
        self.pt2_click(DETAILS)?;
        let now = Instant::now();
        let mut observed = Vec::new();
        for (frame, dropped) in [(64, 0), (65, 1)] {
            self.pt2_submit_frame(frame)?;
            self.pt2_wait(u64::from(frame), now)?;
            let stats = self.editor.state.particle_preview.trail_stats().ok_or("missing full-budget snapshot")?;
            require((stats.retained_points, stats.points_dropped_budget) == (65_536, dropped), format!("unexpected PT2 budget at F{frame}: {stats:?}"))?;
            let tree = self.tree();
            let strip = rect(&tree, STRIP)?;
            let details = text_lines(&tree, "ParticlePreview::Details", strip)?;
            let text = details.join(" ");
            require(text.contains("Trail points: 65536 / 65,536") && text.contains(&format!("Trail samples dropped: {dropped}"))
                && text.contains("Trail point budget full"), format!("incomplete full-budget Details: {details:?}"))?;
            observed.push(json!({ "frame": frame, "retained": stats.retained_points, "dropped": dropped, "strip": bounds(strip), "details": details }));
        }
        Ok(json!(observed))
    }
}
