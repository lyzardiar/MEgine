//! TR-08 old archive evidence shared by Editor Game and Player.
use std::{collections::{BTreeMap, HashMap}, ffi::OsString, fs, path::{Path, PathBuf}};

use me_ecs::{SceneRecordId, World};
use me_render::{TrailRenderer2D, frame_debugger::{FrameCaptureReport, FrameEventKind}};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{SceneAsset};
use me_scene::trail_evidence::{EvidenceCase, SIZE};

type Result<T> = std::result::Result<T, String>;
const BASELINE_COMMIT: &str = "2b666cd50edcb3415fdb61a2ae74531ac65c7ecf";
const FLAG: &str = "--trail-legacy-baseline";

pub struct Archive {
    pub name: &'static str,
    pub project: &'static str,
    pub relative_scene: &'static str,
    sha256: &'static str,
    binary: bool,
}

const ARCHIVES: [Archive; 2] = [
    Archive { name: "legacy_ron", project: "assets/sprite-mask-2d", relative_scene: "assets/scenes/Legacy.mscene.ron",
        sha256: "f4509e7b43c533cec6c69acc340bf764951180a5fed55187eb61551fd36f5d54", binary: false },
    Archive { name: "legacy_binary", project: "assets/canvas-aspect-ratio-fitter-history", relative_scene: "scenes/Legacy40.mscene.bin",
        sha256: "721c13358f13bb610f77b43413e88244053e879549f2e3cb5a2fe0a80e56eb3f", binary: true },
];

impl Archive {
    fn scene(&self) -> String { format!("{}/{}", self.project, self.relative_scene) }

    fn read(&self, root: &Path) -> Result<SceneAsset> {
        let path = root.join(self.scene());
        if hash(&path)? != self.sha256 { return Err(format!("{}: old archive bytes differ from the frozen source", path.display())); }
        let scene = if self.binary { crate::load_scene_bin(&path) } else { crate::load_scene_ron(&path) }.map_err(error)?;
        if scene.entities.is_empty() || scene.entities.iter().any(|record| record.trail_renderer_2d.is_some()) {
            return Err(format!("{}: decoded records must all have TrailRenderer2D=None", path.display()));
        }
        Ok(scene)
    }
}

#[derive(Clone, Copy)]
pub enum Host { Editor, Player }

impl Host {
    fn name(self) -> &'static str { match self { Self::Editor => "editor", Self::Player => "player" } }

    fn binary_hash(self) -> &'static str {
        match self {
            Self::Editor => "2c3c29538f71b7a6adaf21ebf2e8730801b97aaf7624a09a96eb572537095933",
            Self::Player => "869a746e2403ee686ad5f551afb1595d348267db61515b6d97c3928f61857df3",
        }
    }

    fn frozen_ids(self, archive: &Archive) -> HashMap<u64, u64> {
        // Frozen schema-2 reports predate stable source IDs. Bind those exact
        // process-local handles to LegacyGreen (archive ordinal 1) and
        // Viewport/Content (ordinals 3/4, two slots after the RON sprite).
        // Candidate IDs are queried independently from the instantiated world.
        match (self, archive.binary) {
            (Self::Editor, false) => HashMap::from([(4294967259, 21)]),
            (Self::Player, false) => HashMap::from([(4294967271, 21)]),
            (Self::Editor, true) => HashMap::from([(4294967257, 21), (4294967256, 22)]),
            (Self::Player, true) => HashMap::from([(4294967269, 21), (4294967268, 22)]),
        }
    }
}

pub fn baseline_arg(args: &[OsString]) -> Result<Option<PathBuf>> {
    args.iter().position(|arg| arg == FLAG).map(|i| {
        args.get(i + 1).filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"))
            .map(PathBuf::from).ok_or_else(|| format!("{FLAG} requires a frozen capture directory"))
    }).transpose()
}

/// Read actual record IDs from the same instantiated world that will render the archive.
pub fn instantiated_ids(world: &mut World, scene: &SceneAsset) -> Result<HashMap<u64, u64>> {
    let expected: std::collections::HashSet<_> = scene.entities.iter().map(|row| row.stable_id).collect();
    let mut seen = std::collections::HashSet::new();
    let mut ids = HashMap::new();
    for (entity, record, trail) in world.query::<(me_ecs::Entity, &SceneRecordId, Option<&TrailRenderer2D>)>().iter(world) {
        if !expected.contains(&record.0) { continue; }
        if trail.is_some() || !seen.insert(record.0) { return Err(format!("unexpected TrailRenderer2D or duplicate scene record {}", record.0)); }
        ids.insert(entity.to_bits(), record.0);
    }
    if seen != expected || seen.len() != scene.entities.len() { return Err("not every archive record was instantiated exactly once".into()); }
    Ok(ids)
}

#[derive(Deserialize)]
struct Receipt {
    source_commit: String,
    executable_sha256: String,
    scene_sha256: String,
    exit_code: i32,
    command: Vec<String>,
    report_sha256: String,
    png_sha256: String,
}

fn error(err: impl std::fmt::Display) -> String { err.to_string() }
fn hash(path: &Path) -> Result<String> { Ok(format!("{:x}", Sha256::digest(fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?))) }

fn frame(report_path: &Path, png: &Path, image: &str, ids: &HashMap<u64, u64>) -> Result<Value> {
    let report: FrameCaptureReport = ron::from_str(fs::read_to_string(report_path).map_err(error)?.trim_start_matches('\u{feff}')).map_err(error)?;
    if report.target_size != SIZE || report.target_format != "Rgba8UnormSrgb" { return Err("expected a 128×96 sRGB target".into()); }
    let mut draws = Vec::new();
    for event in report.events.iter().filter(|event| matches!(event.kind, FrameEventKind::Draw { .. } | FrameEventKind::DrawIndexed { .. })) {
        if event.quad_sources.is_empty() { return Err(format!("Draw {} has no attributable source spans", event.event_id)); }
        let mut sources = Vec::new();
        for span in &event.quad_sources {
            let id = ids.get(&span.entity_bits).ok_or_else(|| format!("Draw {}: unbound entity handle {}", event.event_id, span.entity_bits))?;
            let sort_path = if span.world_sort_path.is_empty() {
                span.sprite_sort_key.into_iter().collect::<Vec<_>>()
            } else {
                span.world_sort_path.iter().map(|step| step.key).collect()
            };
            let sort_path = sort_path.into_iter().map(|key| {
                let layer = me_render::SORTING_LAYERS_2D.iter().find(|(_, rank)| *rank == key.0).ok_or_else(|| format!("unknown sorting layer rank {}", key.0))?.0;
                Ok(json!([layer, key.1]))
            }).collect::<Result<Vec<_>>>()?;
            sources.push(json!({"id": id.to_string(), "kind": span.kind, "sort_path": sort_path, "geometry_range": span.instances}));
        }
        draws.push(json!({"event_id": event.event_id, "sources": sources}));
    }
    if draws.is_empty() { return Err("old scene rendered no encoded Draws".into()); }
    let pixels = image::open(png).map_err(error)?.into_rgba8();
    if [pixels.width(), pixels.height()] != SIZE { return Err(format!("{}: unexpected PNG dimensions", png.display())); }
    let probes = [(16, 47), (64, 48), (127, 95)].map(|(x,y)| {
        let [r,g,b,a] = pixels.get_pixel(x, y).0.map(u32::from);
        [x,y,r,g,b,a]
    });
    Ok(json!({"image":image, "sha256":hash(png)?, "draws":draws, "probes":probes}))
}

/// Attach the legacy frames after serializing the original suite, preserving its author checks and frames.
pub fn write_report(
    root: &Path, out: &Path, baseline: &Path, host: Host, cases: &BTreeMap<String, EvidenceCase>,
    mut capture: impl FnMut(&Archive, &SceneAsset, &Path) -> Result<HashMap<u64, u64>>,
) -> Result<()> {
    let mut report = json!({"schema_version": 1, "cases": cases});
    let legacy = &mut report["cases"]["TR-08"];
    let mut failures = Vec::new();
    for archive in ARCHIVES {
        let result = (|| -> Result<Value> {
            let scene = archive.read(root)?;
            let source = baseline.join(host.name()).join(archive.name);
            let receipt_path = source.join("command.json");
            let receipt: Receipt = serde_json::from_slice(&fs::read(&receipt_path).map_err(|err| format!("{}: {err}", receipt_path.display()))?).map_err(error)?;
            let raw = source.join("report.ron");
            let png = source.join("game.png");
            if receipt.source_commit != BASELINE_COMMIT || receipt.executable_sha256 != host.binary_hash() ||
                receipt.scene_sha256 != archive.sha256 || receipt.exit_code != 0 || receipt.command.is_empty() ||
                receipt.report_sha256 != hash(&raw)? || receipt.png_sha256 != hash(&png)? {
                return Err(format!("{}: frozen capture receipt or fingerprints differ", source.display()));
            }
            let baseline_image = format!("{}_baseline.png", archive.name);
            let frozen_ids = host.frozen_ids(&archive);
            let before = frame(&raw, &png, &baseline_image, &frozen_ids)?;
            fs::copy(&png, out.join(baseline_image)).map_err(error)?;
            legacy["frames"][format!("{}_baseline", archive.name)] = before.clone();

            let dir = out.join(archive.name);
            fs::create_dir_all(&dir).map_err(error)?;
            let ids = capture(&archive, &scene, &dir)?;
            if hash(&root.join(archive.scene()))? != archive.sha256 { return Err("old scene changed during capture".into()); }
            let loaded_png = dir.join("game.png");
            let loaded_report = dir.join("report.ron");
            let after = frame(&loaded_report, &loaded_png, &format!("{}/game.png", archive.name), &ids)?;
            legacy["frames"][format!("{}_loaded", archive.name)] = after.clone();
            let decoded = |path| image::open(path).map(image::DynamicImage::into_rgba8).map_err(error);
            if before["draws"] != after["draws"] || decoded(&png)? != decoded(&loaded_png)? {
                return Err("legacy scene pixels or actual encoded Draws differ".into());
            }
            let mut stable_ids = ids.values().copied().collect::<Vec<_>>();
            stable_ids.sort_unstable();
            Ok(json!({"baseline_git_sha": BASELINE_COMMIT, "baseline_sha256": receipt.executable_sha256, "scene": archive.scene(),
                "scene_sha256": archive.sha256, "trail": null, "decoded_entities": scene.entities.len(), "instantiated_ids": stable_ids,
                "baseline_command": receipt.command, "baseline_exit_code": receipt.exit_code, "baseline_report_sha256": receipt.report_sha256,
                "baseline_entity_bits_by_id": frozen_ids.into_iter().map(|(bits, id)| (id, bits)).collect::<BTreeMap<_, _>>(),
                "loaded_entity_bits_by_id": ids.into_iter().map(|(bits, id)| (id, bits)).collect::<BTreeMap<_, _>>(),
                "loaded_report": format!("{}/report.ron", archive.name), "loaded_report_sha256": hash(&loaded_report)?}))
        })();
        legacy["checks"][archive.name] = match result {
            Ok(evidence) => json!({"passed": true, "evidence": evidence}),
            Err(err) => {
                failures.push(format!("{}: {err}", archive.name));
                json!({"passed": false, "error": err})
            }
        };
    }
    fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report).map_err(error)?).map_err(error)?;
    if failures.is_empty() { Ok(()) } else { Err(format!("TR-08 {}", failures.join(", "))) }
}

#[cfg(test)]
#[test]
fn old_archives_restore_without_trail_and_replace_existing_history_owner() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for archive in ARCHIVES {
        let scene = if archive.binary {
            archive.read(&root).unwrap()
        } else {
            // A Git checkout may expand this frozen text fixture to CRLF.
            // Compare the Git blob here, without changing the byte-exact baseline receipt.
            let path = root.join(archive.scene());
            let checkout = fs::read_to_string(&path).unwrap();
            let blob = checkout.replace("\r\n", "\n");
            assert_eq!(format!("{:x}", Sha256::digest(blob.as_bytes())), archive.sha256);
            let scene = crate::load_scene_ron(&path).unwrap();
            assert_eq!(scene, crate::format::decode_scene_ron(&blob).unwrap());
            scene
        };
        assert!(!scene.entities.is_empty());
        assert!(scene.entities.iter().all(|row| row.trail_renderer_2d.is_none()));
        let mut world = World::new();
        let old = world.spawn((me_ecs::LocalTransform::default(), TrailRenderer2D::default())).id();
        let ids = crate::format::try_restore_scene_snapshot(&mut world, &scene).unwrap();
        assert!(world.get_entity(old).is_err(), "{} retained previous trail owner", archive.name);
        assert_eq!(ids.len(), scene.entities.len(), "{} lost scene records", archive.name);
        assert_eq!(instantiated_ids(&mut world, &scene).unwrap().len(), scene.entities.len());
        let bytes = crate::format::encode_scene_bin(&scene).unwrap();
        let reopened = crate::format::decode_scene_bin(&bytes).unwrap();
        assert_eq!(reopened.entities.len(), scene.entities.len());
        assert!(reopened.entities.iter().all(|row| row.trail_renderer_2d.is_none()));
        crate::format::try_restore_scene_snapshot(&mut world, &reopened).unwrap();
        assert_eq!(instantiated_ids(&mut world, &reopened).unwrap().len(), reopened.entities.len());
    }
}
