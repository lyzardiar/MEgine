//! Run the authored platformer through the offscreen Editor Game viewport.

mod benchmark;
mod interaction;
mod report;

use crate::{compositor::EditorCompositor, controls::EditorInputController, game_input::GameViewportMetrics, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, GameAspect}};
use me_app::{App, Time};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlasCatalog, SpriteKey};
use me_ecs::{Entity, LocalTransform, SceneActive};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, wgpu};
use me_platform::{GamepadButton, GamepadId, GamepadState, Modifiers, MouseButton};
use me_render::{CanvasDraw, ExtractedScene, Frame2dStats, FrameTarget, RenderPipelineAsset};
use me_scene::{SceneAsset, SceneName, TransactionLog, capture_scene_document, load_scene_ron};
use me_ui::{PaintOutput, UiRect, UiStyle, UiTree, WidgetKind, pointer::PointerAction};
use me_ui_bridge::CanvasRuntime;
use serde_json::{Value, json};
use std::{collections::HashSet, fs, path::{Path, PathBuf}, sync::Arc};
use winit::{event::MouseScrollDelta, keyboard::KeyCode};

const PACK: &str = "assets/canvas-platformer-sample";
const MAIN: &str = "assets/canvas-platformer-sample/scenes/Main.mscene.ron";
const BENCH: &str = "assets/canvas-platformer-sample/scenes/BenchmarkRun.mscene.ron";
const SIZE: [u32; 2] = [1280, 720];
const CLEAR: &str = "STAGE CLEAR · 2/2";
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let flag = "--verify-platformer-sample";
    let i = args.iter().position(|arg| arg == flag)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "platformer verification requires --nographics")?;
        let output = args.get(i + 1).filter(|arg| !arg.starts_with("--")).ok_or("usage: me-editor --nographics --verify-platformer-sample <out> [--bench-1440p] [--force-warp]")?.clone();
        let bench = args.iter().any(|arg| arg == "--bench-1440p");
        let software = args.iter().any(|arg| arg == "--force-warp");
        std::thread::Builder::new().name("platformer-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output), bench, software).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Platformer verification thread panicked")??;
        Ok(())
    })())
}

fn verify(output: &Path, bench: bool, software: bool) -> Result {
    fs::create_dir_all(output)?;
    let mut checks = report::Checks::default();
    let result = (|| -> Result {
        let (project, atlas) = prepare_project(output)?;
        checks.record("PS-01", "sidecars and cooked single-page sRGB atlas", true, atlas);
        let mut editor = Editor::new(project, software)?;
        let caps = &editor.gpu.caps;
        checks.record("setup", "offscreen adapter", !software || caps.is_software, json!({
            "adapter_name": caps.adapter_name, "backend": format!("{:?}", caps.backend), "is_software": caps.is_software,
            "supports_timestamp_query": caps.supports_timestamp_query, "force_warp": software,
        }));
        let main = interaction::verify(&mut editor, &mut checks);
        checks.stage("PS-02–09", "Main input replay", main);
        let fixed = fixed_replay(&mut editor, output, &mut checks);
        checks.stage("PS-10", "BenchmarkRun fixed checkpoints", fixed);
        if bench {
            let performance = benchmark::run(&mut editor, output);
            checks.stage("PS-11", "Editor 1440p GPU benchmark", performance);
        }
        Ok(())
    })();
    checks.stage("setup", "project and Editor initialization", result);
    let passed = checks.passed();
    report::write(&output.join("verify-platformer-sample.json"), &json!({
        "schema_version": 1, "host": "editor", "main_scene": MAIN, "benchmark_scene": BENCH,
        "passed": passed, "checks": checks.rows, "ps_10_cross_host": "pending joint Player comparison",
        "ps_11_requested": bench, "ps_12": "pending native desktop verification",
    }))?;
    println!("Platformer Editor: {} ({} checks, {} failed) -> {}", if passed { "PASS" } else { "FAIL" },
        checks.rows.len(), checks.failures(), output.display());
    require(passed, format!("see {}", output.join("verify-platformer-sample.json").display()))
}

fn prepare_project(output: &Path) -> Result<(PathBuf, Value)> {
    let source = std::env::current_dir()?.join(PACK);
    for scene in [MAIN, BENCH] {
        require(Path::new(scene).is_file(), format!("missing {scene}; run this command from the integrated candidate checkout"))?;
    }
    let project = output.canonicalize()?.join("project");
    require(!project.starts_with(source.canonicalize()?), "output directory cannot be inside the authored asset pack")?;
    let destination = project.join(PACK);
    require(!project.exists(), format!("use a fresh output directory; {} already exists", project.display()))?;
    let mut guids = HashSet::new();
    copy_assets(&source, &destination, Path::new(PACK), &mut guids)?;
    if source.join("meproject.ron").is_file() {
        fs::copy(source.join("meproject.ron"), project.join("meproject.ron"))?;
    } else {
        let manifest = me_project::ProjectManifest { schema_version: me_project::SCHEMA_VERSION, name: "Cavern Lantern".into(),
            engine_version: me_project::ENGINE_VERSION.into(), engine_build: None, template: None, startup_scene: MAIN.into(), script_entry: String::new(), scenes: None };
        fs::write(project.join("meproject.ron"), ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default())?)?;
    }
    me_asset::bake_sprite_atlases(&project, false)?;
    let index = SpriteAssetIndex::scan(&project)?;
    let catalog = SpriteAtlasCatalog::open(&project, &index)?;
    let atlas = format!("{PACK}/Atlases/Platformer.spriteatlas.ron");
    let guid = AssetMeta::read(&project.join(&atlas), &atlas, ImporterKind::SpriteAtlas)?.guid;
    let manifest = catalog.manifest(guid).ok_or("missing cooked Platformer atlas")?;
    require(catalog.is_current(guid) && manifest.pages.len() == 1 && manifest.pages[0].page_index == 0 && manifest.pages[0].srgb
        && manifest.entries.iter().all(|entry| entry.page_index == 0), "Platformer atlas must use one current sRGB page 0")?;
    for (sheet, slices) in [("HeroSheet", 6), ("CavernTiles", 6), ("PropsAndUi", 7)] {
        let path = format!("{PACK}/Textures/{sheet}.png");
        let sprite_guid = AssetMeta::read(&project.join(&path), &path, ImporterKind::Sprite)?.guid;
        for slice_id in 1..=slices {
            let (owner, region) = catalog.lookup(SpriteKey { guid: sprite_guid, slice_id }).ok_or_else(|| format!("atlas missing {sheet} #{slice_id}"))?;
            require(owner.atlas_guid == guid && region.page_index == 0 && region.pixels_per_unit == 16.0,
                format!("unexpected atlas sampling for {sheet} #{slice_id}"))?;
            if sheet == "PropsAndUi" && matches!(slice_id, 6 | 7) {
                require(region.border == [4.0; 4], format!("nine-slice border on PropsAndUi #{slice_id}"))?;
            }
        }
    }
    Ok((project, json!({"paired_assets": guids.len(), "atlas_pages": manifest.pages.len(), "sprite_regions": manifest.entries.len()})))
}

fn copy_assets(source: &Path, destination: &Path, relative: &Path, guids: &mut HashSet<me_base::AssetGuid>) -> Result {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            copy_assets(&path, &destination.join(&name), &relative.join(&name), guids)?;
            continue;
        }
        let name_str = name.to_string_lossy();
        if name_str.ends_with(".meta") {
            let asset = source.join(name_str.trim_end_matches(".meta"));
            require(asset.is_file(), format!("orphan asset sidecar {}", path.display()))?;
            continue;
        }
        let Some((_, kind)) = [
            (".png", ImporterKind::Sprite), (".spriteatlas.ron", ImporterKind::SpriteAtlas),
            (".tile.ron", ImporterKind::Tile), (".ruletile.ron", ImporterKind::RuleTile),
            (".mscene.ron", ImporterKind::Scene), (".anim2d.ron", ImporterKind::Animation2DClip),
            (".controller.ron", ImporterKind::AnimatorController), (".js", ImporterKind::Script),
        ].into_iter().find(|(suffix, _)| name_str.ends_with(suffix)) else { continue; };
        let sidecar = AssetMeta::sidecar_path(&path);
        require(sidecar.is_file(), format!("missing asset sidecar {}", sidecar.display()))?;
        let relative = relative.join(&name).to_string_lossy().replace('\\', "/");
        let meta = AssetMeta::read(&path, &relative, kind)?;
        require(guids.insert(meta.guid), format!("duplicate asset GUID at {relative}"))?;
        let target = destination.join(name);
        fs::copy(path, &target)?;
        fs::copy(sidecar, AssetMeta::sidecar_path(&target))?;
    }
    Ok(())
}

struct Editor {
    app: App,
    state: EditorState,
    input: EditorInputController,
    gpu: Arc<GpuDevice>,
    compositor: EditorCompositor,
    target: OffscreenCaptureTarget,
    tree: UiTree,
    pad: GamepadState,
    size: [u32; 2],
}

impl Editor {
    fn new(project: PathBuf, software: bool) -> Result<Self> {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { force_software_warp: software, ..Default::default() })?;
        require(!software || gpu.caps.is_software, "software adapter was requested but a hardware adapter was selected")?;
        let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        let mut app = crate::build_editor_app(true);
        app.insert_resource(GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        let mut state = EditorState::for_project(project.clone(), project.join("assets"));
        state.game_aspect = GameAspect::Free;
        state.game_maximize_on_play = false;
        state.console_auto_clear.play = true;
        Ok(Self { app, state, input: EditorInputController::default(), gpu, compositor, target, tree: UiTree::new(), pad: GamepadState::default(), size: SIZE })
    }

    fn open(&mut self, scene: &str) -> Result {
        let path = self.state.project_root.join(scene);
        self.state.open_scene_document(&path, &mut self.app)?;
        self.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
        Ok(())
    }

    fn command(&mut self, command: &str) -> Result {
        require(crate::control_actions::handle_unity_command(command, &mut self.state, &mut self.app, None), format!("unhandled Editor command {command}"))
    }

    fn save_reopen(&mut self, scene: &str, history: bool) -> Result<SceneAsset> {
        self.open(scene)?;
        let path = self.state.project_root.join(scene);
        let sidecar = AssetMeta::sidecar_path(&path);
        let meta = fs::read(&sidecar)?;
        let title = load_scene_ron(&path)?.name;
        // Start with the production save format so the edit comparison isolates the transform.
        self.command("SaveSceneBtn")?;
        let mut expected_file = load_scene_ron(&path)?;
        require(expected_file.name == title, "Save changed the authored scene title")?;
        self.open(scene)?;
        let authored = self.snapshot();
        let hero = self.entity("Hero")?;
        self.state.select_entity(Some(hero), &self.app);
        let x = self.component::<LocalTransform>(hero)?.translation[0];
        let record = expected_file.entities.iter().position(|record| record.name == "Hero").ok_or("missing Hero in the saved scene")?;
        require(expected_file.entities[record].translation[0] == x, "Hero transform differs between the saved scene and Edit")?;
        self.state.edit_selected_transform(&mut self.app, |tr| tr.translation[0] = x + 1.0, "Verify scene save");
        require(self.state.scene_dirty, "Edit transform did not mark the scene dirty")?;
        let modified = self.snapshot();
        self.command("SaveSceneBtn")?;
        expected_file.entities[record].translation[0] = x + 1.0;
        require(!self.state.scene_dirty && modified != authored && load_scene_ron(&path)? == expected_file, "Save did not persist exactly the changed edit transform")?;
        self.open(scene)?;
        require(self.snapshot() == modified, "Scene reopen lost the saved transform")?;
        let hero = self.entity("Hero")?;
        self.state.select_entity(Some(hero), &self.app);
        self.state.edit_selected_transform(&mut self.app, |tr| tr.translation[0] = x, "Restore authored transform");
        if history {
            self.state.edit_selected_transform(&mut self.app, |tr| tr.translation[0] = x + 2.0, "Verify Redo after Stop");
            require(self.state.undo(&mut self.app).is_some() && self.history() == [1, 1], "Undo/Redo setup failed")?;
        }
        self.command("SaveSceneBtn")?;
        expected_file.entities[record].translation[0] = x;
        require(!self.state.scene_dirty && self.snapshot() == authored && load_scene_ron(&path)? == expected_file && fs::read(sidecar)? == meta,
            "restored Save changed the authored scene or sidecar")?;
        Ok(authored)
    }

    fn snapshot(&mut self) -> SceneAsset {
        let name = self.state.active_scene_name.trim_end_matches(".mscene.ron");
        capture_scene_document(&mut self.app.world, name)
    }

    fn history(&self) -> [usize; 2] {
        let log = self.app.world.resource::<TransactionLog>();
        [log.undo_len(), log.redo_len()]
    }

    fn play(&mut self, size: [u32; 2]) -> Result {
        self.command("PlayButton")?;
        require(self.state.game_live(), "Editor Game did not enter live Play")?;
        self.pad = GamepadState::default();
        self.state.game_window_focus(&mut self.app, true);
        self.resize(size);
        // Capture using the same viewport pointer route as the host, in the empty lower corner.
        let point = [3.0, size[1] as f32 - 3.0];
        for action in [PointerAction::Press(MouseButton::Left), PointerAction::Release(MouseButton::Left)] {
            self.pointer(point, action)?;
        }
        self.state.flush_game_input(&mut self.app);
        require(self.state.game_capture_owned() && self.state.focus_panel == FocusPanel::Game, "Game did not acquire capture through the viewport")
    }

    fn stop(&mut self, edit: &SceneAsset, undo_redo: [usize; 2], selection: Entity) -> Result {
        let name = self.component::<SceneName>(selection)?.0.clone();
        self.command("PlayButton")?;
        let restored = self.entity(&name)?;
        require(!self.state.is_playing && !self.state.scene_dirty, "Stop did not return to a clean edit scene")?;
        require(!self.state.game_input.captured && self.focus().is_none(), "Stop kept Game capture or Canvas focus")?;
        require(self.history() == undo_redo && self.state.selected == Some(restored), "Stop did not restore selection or Undo/Redo")?;
        require(self.snapshot() == *edit, "Stop changed the authored scene snapshot")?;
        require(self.app.world.get_non_send::<me_script::ScriptHost>().is_none_or(|host| !host.enabled),
            "Stop kept the Play script session enabled")
    }

    fn slot(&self) -> UiRect { UiRect { x: 0.0, y: 0.0, width: self.size[0] as f32, height: self.size[1] as f32 } }

    fn resize(&mut self, size: [u32; 2]) {
        if self.size != size { self.target = OffscreenCaptureTarget::new(&self.gpu, size[0], size[1]); }
        self.size = size;
        let slot = self.slot();
        self.tree = UiTree::new();
        let root = self.tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
            UiStyle { width: Some(slot.width), height: Some(slot.height), corner_radius: 0.0, ..Default::default() });
        self.tree.set_root(root);
        self.tree.compute_layout(slot.width, slot.height);
        self.state.sync_game_slot(&mut self.app, slot);
    }

    fn key(&mut self, code: KeyCode, pressed: bool) -> Result {
        let input = EditorKeyInput { code: Some(code), pressed, repeat: false, text: None };
        require(self.input.route_captured_game_key(input, Modifiers::default(), &mut self.state, &mut self.app), format!("Game did not route {code:?}"))
    }

    fn button(&mut self, button: GamepadButton, down: bool) {
        let mut pressed = self.pad.pressed;
        if down { pressed.insert(button); } else { pressed.remove(button); }
        self.pad.update(pressed, self.pad.left_stick);
    }

    fn pointer(&mut self, point: [f32; 2], action: PointerAction) -> Result {
        require(self.state.game_pointer(&self.tree, point, action), format!("Game did not route {action:?} at {point:?}"))
    }

    fn wheel(&mut self, point: [f32; 2]) -> Result {
        require(self.state.game_wheel(&self.tree, point, MouseScrollDelta::LineDelta(0.0, -3.0), false, &mut self.app), "Game did not route inventory wheel input")
    }

    fn advance(&mut self) -> Result {
        let dt = self.app.world.resource::<Time>().fixed_dt;
        self.state.flush_game_input_frame(&mut self.app, dt, &[(GamepadId(0), self.pad)], None);
        self.pad.begin_frame();
        require(self.state.game_live(), "Editor Game left live Play during replay")?;
        self.app.tick_fixed_once();
        crate::script_ui::consume_diagnostics(&mut self.state, &mut self.app);
        Ok(())
    }

    fn prepare_game(&mut self) -> Result<ExtractedScene> {
        let mut paint = PaintOutput::default();
        paint.viewports.push(me_ui::paint::ViewportSlotRect { view_id: 2, rect: self.slot() });
        let (_, _, game) = self.compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let (scene, width, height) = game.ok_or("Editor Game viewport unavailable")?;
        if [width, height] != self.size { return Err(format!("requested Game size {:?}, got {width}x{height}", self.size).into()); }
        Ok(scene)
    }

    fn render(&mut self) -> Result<Frame2dStats> {
        let scene = self.prepare_game()?;
        let [width, height] = self.size;
        let depth = self.compositor.ensure_viewport(2, width, height).depth_view.clone();
        let target = FrameTarget { color: &self.target.view, depth: Some(&depth), size: self.size, format: self.target.format };
        let canvas = CanvasDraw { primitives: self.compositor.canvas.primitives(2), glyph_atlas: Some(&self.compositor.canvas_atlas) };
        Ok(self.compositor.scene_renderer.render_frame_with_draws(&scene, target, canvas))
    }

    fn step(&mut self) -> Result<Frame2dStats> {
        self.advance()?;
        self.render()
    }

    fn pixels(&self) -> Result<image::RgbaImage> {
        let [w, h] = self.size;
        image::RgbaImage::from_raw(w, h, self.target.readback_rgba8(&self.gpu)?).ok_or_else(|| "invalid Game readback dimensions".into())
    }

    fn camera(&self) -> Result<me_render::FrameCamera> {
        self.compositor.scene_renderer.frame_camera(self.app.world.resource::<ExtractedScene>(), self.size).ok_or_else(|| "missing Game frame camera".into())
    }

    fn entity(&mut self, name: &str) -> Result<Entity> {
        let mut query = self.app.world.query::<(Entity, &SceneName)>();
        let mut matches = query.iter(&self.app.world).filter(|(_, label)| label.0 == name);
        let entity = matches.next().ok_or_else(|| format!("missing scene entity {name}"))?.0;
        require(matches.next().is_none(), format!("duplicate scene entity {name}"))?;
        Ok(entity)
    }

    fn component<T: me_ecs::Component>(&self, entity: Entity) -> Result<&T> {
        self.app.world.get::<T>(entity).ok_or_else(|| format!("{entity} is missing {}", std::any::type_name::<T>()).into())
    }

    fn active(&mut self, name: &str) -> Result<bool> {
        let id = self.entity(name)?;
        Ok(self.app.world.get::<SceneActive>(id).is_none_or(|active| active.0))
    }

    fn canvas(&self) -> &CanvasRuntime { self.app.world.resource::<CanvasRuntime>() }

    fn focus(&self) -> Option<&str> {
        self.canvas().focused_entity().and_then(|id| self.app.world.get::<SceneName>(id)).map(|name| name.0.as_str())
    }

    fn frame(&self) -> u64 { self.app.world.resource::<Time>().frame_count }
}

fn fixed_replay(editor: &mut Editor, out: &Path, checks: &mut report::Checks) -> Result {
    let edit = editor.save_reopen(BENCH, true)?;
    let hero = editor.entity("Hero")?;
    let history = editor.history();
    editor.play(SIZE)?;
    let mut stats = editor.render()?;
    let mut checkpoints = Vec::new();
    let mut steady_uploads = 0;
    let mut max_draws = stats.world.batches;
    for frame in 0..=210 {
        if frame != 0 {
            stats = editor.step()?;
            max_draws = max_draws.max(stats.world.batches);
            if frame >= 2 { steady_uploads += stats.tilemap.uploaded_chunks; }
        }
        require(editor.frame() == frame, format!("expected F{frame}, got F{}", editor.frame()))?;
        if frame == 119 {
            let x = editor.component::<me_ecs::WorldTransform>(hero)?.translation().x;
            checks.record("PS-10", "F119 Hero reaches the original F115 target interval", (1.4..=2.0).contains(&x), json!({"x": x}));
        }
        if ![0, 75, 115, 210].contains(&frame) { continue; }
        let mut state = report::snapshot(editor)?;
        checkpoints.push(state.clone());
        let image = editor.pixels()?;
        let file = format!("editor-720p-f{frame}.png");
        image.save(out.join(&file))?;
        state["png"] = json!(file);
        state["render"] = report::render_evidence(stats, SIZE, report::mean_luma(&image));
        state["pixel_probes"] = report::pixel_probes(editor.camera()?, &image);
        report::check_fixed(frame, &state, checks);
        report::write(&out.join(format!("editor-720p-f{frame}.json")), &state)?;
    }
    checks.record("PS-01", "Game world draws and steady tile uploads", (1..=8).contains(&max_draws) && steady_uploads == 0,
        json!({"world_draws_max": max_draws, "steady_tilemap_uploaded_chunks": steady_uploads}));
    editor.stop(&edit, history, hero)?;
    // Use the restored, non-empty transaction log, then return to the saved on-disk scene.
    for (redo, x_offset) in [(false, 1.0), (true, 0.0), (true, 2.0)] {
        let label = if redo { editor.state.redo(&mut editor.app) } else { editor.state.undo(&mut editor.app) };
        let hero = editor.entity("Hero")?;
        require(label.is_some() && report::near(editor.component::<LocalTransform>(hero)?.translation[0], -7.5 + x_offset), "restored Undo/Redo did not apply the original edits")?;
    }
    editor.open(BENCH)?;
    require(editor.snapshot() == edit, "BenchmarkRun reopen after Stop changed the saved snapshot")?;
    let hero = editor.entity("Hero")?;
    editor.state.select_entity(Some(hero), &editor.app);
    editor.play(SIZE)?;
    let mut next_checkpoint = checkpoints.iter();
    for frame in 0..=210 {
        if frame == 0 { editor.render()?; } else { editor.step()?; }
        if [0, 75, 115, 210].contains(&frame) {
            require(next_checkpoint.next() == Some(&report::snapshot(editor)?), format!("reopened BenchmarkRun differs at F{frame}"))?;
        }
    }
    editor.stop(&edit, [0, 0], hero)?;
    checks.record("PS-10", "Save/reopen, Stop restoration, Undo/Redo and reopened trajectory", true, json!({"frames": [0, 75, 115, 210], "undo_redo": history}));
    Ok(())
}

fn require(ok: bool, message: impl Into<String>) -> Result { if ok { Ok(()) } else { Err(message.into().into()) } }
