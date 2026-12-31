use super::archive::{Entry, legacy_guid, portable_key, validate_path};
use me_asset::AssetMeta;
use me_project::{open_plain_single_link_file, pin_plain_directory};
use std::{collections::HashMap, fs::File, io::{self, Read}, path::Path};

mod paths;
mod publish;
#[cfg(test)]
mod tests;

use paths::{DirectoryNames, verify_guids};

pub(super) fn plan(project: &Path, entries: &[Entry]) -> Result<Vec<bool>, String> {
    let project = std::path::absolute(project).map_err(|error| at(project, error))?;
    let _pins = pin_chain(&project).map_err(|error| at(&project, error))?;
    if me_project::asset_mount(&project) == project { return Err("Asset transfer requires an assets directory mount".into()); }
    paths::validate_entries(entries)?;
    let mut names = DirectoryNames::default();
    let mut guids = HashMap::new();
    let mut additions = Vec::with_capacity(entries.len());
    for entry in entries {
        let path = project.join(&entry.path);
        let sidecar = AssetMeta::sidecar_path(&path);
        let mut parent = project.clone();
        let mut pins = Vec::new();
        let mut missing = false;
        for part in entry.path.rsplit_once('/').unwrap().0.split('/') {
            if !names.exists(&parent, part)? {
                if names.exists(&parent, &format!("{part}.meta"))? {
                    return Err(at(&parent.join(part), "directory conflicts with an orphaned sidecar"));
                }
                missing = true;
                break;
            }
            parent.push(part);
            pins.push(pin_plain_directory(&parent).map_err(|error| at(&parent, error))?);
        }
        let new = if missing { true } else {
            let asset_exists = names.exists(&parent, path.file_name().and_then(|name| name.to_str()).unwrap())?;
            let meta_exists = names.exists(&parent, sidecar.file_name().and_then(|name| name.to_str()).unwrap())?;
            match (asset_exists, meta_exists) {
                (false, false) => true,
                (true, true) if matches_bytes(&path, &entry.bytes)? && matches_bytes(&sidecar, &entry.meta)? => false,
                _ => return Err(at(&path, "asset or sidecar conflicts with the transfer")),
            }
        };
        guids.insert(entry.guid, (!new).then_some(sidecar));
        additions.push(new);
    }
    verify_guids(&project, &guids)?;
    Ok(additions)
}

pub(super) fn apply(project: &Path, entries: &[Entry], expected: &[bool]) -> Result<(), String> {
    publish::apply_with(project, entries, expected, |source, target| me_project::rename_exclusive(source, target))
}

fn matches_bytes(path: &Path, expected: &[u8]) -> Result<bool, String> {
    let file = open_plain_single_link_file(path).map_err(|error| at(path, error))?;
    file_matches(&file, expected).map_err(|error| at(path, error))
}

fn file_matches(mut file: &File, expected: &[u8]) -> io::Result<bool> {
    if file.metadata()?.len() != expected.len() as u64 { return Ok(false); }
    let mut buffer = [0; 16 * 1024];
    for expected in expected.chunks(buffer.len()) {
        let actual = &mut buffer[..expected.len()];
        file.read_exact(actual)?;
        if actual != expected { return Ok(false); }
    }
    Ok(file.read(&mut buffer[..1])? == 0)
}

fn pin_chain(path: &Path) -> io::Result<Vec<File>> {
    if path.components().any(|part| part == std::path::Component::ParentDir) {
        return Err(io::Error::other("parent traversal in project path"));
    }
    path.ancestors().collect::<Vec<_>>().into_iter().rev().map(pin_plain_directory).collect()
}

fn at(path: &Path, error: impl std::fmt::Display) -> String { format!("{}: {error}", path.display()) }
