use super::{Probe, SCHEMA_VERSION, source};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::{BufWriter, Write}, path::{Path, PathBuf}};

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

pub(super) fn err(error: impl std::fmt::Display) -> String { error.to_string() }

pub(super) fn write_json_new(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let mut writer = BufWriter::new(fs::File::create_new(path).map_err(err)?);
    serde_json::to_writer(&mut writer, value).map_err(err)?;
    writer.write_all(b"\n").and_then(|_| writer.flush()).map_err(err)
}

pub(super) fn checked_destination(
    destination: &Path,
    roots: &[(&Path, &str)],
    bad_parent: &str,
    bad_file: &str,
    link_error: &str,
) -> Result<(PathBuf, PathBuf), String> {
    let absolute = std::path::absolute(destination).map_err(err)?;
    let parent = absolute.parent().ok_or(bad_parent)?;
    source::check_chain(parent).map_err(|_| link_error.to_owned())?;
    let parent = fs::canonicalize(parent).map_err(err)?;
    for &(root, message) in roots {
        let resolved = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        if parent.starts_with(&resolved) { return Err(message.into()); }
    }
    let name = absolute.file_name().ok_or(bad_parent)?;
    if name.to_string_lossy().contains(':') { return Err(bad_file.into()); }
    Ok((parent.clone(), parent.join(name)))
}

pub(super) fn export(report: &Report, root: Option<&Path>, creator_engine: Option<&Path>, destination: &Path) -> Result<(), String> {
    let mut roots = Vec::new();
    if let Some(root) = root { roots.push((root, "Choose a destination outside the source project.")); }
    if let Some(engine) = creator_engine { roots.push((engine, "Choose a destination outside the Creator installation.")); }
    let (parent, target) = checked_destination(
        destination, &roots, "Choose a report file.", "Choose an ordinary report file.", "Choose an existing report folder without links.",
    )?;
    // Hold each destination ancestor through publication on Windows.
    #[cfg(windows)]
    let _pins: Vec<_> = parent.ancestors().map(me_project::pin_plain_directory).collect::<Result<_, _>>().map_err(err)?;
    let stage = me_project::StagingDir::new(&parent).map_err(err)?;
    let temporary = stage.path().join("report.json");
    let mut file = fs::File::create(&temporary).map_err(err)?;
    serde_json::to_writer_pretty(&mut file, report).map_err(err)?;
    file.write_all(b"\n").and_then(|_| file.sync_all()).map_err(err)?;
    drop(file);
    me_project::rename_exclusive(&temporary, &target).map_err(err)
}
