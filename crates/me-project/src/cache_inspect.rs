#[cfg(feature = "ron-format")]
use crate::{Project, ProjectError, Result};
use crate::cache_paths::*;
use serde::{Deserialize, Serialize};
#[cfg(feature = "ron-format")]
use std::io::Read;
use std::{fs, io, path::Path, time::UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheHealthState { Empty, Healthy, PartialOrDirty, QuarantineResidue, ScanIoError, ReparsePointBlocked }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheSubcategoryKind { CookedAssets, SpriteAtlases, EditorFastCache, OtherCacheEntries }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheSubcategorySummary {
    pub kind: CacheSubcategoryKind,
    pub bytes: u64,
    pub file_count: u64,
    pub dirty_file_count: u64,
    pub valid_entry_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuarantineResidueEntry {
    pub relative_path: String,
    pub bytes: u64,
    pub file_count: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnmanagedLibrarySummary {
    pub bytes: u64,
    pub file_count: u64,
    pub top_level_entries: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReparsePointViolation { pub relative_path: String, pub kind: ReparseKind }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheIoErrorEntry { pub relative_path: String, pub message: String }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheInspectionReport {
    pub schema_version: u32,
    pub project_root: String,
    pub cache_root: String,
    pub health_state: CacheHealthState,
    pub reclaimable_total_bytes: u64,
    pub reclaimable_file_count: u64,
    pub cache_root_bytes: u64,
    pub cache_file_count: u64,
    pub cache_dir_count: u64,
    pub subcategories: Vec<CacheSubcategorySummary>,
    pub quarantine_bytes: u64,
    pub quarantine_file_count: u64,
    pub quarantine_entries: Vec<QuarantineResidueEntry>,
    pub protected_editor_layouts_bytes: u64,
    pub protected_editor_layouts_files: u64,
    pub unmanaged_library: UnmanagedLibrarySummary,
    pub last_modified_unix_ms: Option<u64>,
    pub reparse_violations: Vec<ReparsePointViolation>,
    pub io_errors: Vec<CacheIoErrorEntry>,
}

impl CacheInspectionReport {
    fn new(root: &Path) -> Self {
        use CacheSubcategoryKind::*;
        Self {
            schema_version: 1, project_root: display(root), cache_root: display(&root.join("Library/Cache")),
            health_state: CacheHealthState::Empty,
            reclaimable_total_bytes: 0, reclaimable_file_count: 0, cache_root_bytes: 0, cache_file_count: 0, cache_dir_count: 0,
            subcategories: [CookedAssets, SpriteAtlases, EditorFastCache, OtherCacheEntries].into_iter().map(|kind|
                CacheSubcategorySummary { kind, bytes: 0, file_count: 0, dirty_file_count: 0, valid_entry_count: 0 }).collect(),
            quarantine_bytes: 0, quarantine_file_count: 0, quarantine_entries: Vec::new(),
            protected_editor_layouts_bytes: 0, protected_editor_layouts_files: 0, unmanaged_library: UnmanagedLibrarySummary::default(),
            last_modified_unix_ms: None, reparse_violations: Vec::new(), io_errors: Vec::new(),
        }
    }

    fn issue(&mut self, root: &Path, path: &Path, issue: ScanIssue) {
        let relative_path = relative_display(root, path);
        match issue {
            ScanIssue::Reparse(kind) => self.reparse_violations.push(ReparsePointViolation { relative_path, kind }),
            ScanIssue::Io(error) => self.io_errors.push(CacheIoErrorEntry { relative_path, message: error.to_string() }),
        }
    }

    fn finish(mut self) -> Self {
        self.reclaimable_total_bytes = self.cache_root_bytes.saturating_add(self.quarantine_bytes);
        self.reclaimable_file_count = self.cache_file_count.saturating_add(self.quarantine_file_count);
        self.health_state = if !self.reparse_violations.is_empty() { CacheHealthState::ReparsePointBlocked }
            else if !self.io_errors.is_empty() { CacheHealthState::ScanIoError }
            else if !self.quarantine_entries.is_empty() { CacheHealthState::QuarantineResidue }
            else if self.subcategories.iter().any(|summary| summary.dirty_file_count != 0) { CacheHealthState::PartialOrDirty }
            else if self.cache_file_count != 0 { CacheHealthState::Healthy }
            else { CacheHealthState::Empty };
        self
    }
}

#[cfg(feature = "ron-format")]
pub fn inspect_project_cache(path: &Path) -> Result<CacheInspectionReport> {
    let path = to_verbatim_fs_path(path).map_err(|err| ProjectError::at("ProjectUnreadable", path, err))?;
    Ok(inspect_resolved_cache(&Project::open(&path)?.root))
}

/// The root must be the canonical path from Project::open.
pub fn inspect_resolved_cache(root: &Path) -> CacheInspectionReport {
    let mut report = CacheInspectionReport::new(root);
    let library = root.join("Library");
    let paths = match metadata(&library) {
        Ok(Some(meta)) => match directory_violation(root, &library, &meta) {
            Ok(None) => entries(&library),
            Ok(Some(kind)) => { report.issue(root, &library, ScanIssue::Reparse(kind)); return report.finish(); }
            Err(err) => Err(err),
        },
        Ok(None) => return report,
        Err(err) => Err(err),
    };
    let paths = match paths {
        Ok(paths) => paths,
        Err(err) => { report.issue(root, &library, ScanIssue::Io(err)); return report.finish(); }
    };

    for path in paths {
        let name = path.file_name().expect("Library child");
        let cache = same_component(name, "Cache");
        let layouts = same_component(name, "EditorLayouts");
        let residue = quarantine_id(name).is_some();
        if !residue && name.to_string_lossy().starts_with(QUARANTINE_PREFIX) {
            let kind = metadata(&path).ok().flatten().filter(is_reparse_or_symlink)
                .map_or(ReparseKind::InvalidCacheRootKind, |_| query_reparse_kind(&path));
            report.issue(root, &path, ScanIssue::Reparse(kind));
            continue;
        }
        let control = is_hub_internal_control_entry(name);
        let require_dir = cache || residue || same_component(name, ACTIVE_SESSIONS_DIR)
            || control && name.to_string_lossy().starts_with(".mengine-stage-");
        let mut files = 0u64;
        let mut bytes = 0u64;
        walk_cache_tree(root, &path, 0, require_dir, |entry, result| match result {
            Err(ScanIssue::Reparse(kind)) if cache || residue || control => report.issue(root, entry, ScanIssue::Reparse(kind)),
            Err(ScanIssue::Io(err)) if control && err.kind() == io::ErrorKind::NotFound => {}
            Err(ScanIssue::Io(err)) => report.issue(root, entry, ScanIssue::Io(err)),
            Err(ScanIssue::Reparse(_)) => {}
            Ok(meta) if !control && meta.is_file() => {
                files = files.saturating_add(1);
                bytes = bytes.saturating_add(meta.len());
                if cache {
                    let relative = entry.strip_prefix(&path).expect("cache child");
                    let kind = subcategory(relative);
                    let summary = &mut report.subcategories[kind as usize];
                    summary.bytes = summary.bytes.saturating_add(meta.len());
                    summary.file_count = summary.file_count.saturating_add(1);
                    match dirty(relative, entry, meta.len(), kind) {
                        Ok(true) => summary.dirty_file_count += 1,
                        Ok(false) if entry.extension().is_some_and(|ext| ext == "mcook") => summary.valid_entry_count += 1,
                        Ok(false) => {}
                        Err(err) => report.issue(root, entry, ScanIssue::Io(err)),
                    }
                    let modified = meta.modified().ok().and_then(|value| value.duration_since(UNIX_EPOCH).ok()).map(|value| value.as_millis() as u64);
                    report.last_modified_unix_ms = report.last_modified_unix_ms.max(modified);
                }
            }
            Ok(meta) if cache && meta.is_dir() && entry != path => report.cache_dir_count += 1,
            Ok(meta) if control && entry == path && !require_dir && !meta.is_file() => {
                report.issue(root, entry, ScanIssue::Reparse(ReparseKind::InvalidCacheRootKind));
            }
            Ok(_) => {}
        });
        if cache {
            report.cache_root_bytes = bytes;
            report.cache_file_count = files;
        } else if layouts {
            report.protected_editor_layouts_bytes = bytes;
            report.protected_editor_layouts_files = files;
        } else if residue {
            report.quarantine_bytes = report.quarantine_bytes.saturating_add(bytes);
            report.quarantine_file_count = report.quarantine_file_count.saturating_add(files);
            report.quarantine_entries.push(QuarantineResidueEntry { relative_path: relative_display(root, &path), bytes, file_count: files });
        } else if !control {
            report.unmanaged_library.bytes = report.unmanaged_library.bytes.saturating_add(bytes);
            report.unmanaged_library.file_count = report.unmanaged_library.file_count.saturating_add(files);
            report.unmanaged_library.top_level_entries.push(name.to_string_lossy().into_owned());
        }
    }
    report.finish()
}

pub(crate) enum ScanIssue { Io(io::Error), Reparse(ReparseKind) }

pub(crate) fn walk_cache_tree(root: &Path, start: &Path, depth: usize, require_dir: bool, mut visit: impl FnMut(&Path, std::result::Result<fs::Metadata, ScanIssue>)) {
    #[cfg(any(unix, windows))]
    use crate::paths::cache_directory_id;
    let mut pending = vec![(start.to_owned(), depth)];
    #[cfg(any(unix, windows))]
    let mut ancestors = Vec::new();
    while let Some((path, depth)) = pending.pop() {
        if depth > MAX_CACHE_SCAN_DEPTH {
            visit(&path, Err(ScanIssue::Io(io::Error::other("cache scan depth exceeds 32"))));
            continue;
        }
        let result = (|| {
            let meta = fs::symlink_metadata(&path).map_err(ScanIssue::Io)?;
            if is_reparse_or_symlink(&meta) { return Err(ScanIssue::Reparse(query_reparse_kind(&path))); }
            if meta.is_dir() || (path == start && require_dir) {
                if let Some(kind) = directory_violation(root, &path, &meta).map_err(ScanIssue::Io)? { return Err(ScanIssue::Reparse(kind)); }
                #[cfg(any(unix, windows))]
                {
                    ancestors.truncate(depth);
                    let id = cache_directory_id(&path).map_err(ScanIssue::Io)?;
                    if ancestors.contains(&id) { return Err(ScanIssue::Reparse(ReparseKind::DirectoryCycle)); }
                    ancestors.push(id);
                }
                pending.extend(entries(&path).map_err(ScanIssue::Io)?.into_iter().rev().map(|path| (path, depth + 1)));
            } else if !meta.is_file() {
                return Err(ScanIssue::Io(io::Error::other("non-regular cache entry")));
            }
            Ok(meta)
        })();
        visit(&path, result);
    }
}

fn subcategory(relative: &Path) -> CacheSubcategoryKind {
    use CacheSubcategoryKind::*;
    let parts: Vec<_> = relative.iter().map(|segment| segment.to_string_lossy()).collect();
    let shard = |s: &str| s.len() == 2 && s.bytes().all(|byte| byte.is_ascii_hexdigit());
    let cooked = |s: &str| s.strip_suffix(".mcook").is_some_and(|stem| stem.len() == 64 && stem.bytes().all(|b| b.is_ascii_hexdigit()))
        || s.contains(".mcook.") && s.ends_with(".tmp");
    match parts.as_slice() {
        [dir, ..] if dir == "sprite-atlas" => SpriteAtlases,
        [dir, ..] if dir == "fast_v4" => EditorFastCache,
        [leaf] if leaf.ends_with(".ron") => CookedAssets,
        [dir, file] if shard(dir) && cooked(file) => CookedAssets,
        [sprites, dir, file] if sprites == "sprites" && shard(dir) && cooked(file) => CookedAssets,
        _ => OtherCacheEntries,
    }
}

fn dirty(relative: &Path, path: &Path, bytes: u64, kind: CacheSubcategoryKind) -> io::Result<bool> {
    let leaf = path.file_name().expect("cache entry").to_string_lossy();
    if leaf.ends_with(".tmp") || relative.iter().any(|s| s.to_string_lossy().starts_with(".stage-"))
        || leaf.ends_with(".mcook") && bytes < 44
    {
        return Ok(true);
    }
    if kind == CacheSubcategoryKind::EditorFastCache {
        let Some((prefix, _)) = leaf.strip_suffix(".bin").and_then(|name| name.split_once('_'))
            .filter(|(_, key)| key.len() == 24 && key.bytes().all(|byte| byte.is_ascii_hexdigit()))
        else { return Ok(true); };
        return Ok(match prefix { "m" => bytes < 56, "t" => bytes < 16, "h" => bytes < 12, _ => true });
    }
    if relative == Path::new("sprite-atlas/catalog.ron") {
        #[cfg(feature = "ron-format")]
        {
            #[derive(Deserialize)]
            struct Catalog { magic: String }
            let parsed = read_ron::<Catalog>(path)?;
            return Ok(parsed.is_none_or(|catalog| catalog.magic != "ME-SPRITE-ATLAS-CATALOG"));
        }
        #[cfg(not(feature = "ron-format"))]
        return Ok(false);
    }
    Ok(false)
}

#[cfg(feature = "ron-format")]
pub(crate) fn read_ron<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
    Ok(if bytes.len() as u64 > LIMIT { None } else { ron::de::from_bytes(&bytes).ok() })
}
