//! Offscreen SpriteShape2D acceptance through the Editor compositor and input controller.

mod capture;
mod replay;

use crate::headless_lighting_2d::Editor;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::{RenderPipelineAsset, SpriteShape2D};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const PACK: &str = "assets/sprite-shape-2d";
const SCENES: [&str; 2] = ["ConcaveCurveAndSeam", "TransformMirrorAndSelfIntersect"];
const ISLAND: &str = "ConcaveArchIsland";
const CROSSING: &str = "SelfIntersectingShape";
const SIZE: [u32; 2] = [640, 360];
const CASES: &[&str] = &[
    "SS3-01", "SS3-02", "SS3-03", "SS3-04", "SS3-05", "SS3-06", "SS3-07", "SS3-08", "SS3-09", "SS3-10",
    "SS2U-02", "SS2U-03", "SS2U-04", "SS2U-05", "SS2U-06", "SS2U-07", "SS2U-08", "SS2U-09", "SS2U-12",
];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-sprite-shape-2d")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-sprite-shape-2d requires --nographics")?;
        let path = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
            .ok_or("expected --verify-sprite-shape-2d <sandbox_dir>")?;
        let output = std::path::absolute(path)?;
        std::thread::Builder::new().name("sprite-shape-2d-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output).map_err(|error| error.to_string()))?
            .join().map_err(|_| "SpriteShape2D verification thread panicked")??;
        Ok(())
    })())
}

#[derive(Default)]
struct Report {
    cases: BTreeMap<&'static str, Value>,
    atlas_sampling_verified: bool,
    rebake_mesh_rebuilds: Option<u64>,
    self_intersect_warnings: Option<u64>,
    atlas: Value,
}

impl Report {
    fn record(&mut self, ids: &[&'static str], result: Result<Value>) {
        let evidence = match result {
            Ok(details) => json!({"status": "passed", "details": details}),
            Err(error) => json!({"status": "failed", "error": error.to_string()}),
        };
        for &id in ids { self.cases.insert(id, evidence.clone()); }
    }

    fn finish(mut self, output: &Path, phase: Result) -> Result {
        let phase_error = phase.err().map(|error| error.to_string());
        for &id in CASES {
            let result = self.cases.entry(id).or_insert_with(|| json!({"status": "failed", "error": phase_error.as_deref().unwrap_or("check did not run")}));
            if let Some(error) = result["error"].as_str() {
                eprintln!("{id} FAIL {error}");
            } else {
                println!("{id} PASS {}", result["details"]);
            }
        }
        let failed = self.cases.values().filter(|result| result["status"] != "passed").count();
        let report = json!({"cases": self.cases, "failed": failed, "capture_error": phase_error,
            "atlas_sampling_verified": self.atlas_sampling_verified, "rebake_mesh_rebuilds": self.rebake_mesh_rebuilds,
            "self_intersect_warnings": self.self_intersect_warnings, "atlas": self.atlas});
        fs::write(output.join("editor_verify_report.json"), serde_json::to_vec_pretty(&report)?)?;
        require(failed == 0 && phase_error.is_none(), format!("{failed} failed checks; see {}", output.join("editor_verify_report.json").display()))
    }
}

fn verify(output: &Path) -> Result {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    for name in ["proj_pad2", "proj_pad8", "editor_fallback", "authoring", "editor_verify_report.json"] {
        require(!output.join(name).exists(), format!("verification requires a fresh sandbox; {name} already exists"))?;
    }
    let mut report = Report::default();
    let phase = (|| {
        let source = std::env::current_dir()?.join(PACK);
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
        let result = capture::run(&source, &output, gpu.clone(), &mut report);
        let authoring = output.join("authoring");
        crate::headless_canvas::copy_fixture(&source, &authoring.join(PACK))?;
        let mut editor = Editor::new(&authoring, gpu);
        replay::run(&mut editor, &output, &mut report);
        result
    })();
    report.finish(&output, phase)
}

fn scene_path(project: &Path, scene: usize) -> PathBuf { project.join(PACK).join("scenes").join(format!("{}.mscene.ron", SCENES[scene])) }

fn open(editor: &mut Editor, scene: usize) -> Result {
    let path = scene_path(&editor.state.project_root, scene);
    editor.state.close_menus();
    editor.state.open_scene_document(&path, &mut editor.app)?;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    Ok(())
}

fn shape(editor: &mut Editor, name: &str) -> Result<SpriteShape2D> {
    let entity = editor.entity(name)?;
    editor.app.world.get::<SpriteShape2D>(entity).cloned().ok_or_else(|| format!("{name} has no SpriteShape2D").into())
}

fn require(ok: bool, message: impl Into<String>) -> Result { if ok { Ok(()) } else { Err(message.into().into()) } }
