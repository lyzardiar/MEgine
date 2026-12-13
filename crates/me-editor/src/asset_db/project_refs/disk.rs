//! On-demand disk traversal. This is independent of Project's thumbnail queue
//! and never opens a scene in the editor or asks an importer to generate a GUID.
use super::{documents, graph::{Graph, Report}, media};
use me_asset::{AssetMeta, ImporterKind};
use std::{
    fs, io::Read, path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

const DOCUMENT_LIMIT: u64 = 16 * 1024 * 1024;
const META_LIMIT: u64 = 1024 * 1024;
const BYTE_BUDGET: u64 = 384 * 1024 * 1024;
const ENTRY_LIMIT: usize = 200_000;
const PATH_BUDGET: usize = 48 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Progress {
    pub cancelled: AtomicBool,
    pub entries: AtomicUsize,
    pub documents: AtomicUsize,
}

impl Progress {
    pub fn stopped(&self) -> bool { self.cancelled.load(Ordering::Relaxed) }
}

pub(super) struct Request {
    pub project: PathBuf,
    pub assets: PathBuf,
    pub target: String,
    pub slice: u32,
    pub folder: bool,
}

// The mount is joined to a canonical project root. Refuse any redirected
// component, including a junction replaced between discovery and decoding.
fn check(path: &Path, directory: bool) -> Result<u64, String> {
    let metadata = path.symlink_metadata().map_err(|e| e.to_string())?;
    if me_project::cache_paths::is_reparse_or_symlink(&metadata) || (if directory { !metadata.is_dir() } else { !metadata.is_file() })
        || path.canonicalize().map_err(|e| e.to_string())? != path
    {
        return Err("Missing, redirected or non-regular file or directory".into());
    }
    Ok(metadata.len())
}

fn reserve(path: &Path, limit: u64, remaining: &mut u64) -> Result<u64, String> {
    let size = check(path, false)?;
    if size > limit { return Err(format!("{size} bytes exceeds the {limit} byte input limit")); }
    if size > *remaining { *remaining = 0; return Err("Scan byte limit reached".into()); }
    *remaining -= size;
    Ok(size)
}

fn read_document(path: &Path, remaining: &mut u64) -> Result<Vec<u8>, String> {
    let size = reserve(path, DOCUMENT_LIMIT, remaining)?;
    let mut data = Vec::with_capacity(size as usize + 1);
    fs::File::open(path).and_then(|f| f.take(size + 1).read_to_end(&mut data)).map_err(|e| e.to_string())?;
    if size != data.len() as u64 { return Err("Document changed during the scan".into()); }
    Ok(data)
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let path = relative.to_str()?.replace('\\', "/");
    (path.len() <= 4096 && me_project::relative_path(Path::new(&path)).is_ok()).then_some(path)
}

fn identity(path: &Path, key: &str, remaining: &mut u64) -> Result<me_base::AssetGuid, String> {
    reserve(&AssetMeta::sidecar_path(path), META_LIMIT, remaining)?;
    let meta = AssetMeta::read(path, key, ImporterKind::Raw)
        .or_else(|_| AssetMeta::read(path, key, ImporterKind::Font))
        .map_err(|err| err.to_string())?;
    if meta.guid.is_zero() { Err("Empty GUID in sidecar".into()) } else { Ok(meta.guid) }
}

pub(super) fn scan(request: &Request, progress: &Progress) -> Result<Report, String> {
    let root = request.project.canonicalize().map_err(|e| e.to_string())?;
    let mount = request.assets.strip_prefix(&request.project).map_err(|_| "Asset folder is outside the project")?;
    let mount = if mount.as_os_str().is_empty() { root.clone() }
        else { root.join(me_project::relative_path(mount).map_err(|e| e.to_string())?) };
    check(&mount, true)?;
    let mut graph = Graph::default();
    let mut documents = Vec::new();
    let mut dirs = vec![mount];
    let mut remaining = BYTE_BUDGET;
    let mut path_bytes = 0;
    let mut seen = 0;
    let mut target_has_guid = false;
    'folders: while let Some(dir) = dirs.pop() {
        if progress.stopped() { return Err("Cancelled".into()); }
        let name = || relative(&root, &dir).unwrap_or_default();
        if let Err(err) = check(&dir, true) { graph.report.issue(&name(), err); continue; }
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) => { graph.report.issue(&name(), e.to_string()); continue; }
        };
        for entry in entries {
            if progress.stopped() { return Err("Cancelled".into()); }
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => { graph.report.issue(&name(), e.to_string()); continue; }
            };
            if !me_project::asset_entry_visible(&entry) { continue; }
            let path = entry.path();
            let Some(key) = relative(&root, &path) else {
                graph.report.issue(&name(), "Invalid or oversized project path");
                continue;
            };
            seen += 1;
            path_bytes += key.len();
            if seen > ENTRY_LIMIT || path_bytes > PATH_BUDGET || remaining == 0 {
                graph.report.issue(&key, "Discovery limit reached. Results are partial.");
                break 'folders;
            }
            progress.entries.store(seen, Ordering::Relaxed);
            if path.extension().is_some_and(|s| s.eq_ignore_ascii_case("meta")) {
                let asset = path.with_extension("");
                if asset.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
                    match identity(&asset, &key, &mut remaining) {
                        Ok(guid) => graph.orphan(guid, &key),
                        Err(e) => graph.report.issue(&key, e),
                    }
                }
                continue;
            }
            let kind = match entry.file_type() {
                Ok(kind) => kind,
                Err(e) => { graph.report.issue(&key, e.to_string()); continue; }
            };
            if kind.is_dir() {
                graph.insert(key);
                dirs.push(path);
                continue;
            }
            if !kind.is_file() { continue; }
            let id = graph.insert(key.clone());
            let sidecar = AssetMeta::sidecar_path(&path);
            if !matches!(sidecar.try_exists(), Ok(false)) {
                match identity(&path, &key, &mut remaining) {
                    Ok(guid) => {
                        graph.claim(guid, id);
                        target_has_guid |= key == request.target;
                    }
                    Err(e) => graph.report.issue(&key, format!("Sidecar · {e}")),
                }
            }
            if documents::supports(&key) || media::supports(&key) {
                documents.push((key, path, id));
            }
        }
    }
    if !target_has_guid && !request.folder {
        graph.report.issue(&request.target, "No readable identity. Only references saved without a GUID can match this path.");
    }
    documents.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    for (key, path, id) in documents {
        if progress.stopped() { return Err("Cancelled".into()); }
        if remaining == 0 { graph.report.issue(&key, "Scan byte limit reached. Results are partial."); break; }
        let bytes = match read_document(&path, &mut remaining) {
            Ok(bytes) => bytes,
            Err(error) => { graph.report.issue(&key, error); continue; }
        };
        let mut emit = |label: &str, guid, hint: &str, slice| graph.reference(id, label, guid, hint, slice);
        let result = if documents::supports(&key) {
            documents::visit(&key, &bytes, &mut emit)
        } else {
            media::visit(&key, &bytes, &mut emit)
        };
        if let Err(error) = result { graph.report.issue(&key, error); }
        graph.report.documents += 1;
        progress.documents.store(graph.report.documents, Ordering::Relaxed);
    }
    if progress.stopped() { return Err("Cancelled".into()); }
    Ok(graph.finish(&request.target, request.slice, request.folder))
}
