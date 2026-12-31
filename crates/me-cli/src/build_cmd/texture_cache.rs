//! Desktop packages own only the texture keys published by this build.
use crate::{font_pack::regular_source, package_output::hash_payload_file};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};

fn relative(key: &str) -> Result<PathBuf, String> {
    if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(format!("Invalid texture cache key {key:?}"));
    }
    Ok(Path::new("Library/Cache").join(&key[..2]).join(format!("{key}.mcook")))
}

pub(super) fn stale(root: &Path, current: &BTreeSet<PathBuf>, path: &Path) -> bool {
    if path.extension().is_none_or(|ext| ext != "mcook") || current.contains(path) { return false; }
    let Some(key) = path.file_stem().and_then(|s| s.to_str()) else { return false; };
    // Mesh, audio, editor and user payloads can share this extension and directory.
    relative(key).is_ok_and(|file| path.strip_prefix(root).is_ok_and(|suffix| file == Path::new("Library/Cache").join(suffix)))
        && me_asset::texture_import::is_cached_texture(path)
}

pub(super) fn hashes(stage: &Path, current: &BTreeSet<PathBuf>) -> Result<BTreeMap<String, String>, String> {
    current.iter().map(|path| {
        let key = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| format!("Texture cache filename: {}", path.display()))?;
        Ok((key.to_owned(), hash_payload_file(&stage.join(relative(key)?))?))
    }).collect()
}

pub(crate) fn check_output(output: &Path, old: &BTreeMap<String, String>, next: &BTreeMap<String, String>,
    obsolete: &mut BTreeMap<PathBuf, String>) -> Result<(), String> {
    for (key, expected) in old.iter().chain(next.iter().filter(|(key, _)| !old.contains_key(*key))) {
        let Some(file) = regular_source(output, &relative(key)?)? else { continue; };
        if hash_payload_file(&file)? != *expected || !me_asset::texture_import::is_cached_texture(&file) {
            return Err(format!("TextureCachePackageFileChanged: {}", file.display()));
        }
        if !next.contains_key(key) { obsolete.insert(file, expected.clone()); }
    }
    Ok(())
}
