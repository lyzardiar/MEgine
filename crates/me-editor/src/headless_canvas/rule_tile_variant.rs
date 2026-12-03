//! Headless Editor authoring evidence for RuleTile variants.

mod author;
mod input;
mod observations;
mod rv05;

use super::{VerifyResult, copy_fixture, rule_tile::Replay as Driver};
use serde_json::{Value, json};
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::Path, sync::Arc, time::{SystemTime, UNIX_EPOCH}};
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) const FLAG: &str = "--verify-rule-tile-variant";
const FIXTURE_FLAG: &str = "--rule-tile-variant-project";
const RV05_ONLY_FLAG: &str = "--rule-tile-variant-rv05-only";
const PACK: &str = "assets/tilemap-rule-tile-variant";
const MAIN: &str = "assets/scenes/Main.mscene.ron";
const SEAM: &str = "assets/scenes/Seam.mscene.ron";
const BASE: &str = "assets/Tiles/A.ruletile.ron";
const ALTERNATE: &str = "assets/Tiles/OtherGroup.ruletile.ron";
const VARIANT: &str = "assets/Tiles/V.ruletilevariant.ron";
const V2: &str = "assets/Tiles/V2.ruletilevariant.ron";
const SHEET: &str = "assets/Textures/VariantSwatches.png";
const WINDOW: [u32; 2] = [880, 640];

struct Replay {
    driver: Driver,
    steps: Vec<Value>,
    physics: Option<observations::PhysicsFrame>,
}

impl Replay {
    fn keyboard(&mut self, key: KeyCode, modifiers: ModifiersState) {
        self.driver.key(key, modifiers);
        self.steps.push(json!({"input":"key", "key":format!("{key:?}"), "modifiers":format!("{modifiers:?}"),
            "scene_history":self.driver.history(), "asset_index_generation":self.driver.editor.state.asset_index_revision}));
    }

    fn control_key(&mut self, key: KeyCode) { self.keyboard(key, ModifiersState::CONTROL); }

    fn asset_revision(&self) -> u64 { self.driver.editor.state.asset_index_revision }
}

type Case = (&'static str, &'static str, fn(&mut Replay) -> VerifyResult);
const CASES: [Case; 4] = [
    ("RV-02", MAIN, Replay::rule_ids),
    ("RV-03", SEAM, Replay::palette_seam),
    ("RV-04", MAIN, Replay::atlas_repage),
    ("RV-06", MAIN, Replay::variant_authoring),
];

pub(super) fn verify(output: &Path, args: &[String]) -> VerifyResult {
    let exe = std::env::current_exe()?;
    let fixture_arg = args.iter().position(|arg| arg == FIXTURE_FLAG).map(|index| {
        args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("missing --rule-tile-variant-project path")
    }).transpose()?;
    let fixture_path = std::path::absolute(fixture_arg.map_or(PACK, String::as_str))?;
    let output = std::path::absolute(output)?;
    let rv05_only = args.iter().any(|arg| arg == RV05_ONLY_FLAG);
    let scope = if rv05_only { format!(" {RV05_ONLY_FLAG}") } else { String::new() };
    let rerun = format!("& '{}' --nographics {FLAG} '{}' {FIXTURE_FLAG} '{}'{scope}", quote(&exe), quote(&output), quote(&fixture_path));
    let result = run(&output, &fixture_path, &exe, &rerun, rv05_only);
    if result.is_err() { eprintln!("RuleTile Variant rerun: {rerun}"); }
    result
}

fn quote(path: &Path) -> String { path.to_string_lossy().replace('\'', "''") }

fn run(output: &Path, fixture: &Path, exe: &Path, rerun: &str, rv05_only: bool) -> VerifyResult {
    let fixture = fixture.canonicalize().map_err(|error| format!("RuleTile Variant fixture {}: {error}", fixture.display()))?;
    let ancestor = output.ancestors().find(|path| path.exists()).ok_or("output has no existing ancestor")?;
    if ancestor.canonicalize()?.starts_with(&fixture) { return Err("output must be outside the shared RuleTile Variant fixture".into()); }
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let run_dir = output.join(format!("editor-authoring-{}-{nonce}", std::process::id()));
    fs::create_dir(&run_dir)?;
    let inputs: Vec<_> = ["meproject.ron", "truth.json", "inputs.json", MAIN, SEAM, BASE, VARIANT, V2, ALTERNATE, SHEET, author::ATLAS].iter()
        .map(|relative| {
            let source = fixture.join(relative);
            let meta = me_asset::AssetMeta::sidecar_path(&source);
            input_fingerprint(relative, &source, &meta)
        }).collect::<Result<_, Box<dyn std::error::Error>>>()?;
    let binary_hash = blake3::Hasher::new().update_reader(fs::File::open(exe)?)?.finalize().to_hex().to_string();
    let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default())?;
    let adapter = crate::gpu_label(&gpu);
    let mut cases = Vec::new();
    for (id, scene, check) in CASES.into_iter().filter(|_| !rv05_only).chain([rv05::CASE]) {
        let evidence = run_dir.join(id);
        let mut replay = None;
        let result = catch_unwind(AssertUnwindSafe(|| -> VerifyResult {
            let project = evidence.join("project");
            copy_fixture(&fixture, &project)?;
            let mut driver = Driver::with_gpu(&project, &evidence, WINDOW, Arc::clone(&gpu));
            driver.open_at(scene)?;
            check(replay.insert(Replay { driver, steps: Vec::new(), physics: None }))
        }));
        let error = match result {
            Ok(result) => result.err().map(|error| error.to_string()),
            Err(panic) => Some(panic.downcast_ref::<String>().map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("authoring assertion panicked").to_owned()),
        };
        if let Some(error) = &error { eprintln!("{id} failed: {error}"); }
        else { println!("{id} passed"); }
        cases.push(json!({"id":id, "passed":error.is_none(), "error":error, "scene":scene, "artifacts":evidence,
            "steps":replay.map(|replay| replay.steps).unwrap_or_default()}));
    }
    let failed = cases.iter().filter(|case| case["passed"] != true).count();
    let passed = cases.len() - failed;
    let receipt = json!({"schema_version":1, "host":"Editor", "engine":me_project::EngineInfo::current(me_project::Role::Editor),
        "adapter":adapter, "binary":exe, "binary_blake3":binary_hash, "fixture":fixture, "inputs":inputs,
        "window_px":WINDOW, "inspector_target_px":200, "game_px":[320,180], "exit_code":u8::from(failed > 0),
        "passed":passed, "failed":failed, "rerun":rerun, "cases":cases});
    let report = output.join("editor-authoring.json");
    let bytes = serde_json::to_vec_pretty(&receipt)?;
    fs::write(&report, &bytes)?;
    println!("RuleTile Variant Editor authoring: {passed} passed, {failed} failed, BLAKE3={} ({})", blake3::hash(&bytes), report.display());
    if failed > 0 { return Err(format!("{failed} authoring cases failed; see {}", report.display()).into()); }
    Ok(())
}

fn input_fingerprint(relative: &str, path: &Path, sidecar: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    let read = |path: &Path| match hash(path) {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("fingerprint {}: {error}", path.display())),
    };
    let (asset, meta) = (read(path)?, read(sidecar)?);
    Ok(json!({"path":relative, "present":asset.is_some(), "blake3":asset, "sidecar_present":meta.is_some(), "sidecar_blake3":meta}))
}

fn hash(path: &Path) -> Result<String, std::io::Error> {
    Ok(blake3::hash(&fs::read(path)?).to_hex().to_string())
}

#[test]
#[ignore = "requires an offscreen GPU adapter for the RuleTile authoring replay"]
fn author_input_replays() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = std::env::var_os("ME_RULE_TILE_VARIANT_TEST_OUTPUT").map_or_else(|| root.join("tmp/docs-artifacts/tilemap-rule-tile-variant"), std::path::PathBuf::from);
    let exe = std::env::current_exe().unwrap();
    let rerun = "cargo test --locked --offline -q -p me-editor --config 'profile.dev.package.me-asset.debug=1' --config 'profile.dev.package.me-render.debug=1' -- headless_canvas::rule_tile_variant::author_input_replays --exact --ignored --nocapture";
    run(&output, &root.join(PACK), &exe, rerun, false).unwrap();
}
