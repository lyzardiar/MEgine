//! Source identity and integrity for prelinked browser modules.

use crate::{ScriptError, ScriptFault, ScriptFaultKind, SourceLocation, StackFrameMapper};
use me_base::AssetGuid;
use me_platform::vfs::Vfs;
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Debug)]
pub struct LoadedScriptModule {
    pub module_specifier: String,
    pub executable_js: String,
    pub content_blake3: [u8; 32],
}

pub trait ScriptSourceLoader: Send + Sync {
    fn load(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<LoadedScriptModule, ScriptError>;

    fn preflight(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<(), ScriptError> {
        self.load(guid, rel_path).map(|_| ())
    }
}

impl StackFrameMapper for Arc<dyn ScriptSourceLoader> {
    fn map_location(&self, module: &str, line: u32, col: u32) -> SourceLocation {
        SourceLocation { script_path: module.into(), line, col }
    }
}

pub struct VfsScriptSourceLoader {
    vfs: Arc<Vfs>,
    paths: HashMap<AssetGuid, String>,
}

impl VfsScriptSourceLoader {
    /// Supply the verified script GUID/path pairs from the project manifest.
    pub fn new(vfs: Arc<Vfs>, scripts: impl IntoIterator<Item = (AssetGuid, String)>) -> Result<Self, ScriptError> {
        let mut paths = HashMap::new();
        for (guid, path) in scripts {
            let path = validate_project_path(&path)?;
            if paths.insert(guid, path.clone()).is_some() {
                return Err(ScriptFault::new(ScriptFaultKind::InvalidScriptPath, &path, format!("duplicate script GUID {guid}")).into());
            }
        }
        Ok(Self { vfs, paths })
    }
}

impl ScriptSourceLoader for VfsScriptSourceLoader {
    fn load(&self, guid: Option<AssetGuid>, hint: &str) -> Result<LoadedScriptModule, ScriptError> {
        let path = match guid {
            Some(guid) => self.paths.get(&guid).ok_or_else(|| ScriptFault::new(ScriptFaultKind::ScriptAssetMissing, hint, format!("script GUID {guid} is not in the manifest")))?.clone(),
            None => validate_project_path(hint)?,
        };
        if !path.ends_with(".js") && !path.ends_with(".mjs") {
            return Err(ScriptFault::new(ScriptFaultKind::InvalidScriptPath, &path, "browser modules must be executable .js or .mjs").into());
        }
        let bytes = self.vfs.read_bytes(&path).map_err(|error| ScriptFault::new(ScriptFaultKind::ScriptAssetMissing, &path, error.to_string()))?;
        if bytes.len() > 16 * 1024 * 1024 {
            return Err(ScriptFault::new(ScriptFaultKind::OutOfMemory, &path, "script source exceeds 16 MiB").into());
        }
        let content_blake3 = *blake3::hash(&bytes).as_bytes();
        let executable_js = String::from_utf8(bytes).map_err(|error| ScriptFault::new(ScriptFaultKind::SyntaxError, &path, error.to_string()))?;
        Ok(LoadedScriptModule { module_specifier: path, content_blake3, executable_js })
    }
}

pub(crate) fn validate_project_path(path: &str) -> Result<String, ScriptFault> {
    let normalized = path.replace('\\', "/");
    if normalized.contains(':') || normalized.chars().any(char::is_control)
        || normalized.split('/').any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(ScriptFault::new(ScriptFaultKind::InvalidScriptPath, path, "expected a safe project-relative path"));
    }
    Ok(normalized)
}
