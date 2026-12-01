//! Dynamic FA checks against the signed-off project, through the Editor Game host.

mod truth;

use super::require;
use crate::{compositor::EditorCompositor, controls::EditorInputController, font_watcher, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, GameAspect}};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_scene::{SceneName, TransactionLog, UiText};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasFontAssets, CanvasRuntime, PointerAction};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, time::{Duration, Instant}};
use truth::{Truth, equal};
use winit::keyboard::{KeyCode, ModifiersState};

const COLLECTION: &str = "assets/Fonts/MeTestCollection.ttc";
const LATIN: &str = "assets/Fonts/MeTestLatin.ttf";
const REORDER_LABEL: &str = "Reorder UI Text Fallback Fonts";
const TEXT04: &str = "Label_FA04_SharedSymbol";
const INPUT05: &str = "Input_FA05_EditableNotdef";

pub(super) fn run(project: &Path, wide: &Path, output: &Path) -> Result<(), String> {
    let project = project.canonicalize().map_err(error)?;
    let wide = wide.canonicalize().map_err(error)?;
    let output = output_path(output)?;
    require(!output.starts_with(&project), "FA artifact directory must be outside the source project")?;
    let truth = Truth::load(&project)?;
    let wide_bytes = fs::read(&wide).map_err(error)?;
    let wide_summary = me_asset::FontSummary::from_bytes(Path::new(LATIN), &wide_bytes, Default::default()).map_err(error)?;
    require(wide_summary.family_name == "MeTestLatin" && wide_bytes != fs::read(project.join(LATIN)).map_err(error)?, "--wide-font must be the same-family replacement for MeTestLatin")?;
    let original = inventory(&project)?;
    let size = &truth.resolutions;
    fs::create_dir_all(&output).map_err(error)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(error)?;
    let format = OffscreenCaptureTarget::new(&gpu, 1, 1).format;
    let mut results = Vec::new();
    for &[width, height] in size {
        for case in ["FA-02", "FA-04", "FA-05", "FA-06", "FA-07"] {
            let label = format!("{width}x{height} {case}");
            let folder = output.join(format!("{width}x{height}-{case}"));
            let mut frames = Vec::new();
            let mut actions = Vec::new();
            let mut frame_errors = Vec::new();
            let result = (|| {
                fs::create_dir_all(&folder).map_err(error)?;
                let stage = me_project::StagingDir::new(&output).map_err(error)?;
                for path in original.keys() {
                    let target = stage.path().join(path);
                    fs::create_dir_all(target.parent().ok_or("fixture file has no parent")?).map_err(error)?;
                    fs::copy(project.join(path), target).map_err(error)?;
                }
                let mut host = Host::open(stage.path(), [width, height], &truth.scene, EditorCompositor::new(gpu.clone(), format))?;
                let mut proof = Proof { truth: &truth, dir: &folder, frames: &mut frames, actions: &mut actions, errors: &mut frame_errors };
                match case {
                    "FA-02" => face_switch(&mut host, &mut proof),
                    "FA-04" => reorder(&mut host, &mut proof),
                    "FA-05" => edit_input(&mut host, &mut proof),
                    "FA-06" => restore_font(&mut host, &mut proof),
                    "FA-07" => hot_replace(&mut host, &mut proof, &wide_bytes),
                    _ => unreachable!(),
                }
            })();
            frame_errors.extend(result.err());
            let pass = frame_errors.is_empty();
            let status = if pass { "PASS".into() } else { format!("FAIL ({}); {}", frame_errors.len(), frame_errors[0]) };
            println!("{label}: {status}");
            results.push(json!({ "size": [width, height], "case": case, "pass": pass, "errors": frame_errors, "frames": frames, "actions": actions }));
        }
    }
    let unchanged = inventory(&project)? == original && digest(&fs::read(wide).map_err(error)?) == digest(&wide_bytes);
    let failures = results.iter().filter(|record| record["pass"] != true).count();
    let receipt = json!({ "fixture": project, "truth_blake3": original.get(Path::new("scripts/fa_truth.json")), "wide_blake3": digest(&wide_bytes),
        "source_unchanged": unchanged, "passed": results.len() - failures, "failed": failures, "results": results });
    fs::write(output.join("fa-dynamics.json"), serde_json::to_vec_pretty(&receipt).map_err(error)?).map_err(error)?;
    require(unchanged && failures == 0, format!("formal FA: {failures}/{} failed; source unchanged={unchanged}; see fa-dynamics.json", results.len()))
}

fn output_path(path: &Path) -> Result<PathBuf, String> {
    let path = std::path::absolute(path).map_err(error)?;
    require(!path.components().any(|part| matches!(part, std::path::Component::ParentDir)), "FA output must not contain ..")?;
    let ancestor = path.ancestors().find(|ancestor| ancestor.exists()).ok_or("output has no existing ancestor")?;
    Ok(ancestor.canonicalize().map_err(error)?.join(path.strip_prefix(ancestor).map_err(error)?))
}

fn inventory(root: &Path) -> Result<std::collections::BTreeMap<PathBuf, String>, String> {
    fn collect(root: &Path, current: &Path, files: &mut std::collections::BTreeMap<PathBuf, String>) -> Result<(), String> {
        for entry in fs::read_dir(current).map_err(error)? {
            let entry = entry.map_err(error)?;
            let path = entry.path();
            let kind = entry.file_type().map_err(error)?;
            require(!kind.is_symlink() && path.canonicalize().map_err(error)?.starts_with(root), "fixture contains an external link")?;
            if kind.is_dir() { collect(root, &path, files)?; }
            else if kind.is_file() { files.insert(path.strip_prefix(root).map_err(error)?.into(), digest(&fs::read(&path).map_err(error)?)); }
        }
        Ok(())
    }
    let mut files = std::collections::BTreeMap::new();
    collect(root, root, &mut files)?;
    Ok(files)
}

struct Host {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
    controls: EditorInputController,
    slot: UiRect,
    tree: UiTree,
    start: Instant,
    frame: u64,
}

impl Host {
    fn open(root: &Path, [width, height]: [u32; 2], scene_path: &str, compositor: EditorCompositor) -> Result<Self, String> {
        let project = me_project::Project::open(root).map_err(error)?;
        let scene = project.scene(None, me_project::Role::Editor, true).map_err(error)?;
        equal("project", "startup scene", &scene.relative, &PathBuf::from(scene_path))?;
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(project.root, project.assets);
        state.open_scene_document(&scene.absolute, &mut app)?;
        state.game_aspect = GameAspect::Free;
        app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        app.tick_edit_only();
        let slot = UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
        let mut tree = UiTree::new();
        let node = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() }, UiStyle { width: Some(slot.width), height: Some(slot.height), corner_radius: 0.0, ..Default::default() });
        tree.set_root(node);
        tree.compute_layout(slot.width, slot.height);
        Ok(Self { app, state, compositor, controls: EditorInputController::default(), slot, tree, start: Instant::now(), frame: 0 })
    }

    fn entity(&self, name: &str) -> Result<Entity, String> {
        #[allow(deprecated)]
        self.app.world.iter_entities().find(|entity| entity.get::<SceneName>().is_some_and(|label| label.0 == name))
            .map(|entity| entity.id()).ok_or_else(|| format!("missing fixture entity {name}"))
    }

    fn epoch(&self) -> u64 { self.app.world.get_resource::<CanvasFontAssets>().map_or(0, CanvasFontAssets::epoch) }

    fn command(&mut self, id: &str) -> Result<(), String> {
        require(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), format!("unhandled Editor command {id}"))
    }

    fn select(&mut self, name: &str) -> Result<(), String> {
        let target = self.entity(name)?;
        self.state.focus_panel = FocusPanel::Hierarchy;
        self.state.select_entity(Some(target), &self.app);
        Ok(())
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.controls.modifiers = ModifiersState::default();
    }

    fn input(&self) -> Result<me_ui_bridge::CanvasInputState, String> {
        let entity = self.entity(INPUT05)?;
        self.app.world.resource::<CanvasRuntime>().input_state(&self.app.world, entity).ok_or("missing input geometry".into())
    }

    fn history(&self) -> (usize, usize, Option<String>, Option<String>) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len(), log.last_undo_label().map(str::to_owned), log.last_redo_label().map(str::to_owned))
    }
}

struct Proof<'a> { truth: &'a Truth, dir: &'a Path, frames: &'a mut Vec<Value>, actions: &'a mut Vec<Value>, errors: &'a mut Vec<String> }

impl Proof<'_> {
    fn capture(&mut self, host: &mut Host, stage: &str, epoch_delta: u64, ids: &[&str]) -> Result<String, String> {
        let before = host.epoch();
        let generation = host.compositor.canvas_atlas.cache_stamp().1;
        host.frame += 1;
        font_watcher::frame_start(&mut host.state, &mut host.app, &mut host.compositor, host.start + Duration::from_millis(50 * host.frame));
        host.state.sync_game_slot(&mut host.app, host.slot);
        host.state.flush_game_input(&mut host.app);
        let image = host.compositor.capture_game(&mut host.app, &mut host.state, host.slot).map_err(error)?;
        let hash = digest(image.as_raw());
        let epoch = host.epoch();
        let frame_epoch = host.app.world.resource::<CanvasRuntime>().frame().font_epoch();
        let path = format!("{stage}.png");
        image.save(self.dir.join(&path)).map_err(error)?;
        let mut row = json!({ "stage": stage, "frame": host.frame, "epoch_before": before, "epoch": epoch, "game_epoch": frame_epoch,
            "atlas_before": generation, "atlas": host.compositor.canvas_atlas.cache_stamp().1, "rgba_blake3": hash, "png": path, "checks": [] });
        let mut errors = Vec::new();
        for id in ids {
            let result = self.truth.check(host, id, &image);
            row["checks"].as_array_mut().unwrap().push(match result {
                Ok(value) => json!({ "id": id, "actual": value }),
                Err(error) => { errors.push(error.clone()); json!({ "id": id, "error": error }) }
            });
        }
        self.frames.push(row);
        errors.extend([
            equal(stage, "capture dimensions", &image.dimensions(), &(host.slot.width as u32, host.slot.height as u32)),
            equal(stage, "first-frame publication epoch", &epoch, &(before + epoch_delta)),
            equal(stage, "Game frame epoch", &frame_epoch, &epoch),
            equal(stage, "Canvas atlas reset count", &host.compositor.canvas_atlas.cache_stamp().1, &(generation + epoch_delta)),
        ].into_iter().filter_map(Result::err));
        self.errors.extend(errors.into_iter().map(|error| format!("{stage}: {error}")));
        Ok(hash)
    }
}

fn face_switch(host: &mut Host, proof: &mut Proof<'_>) -> Result<(), String> {
    proof.capture(host, "face-1", 1, &["FA-02a"])?;
    let font = host.state.project_root.join(COLLECTION);
    let meta = |path: &Path| AssetMeta::read(path, COLLECTION, ImporterKind::Font).map_err(error);
    let old = meta(&font)?;
    equal("FA-02a", "authored face", &old.font.face_index, &1)?;
    host.state.focus_panel = FocusPanel::Project;
    crate::control_actions::inspect_asset(&mut host.state, font.clone());
    crate::font_importer::sync(&mut host.state, &host.app);
    host.command("FontFacePrevBtn")?;
    equal("FA-02b", "preview leaves epoch", &host.epoch(), &1)?;
    equal("FA-02b", "preview leaves sidecar", &meta(&font)?.font.face_index, &1)?;
    host.command("FontImportApplyBtn")?;
    let new = meta(&font)?;
    proof.actions.push(json!({ "action": "apply", "faces": [old.font.face_index, new.font.face_index], "guid_before": old.guid, "guid_after": new.guid }));
    equal("FA-02b", "applied face", &new.font.face_index, &0)?;
    equal("FA-02b", "GUID", &new.guid, &old.guid)?;
    proof.capture(host, "face-0-first-publication", 1, &["FA-02b"])?;
    require(!host.state.scene_dirty, "FA-02 changed scene dirty flag")
}

fn stack(host: &Host) -> Result<Vec<me_base::FontAssetRef>, String> {
    host.app.world.get::<UiText>(host.entity(TEXT04)?).map(|text| text.fallback_fonts.clone()).ok_or("missing fallback list".into())
}

fn reorder(host: &mut Host, proof: &mut Proof<'_>) -> Result<(), String> {
    let baseline = proof.capture(host, "authored-order", 1, &["FA-04a"])?;
    host.select(TEXT04)?;
    let before = host.history();
    let authored = stack(host)?;
    require(authored.len() == 2, "FA-04 expects two fallback slots")?;
    host.command("UiTextFbUp_1")?;
    proof.actions.push(json!({ "action": "reorder", "history_before": before, "history_after": host.history(), "stack_before": authored, "stack_after": stack(host)? }));
    equal("FA-04b", "undo count", &host.history().0, &(before.0 + 1))?;
    equal("FA-04b", "transaction label", &host.history().2.as_deref(), &Some(REORDER_LABEL))?;
    equal("FA-04b", "fallback order", &stack(host)?, &vec![authored[1].clone(), authored[0].clone()])?;
    let changed = proof.capture(host, "reordered", 0, &["FA-04b"])?;
    require(changed != baseline, "FA-04 reorder left Game RGBA unchanged")?;
    host.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    proof.actions.push(json!({ "action": "undo", "history": host.history(), "stack": stack(host)? }));
    equal("FA-04c", "undo count", &host.history().0, &before.0)?;
    equal("FA-04c", "redo label", &host.history().3.as_deref(), &Some(REORDER_LABEL))?;
    equal("FA-04c", "fallback order", &stack(host)?, &authored)?;
    equal("FA-04c", "restored RGBA", &proof.capture(host, "undo", 0, &["FA-04c"])?, &baseline)
}

fn edit_input(host: &mut Host, proof: &mut Proof<'_>) -> Result<(), String> {
    let baseline = proof.capture(host, "edit-baseline", 1, &["FA-05a", "FA-05b-start"])?;
    host.select(TEXT04)?;
    host.command("UiTextFbUp_1")?;
    host.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    let author_stack = stack(host)?;
    let history = host.history();
    let dirty = host.state.scene_dirty;
    require(dirty && history.1 == 1 && history.3.as_deref() == Some(REORDER_LABEL), "FA-05 could not seed author history")?;
    host.command("PlayButton")?;
    require(host.state.is_playing, "FA-05 did not enter Play")?;
    host.state.game_window_focus(&mut host.app, true);
    proof.capture(host, "play-start", 0, &["FA-05b-start"])?;
    for action in [PointerAction::Press(me_platform::MouseButton::Left), PointerAction::Release(me_platform::MouseButton::Left)] {
        require(host.state.game_pointer(&host.tree, [235.0, 283.0], action), "FA-05 input click was not routed to Game")?;
    }
    host.state.flush_game_pointer(&mut host.app);
    for (key, caret) in [(KeyCode::Home, 0), (KeyCode::ArrowRight, 1), (KeyCode::ArrowRight, 2)] {
        host.key(key, ModifiersState::default());
        host.state.flush_game_input(&mut host.app);
        let actual = host.input()?.caret_index;
        proof.actions.push(json!({ "action": format!("{key:?}"), "caret": actual, "expected": caret }));
        equal("FA-05b", "caret replay", &actual, &Some(caret))?;
    }
    host.key(KeyCode::Backspace, ModifiersState::default());
    proof.capture(host, "backspace", 0, &["FA-05a", "FA-05b-end"])?;
    host.state.game_window_focus(&mut host.app, false);
    proof.capture(host, "blur", 0, &["FA-05b-blur"])?;
    host.command("PlayButton")?;
    require(!host.state.is_playing, "FA-05 did not Stop")?;
    proof.actions.push(json!({ "action": "stop", "history_before_play": history, "history_after_stop": host.history(),
        "dirty_before_play": dirty, "dirty_after_stop": host.state.scene_dirty }));
    equal("FA-05 Stop", "author font stack", &stack(host)?, &author_stack)?;
    equal("FA-05 Stop", "author history", &host.history(), &history)?;
    equal("FA-05 Stop", "author dirty flag", &host.state.scene_dirty, &dirty)?;
    equal("FA-05 Stop", "restored RGBA", &proof.capture(host, "stop", 0, &["FA-05a", "FA-05b-start"])?, &baseline)
}

fn restore_font(host: &mut Host, proof: &mut Proof<'_>) -> Result<(), String> {
    let label = "Label_FA06_ExplicitLatin";
    let font = host.state.project_root.join(LATIN);
    let sidecar = AssetMeta::sidecar_path(&font);
    let hold = host.state.project_root.join("hold.ttf");
    let hold_meta = AssetMeta::sidecar_path(&hold);
    let authored = host.app.world.get::<UiText>(host.entity(label)?).ok_or("missing FA-06 text")?.font.clone();
    let baseline = proof.capture(host, "original", 1, &["FA-06-restored"])?;
    fs::rename(&font, &hold).map_err(error)?;
    fs::rename(&sidecar, &hold_meta).map_err(error)?;
    proof.capture(host, "missing-first-publication", 1, &["FA-06-missing"])?;
    equal("FA-06 missing", "author reference", &host.app.world.get::<UiText>(host.entity(label)?).and_then(|text| text.font.clone()), &authored)?;
    fs::rename(hold, &font).map_err(error)?;
    fs::rename(hold_meta, sidecar).map_err(error)?;
    equal("FA-06 restored", "restored RGBA", &proof.capture(host, "restored-first-publication", 1, &["FA-06-restored"])?, &baseline)?;
    require(!host.state.scene_dirty, "FA-06 dirtied the scene")
}

fn hot_replace(host: &mut Host, proof: &mut Proof<'_>, wide: &[u8]) -> Result<(), String> {
    let font = host.state.project_root.join(LATIN);
    let sidecar = AssetMeta::sidecar_path(&font);
    let meta = fs::read(&sidecar).map_err(error)?;
    let normal = proof.capture(host, "normal", 1, &["FA-03"])?;
    fs::write(&font, b"\0\x01\0\0").map_err(error)?;
    equal("FA-07", "half-write RGBA", &proof.capture(host, "pending", 0, &["FA-03"])?, &normal)?;
    fs::write(&font, wide).map_err(error)?;
    let replaced = proof.capture(host, "wide-first-publication", 1, &["FA-07"])?;
    require(normal != replaced, "FA-07 replacement left Game RGBA unchanged")?;
    equal("FA-07", "duplicate RGBA", &proof.capture(host, "wide-duplicate", 0, &["FA-07"])?, &replaced)?;
    equal("FA-07", "Latin sidecar bytes", &fs::read(sidecar).map_err(error)?, &meta)?;
    require(!host.state.scene_dirty, "FA-07 dirtied the scene")
}

fn digest(bytes: &[u8]) -> String { blake3::hash(bytes).to_hex().to_string() }
pub(super) fn error(error: impl std::fmt::Display) -> String { error.to_string() }
