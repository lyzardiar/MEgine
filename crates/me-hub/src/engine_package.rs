//! Windows offline engine package preview and verification of private staging trees.

mod paths;
mod zip_layout;

use crate::install::{Install, ROLES};
use me_project::{DirectoryFileId, ENGINE_FILE, EngineManifest, ProjectError, Result, Role, SCHEMA_VERSION, directory_file_id, same_absolute_path};
use me_project::cache_paths::to_verbatim_fs_path;
use paths::{Namespace, ensure_parent, lock_chain, read_regular, same_path, validate_path};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, HashSet}, fmt::Display, fs::{self, File, OpenOptions}, io::{self, BufReader, Read, Seek, Write}, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}};
use zip::{CompressionMethod, ZipArchive, ZipReadOptions, read::{ArchiveOffset, Config}};

const PACKAGE_MANIFEST: &str = "me-engine-package.ron";
const PACKAGE_VERSION: u32 = 1;
const PATH_INVALID: &str = "EnginePackagePathInvalid";
const INTEGRITY: &str = "EnginePackageIntegrityMismatch";
const IDENTITY: &str = "EngineIdentityMismatch";
const MAX_ENTRIES: usize = 65_536;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_PAYLOAD_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const BUFFER_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Identity {
    pub host_os: String,
    pub host_arch: String,
    pub engine_version: String,
    pub build_id: String,
}

impl Identity {
    pub fn from_manifest(manifest: &EngineManifest) -> Self {
        Self {
            host_os: manifest.host_os.to_ascii_lowercase(), host_arch: manifest.host_arch.to_ascii_lowercase(),
            engine_version: manifest.engine_version.clone(), build_id: manifest.build_id.trim().to_owned(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PackagePreview {
    pub identity: Identity,
    pub roles: Vec<Role>,
    pub payload_fingerprint: String,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
#[serde(deny_unknown_fields)]
struct PackageManifest {
    schema_version: u32,
    engine_version: String,
    build_id: String,
    host_os: String,
    host_arch: String,
    files: Vec<FileEntry>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
#[serde(deny_unknown_fields)]
struct FileEntry {
    path: String,
    size: u64,
    blake3: String,
}

#[derive(Clone, Copy)]
struct ZipEntry { index: usize, bytes: u64 }

struct PayloadFile {
    path: String,
    entry: ZipEntry,
    hash: blake3::Hash,
}

type Archive = ZipArchive<BufReader<File>>;

pub struct OpenPackage {
    path: PathBuf,
    archive: Option<Archive>,
    preview: PackagePreview,
    manifest: EngineManifest,
    files: Vec<PayloadFile>,
    directories: BTreeMap<String, ZipEntry>,
    total: u64,
    extracted_root: Option<(PathBuf, DirectoryFileId)>,
}

impl OpenPackage {
    pub fn open(path: &Path) -> Result<Self> {
        Self::from_file(path, read_regular(path, "preview", INTEGRITY)?)
    }

    pub(crate) fn from_file(path: &Path, file: File) -> Result<Self> {
        let mut file = BufReader::new(file);
        let layout = zip_layout::Layout::read(&mut file, path)?;
        let config = Config { archive_offset: ArchiveOffset::Known(0) };
        let mut archive = ZipArchive::with_config(config, file).map_err(|err| failure(INTEGRITY, "preview", path, err))?;
        if archive.has_duplicate_names() { return Err(failure(PATH_INVALID, "preview", path, "ZIP has duplicate entry names")); }
        if archive.len() != layout.count || archive.central_directory_start() != layout.central_start {
            return Err(failure(INTEGRITY, "preview", path, "central directory does not match the ZIP end record"));
        }
        let (mut zip_files, directories) = index_zip(&archive, path)?;
        let package_entry = require_manifest(&mut zip_files, PACKAGE_MANIFEST, path)?;
        let mut package: PackageManifest = read_manifest(&mut archive, package_entry, path, PACKAGE_MANIFEST)?.0;
        if package.schema_version != PACKAGE_VERSION {
            return Err(entry_failure(IDENTITY, "preview", path, PACKAGE_MANIFEST, format!("unsupported schema {}", package.schema_version)));
        }
        let (files, total) = match_payload(std::mem::take(&mut package.files), zip_files, &directories, package_entry.bytes, path)?;
        let engine = files.iter().find(|file| file.path == ENGINE_FILE)
            .ok_or_else(|| entry_failure(INTEGRITY, "preview", path, ENGINE_FILE, "engine manifest is missing"))?;
        let (mut manifest, manifest_hash): (EngineManifest, _) = read_manifest(&mut archive, engine.entry, path, ENGINE_FILE)?;
        if manifest_hash != engine.hash {
            return Err(entry_failure(INTEGRITY, "preview", path, ENGINE_FILE, "BLAKE3 does not match the package manifest"));
        }
        validate_identity(&package, &manifest, path)?;
        let roles = validate_roles(&mut manifest, &files, path)?;
        let payload_fingerprint = fingerprint(files.iter().map(|file| (file.path.as_str(), file.entry.bytes, file.hash)));
        let preview = PackagePreview { identity: Identity::from_manifest(&manifest), roles, payload_fingerprint };
        Ok(Self { path: path.to_owned(), archive: Some(archive), preview, manifest, files, directories, total, extracted_root: None })
    }

    pub fn preview(&self) -> &PackagePreview { &self.preview }

    /// Extract once into a private, already-created empty staging directory.
    pub fn extract(&mut self, root: &Path, cancel: &AtomicBool, mut progress: impl FnMut(u64, u64)) -> Result<String> {
        let stage = "extract";
        cancelled(cancel, stage, &self.path)?;
        let root = to_verbatim_fs_path(root).map_err(|err| failure(PATH_INVALID, stage, root, err))?;
        let _root_chain = lock_chain(&root, stage)?;
        // The pinned ordinary directory chain supplies containment without a Windows final-name query.
        let id = directory_file_id(&root).map_err(|err| failure(PATH_INVALID, stage, &root, err))?;
        let mut existing = fs::read_dir(&root).map_err(|err| failure(PATH_INVALID, stage, &root, err))?;
        if let Some(entry) = existing.next() {
            let path = entry.map_err(|err| failure(PATH_INVALID, stage, &root, err))?.path();
            return Err(failure(PATH_INVALID, stage, &path, "staging directory is not empty"));
        }
        let mut archive = self.archive.take().ok_or_else(|| failure(INTEGRITY, stage, &self.path, "package has already been extracted"))?;
        progress(0, self.total);
        cancelled(cancel, stage, &self.path)?;
        archive.validate_header_consistency().map_err(|err| failure(INTEGRITY, stage, &self.path, err))?;
        cancelled(cancel, stage, &self.path)?;
        for (path, entry) in &self.directories {
            let read = archive.by_index(entry.index).map_err(|err| entry_failure(INTEGRITY, stage, &self.path, path, err))?;
            stream(read, io::sink(), 0, cancel, stage, &root.join(path), |_| {})?;
        }
        let mut done = 0;
        let mut created = HashSet::new();
        for payload in &self.files {
            let path = root.join(&payload.path);
            cancelled(cancel, stage, &path)?;
            let read = archive.by_index(payload.entry.index).map_err(|err| entry_failure(INTEGRITY, stage, &self.path, &payload.path, err))?;
            let _parents = ensure_parent(&root, &payload.path, &mut created)?;
            let write = OpenOptions::new().write(true).create_new(true).open(&path).map_err(|err| failure(PATH_INVALID, stage, &path, err))?;
            let hash = stream(read, &write, payload.entry.bytes, cancel, stage, &path, |read| {
                done += read;
                progress(done, self.total);
            })?;
            if hash != payload.hash { return Err(failure(INTEGRITY, stage, &path, format!("BLAKE3 mismatch, expected {}, read {hash}", payload.hash))); }
            write.sync_all().map_err(|err| failure(INTEGRITY, stage, &path, err))?;
        }
        let mut file = archive.into_inner();
        file.rewind().map_err(|err| failure(INTEGRITY, stage, &self.path, err))?;
        let original_size = file.get_ref().metadata().map_err(|err| failure(INTEGRITY, stage, &self.path, err))?.len();
        let hash = stream(file, io::sink(), original_size, cancel, stage, &self.path, |_| {})?;
        self.extracted_root = Some((root, id));
        Ok(hash.to_hex().to_string())
    }

    pub fn verify_roles(&self, root: &Path, cancel: &AtomicBool) -> Result<()> {
        let stage = "verify roles";
        cancelled(cancel, stage, root)?;
        let absolute = to_verbatim_fs_path(root).map_err(|err| failure(PATH_INVALID, stage, root, err))?;
        let _root_chain = lock_chain(&absolute, stage)?;
        let id = directory_file_id(&absolute).map_err(|err| failure(PATH_INVALID, stage, &absolute, err))?;
        if !self.extracted_root.as_ref().is_some_and(|(path, extracted)| same_absolute_path(path, &absolute) && *extracted == id) {
            return Err(failure(INTEGRITY, stage, root, "roles require a staging tree extracted by this package"));
        }
        let mut staged = scan_tree(&absolute, cancel, stage)?;
        for file in &self.files {
            if staged.remove(&file.path) != Some((file.entry.bytes, file.hash)) {
                return Err(failure(INTEGRITY, stage, &root.join(&file.path), "staging file differs from the package payload"));
            }
        }
        if let Some((extra, _)) = staged.first_key_value() {
            return Err(failure(INTEGRITY, stage, &root.join(extra), "unexpected staging file"));
        }
        let install = Install { root: absolute, manifest: self.manifest.clone() };
        for &role in &self.preview.roles {
            let executable = install.root.join(install.manifest.executable(role).expect("validated role"));
            cancelled(cancel, stage, &executable)?;
            let _parents = lock_chain(executable.parent().expect("role has parent"), stage)?;
            let _file = read_regular(&executable, stage, INTEGRITY)?;
            install.probe_executable(role, &executable, cancel).map_err(|mut err| {
                err.message = format!("{stage}: {}", err.message);
                err
            })?;
        }
        cancelled(cancel, stage, root)
    }
}

type ZipEntries = BTreeMap<String, ZipEntry>;

fn index_zip(archive: &Archive, source: &Path) -> Result<(ZipEntries, ZipEntries)> {
    let mut namespace = Namespace::new();
    let mut files = BTreeMap::new();
    let mut dirs = BTreeMap::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_data(index).map_err(|err| failure(INTEGRITY, "preview", source, err))?;
        let raw = std::str::from_utf8(entry.name_raw()).map_err(|err| failure(PATH_INVALID, "preview", source, format!("entry {index} is not UTF-8: {err}")))?;
        let invalid = |why| entry_failure(PATH_INVALID, "preview", source, raw, why);
        if entry.name().ok().as_deref() != Some(raw) { return Err(invalid("ZIP path encodings disagree")); }
        let directory = raw.ends_with('/');
        let path = raw.strip_suffix('/').unwrap_or(raw);
        validate_path(path).map_err(invalid)?;
        namespace.insert(path, directory).map_err(invalid)?;
        let attrs = entry.external_attributes();
        let file_type = (attrs >> 16) & 0o170000;
        let expected_type = if directory { 0o040000 } else { 0o100000 };
        if entry.is_symlink() || attrs & (0x400 | 0x40 | 0x08) != 0 || (file_type != 0 && file_type != expected_type)
            || (!directory && attrs & 0x10 != 0) {
            return Err(invalid("ZIP entry is a link, reparse point or unsupported file type"));
        }
        if entry.encrypted() || !matches!(entry.compression(), CompressionMethod::Stored | CompressionMethod::Deflated) {
            return Err(entry_failure(INTEGRITY, "preview", source, raw, "expected an unencrypted Stored or Deflated entry"));
        }
        let bytes = entry.size();
        if bytes > MAX_FILE_BYTES || (directory && bytes != 0) {
            return Err(entry_failure(INTEGRITY, "preview", source, raw, "invalid directory size or single-file limit exceeded (4 GiB)"));
        }
        let entry = ZipEntry { index, bytes };
        if directory { dirs.insert(path.into(), entry); } else { files.insert(path.into(), entry); }
    }
    Ok((files, dirs))
}

fn require_manifest(entries: &mut ZipEntries, name: &str, path: &Path) -> Result<ZipEntry> {
    entries.remove(name).ok_or_else(|| entry_failure(INTEGRITY, "preview", path, name, "required manifest is missing"))
}

fn read_manifest<T: serde::de::DeserializeOwned>(archive: &mut Archive, entry: ZipEntry, source: &Path, name: &str) -> Result<(T, blake3::Hash)> {
    if entry.bytes > MAX_MANIFEST_BYTES { return Err(entry_failure(INTEGRITY, "preview", source, name, "manifest limit exceeded (16 MiB)")); }
    let options = ZipReadOptions::new().enforce_header_consistency(true);
    let file = archive.by_index_with_options(entry.index, options).map_err(|err| entry_failure(INTEGRITY, "preview", source, name, err))?;
    let mut bytes = Vec::new();
    let hash = stream(file, &mut bytes, entry.bytes, &AtomicBool::new(false), "preview", &source.join(name), |_| {})?;
    let parsed = ron::de::from_bytes(&bytes).map_err(|err| entry_failure(INTEGRITY, "preview", source, name, err))?;
    Ok((parsed, hash))
}

fn match_payload(files: Vec<FileEntry>, mut zip_files: ZipEntries, dirs: &ZipEntries, manifest_bytes: u64, source: &Path) -> Result<(Vec<PayloadFile>, u64)> {
    if files.len() >= MAX_ENTRIES { return Err(failure(INTEGRITY, "preview", source, "payload entry limit exceeded")); }
    let mut payload: Vec<PayloadFile> = Vec::with_capacity(files.len());
    let mut total = 0;
    for file in files {
        let path = &file.path;
        validate_path(path).map_err(|err| entry_failure(PATH_INVALID, "preview", source, path, err))?;
        if same_path(path, PACKAGE_MANIFEST) {
            return Err(entry_failure(INTEGRITY, "preview", source, path, "package manifest must not be in the payload table"));
        }
        if payload.last().is_some_and(|prev| prev.path >= file.path) {
            return Err(entry_failure(INTEGRITY, "preview", source, path, "payload table must be strictly sorted by path"));
        }
        if file.size > MAX_FILE_BYTES { return Err(entry_failure(INTEGRITY, "preview", source, path, "single-file limit exceeded (4 GiB)")); }
        total += file.size;
        if total + manifest_bytes > MAX_PAYLOAD_BYTES { return Err(entry_failure(INTEGRITY, "preview", source, path, "payload limit exceeded (8 GiB)")); }
        let entry = zip_files.remove(path).ok_or_else(|| entry_failure(INTEGRITY, "preview", source, path, "declared file is missing in the ZIP"))?;
        if entry.bytes != file.size {
            return Err(entry_failure(INTEGRITY, "preview", source, path, format!("declared {} bytes but ZIP contains {}", file.size, entry.bytes)));
        }
        let hash = blake3::Hash::from_hex(&file.blake3).map_err(|err| entry_failure(INTEGRITY, "preview", source, path, err))?;
        payload.push(PayloadFile { path: file.path, entry, hash });
    }
    if let Some((extra, _)) = zip_files.first_key_value() {
        return Err(entry_failure(INTEGRITY, "preview", source, extra, "ZIP file is absent from the payload table"));
    }
    for dir in dirs.keys() {
        let prefix = format!("{dir}/");
        let index = payload.partition_point(|entry| entry.path < prefix);
        if !payload.get(index).is_some_and(|entry| entry.path.starts_with(&prefix)) {
            return Err(entry_failure(PATH_INVALID, "preview", source, dir, "directory has no listed payload file"));
        }
    }
    Ok((payload, total))
}

fn validate_identity(package: &PackageManifest, manifest: &EngineManifest, source: &Path) -> Result<()> {
    let mismatch = |reason| entry_failure(IDENTITY, "preview", source, ENGINE_FILE, reason);
    if manifest.schema_version != SCHEMA_VERSION || semver::Version::parse(&manifest.engine_version).is_err() || manifest.build_id.trim().is_empty() {
        return Err(mismatch("invalid engine schema, semantic version or build ID"));
    }
    if package.engine_version != manifest.engine_version || package.build_id != manifest.build_id
        || package.host_os != manifest.host_os || package.host_arch != manifest.host_arch {
        return Err(mismatch("engine identity differs from the package manifest"));
    }
    if manifest.host_os != std::env::consts::OS || manifest.host_arch != std::env::consts::ARCH {
        return Err(entry_failure(IDENTITY, "preview", source, ENGINE_FILE, format!("package host {}-{} does not match {}-{}", manifest.host_os, manifest.host_arch, std::env::consts::OS, std::env::consts::ARCH)));
    }
    Ok(())
}

fn validate_roles(manifest: &mut EngineManifest, files: &[PayloadFile], source: &Path) -> Result<Vec<Role>> {
    let mut roles = Vec::new();
    let mut role_paths: Vec<String> = Vec::new();
    for (role, path) in [(Role::Editor, Some(&mut manifest.editor)), (Role::Cli, Some(&mut manifest.cli)), (Role::Player, manifest.player.as_mut())] {
        let Some(path) = path else { continue; };
        let normalized = path.to_str().ok_or_else(|| entry_failure(PATH_INVALID, "preview", source, ENGINE_FILE, format!("{} path is not UTF-8", role.flag())))?.replace('\\', "/");
        validate_path(&normalized).map_err(|err| entry_failure(PATH_INVALID, "preview", source, &normalized, err))?;
        if role_paths.iter().any(|old| same_path(old, &normalized)) {
            return Err(entry_failure(IDENTITY, "preview", source, &normalized, format!("{} must use a distinct role executable", role.flag())));
        }
        let named = files.binary_search_by_key(&normalized.as_str(), |file| file.path.as_str()).ok().map(|index| &files[index])
            .or_else(|| files.iter().find(|file| same_path(&file.path, &normalized)));
        let file = named.filter(|file| file.path != ENGINE_FILE)
            .ok_or_else(|| entry_failure(INTEGRITY, "preview", source, &normalized, format!("{} executable must be a listed payload file", role.flag())))?;
        *path = PathBuf::from(&file.path);
        roles.push(role);
        role_paths.push(normalized);
    }
    debug_assert_eq!(&roles, &ROLES[..roles.len()]);
    Ok(roles)
}

pub fn tree_fingerprint(root: &Path, cancel: &AtomicBool) -> Result<String> {
    Ok(fingerprint(scan_tree(root, cancel, "fingerprint")?.into_iter().map(|(path, (bytes, hash))| (path, bytes, hash))))
}

fn scan_tree(root: &Path, cancel: &AtomicBool, stage: &str) -> Result<BTreeMap<String, (u64, blake3::Hash)>> {
    cancelled(cancel, stage, root)?;
    let _root_chain = lock_chain(root, stage)?;
    let mut files = BTreeMap::new();
    let mut namespace = Namespace::new();
    let mut dirs = vec![String::new()];
    let mut count = 0;
    let mut total = 0;
    while let Some(dir) = dirs.pop() {
        let path = root.join(&dir);
        let _directories = lock_chain(&path, stage)?;
        let contents = fs::read_dir(&path).map_err(|err| failure(PATH_INVALID, stage, &path, err))?;
        let mut found = false;
        for entry in contents {
            cancelled(cancel, stage, &path)?;
            found = true;
            let entry = entry.map_err(|err| failure(PATH_INVALID, stage, &path, err))?;
            let path = entry.path();
            let name = entry.file_name().into_string().map_err(|_| failure(PATH_INVALID, stage, &path, "path is not UTF-8"))?;
            let relative = if dir.is_empty() { name } else { format!("{dir}/{name}") };
            validate_path(&relative).map_err(|err| failure(PATH_INVALID, stage, &path, err))?;
            if same_path(&relative, PACKAGE_MANIFEST) { return Err(failure(PATH_INVALID, stage, &path, "package manifest is not part of the installed tree")); }
            let kind = entry.file_type().map_err(|err| failure(PATH_INVALID, stage, &path, err))?;
            namespace.insert(&relative, kind.is_dir()).map_err(|err| failure(PATH_INVALID, stage, &path, err))?;
            if kind.is_dir() {
                dirs.push(relative);
                continue;
            }
            count += 1;
            if count >= MAX_ENTRIES { return Err(failure(INTEGRITY, stage, &path, "tree file limit exceeded")); }
            let file = read_regular(&path, stage, INTEGRITY)?;
            let bytes = file.metadata().map_err(|err| failure(INTEGRITY, stage, &path, err))?.len();
            if bytes > MAX_FILE_BYTES { return Err(failure(INTEGRITY, stage, &path, "single-file limit exceeded (4 GiB)")); }
            total += bytes;
            if total > MAX_PAYLOAD_BYTES { return Err(failure(INTEGRITY, stage, &path, "payload limit exceeded (8 GiB)")); }
            let hash = stream(file, io::sink(), bytes, cancel, stage, &path, |_| {})?;
            files.insert(relative, (bytes, hash));
        }
        if !found { return Err(failure(PATH_INVALID, stage, &path, "installed directories must contain payload files")); }
    }
    cancelled(cancel, stage, root)?;
    Ok(files)
}

// Match the release packager encoding of the sorted path, byte count and digest table.
fn fingerprint<P: AsRef<str>>(files: impl ExactSizeIterator<Item = (P, u64, blake3::Hash)>) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"MENGINE-OFFLINE-PAYLOAD-V1\0");
    hasher.update(&(files.len() as u32).to_le_bytes());
    for (path, size, hash) in files {
        let bytes = path.as_ref().as_bytes();
        hasher.update(&(bytes.len() as u32).to_le_bytes());
        hasher.update(bytes);
        hasher.update(&size.to_le_bytes());
        hasher.update(hash.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

fn stream(mut read: impl Read, mut write: impl Write, expected: u64, cancel: &AtomicBool, stage: &str, path: &Path, mut progress: impl FnMut(u64)) -> Result<blake3::Hash> {
    let at = |err| failure(INTEGRITY, stage, path, err);
    let mut count = 0;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0; BUFFER_BYTES];
    loop {
        cancelled(cancel, stage, path)?;
        let limit = (expected - count).saturating_add(1).min(BUFFER_BYTES as u64) as usize;
        let bytes = read.read(&mut buffer[..limit]).map_err(at)?;
        if bytes == 0 { break; }
        count += bytes as u64;
        if count > expected { return Err(failure(INTEGRITY, stage, path, format!("stream exceeded declared size of {expected} bytes"))); }
        write.write_all(&buffer[..bytes]).map_err(at)?;
        hasher.update(&buffer[..bytes]);
        progress(bytes as u64);
    }
    if count != expected { return Err(failure(INTEGRITY, stage, path, format!("expected {expected} bytes, read {count}"))); }
    Ok(hasher.finalize())
}

fn cancelled(cancel: &AtomicBool, stage: &str, path: &Path) -> Result<()> {
    if cancel.load(Ordering::Acquire) { return Err(failure("Cancelled", stage, path, "offline engine verification cancelled")); }
    Ok(())
}

fn entry_failure(code: &str, stage: &str, source: &Path, entry: &str, message: impl Display) -> ProjectError {
    failure(code, stage, source, format!("{entry:?}: {message}"))
}

fn failure(code: &str, stage: &str, path: &Path, message: impl Display) -> ProjectError {
    ProjectError::at(code, path, format!("{stage}: {message}"))
}

#[cfg(test)]
mod tests;
