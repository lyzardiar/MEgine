//! On-demand navigation for a single generated component. No project scan and
//! no evaluation of user code. Keep only the small symbol list while searching.
use super::{HEADER, mapped_typescript, plain, safe_relative, single_link};
use me_project::creator_scripts::SOURCE_DIR;
use me_script::SourceLocation;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    io::Read,
    path::{Path, PathBuf},
};

const NO_MAP: &str = "No matching TypeScript index. Run Play or Build to compile this project.";
const UNAVAILABLE: &str = "TypeScript file is missing or no longer inside this project.";
const SOURCE_LIMIT: u64 = 4 * 1024 * 1024;
const MAP_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Deserialize)]
struct Manifest {
    version: u32,
    sha256: String,
    modules: Vec<Module>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Module {
    source: String,
    #[serde(default)]
    partial: bool,
    #[serde(default)]
    source_hash: String,
    #[serde(default)]
    symbols: Vec<Symbol>,
}

#[derive(Deserialize)]
struct Symbol {
    name: String,
    line: u32,
}

pub(crate) struct Index {
    project: PathBuf,
    modules: Vec<Module>,
    pub rows: Vec<Entry>,
}

pub(crate) struct Entry {
    module: usize,
    line: u32,
    pub name: String,
    pub detail: String,
    search: String,
}

impl Entry {
    pub fn matches(&self, lower_query: &str) -> bool {
        if lower_query.is_empty() {
            self.line == 0
        } else {
            self.search.contains(lower_query)
        }
    }
}

fn read_bounded(root: &Path, relative: &str, limit: u64) -> Option<Vec<u8>> {
    let (path, meta) = plain(root, relative).ok()?;
    if meta.len() > limit {
        return None;
    }
    let file = me_project::open_plain_file(&path, false, false).ok()?;
    if !single_link(&file) {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

impl Index {
    pub fn load(project: &Path, output: &str) -> Result<Self, &'static str> {
        if !project.is_absolute()
            || !output
                .strip_prefix("assets/")
                .is_some_and(super::output_name)
        {
            return Err(NO_MAP);
        }
        let js = read_bounded(project, output, SOURCE_LIMIT).ok_or(NO_MAP)?;
        if !js.starts_with(HEADER) {
            return Err(NO_MAP);
        }
        let hash = digest(&js);
        let map = format!("Library/CreatorSourceMaps/{hash}.json");
        let data = read_bounded(project, &map, MAP_LIMIT).ok_or(NO_MAP)?;
        let parsed: Manifest = serde_json::from_slice(&data).map_err(|_| NO_MAP)?;
        if parsed.version != 1
            || parsed.sha256 != hash
            || !(1..=1024).contains(&parsed.modules.len())
        {
            return Err(NO_MAP);
        }
        let mut modules = parsed.modules;
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        let mut count = 0;
        for (module, item) in modules.iter().enumerate() {
            let Some((SOURCE_DIR, relative)) = item.source.split_once('/') else {
                return Err(NO_MAP);
            };
            if !safe_relative(&item.source)
                || relative.len() > 4096
                || !relative.ends_with(".ts")
                || relative.to_ascii_lowercase().ends_with(".d.ts")
                || relative.contains(['*', '?', '"', '<', '>', '|'])
                || !seen.insert(super::key(relative))
            {
                return Err(NO_MAP);
            }
            count += item.symbols.len();
            if count > 8192 || item.symbols.len() > 512 {
                return Err(NO_MAP);
            }
            let (folder, filename) = relative.rsplit_once('/').unwrap_or(("", relative));
            let parent = folder.rsplit('/').next().unwrap_or_default();
            let mode = if item.partial { "Partial · " } else { "" };
            rows.push(Entry {
                module,
                line: 0,
                name: filename.into(),
                detail: format!("{mode}{parent}"),
                search: relative.to_lowercase(),
            });
            for symbol in &item.symbols {
                if symbol.line == 0
                    || symbol.line > SOURCE_LIMIT as u32
                    || symbol.name.is_empty()
                    || symbol.name.len() > 720
                    || symbol.name.chars().any(char::is_control)
                    || item.source_hash.len() != 64
                    || !item.source_hash.bytes().all(|c| c.is_ascii_hexdigit())
                {
                    return Err(NO_MAP);
                }
                rows.push(Entry {
                    module,
                    line: symbol.line,
                    name: symbol.name.clone(),
                    search: symbol.name.to_lowercase(),
                    detail: format!("{mode}{filename}:{}", symbol.line),
                });
            }
        }
        for item in &mut modules {
            item.symbols = Vec::new();
        }
        rows.sort_by_cached_key(|r| (r.line != 0, r.name.to_lowercase()));
        Ok(Self {
            project: project.into(),
            modules,
            rows,
        })
    }

    /// Validate at selection time, including when a source has been replaced
    /// while the menu was open. A changed file remains editable from its file
    /// row, but the previous compiler's line numbers are no longer trustworthy.
    pub fn resolve(&self, project: &Path, id: usize) -> Result<SourceLocation, &'static str> {
        if self.project != project {
            return Err(UNAVAILABLE);
        }
        let row = self.rows.get(id).ok_or(UNAVAILABLE)?;
        let item = &self.modules[row.module];
        mapped_typescript(project, &item.source).ok_or(UNAVAILABLE)?;
        if row.line != 0 {
            let data = read_bounded(project, &item.source, SOURCE_LIMIT).ok_or(UNAVAILABLE)?;
            let raw = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&data);
            if digest(raw) != item.source_hash {
                return Err(
                    "TypeScript changed. Open the file by name or run Play to refresh the line numbers.",
                );
            }
        }
        Ok(SourceLocation {
            script_path: item.source.clone(),
            line: row.line.max(1),
            col: 1,
        })
    }
}
