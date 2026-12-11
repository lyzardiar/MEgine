//! Offscreen acceptance using the Editor's scene, Play and viewport paths.

use crate::compositor::EditorCompositor;
use crate::keyboard::EditorKeyInput;
use crate::particle_preview::{self, Playback};
use crate::state::{EditorState, GameAspect};
use image::RgbaImage;
use me_app::{App, Time};
use me_asset::AssetMeta;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{RenderPipelineAsset, particle_2d_frame::ParticleEmitterDrawStats2D};
use me_scene::{SceneAsset, SceneName, SceneOp, TransactionBatch, TransactionLog, capture_scene_document, transaction::ParticleEdit};
use me_ui::{DockNode, DockTab, UiRect, paint::{PaintOutput, ViewportSlotRect}};
use me_vfx::{ParticleQuad2D, ParticleRuntime2D, ParticleSeed, ParticleSystem2D};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, sync::Arc, time::{Duration, Instant}};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

mod inspector_capture;
mod lighting_matrix;
mod noise;
mod limit_velocity;
mod narrow;
mod prewarm;
#[path = "headless_particles_2d_collision.rs"]
mod collision;
mod subemitters;

pub(crate) const PT2_DT: f64 = 1.0 / 60.0;

pub(crate) fn pt2_fixture() -> ParticleSystem2D {
    use me_vfx::{ParticleBurst, ParticleColorKey, ParticleSeed, ParticleTrails2D};
    ParticleSystem2D {
        seed: ParticleSeed::Fixed(7), duration: 16.0 * PT2_DT, looping: false, rate_per_second: 0.0,
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }], direction_degrees: [0.0; 2],
        start_speed: [60.0; 2], lifetime: [8.0 * PT2_DT; 2], start_size: [0.25; 2], start_color: [1.0; 4],
        trails: Some(ParticleTrails2D { max_points_per_particle: 3, min_vertex_distance: 0.0, width: 0.5,
            color_gradient: vec![ParticleColorKey { t: 0.0, value: [0.0, 0.0, 1.0, 0.0] }, ParticleColorKey { t: 1.0, value: [0.0, 0.0, 1.0, 0.5] }] }),
        ..Default::default()
    }
}

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
type Sample = ([u32; 2], [u8; 4]);
const PACK: &str = "assets/particles-2d";
const EVIDENCE: &str = "tmp/docs-artifacts";
const MAIN_FRAMES: [u64; 8] = [0, 1, 2, 3, 4, 5, 6, 10];
const MAIN: &str = "MainEmitter";

#[derive(Deserialize)]
struct Contract {
    camera: Camera,
    tolerance: Tolerance,
    seed7_shape_samples: [f32; 2],
    frames: BTreeMap<String, ExpectedFrame>,
}

#[derive(Deserialize)]
struct Camera {
    size: [u32; 2],
    format: String,
    orthographic_half_height: f32,
}

#[derive(Deserialize)]
struct Tolerance {
    channel: u8,
    world_units: f32,
}

#[derive(Deserialize)]
struct ExpectedFrame {
    emitters: BTreeMap<String, Emitter>,
    samples: Vec<Sample>,
    clear: Option<[u8; 4]>,
    scanline_width: Option<(u32, [u8; 4], usize)>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
struct Emitter {
    seed: Option<u32>,
    requested: u64,
    spawned: u64,
    expired: u64,
    dropped_capacity: u64,
    alive: usize,
    quads: usize,
    first_ordinal: Option<u64>,
    last_ordinal: Option<u64>,
}

impl From<ParticleEmitterDrawStats2D> for Emitter {
    fn from(draw: ParticleEmitterDrawStats2D) -> Self {
        let [first_ordinal, last_ordinal] = draw.alive_ordinals.map_or([None; 2], |ordinals| ordinals.map(Some));
        let stats = draw.stats;
        Self { seed: draw.seed, requested: stats.requested, spawned: stats.spawned, expired: stats.expired, dropped_capacity: stats.dropped_capacity,
            alive: stats.alive, quads: draw.quads, first_ordinal, last_ordinal }
    }
}

pub(crate) fn run_cli(args: &[String]) -> bool {
    let Some(result) = run_if_requested(args).or_else(|| crate::headless_particles_2d_flipbook::run_if_requested(args)) else { return false; };
    if let Err(error) = result {
        eprintln!("2D particle verification failed: {error}");
        std::process::exit(1);
    }
    true
}

fn run_if_requested(args: &[String]) -> Option<Result> {
    if let Some(index) = args.iter().position(|arg| arg == "--verify-particles-2d-subemitters") {
        return Some(subemitters::run_requested(args, index));
    }
    let index = args.iter().position(|arg| matches!(arg.as_str(), "--verify-particles-2d" | "--verify-particle-lighting-2d" | "--verify-particles-2d-collision" | "--verify-particles-2d-noise" | "--verify-particles-2d-narrow" | "--verify-particles-2d-prewarm" | "--verify-particles-2d-ring-buffer" | "--verify-particles-2d-limit-velocity"))?;
    let flag = &args[index];
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{flag} requires --nographics"))?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).ok_or_else(|| format!("expected {flag} <output directory>"))?.clone();
        let pt2_only = args.iter().any(|arg| arg == "--pt2");
        if pt2_only { require(matches!(flag.as_str(), "--verify-particles-2d" | "--verify-particles-2d-narrow"), "--pt2 requires a particle 2D or narrow verification entry")?; }
        let limit_only = args.iter().any(|arg| arg == "--plv");
        if limit_only { require(flag == "--verify-particles-2d-narrow" && !pt2_only, "--plv selects the Limit Velocity narrow verification")?; }
        let verify = match flag.as_str() {
            _ if pt2_only => narrow::run_pt2,
            _ if limit_only => narrow::run_limit_velocity,
            "--verify-particle-lighting-2d" => lighting_matrix::run,
            "--verify-particles-2d-collision" => collision::run,
            "--verify-particles-2d-noise" => noise::run,
            "--verify-particles-2d-limit-velocity" => limit_velocity::run,
            "--verify-particles-2d-narrow" => narrow::run,
            "--verify-particles-2d-prewarm" => prewarm::run,
            "--verify-particles-2d-ring-buffer" => narrow::ring_buffer::run,
            _ => verify,
        };
        std::thread::Builder::new().name("particles-2d-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output)).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Particle 2D verification thread panicked")??;
        Ok(())
    })())
}

fn require(condition: bool, message: impl Into<String>) -> Result { if condition { Ok(()) } else { Err(message.into().into()) } }

fn evidence_dir(output: &Path) -> Result<PathBuf> {
    let root = std::env::current_dir()?;
    let evidence = root.join(EVIDENCE);
    let output = std::path::absolute(output)?;
    require(output.starts_with(&evidence) && output != evidence && !output.components().any(|component| matches!(component, std::path::Component::ParentDir)),
        format!("output must be a subdirectory of {EVIDENCE}"))?;
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    let evidence = evidence.canonicalize()?;
    require(output.starts_with(&evidence) && output != evidence, format!("output resolves outside {EVIDENCE}"))?;
    Ok(output)
}

fn verify(output: &Path) -> Result {
    let root = std::env::current_dir()?;
    let pt2_output = output.join("pt2");
    let output = evidence_dir(output)?;
    let project = output.join("project");
    fs::create_dir(&project)?;
    crate::headless_canvas::copy_fixture(&root.join(PACK).join("scenes"), &project.join(PACK).join("scenes"))?;
    for folder in ["assets/tilemap-grid/Tiles", "assets/tilemap-grid/Textures"] {
        crate::headless_canvas::copy_fixture(&root.join(folder), &project.join(folder))?;
    }
    let contract: Contract = serde_json::from_slice(&fs::read(root.join(PACK).join("contract.json"))?)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let adapter = gpu.adapter.get_info();
    let mut editor = Editor::new(project, output.clone(), contract, gpu)?;
    let mut cases = Vec::new();
    let mut run = |name: &str, result: Result| {
        let error = result.err().map(|error| error.to_string());
        println!("Particle 2D Editor {name}: {}", error.as_deref().unwrap_or("passed"));
        cases.push(json!({ "name": name, "passed": error.is_none(), "error": error }));
    };
    run("PT2 Scene and Inspector replay", narrow::run_pt2(&pt2_output));
    run("Main save/reopen, Scene preview, Game Play/Pause/Step/Stop", editor.main_scene());
    run("Seed8 F1 and F5", editor.variant("Seed8", &[1, 5]));
    run("Blend ordered Alpha/Additive", editor.variant("Blend", &[1]));
    run("Blend swapped Alpha", editor.variant("BlendSwapped", &[1]));
    run("Tilemap, Alpha particle, Sprite, Additive particle", editor.variant("Mixed", &[1]));
    run("Transparent Additive target alpha", editor.variant("Transparent", &[1]));
    run("OldestFirst and YoungestFirst", editor.variant("Sort", &[2]));
    run("Local and World after parent movement", editor.space());
    let passed = cases.iter().filter(|case| case["passed"] == true).count();
    let failed = cases.len() - passed;
    let report = json!({
        "engine_version": me_project::ENGINE_VERSION, "build_id": me_project::BUILD_ID,
        "adapter": { "name": adapter.name, "backend": format!("{:?}", adapter.backend), "vendor": adapter.vendor, "device": adapter.device },
        "size": editor.contract.camera.size, "format": editor.contract.camera.format,
        "passed": passed, "failed": failed, "cases": cases,
    });
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("Particle 2D Editor: {passed} passed, {failed} failed");
    require(failed == 0, "see Particle 2D Editor summary.json")
}

struct Editor {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
    gpu: Arc<GpuDevice>,
    output: PathBuf,
    contract: Contract,
}

impl Editor {
    fn new(project: PathBuf, output: PathBuf, contract: Contract, gpu: Arc<GpuDevice>) -> Result<Self> {
        let [width, height] = contract.camera.size;
        let target = OffscreenCaptureTarget::new(&gpu, width, height);
        require(format!("{:?}", target.format) == contract.camera.format, "unexpected Editor offscreen format")?;
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        let mut state = EditorState::for_project(project.clone(), project.join("assets"));
        state.game_aspect = GameAspect::Free;
        state.game_maximize_on_play = false;
        state.show_grid = false;
        state.show_gizmos = false;
        let mut app = crate::build_editor_app(true);
        app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        Ok(Self { app, state, compositor, gpu, output, contract })
    }

    fn open(&mut self, name: &str) -> Result<PathBuf> {
        if self.state.is_playing { self.state.exit_play_mode(&mut self.app); }
        let path = self.state.project_root.join(PACK).join("scenes").join(format!("{name}.mscene.ron"));
        self.state.open_scene_document(&path, &mut self.app)?;
        self.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
        Ok(path)
    }

    fn save_reopen(&mut self, name: &str, expected_emitters: usize) -> Result {
        let path = self.open(name)?;
        let meta = AssetMeta::sidecar_path(&path);
        let sidecar = fs::read(&meta)?;
        let before = self.snapshot();
        let count = self.app.world.query::<&ParticleSystem2D>().iter(&self.app.world).count();
        require(count == expected_emitters, format!("{name}: loaded {count} of {expected_emitters} authored emitters"))?;
        self.state.save_current_scene(&mut self.app);
        let saved = me_scene::load_scene_ron(&path)?;
        require(saved == before && !self.state.scene_dirty && fs::read(&meta)? == sidecar, format!("{name}: saved scene or sidecar changed"))?;
        self.open(name)?;
        require(self.snapshot() == before && fs::read(&meta)? == sidecar, format!("{name}: reopening changed the scene or sidecar"))
    }

    fn entity(&mut self, name: &str) -> Result<Entity> {
        self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world)
            .find_map(|(entity, label)| (label.0 == name).then_some(entity)).ok_or_else(|| format!("missing entity {name}").into())
    }

    fn select(&mut self, name: &str) -> Result<Entity> {
        let entity = self.entity(name)?;
        self.state.select_entity(Some(entity), &self.app);
        Ok(entity)
    }

    fn snapshot(&mut self) -> SceneAsset {
        let name = self.state.active_scene_name.trim_end_matches(".mscene.ron");
        capture_scene_document(&mut self.app.world, name)
    }

    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn slot(&self) -> UiRect {
        let [width, height] = self.contract.camera.size;
        UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 }
    }

    fn game(&mut self) -> Result<(RgbaImage, BTreeMap<String, Emitter>)> {
        let slot = self.slot();
        let (image, stats) = self.compositor.capture_game_with_particles(&mut self.app, &mut self.state, slot)?;
        let mut emitters = BTreeMap::new();
        for draw in stats {
            let name = self.app.world.get::<SceneName>(draw.entity).ok_or("unnamed emitter in Game")?;
            require(emitters.insert(name.0.clone(), draw.into()).is_none(), format!("duplicate emitter name {}", name.0))?;
        }
        Ok((image, emitters))
    }

    fn game_frame(&mut self, name: &str, frame: u64, suffix: &str) -> Result<(RgbaImage, BTreeMap<String, Emitter>)> {
        let key = format!("{name}-f{frame}");
        let label = format!("{key}{suffix}");
        let actual_steps = self.app.world.resource::<Time>().frame_count;
        require(self.state.is_playing && actual_steps == frame, format!("{label}: Play advanced to {actual_steps}"))?;
        let (image, emitters) = self.game()?;
        let expected = self.contract.frames.get(&key).ok_or_else(|| format!("missing frame contract {key}"))?;
        let size = self.contract.camera.size;
        require(image.dimensions() == (size[0], size[1]), format!("{label}: capture is {:?}", image.dimensions()))?;
        let samples: Vec<Sample> = expected.samples.iter().map(|&(at, _)| (at, image.get_pixel(at[0], at[1]).0)).collect();
        let near = |actual: [u8; 4], expected: [u8; 4]| actual.into_iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= self.contract.tolerance.channel);
        let scanline_width = expected.scanline_width.map(|(y, rgba, _)| (0..size[0]).filter(|&x| near(image.get_pixel(x, y).0, rgba)).count());
        let off_clear = expected.clear.map(|clear| image.pixels().filter(|pixel| pixel.0 != clear).count());
        image.save(self.output.join(format!("{label}.png")))?;
        let report = json!({ "scene": name, "frame": actual_steps, "emitters": emitters, "samples": samples, "scanline_width": scanline_width, "off_clear": off_clear });
        fs::write(self.output.join(format!("{label}.json")), serde_json::to_vec_pretty(&report)?)?;
        require(emitters == expected.emitters, format!("{label}: emitter stats {emitters:?}, expected {:?}", expected.emitters))?;
        for ((at, actual), (_, wanted)) in samples.into_iter().zip(&expected.samples) {
            require(near(actual, *wanted), format!("{label}: pixel {at:?} is {actual:?}, expected {wanted:?}"))?;
        }
        require(scanline_width == expected.scanline_width.map(|(_, _, width)| width), format!("{label}: scanline width {scanline_width:?}"))?;
        require(off_clear.unwrap_or(0) == 0, format!("{label}: {off_clear:?} pixels differ from clear"))?;
        println!("Particle 2D Editor {label}: {} emitters, {} submitted Quads", emitters.len(), emitters.values().map(|value| value.quads).sum::<usize>());
        Ok((image, emitters))
    }

    fn scene_preview(&mut self) -> Result<RgbaImage> {
        let [width, height] = self.contract.camera.size;
        let target = OffscreenCaptureTarget::new(&self.gpu, width, height);
        let mut paint = PaintOutput::default();
        paint.viewports.push(ViewportSlotRect { view_id: 0, rect: self.slot() });
        let (scene, _, _) = self.compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let (scene, w, h) = scene.ok_or("Scene viewport unavailable")?;
        let overlay = crate::overlay_cfg(&self.app, &self.state);
        self.compositor.render_frame(&[(0, &scene, w, h)], overlay, false, &paint, &target.view, [width, height]);
        RgbaImage::from_raw(width, height, target.readback_rgba8(&self.gpu)?).ok_or_else(|| "invalid Scene readback dimensions".into())
    }

    fn preview_control(&mut self, name: &str) -> Result {
        let tree = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 900.0);
        let rect = crate::controls_ctx::find_named_rect(&tree, name).ok_or_else(|| format!("preview control {name} is unavailable"))?;
        let at = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
        require(crate::controls_ctx::hover_name(&tree, at[0], at[1]) == name, format!("preview control {name} is obstructed"))?;
        require(particle_preview::input::pointer(&mut self.state, &mut self.app, &tree, at, MouseButton::Left, ElementState::Pressed), format!("{name} did not consume input"))?;
        particle_preview::input::pointer(&mut self.state, &mut self.app, &tree, at, MouseButton::Left, ElementState::Released);
        Ok(())
    }

    fn scrub(&mut self, frame: u64, key: KeyCode, now: Instant) -> Result {
        self.preview_control("ParticlePreviewFrame")?;
        let text = frame.to_string();
        for (code, text) in [(key, Some(text.as_str())), (KeyCode::Enter, None)] {
            let input = EditorKeyInput { code: Some(code), pressed: true, repeat: false, text };
            require(particle_preview::input::key(&mut self.state, input, [false; 3]), format!("preview Scrub did not consume {code:?}"))?;
        }
        for _ in 0..8 {
            particle_preview::sync(&mut self.state, &mut self.app, now);
            if self.state.particle_preview.playback() == Playback::Paused && self.state.particle_preview.frame() == frame { break; }
        }
        require(self.state.particle_preview.playback() == Playback::Paused && self.state.particle_preview.frame() == frame, format!("preview did not Scrub to F{frame}"))
    }

    fn main_scene(&mut self) -> Result {
        self.save_reopen("Main", 3)?;
        self.select("EditProbe")?;
        for x in [1.0, 2.0] {
            self.state.edit_selected_transform(&mut self.app, |transform| transform.translation[0] = x, "Edit non-rendering probe");
        }
        require(self.state.undo(&mut self.app).is_some() && self.history() == (1, 1) && self.state.scene_dirty, "edit transaction setup failed")?;
        self.select(MAIN)?;
        self.state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new("scene_view", "Scene", false)], active: 0 };
        self.state.dock.maximized = None;
        self.state.scene_is_2d = true;
        self.state.cam_target = Vec3::ZERO;
        self.state.cam_distance = self.contract.camera.orthographic_half_height / 0.45;
        let before = self.snapshot();
        self.app.tick_edit_only();
        let now = Instant::now();
        particle_preview::sync(&mut self.state, &mut self.app, now);
        let inactive_scene = self.scene_preview()?;
        self.preview_control("ParticlePreviewPlay")?;
        particle_preview::sync(&mut self.state, &mut self.app, now);
        particle_preview::sync(&mut self.state, &mut self.app, now + Duration::from_millis(51));
        self.preview_control("ParticlePreviewPlay")?;
        self.check_preview_f3()?;
        let preview = self.scene_preview()?;
        require(preview != inactive_scene, "F3 preview did not draw in Scene")?;
        preview.save(self.output.join("Preview-f3.png"))?;
        self.scrub(1, KeyCode::Digit1, now)?;
        let preview_f1 = self.scene_preview()?;
        require(preview_f1 != inactive_scene && preview_f1 != preview, "Scrub F1 did not change the Scene particles")?;
        preview_f1.save(self.output.join("Preview-f1.png"))?;
        self.scrub(3, KeyCode::Digit3, now)?;
        self.check_preview_f3()?;
        require(self.scene_preview()? == preview, "Scrub F3 changed the paused preview image")?;
        let (edit_game, edit_rows) = self.game()?;
        require(edit_rows.is_empty() && edit_game.pixels().all(|pixel| pixel.0 == [0, 0, 0, 255]), "independent Scene preview leaked into Edit Game")?;
        edit_game.save(self.output.join("Edit-game.png"))?;

        self.state.enter_play_mode(&mut self.app);
        require(self.state.particle_preview.playback() == Playback::Suspended, "Play did not suspend the independent preview")?;
        let (play_f0, _) = self.game_frame("Main", 0, "")?;
        require(play_f0 == edit_game, "Play F0 differs from the empty Edit Game")?;
        let mut first = None;
        let mut previous = 0;
        for frame in MAIN_FRAMES.into_iter().skip(1) {
            for _ in previous..frame { self.state.step_play_frame(&mut self.app); }
            let current = self.game_frame("Main", frame, "")?;
            self.main_geometry(frame)?;
            if frame == 1 { first = Some(current.clone()); }
            if frame == 3 {
                self.state.toggle_pause(); // Step pauses automatically. Resume, then invoke the Pause action.
                self.state.toggle_pause();
                for _ in 0..3 { self.app.tick_edit_only(); }
                require(self.state.is_paused && self.game_frame("Main", 3, "-paused")? == current, "Pause changed F3 stats or pixels")?;
            }
            previous = frame;
        }
        self.mutate_play()?;
        self.state.exit_play_mode(&mut self.app);
        let main = self.entity(MAIN)?;
        require(!self.state.is_playing && self.state.scene_dirty && self.history() == (1, 1) && self.state.selected == Some(main) && self.snapshot() == before,
            "Stop did not restore scene, selection, dirty flag or Undo/Redo")?;
        self.check_preview_f3()?;
        require(self.scene_preview()? == preview, "Stop did not restore paused F3 pixels")?;
        require(self.game()? == (edit_game, BTreeMap::new()), "Stop left runtime particles in Edit Game")?;
        self.state.enter_play_mode(&mut self.app);
        self.game_frame("Main", 0, "-replay")?;
        self.state.step_play_frame(&mut self.app);
        require(Some(self.game_frame("Main", 1, "-replay")?) == first, "same seed Play replay changed F1")?;
        self.state.exit_play_mode(&mut self.app);
        let probe = self.entity("EditProbe")?;
        for (x, redo) in [(0.0, false), (1.0, true), (2.0, true)] {
            let label = if redo { self.state.redo(&mut self.app) } else { self.state.undo(&mut self.app) };
            let pose = self.app.world.get::<LocalTransform>(probe).ok_or("missing restored EditProbe pose")?;
            require(label.is_some() && pose.translation[0] == x, format!("restored Undo/Redo did not move EditProbe to {x}"))?;
        }
        println!("Particle 2D preview: seed=7, paused F3, Scrub F1/F3, Stop restored preview and transaction history");
        Ok(())
    }

    fn check_preview_f3(&self) -> Result {
        let preview = &self.state.particle_preview;
        let actual = preview.stats();
        let expected = &self.contract.frames["Main-f3"].emitters[MAIN];
        let quads = particle_preview::scene_quads(&self.state, &self.app, 0).map_or(0, |draw| draw.quads.len());
        require(preview.playback() == Playback::Paused && preview.frame() == 3 && preview.seed() == expected.seed && quads == expected.quads
            && (actual.requested, actual.spawned, actual.expired, actual.dropped_capacity, actual.alive)
                == (expected.requested, expected.spawned, expected.expired, expected.dropped_capacity, expected.alive),
            format!("paused F3 preview did not match Main statistics: {actual:?}, quads={quads}"))
    }

    fn mutate_play(&mut self) -> Result {
        let entity = self.entity(MAIN)?;
        self.state.edit_selected_transform(&mut self.app, |transform| transform.translation[0] = 3.0, "Runtime pose");
        let mut config = self.app.world.get::<ParticleSystem2D>(entity).ok_or("missing Play emitter")?.clone();
        config.seed = ParticleSeed::Fixed(99);
        let op = SceneOp::EditParticle2D { entity_bits: entity.to_bits(), edit: ParticleEdit::Replace(Box::new(config)) };
        require(self.state.commit_tx(&mut self.app, TransactionBatch { label: "Runtime seed".into(), ops: vec![op] }).is_some(), "Play seed edit was rejected")?;
        let pose = self.app.world.get::<LocalTransform>(entity).ok_or("missing Play pose")?;
        let config = self.app.world.get::<ParticleSystem2D>(entity).ok_or("missing Play config")?;
        require(pose.translation[0] == 3.0 && config.seed == ParticleSeed::Fixed(99), "Play edits did not take effect")
    }

    fn quads(&mut self, name: &str) -> Result<Vec<ParticleQuad2D>> {
        let entity = self.entity(name)?;
        let runtime = self.app.world.get_resource::<ParticleRuntime2D>().ok_or("missing Play particle runtime")?;
        Ok(runtime.simulation().quads(entity.to_bits()))
    }

    fn position(&mut self, name: &str, ordinal: u64, center: [f32; 3], edge: f32) -> Result {
        let quads = self.quads(name)?;
        let quad = quads.iter().find(|quad| quad.ordinal == ordinal).ok_or_else(|| format!("{name} missing ordinal {ordinal}"))?;
        let tolerance = self.contract.tolerance.world_units;
        require((quad.center - Vec3::from_array(center)).abs().max_element() <= tolerance && (quad.edge_x.length() - edge).abs() <= tolerance
            && (quad.edge_y.length() - edge).abs() <= tolerance, format!("{name} ordinal {ordinal}: center {:?}, edge {:?}", quad.center, quad.edge_x))
    }

    fn main_geometry(&mut self, frame: u64) -> Result {
        match frame {
            1 => {
                self.position(MAIN, 0, [0.0; 3], 1.0)?;
                let [slot_x, slot_y] = self.contract.seed7_shape_samples;
                self.position("SeedProbe", 0, [5.0 + 2.0 * slot_x - 1.0, 2.0 + 2.0 * slot_y - 1.0, 0.0], 0.2)?;
            }
            2 => self.position(MAIN, 0, [1.0, 0.0, 0.0], 0.75)?,
            4 => self.position(MAIN, 2, [2.0, 0.0, 0.0], 0.5)?,
            6 => self.position(MAIN, 7, [0.0; 3], 1.0)?,
            _ => {}
        }
        Ok(())
    }

    fn variant(&mut self, name: &str, frames: &[u64]) -> Result {
        let key = format!("{name}-f{}", frames[0]);
        self.save_reopen(name, self.contract.frames[&key].emitters.len())?;
        self.state.enter_play_mode(&mut self.app);
        let mut previous = 0;
        for &frame in frames {
            for _ in previous..frame { self.state.step_play_frame(&mut self.app); }
            self.game_frame(name, frame, "")?;
            previous = frame;
        }
        self.state.exit_play_mode(&mut self.app);
        Ok(())
    }

    fn space(&mut self) -> Result {
        self.save_reopen("Space", 2)?;
        self.state.enter_play_mode(&mut self.app);
        self.state.step_play_frame(&mut self.app);
        self.game_frame("Space", 1, "")?;
        self.position("LocalProbe", 0, [-4.0, 1.0, 0.0], 0.5)?;
        self.position("WorldProbe", 0, [-4.0, -1.0, 0.0], 0.5)?;
        self.select("SpaceParent")?;
        self.state.edit_selected_transform(&mut self.app, |transform| transform.translation[0] += 3.0, "Move common parent");
        self.state.step_play_frame(&mut self.app);
        self.game_frame("Space", 2, "")?;
        self.position("LocalProbe", 0, [-1.0, 1.0, 0.0], 0.5)?;
        self.position("LocalProbe", 1, [-1.0, 1.0, 0.0], 0.5)?;
        self.position("WorldProbe", 0, [-4.0, -1.0, 0.0], 0.5)?;
        self.position("WorldProbe", 1, [-1.0, -1.0, 0.0], 0.5)?;
        self.state.exit_play_mode(&mut self.app);
        println!("Particle 2D Space: parent x -4 -> -1, Local ordinals 0/1 at -1, World ordinals 0/1 at -4/-1");
        Ok(())
    }
}
