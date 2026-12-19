//! Fast structural audit. Inspect one original prefab at a time and never
//! instantiate child templates, decode images or run scripts in this pass.
use super::{Result, counts, err, write_json};
use crate::external_projects::cocos::{AssetIndex, canonical_uuid};
use crate::external_projects::{Scene, Session};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufWriter, Write},
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

const UNRESOLVED: &str = "unresolved-references.jsonl";

/// The short audit only needs a few examples per prefab. Keep every unresolved
/// field available for follow-up without holding the full project in memory.
struct Findings {
    writer: Option<BufWriter<File>>,
    types: BTreeMap<String, u64>,
    missing_subassets: u64,
    unpaired: u64,
    script_classes: u64,
}

impl Findings {
    fn new(dir: Option<&Path>) -> Result<Self> {
        let writer = dir
            .map(|dir| File::create_new(dir.join(UNRESOLVED)).map(BufWriter::new))
            .transpose()
            .map_err(err)?;
        Ok(Self {
            writer,
            types: BTreeMap::new(),
            missing_subassets: 0,
            unpaired: 0,
            script_classes: 0,
        })
    }

    fn record(&mut self, assets: &AssetIndex, row: &mut Value) -> Result<()> {
        if let Some(uuid) = row["token"].as_str().and_then(canonical_uuid) {
            if row["status"] == "missing" {
                if let Some((base, _)) = uuid.split_once('@')
                    && let Some(parent) = assets.resolve(base)
                {
                    row["parentAsset"] = json!(parent.path);
                    self.missing_subassets += 1;
                }
                let unpaired = assets.unpaired_meta(&uuid);
                if !unpaired.is_empty() {
                    row["unpairedMetadata"] = json!(unpaired);
                    self.unpaired += 1;
                }
            }
            row["canonicalUuid"] = json!(uuid);
        }
        if let Some(writer) = &mut self.writer {
            serde_json::to_writer(&mut *writer, row).map_err(err)?;
            writer.write_all(b"\n").map_err(err)?;
        }
        Ok(())
    }

    fn collect(&mut self, scene: &Scene, assets: &AssetIndex) -> Result<(usize, usize)> {
        let mut refs = scene
            .references
            .iter()
            .filter(|r| !matches!(r.status, "resolved" | "null"))
            .peekable();
        let mut bad = 0;
        if refs.peek().is_some() {
            let owners: BTreeMap<_, _> = scene
                .nodes
                .iter()
                .map(|n| (n.id.as_str(), (n.object_index, n.object_index)))
                .chain(
                    scene
                        .components
                        .iter()
                        .map(|c| (c.id.as_str(), (c.object_index, c.node_index))),
                )
                .collect();
            for r in refs {
                let kind = r
                    .expected_type
                    .as_deref()
                    .filter(|s| s.len() <= 128)
                    .unwrap_or("unspecified");
                *self.types.entry(kind.to_owned()).or_default() += 1;
                let mut row = json!({"kind":"reference","path":scene.path,"owner":r.owner_id,"property":r.property_path,
                    "status":r.status,"expectedType":r.expected_type,"token":r.raw_token});
                if let Some(&(object_index, node_index)) = owners.get(r.owner_id.as_str()) {
                    row["objectIndex"] = json!(object_index);
                    row["nodePath"] = json!(scene.node_path(node_index));
                }
                self.record(assets, &mut row)?;
                bad += 1;
            }
        }
        // A custom component class ID is not a serialized field reference.
        // Report it separately so the reference totals stay comparable.
        let mut classes = 0;
        for component in &scene.components {
            if component.script_path.is_none() && canonical_uuid(&component.raw_type).is_some() {
                self.script_classes += 1;
                classes += 1;
                let mut row = json!({"kind":"scriptClass","path":scene.path,"owner":component.id,
                  "objectIndex":component.object_index,"nodePath":scene.node_path(component.node_index),
                  "property":"__type__","status":"unresolved","expectedType":"cc.Script","token":component.raw_type});
                self.record(assets, &mut row)?;
            }
        }
        Ok((bad, classes))
    }
}

pub(super) fn run(session: &Session, dir: Option<&Path>) -> Result<Value> {
    let start = Instant::now();
    let source = session.source.fork(Arc::new(AtomicBool::new(false)));
    let assets = &session.data.assets;
    let mut reference_counts = BTreeMap::<&str, u64>::new();
    let mut issue_counts = BTreeMap::<&str, u64>::new();
    let (mut files, mut readable, mut nodes, mut components, mut unresolved_files) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let (mut scripts, mut script_files) = (0u64, 0u64);
    let mut results = Vec::new();
    let mut findings = Findings::new(dir)?;
    for asset in assets.entries().iter().filter(|a| {
        !a.directory
            && a.path
                .rsplit_once('.')
                .is_some_and(|(_, e)| e.eq_ignore_ascii_case("prefab"))
    }) {
        files += 1;
        let result = Scene::read(&source, assets, asset, None);
        source
            .ensure_current()
            .map_err(|e| format!("{}: {}", asset.path, e.issue(&asset.path).code))?;
        match result {
            Err(issue) => {
                *issue_counts.entry(issue.code).or_default() += 1;
                results.push(json!({"path":asset.path,"readable":false,"error":issue.code}));
            }
            Ok(scene) => {
                readable += 1;
                nodes += scene.nodes.len() as u64;
                components += scene.components.len() as u64;
                let scripted = scene
                    .components
                    .iter()
                    .filter(|component| component.script_path.is_some())
                    .count() as u64;
                scripts += scripted;
                script_files += u64::from(scripted > 0);
                for issue in &scene.issues {
                    *issue_counts.entry(issue.code).or_default() += 1;
                }
                let (bad, classes) = findings.collect(&scene, assets)?;
                for reference in &scene.references {
                    *reference_counts.entry(reference.status).or_default() += 1;
                }
                unresolved_files += u64::from(bad != 0);
                if dir.is_some() {
                    let examples: Vec<_> = scene.references.iter()
                        .filter(|r| !matches!(r.status, "resolved" | "null")).take(16)
                        .map(|r| json!({"owner":r.owner_id,"property":r.property_path,"status":r.status,
                            "expectedType":r.expected_type,"uuid":r.raw_token.as_str().filter(|value| value.len() <= 128)})).collect();
                    results.push(
                        json!({"path":asset.path,"readable":true,"nodes":scene.nodes.len(),
                        "components":scene.components.len(),"scripts":scripted,
                        "diagnosticCodes":counts(scene.issues.iter().map(|issue| issue.code)),
                        "referenceStatus":counts(scene.references.iter().map(|r| r.status)),
                        "unresolvedReferences":bad,"unresolvedScriptClasses":classes,"examples":examples}),
                    );
                }
            }
        }
    }
    if let Some(mut writer) = findings.writer.take() {
        writer.flush().map_err(err)?;
    }
    let partial = readable != files
        || unresolved_files != 0
        || findings.script_classes != 0
        || !issue_counts.is_empty();
    let mut summary = json!({"scope":"serialized","status":if partial {"Partial"} else {"Complete"},
        "files":files,"readable":readable,"unreadable":files - readable,"nodes":nodes,"components":components,
        "scripts":scripts,"filesWithScripts":script_files,"filesWithUnresolvedReferences":unresolved_files,
        "referenceStatus":reference_counts,"diagnosticCodes":issue_counts,
        "unresolvedReferencesByType":findings.types,"missingSubassetsWithParent":findings.missing_subassets,
        "referencesWithUnpairedMetadata":findings.unpaired,"unresolvedScriptClasses":findings.script_classes,
        "unresolvedDetails":dir.map(|_|UNRESOLVED),
        "sourceReads":source.reads(),"elapsedMs":start.elapsed().as_millis()});
    if let Some(dir) = dir {
        write_json(&dir.join("prefab-audit.json"), &results)?;
    } else if readable != files {
        results.truncate(32);
        summary["unreadableExamples"] = Value::Array(results);
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::super::{Options, inspect};
    use std::fs;

    #[test]
    fn audit_streams_all_unresolved_fields_and_never_resolves_from_unpaired_sidecars() {
        let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = sandbox.path().join("source");
        let dir = root.join("assets");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            root.join("package.json"),
            br#"{"name":"demo","creator":{"version":"3.8.5"}}"#,
        )
        .unwrap();
        let orphan = "12345678-1234-4321-9234-123456789012";
        let image = "12345678-1234-4321-9234-123456789013";
        let class = "12345678-1234-4321-9234-123456789014";
        fs::write(
            dir.join("Missing.ts.meta"),
            serde_json::json!({"uuid":orphan,"importer":"typescript"}).to_string(),
        )
        .unwrap();
        fs::write(dir.join("Image.png"), b"not decoded").unwrap();
        fs::write(
            dir.join("Image.png.meta"),
            serde_json::json!({"uuid":image,"importer":"image"}).to_string(),
        )
        .unwrap();
        let frames = vec![
            serde_json::json!({"__uuid__":format!("{image}@missing"),"__expectedType__":"cc.SpriteFrame"});
            20
        ];
        let host = serde_json::json!([
            {"__type__":"cc.Prefab","data":{"__id__":1}},
            {"__type__":"cc.Node","_name":"One","_components":[{"__id__":2}]},
            {"__type__":class,"node":{"__id__":1},"frames":frames,"handler":{"__uuid__":orphan,"__expectedType__":"cc.Script"}}
        ]);
        fs::write(dir.join("one.prefab"), host.to_string()).unwrap();
        let out = sandbox.path().join("report");
        let info = inspect(Options {
            root,
            out: Some(out.clone()),
            audit_prefabs: true,
            ..Options::default()
        })
        .unwrap();
        let audit = &info["prefabAudit"];
        assert_eq!(audit["referencesWithUnpairedMetadata"], 1);
        assert_eq!(audit["missingSubassetsWithParent"], 20);
        assert_eq!(audit["unresolvedScriptClasses"], 1);
        assert_eq!(audit["referenceStatus"]["missing"], 21);
        assert_eq!(audit["unresolvedReferencesByType"]["cc.SpriteFrame"], 20);
        let details = fs::read_to_string(out.join(super::UNRESOLVED)).unwrap();
        let rows: Vec<serde_json::Value> = details
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(rows.len(), 22);
        assert_eq!(
            rows.iter()
                .filter(|r| r["parentAsset"] == "assets/Image.png")
                .count(),
            20
        );
        assert!(
            rows.iter()
                .all(|r| r["nodePath"] == "One" && r["objectIndex"] == 2)
        );
        assert!(
            rows.iter()
                .any(|r| r["unpairedMetadata"][0] == "assets/Missing.ts.meta")
        );
        assert!(
            rows.iter()
                .any(|r| r["kind"] == "scriptClass" && r["canonicalUuid"] == class)
        );
    }

    #[test]
    fn audit_counts_damaged_prefabs_and_never_renders_the_entire_project() {
        let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = sandbox.path().join("source");
        let dir = root.join("assets");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            root.join("package.json"),
            br#"{"name":"demo","creator":{"version":"3.8.5"}}"#,
        )
        .unwrap();
        fs::write(dir.join("one.prefab"), br#"[{"__type__":"cc.Prefab","data":{"__id__":1}},{"__type__":"cc.Node","_name":"One","_children":[],"_components":[],"custom":{"__uuid__":"12345678-1234-4321-9234-123456789012"}}]"#).unwrap();
        fs::write(dir.join("broken.prefab"), b"invalid").unwrap();
        fs::write(dir.join("unused.png"), b"not an image").unwrap();
        let out = sandbox.path().join("report");
        let info = inspect(Options {
            root,
            out: Some(out.clone()),
            audit_prefabs: true,
            ..Options::default()
        })
        .unwrap();
        let audit = &info["prefabAudit"];
        assert_eq!(audit["files"], 2);
        assert_eq!(audit["readable"], 1);
        assert_eq!(audit["unreadable"], 1);
        assert_eq!(audit["filesWithUnresolvedReferences"], 1);
        assert_eq!(audit["sourceReads"], 2);
        assert_eq!(info["status"], "Partial");
        assert!(out.join("prefab-audit.json").is_file());
        assert!(!out.join("document-0000.png").exists());
    }
}
