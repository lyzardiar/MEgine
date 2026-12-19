use super::{Probe, SCHEMA_VERSION, source};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::Write, path::Path};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Issue {
    pub severity: &'static str,
    pub code: &'static str,
    pub path: String,
    pub object_id: Option<String>,
    pub property_path: Option<String>,
    pub raw_token: Option<Value>,
    pub message: Option<String>,
}

impl Issue {
    pub fn new(severity: &'static str, code: &'static str, path: impl Into<String>) -> Self {
        Self { severity, code, path: path.into(), object_id: None, property_path: None, raw_token: None, message: None }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct Counts {
    pub info: usize,
    pub warning: usize,
    pub error: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Report {
    pub schema_version: u32,
    pub request_id: u64,
    pub session_id: u64,
    pub generation: u64,
    pub adapter_id: Option<&'static str>,
    pub stage: &'static str,
    pub status: &'static str,
    pub code: &'static str,
    pub version: Option<Value>,
    pub version_field: Option<&'static str>,
    pub versions: &'static [&'static str],
    pub source_fingerprint: Option<String>,
    pub source_reads: u64,
    pub incomplete: bool,
    pub counts: Counts,
    pub capabilities: BTreeMap<&'static str, &'static str>,
    pub issues: Vec<Issue>,
}

impl Report {
    pub(super) fn new(probe: &Probe, stage: &'static str, session_id: u64, generation: u64, source_fingerprint: Option<String>, mut issues: Vec<Issue>) -> Self {
        issues.sort_by(|left, right| {
            fn key(item: &Issue) -> (&str, Option<&str>, Option<&str>, &'static str) {
                (item.path.as_str(), item.object_id.as_deref(), item.property_path.as_deref(), item.code)
            }
            // Stable order for diagnostics at the same location, including multiple raw tokens.
            key(left).cmp(&key(right)).then_with(|| left.raw_token.as_ref().map(Value::to_string).cmp(&right.raw_token.as_ref().map(Value::to_string)))
        });
        issues.dedup();
        let mut counts = Counts::default();
        let mut incomplete = false;
        for issue in &issues {
            match issue.severity {
                "error" => counts.error += 1,
                "warning" => counts.warning += 1,
                _ => counts.info += 1,
            }
            incomplete |= matches!(issue.code, "LIMIT_EXCEEDED" | "IO_ERROR" | "PATH_OUTSIDE_ROOT");
        }
        let status = if session_id == 0 { "Blocked" } else if counts.warning + counts.error > 0 || incomplete { "Partial" } else { "Complete" };
        let declaration = probe.declaration;
        let capabilities = declaration.into_iter().flat_map(|item| item.capabilities.iter()).map(|&capability| {
            let value = if status == "Blocked" { "Unavailable" } else if status == "Partial" && capability == "preview" { "Partial" } else { "Available" };
            (capability, value)
        }).collect();
        Self {
            schema_version: SCHEMA_VERSION, request_id: probe.request_id, session_id, generation,
            adapter_id: declaration.map(|item| item.id), stage, status, code: probe.status, version: probe.version.clone(),
            version_field: declaration.filter(|item| item.id == "cocos.creator").map(|_| "package.json → creator.version"),
            versions: declaration.map_or(&[], |item| item.versions), source_fingerprint, source_reads: probe.source_reads, incomplete, counts, capabilities, issues,
        }
    }
}

pub(super) fn export(report: &Report, root: Option<&Path>, creator_engine: Option<&Path>, destination: &Path) -> Result<(), String> {
    let absolute = std::path::absolute(destination).map_err(|error| error.to_string())?;
    let parent = absolute.parent().ok_or("Choose a report file.")?;
    source::check_chain(parent).map_err(|_| "Choose an existing report folder without links.".to_owned())?;
    let parent = fs::canonicalize(parent).map_err(|error| error.to_string())?;
    let root = root.and_then(|root| fs::canonicalize(root).ok()).or_else(|| root.map(Path::to_path_buf));
    if root.as_ref().is_some_and(|root| parent.starts_with(root)) {
        return Err("Choose a destination outside the source project.".into());
    }
    if let Some(engine) = creator_engine {
        let engine = fs::canonicalize(engine).map_err(|error| error.to_string())?;
        if parent.starts_with(&engine) { return Err("Choose a destination outside the Creator installation.".into()); }
    }
    let name = absolute.file_name().ok_or("Choose a report file.")?;
    if name.to_string_lossy().contains(':') { return Err("Choose an ordinary report file.".into()); }
    let target = parent.join(name);
    // Hold each destination ancestor through publication on Windows.
    #[cfg(windows)]
    let _pins: Vec<_> = parent.ancestors().map(me_project::pin_plain_directory).collect::<Result<_, _>>().map_err(|error| error.to_string())?;
    let stage = me_project::StagingDir::new(&parent).map_err(|error| error.to_string())?;
    let temporary = stage.path().join("report.json");
    let mut file = fs::File::create(&temporary).map_err(|error| error.to_string())?;
    serde_json::to_writer_pretty(&mut file, report).map_err(|error| error.to_string())?;
    file.write_all(b"\n").and_then(|_| file.sync_all()).map_err(|error| error.to_string())?;
    drop(file);
    me_project::rename_exclusive(&temporary, &target).map_err(|error| error.to_string())
}
