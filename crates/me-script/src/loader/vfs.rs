use super::{LoadedScriptModule, ScriptSourceLoader, cache, check_extension, invalid, io_fault, is_ts, missing, validate_project_path};
use crate::{ScriptError, ScriptFault, ScriptFaultKind, ts_strip};
use me_asset::{AssetMeta, ImporterKind, is_script_asset};
use me_base::AssetGuid;
use me_platform::Vfs;
use std::{collections::HashMap, io, path::Path, sync::Arc};

/// QuickJS source resolution for an immutable, indexed player package.
pub struct VfsScriptSourceLoader {
    vfs: Arc<Vfs>,
    guids: HashMap<AssetGuid, String>,
}

impl VfsScriptSourceLoader {
    pub fn from_vfs(vfs: Arc<Vfs>, paths: &[String]) -> Result<Self, ScriptError> {
        let mut guids = HashMap::new();
        for path in paths.iter().filter(|path| is_script_asset(Path::new(path))) {
            let sidecar = format!("{path}.meta");
            if !vfs.exists(&sidecar) { continue; }
            let text = String::from_utf8(vfs.read_bytes(&sidecar).map_err(|error| missing(&sidecar, error.to_string()))?)
                .map_err(|error| invalid(&sidecar, &error.to_string()))?;
            let meta: AssetMeta = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| invalid(&sidecar, &error.to_string()))?;
            if meta.importer != ImporterKind::Script || meta.guid.is_zero() { return Err(invalid(&sidecar, "invalid script identity").into()); }
            if guids.insert(meta.guid, path.clone()).is_some() {
                return Err(invalid(&sidecar, &format!("duplicate script GUID {}", meta.guid)).into());
            }
        }
        Ok(Self { vfs, guids })
    }
}

impl ScriptSourceLoader for VfsScriptSourceLoader {
    fn load(&self, guid: Option<AssetGuid>, hint: &str) -> Result<LoadedScriptModule, ScriptError> {
        let path = match guid {
            Some(guid) => self.guids.get(&guid).map(String::as_str)
                .ok_or_else(|| missing(hint, format!("script GUID {guid} is absent from the package")))?,
            None => hint,
        };
        let module_specifier = validate_project_path(path)?;
        check_extension(Path::new(&module_specifier), &module_specifier)?;
        let stamp = self.vfs.stamp(&module_specifier).map_err(|error| missing(path, error.to_string()))?;
        if stamp.len > 16 << 20 { return Err(ScriptFault::new(ScriptFaultKind::OutOfMemory, path, "script source exceeds 16 MiB").into()); }
        let bytes = self.vfs.read_bytes(&module_specifier).map_err(|error| missing(path, error.to_string()))?;
        let content_blake3 = *blake3::hash(&bytes).as_bytes();
        let source = String::from_utf8(bytes).map_err(|error| io_fault(path, io::Error::new(io::ErrorKind::InvalidData, error)))?;
        let (executable_js, source_map_v3) = if is_ts(Path::new(&module_specifier)) {
            let (js, map) = ts_strip::strip(&source, &module_specifier, "player.mjs").map_err(|error| cache::ts_fault(path, error))?;
            (js, Some(map.to_json()))
        } else {
            (source.trim_start_matches('\u{feff}').to_owned(), None)
        };
        Ok(LoadedScriptModule { module_specifier, executable_js, source_map_v3, content_blake3 })
    }
}
