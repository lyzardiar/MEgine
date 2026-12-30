use super::{LoadedScriptModule, RawJsSourceLoader, ScriptSourceLoader, quickjs_utf16_column, read_source};
use crate::{ScriptError, ScriptFault, ScriptFaultKind, SourceLocation, StackFrameMapper, diagnostics::js_fault, sourcemap::SourceMapV3, ts_strip::{self, StripError}};
use me_base::AssetGuid;
use std::{collections::HashMap, fs::{self, File, OpenOptions}, io::{self, Read, Write}, path::{Path, PathBuf}, sync::{Arc, RwLock, atomic::{AtomicU64, Ordering}}};

/// Increment whenever the emitted JavaScript or map changes for the same TS input.
const TRANSPILER_REV: &[u8] = b"mengine-ts-strip-7\0";
const CACHE_DIGEST_FIELD: &str = ",\"x_mengine_blake3\":\"";

/// Project script loader shared by Editor, Player and schema evaluation.
pub struct CachedTsTranspileLoader {
    raw: RawJsSourceLoader,
    maps: RwLock<HashMap<String, TypeScriptModule>>,
}

struct TypeScriptModule {
    positions: CachedMap,
    initial: Option<Arc<LoadedScriptModule>>,
}

impl CachedTsTranspileLoader {
    pub fn new(project_root: &Path) -> Result<Self, ScriptError> {
        Ok(Self { raw: RawJsSourceLoader::new(project_root)?, maps: RwLock::default() })
    }

    // The initial Editor revision has already compiled static imports. Keep their maps
    // ready before QuickJS starts its budget and release the shared modules after installation.
    pub(crate) fn begin_install(&self, snapshot: &super::revision::ScriptSourceSnapshot) {
        let mut maps = self.maps.write().unwrap();
        for source in snapshot.initial_typescript() {
            if let Ok(Some(map)) = source.source_map() {
                let positions = CachedMap::new(map, &source.executable_js);
                maps.insert(source.module_specifier.clone(), TypeScriptModule { positions, initial: Some(source.clone()) });
            }
        }
    }

    pub(crate) fn end_install(&self) {
        for module in self.maps.write().unwrap().values_mut() { module.initial = None; }
    }

    /// Ignore the disk cache and regenerate the current script by GUID or path.
    /// A read-only Player can still execute the returned in-memory artifact.
    pub fn rebuild(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<LoadedScriptModule, ScriptError> {
        self.load_module(guid, rel_path, true)
    }

    /// Decoded map for a module already loaded by this instance.
    pub fn source_map(&self, module_specifier: &str) -> Option<Arc<SourceMapV3>> {
        self.maps.read().unwrap().get(module_specifier).map(|entry| entry.positions.map.clone())
    }

    fn load_module(&self, guid: Option<AssetGuid>, rel_path: &str, rebuild: bool) -> Result<LoadedScriptModule, ScriptError> {
        let (path, module_specifier) = self.raw.resolve(guid, rel_path)?;
        let contents = read_source(&path, &module_specifier)?;
        if !rebuild && super::is_ts(&path)
            && let Some(prepared) = self.maps.read().unwrap().get(&module_specifier).and_then(|entry| entry.initial.as_deref())
            && blake3::hash(contents.as_bytes()).as_bytes() == &prepared.content_blake3
        {
            return Ok(prepared.clone());
        }
        let (loaded, map) = compile_source(&module_specifier, &contents, Some(&self.raw.root), rebuild)?;
        if !super::is_ts(&path) {
            self.raw.remember_creator_map(&module_specifier, &contents);
        }
        if let Some(map) = map {
            let positions = CachedMap::new(map, &loaded.executable_js);
            self.maps.write().unwrap().insert(module_specifier, TypeScriptModule { positions, initial: None });
        }
        Ok(loaded)
    }
}

pub(super) fn compile_source(module_specifier: &str, contents: &str, cache_root: Option<&Path>, rebuild: bool) -> Result<(LoadedScriptModule, Option<SourceMapV3>), ScriptError> {
    let content_blake3 = *blake3::hash(contents.as_bytes()).as_bytes();
    if !super::is_ts(Path::new(module_specifier)) {
        let executable_js = contents.trim_start_matches('\u{feff}').to_owned();
        return Ok((LoadedScriptModule { module_specifier: module_specifier.into(), executable_js, source_map_v3: None, content_blake3 }, None));
    }

    let mut hasher = blake3::Hasher::new();
    hasher.update(TRANSPILER_REV);
    hasher.update(module_specifier.as_bytes());
    hasher.update(b"\0");
    hasher.update(contents.as_bytes());
    let key = hasher.finalize().to_hex().to_string();
    let file = format!("{key}.mjs");
    let dir = cache_root.and_then(cache_dir);
    let cached = dir.as_ref().filter(|_| !rebuild).and_then(|dir| read_pair(dir, &file, module_specifier, &key));
    let (executable_js, map_json, map) = match cached {
        Some(artifact) => artifact,
        None => {
            let (js, map) = ts_strip::strip(contents, module_specifier, &file).map_err(|error| ts_fault(module_specifier, error))?;
            validate_js(module_specifier, &js, &map)?;
            let json = map.to_json();
            if let Some(dir) = dir {
                let map_cache = cache_document(&json, digest(&key, &js, &json));
                let write = atomic_write(&dir.join(&file), js.as_bytes())
                    .and_then(|()| atomic_write(&dir.join(format!("{file}.map")), map_cache.as_bytes()));
                if let Err(error) = write {
                    tracing::debug!(%module_specifier, %error, "Cannot write TS cache");
                }
            }
            (js, json, map)
        }
    };
    Ok((LoadedScriptModule { module_specifier: module_specifier.into(), executable_js, source_map_v3: Some(map_json), content_blake3 }, Some(map)))
}

impl ScriptSourceLoader for CachedTsTranspileLoader {
    fn load(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<LoadedScriptModule, ScriptError> {
        self.load_module(guid, rel_path, false)
    }

    fn preflight(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<(), ScriptError> {
        self.raw.preflight(guid, rel_path)
    }

    fn map_frame(&self, module: &str, line: u32, col: u32) -> SourceLocation {
        self.map_location(module, line, col)
    }
}

impl StackFrameMapper for CachedTsTranspileLoader {
    fn map_location(&self, module: &str, line: u32, col: u32) -> SourceLocation {
        if !super::is_ts(Path::new(module)) { return self.raw.map_frame(module, line, col); }
        let maps = self.maps.read().unwrap();
        let Some(entry) = maps.get(module) else { return super::map_location(module, line, col, None) };
        super::map_location(module, line, entry.positions.utf16_column(line, col), Some(&entry.positions.map))
    }
}

#[derive(Debug)]
pub(super) struct CachedMap {
    pub(super) map: Arc<SourceMapV3>,
    // Only lines with multibyte characters need native column conversion.
    byte_columns: HashMap<u32, Vec<(u32, u32)>>,
}

impl CachedMap {
    pub(super) fn new(map: SourceMapV3, js: &str) -> Self {
        let mut byte_columns = HashMap::new();
        if !js.is_ascii() {
            for (line, (text, _)) in ts_strip::source_lines(js).enumerate().filter(|(_, (text, _))| !text.is_ascii()) {
                let mut excess = 0;
                let offsets = text.char_indices().filter(|(_, ch)| !ch.is_ascii()).map(|(offset, ch)| {
                    excess += (ch.len_utf8() - ch.len_utf16()) as u32;
                    ((offset + ch.len_utf8()) as u32, excess)
                }).collect();
                byte_columns.insert(line as u32 + 1, offsets);
            }
        }
        Self { map: Arc::new(map), byte_columns }
    }

    pub(super) fn utf16_column(&self, line: u32, byte_col: u32) -> u32 {
        let Some(offsets) = self.byte_columns.get(&line) else { return byte_col };
        let end = offsets.partition_point(|&(end, _)| end < byte_col);
        let excess = end.checked_sub(1).map_or(0, |index| offsets[index].1);
        byte_col.saturating_sub(excess)
    }
}

pub(super) fn ts_fault(path: &str, error: StripError) -> ScriptFault {
    let StripError { line, col, feature } = error;
    let message = format!("TsUnsupportedSyntax at {path}:{line}:{col} — '{feature}' is not supported");
    let mut fault = ScriptFault::new(ScriptFaultKind::TsUnsupportedSyntax { feature }, path, message);
    fault.location = Some(SourceLocation { script_path: path.into(), line, col });
    fault
}

fn validate_js(module: &str, js: &str, map: &SourceMapV3) -> Result<(), ScriptError> {
    let runtime = rquickjs::Runtime::new().map_err(|error| ScriptError::Js(error.to_string()))?;
    runtime.set_loader(SyntaxImports, SyntaxImports);
    let context = rquickjs::Context::full(&runtime).map_err(|error| ScriptError::Js(error.to_string()))?;
    context.with(|ctx| {
        rquickjs::Module::declare(ctx.clone(), module, js).map(|_| ()).map_err(|error| {
            let parsed = js_fault(&ctx, error, module, ScriptFaultKind::SyntaxError);
            if parsed.kind != ScriptFaultKind::SyntaxError { return parsed.into(); }
            let mut position = parsed.location.unwrap_or(SourceLocation { script_path: module.into(), line: 1, col: 1 });
            if let Some((line, col)) = map.original_position(position.line, quickjs_utf16_column(js, position.line, position.col)) {
                (position.line, position.col) = (line, col);
            }
            let mut fault = ts_fault(module, StripError { line: position.line, col: position.col.max(1), feature: "invalid TypeScript syntax" });
            fault.message.push_str(&format!(" ({})", parsed.message));
            fault.into()
        })
    })
}

// QuickJS resolves static imports even in compile-only mode. Use the same inert
// dependency for syntax validation. The project resolver links the real graph.
struct SyntaxImports;

impl rquickjs::loader::Resolver for SyntaxImports {
    fn resolve<'js>(&mut self, _: &rquickjs::Ctx<'js>, _: &str, _: &str, _: Option<rquickjs::loader::ImportAttributes<'js>>) -> rquickjs::Result<String> {
        Ok("mengine:ts-check-import".into())
    }
}

impl rquickjs::loader::Loader for SyntaxImports {
    fn load<'js>(&mut self, ctx: &rquickjs::Ctx<'js>, name: &str, _: Option<rquickjs::loader::ImportAttributes<'js>>) -> rquickjs::Result<rquickjs::Module<'js, rquickjs::module::Declared>> {
        rquickjs::Module::declare(ctx.clone(), name, "")
    }
}

fn cache_dir(root: &Path) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    for name in ["Library", "Cache", "scripts"] {
        path.push(name);
        match fs::create_dir(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            _ => return None,
        }
        let metadata = fs::symlink_metadata(&path).ok()?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() || !path.canonicalize().ok()?.starts_with(root) {
            return None;
        }
    }
    Some(path)
}

fn read_pair(dir: &Path, file: &str, module: &str, key: &str) -> Option<(String, String, SourceMapV3)> {
    let js = read_bounded(&dir.join(file), 64 * 1024 * 1024)?;
    let document = read_bounded(&dir.join(format!("{file}.map")), 128 * 1024 * 1024)?;
    let (prefix, checksum) = document.rsplit_once(CACHE_DIGEST_FIELD)?;
    let checksum = checksum.strip_suffix("\"}")?;
    let json = format!("{prefix}}}");
    if digest(key, &js, &json).to_hex().as_str() != checksum { return None; }
    let map = SourceMapV3::from_json(&json).ok()?;
    (map.source() == module).then_some((js, json, map))
}

fn digest(key: &str, js: &str, json: &str) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    for part in [key, js, json] {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hasher.finalize()
}

fn cache_document(json: &str, checksum: blake3::Hash) -> String {
    format!("{}{CACHE_DIGEST_FIELD}{}\"}}", json.strip_suffix('}').unwrap(), checksum.to_hex())
}

fn read_bounded(path: &Path, limit: u64) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > limit { return None; }
    let mut text = String::new();
    File::open(path).ok()?.take(limit + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= limit).then_some(text)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let name = path.file_name().unwrap().to_string_lossy();
    let temp = path.with_file_name(format!(".{name}.{}.{now}.{sequence}.tmp", std::process::id()));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let result = file.write_all(bytes);
    drop(file);
    let result = result.and_then(|()| fs::rename(&temp, path));
    if result.is_err() { let _ = fs::remove_file(temp); }
    result
}
