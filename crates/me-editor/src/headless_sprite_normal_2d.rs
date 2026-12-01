//! Offscreen Editor probe for the shared Sprite normal-lighting candidate.

mod capture;
mod ui;

use crate::headless_lighting_2d::Editor;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const PACK: &str = "assets/sprite-normal-lighting-2d";
const EVIDENCE: &str = "tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d";
const GEM: &str = "Textures/BevelGem.png";
const NORMAL: &str = "Textures/BevelGem_n.png";
const BADGE: &str = "Textures/FlatBadge.png";
const ATLAS: &str = "Atlases/NormalLighting.spriteatlas.ron";
const SCENES: &[&str] = &["FlipRotation", "MixedOrder", "ScaleAndShadow", "AtlasFallbackCompat"];
const SIZE: [u32; 2] = [640, 360];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-sprite-normal-2d")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-sprite-normal-2d requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).ok_or("expected --verify-sprite-normal-2d <output directory>")?;
        let output = std::path::absolute(output)?;
        let Some(index) = args.iter().position(|arg| arg == "--sprite-normal-2d-probe") else {
            let root = std::env::current_dir()?;
            let status = std::process::Command::new("python").arg("-B").arg(root.join("scripts/verify-sprite-normal-2d.py"))
                .arg("--editor-only").arg("--editor").arg(std::env::current_exe()?).arg("--out").arg(output).status()?;
            return require(status.success(), format!("Sprite normal 2D verification exited {status}"));
        };
        let phase = args.get(index + 1).ok_or("missing Sprite normal 2D probe phase")?.clone();
        std::thread::Builder::new().name("sprite-normal-2d-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || probe(&output, &phase).map_err(|err| err.to_string()))?
            .join().map_err(|_| "Sprite normal 2D verification thread panicked")??;
        Ok(())
    })())
}

fn probe(output: &Path, phase: &str) -> Result {
    let scenes: &[&str] = match phase {
        "scatter" | "pad2" | "pad8" | "page-fallback" => SCENES,
        "lights-off" => &["MixedOrder"],
        "color-page-fallback" | "missing-normal" | "mismatch-size" | "srgb" | "guid-heal" | "mirrored" | "override" | "fix-now" => &["FlipRotation"],
        "ui" | "legacy" => &[],
        _ => return Err(format!("unknown Sprite normal 2D probe phase {phase}").into()),
    };
    let root = std::env::current_dir()?;
    let evidence = root.join(EVIDENCE).canonicalize()?;
    let output = output.canonicalize()?;
    require(output.starts_with(&evidence) && output != evidence, format!("output must be a run directory under {EVIDENCE}"))?;
    let phase_root = output.join(phase).canonicalize()?;
    let project = phase_root.join("project").canonicalize()?;
    require(phase_root.starts_with(&output) && project.starts_with(&phase_root), "probe project resolves outside the run")?;
    let results = phase_root.join("editor");
    fs::create_dir(&results)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() })?;
    let adapter = crate::gpu_label(&gpu);
    let mut editor = Editor::new(&project, gpu);
    let mut checks = Vec::new();
    let mut check = |name: &str, result: Result<Value>| {
        checks.push(match result {
            Ok(detail) => json!({"name": name, "passed": true, "detail": detail}),
            Err(error) => json!({"name": name, "passed": false, "point": error.to_string()}),
        });
    };
    for &name in scenes {
        check(name, capture::scene(&mut editor, name, phase, &results));
    }
    match phase {
        "fix-now" => check("NL-05 Fix Now", ui::fix(&mut editor, &results)),
        "override" => check("NL-08 live overwrite", ui::overwrite(&mut editor, &root, &results)),
        "guid-heal" => check("NL-08 GUID/path repair", ui::healed_path(&mut editor)),
        "pad2" => check("NL-08 atlas page inspector", ui::atlas_pages(&mut editor)),
        "page-fallback" => check("NL-08 SourceFallback link", ui::fallback_link(&mut editor)),
        "ui" => ui::verify(&mut editor, &results, &mut check),
        "legacy" => capture::legacy(&mut editor, &results, &mut check),
        _ => {}
    }
    let failed = checks.iter().filter(|check| check["passed"] == false).count();
    let passed = checks.len() - failed;
    fs::write(results.join("summary.json"), serde_json::to_vec_pretty(&json!({
        "phase": phase, "adapter": adapter, "passed": passed, "failed": failed, "checks": checks
    }))?)?;
    println!("Sprite normal Editor {phase}: {passed} passed, {failed} failed ({adapter})");
    require(failed == 0, format!("{phase}: {failed} checks failed; see editor/summary.json"))
}

fn require(ok: bool, message: impl Into<String>) -> Result {
    if ok { Ok(()) } else { Err(message.into().into()) }
}

fn asset(editor: &Editor, name: &str) -> PathBuf { editor.state.project_root.join(PACK).join(name) }

fn scene_path(editor: &Editor, name: &str) -> PathBuf { asset(editor, &format!("scenes/{name}.mscene.ron")) }

fn open(editor: &mut Editor, name: &str) -> Result {
    open_path(editor, &scene_path(editor, name))
}

fn open_path(editor: &mut Editor, path: &Path) -> Result {
    editor.state.close_frame_debugger(None);
    editor.state.close_menus();
    editor.state.selected_asset = None;
    editor.state.open_scene_document(path, &mut editor.app)?;
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    Ok(())
}
