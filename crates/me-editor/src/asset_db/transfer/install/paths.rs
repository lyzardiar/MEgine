use super::{AssetMeta, Entry, at, legacy_guid, pin_chain, portable_key, validate_path};
use me_base::AssetGuid;
use me_project::{cache_paths::is_reparse_or_symlink, open_plain_file};
use std::{collections::{HashMap, HashSet}, fs, io::{self, Read}, path::{Path, PathBuf}};

pub(super) fn validate_entries(entries: &[Entry]) -> Result<(), String> {
    let mut paths = HashMap::new();
    let mut guids = HashSet::new();
    for entry in entries {
        validate_path(&entry.path)?;
        if !guids.insert(entry.guid) { return Err(at(Path::new(&entry.path), "duplicate asset GUID")); }
        let mut path = String::new();
        let mut parts = entry.path.split('/').peekable();
        while let Some(part) = parts.next() {
            if !path.is_empty() { path.push('/'); }
            path.push_str(part);
            let directory = parts.peek().is_some();
            reserve(&mut paths, &path, directory)?;
        }
        reserve(&mut paths, &format!("{path}.meta"), false)?;
    }
    Ok(())
}

fn reserve(paths: &mut HashMap<String, (String, bool)>, path: &str, directory: bool) -> Result<(), String> {
    let key = portable_key(path);
    if let Some((other, other_directory)) = paths.get(&key) {
        if directory && *other_directory && other == path { return Ok(()); }
        return Err(at(Path::new(path), format!("overlapping transfer path {other}")));
    }
    paths.insert(key, (path.into(), directory));
    Ok(())
}

#[derive(Default)]
pub(super) struct DirectoryNames(HashMap<PathBuf, HashMap<String, Vec<String>>>);

impl DirectoryNames {
    pub(super) fn exists(&mut self, parent: &Path, name: &str) -> Result<bool, String> {
        let path = parent.join(name);
        let names = match self.0.entry(parent.to_owned()) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let mut names = HashMap::<_, Vec<_>>::new();
                for item in fs::read_dir(parent).map_err(|error| at(parent, error))? {
                    let item = item.map_err(|error| at(parent, error))?;
                    if let Ok(name) = item.file_name().into_string() { names.entry(portable_key(&name)).or_default().push(name); }
                }
                entry.insert(names)
            }
        };
        if let Some(spellings) = names.get(&portable_key(name)) {
            if spellings.len() != 1 || spellings[0] != name { return Err(at(&path, "case-insensitive path conflict")); }
            return Ok(true);
        }
        match fs::symlink_metadata(&path) {
            Ok(_) => Err(at(&path, "path alias or concurrent change")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(at(&path, error)),
        }
    }
}

pub(super) fn verify_guids(project: &Path, guids: &HashMap<AssetGuid, Option<PathBuf>>) -> Result<(), String> {
    if guids.is_empty() { return Ok(()); }
    let assets = project.join("assets");
    if matches!(fs::symlink_metadata(&assets), Err(error) if error.kind() == io::ErrorKind::NotFound) { return Ok(()); }
    let mut pending = vec![assets];
    while let Some(directory) = pending.pop() {
        let _pins = pin_chain(&directory).map_err(|error| at(&directory, error))?;
        for item in fs::read_dir(&directory).map_err(|error| at(&directory, error))? {
            let item = item.map_err(|error| at(&directory, error))?;
            let path = item.path();
            let meta = fs::symlink_metadata(&path).map_err(|error| at(&path, error))?;
            if is_reparse_or_symlink(&meta) { continue; }
            if meta.is_dir() && !item.file_name().to_string_lossy().starts_with('.') {
                pending.push(path);
            } else if meta.is_file() && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("meta"))
                && let Some(guid) = sidecar_guid(&path)?
                && let Some(allowed) = guids.get(&guid)
                && allowed.as_deref() != Some(path.as_path())
            {
                return Err(at(&path, format!("asset GUID {guid} is already present")));
            }
        }
    }
    Ok(())
}

fn sidecar_guid(path: &Path) -> Result<Option<AssetGuid>, String> {
    #[derive(serde::Deserialize)]
    struct GuidOnly<T> { guid: T }

    let mut file = open_plain_file(path, false, false).map_err(|error| at(path, error))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|error| at(path, error))?;
    if let Ok(meta) = AssetMeta::parse_bytes(&bytes) { return Ok(Some(meta.guid)); }
    if let Some(guid) = legacy_guid(&bytes) { return Ok(Some(guid)); }
    let Ok(text) = std::str::from_utf8(&bytes) else { return Ok(None); };
    let text = text.trim_start_matches('\u{feff}');
    Ok(ron::from_str::<GuidOnly<AssetGuid>>(text).ok().map(|meta| meta.guid)
        .or_else(|| ron::from_str::<GuidOnly<String>>(text).ok()?.guid.parse().ok())
        .or_else(|| serde_json::from_str::<GuidOnly<String>>(text).ok()?.guid.parse().ok())
        .or_else(|| text.lines().filter_map(|line| line.trim().split_once(':'))
            .find_map(|(key, value)| {
                if key.trim().trim_matches('"') != "guid" { return None; }
                let value = value.trim().trim_end_matches(',');
                value.trim_matches('"').parse().ok().or_else(|| ron::from_str::<AssetGuid>(value).ok())
            })))
}
