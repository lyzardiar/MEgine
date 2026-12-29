//! Nested Prefab acceptance against a disposable copy of the shared fixture.

mod faults;
mod replay;

use super::{Editor, Result, evidence_dir, require};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_scene::{EntityRecord, PrefabAsset, PrefabSourceRef, SceneAsset};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, sync::Arc};

const PACK: &str = "assets/prefab-nested-instances";
const TRUTH: &str = "repros/pn-truth.json";
const COLOR: &str = "ui_image.color";
const RESCAN: &str = "PrefabRescanSourceBtn";
const REVERT: &str = "RevertField_ui_image.color";
const IMAGE_FOLD: &str = "Fold_UiImage";
const IMAGE_COLOR: &str = "OpenColor_UiImage";

#[derive(Deserialize)]
struct Truth {
    version: u32,
    scene: String,
    #[serde(deserialize_with = "guid")]
    scene_guid: AssetGuid,
    sizes: [[u32; 2]; 2],
    assets: BTreeMap<String, Asset>,
    slots: [Slot; 4],
    palette_rgba: BTreeMap<String, [u8; 4]>,
    checkpoints: BTreeMap<String, [String; 4]>,
    child_reference: Reference,
}

#[derive(Deserialize)]
struct Asset {
    path: String,
    #[serde(deserialize_with = "guid")]
    guid: AssetGuid,
}

impl Asset {
    fn source(&self) -> PrefabSourceRef { PrefabSourceRef { path: self.path.clone(), guid: Some(self.guid) } }
}

fn guid<'de, D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<AssetGuid, D::Error> {
    String::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
}

#[derive(Deserialize)]
struct Slot {
    slot: String,
    parent_root: u64,
    position_id: u64,
    child_to_parent: BTreeMap<u64, u64>,
    parent_to_scene: BTreeMap<u64, u64>,
    reference_target: u64,
    sample: [u32; 2],
}

#[derive(Deserialize)]
struct Reference { member: u64, target: u64, field: String }

impl Truth {
    fn load(fixture: &Path) -> Result<Self> {
        let truth: Self = serde_json::from_slice(&fs::read(fixture.join(TRUTH))?)?;
        require(truth.version == 1 && truth.child_reference.field == "ui_slider.target_graphic", "unsupported nested fixture truth schema")?;
        require(truth.sizes == super::pixels::SIZES, "unexpected nested fixture capture sizes")?;
        for path in std::iter::once(&truth.scene).chain(truth.assets.values().map(|asset| &asset.path)) {
            require(Path::new(path).strip_prefix(PACK).is_ok_and(|rest| rest.components().next().is_some()
                && rest.components().all(|part| matches!(part, std::path::Component::Normal(_)))), format!("invalid fixture path {path}"))?;
        }
        for name in ["P", "C"] {
            require(truth.assets.get(name).is_some_and(|asset| !asset.guid.is_zero()), format!("missing {name} GUID in fixture truth"))?;
        }
        for (index, slot) in truth.slots.iter().enumerate() {
            require(slot.slot == ["P1.L", "P1.R", "P2.L", "P2.R"][index] && slot.sample == [60 + 72 * index as u32, 76],
                format!("unexpected slot {} or sample {:?}", slot.slot, slot.sample))?;
            require([truth.child_reference.target, truth.child_reference.member].into_iter().all(|member|
                slot.child_to_parent.get(&member).is_some_and(|parent| slot.parent_to_scene.contains_key(parent))),
                format!("incomplete reference mapping for {}", slot.slot))?;
        }
        Ok(truth)
    }

    fn stage(&self, fixture: &Path, project: &Path) -> Result {
        crate::headless_canvas::copy_fixture(fixture, &project.join(PACK))?;
        for (path, expected) in [(&self.scene, self.scene_guid), (&self.assets["P"].path, self.assets["P"].guid), (&self.assets["C"].path, self.assets["C"].guid)] {
            let meta: AssetMeta = ron::de::from_bytes(&fs::read(AssetMeta::sidecar_path(&project.join(path)))?)?;
            require(meta.guid == expected, format!("sidecar GUID mismatch for {path}"))?;
        }
        let path = json!(self.scene);
        let guid = ron::to_string(&self.scene_guid)?;
        fs::write(project.join(me_project::PROJECT_FILE), format!(
            "(name: \"Nested Prefab Replay\", engine_version: \"2.0.0\", startup_scene: {path}, scenes: Some([(guid: {guid}, path: {path}, enabled: true)]))"
        ))?;
        Ok(())
    }
}

#[derive(Default)]
struct Report {
    steps: Vec<Value>,
    cases: BTreeMap<String, Value>,
    healthy: Option<PathBuf>,
}

impl Report {
    fn run(&mut self, id: &str, run: impl FnOnce(&mut Self) -> Result) {
        let result = run(self);
        let error = result.err().map(|err| err.to_string());
        println!("Nested Prefab {id}: {}", error.as_deref().unwrap_or("passed"));
        self.cases.insert(id.into(), json!({"status": if error.is_none() { "passed" } else { "failed" }, "error": error}));
    }
}

pub(super) fn run(args: &[String]) -> Result {
    require(args.iter().any(|arg| arg == "--nographics"), "requires --nographics")?;
    let path = |flag: &str| -> Result<PathBuf> {
        args.iter().position(|arg| arg == flag).and_then(|index| args.get(index + 1))
            .filter(|arg| !arg.is_empty() && !arg.starts_with("--")).map(PathBuf::from)
            .ok_or_else(|| format!("expected {flag} <directory>").into())
    };
    let requested = path("--verify-prefab-nested")?;
    let fixture = path("--fixture")?;
    std::thread::Builder::new().name("prefab-nested-verification".into()).stack_size(8 * 1024 * 1024)
        .spawn(move || verify(&requested, &fixture).map_err(|error| error.to_string()))?
        .join().map_err(|_| "nested Prefab verification thread panicked")??;
    Ok(())
}

fn verify(requested: &Path, fixture: &Path) -> Result {
    let output = evidence_dir(&std::env::current_dir()?, requested)?;
    let mut report = Report::default();
    let mut healthy_scene = None;
    let setup = (|| -> Result<_> {
        let truth = Truth::load(fixture)?;
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
        Ok((truth, gpu))
    })();
    match setup {
        Ok((truth, gpu)) => {
            for (id, run) in [("PN-01", replay::roundtrip as fn(&mut Replay<'_>) -> Result), ("PN-02-scene", replay::scene_revert),
                ("PN-02-parent", replay::parent_revert), ("PN-02-parent-component", replay::parent_component),
                ("PN-02-parent-position", replay::parent_position), ("PN-03", replay::apply), ("PN-03-conflicts", replay::conflicts),
                ("PN-03-boundaries", replay::boundaries), ("PN-07", replay::feedback), ("PN-08-multi-level", replay::multi_level)] {
                report.run(id, |report| {
                    let mut replay = Replay::new(report, &truth, gpu.clone(), &output, fixture, id)?;
                    run(&mut replay)?;
                    if id == "PN-03" { report.healthy = Some(output.join(id).join("project")); }
                    Ok(())
                });
            }
            for mode in faults::MODES {
                let id = format!("PN-04-{mode}");
                report.run(&id, |report| {
                    let mut replay = Replay::new(report, &truth, gpu.clone(), &output, fixture, &id)?;
                    faults::check(&mut replay, mode)
                });
            }
            if report.healthy.is_some() { healthy_scene = Some(truth.scene); }
        }
        Err(error) => report.run("setup", |_| Err(error)),
    }
    let failures = report.cases.values().filter(|case| case["status"] == "failed").count();
    let file = output.join("prefab-nested-report.json");
    fs::write(&file, serde_json::to_vec_pretty(&json!({"schema": 1, "cases": report.cases, "steps": report.steps,
        "healthy_project": report.healthy, "healthy_scene": healthy_scene}))?)?;
    println!("Nested Prefab report: {}", file.display());
    require(failures == 0, format!("{failures} nested Prefab verification cases failed"))
}

struct Replay<'a> {
    report: &'a mut Report,
    truth: &'a Truth,
    editor: Editor,
    gpu: Arc<GpuDevice>,
    dir: PathBuf,
    project: PathBuf,
    id: &'a str,
}

impl<'a> Replay<'a> {
    fn new(report: &'a mut Report, truth: &'a Truth, gpu: Arc<GpuDevice>, output: &Path, fixture: &Path, id: &'a str) -> Result<Self> {
        let dir = output.join(id);
        let project = dir.join("project");
        truth.stage(fixture, &project)?;
        let mut editor = Editor::new(&project, gpu.clone());
        editor.open_path(&project.join(&truth.scene))?;
        Ok(Self { report, truth, editor, gpu, dir, project, id })
    }

    fn note(&mut self, step: &str, evidence: Value) {
        self.report.steps.push(json!({"case": self.id, "step": step, "evidence": evidence}));
    }

    fn scene_path(&self) -> PathBuf { self.project.join(&self.truth.scene) }

    fn asset_path(&self, name: &str) -> PathBuf { self.project.join(&self.truth.assets[name].path) }

    fn fingerprints(&self) -> Result<Value> {
        let mut map = BTreeMap::new();
        for path in [self.asset_path("P"), self.asset_path("C"), self.scene_path()] {
            for path in [AssetMeta::sidecar_path(&path), path] {
                let data = match fs::read(&path) {
                    Ok(bytes) => json!({"blake3": blake3::hash(&bytes).to_hex().as_str(), "bytes": bytes.len()}),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Value::Null,
                    Err(error) => return Err(error.into()),
                };
                map.insert(self.editor.state.rel_path(&path), data);
            }
        }
        Ok(json!(map))
    }

    fn colors(&mut self, step: &str, checkpoint: &str, save: bool) -> Result {
        let expected = self.truth.checkpoints.get(checkpoint).ok_or_else(|| format!("missing checkpoint {checkpoint}"))?;
        let expected = expected.each_ref().map(|color| self.truth.palette_rgba.get(color).copied());
        for size in self.truth.sizes {
            let frame = self.editor.capture(size)?;
            let actual = self.truth.slots.each_ref().map(|slot| frame.get_pixel_checked(slot.sample[0], slot.sample[1]).map(|pixel| pixel.0));
            let path = self.dir.join(format!("{step}-game-{}x{}.png", size[0], size[1]));
            if save { frame.save(&path)?; }
            self.note(step, json!({"size": size, "rgba": actual, "expected": expected, "frame": save.then_some(path)}));
            require(actual == expected && actual.iter().all(Option::is_some), format!("{step}: sampled {actual:?}, expected {expected:?}"))?;
        }
        Ok(())
    }
}

fn row(rows: &[EntityRecord], id: u64) -> Result<&EntityRecord> {
    rows.iter().find(|row| row.stable_id == id).ok_or_else(|| format!("missing record {id}").into())
}

fn load_prefab(path: &Path) -> Result<PrefabAsset> { Ok(ron::de::from_bytes(&fs::read(path)?)?) }

fn write_prefab(path: &Path, prefab: &PrefabAsset) -> Result {
    fs::write(path, ron::ser::to_string_pretty(prefab, ron::ser::PrettyConfig::default())?)?;
    Ok(())
}

fn publish_prefab(replay: &Replay<'_>, path: &Path, prefab: &PrefabAsset) -> Result<PrefabSourceRef> {
    let relative = replay.editor.state.rel_path(path);
    let meta = AssetMeta::for_path(&relative, ImporterKind::Prefab);
    write_prefab(path, prefab)?;
    meta.write(path)?;
    Ok(PrefabSourceRef { guid: Some(meta.guid), path: relative })
}
