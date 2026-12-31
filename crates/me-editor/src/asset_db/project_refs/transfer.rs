//! Resolve the static closure before writing any archive data.
use super::{DECODER, disk, documents, graph::Graph, media};
use me_asset::AssetMeta;
use me_base::AssetGuid;
use std::{fs, io::ErrorKind, path::Path};

mod atlas;
mod model;
mod scripts;
mod sprite;

const FILE_LIMIT: usize = 4096;

enum Entry {
    Folder(Vec<usize>),
    Asset(Option<AssetGuid>),
    Blocked(String),
}

pub(crate) fn transfer_paths(project: &Path, roots: &[String]) -> Result<Vec<String>, String> {
    if roots.is_empty() { return Ok(Vec::new()); }
    let _gate = DECODER.lock().unwrap_or_else(|err| err.into_inner());
    std::panic::catch_unwind(|| collect(project, roots, FILE_LIMIT))
        .unwrap_or_else(|_| Err("An asset dependency could not be decoded".into()))
}

fn contextual(path: &str, error: impl std::fmt::Display) -> String { format!("{path} · {error}") }

fn discover(project: &Path, remaining: &mut u64) -> Result<(Graph, Vec<Entry>), String> {
    let mut graph = Graph::default();
    let mount = graph.insert("assets".into());
    let mut entries = vec![Entry::Folder(Vec::new())];
    let mut pending = vec![mount];
    let (mut seen, mut path_bytes) = (0, 0);
    while let Some(folder) = pending.pop() {
        let name = graph.path(folder).to_owned();
        let path = project.join(&name);
        disk::check(&path, true).map_err(|err| contextual(&name, err))?;
        let dir = fs::read_dir(path).map_err(|err| contextual(&name, err))?;
        let mut children = Vec::new();
        for child in dir {
            let child = child.map_err(|err| contextual(&name, err))?;
            let path = child.path();
            seen += 1;
            path_bytes += path.as_os_str().len();
            if seen > disk::ENTRY_LIMIT || path_bytes > disk::PATH_BUDGET {
                return Err(contextual(&name, "Asset discovery limit reached"));
            }
            let metadata = child.metadata().map_err(|err| contextual(&name, err))?;
            let redirected = me_project::cache_paths::is_reparse_or_symlink(&metadata);
            if !redirected && !me_project::asset_entry_visible(&child) { continue; }
            let key = disk::relative(project, &path).ok_or_else(|| contextual(&name, "Invalid asset path"))?;
            if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("meta")) {
                let original = path.with_extension("");
                if !redirected && metadata.is_file() && original.symlink_metadata().is_err_and(|err| err.kind() == ErrorKind::NotFound)
                    && let Ok(guid) = disk::identity(&original, &key, remaining) {
                    graph.orphan(guid, &key);
                }
            } else {
                let id = graph.insert(key.clone());
                let entry = if redirected {
                    Entry::Blocked("Redirected asset path".into())
                } else if metadata.is_dir() {
                    pending.push(id);
                    Entry::Folder(Vec::new())
                } else if metadata.is_file() {
                    asset(&path, &key, id, &mut graph, remaining)
                } else {
                    Entry::Blocked("Non-regular asset path".into())
                };
                entries.push(entry);
                children.push(id);
            }
            if *remaining == 0 { return Err(contextual(&key, "Scan byte limit reached")); }
        }
        entries[folder] = Entry::Folder(children);
    }
    Ok((graph, entries))
}

fn asset(path: &Path, key: &str, id: usize, graph: &mut Graph, remaining: &mut u64) -> Entry {
    if AssetMeta::sidecar_path(path).symlink_metadata().is_err_and(|err| err.kind() == ErrorKind::NotFound) {
        return Entry::Asset(None);
    }
    match disk::identity(path, key, remaining) {
        Ok(guid) => {
            graph.claim(guid, id);
            Entry::Asset(Some(guid))
        }
        Err(err) => Entry::Blocked(contextual("Sidecar", err)),
    }
}

pub(super) fn collect(project: &Path, roots: &[String], limit: usize) -> Result<Vec<String>, String> {
    let metadata = project.symlink_metadata().map_err(|err| err.to_string())?;
    if me_project::cache_paths::is_reparse_or_symlink(&metadata) { return Err("Redirected project root".into()); }
    let project = project.canonicalize().map_err(|err| err.to_string())?;
    let mut remaining = disk::BYTE_BUDGET;
    let (graph, entries) = discover(&project, &mut remaining)?;
    let mut atlases = atlas::Resolver::new(&project, &graph, &entries);
    let mut pending = Vec::new();
    let mut seen = vec![false; entries.len()];
    let mut enqueue = |id| { if !std::mem::replace(&mut seen[id], true) { pending.push(id); } };
    for root in roots {
        let path = me_project::relative_path(Path::new(root)).map_err(|err| contextual(root, err))?;
        let path = path.to_string_lossy().replace('\\', "/");
        let id = graph.resolve(None, &path).ok_or_else(|| contextual(root, "Selected asset or folder is missing"))?;
        enqueue(id);
    }
    let mut assets = Vec::new();
    while let Some(id) = pending.pop() {
        let name = graph.path(id);
        let path = project.join(name);
        let mut enqueue = |id| { if !std::mem::replace(&mut seen[id], true) { pending.push(id); } };
        match &entries[id] {
            Entry::Folder(children) => {
                disk::check(&path, true).map_err(|err| contextual(name, err))?;
                for &child in children { enqueue(child); }
            }
            Entry::Asset(guid) => {
                if let Some(guid) = guid && graph.resolve(Some(*guid), "") != Some(id) {
                    return Err(contextual(name, format!("Duplicate GUID {guid}")));
                }
                if assets.len() == limit { return Err(format!("Asset transfer exceeds {limit} files")); }
                disk::check(&path, false).map_err(|err| contextual(name, err))?;
                let result = if me_asset::SpriteAtlas::is_asset_path(&path) {
                    atlases.visit(&path, &mut remaining, &mut enqueue)
                } else if guid.is_some() && sprite::supports(&path) {
                    sprite::visit(&path, &mut remaining, |guid, hint, remaining| {
                        let unresolved = || format!("Unresolved Sprite normal map · {}", guid.map_or_else(|| hint.into(), |guid| guid.to_string()));
                        let target = graph.resolve(guid, hint)
                            .filter(|&target| target != id && matches!(entries[target], Entry::Asset(Some(_))))
                            .ok_or_else(unresolved)?;
                        let target_name = graph.path(target);
                        sprite::check_target(&project.join(target_name), remaining).map_err(|err| contextual(target_name, err))?;
                        enqueue(target);
                        Ok(())
                    })
                } else {
                    visit(name, &path, &mut remaining, |label, guid, hint, _| {
                        let guid = guid.filter(|guid| !guid.is_zero());
                        if guid.is_none() && hint.is_empty() { return Ok(()); }
                        let dependency = graph.resolve(guid, hint).filter(|&target| !matches!(entries[target], Entry::Folder(_)))
                            .ok_or_else(|| format!("Unresolved {label} · {}", guid.map_or_else(|| hint.into(), |guid| guid.to_string())))?;
                        enqueue(dependency);
                        Ok(())
                    })
                };
                result.map_err(|err| contextual(name, err))?;
                assets.push(name.to_owned());
            }
            Entry::Blocked(error) => return Err(contextual(name, error)),
        }
    }
    assets.sort_unstable();
    atlases.check_folders(&assets)?;
    Ok(assets)
}

fn visit(name: &str, path: &Path, remaining: &mut u64, mut emit: impl FnMut(&str, Option<AssetGuid>, &str, u32) -> Result<(), String>) -> Result<(), String> {
    if me_asset::is_script_asset(path) { return scripts::visit(name, path, remaining, |hint| emit("Script module", None, hint, 0)); }
    if model::supports(path) {
        return model::visit(name, path, remaining, |label, hint| emit(label, None, hint, 0));
    }
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mmat")) {
        let bytes = disk::read_document(path, remaining)?;
        let material: me_scene_importer::legacy_pbr::Material = serde_json::from_slice(&bytes).map_err(|err| err.to_string())?;
        if material.textures().iter().any(|path| !path.is_empty()) {
            return Err("Legacy .mmat uses pack-relative textures. Assign the maps in a native .mmat.ron with Project texture references before exporting.".into());
        }
        return Ok(());
    }
    let scene = documents::supports(name);
    if !scene && !media::supports(name) { return Ok(()); }
    let bytes = disk::read_document(path, remaining)?;
    let mut issue = Ok(());
    let mut record = |label: &str, guid, hint: &str, slice| {
        if issue.is_ok() { issue = emit(label, guid, hint, slice); }
    };
    if scene { documents::visit(name, &bytes, &mut record)?; }
    else { media::visit(name, &bytes, &mut record)?; }
    issue
}
