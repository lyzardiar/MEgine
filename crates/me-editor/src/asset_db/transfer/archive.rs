//! Bounded, checksummed project asset pairs in a single portable file.
use me_asset::{AssetMeta, meta::{ASSET_META_SCHEMA_VERSION, ImporterKind, compatible_importer, expected_importer, texture_meta_from_bytes}};
use me_base::AssetGuid;
use me_project::{StagingDir, open_plain_single_link_file, pin_plain_directory, rename_exclusive};
use std::{collections::{BTreeMap, BTreeSet}, fs::{self, File}, io::{self, BufReader, BufWriter, Read, Write}, path::{Component, Path, PathBuf}};

const MAGIC: &[u8; 8] = b"MEPKG001";
const HASH_BYTES: usize = 32;
const HEADER_BYTES: usize = MAGIC.len() + 4;
const ENTRY_BYTES: usize = 32;
const MAX_ENTRIES: usize = 4096;
const MAX_ARCHIVE_BYTES: usize = 256 << 20;
const MAX_META_BYTES: usize = 1 << 20;
const MAX_PATH_BYTES: usize = 1024;
const ARCHIVE_BUDGET: usize = MAX_ARCHIVE_BYTES - HEADER_BYTES - HASH_BYTES;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub path: String,
    pub guid: AssetGuid,
    pub bytes: Vec<u8>,
    pub meta: Vec<u8>,
}

fn at(path: &Path) -> impl FnOnce(io::Error) -> String + '_ { move |error| format!("{}: {error}", path.display()) }

pub(super) fn portable_key(name: &str) -> String { name.to_lowercase().to_uppercase() }

fn portable_component(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    !name.is_empty() && !name.starts_with('.') && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', '<', '>', ':', '"', '|', '?', '*']) && !name.chars().any(char::is_control)
        && !matches!(stem.as_str(), "CON" | "AUX" | "NUL" | "PRN" | "CONIN$" | "CONOUT$")
        && !["LPT", "COM"].iter().any(|prefix| stem.strip_prefix(prefix).is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")))
}

pub(super) fn validate_path(path: &str) -> Result<(), String> {
    let invalid = || format!("invalid package asset path {path:?}");
    let relative = path.strip_prefix("assets/").ok_or_else(invalid)?;
    if path.len() > MAX_PATH_BYTES || path.to_ascii_lowercase().ends_with(".meta")
        || relative.split('/').any(|name| !portable_component(name) || matches!(name.to_ascii_lowercase().as_str(), "library" | "target" | "tmp" | "meproject.ron"))
        || relative.split('/').next().is_some_and(|name| portable_key(name) == "PACKAGES")
    {
        return Err(invalid());
    }
    me_project::relative_path(Path::new(path)).map_err(|_| invalid())?;
    Ok(())
}

// Include implicit sidecars in file collisions. Folded directory prefixes
// occupy contiguous runs in the map, so adjacent paths reveal spelling aliases.
fn validate_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
    let mut files = BTreeMap::new();
    for path in paths {
        validate_path(path)?;
        for name in [path.to_owned(), format!("{path}.meta")] {
            if let Some(other) = files.insert(portable_key(&name), name.clone()) {
                return Err(format!("conflicting package paths {other:?} and {name:?}"));
            }
        }
    }
    let mut previous: Option<&str> = None;
    for (folded, path) in &files {
        if let Some((index, _)) = folded.match_indices('/').find(|&(index, _)| files.contains_key(&folded[..index])) {
            return Err(format!("package directory conflicts with file {:?}", &folded[..index]));
        }
        if let Some(previous) = previous {
            for (first, second) in previous.split('/').zip(path.split('/')) {
                if first == second { continue; }
                if portable_key(first) == portable_key(second) { return Err(format!("conflicting package paths {previous:?} and {path:?}")); }
                break;
            }
        }
        previous = Some(path);
    }
    Ok(())
}

pub(super) fn legacy_guid(bytes: &[u8]) -> Option<AssetGuid> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct GuidOnly<T> { guid: T }

    let text = std::str::from_utf8(bytes).ok()?.trim_start_matches('\u{feff}').trim();
    ron::from_str::<GuidOnly<AssetGuid>>(text).ok().map(|meta| meta.guid)
        .or_else(|| ron::from_str::<GuidOnly<String>>(text).ok()?.guid.parse().ok())
        .or_else(|| serde_json::from_str::<GuidOnly<String>>(text).ok()?.guid.parse().ok())
        .or_else(|| text.strip_prefix("guid:")?.trim().trim_matches('"').parse().ok())
}

fn sidecar_guid(path: &str, bytes: &[u8], expected: Option<AssetGuid>, seen: &mut BTreeSet<AssetGuid>) -> Result<AssetGuid, String> {
    if bytes.len() > MAX_META_BYTES { return Err(format!("{path}.meta exceeds 1 MiB")); }
    let importer = expected_importer(Path::new(path));
    let guid = match AssetMeta::parse_bytes(bytes) {
        Ok(meta) => {
            if !(1..=ASSET_META_SCHEMA_VERSION).contains(&meta.schema_version) {
                return Err(format!("{path}.meta has unsupported schema {}", meta.schema_version));
            }
            if let Some(importer) = importer && !compatible_importer(importer, meta.importer) {
                return Err(format!("{path}.meta expected importer {importer:?}, found {:?}", meta.importer));
            }
            meta.guid
        }
        Err(error) => legacy_guid(bytes)
            .or_else(|| (importer == Some(ImporterKind::TextureColor)).then(|| texture_meta_from_bytes(Some(bytes), path, true).ok().map(|meta| meta.guid)).flatten())
            .ok_or_else(|| format!("invalid sidecar {path}.meta: {error}"))?,
    };
    if guid.is_zero() || expected.is_some_and(|expected| expected != guid) {
        return Err(format!("{path}.meta has an empty or mismatched GUID"));
    }
    if !seen.insert(guid) { return Err(format!("{path}.meta has duplicate GUID {guid}")); }
    Ok(guid)
}

fn absolute(path: &Path) -> Result<PathBuf, String> {
    if path.components().any(|part| part == Component::ParentDir) { return Err(format!("unsafe package path {}", path.display())); }
    std::path::absolute(path).map_err(at(path))
}

fn bounded_file(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let file = open_plain_single_link_file(path).map_err(at(path))?;
    let length = file.metadata().map_err(at(path))?.len();
    if length > limit as u64 { return Err(format!("{} exceeds its package size limit", path.display())); }
    let mut bytes = Vec::with_capacity(length as usize);
    file.take(length + 1).read_to_end(&mut bytes).map_err(at(path))?;
    if bytes.len() as u64 != length { return Err(format!("{} changed while being read", path.display())); }
    Ok(bytes)
}

fn charge_entry(budget: usize, path_len: usize, meta_len: usize, asset_len: usize) -> Result<usize, String> {
    budget.checked_sub(ENTRY_BYTES).and_then(|budget| budget.checked_sub(path_len))
        .and_then(|budget| budget.checked_sub(meta_len)).and_then(|budget| budget.checked_sub(asset_len))
        .ok_or_else(|| "asset package exceeds 256 MiB".into())
}

pub(super) fn collect(project: &Path, paths: &[String]) -> Result<Vec<Entry>, String> {
    if paths.len() > MAX_ENTRIES { return Err("asset package exceeds 4096 entries".into()); }
    validate_paths(paths.iter().map(String::as_str))?;
    let project = absolute(project)?;
    let mut budget = ARCHIVE_BUDGET;
    let mut seen = BTreeSet::new();
    let mut sorted = paths.iter().collect::<Vec<_>>();
    sorted.sort_unstable();
    sorted.into_iter().map(|path| {
        let available = charge_entry(budget, path.len(), 0, 0)?;
        let meta = bounded_file(&project.join(format!("{path}.meta")), available.min(MAX_META_BYTES))?;
        let guid = sidecar_guid(path, &meta, None, &mut seen)?;
        let bytes = bounded_file(&project.join(path), available - meta.len())?;
        budget = charge_entry(budget, path.len(), meta.len(), bytes.len())?;
        Ok(Entry { path: path.to_owned(), guid, bytes, meta })
    }).collect()
}

// Version 1 frames use little-endian path (u32), metadata (u32) and asset
// (u64) lengths, 16 GUID bytes, then the path, sidecar and asset bytes.
pub(super) fn write(path: &Path, entries: &[Entry]) -> Result<(), String> {
    if entries.len() > MAX_ENTRIES { return Err("asset package exceeds 4096 entries".into()); }
    validate_paths(entries.iter().map(|entry| entry.path.as_str()))?;
    let mut budget = ARCHIVE_BUDGET;
    let mut seen = BTreeSet::new();
    for entry in entries {
        budget = charge_entry(budget, entry.path.len(), entry.meta.len(), entry.bytes.len())?;
        sidecar_guid(&entry.path, &entry.meta, Some(entry.guid), &mut seen)?;
    }
    let mut ordered = entries.iter().collect::<Vec<_>>();
    ordered.sort_unstable_by(|first, second| first.path.cmp(&second.path));

    let path = absolute(path)?;
    let parent = path.parent().filter(|_| path.file_name().and_then(|name| name.to_str()).is_some_and(portable_component))
        .ok_or_else(|| format!("invalid package destination {}", path.display()))?;
    let mut ancestors = parent.ancestors().collect::<Vec<_>>();
    ancestors.reverse();
    let mut pins = Vec::with_capacity(ancestors.len());
    for folder in ancestors {
        let pin = match pin_plain_directory(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match fs::create_dir(folder) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(at(folder)(error)),
                }
                pin_plain_directory(folder)
            }
            result => result,
        };
        pins.push(pin.map_err(at(folder))?);
    }
    let staging = StagingDir::new(parent).map_err(|error| error.to_string())?;
    let _stage_pin = pin_plain_directory(staging.path()).map_err(at(staging.path()))?;
    let temporary = staging.path().join("package");
    let file = File::create_new(&temporary).map_err(at(&path))?;
    let mut output = BufWriter::new(file);
    let result = (|| -> io::Result<()> {
        let mut hasher = blake3::Hasher::new();
        let mut chunk = |bytes: &[u8]| {
            output.write_all(bytes)?;
            hasher.update(bytes);
            Ok::<(), io::Error>(())
        };
        chunk(MAGIC)?;
        chunk(&(ordered.len() as u32).to_le_bytes())?;
        for entry in ordered {
            chunk(&(entry.path.len() as u32).to_le_bytes())?;
            chunk(&(entry.meta.len() as u32).to_le_bytes())?;
            chunk(&(entry.bytes.len() as u64).to_le_bytes())?;
            chunk(entry.guid.as_bytes())?;
            chunk(entry.path.as_bytes())?;
            chunk(&entry.meta)?;
            chunk(&entry.bytes)?;
        }
        output.write_all(hasher.finalize().as_bytes())?;
        output.flush()?;
        output.get_ref().sync_all()
    })();
    result.map_err(at(&path))?;
    drop(output);
    rename_exclusive(&temporary, &path).map_err(at(&path))
}

struct FrameReader {
    input: BufReader<File>,
    remaining: usize,
    hash: blake3::Hasher,
}

impl FrameReader {
    fn chunk(&mut self, bytes: &mut [u8]) -> io::Result<()> {
        let remaining = self.remaining.checked_sub(bytes.len()).ok_or(io::ErrorKind::UnexpectedEof)?;
        self.input.read_exact(bytes)?;
        self.hash.update(bytes);
        self.remaining = remaining;
        Ok(())
    }

    fn field<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut bytes = [0u8; N];
        self.chunk(&mut bytes)?;
        Ok(bytes)
    }

    fn bytes(&mut self, length: usize) -> io::Result<Vec<u8>> {
        if length > self.remaining { return Err(io::ErrorKind::UnexpectedEof.into()); }
        let mut bytes = vec![0; length];
        self.chunk(&mut bytes)?;
        Ok(bytes)
    }
}

pub(super) fn read(path: &Path) -> Result<Vec<Entry>, String> {
    let path = absolute(path)?;
    let file = open_plain_single_link_file(&path).map_err(at(&path))?;
    let length = file.metadata().map_err(at(&path))?.len();
    if !(HEADER_BYTES as u64 + HASH_BYTES as u64..=MAX_ARCHIVE_BYTES as u64).contains(&length) {
        return Err("asset package is truncated or exceeds 256 MiB".into());
    }
    let mut reader = FrameReader { input: BufReader::new(file), remaining: length as usize - HASH_BYTES, hash: blake3::Hasher::new() };
    if &reader.field::<8>().map_err(at(&path))? != MAGIC { return Err("unsupported asset package version".into()); }
    let count = u32::from_le_bytes(reader.field().map_err(at(&path))?) as usize;
    if count > MAX_ENTRIES || count > reader.remaining / ENTRY_BYTES { return Err("invalid asset package entry count".into()); }
    let mut entries = Vec::<Entry>::with_capacity(count);
    let mut seen = BTreeSet::new();
    for _ in 0..count {
        let path_len = u32::from_le_bytes(reader.field().map_err(at(&path))?) as usize;
        let meta_len = u32::from_le_bytes(reader.field().map_err(at(&path))?) as usize;
        let asset_len = usize::try_from(u64::from_le_bytes(reader.field().map_err(at(&path))?)).map_err(|_| "asset package entry length overflow")?;
        let guid = AssetGuid::from_bytes(reader.field().map_err(at(&path))?);
        let frame_len = path_len.checked_add(meta_len).and_then(|length| length.checked_add(asset_len));
        if path_len == 0 || path_len > MAX_PATH_BYTES || meta_len > MAX_META_BYTES
            || frame_len.is_none_or(|length| length > reader.remaining)
        {
            return Err("invalid asset package entry lengths".into());
        }
        let name = String::from_utf8(reader.bytes(path_len).map_err(at(&path))?).map_err(|_| "package paths must be UTF-8")?;
        validate_path(&name)?;
        if entries.last().is_some_and(|previous| previous.path >= name) { return Err("duplicate or unordered asset package paths".into()); }
        let meta = reader.bytes(meta_len).map_err(at(&path))?;
        sidecar_guid(&name, &meta, Some(guid), &mut seen)?;
        let bytes = reader.bytes(asset_len).map_err(at(&path))?;
        entries.push(Entry { path: name, guid, bytes, meta });
    }
    if reader.remaining != 0 { return Err("asset package has trailing payload".into()); }
    let mut checksum = [0u8; HASH_BYTES];
    reader.input.read_exact(&mut checksum).map_err(at(&path))?;
    if reader.input.read(&mut [0u8; 1]).map_err(at(&path))? != 0 { return Err("asset package changed while being read".into()); }
    if reader.hash.finalize().as_bytes() != &checksum { return Err("asset package BLAKE3 checksum mismatch".into()); }
    validate_paths(entries.iter().map(|entry| entry.path.as_str()))?;
    Ok(entries)
}

#[cfg(test)]
mod tests;
