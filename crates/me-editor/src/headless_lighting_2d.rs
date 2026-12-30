//! Editor-side acceptance for the shared 2D lighting fixture.

use crate::compositor::EditorCompositor;
use crate::controls::EditorInputController;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusPanel, GameAspect};
use me_app::App;
use me_asset::{AssetMeta, SpriteAssetIndex, SpriteAtlasCatalog, bake_sprite_atlases};
use me_ecs::{Entity, LocalTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{Camera3D, PixelPerfectCamera2D, RenderPipelineAsset, sprite_assets::SpriteReference};
use me_scene::{SceneAsset, SceneName, SceneOp, TransactionBatch, TransactionLog, capture_scene_document};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiStyle, UiTree, WidgetKind};
use serde_json::json;
use std::{fs, path::{Path, PathBuf}, sync::Arc};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const PACK: &str = "assets/lighting-2d-mvp";
const EVIDENCE: &str = "tmp/docs-artifacts/testing-batches/lighting-2d";
const SHEET: &str = "assets/lighting-2d-mvp/Textures/lighting_sheet.png";
const PREVIEW: &str = "Btn_SceneToggle2dLighting";
mod pixels;
mod ui_checks;
use pixels::{CASES, DARK, SAMPLES, SEAM, pixel, samples};

/// Call from the Editor CLI before entering the desktop event loop.
pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-lighting-2d")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-lighting-2d requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).ok_or("expected --verify-lighting-2d <output directory>")?.clone();
        std::thread::Builder::new().name("lighting-2d-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output)).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Lighting 2D verification thread panicked")??;
        Ok(())
    })())
}

fn verify(output: &Path) -> Result {
    let root = std::env::current_dir()?;
    let evidence = root.join(EVIDENCE);
    let output = std::path::absolute(output)?;
    require(output.starts_with(&evidence) && !output.components().any(|part| matches!(part, std::path::Component::ParentDir)),
        format!("output must be under {EVIDENCE}"))?;
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    require(output.starts_with(evidence.canonicalize()?), format!("output resolves outside {EVIDENCE}"))?;
    let project = output.join("project");
    crate::headless_canvas::copy_fixture(&root.join(PACK), &project.join(PACK))?;
    fs::create_dir_all(output.join("ui"))?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
    let mut editor = Editor::new(&project, gpu);
    let mut results = Vec::new();
    let mut run = |name: &str, result: Result| {
        let error = result.err().map(|err| err.to_string());
        println!("Lighting 2D Editor {name}: {}", error.as_deref().unwrap_or("passed"));
        results.push(json!({"name": name, "passed": error.is_none(), "error": error}));
    };
    run("Main source and save/reopen", editor.main_scene(&output));
    for (case, name) in CASES.iter().enumerate().skip(1) {
        run(name, editor.variant(name, case, &output));
    }
    run("PixelPerfect", editor.pixel_perfect(&output));
    run("Scene preview and Game isolation", editor.preview_isolation(&output));
    run("Create from menus, Undo/Redo and deletion", editor.menu_undo());
    run("Inspector radius and polygon recovery", editor.diagnostics());
    run("Play/Pause/Stop snapshot and history", editor.play_stop());
    run("Dark Canvas modes", editor.capture_samples("DarkCanvas", &DARK, &output));
    run("Tilemap shadow over chunk seam", editor.capture_samples("TilemapSeam", &SEAM, &output));
    run("1600x900 layout and hit targets", editor.verify_layout([1600, 900], 360.0, &output));
    run("880x640 layout and 200 px Inspector", editor.verify_layout([880, 640], 200.0, &output));
    run("Actual baked atlas bindings and pixels", editor.atlas(&output));
    let passed = results.iter().filter(|case| case["passed"].as_bool() == Some(true)).count();
    let failed = results.len() - passed;
    let report = json!({
        "version": env!("CARGO_PKG_VERSION"), "gpu": crate::gpu_label(&editor.gpu),
        "passed": passed, "failed": failed, "cases": results,
        "sample_cases": CASES, "samples": SAMPLES, "dark_canvas_samples": DARK, "tilemap_seam_samples": SEAM,
    });
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("Lighting 2D Editor: {passed} passed, {failed} failed ({})", crate::gpu_label(&editor.gpu));
    require(failed == 0, format!("{failed} checks failed; see summary.json"))
}

pub(super) struct Editor {
    pub(super) app: App,
    pub(super) state: EditorState,
    pub(super) controls: EditorInputController,
    pub(super) compositor: EditorCompositor,
    pub(super) gpu: Arc<GpuDevice>,
    size: [u32; 2],
}

impl Editor {
    pub(super) fn new(project: &Path, gpu: Arc<GpuDevice>) -> Self {
        Self::with_state(EditorState::for_project(project.to_owned(), project.join("assets")), gpu)
    }

    pub(super) fn new_isolated(project: &Path, gpu: Arc<GpuDevice>) -> Self {
        Self::with_state(EditorState::for_replay(project), gpu)
    }

    pub(super) fn resize(&mut self, size: [u32; 2]) { self.size = size; }

    fn with_state(mut state: EditorState, gpu: Arc<GpuDevice>) -> Self {
        let target = OffscreenCaptureTarget::new(&gpu, 1, 1);
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        state.game_aspect = GameAspect::Free;
        state.show_activity_bar = false;
        let mut app = crate::build_editor_app(true);
        app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        let mut editor = Self { app, state, controls: EditorInputController::default(), compositor, gpu, size: [1600, 900] };
        editor.layout([1600, 900], 360.0);
        editor
    }

    pub(super) fn layout(&mut self, [w, h]: [u32; 2], inspector: f32) {
        let tabs = |id: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        let left = 120.0_f32.max((w as f32 - 3.0) * 0.10);
        let available = w as f32 - left - 6.0;
        self.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: left / (w as f32 - 3.0), first: tabs("hierarchy"),
            second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (available - inspector) / available,
                first: tabs("scene_view"), second: tabs("inspector") }) };
        self.state.dock.maximized = None;
        self.resize([w, h]);
    }

    fn scene_path(&self, name: &str) -> PathBuf { self.state.project_root.join(PACK).join("scenes").join(format!("{name}.mscene.ron")) }

    fn open(&mut self, name: &str) -> Result {
        self.state.close_menus();
        self.state.open_scene_document(&self.scene_path(name), &mut self.app)?;
        self.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
        Ok(())
    }

    pub(super) fn entity(&mut self, name: &str) -> Result<Entity> {
        self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world)
            .find_map(|(entity, value)| (value.0 == name).then_some(entity)).ok_or_else(|| format!("missing scene entity {name}").into())
    }

    pub(super) fn select(&mut self, name: &str) -> Result<Entity> {
        let entity = self.entity(name)?;
        self.state.focus_panel = FocusPanel::Hierarchy;
        self.state.select_entity(Some(entity), &self.app);
        Ok(entity)
    }

    pub(super) fn tree(&mut self) -> UiTree {
        crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, self.size[0] as f32, self.size[1] as f32)
    }

    pub(super) fn click(&mut self, id: &str) -> Result {
        let tree = self.reveal_control(id)?;
        let at = checked_hit(&tree, id, id)?;
        self.click_at(at);
        Ok(())
    }

    pub(super) fn reveal_control(&mut self, id: &str) -> Result<UiTree> {
        let tree = self.tree();
        let mut ancestor = tree.iter().find(|(_, node)| node.name == id).and_then(|(_, node)| node.parent);
        while let Some(parent) = ancestor.and_then(|id| tree.get(id)) {
            if parent.name == "InspectorBody" {
                let body = parent.computed_rect;
                let target = rect(&tree, id)?;
                let down = target.y + target.height + 2.0 - body.y - body.height;
                let up = target.y - body.y - 2.0;
                if down > 0.0 || up < 0.0 {
                    let scroll = self.state.rule_tile.variant.reveal_scroll.take().or(self.state.prefab_ui.reveal_scroll.take())
                        .or(self.state.script_ui.reveal_scroll.take()).unwrap_or(self.state.insp_scroll);
                    self.state.insp_scroll = (scroll + down.max(0.0) + up.min(0.0)).max(0.0);
                    return Ok(self.tree());
                }
                break;
            }
            ancestor = parent.parent;
        }
        Ok(tree)
    }

    pub(super) fn click_at(&mut self, [x, y]: [f32; 2]) {
        for edge in [ElementState::Pressed, ElementState::Released] {
            let tree = self.tree();
            self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
            let tree = self.tree();
            self.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
            self.state.flush_game_input(&mut self.app);
        }
        self.app.tick_edit_only();
    }

    pub(super) fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.controls.modifiers = ModifiersState::empty();
        self.app.tick_edit_only();
    }

    pub(super) fn route_key(&mut self, input: EditorKeyInput<'_>) {
        self.controls.route_key(input, &mut self.state, &mut self.app, None);
    }

    fn number(&mut self, id: &str, value: &str) -> Result {
        self.click(id)?;
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        self.controls.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(value) }, &mut self.state, &mut self.app, None);
        self.key(KeyCode::Enter, ModifiersState::empty());
        Ok(())
    }

    pub(super) fn snapshot(&mut self) -> SceneAsset { capture_scene_document(&mut self.app.world, "Lighting2D Verification") }

    pub(super) fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    pub(super) fn game_draw_report(&mut self, [w, h]: [u32; 2]) -> Result<me_render::frame_debugger::FrameCaptureReport> {
        use crate::tool_state::frame_debugger_actions::{Status, Target};
        use me_ui::paint::{PaintOutput, ViewportSlotRect};
        let mut paint = PaintOutput::default();
        paint.viewports.push(ViewportSlotRect { view_id: 2, rect: UiRect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 } });
        let (_, _, game) = self.compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let (game, width, height) = game.ok_or("Game viewport unavailable for draw trace")?;
        let target = OffscreenCaptureTarget::new(&self.gpu, w, h);
        self.state.tools.frame_dbg.target = Target::Game;
        self.state.tools.frame_dbg.status = Status::Armed;
        let overlay = crate::overlay_cfg(&self.app, &self.state);
        self.compositor.render_frame_with_debugger(&[(2, &game, width, height)], overlay, &mut self.state, &paint, &target.view, [w, h]);
        let state = &self.state.tools.frame_dbg;
        let report = state.session.as_ref().and_then(|session| session.shared_report()).cloned()
            .ok_or_else(|| state.error.clone().unwrap_or_else(|| "Frame Debugger did not return submitted events".into()));
        self.state.close_frame_debugger(None);
        Ok(report?)
    }

    fn game(&mut self) -> Result<image::RgbaImage> {
        self.compositor.capture_game(&mut self.app, &mut self.state, UiRect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 })
    }

    pub(super) fn render(&mut self, tree: &UiTree, size: [u32; 2]) -> Result<image::RgbaImage> {
        let target = OffscreenCaptureTarget::new(&self.gpu, size[0], size[1]);
        let paint = self.compositor.collect_ui_paint(tree);
        let (scene, preview, game) = self.compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let views: Vec<_> = [scene.as_ref(), preview.as_ref(), game.as_ref()].into_iter().enumerate()
            .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
        self.compositor.render_frame(&views, crate::overlay_cfg(&self.app, &self.state), false, &paint, &target.view, size);
        Ok(image::RgbaImage::from_raw(size[0], size[1], target.readback_rgba8(&self.gpu)?).ok_or("invalid Editor readback dimensions")?)
    }

    fn move_wall(&mut self) -> Result {
        let wall = self.entity("WallCaster")?;
        let transform = self.app.world.get::<LocalTransform>(wall).ok_or("wall must have a transform")?;
        let op = SceneOp::SetTransform { entity_bits: wall.to_bits(), translation: [-1.5, 3.0, 0.0],
            rotation: transform.rotation, scale: transform.scale };
        require(self.state.commit_tx(&mut self.app, TransactionBatch { label: "Move WallCaster".into(), ops: vec![op] }).is_some(), "WallCaster transform transaction rejected")
    }

    fn enabled(&mut self, name: &str) -> Result { self.select(name)?; self.click("Chk_Light2dEnabled") }

    fn save_reopen(&mut self, name: &str) -> Result {
        let path = self.scene_path(name);
        let meta = AssetMeta::sidecar_path(&path);
        let old_sidecar = meta.exists().then(|| fs::read(&meta)).transpose()?;
        self.state.active_scene_path = Some(path);
        self.state.active_scene_name = format!("{name}.mscene.ron");
        let expected = self.snapshot();
        self.key(KeyCode::KeyS, ModifiersState::CONTROL);
        let sidecar = fs::read(&meta)?;
        require(!self.state.scene_dirty && old_sidecar.as_ref().is_none_or(|before| *before == sidecar), format!("{name}: save failed or changed the scene GUID"))?;
        self.open(name)?;
        require(self.snapshot() == expected && fs::read(&meta)? == sidecar, format!("{name}: scene data or GUID changed after reopening"))
    }

    fn main_scene(&mut self, output: &Path) -> Result {
        self.open("Main")?;
        let meta = AssetMeta::sidecar_path(&self.scene_path("Main"));
        require(meta.is_file(), "Main is missing its fixed metadata")?;
        self.save_reopen("Main")?;
        let frame = self.game()?;
        samples(&frame, 0)?;
        self.bindings(false)?;
        frame.save(output.join("Main.png"))?;
        Ok(())
    }

    fn variant(&mut self, name: &str, case: usize, output: &Path) -> Result {
        self.open("Main")?;
        let before = self.snapshot();
        match name {
            "TorchOff" => self.enabled("TorchPoint")?,
            "GlobalOff" => self.enabled("GlobalAmbient")?,
            "AllLightsOff" => { self.enabled("TorchPoint")?; self.enabled("GlobalAmbient")?; }
            "OccluderMoved" => self.move_wall()?,
            "SelfShadowOn" => { self.select("WallCaster")?; self.click("Chk_Shadow2dSelfShadows")?; }
            _ => return Err(format!("unknown fixture variation {name}").into()),
        }
        let transactions = if name == "AllLightsOff" { 2 } else { 1 };
        self.undo_redo(before, transactions)?;
        self.save_reopen(name)?;
        let frame = self.game()?;
        samples(&frame, case)?;
        frame.save(output.join(format!("{name}.png")))?;
        Ok(())
    }

    fn undo_redo(&mut self, before: SceneAsset, transactions: usize) -> Result {
        let edited = self.snapshot();
        require(self.state.scene_dirty && self.history() == (transactions, 0) && before != edited, "scene edits did not commit the expected transactions")?;
        for _ in 0..transactions { self.key(KeyCode::KeyZ, ModifiersState::CONTROL); }
        require(self.snapshot() == before && self.history() == (0, transactions), "Undo failed to restore Main")?;
        for _ in 0..transactions { self.key(KeyCode::KeyY, ModifiersState::CONTROL); }
        require(self.snapshot() == edited && self.history() == (transactions, 0), "Redo failed to reapply scene edits")
    }

    fn pixel_perfect(&mut self, output: &Path) -> Result {
        self.open("Main")?;
        let camera = self.select("MainCamera")?;
        let before = self.snapshot();
        self.click("CamPixelPerfectToggle")?;
        self.number("CanvasEdit_CamPixelPpu", "16")?;
        let expected = PixelPerfectCamera2D { reference_resolution: [320, 180], assets_pixels_per_unit: 16 };
        require(self.app.world.get::<Camera3D>(camera).and_then(|cam| cam.pixel_perfect_2d) == Some(expected), "pixel camera edit did not commit 320x180 @16 PPU")?;
        self.undo_redo(before, 2)?;
        self.save_reopen("PixelPerfect")?;
        let main = image::open(output.join("Main.png"))?.to_rgba8();
        for size in [[1280, 720], [1024, 768]] {
            let frame = self.render(&viewport_tree(2, size), size)?;
            frame.save(output.join(format!("pixel-{}x{}.png", size[0], size[1])))?;
            pixels::pixel_perfect(&frame, &main, size)?;
        }
        Ok(())
    }

    fn preview_isolation(&mut self, output: &Path) -> Result {
        self.open("Main")?;
        let snapshot = self.snapshot();
        let size = [320, 180];
        let scene = viewport_tree(0, size);
        // Scene's Overlay Canvas uses the last Game viewport size, including captures from earlier checks.
        self.game()?;
        let capture = |editor: &mut Self| -> Result<PreviewFrame> {
            let canvas_reference = editor.state.canvas_reference(&mut editor.app.world);
            Ok(PreviewFrame {
                enabled: editor.state.scene_lighting_2d, scene_is_2d: editor.state.scene_is_2d,
                scene: editor.render(&scene, size)?, game: editor.game()?, canvas_reference,
                snapshot: editor.snapshot(), dirty: editor.state.scene_dirty, history: editor.history(),
            })
        };
        let on = capture(self)?;
        let click_off = self.click(PREVIEW).err().map(|error| error.to_string());
        let off = capture(self)?;
        let click_restore = self.click(PREVIEW).err().map(|error| error.to_string());
        let restored = capture(self)?;

        let mut checks = Vec::from([
            ("Scene starts in 2D mode", on.scene_is_2d), ("preview starts ON", on.enabled),
            ("baseline scene snapshot", on.snapshot == snapshot), ("scene starts clean", !on.dirty),
            ("Undo starts empty", on.history.0 == 0), ("Redo starts empty", on.history.1 == 0),
        ].map(|(name, passed)| (name.to_owned(), passed)));
        for (label, click, frame, enabled) in [("off", &click_off, &off, false), ("restored", &click_restore, &restored, true)] {
            checks.extend([
                ("toolbar click", click.is_none()), ("preview state", frame.enabled == enabled),
                ("Scene pixels", frame.scene.dimensions() == on.scene.dimensions() && (frame.scene == on.scene) == enabled),
                ("Game pixels", frame.game == on.game), ("scene snapshot", frame.snapshot == on.snapshot), ("scene dirty", frame.dirty == on.dirty),
                ("Undo depth", frame.history.0 == on.history.0), ("Redo depth", frame.history.1 == on.history.1),
            ].map(|(name, passed)| (format!("{label}: {name}"), passed)));
        }
        let failed: Vec<_> = checks.iter().filter_map(|(name, passed)| (!passed).then_some(name.as_str())).collect();
        let report = json!({
            "frames": {"on": on.report()?, "off": off.report()?, "restored": restored.report()?},
            "pixel_diffs_from_on": {
                "off": {"scene": pixel_diff(&on.scene, &off.scene), "game": pixel_diff(&on.game, &off.game)},
                "restored": {"scene": pixel_diff(&on.scene, &restored.scene), "game": pixel_diff(&on.game, &restored.game)},
            },
            "click_errors": {"off": click_off, "restored": click_restore}, "checks": checks,
            "first_failed_check": failed.first(), "failed_checks": failed,
        });
        fs::write(output.join("preview-isolation.json"), serde_json::to_vec_pretty(&report)?)?;
        for (name, frame) in [("on", on), ("off", off), ("restored", restored)] {
            frame.scene.save(output.join(format!("preview-scene-{name}.png")))?;
        }
        require(failed.is_empty(), format!("{}; see preview-isolation.json", failed.join(", ")))
    }

    fn play_stop(&mut self) -> Result {
        self.open("Main")?;
        self.enabled("GlobalAmbient")?;
        self.enabled("GlobalAmbient")?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        let before = self.snapshot();
        let history = self.history();
        let game = self.game()?;
        require(history == (1, 1) && self.state.scene_dirty, "Play/Stop setup missed dirty or redo state")?;
        self.key(KeyCode::KeyP, ModifiersState::CONTROL);
        require(self.state.is_playing, "Editor did not enter Play")?;
        self.key(KeyCode::KeyP, ModifiersState::CONTROL | ModifiersState::SHIFT);
        require(self.state.is_paused, "Editor did not pause")?;
        self.layout([1600, 900], 360.0);
        let edited = (|| { self.enabled("TorchPoint")?; self.move_wall()?; require(self.game()? != game, "Play edits did not change Game") })();
        self.key(KeyCode::KeyP, ModifiersState::CONTROL);
        edited?;
        require(!self.state.is_playing && self.snapshot() == before && self.history() == history && self.state.scene_dirty
            && self.game()? == game, "Stop failed to restore authoring snapshot, Game, dirty flag or Undo/Redo")
    }

    fn capture_samples(&mut self, name: &str, samples: &[([u32; 2], [u8; 3])], output: &Path) -> Result {
        self.open(name)?;
        let frame = self.game()?;
        for &(at, rgb) in samples { pixel(&frame, at, rgb)?; }
        frame.save(output.join(format!("{name}.png")))?;
        Ok(())
    }

    fn bindings(&self, baked: bool) -> Result {
        let project = &self.state.project_root;
        let index = SpriteAssetIndex::scan(project)?;
        let source = index.resolve(None, SHEET)?;
        let catalog = SpriteAtlasCatalog::open(project, &index)?;
        for slice_id in [1, 2] {
            let reference = SpriteReference { guid: Some(source.meta.guid), path: SHEET.into(), slice_id };
            let actual = self.compositor.resolved_sprite(&reference).ok_or_else(|| format!("Game did not bind slice {slice_id}"))?;
            if baked {
                let (atlas, region) = catalog.lookup(actual.key).ok_or("fixture slice absent from published atlas")?;
                let page = &atlas.pages[region.page_index as usize];
                require(actual.texture.rect_px == region.content_rect_px && actual.texture.texture_size == [page.width, page.height]
                    && actual.texture.texture_size != [32, 16], format!("slice {slice_id} did not bind the baked page"))?;
            } else {
                require(catalog.lookup(actual.key).is_none() && actual.texture.rect_px == [16 * (slice_id - 1), 0, 16, 16]
                    && actual.texture.texture_size == [32, 16], format!("slice {slice_id} did not bind the source sheet"))?;
            }
        }
        Ok(())
    }

    fn atlas(&self, output: &Path) -> Result {
        let project = output.join("atlas-project");
        crate::headless_canvas::copy_fixture(&self.state.project_root.join(PACK), &project.join(PACK))?;
        bake_sprite_atlases(&project, false)?;
        let mut editor = Self::new(&project, self.gpu.clone());
        editor.open("Main")?;
        let atlas = editor.game()?;
        editor.bindings(true)?;
        samples(&atlas, 0)?;
        let source = image::open(output.join("Main.png"))?.to_rgba8();
        for (at, _) in SAMPLES { pixel(&atlas, at, source.get_pixel(at[0], at[1]).0[..3].try_into()?)?; }
        atlas.save(output.join("atlas-Main.png"))?;
        Ok(())
    }
}

struct PreviewFrame {
    enabled: bool,
    scene_is_2d: bool,
    scene: image::RgbaImage,
    game: image::RgbaImage,
    canvas_reference: me_ui_bridge::CanvasViewport,
    snapshot: SceneAsset,
    dirty: bool,
    history: (usize, usize),
}

impl PreviewFrame {
    fn report(&self) -> Result<serde_json::Value> {
        let center = |frame: &image::RgbaImage| frame.get_pixel(frame.width() / 2, frame.height() / 2).0;
        let reference = self.canvas_reference;
        Ok(json!({
            "preview_enabled": self.enabled, "scene_is_2d": self.scene_is_2d,
            "scene_center_rgba": center(&self.scene), "game_center_rgba": center(&self.game),
            "scene_canvas_reference": {
                "slot_size": [reference.window_slot.width, reference.window_slot.height],
                "target_size": reference.target_size, "dpi_scale": reference.dpi_scale,
            },
            "snapshot_blake3": blake3::hash(ron::to_string(&self.snapshot)?.as_bytes()).to_hex().to_string(),
            "scene_dirty": self.dirty, "undo_depth": self.history.0, "redo_depth": self.history.1,
        }))
    }
}

fn pixel_diff(before: &image::RgbaImage, after: &image::RgbaImage) -> serde_json::Value {
    let (mut changed, mut first) = (0, None);
    let same_size = before.dimensions() == after.dimensions();
    if same_size {
        for ((x, y, a), b) in before.enumerate_pixels().zip(after.pixels()) {
            if a == b { continue; }
            changed += 1;
            first.get_or_insert_with(|| json!({"xy": [x, y], "before_rgba": a.0, "after_rgba": b.0}));
        }
    }
    json!({"before_size": before.dimensions(), "after_size": after.dimensions(), "changed_pixels": same_size.then_some(changed), "first_difference": first})
}

fn require(ok: bool, message: impl Into<String>) -> Result { if ok { Ok(()) } else { Err(message.into().into()) } }

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> { find_named_rect(tree, id).ok_or_else(|| format!("missing or clipped control {id}").into()) }

fn checked_hit(tree: &UiTree, id: &str, owner: &str) -> Result<[f32; 2]> {
    let r = rect(tree, id)?;
    let at = [r.x + r.width / 2.0, r.y + r.height / 2.0];
    let hit = hover_name(tree, at[0], at[1]);
    require(r.width > 0.0 && r.height > 0.0 && hit == owner, format!("{id} has size {:.1}×{:.1} and hit {hit:?}, expected {owner}", r.width, r.height))?;
    Ok(at)
}

fn viewport_tree(id: u32, [w, h]: [u32; 2]) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn(if id == 0 { "scene_view" } else { "game_view" }, WidgetKind::ViewportSlot { view_id: id, title: String::new() },
        UiStyle { width: Some(w as f32), height: Some(h as f32), ..Default::default() });
    tree.set_root(root);
    tree.compute_layout(w as f32, h as f32);
    tree
}
