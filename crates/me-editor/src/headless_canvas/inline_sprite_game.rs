//! Replays the published inline Sprite matrix through the offscreen Editor Game host.

mod observe;
mod resources;

use super::{VerifyResult, copy_fixture};
use crate::{compositor::EditorCompositor, state::{EditorState, FocusPanel, GameAspect}};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_platform::MouseButton;
use me_scene::{RectTransform, UiText};
use me_ui::{UiRect, pointer::PointerAction};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, fs, path::Path, sync::Arc, time::Instant};

const FLAG: &str = "--verify-inline-sprite-game";
const FIXTURE: &str = "assets/canvas-text-inline-sprites";
const FONTS: &str = "assets/canvas-font-assets";
const REPORT: &str = "editor-game-raw.json";
const TARGET: &str = "ProbeText";

#[derive(Deserialize)]
struct Truth {
    profiles: BTreeMap<String, Profile>,
    cases: BTreeMap<String, Case>,
}

#[derive(Deserialize)]
struct Profile {
    sizes: Vec<[u32; 2]>,
    pixel_tolerance: u8,
}

#[derive(Deserialize)]
struct Case {
    scene: String,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    name: String,
    scene: Option<String>,
    environment: Option<String>,
    resource_chain: Option<String>,
    #[serde(default)]
    reset_scene: bool,
    actions: Vec<Vec<Value>>,
    expect: Map<String, Value>,
    same_frame_as: Option<String>,
}

pub(super) fn run(args: &[String], index: usize) -> bool {
    let result = (|| -> VerifyResult {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("missing output directory")?.clone();
        let root = std::env::current_dir()?;
        let worker = std::thread::Builder::new().name("inline-sprite-game".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&root, Path::new(&output), &[]).map_err(|err| err.to_string()))?;
        worker.join().map_err(|_| "inline Sprite Game worker panicked")??;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("Inline Sprite Game: {error}");
        std::process::exit(1);
    }
    true
}

fn verify(root: &Path, output: &Path, only: &[&str]) -> VerifyResult {
    let truth_path = root.join(FIXTURE).join("truth.json");
    let truth_bytes = fs::read(&truth_path)?;
    let truth: Truth = serde_json::from_slice(&truth_bytes)?;
    let profile = truth.profiles.get("IS").ok_or("missing IS truth profile")?;
    require(profile.sizes == [[320, 180], [640, 360]], "unexpected IS viewport sizes")?;
    require(only.iter().all(|id| id.starts_with("IS-") && truth.cases.contains_key(*id)), "missing requested IS case")?;
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let evidence = output.join("editor-game");
    fs::create_dir(&evidence)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let adapter = gpu.adapter.get_info();
    let diagnostics = resources::Diagnostics::default();
    let mut runs = Map::new();
    let mut errors = Vec::new();
    let mut checked = 0;
    tracing::subscriber::with_default(diagnostics.clone(), || {
        for &size in &profile.sizes {
            let resolution = format!("{}x{}", size[0], size[1]);
            let mut cases = Map::new();
            for (id, case) in truth.cases.iter().filter(|(name, _)| name.starts_with("IS-") && (only.is_empty() || only.contains(&name.as_str()))) {
                let mut steps = Map::new();
                let mut replay = None;
                let mut button_clicks_cumulative = 0;
                for step in case.steps.iter().filter(|step| step.environment.as_deref() != Some("standalone")) {
                    let label = format!("{resolution}/{id}/{}", step.name);
                    let scene = step.scene.as_deref().unwrap_or(&case.scene);
                    let distance = diagnostics.len();
                    let result = (|| -> VerifyResult {
                        if step.reset_scene || replay.as_ref().is_none_or(|run: &Replay| run.scene != scene || run.chain != step.resource_chain) {
                            replay = Some(Replay::new(root, &evidence, scene, step.resource_chain.clone(), size, Arc::clone(&gpu))?);
                        }
                        let run = replay.as_mut().unwrap();
                        let mut checkpoint = run.checkpoint(&output, &label, step, &diagnostics, distance)?;
                        if step.reset_scene {
                            button_clicks_cumulative += checkpoint.get("button_clicks").and_then(Value::as_u64).ok_or("missing parent button count")?;
                            checkpoint.insert("button_clicks_cumulative".into(), json!(button_clicks_cumulative));
                        }
                        compare(&output, &checkpoint, step, &steps, profile.pixel_tolerance, &label, &mut errors)?;
                        steps.insert(step.name.clone(), Value::Object(checkpoint));
                        checked += 1;
                        Ok(())
                    })();
                    if let Err(error) = result {
                        errors.push(format!("{label}: {error}"));
                        break;
                    }
                }
                cases.insert(id.clone(), Value::Object(steps));
            }
            runs.insert(resolution, Value::Object(cases));
        }
    });
    let receipt = json!({"schema_version": 1, "mode": "editor", "profile": "IS", "build_profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "fixture_blake3": blake3::hash(&truth_bytes).to_hex().as_str(),
        "adapter": adapter.name, "backend": format!("{:?}", adapter.backend), "runs": runs, "checked": checked, "exit_code": u8::from(!errors.is_empty()), "errors": errors });
    fs::write(output.join(REPORT), serde_json::to_vec_pretty(&receipt)?)?;
    println!("Inline Sprite Game: {checked} checkpoints, {} failures, {}", errors.len(), output.join(REPORT).display());
    for error in errors.iter().take(12) { eprintln!("{error}"); }
    require(errors.is_empty(), format!("{} checkpoint failure(s)", errors.len()))
}

struct Replay {
    editor: GameHost,
    stage: me_project::StagingDir,
    scene: String,
    chain: Option<String>,
    view: UiRect,
    a11y: me_ui_bridge::CanvasA11y,
    assets: resources::Assets,
}

struct GameHost {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
}

impl Replay {
    fn new(repository: &Path, evidence: &Path, scene: &str, chain: Option<String>, size: [u32; 2], gpu: Arc<GpuDevice>) -> Result<Self, Box<dyn std::error::Error>> {
        require(!scene.is_empty() && scene.bytes().all(|byte| byte.is_ascii_alphanumeric()), "invalid fixture scene")?;
        let stage = me_project::StagingDir::new(evidence)?;
        let root = stage.path();
        fs::create_dir_all(root.join("assets/scenes"))?;
        let filename = format!("assets/scenes/{scene}.mscene.ron");
        for path in ["meproject.ron", &filename, &format!("{filename}.meta")] {
            fs::copy(repository.join(FIXTURE).join(path), root.join(path))?;
        }
        for dir in ["assets/Sprites", "assets/Fonts", "ProjectSettings"] {
            let pack = if dir == "assets/Sprites" { FIXTURE } else { FONTS };
            copy_fixture(&repository.join(pack).join(dir), &root.join(dir))?;
        }
        let assets = resources::Assets::new(root)?;
        let texture_limit = gpu.device.limits().max_texture_dimension_2d;
        let project = me_project::Project::open(root)?;
        let scene_path = project.scene(Some(Path::new(&filename)), me_project::Role::Editor, true)?.absolute;
        let format = OffscreenCaptureTarget::new(&gpu, 1, 1).format;
        let mut editor = GameHost { app: crate::build_editor_app(true), state: EditorState::for_project(project.root, project.assets),
            compositor: EditorCompositor::new(gpu, format) };
        editor.state.open_scene_document(&scene_path, &mut editor.app)?;
        editor.state.game_aspect = GameAspect::Free;
        editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        editor.app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
        editor.state.enter_play_mode(&mut editor.app);
        require(editor.state.is_playing && !editor.state.is_paused, "fixture failed to enter Play")?;
        editor.state.focus_panel = FocusPanel::Game;
        editor.state.game_window_focus(&mut editor.app, true);
        crate::font_watcher::frame_start(&mut editor.state, &mut editor.app, &mut editor.compositor, Instant::now());
        require(editor.app.world.get_resource::<me_ui_bridge::CanvasFontAssets>().is_some(), "fixture fonts were not published")?;
        let [width, height] = size;
        let view = UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
        editor.state.sync_game_slot(&mut editor.app, view);
        Ok(Self { editor, stage, scene: scene.into(), chain, view, a11y: Default::default(), assets })
    }

    fn checkpoint(&mut self, output: &Path, label: &str, step: &Step, diagnostics: &resources::Diagnostics, diagnostic_start: usize) -> Result<Map<String, Value>, Box<dyn std::error::Error>> {
        let relative = Path::new("editor-game").join(label);
        let evidence = output.join(&relative);
        fs::create_dir_all(&evidence)?;
        let log_start = self.editor.state.console_logs.len();
        let button_clicks_before = if step.reset_scene {
            let button = observe::entity(&self.editor, "ProbeButton").ok_or("missing reset branch parent button")?;
            let clicks = self.editor.app.world.resource::<me_ui_bridge::CanvasRuntime>().click_count(button);
            require(clicks == 0, "parent button count was not reset before input")?;
            Some(clicks)
        } else { None };
        self.assets.begin_step();
        for action in &step.actions { self.action(action, &evidence)?; }
        let editor = &mut self.editor;
        let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, self.view)?;
        require(image.dimensions() == (self.view.width as u32, self.view.height as u32), "wrong Game target dimensions")?;
        let frame = relative.join("game.png");
        let frame_path = output.join(&frame);
        image.save(&frame_path)?;
        editor.state.log_canvas_diagnostics(&mut editor.app);
        let mut observation = observe::frame(editor, &mut self.a11y)?;
        let (events, trace) = observe::events(editor, log_start)?;
        observation.insert("frame".into(), json!(frame));
        observation.insert("frame_blake3".into(), json!(digest(&frame_path)?));
        observation.insert("events".into(), json!(events));
        if let Some(clicks) = button_clicks_before { observation.insert("button_clicks_before".into(), json!(clicks)); }
        observation.insert("event_trace".into(), json!(trace));
        observation.insert("scene".into(), json!(self.scene));
        observation.insert("session".into(), json!(self.stage.path().file_name()));
        observation.insert("resource_chain".into(), json!(step.resource_chain));
        let logged = diagnostics.since(diagnostic_start);
        if let Some(resource) = self.assets.observe(editor, self.stage.path(), &relative, output, &logged, step.resource_chain.is_some())? {
            observation.insert("resource_state".into(), json!(resource.state));
            observation.insert("diagnostics".into(), json!(resource.statuses));
            observation.insert("resource".into(), resource.evidence);
            let repeated = diagnostics.len();
            editor.compositor.prepare_game_capture(&mut editor.app, &mut editor.state, self.view);
            require(diagnostics.len() == repeated, "unchanged frame repeated an inline Sprite diagnostic")?;
        } else {
            observation.insert("diagnostics".into(), json!([]));
        }
        let pixels = step.expect.get("pixels").and_then(Value::as_array).into_iter().flatten().map(|sample| {
            let [x, y]: [u32; 2] = serde_json::from_value(sample["at"].clone())?;
            let rgba = image.get_pixel_checked(x, y).ok_or("pixel outside Game target")?.0;
            Ok(json!({"at": [x, y], "rgba": rgba}))
        }).collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
        observation.insert("pixels".into(), json!(pixels));
        Ok(observation)
    }

    fn action(&mut self, action: &[Value], evidence: &Path) -> VerifyResult {
        let editor = &mut self.editor;
        let root = self.stage.path();
        match action {
            [kind, x, y] if matches!(kind.as_str(), Some("click" | "press" | "release")) => {
                let point = Some([number(x)?, number(y)?]);
                let left = MouseButton::Left;
                editor.state.route_game_pointer(&mut editor.app, self.view, point, PointerAction::Move);
                if kind != "release" {
                    editor.state.game_input.captured = true;
                    editor.state.route_game_pointer(&mut editor.app, self.view, point, PointerAction::Press(left));
                }
                if kind != "press" { editor.state.route_game_pointer(&mut editor.app, self.view, point, PointerAction::Release(left)); }
            }
            [kind, target, width, height] if kind == "set_rect_size" => {
                let target = observe::entity(editor, string(target)?).ok_or("missing rect target")?;
                editor.app.world.get_mut::<RectTransform>(target).ok_or("missing RectTransform")?.size_delta = [number(width)?, number(height)?];
            }
            [kind, target, key, alt] if kind == "set_alt" => {
                let target = observe::entity(editor, string(target)?).ok_or("missing alt target")?;
                let mut text = editor.app.world.get_mut::<UiText>(target).ok_or("missing UiText")?;
                let key = string(key)?;
                text.inline_sprite_bindings.iter_mut().find(|binding| binding.key == key).ok_or("missing inline Sprite binding")?.alt = string(alt)?.into();
            }
            [kind, operation] if kind == "mutate" => self.assets.mutate(root, string(operation)?, evidence)?,
            [kind] if kind == "bake_atlas" => self.assets.bake(root)?,
            [kind] if kind == "refresh" => {
                if self.assets.changed() { editor.state.refresh_assets(); }
                editor.state.sync_game_slot(&mut editor.app, self.view);
                editor.compositor.prepare_game_capture(&mut editor.app, &mut editor.state, self.view);
            }
            _ => return Err(format!("unsupported inline Sprite action {action:?}").into()),
        }
        Ok(())
    }
}

fn compare(output: &Path, actual: &Map<String, Value>, step: &Step, earlier: &Map<String, Value>, tolerance: u8, label: &str, errors: &mut Vec<String>) -> VerifyResult {
    for (key, expected) in &step.expect {
        let Some(observed) = actual.get(key) else { errors.push(format!("{label}: missing {key}")); continue; };
        let equal = if key == "pixels" {
            let samples: Vec<[u8; 4]> = expected.as_array().ok_or("invalid pixel truth")?.iter().map(|sample| serde_json::from_value(sample["rgba"].clone())).collect::<Result<_, _>>()?;
            let pixels: Vec<[u8; 4]> = observed.as_array().ok_or("invalid pixel observation")?.iter().map(|sample| serde_json::from_value(sample["rgba"].clone())).collect::<Result<_, _>>()?;
            samples.len() == pixels.len() && pixels.iter().zip(samples).all(|(pixel, expected)| pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= tolerance))
        } else { observe::equal(observed, expected) };
        if !equal { errors.push(format!("{label}: {key} expected {expected}, observed {observed}")); }
    }
    if let Some(reference) = &step.same_frame_as {
        let other = earlier.get(reference).ok_or("missing comparison frame")?;
        let old = image::open(output.join(string(&other["frame"])?))?.into_rgba8();
        let new = image::open(output.join(string(&actual["frame"])?))?.into_rgba8();
        if old != new { errors.push(format!("{label}: changed RGBA relative to {reference}")); }
    }
    Ok(())
}

fn string(value: &Value) -> Result<&str, Box<dyn std::error::Error>> { value.as_str().ok_or_else(|| format!("expected text, got {value}").into()) }
fn number(value: &Value) -> Result<f32, Box<dyn std::error::Error>> { value.as_f64().map(|number| number as f32).ok_or_else(|| format!("expected number, got {value}").into()) }
fn require(ok: bool, message: impl Into<String>) -> VerifyResult { if ok { Ok(()) } else { Err(message.into().into()) } }
fn digest(path: &Path) -> std::io::Result<String> { Ok(blake3::hash(&fs::read(path)?).to_hex().to_string()) }

#[cfg(test)]
#[test]
#[ignore = "targeted Editor Game GPU replay"]
fn inline_sprite_game_offscreen() {
    test_verify(&[]);
}

#[cfg(test)]
#[test]
#[ignore = "targeted Editor Game link reset and resource replay"]
fn inline_sprite_game_link_rework_offscreen() {
    test_verify(&["IS-03", "IS-05"]);
}

#[cfg(test)]
fn test_verify(only: &'static [&'static str]) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let output = std::env::var_os("ME_INLINE_SPRITE_GAME_OUTPUT").map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("tmp/docs-artifacts/canvas-text-inline-sprites").join(format!("game-test-{}", me_project::unique_id().unwrap())));
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(move || verify(&root, &output, only).unwrap()).unwrap().join().unwrap();
}
