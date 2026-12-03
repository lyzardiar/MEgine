//! Camera stack authoring acceptance through the live Inspector and scene document routes.

mod diagnostics;
mod fixture;
mod input;

use super::{Editor, Result, require};
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::{CameraStack2D, RenderPipelineAsset, RuntimeEntityBinding, SceneEntityBinding};
use me_scene::{TransactionLog, scene_record_id};
use me_ui::UiRect;
use serde::Serialize;
use std::{fs, path::Path};
use winit::{event::ElementState, keyboard::{KeyCode, ModifiersState}};

const FLAG: &str = "--verify-camera-stack-2d-inspector";
const AB: [u8; 3] = [137, 188, 137];
const BA: [u8; 3] = [188, 137, 137];
const CTRL: ModifiersState = ModifiersState::CONTROL;

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected --verify-camera-stack-2d-inspector <output directory>")?;
        let output = std::path::absolute(output)?;
        fs::create_dir_all(&output)?;
        let mut report = Report::default();
        let no_timestamps = args.iter().any(|arg| arg == "--no-gpu-timestamps");
        let cs04 = args.iter().position(|arg| arg == "--cs04-fixture");
        let result = if let Some(index) = cs04 {
            let source = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected --cs04-fixture <missing scene RON>")?;
            std::thread::scope(|scope| -> Result {
                let replay = std::thread::Builder::new().name("camera-stack-cs04".into()).stack_size(16 * 1024 * 1024)
                    .spawn_scoped(scope, || diagnostics::run(&output, &mut report, no_timestamps, Path::new(source)).map_err(|err| err.to_string()))?;
                replay.join().map_err(|_| "CS-04 replay panicked")??;
                Ok(())
            })
        } else { run(&output, &mut report, no_timestamps) };
        report.error = result.as_ref().err().map(ToString::to_string);
        fs::write(output.join("inspector-report.json"), serde_json::to_vec_pretty(&report)?)?;
        result?;
        let cases = if cs04.is_some() { "CS-04" } else { "CS-02/CS-07" };
        println!("Camera Stack 2D Inspector {cases} PASS ({} checkpoints, {} saved scenes)", report.steps.len(), report.scenes.len());
        Ok(())
    })())
}

fn run(output: &Path, report: &mut Report, no_timestamps: bool) -> Result {
    let project = output.join("project");
    report.fixture = Some(fixture::stage(&project)?);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: no_timestamps, enable_validation: true, ..Default::default() })?;
    report.adapter = gpu.caps.adapter_name.clone();
    report.backend = format!("{:?}", gpu.caps.backend);
    let mut editor = Editor::new(gpu, project);
    editor.load(fixture::SOURCE)?;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    editor.state.game_maximize_on_play = false;
    let mut probe = Probe { editor, output, report };
    probe.workspace([1280, 720], 400.0);
    probe.select(fixture::BASE)?;
    probe.reorder()?;
    probe.persistence()
}

#[derive(Default, Serialize)]
struct Report {
    adapter: String,
    backend: String,
    error: Option<String>,
    fixture: Option<fixture::SavedScene>,
    steps: Vec<Step>,
    hits: Vec<input::Hit>,
    pixels: Vec<Pixel>,
    workspaces: Vec<Workspace>,
    scenes: Vec<fixture::SavedScene>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    diagnostics: Vec<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Stack { id: u64, enabled: bool, base_mask: u32, rows: Vec<Row> }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct Row { camera: SceneEntityBinding, mask: u32 }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct State { stack: Stack, dirty: bool, undo: usize, redo: usize, playing: bool, paused: bool }

#[derive(Serialize)]
struct Step { name: String, state: State }

#[derive(Serialize)]
struct Pixel { file: String, size: [u32; 2], point: [u32; 2], rgba: [u8; 4], expected_rgb: [u8; 3], corner: [u8; 4] }

#[derive(Serialize)]
struct Workspace { file: String, size: [u32; 2], inspector_labels: Vec<(String, String)> }

struct Probe<'a> { editor: Editor, output: &'a Path, report: &'a mut Report }

impl Probe<'_> {
    fn entity(&mut self, id: u64) -> Result<Entity> {
        let world = &mut self.editor.app.world;
        world.query::<Entity>().iter(world).find(|&entity| scene_record_id(world, entity) == Some(id))
            .ok_or_else(|| format!("missing fixture entity #{id}").into())
    }

    fn select(&mut self, id: u64) -> Result {
        let entity = self.entity(id)?;
        self.editor.state.select_entity(Some(entity), &self.editor.app);
        Ok(())
    }

    fn record(&mut self, name: &str) -> Result<State> {
        self.record_base(name, fixture::BASE)
    }

    fn record_base(&mut self, name: &str, id: u64) -> Result<State> {
        let entity = self.entity(id)?;
        let world = &self.editor.app.world;
        let stack = world.get::<CameraStack2D>(entity).ok_or("fixture Base has no Camera Stack 2D")?;
        let rows = stack.overlays.iter().map(|overlay| {
            let camera = match overlay.camera {
                RuntimeEntityBinding::Entity { entity, stable_id } => {
                    require(scene_record_id(world, entity) == Some(stable_id), format!("{name}: live reference disagrees with stable ID #{stable_id}"))?;
                    SceneEntityBinding::Entity(stable_id)
                }
                RuntimeEntityBinding::Missing(id) => SceneEntityBinding::Missing(id),
                RuntimeEntityBinding::Unassigned => SceneEntityBinding::Unassigned,
            };
            Ok(Row { camera, mask: overlay.layer_mask })
        }).collect::<Result<Vec<_>>>()?;
        let history = world.resource::<TransactionLog>();
        let editor = &self.editor.state;
        let state = State { stack: Stack { id, enabled: stack.enabled, base_mask: stack.base_layer_mask, rows },
            dirty: editor.scene_dirty, undo: history.undo_len(), redo: history.redo_len(), playing: editor.is_playing, paused: editor.is_paused };
        self.report.steps.push(Step { name: name.into(), state: state.clone() });
        Ok(state)
    }

    fn expect(&mut self, name: &str, expected: &State) -> Result {
        let actual = self.record(name)?;
        require(&actual == expected, format!("{name}: expected {expected:?}, got {actual:?}"))
    }

    fn capture_game(&mut self, name: &str, expected: [u8; 3]) -> Result {
        let image = self.editor.compositor.capture_game(&mut self.editor.app, &mut self.editor.state, UiRect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 })?;
        let size = [image.width(), image.height()];
        require(size == [320, 180], format!("{name}: wrong Game target {size:?}"))?;
        let (rgba, corner) = (image.get_pixel(160, 90).0, image.get_pixel(4, 4).0);
        let file = format!("{name}-game.png");
        image.save(self.output.join(&file))?;
        self.report.pixels.push(Pixel { file, size, point: [160, 90], rgba, expected_rgb: expected, corner });
        require(rgba[3] == 255 && rgba[..3].iter().zip(expected).all(|(got, want)| got.abs_diff(want) <= 1) && corner == [0, 0, 0, 255],
            format!("{name}: center {rgba:?}, expected {expected:?} with opaque alpha, corner {corner:?}"))
    }

    fn capture_workspace(&mut self, name: &str) -> Result {
        self.editor.frame()?;
        let target = &self.editor.target;
        let size = [target.width, target.height];
        let file = format!("{name}-inspector.png");
        image::save_buffer(self.output.join(&file), &target.readback_rgba8(&self.editor.gpu)?, target.width, target.height, image::ColorType::Rgba8)?;
        let inspector_labels = self.editor.tree().iter().filter_map(|(_, node)| {
            let me_ui::WidgetKind::Label { text, .. } = &node.kind else { return None; };
            node.name.starts_with("CameraStack2D_").then(|| (node.name.clone(), text.clone()))
        }).collect();
        self.report.workspaces.push(Workspace { file, size, inspector_labels });
        Ok(())
    }

    fn save(&mut self, name: &str, expected: &State, center_rgb: Option<[u8; 3]>) -> Result<State> {
        let rel = format!("assets/scenes/{name}");
        let path = self.editor.state.project_root.join(&rel);
        self.editor.state.active_scene_path = Some(path.clone());
        let saved_log = format!("Saved scene -> {}", self.editor.state.rel_path(&path));
        self.editor.key(KeyCode::KeyS, CTRL);
        require(self.editor.state.console_logs.back().is_some_and(|entry| entry.message == saved_log), format!("Ctrl+S did not publish {rel}"))?;
        let saved = State { dirty: false, ..expected.clone() };
        self.expect(&format!("save-{name}"), &saved)?;
        self.report.scenes.push(fixture::verify_saved(&path, &rel, &saved.stack, center_rgb)?);
        Ok(saved)
    }

    fn reopen(&mut self, tag: &str, name: &str, expected: &State) -> Result<State> {
        self.editor.load(&format!("assets/scenes/{name}"))?;
        self.select(fixture::BASE)?;
        let reopened = State { undo: 0, redo: 0, dirty: false, ..expected.clone() };
        self.expect(tag, &reopened)?;
        Ok(reopened)
    }

    fn reorder(&mut self) -> Result {
        let baseline = self.record("cs02-initial")?;
        require(baseline == fixture::initial(), format!("unexpected fixture state {baseline:?}"))?;
        self.save("cs02-ab.mscene.ron", &baseline, Some(AB))?;
        self.capture_game("cs02-ab", AB)?;

        let end = self.begin_drag(1, 0)?;
        self.expect("cs02-drag-draft", &baseline)?;
        self.require_drag_preview(true)?;
        self.capture_workspace("cs02-drag-draft")?;
        self.capture_game("cs02-drag-draft", AB)?;
        self.edge(end, ElementState::Released);
        let mut reversed = baseline.committed();
        reversed.stack.rows.swap(0, 1);
        self.expect("cs02-drag-release", &reversed)?;
        self.capture_workspace("cs02-drag-release")?;
        self.capture_game("cs02-drag-release", BA)?;
        let reversed = self.save("cs02-ba.mscene.ron", &reversed, Some(BA))?;

        self.editor.key(KeyCode::KeyZ, CTRL);
        let undone = State { redo: 1, dirty: true, ..baseline };
        self.expect("cs02-undo", &undone)?;
        self.capture_game("cs02-undo", AB)?;
        self.editor.key(KeyCode::KeyY, CTRL);
        self.expect("cs02-redo", &State { dirty: true, ..reversed })?;
        self.capture_game("cs02-redo", BA)?;
        self.editor.key(KeyCode::KeyZ, CTRL);
        self.expect("cs02-keyboard-reset", &undone)?;

        self.focus_action_with_tab(1)?;
        self.expect("cs02-tab-up", &undone)?;
        self.editor.key(KeyCode::Enter, ModifiersState::empty());
        let mut key_up = undone.committed();
        key_up.stack.rows.swap(0, 1);
        self.expect("cs02-keyboard-up", &key_up)?;
        self.capture_game("cs02-keyboard-up", BA)?;
        self.editor.key(KeyCode::Enter, ModifiersState::empty());
        self.expect("cs02-keyboard-first-row-boundary", &key_up)?;

        self.focus_action_with_tab(0)?;
        self.expect("cs02-tab-down", &key_up)?;
        self.editor.key(KeyCode::Space, ModifiersState::empty());
        let mut key_down = key_up.committed();
        key_down.stack.rows.swap(0, 1);
        self.expect("cs02-keyboard-down", &key_down)?;
        self.capture_game("cs02-keyboard-down", AB)?;
        self.editor.key(KeyCode::Space, ModifiersState::empty());
        self.expect("cs02-keyboard-last-row-boundary", &key_down)?;

        let end = self.begin_drag(1, 0)?;
        self.expect("cs02-escape-draft", &key_down)?;
        self.editor.key(KeyCode::Escape, ModifiersState::empty());
        self.expect("cs02-escape", &key_down)?;
        self.require_drag_preview(false)?;
        self.edge(end, ElementState::Released);
        self.expect("cs02-escape-late-release", &key_down)?;
        let same = self.begin_drag(1, 1)?;
        self.edge(same, ElementState::Released);
        self.expect("cs02-same-position", &key_down)
    }

    fn persistence(&mut self) -> Result {
        let fixture = fixture::initial();
        let mut reversed = fixture.clone();
        reversed.stack.rows.swap(0, 1);
        let mut author = self.reopen("cs07-open-ba", "cs02-ba.mscene.ron", &reversed)?;
        self.click("CameraStack2D_Mask_Base")?;
        self.click("CameraStack2D_MaskLayer_3")?;
        self.expect("cs07-base-mask-draft", &author)?;
        self.click("CameraStack2D_MaskCancel")?;
        self.expect("cs07-base-mask-cancel", &author)?;

        self.click("CameraStack2D_Mask_Base")?;
        self.click("CameraStack2D_MaskLayer_3")?;
        self.click("CameraStack2D_MaskApply")?;
        author = author.committed();
        author.stack.base_mask |= 1 << 3;
        self.expect("cs07-base-mask-apply", &author)?;

        self.click("CameraStack2D_Mask_0")?;
        self.click("CameraStack2D_MaskApply")?;
        self.expect("cs07-mask-same-apply", &author)?;
        self.click("CameraStack2D_Mask_0")?;
        self.click_mask_layer(31)?;
        self.expect("cs07-overlay-mask-draft", &author)?;
        self.capture_workspace("cs07-overlay-mask-draft")?;
        self.click("CameraStack2D_MaskApply")?;
        author = author.committed();
        author.stack.rows[0].mask |= 1 << 31;
        self.expect("cs07-overlay-mask-apply", &author)?;
        self.capture_game("cs07-overlay-mask-apply", BA)?;
        let author = self.save("cs07-author.mscene.ron", &author, Some(BA))?;
        self.save("cs07-author.mscene.bin", &author, Some(BA))?;
        self.reopen("cs07-reopen-bin", "cs07-author.mscene.bin", &author)?;
        let mut entry = self.reopen("cs07-reopen-ron", "cs07-author.mscene.ron", &author)?;
        self.capture_game("cs07-reopen-ron", BA)?;

        // Leave live Undo and Redo entries at Play entry while preserving the saved order and pixels.
        self.click("CameraStack2D_Mask_Base")?;
        self.click("CameraStack2D_MaskLayer_5")?;
        self.click("CameraStack2D_MaskApply")?;
        entry = entry.committed();
        entry.stack.base_mask |= 1 << 5;
        self.expect("cs07-entry-mask", &entry)?;
        self.click("CameraStack2D_Mask_0")?;
        self.click("CameraStack2D_MaskLayer_6")?;
        self.click("CameraStack2D_MaskApply")?;
        let mut temporary = entry.committed();
        temporary.stack.rows[0].mask |= 1 << 6;
        self.expect("cs07-entry-redo-source", &temporary)?;
        self.editor.key(KeyCode::KeyZ, CTRL);
        entry.redo = 1;
        self.expect("cs07-entry-history", &entry)?;

        self.workspace([880, 640], 200.0);
        self.verify_narrow_controls()?;
        let end = self.begin_drag(1, 0)?;
        self.expect("cs07-play-entry-draft", &entry)?;
        self.require_drag_preview(true)?;
        self.capture_workspace("cs07-narrow-draft")?;
        self.editor.key(KeyCode::KeyP, CTRL);
        self.edge(end, ElementState::Released);
        let mut playing = State { undo: 0, redo: 0, playing: true, ..entry.clone() };
        self.expect("cs07-play-after-late-release", &playing)?;
        self.require_drag_preview(false)?;
        self.require_read_only("Play")?;
        self.click_if_visible("CameraStack2D_Mask_Base")?;
        self.click_if_visible("CameraStack2D_Up_1")?;
        self.require_no_mask_popup()?;
        self.expect("cs07-play-read-only", &playing)?;
        self.capture_workspace("cs07-narrow-play")?;
        let base = self.entity(fixture::BASE)?;
        self.editor.app.world.get_mut::<CameraStack2D>(base).ok_or("Play Base lost its stack")?.overlays.swap(0, 1);
        playing.stack.rows.swap(0, 1);
        self.expect("cs07-play-runtime-order", &playing)?;
        self.capture_game("cs07-play-runtime-order", AB)?;

        self.editor.key(KeyCode::KeyP, CTRL | ModifiersState::SHIFT);
        playing.paused = true;
        self.expect("cs07-pause", &playing)?;
        self.require_read_only("Paused")?;
        self.click_if_visible("CameraStack2D_Mask_0")?;
        self.require_no_mask_popup()?;
        self.expect("cs07-pause-read-only", &playing)?;
        self.capture_workspace("cs07-narrow-pause")?;
        self.editor.key(KeyCode::KeyP, CTRL);
        self.expect("cs07-stop-restores-entry", &entry)?;
        self.capture_workspace("cs07-narrow-stop")?;
        self.capture_game("cs07-stop", BA)?;

        let reopened = self.reopen("cs07-post-stop-author-file", "cs07-author.mscene.ron", &author)?;
        self.select(fixture::A)?;
        self.editor.state.focus_panel = crate::state::FocusPanel::Hierarchy;
        self.editor.key(KeyCode::Delete, ModifiersState::empty());
        let mut missing = reopened.committed();
        missing.stack.rows[1].camera = SceneEntityBinding::Missing(fixture::A);
        self.select(fixture::BASE)?;
        self.expect("cs07-delete-leaves-missing-id", &missing)?;
        let missing = self.save("cs07-missing.mscene.ron", &missing, None)?;
        self.save("cs07-missing.mscene.bin", &missing, None)?;
        self.reopen("cs07-missing-reopen-bin", "cs07-missing.mscene.bin", &missing)?;
        self.reopen("cs07-missing-reopen-ron", "cs07-missing.mscene.ron", &missing)?;
        self.capture_workspace("cs07-narrow-missing")
    }
}

impl State {
    fn committed(&self) -> Self { Self { dirty: true, undo: self.undo + 1, redo: 0, ..self.clone() } }
}
