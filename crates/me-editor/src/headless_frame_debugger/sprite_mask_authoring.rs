//! Offscreen Sprite Mask authoring through the ordinary Editor layout and input routes.

mod cases;

use super::{Editor, Result, require, rgba};
use crate::{controls::hover_name, keyboard::EditorKeyInput};
use image::RgbaImage;
use me_base::Vec3;
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::{SpriteMask2D, SpriteMaskInteraction, SpriteRenderer};
use me_scene::{TransactionLog, scene_record_id};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree};
use serde_json::{Value, json};
use std::{fs, path::{Component, Path}, time::{SystemTime, UNIX_EPOCH}};
use winit::{event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

const FLAG: &str = "--verify-sprite-mask-authoring";
const EVIDENCE: &str = "tmp/docs-artifacts/sprite-mask-2d";
const PACK: &str = "assets/sprite-mask-2d";
const SHEET: &str = "assets/Textures/MaskSheet.png";
const MASK: u64 = 11;
const RECEIVER: u64 = 21;
const SOURCE: &str = "SpriteMask2D_Source";
const CUTOFF: &str = "SpriteMask2D_Cutoff";
const RANGE: &str = "SpriteMask2D_Range";
const LOWER_LAYER: &str = "SpriteMask2D_LowerLayer";
const LOWER_ORDER: &str = "SpriteMask2D_LowerOrder";
const UPPER_LAYER: &str = "SpriteMask2D_UpperLayer";
const UPPER_ORDER: &str = "SpriteMask2D_UpperOrder";
const SWAP: &str = "SpriteMask2D_SwapBounds";
const INTERACTION: &str = "SpriteMask2D_Interaction";
const K: [u8; 4] = [0, 0, 0, 255];
const G: [u8; 4] = [0, 255, 0, 255];
const KEYS: ModifiersState = ModifiersState::empty();
const CTRL: ModifiersState = ModifiersState::CONTROL;

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).map_or_else(|| Path::new(EVIDENCE).join("authoring"), |arg| Path::new(arg).to_owned());
        let no_timestamps = args.iter().any(|arg| arg == "--no-gpu-timestamps");
        verify_on_worker(std::env::current_dir()?, output, no_timestamps)
    })())
}

fn verify_on_worker(root: std::path::PathBuf, output: std::path::PathBuf, no_timestamps: bool) -> Result {
    std::thread::Builder::new().name("sprite-mask-authoring".into()).stack_size(8 * 1024 * 1024)
        .spawn(move || verify(&root, &output, no_timestamps).map_err(|error| error.to_string()))?
        .join().map_err(|_| "Sprite Mask authoring verification thread panicked")??;
    Ok(())
}

#[test]
fn sprite_mask_authoring_replay() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    verify_on_worker(root.clone(), root.join(EVIDENCE).join("integration"), false).unwrap();
}

fn verify(root: &Path, output: &Path, no_timestamps: bool) -> Result {
    let evidence = root.join(EVIDENCE);
    let output = std::path::absolute(output)?;
    require(output.starts_with(&evidence) && !output.components().any(|part| part == Component::ParentDir), format!("output must be under {EVIDENCE}"))?;
    fs::create_dir_all(&evidence)?;
    let evidence = evidence.canonicalize()?;
    // Walk existing ancestors before creating directories, including junctions on Windows.
    let ancestor = output.ancestors().find(|path| path.exists()).ok_or("missing output ancestor")?;
    require(ancestor.canonicalize()?.starts_with(&evidence), format!("output resolves outside {EVIDENCE}"))?;
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    require(output.starts_with(&evidence), format!("output resolves outside {EVIDENCE}"))?;

    let mut cases = Vec::new();
    let setup = (|| -> Result<_> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let project = output.join(format!("project-{}-{nonce}", std::process::id()));
        fs::create_dir(&project)?;
        crate::headless_canvas::copy_fixture(&root.join(PACK), &project)?;
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: no_timestamps, enable_validation: true, ..Default::default() })?;
        Ok(Probe { editor: Editor::new(gpu, project), steps: Vec::new() })
    })();
    let mut adapter = None;
    match setup {
        Ok(mut probe) => {
            adapter = Some(crate::gpu_label(&probe.editor.gpu));
            for (name, check) in cases::CHECKS {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&mut probe)));
                let panicked = result.is_err();
                let error = match result {
                    Ok(result) => result.err().map(|error| error.to_string()),
                    Err(error) => Some(format!("verification panicked: {}", error.downcast_ref::<String>().map(String::as_str)
                        .or_else(|| error.downcast_ref::<&str>().copied()).unwrap_or("unknown panic"))),
                };
                println!("Sprite Mask authoring {name}: {}", error.as_deref().unwrap_or("passed"));
                cases.push(json!({"name": name, "passed": error.is_none(), "error": error, "steps": std::mem::take(&mut probe.steps)}));
                if panicked { break; }
            }
        }
        Err(error) => cases.push(json!({"name": "fixture and offscreen GPU setup", "passed": false, "error": error.to_string()})),
    }
    let passed = cases.iter().filter(|case| case["passed"] == true).count();
    let failed = cases.len() - passed;
    let exit_code = u8::from(failed != 0);
    let report = serde_json::to_vec_pretty(&json!({"schema_version": 1, "adapter": adapter, "fixture": PACK, "exit_code": exit_code,
        "passed": passed, "failed": failed, "cases": cases}))?;
    let path = output.join("authoring-report.json");
    fs::write(&path, &report)?;
    println!("Sprite Mask authoring: {passed} passed, {failed} failed, exit={exit_code}, BLAKE3={} ({})", blake3::hash(&report), path.display());
    require(failed == 0, format!("{failed} Sprite Mask authoring checks failed; see {}", path.display()))
}

struct Probe {
    editor: Editor,
    steps: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
struct Author {
    mask: SpriteMask2D,
    interaction: SpriteMaskInteraction,
}

impl Probe {
    fn open(&mut self, scene: &str) -> Result {
        let editor = &mut self.editor;
        if editor.state.is_playing { editor.click("PlayButton")?; }
        editor.load(&format!("assets/scenes/{scene}.mscene.ron"))?;
        editor.controls = Default::default();
        editor.state.game_maximize_on_play = false;
        editor.state.show_grid = false;
        editor.state.rect_tool = false;
        editor.state.insp_scroll = 0.0;
        editor.state.scene_is_2d = true;
        editor.state.cam_target = Vec3::new(-3.5, 1.3125, 0.0);
        editor.state.cam_distance = 6.25;
        editor.state.game_aspect = crate::state::GameAspect::Ratio16x9;
        editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        let tabs = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
        let split = |axis, ratio, first, second| Box::new(DockNode::Split { axis, ratio, first, second });
        let width = editor.target.width as f32;
        let bar = crate::dock_host::DOCK_SPLIT_PX;
        let left = 180.0;
        let middle = width - left - bar;
        editor.state.dock.main = *split(SplitAxis::Horizontal, left / (width - bar), tabs("hierarchy", "Hierarchy"),
            split(SplitAxis::Horizontal, (middle - bar - 200.0) / (middle - bar),
                split(SplitAxis::Vertical, 0.55, tabs("scene_view", "Scene"), tabs("game_view", "Game")), tabs("inspector", "Inspector")));
        editor.state.dock.maximized = None;
        Ok(())
    }

    fn entity(&mut self, id: u64) -> Result<Entity> {
        let world = &mut self.editor.app.world;
        world.query::<Entity>().iter(world).find(|&entity| scene_record_id(world, entity) == Some(id)).ok_or_else(|| format!("missing stable scene entity {id}").into())
    }

    fn select(&mut self, id: u64) -> Result {
        let entity = self.entity(id)?;
        self.editor.click(&format!("EntityRow_{}", entity.to_bits()))?;
        require(self.editor.state.selected == Some(entity), format!("Hierarchy did not select stable entity {id}"))
    }

    fn author(&mut self) -> Result<Author> {
        let mask = self.entity(MASK)?;
        let receiver = self.entity(RECEIVER)?;
        let world = &self.editor.app.world;
        Ok(Author { mask: world.get::<SpriteMask2D>(mask).ok_or("fixture M1 has no SpriteMask2D")?.clone(),
            interaction: world.get::<SpriteRenderer>(receiver).ok_or("fixture receiver has no SpriteRenderer")?.mask_interaction })
    }

    fn history(&self) -> [usize; 2] {
        let log = self.editor.app.world.resource::<TransactionLog>();
        [log.undo_len(), log.redo_len()]
    }

    fn checkpoint(&mut self, name: &str) -> Result {
        let author = self.author()?;
        self.steps.push(json!({"name": name, "author": author, "history": self.history(), "dirty": self.editor.state.scene_dirty}));
        Ok(())
    }

    fn transaction(&mut self, name: &str, edit: impl FnOnce(&mut Self) -> Result, expect: impl FnOnce(&mut Author)) -> Result {
        let before = self.author()?;
        self.transaction_from(name, before, edit, expect)
    }

    fn transaction_from(&mut self, name: &str, before: Author, edit: impl FnOnce(&mut Self) -> Result, expect: impl FnOnce(&mut Author)) -> Result {
        let history = self.history();
        require(history[1] == 0, format!("{name} setup has a redo branch: {history:?}"))?;
        let mut expected = before.clone();
        expect(&mut expected);
        require(before != expected, format!("{name} sets the existing author value"))?;
        edit(self)?;
        self.checkpoint(name)?;
        require(self.author()? == expected && self.history() == [history[0] + 1, 0], format!("{name} did not commit exactly the expected change and one Undo entry"))?;
        self.editor.key(KeyCode::KeyZ, CTRL);
        self.checkpoint(&format!("{name} Undo"))?;
        require(self.author()? == before && self.history() == [history[0], 1], format!("{name} Undo did not restore author data and move the entry to Redo"))?;
        self.editor.key(KeyCode::KeyY, CTRL);
        self.checkpoint(&format!("{name} Redo"))?;
        require(self.author()? == expected && self.history() == [history[0] + 1, 0], format!("{name} Redo did not restore the edited data and history"))
    }

    fn center(&mut self, id: &str) -> Result<[f32; 2]> {
        let at = self.reveal(id)?;
        let tree = self.editor.tree();
        let body = rect(&tree, "InspectorBody")?;
        let hit = hover_name(&tree, at[0], at[1]);
        self.steps.push(json!({"control": id, "inspector_width": body.width, "center": at, "hit": hit}));
        require(hit == id, format!("{id} center {at:?} hit {hit:?} in Inspector width {:.1}, expected {id} at 200 px", body.width))?;
        Ok(at)
    }

    fn reveal(&mut self, id: &str) -> Result<[f32; 2]> {
        let tree = self.editor.tree();
        let body = rect(&tree, "InspectorBody")?;
        let at = center(rect(&tree, id)?);
        if !body.contains(at[0], at[1]) {
            self.move_to(center(body));
            let tree = self.editor.tree();
            let scroll = (body.y + body.height * 0.5 - at[1]) / 66.0;
            self.editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, scroll), Some(&tree), &mut self.editor.state, &mut self.editor.app);
        }
        let tree = self.editor.tree();
        let body = rect(&tree, "InspectorBody")?;
        let bounds = rect(&tree, id)?;
        let [x, y] = center(bounds);
        require((body.width - 200.0).abs() <= 1.0 && bounds.width > 0.0 && bounds.height > 0.0 && body.contains(x, y),
            format!("{id} center ({x:.1}, {y:.1}) is outside the 200 px Inspector"))?;
        Ok([x, y])
    }

    fn control(&mut self, id: &str) -> Result {
        let at = self.center(id)?;
        self.editor.click_at(at);
        Ok(())
    }

    fn move_to(&mut self, [x, y]: [f32; 2]) {
        let tree = self.editor.tree();
        self.editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.editor.state, &mut self.editor.app);
    }

    fn edge(&mut self, edge: ElementState) {
        let editor = &mut self.editor;
        let tree = editor.tree();
        editor.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
        editor.state.flush_game_input(&mut editor.app);
        editor.app.tick_edit_only();
    }

    fn input_number(&mut self, id: &str, value: &str) -> Result {
        self.control(id)?;
        self.editor.key(KeyCode::KeyA, CTRL);
        let editor = &mut self.editor;
        editor.controls.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(value) },
            &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
        self.editor.key(KeyCode::Enter, KEYS);
        Ok(())
    }

    fn game(&mut self, size: [u32; 2]) -> Result<RgbaImage> {
        let editor = &mut self.editor;
        let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, UiRect { x: 0.0, y: 0.0, width: size[0] as f32, height: size[1] as f32 })?;
        require([image.width(), image.height()] == size, format!("Game capture size {:?}, expected {size:?}", image.dimensions()))?;
        Ok(image)
    }

    fn pixels(&mut self, name: &str, size: [u32; 2], truth: &[([u32; 2], [u8; 4])]) -> Result<RgbaImage> {
        let image = self.game(size)?;
        let samples: Vec<_> = truth.iter().map(|&([x, y], expected)| {
            let [x, y] = if size[0] == 640 { [2 * x + 1, 2 * y + 1] } else { [x, y] };
            ([x, y], image.get_pixel(x, y).0, expected)
        }).collect();
        self.steps.push(json!({"name": name, "size": size, "samples": samples.iter().map(|(at, actual, expected)| json!({"at": at, "actual": actual, "expected": expected})).collect::<Vec<_>>() }));
        for (at, actual, expected) in samples {
            require(actual == expected, format!("{name} at {at:?}: {actual:?}, expected {expected:?}"))?;
        }
        Ok(image)
    }

    fn frame(&mut self) -> Result<(UiTree, RgbaImage)> {
        let editor = &mut self.editor;
        let size = [editor.target.width, editor.target.height];
        let (_, paint) = editor.state.build_live_viewport_tree(&mut editor.app, size, |tree| editor.compositor.collect_ui_paint(tree));
        let (scene, preview, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
        let (tree, paint) = editor.state.build_live_viewport_tree(&mut editor.app, size, |tree| editor.compositor.collect_ui_paint(tree));
        editor.draw_frame(&paint, [&scene, &preview, &game])?;
        Ok((tree, rgba(size, editor.target.readback_rgba8(&editor.gpu)?)?))
    }
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    crate::workspace::find_rect(tree, id).ok_or_else(|| format!("missing laid-out control {id}").into())
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }
