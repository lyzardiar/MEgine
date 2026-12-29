mod cache;
mod creator_map;
pub mod revision;
mod vfs;

pub use cache::CachedTsTranspileLoader;
pub use vfs::VfsScriptSourceLoader;
use revision::ScriptDependencyGraph;
use crate::{ScriptError, ScriptFault, ScriptFaultKind, SourceLocation, StackFrameMapper, sourcemap::{SourceMapError, SourceMapV3}, ts_strip::StripError};
use me_asset::{ScriptAssetIndex, is_script_asset};
use me_base::AssetGuid;
use rquickjs::{Ctx, Error, Module, loader::{ImportAttributes, Loader, Resolver}, module::Declared};
use std::{cell::{Cell, RefCell}, collections::HashMap, fs, io::{self, Read}, path::{Path, PathBuf}, rc::Rc, sync::Arc};

#[derive(Clone, Debug)]
pub struct LoadedScriptModule {
    pub module_specifier: String,
    pub executable_js: String,
    pub source_map_v3: Option<String>,
    pub content_blake3: [u8; 32],
}

impl LoadedScriptModule {
    pub(crate) fn is_creator_bundle(&self) -> bool { creator_map::generated(&self.executable_js) }
    pub fn source_map(&self) -> Result<Option<SourceMapV3>, SourceMapError> {
        self.source_map_v3.as_deref().map(SourceMapV3::from_json).transpose()
    }

    /// Use a 1-based UTF-16 generated JS position after undoing debug instrumentation.
    pub fn map_location(&self, line: u32, col: u32) -> SourceLocation {
        map_location(&self.module_specifier, line, col, self.source_map().ok().flatten().as_ref())
    }

    /// Map a native QuickJS column, which uses UTF-8 byte offsets.
    pub fn map_quickjs_location(&self, line: u32, byte_col: u32) -> SourceLocation {
        if !is_ts(Path::new(&self.module_specifier)) { return self.map_location(line, byte_col); }
        self.map_location(line, quickjs_utf16_column(&self.executable_js, line, byte_col))
    }

    /// Types and other erased spans have no generated executable position.
    pub fn generated_position(&self, line: u32, col: u32) -> Option<(u32, u32)> {
        match self.source_map() {
            Ok(Some(map)) => map.generated_position(line, col),
            Ok(None) if !is_ts(Path::new(&self.module_specifier)) => Some((line, col)),
            _ => None,
        }
    }
}

pub trait ScriptSourceLoader: Send + Sync {
    fn load(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<LoadedScriptModule, ScriptError>;

    /// Frozen loaders can require that an import was discovered before evaluation.
    fn permits_import(&self, _importer: &str, _requested: &str) -> bool { true }

    fn preflight(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<(), ScriptError> {
        self.load(guid, rel_path).map(|_| ())
    }

    /// Map a native QuickJS frame using 1-based UTF-8 byte columns (zero if unknown).
    fn map_frame(&self, module: &str, line: u32, col: u32) -> SourceLocation {
        map_location(module, line, col, None)
    }
}

impl StackFrameMapper for Arc<dyn ScriptSourceLoader> {
    fn map_location(&self, module: &str, line: u32, col: u32) -> SourceLocation {
        self.map_frame(module, line, col)
    }

    fn map_module_location(&self, module: &LoadedScriptModule, line: u32, col: u32) -> SourceLocation {
        module.map_location(line, col)
    }
}

pub struct RawJsSourceLoader {
    root: PathBuf,
    indexed: std::sync::OnceLock<Result<ScriptAssetIndex, String>>,
    event_methods: std::sync::Mutex<event_methods::Cache>,
    creator_maps: std::sync::RwLock<HashMap<String, Arc<creator_map::CreatorMap>>>,
}

#[path = "loader/event_methods.rs"]
mod event_methods;

impl RawJsSourceLoader {
    /// Resolve a packaged QuickJS position against the matching developer bundle.
    /// The caller supplies the exact script text. Never evaluate JS or scan the
    /// project just to navigate a log entry. QuickJS columns are one-based bytes.
    pub fn creator_source_position(project: &Path, js: &str, line: u32, col: u32) -> Option<SourceLocation> {
        if line == 0 || !creator_map::generated(js) { return None; }
        let root = project.canonicalize().ok()?;
        creator_map::CreatorMap::load(&root, js, None)?.location(line, col)
    }

    pub fn new(project_root: &Path) -> Result<Self, ScriptError> {
        let root = project_root.canonicalize().map_err(|error| io_fault(&project_root.to_string_lossy(), error))?;
        if !root.is_dir() {
            return Err(missing(&project_root.to_string_lossy(), "project root is not a directory").into());
        }
        Ok(Self { root, indexed: std::sync::OnceLock::new(), event_methods: Default::default(), creator_maps: Default::default() })
    }

    /// Check a saved TypeScript source without emitting a cached artifact.
    pub fn check_typescript_syntax(&self, rel_path: &str) -> Result<(), ScriptError> {
        let (path, module) = self.resolve(None, rel_path)?;
        let contents = read_source(&path, &module)?;
        cache::compile_source(&module, &contents, None, false).map(|_| ())
    }

    fn script_index(&self, hint: &str) -> Result<&ScriptAssetIndex, ScriptError> {
        let entry = self.indexed.get_or_init(|| {
            ScriptAssetIndex::scan(&self.root).map_err(|error| format!("cannot index project scripts: {error}"))
        });
        entry.as_ref().map_err(|message| missing(hint, message.clone()).into())
    }

    fn resolve(&self, guid: Option<AssetGuid>, hint: &str) -> Result<(PathBuf, String), ScriptError> {
        let relative = match guid {
            Some(guid) => self.script_index(hint)?.path_of(guid)
                .ok_or_else(|| missing(hint, format!("script GUID {guid} is missing, invalid or shared by multiple assets")))?,
            None => hint,
        };
        let relative = validate_project_path(relative)?;
        let logical = self.root.join(&relative);
        check_extension(&logical, &relative)?;
        let resolved = logical.canonicalize().map_err(|error| io_fault(&relative, error))?;
        let canonical = project_relative(&self.root, &resolved)
            .ok_or_else(|| invalid(&relative, "script resolves outside the project"))?;
        let canonical = validate_project_path(&canonical)?;
        check_extension(&resolved, &canonical)?;
        if !resolved.is_file() { return Err(missing(&relative, "script is not a file").into()); }
        Ok((resolved, canonical))
    }

    fn remember_creator_map(&self, module: &str, contents: &str) {
        let previous = self.creator_maps.read().unwrap().get(module).cloned();
        let map = creator_map::CreatorMap::load(&self.root, contents, previous.as_ref());
        let mut maps = self.creator_maps.write().unwrap();
        if let Some(map) = map { maps.insert(module.into(), map); } else { maps.remove(module); }
    }
}

impl ScriptSourceLoader for RawJsSourceLoader {
    fn load(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<LoadedScriptModule, ScriptError> {
        let (path, module_specifier) = self.resolve(guid, rel_path)?;
        if is_ts(&path) {
            return Err(ScriptFault::new(ScriptFaultKind::TypeScriptTranspilerUnavailable, &module_specifier, "TypeScript transpiler unavailable").into());
        }
        let contents = read_source(&path, &module_specifier)?;
        self.remember_creator_map(&module_specifier, &contents);
        let content_blake3 = *blake3::hash(contents.as_bytes()).as_bytes();
        let executable_js = contents.trim_start_matches('\u{feff}').to_owned();
        Ok(LoadedScriptModule { module_specifier, executable_js, source_map_v3: None, content_blake3 })
    }

    fn map_frame(&self, module: &str, line: u32, col: u32) -> SourceLocation {
        self.creator_maps.read().unwrap().get(module).and_then(|map| map.location(line, col))
            .unwrap_or_else(|| map_location(module, line, col, None))
    }

    fn preflight(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<(), ScriptError> {
        let (path, relative) = self.resolve(guid, rel_path)?;
        fs::File::open(path).map_err(|error| io_fault(&relative, error))?;
        Ok(())
    }
}

pub(crate) fn validate_project_path(path: &str) -> Result<String, ScriptFault> {
    let normalized = path.replace('\\', "/");
    if normalized.contains(':') || normalized.chars().any(char::is_control)
        || normalized.split('/').any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(invalid(path, "expected a safe project-relative path"));
    }
    Ok(normalized)
}

fn check_extension(path: &Path, relative: &str) -> Result<(), ScriptFault> {
    if is_script_asset(path) { return Ok(()); }
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("tsx")) {
        return Err(cache::ts_fault(relative, StripError { line: 1, col: 1, feature: "TSX/JSX" }));
    }
    Err(invalid(relative, "expected a runnable .js, .mjs or .ts path"))
}

fn is_ts(path: &Path) -> bool { path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ts")) }

const MAX_SOURCE_BYTES: u64 = 16 * 1024 * 1024;

fn read_source(path: &Path, module: &str) -> Result<String, ScriptFault> {
    let mut contents = String::new();
    fs::File::open(path).and_then(|file| file.take(MAX_SOURCE_BYTES + 1).read_to_string(&mut contents))
        .map_err(|error| io_fault(module, error))?;
    if contents.len() as u64 > MAX_SOURCE_BYTES {
        return Err(ScriptFault::new(ScriptFaultKind::OutOfMemory, module, "script source exceeds 16 MiB"));
    }
    Ok(contents)
}

fn quickjs_utf16_column(js: &str, line: u32, byte_col: u32) -> u32 {
    let Some((line, offset)) = line.checked_sub(1).zip(byte_col.checked_sub(1)) else { return 0 };
    let Some((text, _)) = crate::ts_strip::source_lines(js).nth(line as usize) else { return 0 };
    let offset = offset as usize;
    if offset > text.len() { return 0; }
    text[..text.floor_char_boundary(offset)].encode_utf16().count() as u32 + 1
}

fn map_location(module: &str, line: u32, col: u32, map: Option<&SourceMapV3>) -> SourceLocation {
    let (line, col) = if is_ts(Path::new(module)) {
        map.and_then(|map| map.original_position(line, col)).unwrap_or((line, 0))
    } else { (line, col) };
    SourceLocation { script_path: map.map_or(module, SourceMapV3::source).into(), line, col }
}

fn project_relative(root: &Path, path: &Path) -> Option<String> {
    Some(path.strip_prefix(root).ok()?.to_str()?.replace('\\', "/"))
}

fn missing(path: &str, reason: impl Into<String>) -> ScriptFault {
    ScriptFault::new(ScriptFaultKind::ScriptAssetMissing, path, reason)
}

fn invalid(path: &str, reason: &str) -> ScriptFault {
    ScriptFault::new(ScriptFaultKind::InvalidScriptPath, path, reason)
}

fn io_fault(path: &str, error: io::Error) -> ScriptFault { missing(path, error.to_string()) }

pub(crate) const WRAPPER_PREFIX: &str = "mengine:slot/";
pub(crate) type ModuleSources = Rc<RefCell<HashMap<String, Rc<LoadedScriptModule>>>>;

pub(crate) struct ProjectResolver {
    pub loader: Arc<dyn ScriptSourceLoader>,
    pub sources: ModuleSources,
    pub imported: Rc<Cell<bool>>,
    pub graph: Rc<RefCell<ScriptDependencyGraph>>,
}

impl Resolver for ProjectResolver {
    fn resolve<'js>(&mut self, _ctx: &Ctx<'js>, base: &str, name: &str, _attributes: Option<ImportAttributes<'js>>) -> rquickjs::Result<String> {
        if base.strip_prefix(WRAPPER_PREFIX) == Some(name) && self.sources.borrow().contains_key(name) {
            return Ok(name.to_owned());
        }
        if name == crate::BEHAVIOUR_SDK_MODULE { return Ok(name.to_owned()); }
        self.imported.set(true);
        if !name.starts_with("./") && !name.starts_with("../") {
            return Err(Error::new_resolving_message(base, name, "only project-relative script module imports are supported"));
        }
        let parent = base.rsplit_once('/').map_or("", |(parent, _)| parent);
        let mut parts: Vec<_> = parent.split('/').filter(|part| !part.is_empty()).collect();
        for part in name.split('/') {
            match part {
                "." => {}
                ".." if parts.pop().is_some() => {}
                ".." => return Err(Error::new_resolving_message(base, name, "import escapes project root")),
                _ => parts.push(part),
            }
        }
        let requested = parts.join("/");
        let relative = validate_project_path(&requested).map_err(|fault| Error::new_resolving_message(base, name, fault.to_string()))?;
        if !self.loader.permits_import(base, &relative) {
            return Err(Error::new_resolving_message(base, name, "import is outside the frozen dependency graph"));
        }
        if self.sources.borrow().contains_key(&relative) {
            self.graph.borrow_mut().record(base, &relative, Some(&relative));
            return Ok(relative);
        }
        let loaded = self.loader.load(None, &relative).map_err(|error| {
            self.graph.borrow_mut().record(base, &relative, None);
            Error::new_resolving_message(base, name, error.to_string())
        })?;
        let key = validate_project_path(&loaded.module_specifier).map_err(|fault| Error::new_resolving_message(base, name, fault.to_string()))?;
        self.sources.borrow_mut().entry(key.clone()).or_insert_with(|| Rc::new(loaded));
        self.graph.borrow_mut().record(base, &relative, Some(&key));
        Ok(key)
    }
}

pub(crate) struct ProjectModuleLoader(pub ModuleSources);

impl Loader for ProjectModuleLoader {
    fn load<'js>(&mut self, ctx: &Ctx<'js>, name: &str, _attributes: Option<ImportAttributes<'js>>) -> rquickjs::Result<Module<'js, Declared>> {
        if name == crate::BEHAVIOUR_SDK_MODULE { return Module::declare(ctx.clone(), name, crate::BEHAVIOUR_SDK_JS.as_str()); }
        let source = self.0.borrow().get(name).cloned().ok_or_else(|| Error::new_loading(name))?;
        Module::declare(ctx.clone(), name, source.executable_js.as_str())
    }
}
