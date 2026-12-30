use super::{Locked, Outcome, Package, at, descriptor, limited, transaction};
use crate::{AssetMeta, file::is_link, meta::{ASSET_META_SCHEMA_VERSION, compatible_importer, expected_importer, extract_legacy_guid}};
use me_base::AssetGuid;
use me_project::{StagingDir, open_plain_single_link_file};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{Read, Write}, path::{Path, PathBuf}};

type Identities = BTreeMap<AssetGuid, PathBuf>;
const MAX_META: u64 = 4 * 1024 * 1024;
const MAX_FILES: usize = 131072;

// Enforce the same names on case-sensitive and case-insensitive hosts.
pub(super) fn portable(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    !name.is_empty() && !name.starts_with('.') && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', '<', '>', ':', '"', '|', '?', '*']) && !name.chars().any(char::is_control)
        && !matches!(name.to_ascii_lowercase().as_str(), "library" | "target" | "tmp" | "meproject.ron")
        && !matches!(stem.as_str(), "CON" | "AUX" | "NUL" | "PRN" | "CONIN$" | "CONOUT$")
        && !["LPT", "COM"].iter().any(|prefix| stem.strip_prefix(prefix).is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")))
}

pub(super) fn directory(dir: &Path) -> Outcome<()> {
    let meta = fs::symlink_metadata(dir).map_err(at(dir))?;
    if !meta.is_dir() || is_link(&meta) { return Err(format!("expected plain directory: {}", dir.display())); }
    Ok(())
}

fn reserve(guids: &mut Identities, guid: AssetGuid, path: &Path) -> Outcome<()> {
    if guid.is_zero() { return Err(format!("zero asset GUID in {}", path.display())); }
    if let Some(other) = guids.insert(guid, path.to_owned()) {
        return Err(format!("asset GUID conflict {guid}: {} and {}", other.display(), path.display()));
    }
    Ok(())
}

pub(super) fn project_guids(project: &me_project::Project) -> Outcome<Identities> {
    let assets = project.assets.as_path();
    let mut guids = Identities::new();
    let mut pending = vec![assets.to_owned()];
    let scripts = project.root.join("scripts");
    if !matches!(fs::symlink_metadata(&scripts), Err(err) if err.kind() == std::io::ErrorKind::NotFound) { pending.push(scripts); }
    while let Some(dir) = pending.pop() {
        directory(&dir)?;
        for entry in fs::read_dir(&dir).map_err(at(&dir))? {
            let entry = entry.map_err(at(&dir))?;
            let path = entry.path();
            let name = entry.file_name();
            if dir == assets && name.eq_ignore_ascii_case("Packages") {
                if name != "Packages" { return Err(format!("managed asset directory conflicts with {}", path.display())); }
                continue;
            }
            if name.to_string_lossy().starts_with('.') { continue; }
            let meta = fs::symlink_metadata(&path).map_err(at(&path))?;
            if is_link(&meta) { return Err(format!("linked project asset: {}", path.display())); }
            if meta.is_dir() { pending.push(path); }
            else if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("meta")) {
                // Legacy and orphan project sidecars still own their identities.
                let bytes = limited(&path, MAX_META)?;
                let guid = AssetMeta::parse_bytes(&bytes).ok().map(|meta| meta.guid)
                    .or_else(|| extract_legacy_guid(std::str::from_utf8(&bytes).ok()?))
                    .ok_or_else(|| format!("invalid project sidecar: {}", path.display()))?;
                reserve(&mut guids, guid, &path)?;
            }
        }
    }
    Ok(guids)
}

fn files(root: &Path) -> Outcome<BTreeMap<String, PathBuf>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![(root.to_owned(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        directory(&dir)?;
        let mut names = BTreeSet::new();
        for entry in fs::read_dir(&dir).map_err(at(&dir))? {
            let entry = entry.map_err(at(&dir))?;
            let path = entry.path();
            let name = entry.file_name().into_string().map_err(|_| "package filenames must be UTF-8")?;
            if !portable(&name) || !names.insert(portable_key(&name)) {
                return Err(format!("non-portable or ambiguous asset name: {}", path.display()));
            }
            let relative = format!("{prefix}{name}");
            let meta = fs::symlink_metadata(&path).map_err(at(&path))?;
            if is_link(&meta) || (!meta.is_file() && !meta.is_dir()) {
                return Err(format!("invalid package entry: {}", path.display()));
            }
            if relative.len() > 1024 || files.len() + pending.len() >= MAX_FILES { return Err("package tree limit exceeded".into()); }
            if meta.is_dir() { pending.push((path, format!("{relative}/"))); }
            else { files.insert(relative, path); }
        }
        if names.is_empty() { return Err(format!("empty package directory: {}", dir.display())); }
    }
    for name in files.keys() {
        let paired = if let Some(asset) = name.strip_suffix(".meta") {
            !asset.ends_with(".meta") && files.contains_key(asset)
        } else {
            !name.to_ascii_lowercase().ends_with(".meta") && files.contains_key(&format!("{name}.meta"))
        };
        if !paired { return Err(format!("missing or ambiguous asset/.meta pair: {name}")); }
    }
    Ok(files)
}

fn portable_key(name: &str) -> String { name.to_lowercase().to_uppercase() }

#[test]
fn portable_names_reject_device_aliases_and_fold_final_sigma() {
    for name in ["../escape", ".hidden", "con.txt", "Com¹", "LPT2.dat", "foo\\x", "asset:stream", "abc."] { assert!(!portable(name)); }
    assert_eq!(portable_key("σ.png"), portable_key("ς.PNG"));
}

// Hash exactly the bytes being copied, including original sidecars. Never reopen a source to copy it.
pub(super) fn snapshot(package: &Package, root: &Path, target: Option<&Path>, guids: &mut Identities) -> Outcome<String> {
    let mut hash = blake3::Hasher::new();
    hash.update(b"MEgine.asset-package.v1\0");
    hash.update(&serde_json::to_vec(package).map_err(|err| err.to_string())?);
    let mut chunk = vec![0u8; 64 * 1024];
    for (name, path) in files(root)? {
        let mut output = if let Some(dest) = target {
            let dest = dest.join(&name);
            fs::create_dir_all(dest.parent().unwrap()).map_err(at(&dest))?;
            Some(fs::File::create_new(&dest).map_err(at(&dest))?)
        } else { None };
        hash.update(&(name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        let mut content = blake3::Hasher::new();
        if name.ends_with(".meta") {
            let bytes = limited(&path, MAX_META)?;
            let meta = AssetMeta::parse_bytes(&bytes).map_err(|err| format!("invalid package sidecar {}: {err}", path.display()))?;
            if meta.schema_version != ASSET_META_SCHEMA_VERSION { return Err(format!("unsupported package sidecar schema: {}", path.display())); }
            if let Some(expected) = expected_importer(&path.with_extension("")) && !compatible_importer(expected, meta.importer) {
                return Err(format!("{}: expected {expected:?} metadata, found {:?}", path.display(), meta.importer));
            }
            reserve(guids, meta.guid, &path)?;
            content.update(&bytes);
            if let Some(out) = &mut output { out.write_all(&bytes).map_err(at(&path))?; }
        } else {
            let mut file = open_plain_single_link_file(&path).map_err(at(&path))?;
            loop {
                let len = file.read(&mut chunk).map_err(at(&path))?;
                if len == 0 { break; }
                content.update(&chunk[..len]);
                if let Some(out) = &mut output { out.write_all(&chunk[..len]).map_err(at(&path))?; }
            }
        }
        hash.update(content.finalize().as_bytes());
    }
    Ok(hash.finalize().to_hex().to_string())
}

pub(super) fn prepare(registry: &Path, cache: &Path, dest: Option<&Path>, package: &Package, locked: Option<&Locked>, offline: bool, guids: &mut Identities) -> Outcome<(String, bool)> {
    let name = &package.name;
    if let Some(item) = locked {
        let cached = cache.join(&item.hash);
        if transaction::exists(&cached)? {
            let hash = snapshot(package, &cached, dest, guids)?;
            if hash != item.hash { return Err(format!("cached package checksum mismatch: {name}")); }
            return Ok((hash, true));
        }
    }
    if offline { return Err(format!("offline package unavailable: {name} {}", package.version)); }
    if &descriptor(registry, name, &package.version)? != package { return Err(format!("package manifest changed: {name}")); }
    let source = registry.join(name).join(&package.version).join("assets");
    let hash = snapshot(package, &source, dest, guids)?;
    if locked.is_some_and(|item| item.hash != hash) { return Err(format!("locked package checksum mismatch: {name}")); }
    let cached = cache.join(&hash);
    let cached_exists = transaction::exists(&cached)?;
    if cached_exists {
        if snapshot(package, &cached, None, &mut Identities::new())? != hash { return Err(format!("corrupt package cache: {name}")); }
    } else if let Some(dest) = dest {
        let stage = StagingDir::new(cache).map_err(|err| err.to_string())?;
        if snapshot(package, dest, Some(stage.path()), &mut Identities::new())? != hash { return Err(format!("staged package changed: {name}")); }
        stage.publish(&cached).map_err(|err| err.to_string())?;
    }
    Ok((hash, cached_exists))
}
