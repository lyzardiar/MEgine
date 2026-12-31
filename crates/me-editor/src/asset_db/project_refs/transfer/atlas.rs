//! Resolve authored Atlas membership using only the discovered package asset tree.
use super::{Entry, Graph, contextual, disk, sprite};
use me_asset::{SpriteAtlas, SpriteAtlasEntry, SpriteMode};
use std::{collections::BTreeSet, path::Path};

pub(super) struct Resolver<'a> {
    project: &'a Path,
    graph: &'a Graph,
    entries: &'a [Entry],
    expanded: Vec<bool>,
    required: BTreeSet<usize>,
}

impl<'a> Resolver<'a> {
    pub(super) fn new(project: &'a Path, graph: &'a Graph, entries: &'a [Entry]) -> Self {
        Self { project, graph, entries, expanded: vec![false; entries.len()], required: BTreeSet::new() }
    }

    pub(super) fn visit(&mut self, path: &Path, remaining: &mut u64, enqueue: &mut impl FnMut(usize)) -> Result<(), String> {
        let bytes = disk::read_document(path, remaining)?;
        let text = std::str::from_utf8(&bytes).map_err(|err| err.to_string())?.trim_start_matches('\u{feff}');
        let atlas: SpriteAtlas = ron::from_str(text).map_err(|err| err.to_string())?;
        if atlas.schema_version != SpriteAtlas::default().schema_version {
            return Err(format!("Unsupported Sprite Atlas schema {}", atlas.schema_version));
        }
        if !matches!(atlas.max_page_size, 2048 | 4096) || !SpriteAtlas::is_valid_padding(atlas.padding_px) {
            return Err("Invalid Sprite Atlas page size or padding".into());
        }
        for entry in atlas.entries {
            match entry {
                SpriteAtlasEntry::Folder { path } => self.folder(&path, remaining, enqueue)?,
                SpriteAtlasEntry::Sprite { guid, path, slice_id } => {
                    if guid.is_zero() { return Err(contextual(&path, "Atlas Sprite GUID must be nonzero")); }
                    if !path.is_empty() { relative(&path)?; }
                    let id = self.graph.resolve(Some(guid), "").ok_or_else(|| format!("Unresolved Atlas Sprite GUID {guid}"))?;
                    let member = self.graph.path(id);
                    let settings = sprite::settings(&self.project.join(member), guid, remaining).map_err(|err| contextual(member, err))?
                        .ok_or_else(|| contextual(member, "Atlas member is not a Sprite texture"))?;
                    if slice_id != 0 && !settings.slices.iter().any(|slice| slice.id == slice_id) {
                        return Err(contextual(member, format!("Atlas Sprite slice #{slice_id} is missing")));
                    }
                    enqueue(id);
                }
            }
        }
        Ok(())
    }

    fn folder(&mut self, path: &str, remaining: &mut u64, enqueue: &mut impl FnMut(usize)) -> Result<(), String> {
        let name = relative(path)?;
        let folder = self.graph.resolve(None, &name).filter(|&id| matches!(self.entries[id], Entry::Folder(_)))
            .ok_or_else(|| contextual(path, "Atlas folder is missing or is not a regular asset directory"))?;
        self.required.insert(folder);
        let mut pending = vec![folder];
        while let Some(id) = pending.pop() {
            if std::mem::replace(&mut self.expanded[id], true) { continue; }
            let name = self.graph.path(id);
            let path = self.project.join(name);
            match &self.entries[id] {
                Entry::Folder(children) => {
                    disk::check(&path, true).map_err(|err| contextual(name, err))?;
                    pending.extend(children.iter().copied());
                }
                Entry::Asset(Some(guid)) => {
                    let Some(settings) = sprite::settings(&path, *guid, remaining).map_err(|err| contextual(name, err))? else { continue };
                    if settings.mode == SpriteMode::Multiple && settings.slices.is_empty() {
                        return Err(contextual(name, "Multiple Sprite requires at least one slice"));
                    }
                    enqueue(id);
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn check_folders(&self, sorted_assets: &[String]) -> Result<(), String> {
        for &id in &self.required {
            let folder = self.graph.path(id);
            let prefix = format!("{folder}/");
            let first = sorted_assets.partition_point(|path| path < &prefix);
            if !sorted_assets.get(first).is_some_and(|path| path.starts_with(&prefix)) {
                return Err(contextual(folder, "The package cannot carry this Atlas folder without an exported file inside it"));
            }
        }
        Ok(())
    }
}

fn relative(path: &str) -> Result<String, String> {
    let name = me_project::relative_path(Path::new(path)).map_err(|err| contextual(path, err))?;
    let name = name.to_string_lossy().replace('\\', "/");
    if (name != "assets" && !name.starts_with("assets/")) || name.split('/').any(|part| part.starts_with('.')) {
        return Err(contextual(path, "Expected a visible Atlas path under assets"));
    }
    Ok(name)
}
