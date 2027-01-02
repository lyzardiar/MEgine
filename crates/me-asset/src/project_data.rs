//! Identity and package eligibility for script-readable project data.

pub mod typed;

use crate::{AssetError, AssetMeta, ImporterKind, file, meta::ASSET_META_SCHEMA_VERSION, sprite_index::regular_file, tree_walk::collect_dir_files};
use me_base::AssetGuid;
use me_platform::VfsMount;
#[cfg(any(windows, unix))]
use me_project::open_plain_single_link_file as open_data_file;
use std::{collections::{BTreeMap, BTreeSet}, fs, io::Read, path::{Path, PathBuf}};

const DATA_ROOT: &str = "assets/Data";
pub const MAX_BYTES: usize = 1024 * 1024;
pub const MAX_PATH_BYTES: usize = 1024;

pub fn is_data_location(path: &str) -> bool {
    path.len() <= MAX_PATH_BYTES && !path.contains(['<', '>', '"', '|', '?', '*'])
        && me_project::web_bundle::manifest::canonical_path(path)
        && path.strip_prefix("assets/Data/").is_some_and(|tail| tail.split('/').all(|part| !part.starts_with('.') && !part.ends_with(['.', ' '])))
}

pub fn is_data_path(path: &str) -> bool {
    is_data_location(path) && Path::new(path).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json") || ext.eq_ignore_ascii_case("txt"))
}

pub fn is_payload_path(path: &str) -> bool { is_data_path(path.strip_suffix(".meta").unwrap_or(path)) }

/// Index native identities from paths and sidecars. The script request reads the source.
pub fn scan(project: &Path) -> Result<Vec<(AssetGuid, String)>, AssetError> {
    let mut entries = Vec::new();
    visit_index(project, true, |_, path, _, _, meta| { entries.push((meta.guid, path.to_owned())); Ok(()) })?;
    Ok(entries)
}

/// Check every indexed source before publishing the project.
pub fn validate(project: &Path) -> Result<(), AssetError> { visit(project, |_, _, _, _| Ok(())) }

/// Read each eligible source and its validated sidecar once before staging the pair.
pub fn visit(project: &Path, mut read: impl FnMut(&str, &[u8], &[u8], &AssetMeta) -> Result<(), AssetError>) -> Result<(), AssetError> {
    let mut schemas = typed::DataSchemas::default();
    visit_index(project, true, |root, relative, source, meta_bytes, meta| {
        let bytes = read_contained(root, source)?;
        if typed::is_typed_path(relative) {
            schemas.parse(relative, &bytes)?;
        } else {
            validate_contents(relative, &bytes)?;
        }
        read(relative, &bytes, meta_bytes, meta)
    })
}

fn visit_index(project: &Path, require_typed_meta: bool, mut register: impl FnMut(&Path, &str, &Path, &[u8], &AssetMeta) -> Result<(), AssetError>) -> Result<(), AssetError> {
    let Some(assets) = exact_directory(&project.canonicalize()?, "assets")? else { return Ok(()); };
    let Some(data) = exact_directory(&assets, "Data")? else { return Ok(()); };
    let mut files = Vec::new();
    collect_dir_files(&data, DATA_ROOT, &mut files)?;
    files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut identities = DataIdentities::default();
    for (relative, source) in files {
        if !is_data_path(&relative) { continue; }
        let sidecar = AssetMeta::sidecar_path(&source);
        if !regular_file(&sidecar) {
            if require_typed_meta && typed::is_typed_path(&relative) { return Err(invalid(&relative, "data asset requires a regular Raw .meta")); }
            continue;
        }
        let meta_bytes = read_contained(&data, &sidecar)?;
        let Some(meta) = data_meta(&relative, &meta_bytes, require_typed_meta)? else { continue; };
        identities.add(&relative, meta.guid)?;
        register(&data, &relative, &source, &meta_bytes, &meta)?;
    }
    Ok(())
}

/// Build a fresh Web session index from files verified and staged in the immutable startup mount.
pub fn mounted_entries(mount: &impl VfsMount, paths: &[String]) -> Result<Vec<(AssetGuid, String)>, AssetError> {
    let mut identities = DataIdentities::default();
    let mut entries = Vec::new();
    for path in paths.iter().filter(|path| is_data_path(path)) {
        let sidecar = format!("{path}.meta");
        if !mount.exists(&sidecar) {
            if typed::is_typed_path(path) { return Err(invalid(path, "data asset requires a Raw .meta")); }
            continue;
        }
        let Some(meta) = data_meta(path, &mount.read_shared_bytes(&sidecar)?, true)? else { continue; };
        identities.add(path, meta.guid)?;
        entries.push((meta.guid, path.clone()));
    }
    Ok(entries)
}

#[derive(Default)]
struct DataIdentities {
    guids: BTreeMap<AssetGuid, String>,
    paths: BTreeSet<String>,
}

impl DataIdentities {
    fn add(&mut self, path: &str, guid: AssetGuid) -> Result<(), AssetError> {
        if !self.paths.insert(path.to_lowercase()) { return Err(invalid(path, "duplicate data path")); }
        if let Some(prior) = self.guids.insert(guid, path.to_owned()) {
            return Err(invalid(path, format!("GUID {guid} is already used by {prior}")));
        }
        Ok(())
    }
}

fn exact_directory(parent: &Path, name: &str) -> Result<Option<PathBuf>, AssetError> {
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        if entry.file_name() != name { continue; }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_dir() || file::is_link(&meta) { return Err(invalid(&path.display(), "expected a regular directory")); }
        return Ok(Some(path));
    }
    Ok(None)
}

fn read_contained(root: &Path, path: &Path) -> Result<Vec<u8>, AssetError> {
    if !regular_file(path) { return Err(invalid(&path.display(), "expected a regular file")); }
    if !path.starts_with(root) { return Err(invalid(&path.display(), "file is outside the project data directory")); }
    let file = open_data_file(path).map_err(|error| invalid(&path.display(), error))?;
    if file.metadata()?.len() > MAX_BYTES as u64 { return Err(invalid(&path.display(), "exceeds 1 MiB")); }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    check_size(&path.display(), &bytes)?;
    Ok(bytes)
}

#[cfg(not(any(windows, unix)))]
fn open_data_file(_path: &Path) -> std::io::Result<fs::File> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "native project data files are unavailable"))
}

fn data_meta(path: &str, bytes: &[u8], require_typed_meta: bool) -> Result<Option<AssetMeta>, AssetError> {
    check_size(path, bytes)?;
    let meta = AssetMeta::parse_bytes(bytes).map_err(|error| invalid(path, format!(".meta: {error}")))?;
    if meta.importer != ImporterKind::Raw {
        if require_typed_meta && typed::is_typed_path(path) { return Err(invalid(path, "data asset requires a Raw importer")); }
        return Ok(None);
    }
    if !(1..=ASSET_META_SCHEMA_VERSION).contains(&meta.schema_version) || meta.guid.is_zero() {
        return Err(invalid(path, "invalid .meta schema or zero GUID"));
    }
    Ok(Some(meta))
}

fn validate_contents(path: &str, bytes: &[u8]) -> Result<(), AssetError> {
    check_size(path, bytes)?;
    let text = std::str::from_utf8(bytes).map_err(|error| invalid(path, format!("expected UTF-8: {error}")))?;
    if Path::new(path).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        serde_json::from_str::<serde_json::Value>(text).map_err(|error| invalid(path, format!("invalid JSON: {error}")))?;
    }
    Ok(())
}

fn check_size(path: impl std::fmt::Display, bytes: &[u8]) -> Result<(), AssetError> {
    if bytes.len() > MAX_BYTES { return Err(invalid(path, "exceeds 1 MiB")); }
    Ok(())
}

fn invalid(path: impl std::fmt::Display, detail: impl std::fmt::Display) -> AssetError {
    AssetError::InvalidProjectData(format!("{path}: {detail}"))
}
