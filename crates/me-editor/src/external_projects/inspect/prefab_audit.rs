//! Fast structural audit. Inspect one original prefab at a time and never
//! instantiate child templates, decode images or run scripts in this pass.
use super::{Result, counts, write_json};
use crate::external_projects::{Scene, Session};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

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
                let mut bad = 0;
                for reference in &scene.references {
                    *reference_counts.entry(reference.status).or_default() += 1;
                    if !matches!(reference.status, "resolved" | "null") {
                        bad += 1;
                    }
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
                        "unresolvedReferences":bad,"examples":examples}),
                    );
                }
            }
        }
    }
    let partial = readable != files || unresolved_files != 0 || !issue_counts.is_empty();
    let mut summary = json!({"scope":"serialized","status":if partial {"Partial"} else {"Complete"},
        "files":files,"readable":readable,"unreadable":files - readable,"nodes":nodes,"components":components,
        "scripts":scripts,"filesWithScripts":script_files,"filesWithUnresolvedReferences":unresolved_files,
        "referenceStatus":reference_counts,"diagnosticCodes":issue_counts,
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
