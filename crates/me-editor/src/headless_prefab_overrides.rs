//! Windowless Prefab acceptance driven through the real Editor and Game capture path.

mod apply;
mod canvas;
mod editor;
mod inspector;
mod nested;
mod pixels;
mod variants;
mod walkthrough;

use self::editor::Editor;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use serde_json::{Value, json};
use std::{fs, path::{Component, Path, PathBuf}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FIXTURE: &str = "assets/prefab-instance-overrides";
const EVIDENCE: &str = "tmp/docs-artifacts";
const BANNER: &str = "Prefabs/BannerUnit.prefab.ron";
const LEGACY: &str = "Prefabs/LegacyV4Unit.prefab.ron";
const DUAL: &str = "scenes/DualInstances.mscene.ron";
const LEGACY_SCENE: &str = "scenes/LegacyV4Check.mscene.ron";
const LEFT: [u64; 5] = [100, 101, 102, 103, 104];
const RIGHT: [u64; 5] = [200, 201, 202, 203, 204];
const IDS: &[&str] = &[
    "T0", "T1", "T2a", "T2b", "T3", "T4", "T5.1", "T5.2", "T5.3", "T5.4", "T6", "T7",
    "T8a", "T8b", "T8c", "T9a", "T9b", "PF-00", "PF-01", "PF-03", "PF-04",
    "ui_image.fill.method", "ui_image.fill.origin", "ui_image.fill.amount", "ui_image.fill.clockwise",
    "PF-09", "PF-10", "CIFU-11", "CIFU-11.compat", "CIFU-11.propagation", "CIFU-11.component", "CIFU-11.play_stop",
];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    if args.iter().any(|arg| arg == "--verify-prefab-nested") { return Some(nested::run(args)); }
    if args.iter().any(|arg| arg == "--verify-prefab-variants") { return Some(variants::run(args)); }
    let index = args.iter().position(|arg| arg == "--verify-prefab-overrides")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
            .ok_or("expected --verify-prefab-overrides <output_dir>")?.clone();
        let apply_only = args.iter().any(|arg| arg == "--prefab-apply-only");
        std::thread::Builder::new().name("prefab-overrides-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output), apply_only).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Prefab verification thread panicked")??;
        Ok(())
    })())
}

fn evidence_dir(root: &Path, requested: &Path) -> Result<PathBuf> {
    let requested = std::path::absolute(requested)?;
    let base = root.join(EVIDENCE);
    let relative = requested.strip_prefix(&base).map_err(|_| format!("output must be below {EVIDENCE}"))?;
    require(relative.components().next().is_some() && relative.components().all(|part| matches!(part, Component::Normal(_))),
        format!("expected a run directory below {EVIDENCE}"))?;
    let root = root.canonicalize()?;
    let mut current = root.clone();
    for part in Path::new(EVIDENCE).components().chain(relative.components()) {
        current.push(part);
        if !current.exists() { fs::create_dir(&current)?; }
        current = current.canonicalize()?;
        require(current.starts_with(&root), "evidence directory resolves outside the checkout")?;
        if part == Component::Normal("docs-artifacts".as_ref()) {
            require(current == root.join(EVIDENCE), "the evidence root must be a local checkout directory")?;
        }
    }
    require(current.starts_with(root.join(EVIDENCE)), "output resolves outside the evidence directory")?;
    require(fs::read_dir(&current)?.next().is_none(), "output directory must be empty")?;
    Ok(current)
}

fn verify(requested: &Path, apply_only: bool) -> Result {
    let root = std::env::current_dir()?;
    let output = evidence_dir(&root, requested)?;
    let mut report = Report::default();
    let result = (|| -> Result {
        let project = output.join("project");
        fs::create_dir(&project)?;
        crate::headless_canvas::copy_fixture(&root.join(FIXTURE), &project.join(FIXTURE))?;
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
        let mut editor = Editor::new(&project, gpu);
        if apply_only { return apply::verify(&mut editor, &mut report); }
        report.suite("dual", |report| walkthrough::dual(&mut editor, &output, report));
        report.suite("legacy", |report| walkthrough::legacy(&mut editor, report));
        report.suite("component_and_unpack", |report| inspector::topology(&mut editor, report));
        report.suite("narrow_and_play", |report| inspector::narrow_play(&mut editor, report));
        report.suite("canvas", |report| canvas::verify(&mut editor, report));
        Ok(())
    })();
    if let Err(error) = result { report.errors.push(json!({"suite": "setup", "error": error.to_string()})); }
    report.finish(&output, apply_only)
}

#[derive(Default)]
struct Report {
    checks: Vec<Value>,
    errors: Vec<Value>,
    t7: Option<Value>,
    apply: Vec<Value>,
}

impl Report {
    fn suite(&mut self, name: &str, run: impl FnOnce(&mut Self) -> Result) {
        if let Err(error) = run(self) {
            eprintln!("Prefab {name}: {error}");
            self.errors.push(json!({"suite": name, "error": error.to_string()}));
        }
    }

    fn check<T>(&mut self, ids: &[&str], run: impl FnOnce() -> Result<T>) -> Result<T> {
        let result = run();
        let error = result.as_ref().err().map(ToString::to_string);
        for id in ids {
            self.checks.push(json!({"id": id, "status": if error.is_none() { "passed" } else { "failed" }, "error": error}));
        }
        println!("Prefab {}: {}", ids.join("/"), error.as_deref().unwrap_or("passed"));
        result
    }

    fn finish(mut self, output: &Path, apply_only: bool) -> Result {
        let expected: Vec<_> = if apply_only { apply::RULES.iter().flat_map(|(_, children)| children.iter().copied()).collect() } else { IDS.to_vec() };
        for id in expected {
            if self.checks.iter().all(|entry| entry["id"] != id) {
                self.checks.push(json!({"id": id, "status": "skipped"}));
            }
        }
        let overrides: &[(&str, &[&str])] = &[
            ("T2", &["T2a", "T2b"][..]), ("T5", &["T5.1", "T5.2", "T5.3", "T5.4"][..]),
            ("T8", &["T8a", "T8b", "T8c"][..]), ("T9", &["T9a", "T9b"][..]),
            ("PF-02", &["T2a", "T2b"][..]), ("PF-05", &["T5.1", "T5.2", "T5.3", "T5.4"][..]),
            ("PF-06", &["T6", "T7"][..]), ("PF-07", &["T8a", "T8b", "T8c"][..]), ("PF-08", &["T9a", "T9b"][..]),
        ];
        for &(id, children) in if apply_only { apply::RULES } else { overrides } {
            let mut statuses = children.iter().filter_map(|child| self.checks.iter().find(|entry| entry["id"] == *child).map(|entry| &entry["status"]));
            let status = if statuses.clone().any(|s| s == "failed") { "failed" }
                else if statuses.all(|s| s == "passed") { "passed" } else { "skipped" };
            self.checks.push(json!({"id": id, "status": status, "depends_on": children}));
        }
        let failed = self.checks.iter().filter(|entry| entry["status"] != "passed").count() + self.errors.len();
        let mut summary = json!({
            "schema_version": 1, "checks": self.checks, "suite_errors": self.errors, "failed_or_skipped": failed,
            "t7": self.t7, "player_comparison": "pending_fixed_candidate",
        });
        if apply_only {
            summary["prefab_apply"] = json!({"observations": self.apply, "native_pending": apply::NATIVE_PENDING});
        }
        fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&summary)?)?;
        require(failed == 0, format!("{failed} Prefab checks failed or were skipped; see {}", output.join("summary.json").display()))
    }
}

fn require(ok: bool, message: impl Into<String>) -> Result {
    if ok { Ok(()) } else { Err(message.into().into()) }
}

fn write_prefab(path: &Path, prefab: &me_scene::format::PrefabAsset) -> Result {
    fs::write(path, ron::ser::to_string_pretty(prefab, ron::ser::PrettyConfig::default())?)?;
    Ok(())
}
