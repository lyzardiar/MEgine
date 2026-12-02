//! Windowless PV-01–07 replay of the fixed six-instance authoring fixture.

mod invalid;
mod observe;

use super::{Editor, Result, editor::{label, node}, evidence_dir, require, write_prefab};
use crate::inspector_panel::prefab::{apply, prefab_ops};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_scene::{PrefabAsset, PrefabSourceRef, SceneAsset};
use observe::{Snapshot, capture, file_tree, hash_file};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, sync::Arc};
use winit::{event::MouseButton, keyboard::KeyCode};

const FIXTURE: &str = "assets/prefab-variants";
const TRUTH: &str = "assets/prefab-variants/repros/pv-truth.json";
const IMAGE_FOLD: &str = "Fold_UiImage";
const IMAGE_COLOR: &str = "OpenColor_UiImage";

#[derive(Deserialize)]
struct Truth {
    version: u32,
    scene: String,
    sizes: [[u32; 2]; 2],
    slot_order: Vec<String>,
    palette_rgba: BTreeMap<String, [u8; 4]>,
    instances: Vec<Slot>,
    assets: BTreeMap<String, Asset>,
    scene_guid: String,
    graphic: Graphic,
    reference: Reference,
    cases: BTreeMap<String, Vec<Step>>,
}

#[derive(Deserialize)]
struct Slot { slot: String, source: String, members: BTreeMap<u64, u64>, rect: [f32; 4], sample: [u32; 2] }

#[derive(Deserialize)]
struct Asset { path: String, guid: String }

#[derive(Deserialize)]
struct Graphic { member: u64, color_key: String, tags: BTreeMap<String, String>, tag_origin: BTreeMap<String, String> }

#[derive(Deserialize)]
struct Reference { member: u64, destination_member: u64, field: String }

#[derive(Deserialize)]
struct Step { id: String, operation: Value, expect: Value }

impl Truth {
    fn step(&self, case: &str, id: &str) -> Result<&Step> {
        self.cases.get(case).and_then(|steps| steps.iter().find(|step| step.id == id))
            .ok_or_else(|| format!("missing truth for {case}/{id}").into())
    }

    fn asset(&self, key: &str) -> Result<&Asset> {
        self.assets.get(key).ok_or_else(|| format!("unknown fixture asset {key}").into())
    }

    fn color(&self, code: &str) -> Result<[f32; 4]> {
        Ok(self.palette_rgba.get(code).ok_or_else(|| format!("unknown fixture color {code}"))?.map(|value| f32::from(value) / 255.0))
    }

    fn graphic_id(&self, operation: &Value) -> Result<u64> {
        require(operation["member"].as_u64() == Some(self.graphic.member), "operation must target the graphic member")?;
        let slot = string(operation, "slot")?;
        self.instances.iter().find(|item| item.slot == slot).and_then(|item| item.members.get(&self.graphic.member)).copied()
            .ok_or_else(|| format!("missing graphic in slot {slot}").into())
    }
}

impl Asset {
    fn source(&self) -> Result<PrefabSourceRef> {
        Ok(PrefabSourceRef { guid: Some(self.guid.parse()?), path: self.path.clone() })
    }
}

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key].as_str().ok_or_else(|| format!("missing {key} in {value}").into())
}

pub(super) fn run(args: &[String]) -> Result {
    require(args.iter().any(|arg| arg == "--nographics"), "requires --nographics")?;
    let arg = |name: &str| args.iter().position(|arg| arg == name).and_then(|index| args.get(index + 1))
        .filter(|value| !value.is_empty() && !value.starts_with("--")).cloned().ok_or_else(|| format!("expected {name} <path>"));
    let output = arg("--verify-prefab-variants")?;
    let cli = PathBuf::from(arg("--prefab-cli")?);
    std::thread::Builder::new().name("prefab-variants-verification".into()).stack_size(8 * 1024 * 1024)
        .spawn(move || verify(Path::new(&output), &cli).map_err(|error| error.to_string()))?
        .join().map_err(|_| "Prefab variant verification thread panicked")??;
    Ok(())
}

fn verify(requested: &Path, cli: &Path) -> Result {
    let root = std::env::current_dir()?;
    let output = evidence_dir(&root, requested)?;
    let cli = cli.canonicalize()?;
    let cli_hash = hash_file(&cli)?;
    let truth: Truth = serde_json::from_slice(&fs::read(root.join(TRUTH))?)?;
    require(truth.version == 1 && truth.sizes == super::pixels::SIZES
        && truth.slot_order.iter().map(String::as_str).eq(truth.instances.iter().map(|slot| slot.slot.as_str()))
        && truth.instances.len() == 6, "unexpected six-instance truth schema")?;
    for relative in std::iter::once(&truth.scene).chain(truth.assets.values().map(|asset| &asset.path)) {
        require(me_project::relative_path(Path::new(relative))?.starts_with(FIXTURE), "fixture path leaves its asset directory")?;
    }
    let author = file_tree(&root.join(FIXTURE))?;
    let legacy = file_tree(&root.join(super::FIXTURE))?;
    let mut run = Replay { truth: &truth, steps: Vec::new() };
    let result = (|| -> Result {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
        run.transactions(&root, &output, gpu.clone())?;
        invalid::verify(&mut run, &root, &output, &cli, gpu)?;
        let executed = run.steps.iter().filter_map(|step| Some((step["case"].as_str()?, step["id"].as_str()?))).collect::<Vec<_>>();
        let expected = truth.cases.iter().filter(|(case, _)| case.as_str() != "PV-08")
            .flat_map(|(case, steps)| steps.iter().map(|step| (case.as_str(), step.id.as_str()))).collect::<Vec<_>>();
        require(executed == expected, "replayed steps do not match PV-01–07 truth order")
    })();
    let authors_unchanged = file_tree(&root.join(FIXTURE))? == author && file_tree(&root.join(super::FIXTURE))? == legacy;
    let cli_unchanged = hash_file(&cli)? == cli_hash;
    let error = result.as_ref().err().map(ToString::to_string);
    let report = json!({
        "schema_version": 1, "truth_blake3": hash_file(&root.join(TRUTH))?, "cli_blake3": cli_hash, "cli_unchanged": cli_unchanged,
        "editor_blake3": hash_file(&std::env::current_exe()?)?, "steps": run.steps,
        "author_files_unchanged": authors_unchanged, "error": error,
    });
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    require(authors_unchanged, "checkout fixture files changed during replay")?;
    require(cli_unchanged, "CLI candidate changed during replay")?;
    result
}

struct Replay<'a> { truth: &'a Truth, steps: Vec<Value> }

impl Replay<'_> {
    fn step(&mut self, case: &str, id: &str, editor: &mut Editor, run: impl FnOnce(&mut Editor, &Value, &mut Value) -> Result) -> Result<Snapshot> {
        self.step_checked(case, id, editor, None, run)
    }

    fn step_checked(&mut self, case: &str, id: &str, editor: &mut Editor, checkpoint: Option<&Snapshot>, run: impl FnOnce(&mut Editor, &Value, &mut Value) -> Result) -> Result<Snapshot> {
        let step = self.truth.step(case, id)?;
        let before = Snapshot::read(self.truth, editor)?;
        let mut extra = json!({});
        let operation = run(editor, &step.operation, &mut extra);
        let after = Snapshot::read(self.truth, editor);
        let mut samples = Value::Null;
        let result = (|| -> Result {
            operation?;
            let after = after.as_ref().map_err(|error| error.to_string())?;
            let expected_colors = step.expect.get("colors").unwrap_or(&before.state["colors"]);
            let (actual_samples, pixels_match) = capture(self.truth, editor, expected_colors, None)?;
            samples = actual_samples;
            after.check(self.truth, &before, step, &extra)?;
            if let Some(checkpoint) = checkpoint { after.same_content(checkpoint)?; }
            require(pixels_match, "Editor Game samples disagree with the six-slot truth")
        })();
        let error = result.as_ref().err().map(ToString::to_string);
        self.steps.push(json!({
            "case": case, "id": id, "operation": step.operation, "expect": step.expect, "extra": extra,
            "status": if error.is_none() { "passed" } else { "failed" }, "error": error,
            "before": before.receipt(), "after": after.as_ref().ok().map(Snapshot::receipt),
            "checkpoint_scene_blake3": checkpoint.map(Snapshot::scene_hash),
            "snapshot_error": after.as_ref().err().map(ToString::to_string), "game_samples": samples,
        }));
        println!("Prefab {case}/{id}: {}", error.as_deref().unwrap_or("passed"));
        result.map_err(|error| format!("{case}/{id}: {error}"))?;
        after
    }

    fn transactions(&mut self, root: &Path, out: &Path, gpu: Arc<GpuDevice>) -> Result {
        let project = out.join("pv06-project");
        stage(self.truth, root, &project)?;
        let scene_path = project.join(&self.truth.scene);
        let mut editor = Editor::new(&project, gpu);
        let truth = self.truth;
        let base = project.join(&truth.asset("B")?.path);
        let base_meta = AssetMeta::sidecar_path(&base);
        let parked_base = out.join("parked-base.prefab.ron");
        let parked_meta = AssetMeta::sidecar_path(&parked_base);
        let base_original = fs::read(&base)?;
        let meta_original = fs::read(&base_meta)?;
        let mut base_doc: PrefabAsset = ron::de::from_bytes(&base_original)?;
        self.step("PV-01", "baseline", &mut editor, |editor, _, _| editor.open_path(&scene_path))?;
        let mut blue = None;
        for id in ["base-blue", "same-value", "back-blue"] {
            blue = Some(self.step("PV-02", id, &mut editor, |editor, op, extra| {
                let member = base_doc.entities.iter_mut().find(|row| row.stable_id == truth.graphic.member).ok_or("base graphic missing")?;
                member.ui_image.as_mut().ok_or("base Image missing")?.color = truth.color(string(op, "color")?)?;
                write_prefab(&base, &base_doc)?;
                extra["base_color"] = json!(base_color(&fs::read(&base)?, truth.graphic.member)?);
                rescan(editor);
                Ok(())
            })?);
        }
        let blue = blue.ok_or("missing PV-02 checkpoint")?;
        let reverted = self.step("PV-03", "revert-a2", &mut editor, |editor, op, _| {
            editor.select(truth.graphic_id(op)?)?;
            editor.field(IMAGE_FOLD, IMAGE_COLOR)?;
            editor.click(&format!("RevertField_{}", string(op, "field")?))
        })?;
        self.step_checked("PV-03", "undo", &mut editor, Some(&blue), history)?;
        self.step_checked("PV-03", "redo", &mut editor, Some(&reverted), history)?;
        self.step_checked("PV-03", "return-to-pv02", &mut editor, Some(&blue), history)?;

        let applied = self.step("PV-04", "apply-a2", &mut editor, |editor, op, extra| {
            editor.select(truth.graphic_id(op)?)?;
            require(string(op, "field")? == truth.graphic.color_key, "Apply truth must target the Image color control")?;
            editor.field(IMAGE_FOLD, IMAGE_COLOR)?;
            editor.mouse(IMAGE_COLOR, MouseButton::Right)?;
            editor.click("FieldCtx_ApplyField")?;
            confirm(editor, truth, "Apply Field", extra)
        })?;
        self.step_checked("PV-04", "undo", &mut editor, Some(&blue), history)?;
        self.step_checked("PV-04", "redo", &mut editor, Some(&applied), history)?;
        for (id, redo) in [("conflict-b-undo", false), ("conflict-b-redo", true), ("conflict-v1-undo", false), ("conflict-v1-redo", true)] {
            if redo { shortcut_history(&mut editor, "undo")?; }
            self.step_checked("PV-04", id, &mut editor, Some(if redo { &blue } else { &applied }), |editor, op, extra| {
                invalid::history_conflict(truth, editor, op, extra)
            })?;
            if redo { shortcut_history(&mut editor, "redo")?; }
        }
        let clean = self.step("PV-05", "revert-v1", &mut editor, |editor, op, extra| {
            let asset = truth.asset(string(op, "asset")?)?;
            select_asset(editor, &project.join(&asset.path))?;
            let member = op["member"].as_u64().ok_or("missing variant revert member")?;
            editor.click(&format!("PrefabVariantAssetField_{member}/{}", string(op, "field")?))?;
            confirm(editor, truth, "Revert Variant Field", extra)
        })?;
        self.step_checked("PV-05", "undo", &mut editor, Some(&applied), history)?;
        self.step_checked("PV-05", "redo", &mut editor, Some(&clean), history)?;
        shortcut_history(&mut editor, "undo")?;
        Snapshot::read(truth, &mut editor)?.same_content(&applied)?;

        self.step("PV-06", "missing", &mut editor, |editor, _, extra| {
            fs::rename(&base, &parked_base)?;
            fs::rename(&base_meta, &parked_meta)?;
            rescan(editor);
            invalid::disabled(truth, editor, extra)
        })?;
        self.step("PV-06", "edit-while-missing", &mut editor, |editor, op, extra| {
            editor.select(truth.graphic_id(op)?)?;
            editor.color_field(IMAGE_FOLD, IMAGE_COLOR, truth.color(string(op, "color")?)?)?;
            invalid::disabled(truth, editor, extra)
        })?;
        self.step("PV-06", "foreign-guid", &mut editor, |editor, _, extra| {
            write_prefab(&base, &base_doc)?;
            AssetMeta::for_path("Foreign.prefab.ron", ImporterKind::Prefab).write(&base)?;
            rescan(editor);
            invalid::disabled(truth, editor, extra)
        })?;
        let recovered = self.step("PV-06", "same-guid", &mut editor, |editor, op, extra| {
            require(truth.color(string(op, "color")?)? == base_color(&base_original, truth.graphic.member)?, "recovery color differs from the original B")?;
            fs::write(&parked_base, &base_original)?;
            for path in [&base, &base_meta] { fs::remove_file(path)?; }
            fs::rename(&parked_meta, &base_meta)?;
            fs::rename(&parked_base, &base)?;
            require(fs::read(&base_meta)? == meta_original, "recovered B sidecar differs from the original")?;
            extra["base_color"] = json!(base_color(&fs::read(&base)?, truth.graphic.member)?);
            rescan(editor);
            Ok(())
        })?;
        save_recovered(truth, &mut editor, &recovered, out, &scene_path)
    }
}

fn base_color(bytes: &[u8], member: u64) -> Result<[f32; 4]> {
    let base: PrefabAsset = ron::de::from_bytes(bytes)?;
    Ok(base.entities.iter().find(|row| row.stable_id == member).and_then(|row| row.ui_image.as_ref()).ok_or("base Image missing")?.color)
}

fn stage(truth: &Truth, root: &Path, project: &Path) -> Result {
    crate::headless_canvas::copy_fixture(&root.join(FIXTURE), &project.join(FIXTURE))?;
    let manifest = json!(&truth.scene);
    let guid: AssetGuid = truth.scene_guid.parse()?;
    let guid = ron::to_string(&guid)?;
    fs::write(project.join(me_project::PROJECT_FILE), format!(
        "(name: \"Prefab Variant Replay\", engine_version: \"2.0.0\", startup_scene: {manifest}, scenes: Some([(guid: {guid}, path: {manifest}, enabled: true)]))"
    ))?;
    Ok(())
}

fn rescan(editor: &mut Editor) {
    prefab_ops::rescan_sources(&mut editor.state, &mut editor.app);
    editor.app.tick_edit_only();
}

fn select_asset(editor: &mut Editor, path: &Path) -> Result {
    editor.state.open_folder(path.parent().ok_or("variant asset lacks parent folder")?.to_owned());
    let index = editor.state.project_items().iter().position(|entry| entry.path == path).ok_or("variant is missing from Project")?;
    editor.click(&format!("ProjItem_{index}"))?;
    require(editor.state.selected_asset.as_deref() == Some(path), "Project did not select the variant")
}

fn confirm(editor: &mut Editor, truth: &Truth, title: &str, extra: &mut Value) -> Result {
    let tree = editor.tree();
    require(label(node(&tree, "PrefabApplyConfirm::title")?).contains(title), format!("missing {title} confirmation"))?;
    let details = tree.iter().filter(|(_, widget)| widget.name.starts_with("PrefabApplyDetails::line"))
        .map(|(_, widget)| label(widget)).collect::<Vec<_>>().join(" ");
    extra["confirmation"] = json!(details);
    let compact = details.split_whitespace().collect::<String>();
    for item in [truth.asset("V1")?.path.as_str(), truth.asset("B")?.path.as_str(), "3 linked instances"] {
        require(compact.contains(&item.replace(' ', "")), format!("confirmation missing {item}: {details}"))?;
    }
    editor.click("PrefabApplyConfirmBtn")?;
    require(apply::writing(&editor.state), "confirmation did not schedule a source write")?;
    apply::finish_write(&mut editor.state, &mut editor.app);
    require(!apply::writing(&editor.state), "source write did not complete")
}

fn shortcut_history(editor: &mut Editor, action: &str) -> Result {
    let key = match action { "undo" => KeyCode::KeyZ, "redo" => KeyCode::KeyY, _ => return Err(format!("unexpected history action {action}").into()) };
    let before = editor.history();
    editor.shortcut(key);
    let [undo, redo] = editor.history();
    let moved = if key == KeyCode::KeyZ { undo + 1 == before[0] && redo == before[1] + 1 }
        else { undo == before[0] + 1 && redo + 1 == before[1] };
    require(moved, format!("{action} did not move exactly one transaction: {}", editor.state.status_message))
}

fn history(editor: &mut Editor, op: &Value, _: &mut Value) -> Result { shortcut_history(editor, string(op, "action")?) }

fn save_recovered(truth: &Truth, editor: &mut Editor, recovered: &Snapshot, out: &Path, scene_path: &Path) -> Result {
    editor.state.save_current_scene(&mut editor.app);
    require(!editor.state.scene_dirty, "PV-06 recovery could not be saved")?;
    let saved: SceneAsset = me_scene::load_scene_ron(scene_path)?;
    require(saved.entities == recovered.scene.entities, "saved PV-06 scene differs from the recovered live document")?;
    editor.open_path(scene_path)?;
    let reloaded = Snapshot::read(truth, editor)?;
    require(reloaded.state == recovered.state && reloaded.scene == recovered.scene && reloaded.assets == recovered.assets,
        "reopening the PV-06 scene changed its effective state or sources")?;
    let frame_dir = out.join("pv06-editor-game");
    fs::create_dir(&frame_dir)?;
    let expected = &truth.step("PV-08", "no-source-package")?.expect["colors"];
    let (frames, matched) = capture(truth, editor, expected, Some(&frame_dir))?;
    fs::write(frame_dir.join("receipt.json"), serde_json::to_vec_pretty(&json!({
        "project": "pv06-project", "scene": truth.scene, "scene_blake3": hash_file(scene_path)?,
        "scene_sidecar_blake3": hash_file(&AssetMeta::sidecar_path(scene_path))?, "files": reloaded.assets, "frames": frames,
        "state": reloaded.receipt(), "matched": matched,
    }))?)?;
    require(matched, "saved recovery Game probes did not match PV-08")
}
