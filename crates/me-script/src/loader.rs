use crate::{ScriptError, ScriptFault, ScriptFaultKind};
use me_asset::ScriptAssetIndex;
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

pub trait ScriptSourceLoader: Send + Sync {
    fn load(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<LoadedScriptModule, ScriptError>;

    fn preflight(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<(), ScriptError> {
        self.load(guid, rel_path).map(|_| ())
    }
}

pub struct RawJsSourceLoader {
    root: PathBuf,
    indexed: ScriptAssetIndex,
}

impl RawJsSourceLoader {
    pub fn new(project_root: &Path) -> Result<Self, ScriptError> {
        let root = project_root.canonicalize().map_err(|error| io_fault(&project_root.to_string_lossy(), error))?;
        if !root.is_dir() {
            return Err(missing(&project_root.to_string_lossy(), "project root is not a directory").into());
        }
        let indexed = ScriptAssetIndex::scan(&root)
            .map_err(|error| missing(&project_root.to_string_lossy(), format!("cannot index project scripts: {error}")))?;
        Ok(Self { root, indexed })
    }

    fn resolve(&self, guid: Option<AssetGuid>, hint: &str) -> Result<(PathBuf, String), ScriptError> {
        let relative = match guid {
            Some(guid) => self.indexed.path_of(guid)
                .ok_or_else(|| missing(hint, format!("script GUID {guid} is missing, invalid or shared by multiple assets")))?,
            None => hint,
        };
        let relative = validate_project_path(relative)?;
        let logical = self.root.join(&relative);
        if !supported_extension(&logical) {
            return Err(invalid(&relative, "expected a .js, .mjs or .ts path").into());
        }
        let resolved = logical.canonicalize().map_err(|error| io_fault(&relative, error))?;
        let canonical = project_relative(&self.root, &resolved)
            .ok_or_else(|| invalid(&relative, "script resolves outside the project"))?;
        let canonical = validate_project_path(&canonical)?;
        if !resolved.is_file() { return Err(missing(&relative, "script is not a file").into()); }
        Ok((resolved, canonical))
    }
}

impl ScriptSourceLoader for RawJsSourceLoader {
    fn load(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<LoadedScriptModule, ScriptError> {
        let (path, module_specifier) = self.resolve(guid, rel_path)?;
        if Path::new(&module_specifier).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ts")) {
            return Err(ScriptFault::new(ScriptFaultKind::TypeScriptTranspilerUnavailable, &module_specifier, "TypeScript transpiler unavailable").into());
        }
        const MAX_SOURCE_BYTES: u64 = 16 * 1024 * 1024;
        let mut contents = String::new();
        fs::File::open(path).and_then(|file| file.take(MAX_SOURCE_BYTES + 1).read_to_string(&mut contents))
            .map_err(|error| io_fault(&module_specifier, error))?;
        if contents.len() as u64 > MAX_SOURCE_BYTES {
            return Err(ScriptFault::new(ScriptFaultKind::OutOfMemory, &module_specifier, "script source exceeds 16 MiB").into());
        }
        let content_blake3 = *blake3::hash(contents.as_bytes()).as_bytes();
        let executable_js = contents.trim_start_matches('\u{feff}').to_owned();
        Ok(LoadedScriptModule { module_specifier, executable_js, source_map_v3: None, content_blake3 })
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

fn supported_extension(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ["js", "mjs", "ts"].into_iter().any(|candidate| ext.eq_ignore_ascii_case(candidate)))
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
}

impl Resolver for ProjectResolver {
    fn resolve<'js>(&mut self, _ctx: &Ctx<'js>, base: &str, name: &str, _attributes: Option<ImportAttributes<'js>>) -> rquickjs::Result<String> {
        if base.strip_prefix(WRAPPER_PREFIX) == Some(name) && self.sources.borrow().contains_key(name) {
            return Ok(name.to_owned());
        }
        self.imported.set(true);
        if !name.starts_with("./") && !name.starts_with("../") {
            return Err(Error::new_resolving_message(base, name, "only project-relative JS module imports are supported"));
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
        if self.sources.borrow().contains_key(&relative) { return Ok(relative); }
        let loaded = self.loader.load(None, &relative).map_err(|error| Error::new_resolving_message(base, name, error.to_string()))?;
        let key = validate_project_path(&loaded.module_specifier).map_err(|fault| Error::new_resolving_message(base, name, fault.to_string()))?;
        self.sources.borrow_mut().entry(key.clone()).or_insert_with(|| Rc::new(loaded));
        Ok(key)
    }
}

pub(crate) struct ProjectModuleLoader(pub ModuleSources);

impl Loader for ProjectModuleLoader {
    fn load<'js>(&mut self, ctx: &Ctx<'js>, name: &str, _attributes: Option<ImportAttributes<'js>>) -> rquickjs::Result<Module<'js, Declared>> {
        let source = self.0.borrow().get(name).cloned().ok_or_else(|| Error::new_loading(name))?;
        Module::declare(ctx.clone(), name, source.executable_js.as_str())
    }
}
