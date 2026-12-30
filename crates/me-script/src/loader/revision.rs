//! Editor Play source capture. The snapshot loader never reads the project or writes the TS cache.

mod graph;
#[cfg(test)]
mod tests;

pub use graph::{ScriptDependencyEdge, ScriptDependencyGraph, ScriptReloadGroup};

use super::{LoadedScriptModule, MAX_SOURCE_BYTES, ModuleSources, ProjectModuleLoader, ProjectResolver, ScriptSourceLoader, WRAPPER_PREFIX, cache::compile_source, check_extension, invalid, missing, project_relative, validate_project_path};
use crate::{ScriptError, ScriptFault, ScriptFaultKind, SourceLocation, diagnostics::js_fault};
use me_asset::{AssetMeta, ScriptAssetIndex};
use me_base::AssetGuid;
use rquickjs::{Context, Module, Runtime};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{self, Read}, path::{Path, PathBuf}, rc::Rc, sync::{Arc, Mutex}, thread, time::Duration};

const STABILITY_INTERVAL: Duration = Duration::from_millis(50);
const READ_RETRIES: usize = 6;

/// Stable entry identity. Slots sharing an identity (or a canonical module) belong to one group.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ScriptReloadEntry {
    Guid(AssetGuid),
    Path(String),
}

impl ScriptReloadEntry {
    pub fn new(guid: Option<AssetGuid>, path: &str) -> Self { guid.map_or_else(|| Self::Path(path.replace('\\', "/")), Self::Guid) }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum FileRead {
    Bytes { canonical: String, bytes: Arc<[u8]> },
    Missing,
    Unreadable(ScriptFault),
    Rejected(ScriptFault),
}

impl FileRead {
    fn bytes(&self, path: &str) -> Result<(&str, &str), ScriptFault> {
        match self {
            Self::Bytes { canonical, bytes } => {
                let text = std::str::from_utf8(bytes).map_err(|error| missing(path, format!("script is not UTF-8: {error}")))?;
                Ok((canonical, text))
            }
            Self::Missing => Err(missing(path, "script file is missing")),
            Self::Unreadable(fault) | Self::Rejected(fault) => Err(fault.clone()),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct RevisionInputs {
    identities: BTreeMap<AssetGuid, Result<String, ScriptFault>>,
    files: BTreeMap<String, FileRead>,
}

impl RevisionInputs {
    fn needs_retry(&self) -> bool {
        self.identities.values().any(Result::is_err) || self.files.iter().any(|(path, read)| {
            matches!(read, FileRead::Unreadable(_)) || matches!(read, FileRead::Missing) && me_asset::is_script_asset(Path::new(path))
        })
    }

    fn entry_path(&self, entry: &ScriptReloadEntry) -> Result<String, ScriptFault> {
        match entry {
            ScriptReloadEntry::Guid(guid) => self.identities.get(guid).cloned()
                .unwrap_or_else(|| Err(missing(&guid.to_string(), "script GUID is outside the frozen revision"))),
            ScriptReloadEntry::Path(path) => validate_project_path(path),
        }
    }

    fn source_fault(&self, path: &str) -> Option<ScriptFault> {
        if let Some(fault) = self.files.get(path).and_then(|read| read.bytes(path).err()) { return Some(fault); }
        let sidecar = AssetMeta::sidecar_path(Path::new(path));
        match self.files.get(sidecar.to_str()?) {
            Some(FileRead::Unreadable(fault) | FileRead::Rejected(fault)) => Some(fault.clone()),
            _ => None,
        }
    }
}

/// Immutable source, GUID lookups and dependency discovery results for one Editor Play revision.
#[derive(Debug)]
pub struct ScriptSourceSnapshot {
    root: PathBuf,
    components: BTreeSet<ScriptReloadEntry>,
    global: Option<ScriptReloadEntry>,
    inputs: RevisionInputs,
    graph: ScriptDependencyGraph,
    active: ScriptDependencyGraph,
    faults: BTreeMap<ScriptReloadEntry, ScriptFault>,
    modules: BTreeMap<String, Arc<LoadedScriptModule>>,
    creator_maps: BTreeMap<String, Arc<super::creator_map::CreatorMap>>,
    dynamic_faults: BTreeMap<String, ScriptFault>,
}

impl ScriptSourceSnapshot {
    /// Discover imports without evaluating scripts. Run capture on a worker, since a stable
    /// revision requires two matching reads at least 50 ms apart.
    pub fn capture(root: &Path, components: &[ScriptReloadEntry], global: Option<&str>, active: &ScriptDependencyGraph) -> Result<Self, ScriptError> {
        let root = root.canonicalize().map_err(|error| missing(&root.to_string_lossy(), error.to_string()))?;
        if !root.is_dir() { return Err(invalid(&root.to_string_lossy(), "project root is not a directory").into()); }
        let components = components.iter().cloned().collect();
        let global = global.map(|path| ScriptReloadEntry::new(None, path));
        Self::discover(&root, &components, global.as_ref(), active)?.confirm(Self::reread)
    }

    fn confirm(mut self, mut read: impl FnMut(&Self) -> RevisionInputs) -> Result<Self, ScriptError> {
        for attempt in 1..=READ_RETRIES {
            thread::sleep(STABILITY_INTERVAL);
            let checked = read(&self);
            if checked == self.inputs {
                if !checked.needs_retry() || attempt == READ_RETRIES { return Ok(self); }
            } else {
                if attempt == READ_RETRIES { break; }
                self = Self::discover_with_inputs(&self.root, &self.components, self.global.as_ref(), &self.active, checked)?;
            }
        }
        Err(missing(&self.root.to_string_lossy(), format!("script revision did not stabilize after {READ_RETRIES} retries")).into())
    }

    pub fn dependency_graph(&self) -> &ScriptDependencyGraph { &self.graph }

    pub(super) fn initial_typescript(&self) -> impl Iterator<Item = &Arc<LoadedScriptModule>> {
        self.modules.values().filter(|module| module.source_map_v3.is_some() && !self.dynamic_faults.contains_key(&module.module_specifier))
    }

    pub fn entry_fault(&self, entry: &ScriptReloadEntry) -> Option<&ScriptFault> { self.faults.get(entry) }

    /// Recheck at the publication boundary, then publish before any further work is scheduled.
    /// Changes to either the live resolver graph or captured inputs invalidate the candidate.
    pub fn is_current(&self, live: &ScriptDependencyGraph) -> bool { &self.active == live && self.reread() == self.inputs }

    pub(crate) fn refresh(&self, components: &[ScriptReloadEntry], global: Option<&str>, active: &ScriptDependencyGraph, retry: bool) -> Result<Option<Self>, ScriptError> {
        if !self.components.iter().eq(components.iter().collect::<BTreeSet<_>>())
            || self.global != global.map(|path| ScriptReloadEntry::new(None, path)) || &self.active != active
        {
            return Self::capture(&self.root, components, global, active).map(Some);
        }
        let checked = self.reread();
        if !retry && checked == self.inputs { return Ok(None); }
        Self::discover_with_inputs(&self.root, &self.components, self.global.as_ref(), active, checked)?.confirm(Self::reread).map(Some)
    }

    pub(crate) fn same_content(&self, other: &Self) -> bool {
        self.components == other.components && self.global == other.global && self.graph == other.graph
            && self.inputs.identities == other.inputs.identities
            && self.inputs.files.iter().all(|(path, read)| other.inputs.files.get(path).is_none_or(|other| read == other))
    }

    fn discover(root: &Path, components: &BTreeSet<ScriptReloadEntry>, global: Option<&ScriptReloadEntry>, active: &ScriptDependencyGraph) -> Result<Self, ScriptError> {
        let identities = read_identities(root, components.iter().filter_map(|entry| match entry {
            ScriptReloadEntry::Guid(guid) => Some(*guid), ScriptReloadEntry::Path(_) => None,
        }));
        Self::discover_with_inputs(root, components, global, active, RevisionInputs { identities, files: BTreeMap::new() })
    }

    fn discover_with_inputs(root: &Path, components: &BTreeSet<ScriptReloadEntry>, global: Option<&ScriptReloadEntry>, active: &ScriptDependencyGraph, inputs: RevisionInputs) -> Result<Self, ScriptError> {
        let reader = Arc::new(CaptureReader { root: root.into(), reads: Mutex::new(CaptureReads { inputs, touched: BTreeSet::new(), compile_fault: None }) });
        for edge in active.edges() {
            for path in [&edge.importer, &edge.requested, edge.target()] { reader.read_source(path); }
        }
        let graph = Rc::default();
        let sources = ModuleSources::default();
        let mut faults = BTreeMap::new();
        for entry in components.iter().chain(global) {
            let path = match reader.reads.lock().unwrap().inputs.entry_path(entry) {
                Ok(path) => path,
                Err(fault) => { faults.insert(entry.clone(), fault); continue; }
            };
            let result = probe_entry(reader.clone(), &path, &sources, &graph);
            let compile_fault = reader.reads.lock().unwrap().compile_fault.take();
            if let Err(error) = result {
                let fault = compile_fault.unwrap_or_else(|| match error {
                    ScriptError::Fault(fault) => fault,
                    error => ScriptFault::new(ScriptFaultKind::ModuleEval, &path, error.to_string()),
                });
                faults.insert(entry.clone(), fault);
            }
        }
        let graph = graph.take();
        let modules: BTreeMap<_, _> = sources.take().into_iter().map(|(path, source)| (path, Arc::new(Rc::unwrap_or_clone(source)))).collect();
        let reader = Arc::into_inner(reader).expect("QuickJS probe released its source reader");
        let CaptureReads { mut inputs, touched, .. } = reader.reads.into_inner().unwrap();
        inputs.files.retain(|path, _| touched.contains(path));
        let dynamic_faults: BTreeMap<_, _> = modules.iter().filter_map(|(path, source)| reject_dynamic_import(source).err().map(|fault| (path.clone(), fault))).collect();
        for entry in components {
            let Ok(path) = inputs.entry_path(entry) else { continue };
            let Some(module) = canonical_source(&inputs, &path) else { continue };
            let reachable = graph.reachable(module);
            if let Some(fault) = inputs.source_fault(&path).or_else(|| reachable.iter().find_map(|path| inputs.source_fault(path))) {
                faults.insert(entry.clone(), fault);
            } else if let Some(fault) = reachable.iter().find_map(|path| dynamic_faults.get(*path)) {
                faults.entry(entry.clone()).or_insert_with(|| fault.clone());
            }
        }
        let creator_maps = modules.iter().filter(|(_, module)| module.is_creator_bundle()).filter_map(|(path, _)| {
            let (_, bytes) = inputs.files.get(path)?.bytes(path).ok()?;
            Some((path.clone(), super::creator_map::CreatorMap::load(root, bytes, None)?))
        }).collect();
        Ok(Self { root: root.into(), components: components.clone(), global: global.cloned(), inputs, graph, active: active.clone(), faults, modules, creator_maps, dynamic_faults })
    }

    fn reread(&self) -> RevisionInputs {
        let identities = read_identities(&self.root, self.inputs.identities.keys().copied());
        let mut files = BTreeMap::new();
        for path in self.inputs.files.keys() {
            files.insert(path.clone(), read_file(&self.root, path));
        }
        RevisionInputs { identities, files }
    }
}

impl ScriptSourceLoader for ScriptSourceSnapshot {
    fn load(&self, guid: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        let entry = ScriptReloadEntry::new(guid, path);
        let path = self.inputs.entry_path(&entry)?;
        check_extension(Path::new(&path), &path)?;
        let read = self.inputs.files.get(&path).ok_or_else(|| missing(&path, "script is outside the frozen revision"))?;
        let (module, contents) = read.bytes(&path)?;
        if let Some(fault) = self.dynamic_faults.get(module) { return Err(fault.clone().into()); }
        if let Some(source) = self.modules.get(module) { return Ok((**source).clone()); }
        let source = compile_source(module, contents, None, false)?.0;
        reject_dynamic_import(&source)?;
        Ok(source)
    }

    fn permits_import(&self, importer: &str, requested: &str) -> bool { self.graph.has_request(importer, requested) }

    fn preflight(&self, guid: Option<AssetGuid>, path: &str) -> Result<(), ScriptError> {
        if let Some(fault) = self.entry_fault(&ScriptReloadEntry::new(guid, path)) { return Err(fault.clone().into()); }
        self.load(guid, path).map(|_| ())
    }

    fn map_frame(&self, module: &str, line: u32, col: u32) -> SourceLocation {
        if let Some(location) = self.creator_maps.get(module).and_then(|map| map.location(line, col)) { return location; }
        self.modules.get(module).map_or_else(|| super::map_location(module, line, col, None), |source| source.map_quickjs_location(line, col))
    }
}

fn read_identities(root: &Path, guids: impl IntoIterator<Item = AssetGuid>) -> BTreeMap<AssetGuid, Result<String, ScriptFault>> {
    let mut guids = guids.into_iter().peekable();
    if guids.peek().is_none() { return BTreeMap::new(); }
    let index = ScriptAssetIndex::scan(root);
    guids.map(|guid| {
        let path = match &index {
            Ok(index) => index.path_of(guid).map(str::to_owned).ok_or_else(|| missing(&guid.to_string(), "script GUID is missing, invalid or shared by multiple assets")),
            Err(error) => Err(missing(&guid.to_string(), format!("cannot index project scripts: {error}"))),
        };
        (guid, path)
    }).collect()
}

fn read_file(root: &Path, path: &str) -> FileRead {
    let io_fault = |error: io::Error| {
        if error.kind() == io::ErrorKind::NotFound { FileRead::Missing }
        else { FileRead::Unreadable(missing(path, format!("cannot read script revision: {error}"))) }
    };
    let absolute = match root.join(path).canonicalize() {
        Ok(absolute) => absolute,
        Err(error) => return io_fault(error),
    };
    let Some(canonical) = project_relative(root, &absolute) else { return FileRead::Rejected(invalid(path, "script revision path resolves outside the project")); };
    if let Err(fault) = validate_project_path(&canonical) { return FileRead::Rejected(fault); }
    if me_asset::is_script_asset(Path::new(path)) {
        if let Err(fault) = check_extension(&absolute, &canonical) { return FileRead::Rejected(fault); }
    }
    let mut bytes = Vec::new();
    let read = fs::File::open(&absolute).and_then(|file| {
        if !file.metadata()?.is_file() { return Err(io::Error::other("expected a regular file")); }
        file.take(MAX_SOURCE_BYTES + 1).read_to_end(&mut bytes)
    });
    match read {
        Ok(_) if bytes.len() as u64 <= MAX_SOURCE_BYTES => FileRead::Bytes { canonical, bytes: bytes.into() },
        Ok(_) => FileRead::Rejected(ScriptFault::new(ScriptFaultKind::OutOfMemory, path, "script revision file exceeds 16 MiB")),
        Err(error) => io_fault(error),
    }
}

fn canonical_source<'a>(inputs: &'a RevisionInputs, path: &str) -> Option<&'a str> {
    match inputs.files.get(path)? {
        FileRead::Bytes { canonical, .. } => Some(canonical),
        _ => None,
    }
}

struct CaptureReader {
    root: PathBuf,
    reads: Mutex<CaptureReads>,
}

struct CaptureReads {
    inputs: RevisionInputs,
    touched: BTreeSet<String>,
    // QuickJS converts resolver errors to text. Keep the original fault for this entry probe.
    compile_fault: Option<ScriptFault>,
}

impl CaptureReader {
    fn read_source(&self, path: &str) -> FileRead {
        let Ok(path) = validate_project_path(path) else { return FileRead::Rejected(invalid(path, "invalid dependency path")); };
        if let Err(fault) = check_extension(Path::new(&path), &path) { return FileRead::Rejected(fault); }
        let mut reads = self.reads.lock().unwrap();
        let CaptureReads { inputs, touched, .. } = &mut *reads;
        touched.insert(path.clone());
        let source = inputs.files.entry(path.clone()).or_insert_with(|| read_file(&self.root, &path)).clone();
        let sidecar = AssetMeta::sidecar_path(Path::new(&path)).to_string_lossy().into_owned();
        touched.insert(sidecar.clone());
        inputs.files.entry(sidecar.clone()).or_insert_with(|| read_file(&self.root, &sidecar));
        if let FileRead::Bytes { canonical, .. } = &source {
            touched.insert(canonical.clone());
            inputs.files.entry(canonical.clone()).or_insert_with(|| source.clone());
            let sidecar = AssetMeta::sidecar_path(Path::new(canonical)).to_string_lossy().into_owned();
            touched.insert(sidecar.clone());
            inputs.files.entry(sidecar.clone()).or_insert_with(|| read_file(&self.root, &sidecar));
        }
        source
    }
}

impl ScriptSourceLoader for CaptureReader {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        let read = self.read_source(path);
        let (module, contents) = read.bytes(path)?;
        compile_source(module, contents, None, false).map(|(source, _)| source).inspect_err(|error| {
            if let ScriptError::Fault(fault) = error { self.reads.lock().unwrap().compile_fault.get_or_insert_with(|| fault.clone()); }
        })
    }
}

fn probe_entry(reader: Arc<CaptureReader>, path: &str, sources: &ModuleSources, graph: &Rc<std::cell::RefCell<ScriptDependencyGraph>>) -> Result<(), ScriptError> {
    let source = reader.load(None, path)?;
    let module = source.module_specifier.clone();
    let runtime = Runtime::new().map_err(|error| ScriptError::Js(error.to_string()))?;
    runtime.set_memory_limit(16 * 1024 * 1024);
    sources.borrow_mut().entry(module.clone()).or_insert_with(|| Rc::new(source));
    let resolver = ProjectResolver { loader: reader, sources: sources.clone(), imported: Rc::default(), graph: graph.clone() };
    runtime.set_loader(resolver, ProjectModuleLoader(sources.clone()));
    let context = Context::full(&runtime).map_err(|error| ScriptError::Js(error.to_string()))?;
    context.with(|ctx| {
        let wrapper = format!("import {module:?};");
        Module::declare(ctx.clone(), format!("{WRAPPER_PREFIX}{module}"), wrapper).map(|_| ()).map_err(|error| {
            let mut fault = js_fault(&ctx, error, &module, ScriptFaultKind::SyntaxError);
            if fault.kind == ScriptFaultKind::SyntaxError && let Some(location) = &fault.location { fault.script_path.clone_from(&location.script_path); }
            fault.into()
        })
    })
}

fn reject_dynamic_import(source: &LoadedScriptModule) -> Result<(), ScriptFault> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_javascript::LANGUAGE.into()).expect("bundled JavaScript grammar");
    if let Some(tree) = parser.parse(&source.executable_js, None) {
        let mut cursor = tree.walk();
        loop {
            let node = cursor.node();
            if node.kind() == "call_expression" && node.child_by_field_name("function").is_some_and(|function| function.kind() == "import") {
                return Err(ScriptFault::new(ScriptFaultKind::ModuleEval, &source.module_specifier, "dynamic import prevents closing the hot reload dependency graph"));
            }
            if cursor.goto_first_child() { continue; }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() { return Ok(()); }
            }
        }
    }
    Err(ScriptFault::new(ScriptFaultKind::ModuleEval, &source.module_specifier, "could not inspect the hot reload dependency graph"))
}
