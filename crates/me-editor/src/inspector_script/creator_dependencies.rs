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
    first_line: u32,
    #[serde(default)]
    last_line: u32,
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
    output: String,
    bundle_hash: String,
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
            output: output.into(),
            bundle_hash: hash,
            modules,
            rows,
        })
    }

    /// Accept the complete Player log line, the path suffix or :line:byte-column.
    /// Only inspect the small module index while the user types. The query never
    /// supplies a file path to read.
    pub fn player_frame(&self, input: &str) -> Option<(usize, u32, u32)> {
        let input = input.trim();
        let frame = match input.strip_suffix(')') {
            Some(line) => line.rsplit_once('(')?.1,
            None => input,
        };
        let (name, coords) = frame.split_once(':')?;
        if !name.is_empty() && name != self.output && self.output.rsplit('/').next() != Some(name) {
            return None;
        }
        let positive = |n: &str| {
            n.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| n.parse::<u32>().ok())
                .flatten()
                .filter(|n| *n > 0 && *n <= SOURCE_LIMIT as u32)
        };
        let (line, column) = match coords.split_once(':') {
            Some((line, column)) => (positive(line)?, positive(column)?),
            None => (positive(coords)?, 0),
        };
        let mut matches = self
            .modules
            .iter()
            .enumerate()
            .filter(|(_, m)| m.first_line > 0 && (m.first_line..=m.last_line).contains(&line));
        let (module, _) = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        let row = self
            .rows
            .iter()
            .position(|r| r.line == 0 && r.module == module)?;
        Some((row, line, column))
    }

    pub fn resolve_query(
        &self,
        project: &Path,
        id: usize,
        query: &str,
    ) -> Result<SourceLocation, &'static str> {
        let Some((row, line, column)) = self.player_frame(query) else {
            return self.resolve(project, id);
        };
        if project != self.project || row != id {
            return Err(UNAVAILABLE);
        }
        let js = read_bounded(project, &self.output, SOURCE_LIMIT).ok_or(NO_MAP)?;
        if digest(&js) != self.bundle_hash {
            return Err(NO_MAP);
        }
        let js = std::str::from_utf8(&js).map_err(|_| NO_MAP)?;
        let location = me_script::RawJsSourceLoader::creator_source_position(project, js, line, column)
            .ok_or("No TypeScript location at this position. Check that the Player and project use the same build.")?;
        let item = &self.modules[self.rows[id].module];
        if location.script_path != item.source || location.line == 0 {
            return Err(NO_MAP);
        }
        self.verify_source(project, item)?;
        Ok(location)
    }

    fn verify_source(&self, project: &Path, item: &Module) -> Result<(), &'static str> {
        mapped_typescript(project, &item.source).ok_or(UNAVAILABLE)?;
        let data = read_bounded(project, &item.source, SOURCE_LIMIT).ok_or(UNAVAILABLE)?;
        let raw = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&data);
        if digest(raw) != item.source_hash {
            return Err(
                "TypeScript changed. Open the file by name or run Play to refresh the line numbers.",
            );
        }
        Ok(())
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
        if row.line != 0 {
            self.verify_source(project, item)?;
        } else {
            mapped_typescript(project, &item.source).ok_or(UNAVAILABLE)?;
        }
        Ok(SourceLocation {
            script_path: item.source.clone(),
            line: row.line.max(1),
            col: 1,
        })
    }
}
