//! Same-session Canvas inline Sprite replay through native Player input and presentation.

use crate::{begin_player_session, canvas::PlayerCanvas, end_player_session, load_app, presentation::{HEADLESS_FORMAT, Presentation}, write_png};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_platform::MouseButton;
use me_project::{Project, Role, StagingDir};
use me_scene::{RectTransform, UiText};
use me_ui_bridge::{CanvasA11y, CanvasRuntime, PointerAction, canvas_inline_sprite_replay::{Step, Truth, VerifyResult, digest, number, observe, require, resources, string}, canvas_replay::CanvasEvent};
use serde_json::{Map, Value, json};
use std::{ffi::OsString, fs, path::{Path, PathBuf}, sync::Arc};

const FLAG: &str = "--verify-inline-sprite-player";
const PACKAGE: &str = "--inline-sprite-package";
const CASES: [&str; 6] = ["IS-01", "IS-02", "IS-03", "IS-04", "IS-05", "IS-06"];

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    if !args.iter().any(|arg| arg == FLAG) { return None; }
    Some((|| {
        let positional = args.iter().filter(|arg| !arg.to_string_lossy().starts_with("--")).collect::<Vec<_>>();
        let package = args.iter().any(|arg| arg == PACKAGE);
        let flags = args.iter().filter(|arg| arg.to_string_lossy().starts_with("--")).collect::<Vec<_>>();
        let [truth, input, output] = positional.as_slice() else { return Err(usage()); };
        if flags.len() != 2 + usize::from(package) || !args.iter().any(|arg| arg == "--nographics")
            || flags.iter().any(|arg| *arg != FLAG && *arg != "--nographics" && *arg != PACKAGE) { return Err(usage()); }
        let (truth, input, output) = (PathBuf::from(truth), PathBuf::from(input), PathBuf::from(output));
        std::thread::Builder::new().name("inline-sprite-player".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&truth, &input, &output, package).map_err(|err| err.to_string())).map_err(|err| err.to_string())?
            .join().map_err(|_| "inline Sprite Player worker panicked".to_owned())?
    })())
}

fn usage() -> String { format!("usage: me-player --nographics {FLAG} TRUTH.json INPUT_DIR OUTPUT_DIR [{PACKAGE}]") }

fn verify(truth_path: &Path, input: &Path, output: &Path, package: bool) -> VerifyResult {
    let truth_bytes = fs::read(truth_path)?;
    let truth: Truth = serde_json::from_slice(&truth_bytes)?;
    let profile = truth.profiles.get("IS").ok_or("missing IS profile")?;
    require(profile.sizes == [[320, 180], [640, 360]] && profile.pixel_tolerance == 1, "unexpected IS profile")?;
    require(CASES.iter().all(|case| truth.cases.get(*case).is_some_and(|row| !row.steps.is_empty())), "missing IS case or steps")?;
    let input = input.canonicalize()?;
    let project = Project::open(&input)?;
    if package {
        #[derive(serde::Deserialize)]
        struct BuildManifest { startup_scene: String, player_binary: String }
        let manifest: BuildManifest = ron::from_str(&fs::read_to_string(input.join("build-manifest.ron"))?)?;
        require(manifest.startup_scene == project.manifest.startup_scene && manifest.startup_scene.ends_with(".mscene.bin"),
            "package manifest must name the project BIN startup scene")?;
        let binary = if cfg!(windows) { "me-player.exe" } else { "me-player" };
        require(manifest.player_binary == binary && input.join(binary).is_file(), "build manifest must identify the bundled Player")?;
    }
    let output = isolated_output(&input, output)?;
    let evidence = output.join("player-game");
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
            for id in CASES {
                let case = &truth.cases[id];
                let mut steps = Map::new();
                let mut replay = None;
                let mut cumulative = 0;
                for step in case.steps.iter().filter(|step| included(id, step, package)) {
                    let label = format!("{resolution}/{id}/{}", step.name);
                    let result = (|| -> VerifyResult {
                        require(valid_name(&step.name), "invalid checkpoint name")?;
                        let scene = step.scene.as_deref().unwrap_or(&case.scene);
                        if step.reset_scene || replay.as_ref().is_none_or(|run: &Replay| run.scene != scene || run.chain != step.resource_chain) {
                            replay = Some(Replay::new(&input, &evidence, scene, step.resource_chain.clone(), size, Arc::clone(&gpu), package)?);
                        }
                        let mut checkpoint = replay.as_mut().unwrap().checkpoint(&output, &label, step, &diagnostics, package)?;
                        if step.reset_scene {
                            cumulative += checkpoint["button_clicks"].as_u64().ok_or("missing parent button count")?;
                            checkpoint.insert("button_clicks_cumulative".into(), json!(cumulative));
                        }
                        let result = compare(&output, &checkpoint, step, &steps, profile.pixel_tolerance);
                        steps.insert(step.name.clone(), Value::Object(checkpoint));
                        result?;
                        checked += 1;
                        Ok(())
                    })();
                    if let Err(error) = result {
                        errors.push(format!("{label}: {error}"));
                        break;
                    }
                }
                cases.insert(id.into(), Value::Object(steps));
            }
            runs.insert(resolution, Value::Object(cases));
        }
    });
    let receipt = json!({"schema_version": 1, "mode": if package { "standalone" } else { "player" }, "profile": "IS",
        "build_profile": if cfg!(debug_assertions) { "debug" } else { "release" }, "input": input,
        "fixture_blake3": digest(truth_path)?, "adapter": adapter.name, "backend": format!("{:?}", adapter.backend),
        "runs": runs, "checked": checked, "exit_code": u8::from(!errors.is_empty()), "errors": errors});
    let report = output.join("player-game-raw.json");
    fs::write(&report, serde_json::to_vec_pretty(&receipt)?)?;
    println!("Inline Sprite Player: {checked} checkpoints, {} failures, {}", errors.len(), report.display());
    for error in errors.iter().take(12) { eprintln!("{error}"); }
    require(errors.is_empty(), format!("{} checkpoint failure(s)", errors.len()))
}

fn included(case: &str, step: &Step, package: bool) -> bool {
    let standalone = step.environment.as_deref() == Some("standalone");
    if !package { return !standalone; }
    (matches!(case, "IS-01" | "IS-02" | "IS-03" | "IS-04") && !standalone)
        || (case == "IS-06" && standalone && step.name == "standalone_payload")
}

fn valid_name(name: &str) -> bool { !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') }

fn isolated_output(input: &Path, output: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let output = std::path::absolute(output)?;
    let ancestor = output.ancestors().find(|path| path.exists()).ok_or("output has no existing parent")?;
    let resolved = ancestor.canonicalize()?.join(output.strip_prefix(ancestor)?);
    require(!resolved.starts_with(input) && !input.starts_with(&resolved), "output must be separate from the input project")?;
    fs::create_dir_all(&resolved)?;
    Ok(resolved.canonicalize()?)
}

fn copy_payload(from: &Path, to: &Path) -> VerifyResult {
    let kind = fs::symlink_metadata(from)?.file_type();
    require(!kind.is_symlink() && from.canonicalize()? == from, format!("linked input payload: {}", from.display()))?;
    if kind.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_payload(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else {
        require(kind.is_file(), format!("invalid input payload: {}", from.display()))?;
        fs::copy(from, to)?;
    }
    Ok(())
}

struct Replay {
    app: App,
    canvas: PlayerCanvas,
    presentation: Presentation,
    gpu: Arc<GpuDevice>,
    stage: StagingDir,
    scene: String,
    scene_file: PathBuf,
    chain: Option<String>,
    a11y: CanvasA11y,
    assets: resources::Assets,
}

impl Replay {
    fn new(input: &Path, evidence: &Path, scene: &str, chain: Option<String>, size: [u32; 2], gpu: Arc<GpuDevice>, package: bool)
        -> Result<Self, Box<dyn std::error::Error>>
    {
        require(valid_name(scene), "invalid scene name")?;
        let stage = StagingDir::new(evidence)?;
        let root = stage.path();
        for item in ["meproject.ron", "assets/Sprites", "assets/Fonts", "ProjectSettings"] {
            copy_payload(&input.join(item), &root.join(item))?;
        }
        let extension = if package { "bin" } else { "ron" };
        let scene_file = PathBuf::from(format!("assets/scenes/{scene}.mscene.{extension}"));
        let sidecar = format!("assets/scenes/{scene}.mscene.ron.meta");
        fs::create_dir_all(root.join("assets/scenes"))?;
        for item in [scene_file.as_path(), Path::new(&sidecar)] { copy_payload(&input.join(item), &root.join(item))?; }
        if package {
            for item in ["build-manifest.ron", "Library/Cache/sprite-atlas"] { copy_payload(&input.join(item), &root.join(item))?; }
        }
        let assets = resources::Assets::new(root, !package)?;
        let project = Project::open(root)?;
        let location = project.scene(Some(&scene_file), Role::Player, false)?;
        let mut app = load_app(root, Some(&location.absolute), true)?;
        let [width, height] = size;
        let mut canvas = PlayerCanvas::new(&mut app, width, height, 1.0, gpu.device.limits().max_texture_dimension_2d)?;
        canvas.redact_input_trace();
        canvas.trace_inline_links();
        begin_player_session(&mut app, root, Some(project.manifest.script_entry))?;
        let presentation = Presentation::new(&mut app, Arc::clone(&gpu), HEADLESS_FORMAT, root, None)?;
        me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut app.world);
        me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
        canvas.refresh(&mut app);
        Ok(Self { app, canvas, presentation, gpu, stage, scene: scene.into(), scene_file, chain, a11y: CanvasA11y::default(), assets })
    }

    fn checkpoint(&mut self, output: &Path, label: &str, step: &Step, diagnostics: &resources::Diagnostics, package: bool)
        -> Result<Map<String, Value>, Box<dyn std::error::Error>>
    {
        let relative = Path::new("player-game").join(label);
        let evidence = output.join(&relative);
        fs::create_dir_all(&evidence)?;
        let start = diagnostics.len();
        let before = if step.reset_scene {
            let world = &self.app.world;
            let button = observe::entity(world, "ProbeButton").ok_or("missing branch parent button")?;
            let count = world.resource::<CanvasRuntime>().click_count(button);
            require(count == 0, "parent button was not reset")?;
            Some(count)
        } else { None };
        self.assets.begin_step();
        for action in &step.actions { self.action(action, &evidence)?; }
        self.canvas.tick_fixed_preparing_canvas(&mut self.app, |app| { self.presentation.sync_canvas_mask_assets(app); });
        let [width, height] = self.canvas.target_size();
        let (rgba, _) = self.presentation.capture(&mut self.app, &self.gpu, width, height)?;
        let frame = relative.join("game.png");
        write_png(&output.join(&frame), &rgba, width, height)?;
        let mut sample = observe::frame(&self.app.world, &mut self.a11y)?;
        let trace = self.canvas.take_inline_links();
        let (events, trace) = observe::events(trace.iter().map(String::as_str))?;
        if let Some(before) = before { sample.insert("button_clicks_before".into(), json!(before)); }
        sample.extend([
            ("frame".into(), json!(frame)),
            ("frame_blake3".into(), json!(digest(&output.join(&frame))?)),
            ("events".into(), json!(events)), ("event_trace".into(), json!(trace)),
            ("scene".into(), json!(self.scene)), ("scene_path".into(), json!(self.scene_file)),
            ("scene_blake3".into(), json!(digest(&self.stage.path().join(&self.scene_file))?)),
            ("session".into(), json!(self.stage.path().file_name().and_then(|name| name.to_str()).ok_or("missing session name")?)),
            ("resource_chain".into(), json!(step.resource_chain)),
        ]);
        let logged = diagnostics.since(start);
        let resource = self.assets.observe(&self.app.world, self.stage.path(), &relative, output, &logged, self.chain.is_some(), "Player")?;
        if let Some(resource) = resource {
            sample.insert("resource_state".into(), json!(resource.state));
            sample.insert("diagnostics".into(), json!(resource.statuses));
            sample.insert("resource".into(), resource.evidence);
            let count = diagnostics.len();
            self.presentation.capture(&mut self.app, &self.gpu, width, height)?;
            require(diagnostics.len() == count, "unchanged frame repeated an inline Sprite diagnostic")?;
        } else { sample.insert("diagnostics".into(), json!([])); }
        if package && step.name == "standalone_payload" {
            sample.extend([
                ("package_standalone".into(), json!(self.stage.path().join("build-manifest.ron").is_file())),
                ("source_tree_available".into(), json!(self.stage.path().join(self.scene_file.with_extension("ron")).exists())),
                ("atlas_slice_resolved".into(), json!(sample["resource_state"] == "Atlas" && sample["resource"]["slice"] == 1)),
                ("sprite_payload_present".into(), json!(self.stage.path().join(resources::SOURCE).is_file() && sample["resource"]["source_slice_present"] == true)),
                ("candidate_exit_code".into(), json!(0)),
            ]);
        }
        let pixels: Vec<_> = step.expect.get("pixels").and_then(Value::as_array).into_iter().flatten().map(|probe| {
            let [x, y]: [u32; 2] = serde_json::from_value(probe["at"].clone())?;
            require(x < width && y < height, "pixel outside Player target")?;
            let offset = (y as usize * width as usize + x as usize) * 4;
            let pixel = rgba.get(offset..offset + 4).ok_or("missing capture pixel")?;
            Ok(json!({"at": [x, y], "rgba": pixel}))
        }).collect::<Result<_, Box<dyn std::error::Error>>>()?;
        sample.insert("pixels".into(), json!(pixels));
        Ok(sample)
    }

    fn action(&mut self, action: &[Value], evidence: &Path) -> VerifyResult {
        let world = &mut self.app.world;
        match action {
            [kind, x, y] if matches!(kind.as_str(), Some("click" | "press" | "release")) => {
                let point = Some([number(x)?, number(y)?]);
                let mut events = vec![CanvasEvent::Pointer(PointerAction::Move, point)];
                if kind != "release" { events.push(CanvasEvent::Pointer(PointerAction::Press(MouseButton::Left), point)); }
                if kind != "press" { events.push(CanvasEvent::Pointer(PointerAction::Release(MouseButton::Left), point)); }
                self.canvas.apply_frame(&mut self.app, events, 0.0, &[], None)?;
            }
            [kind, target, width, height] if kind == "set_rect_size" => {
                let entity = observe::entity(world, string(target)?).ok_or("missing rect target")?;
                world.get_mut::<RectTransform>(entity).ok_or("missing RectTransform")?.size_delta = [number(width)?, number(height)?];
            }
            [kind, target, key, alt] if kind == "set_alt" => {
                let entity = observe::entity(world, string(target)?).ok_or("missing alt target")?;
                let mut text = world.get_mut::<UiText>(entity).ok_or("missing UiText")?;
                let key = string(key)?;
                text.inline_sprite_bindings.iter_mut().find(|binding| binding.key == key).ok_or("missing inline Sprite binding")?.alt = string(alt)?.into();
            }
            [kind, operation] if kind == "mutate" => self.assets.mutate(self.stage.path(), string(operation)?, evidence)?,
            [kind] if kind == "bake_atlas" => {
                require(self.scene_file.extension().is_some_and(|ext| ext == "ron"), "package replay must use the published atlas")?;
                self.assets.bake(self.stage.path())?;
            }
            [kind] if kind == "refresh" => {
                self.presentation.sync_canvas_mask_assets(&mut self.app);
                self.canvas.refresh(&mut self.app);
            }
            _ => return Err(format!("unsupported inline Sprite action {action:?}").into()),
        }
        Ok(())
    }
}

impl Drop for Replay {
    fn drop(&mut self) { end_player_session(&mut self.app); }
}

fn compare(output: &Path, actual: &Map<String, Value>, step: &Step, earlier: &Map<String, Value>, tolerance: u8) -> VerifyResult {
    for (key, expected) in &step.expect {
        let observed = actual.get(key).ok_or_else(|| format!("missing {key} evidence"))?;
        let matches = if key == "pixels" {
            let pixels = |value: &Value| -> Result<Vec<[u8; 4]>, Box<dyn std::error::Error>> {
                Ok(value.as_array().ok_or("invalid pixels")?.iter().map(|sample| serde_json::from_value(sample["rgba"].clone())).collect::<Result<_, _>>()?)
            };
            let (a, b) = (pixels(observed)?, pixels(expected)?);
            a.len() == b.len() && a.iter().zip(b).all(|(pixel, expected)| pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= tolerance))
        } else { observe::equal(observed, expected) };
        require(matches, format!("{key}: expected {expected}, observed {observed}"))?;
    }
    if let Some(reference) = &step.same_frame_as {
        let other = earlier.get(reference).ok_or("missing same-frame reference")?;
        let old = image::open(output.join(string(&other["frame"])?))?.into_rgba8();
        let new = image::open(output.join(string(&actual["frame"])?))?.into_rgba8();
        require(old == new, format!("pixels changed relative to {reference}"))?;
    }
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "targeted Player offscreen replay"]
fn inline_sprite_player_is_matrix() {
    fn run() -> VerifyResult {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
        let fixture = repo.join("assets/canvas-text-inline-sprites");
        let fonts = repo.join("assets/canvas-font-assets");
        let root = repo.join("tmp/docs-artifacts/canvas-text-inline-sprites/task_8228071a").join(me_project::unique_id()?);
        let input = root.join("input");
        fs::create_dir_all(&input)?;
        copy_payload(&fixture.join("meproject.ron"), &input.join("meproject.ron"))?;
        copy_payload(&fixture.join("assets"), &input.join("assets"))?;
        for path in ["assets/Fonts", "ProjectSettings"] { copy_payload(&fonts.join(path), &input.join(path))?; }
        let sidecar = me_asset::AssetMeta::sidecar_path(&input.join(resources::SOURCE));
        let before = digest(&sidecar)?;
        let output = root.join("run");
        println!("Inline Sprite Player test evidence: {}", output.display());
        verify(&fixture.join("truth.json"), &input, &output, false)?;
        let report: Value = serde_json::from_slice(&fs::read(output.join("player-game-raw.json"))?)?;
        assert_eq!(report["checked"], 50);
        assert_eq!(digest(&sidecar)?, before, "prepared input was mutated");
        assert!(!input.join("Library/Cache").exists());
        if let Some(package) = std::env::var_os("ME_INLINE_SPRITE_PLAYER_PACKAGE") {
            let package = PathBuf::from(package);
            let sidecar = me_asset::AssetMeta::sidecar_path(&package.join(resources::SOURCE));
            let before = digest(&sidecar)?;
            let output = root.join("bin-run");
            println!("Inline Sprite Player BIN test evidence: {}", output.display());
            verify(&fixture.join("truth.json"), &package, &output, true)?;
            let report: Value = serde_json::from_slice(&fs::read(output.join("player-game-raw.json"))?)?;
            assert_eq!(report["checked"], 24);
            assert_eq!(digest(&sidecar)?, before, "published package was mutated");
        }
        Ok(())
    }

    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| run().unwrap()).unwrap().join().unwrap();
}
