use super::{Editor, Replay, Result, Snapshot, Truth, file_tree, require, stage, string};
use crate::inspector_panel::prefab::{apply, prefab_ops};
use me_gpu::GpuDevice;
use me_scene::{PrefabSourceRef, prefab_variant::PrefabVariantDocument, transaction::PrefabApplyScope};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command, sync::Arc};
use winit::keyboard::KeyCode;

pub(super) fn diagnostic_in(value: &Value) -> Option<&'static str> {
    const CODES: &[&str] = &["PrefabVariantCycle", "UnsupportedVersion", "GuidConflict", "MissingAsset", "InvalidAsset"];
    let text = value.as_str()?;
    if text.contains("Prefab AssetGuid mismatch") { return Some("GuidConflict"); }
    CODES.iter().copied().find(|code| text.contains(code))
}

pub(super) fn disabled(truth: &Truth, editor: &mut Editor, evidence: &mut Value) -> Result {
    let graphic = truth.instances.iter().find(|slot| slot.slot == "A3").ok_or("missing A3")?.members[&truth.graphic.member];
    let entity = editor.entity(graphic)?;
    let source = editor.node(entity)?;
    let scope = PrefabApplyScope::Field(truth.graphic.color_key.parse()?);
    let reason = apply::scope_reason(&editor.app, &editor.state, entity, &scope);
    evidence["apply_enabled"] = json!(reason.is_none());
    evidence["apply_reason"] = json!(reason);
    evidence["revert_enabled"] = json!(prefab_ops::revertible(&editor.state, entity, source));
    let prior = Snapshot::read(truth, editor)?;
    let path = editor.state.project_root.join(&truth.asset("V1")?.path);
    let instantiate = editor.state.open_prefab_asset(&path, &mut editor.app, me_base::Vec3::ZERO);
    evidence["instantiate_enabled"] = json!(instantiate.is_ok());
    evidence["instantiate_error"] = json!(instantiate.err());
    Snapshot::read(truth, editor)?.unchanged(&prior)
}

pub(super) fn history_conflict(truth: &Truth, editor: &mut Editor, op: &Value, evidence: &mut Value) -> Result {
    let asset = truth.asset(string(op, "asset")?)?;
    let key = match string(op, "history")? {
        "undo" => KeyCode::KeyZ,
        "redo" => KeyCode::KeyY,
        other => return Err(format!("unexpected history action {other}").into()),
    };
    let path = editor.state.project_root.join(&asset.path);
    let original = fs::read(&path)?;
    let mut injected = original.clone();
    injected.push(b'\n');
    fs::write(&path, &injected)?;
    let result = (|| -> Result {
        let before = Snapshot::read(truth, editor)?;
        editor.state.status_message.clear();
        editor.shortcut(key);
        let after = Snapshot::read(truth, editor)?;
        evidence["injected_before"] = before.receipt();
        evidence["injected_after"] = after.receipt();
        evidence["feedback"] = json!(editor.state.status_message);
        evidence["rejected"] = json!(editor.state.status_message.contains("Review Changes"));
        evidence["after_injection_assets_unchanged"] = json!(before.assets == after.assets);
        after.unchanged(&before)
    })();
    fs::write(&path, original)?;
    result
}

pub(super) fn verify(replay: &mut Replay<'_>, root: &Path, output: &Path, cli: &Path, gpu: Arc<GpuDevice>) -> Result {
    let truth = replay.truth;
    for mode in ["self-cycle", "two-cycle", "illegal-path", "wrong-version", "variant-parent"] {
        let case = output.join(mode);
        let project = case.join("project");
        stage(truth, root, &project)?;
        let mut editor = Editor::new(&project, gpu.clone());
        editor.open_path(&project.join(&truth.scene))?;
        replay.step("PV-07", mode, &mut editor, |editor, op, extra| {
            let fixture = string(op, "fixture")?;
            inject(truth, &project, fixture)?;
            super::rescan(editor);
            if fixture == "variant-parent" {
                let entry = editor.app.world.resource::<me_scene::PrefabSourceRegistry>().get(&truth.asset("V1")?.source()?).ok_or("missing V1")?;
                let chain = &entry.variant.as_ref().ok_or("V1 did not resolve")?.base_chain;
                let expected = [truth.asset("V2")?.source()?, truth.asset("B")?.source()?];
                require(chain.as_ref() == expected && entry.dependencies().count() == 2, "V1 did not inherit V2 and B")?;
                extra["base_chain"] = json!(chain.iter().map(|source| truth.assets.iter().find(|(_, asset)| asset.path == source.path).map(|(id, _)| id)).collect::<Vec<_>>());
                let before = Snapshot::read(truth, editor)?;
                extra["cook"] = cli_run(cli, &project, "cook", &[])?;
                extra["cook_nonzero"] = json!(extra["cook"]["exit_code"] != 0);
                extra["author_files_unchanged_by_cook"] = json!(Snapshot::read(truth, editor)?.unchanged(&before).is_ok());
                return Ok(());
            }
            let published = case.join("published");
            let cache = project.join("Library/Cache");
            for dir in [&published, &cache] {
                fs::create_dir_all(dir)?;
                fs::write(dir.join("published.marker"), b"leave previous output intact\n")?;
            }
            let before = Snapshot::read(truth, editor)?;
            let published_before = file_tree(&published)?;
            let cache_before = file_tree(&cache)?;
            extra["cook"] = cli_run(cli, &project, "cook", &[])?;
            extra["build_preflight"] = cli_run(cli, &project, "build", &[Path::new("--target"), Path::new("windows"), Path::new("--out"), &published])?;
            let published_after = file_tree(&published)?;
            let cache_after = file_tree(&cache)?;
            extra["published_before"] = json!(published_before);
            extra["published_after"] = json!(published_after);
            extra["cache_before"] = json!(cache_before);
            extra["cache_after"] = json!(cache_after);
            extra["published_files_unchanged"] = json!(published_before == published_after && cache_before == cache_after);
            let after = Snapshot::read(truth, editor)?;
            extra["author_files_unchanged_by_cook"] = json!(before.unchanged(&after).is_ok());
            extra["cook_nonzero"] = json!(extra["cook"]["exit_code"].as_i64().is_some_and(|code| code != 0));
            for command in ["cook", "build_preflight"] {
                let result = &extra[command];
                let text = string(result, "diagnostic")?;
                let expected = string(&truth.step("PV-07", mode)?.expect, "diagnostic")?;
                let expected_base = match fixture {
                    "self-cycle" => truth.asset("V1")?.path.as_str(),
                    "two-cycle" => truth.asset("V2")?.path.as_str(),
                    "illegal-path" => "../../outside.prefab.ron",
                    _ => truth.asset("B")?.path.as_str(),
                };
                require(result["exit_code"].as_i64().is_some_and(|code| code != 0)
                    && diagnostic_in(&result["diagnostic"]) == Some(expected)
                    && text.contains(&truth.scene) && text.contains(&truth.asset("V1")?.path) && text.contains(expected_base),
                    format!("{command} did not reject the enabled scene with the expected variant and base: {text}"))?;
            }
            Ok(())
        })?;
    }
    let project = output.join("old-prefab-checkpoint");
    stage(truth, root, &project)?;
    let mut editor = Editor::new(&project, gpu.clone());
    editor.open_path(&project.join(&truth.scene))?;
    replay.step("PV-07", "old-prefab", &mut editor, |_, op, extra| legacy(root, output, gpu, op, extra))?;
    Ok(())
}

fn inject(truth: &Truth, project: &Path, mode: &str) -> Result {
    let v1 = truth.asset("V1")?;
    let v2 = truth.asset("V2")?;
    let path = project.join(&v1.path);
    let mut document = PrefabVariantDocument::from_ron(&fs::read_to_string(&path)?)?;
    match mode {
        "self-cycle" => document.base = v1.source()?,
        "two-cycle" | "variant-parent" => {
            document.base = v2.source()?;
            if mode == "two-cycle" {
                let second_path = project.join(&v2.path);
                let mut second = PrefabVariantDocument::from_ron(&fs::read_to_string(&second_path)?)?;
                second.base = v1.source()?;
                fs::write(second_path, second.to_ron()?)?;
            }
        }
        "illegal-path" => document.base = PrefabSourceRef { guid: None, path: "../../outside.prefab.ron".into() },
        "wrong-version" => document.schema_version = 999,
        _ => return Err(format!("unknown invalid-chain fixture {mode}").into()),
    }
    // Write fixture documents directly, including intentionally invalid versions.
    fs::write(path, ron::ser::to_string_pretty(&document, ron::ser::PrettyConfig::default())?)?;
    Ok(())
}

fn cli_run(cli: &Path, project: &Path, action: &str, args: &[&Path]) -> Result<Value> {
    let mut command = Command::new(cli);
    command.current_dir(project).arg(action).arg(project).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output()?;
    let diagnostic = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)).replace('\\', "/");
    Ok(json!({"action": action, "project": project, "arguments": args, "exit_code": output.status.code(), "diagnostic": diagnostic}))
}

fn legacy(root: &Path, output: &Path, gpu: Arc<GpuDevice>, op: &Value, extra: &mut Value) -> Result {
    let out = output.join("legacy");
    let project = out.join("project");
    let authored = root.join(super::super::FIXTURE);
    let isolated = project.join(super::super::FIXTURE);
    crate::headless_canvas::copy_fixture(&authored, &isolated)?;
    let original = file_tree(&authored)?;
    let isolated_before = file_tree(&isolated)?;
    let mut editor = Editor::new(&project, gpu);
    let mut report = super::super::Report::default();
    let legacy = super::super::walkthrough::legacy(&mut editor, &mut report);
    extra["legacy_checks"] = json!(report.checks);
    extra["legacy_tree_before"] = json!(isolated_before);
    let isolated_after = file_tree(&isolated)?;
    extra["legacy_tree_after_read"] = json!(isolated_after);
    extra["author_files_unchanged"] = json!(original == file_tree(&authored)? && isolated_before == isolated_after);
    extra["legacy_error"] = json!(legacy.as_ref().err().map(ToString::to_string));
    let legacy_passed = legacy.is_ok() && report.checks.len() == 2 && report.checks.iter().all(|check| check["status"] == "passed");
    let mut apply_report = super::super::Report::default();
    super::super::apply::verify(&mut editor, &mut apply_report)?;
    let applied_cases = super::super::apply::RULES.iter().map(|(id, _)| *id).collect::<Vec<_>>();
    require(op["cases"] == json!(applied_cases), "legacy Apply scopes differ from fixture truth")?;
    let apply = apply_report.finish(&out, true);
    extra["apply_report"] = json!("legacy/summary.json");
    extra["apply_report_blake3"] = json!(super::hash_file(&out.join("summary.json"))?);
    extra["passes"] = json!(legacy_passed && apply.is_ok());
    Ok(())
}
