//! SB-05, SB-07 and SB-08 through the ordinary Editor Canvas input path.

mod cases;
mod replay;
mod states;

pub(super) use states::verify as verify_states;

use super::{Verification, VerifyResult, copy_fixture};
use me_scene::{CanvasEntityBinding, load_scene_ron, save_scene_ron};
use replay::{Replay, require};
use serde_json::json;
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::Path, time::{SystemTime, UNIX_EPOCH}};

pub(super) const FLAG: &str = "--verify-canvas-scrollbar-authoring";
const PACK: &str = "assets/canvas-scrollbar";
const SCENE: &str = "assets/scenes/Main.mscene.ron";
const AUTHOR_SCENE: &str = "assets/scenes/Authoring.mscene.ron";
const REPORT: &str = "scrollbar-authoring.json";
const WINDOW: [u32; 2] = [880, 640];
const WIDTH: f32 = 200.0;
const CANVAS: u64 = 10;
const TARGET: u64 = 20;
const ALTERNATE: u64 = 50;
const HORIZONTAL: u64 = 30;
const VERTICAL: u64 = 40;

/// Runs the same authoring gate from the dedicated flag or the aggregate Editor acceptance route.
pub(crate) fn verify(output: &Path) -> VerifyResult {
    let output = output.to_owned();
    std::thread::Builder::new().name("scrollbar-authoring".into()).stack_size(8 * 1024 * 1024)
        .spawn(move || run(&output).map_err(|error| error.to_string()))?
        .join().map_err(|_| "Scrollbar authoring worker panicked")??;
    Ok(())
}

fn run(output: &Path) -> VerifyResult {
    let fixture = Path::new(PACK).canonicalize()?;
    let output = std::path::absolute(output)?;
    let ancestor = output.ancestors().find(|path| path.exists()).ok_or("output has no existing ancestor")?;
    require(!ancestor.canonicalize()?.starts_with(&fixture), "output must be outside the shared Scrollbar fixture")?;
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    let source_hash = blake3::hash(&fs::read(fixture.join(SCENE))?).to_hex().to_string();
    let mut reports = Vec::new();
    let mut adapter = None;
    let mut project_name = None;
    let mut prepared_hash = None;
    let setup = (|| -> Result<_, Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let name = format!("project-{}-{nonce}", std::process::id());
        let project = output.join(&name);
        fs::create_dir(&project)?;
        copy_fixture(&fixture, &project)?;
        prepare_alternate(&project)?;
        prepared_hash = Some(blake3::hash(&fs::read(project.join(AUTHOR_SCENE))?).to_hex().to_string());
        project_name = Some(name);
        Verification::with_dimensions(&project, WINDOW)
    })();
    match setup {
        Ok(editor) => {
            adapter = Some(crate::gpu_label(&editor.gpu));
            let mut replay = Replay::new(editor, &output);
            for (name, check) in cases::CHECKS {
                let result = catch_unwind(AssertUnwindSafe(|| check(&mut replay)));
                let panicked = result.is_err();
                let error = match result {
                    Ok(result) => result.err().map(|error| error.to_string()),
                    Err(panic) => Some(panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("verification panicked").to_owned()),
                };
                println!("Scrollbar authoring {name}: {}", error.as_deref().unwrap_or("passed"));
                reports.push(json!({"case": name, "passed": error.is_none(), "error": error, "steps": std::mem::take(&mut replay.steps)}));
                if panicked { break; }
            }
        }
        Err(error) => reports.push(json!({"case": "fixture and offscreen device setup", "passed": false, "error": error.to_string()})),
    }
    let passed = reports.iter().filter(|case| case["passed"] == true).count();
    let failed = reports.len() - passed;
    let exit_code = u8::from(failed > 0);
    let receipt = json!({"schema_version": 1, "host": "Editor", "engine": me_project::EngineInfo::current(me_project::Role::Editor), "adapter": adapter, "fixture": PACK, "scene": SCENE,
        "fixture_blake3": source_hash, "prepared_scene_blake3": prepared_hash, "output_project": project_name, "window_px": WINDOW,
        "inspector_px": WIDTH, "exit_code": exit_code, "passed": passed, "failed": failed, "cases": reports});
    let bytes = serde_json::to_vec_pretty(&receipt)?;
    let report = output.join(REPORT);
    fs::write(&report, &bytes)?;
    println!("Scrollbar authoring: {passed} passed, {failed} failed, exit={exit_code}, BLAKE3={} ({})", blake3::hash(&bytes), report.display());
    require(failed == 0, format!("{failed} checks failed; see {}", report.display()))
}

fn prepare_alternate(project: &Path) -> VerifyResult {
    let mut scene = load_scene_ron(&project.join(SCENE))?;
    require(!scene.entities.iter().any(|record| (ALTERNATE..=ALTERNATE + 3).contains(&record.stable_id)), "alternate fixture IDs are already occupied")?;
    let mut alternate: Vec<_> = scene.entities.iter().filter(|record| (TARGET..=TARGET + 3).contains(&record.stable_id)).cloned().collect();
    require(alternate.len() == 4, "ScrollRect fixture subtree changed")?;
    for record in &mut alternate {
        record.stable_id += ALTERNATE - TARGET;
        if let Some(parent) = record.parent_id.as_mut().filter(|id| (TARGET..=TARGET + 3).contains(*id)) { *parent += ALTERNATE - TARGET; }
        if record.stable_id == ALTERNATE + 2 {
            // Edit Mode reads authored geometry. Offset 75 px along the 300 px vertical travel.
            record.rect_transform.as_mut().ok_or("ScrollRect fixture content has no RectTransform")?.anchored_position[1] = 75.0;
        }
        if let Some(scroll) = record.ui_scroll_rect.as_mut() {
            require(record.parent_id == Some(CANVAS), "fixture ScrollRect must be a direct child of the Canvas")?;
            record.sibling_index = 3;
            record.rect_transform.as_mut().ok_or("ScrollRect fixture has no RectTransform")?.anchored_position = [290.0, -40.0];
            scroll.viewport = CanvasEntityBinding::Entity(ALTERNATE + 1);
            scroll.content = CanvasEntityBinding::Entity(ALTERNATE + 2);
            scroll.normalized_position = [0.0, 0.75];
        }
    }
    scene.entities.extend(alternate);
    save_scene_ron(&project.join(AUTHOR_SCENE), &scene)?;
    Ok(())
}
