//! CO-07 and CO-UE-03 replay against the production Editor input routes.

mod archive;
mod author;
mod input;
mod shared;

use crate::headless_physics_3d::evidence::{Result, output_directory_under, require, sha256, write_json};
use crate::headless_polygon_collider_2d::replay::Editor;
use input::Probe;
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

const FLAG: &str = "--verify-composite-collider-2d";
const CAPTURE: &str = "--composite-collider-capture";
const EVIDENCE: &str = "tmp/docs-artifacts/composite-collider-2d";
const SIZE: [u32; 2] = [880, 640];
const INSPECTOR_WIDTH: f32 = 200.0;

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    let capture = args.iter().any(|arg| arg == CAPTURE);
    let result = (|| {
        require(args.iter().any(|arg| arg == "--nographics"), || format!("{FLAG} requires --nographics"))?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).ok_or("missing composite collider proof directory")?.clone();
        std::thread::Builder::new().name("composite-collider-2d-verify".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output), capture)).map_err(message)?
            .join().map_err(|_| "composite collider verification thread panicked".to_owned())?
    })();
    Some(result.map_err(|err| {
        let exe = std::env::current_exe().map_or_else(|_| "me-editor".into(), |path| path.display().to_string());
        format!("{err}; rerun: \"{exe}\" {}", repro_args(capture).join(" "))
    }))
}

fn verify(path: &Path, capture: bool) -> Result {
    let output = output_directory_under(path, EVIDENCE)?;
    let project = output.join("project");
    fs::create_dir(&project).map_err(|err| format!("create fresh verification project {}: {err}", project.display()))?;
    fs::create_dir(project.join("assets")).map_err(message)?;
    let fixture = project.join("author-source.mscene.ron");
    fs::write(&fixture, author::fixture()).map_err(message)?;
    fs::copy(&fixture, project.join("assets/author.mscene.ron")).map_err(message)?;
    let mut fixtures = vec![fixture.clone()];
    fixtures.extend(shared::install(&project)?);

    let mut cases = Vec::new();
    let setup = (|| -> Result {
        let editor = Editor::new(&project, &output, SIZE, capture)?;
        let mut probe = Probe::new(editor, capture);
        for (id, check) in [("CO-UE-03", author::run as fn(&mut Probe) -> Result), ("CO-07.legacy", archive::legacy), ("CO-07.tilemap-slot", archive::tilemap_slot)] {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&mut probe)))
                .unwrap_or_else(|panic| Err(panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).into())).unwrap_or_else(|| "probe panicked".into())));
            cases.push(json!({"id": id, "requirement": "CO-07", "passed": result.is_ok(), "error": result.err(), "steps": std::mem::take(&mut probe.steps)}));
        }
        Ok(())
    })();
    let passed = cases.iter().filter(|case| case["passed"] == true).count();
    let failed = cases.len() - passed + usize::from(setup.is_err());
    let executable = std::env::current_exe().map_err(message)?;
    let args = repro_args(capture);
    let hash = |path: &Path| -> Value {
        match fs::File::open(path).map_err(message).and_then(sha256) {
            Ok(digest) => json!({"path": path, "sha256": digest}),
            Err(error) => json!({"path": path, "error": error}),
        }
    };
    fixtures.extend(["author.mscene.ron", "author-saved.mscene.bin"].into_iter().map(|name| project.join("assets").join(name)).filter(|path| path.exists()));
    let hashes: Vec<_> = fixtures.iter().map(|path| hash(path)).collect();
    let bin = hash(&executable);
    let failed = failed + usize::from(bin.get("error").is_some() || hashes.iter().any(|item| item.get("error").is_some()));
    let report = output.join("editor-author-receipt.json");
    write_json(&report, &json!({"schema_version": 1, "viewport": SIZE, "inspector_width": INSPECTOR_WIDTH, "capture": capture, "debug_assertions": cfg!(debug_assertions),
        "passed": passed, "failed": failed, "exit_code": usize::from(failed != 0), "setup_error": setup.err(), "cases": cases,
        "fixture_sha256": hashes, "executable": bin, "repro": {"executable": executable, "args": args}}))?;
    println!("Composite Collider 2D Editor: {passed} passed, {failed} failed; {}", report.display());
    require(failed == 0, || format!("see {}", report.display()))
}

fn repro_args(capture: bool) -> Vec<String> {
    let mut args = vec!["--nographics".into(), FLAG.into(), format!("{EVIDENCE}/rerun-{}", std::process::id())];
    if capture { args.push(CAPTURE.into()); }
    args
}

fn asset(probe: &Probe, name: &str) -> PathBuf { probe.editor.state.assets_root.join(name) }
fn message(error: impl std::fmt::Display) -> String { error.to_string() }
