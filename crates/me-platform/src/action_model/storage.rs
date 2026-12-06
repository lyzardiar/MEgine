use super::*;
use parking_lot::Mutex;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::str;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const INPUT_ACTIONS_PATH: &str = "ProjectSettings/InputActions.ron";
pub const INPUT_OVERRIDES_PATH: &str = "Save/input_overrides.ron";

#[derive(Debug, thiserror::Error)]
pub enum ActionStorageError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("{path}: {message}")]
    InvalidAsset { path: PathBuf, message: String },
    #[error("could not encode RON: {0}")]
    Encode(#[from] ron::Error),
}

impl InputActionAsset {
    /// Read an asset path. A missing file uses in-memory defaults without creating a directory.
    pub fn load(path: &Path) -> Result<Self, ActionStorageError> {
        let Some(bytes) = read_optional(path)? else { return Ok(Self::builtin_default()); };
        let invalid = |message| ActionStorageError::InvalidAsset { path: path.into(), message };
        let mut asset: Self = decode_ron(&bytes).map_err(invalid)?;
        if asset.validate().map_err(|err| invalid(err.to_string()))? { warn_once(path, "DuplicateActionBinding"); }
        Ok(asset)
    }

    /// Authoring-only save. Runtime callers save an `ActionBindings` override file instead.
    pub fn save(&self, path: &Path) -> Result<(), ActionStorageError> {
        let mut asset = self.clone();
        if asset.validate().map_err(|err| ActionStorageError::InvalidAsset { path: path.into(), message: err.to_string() })? {
            warn_once(path, "DuplicateActionBinding");
        }
        write_ron(path, &asset)
    }
}

impl ActionBindings {
    /// Load an explicit project asset path and an optional host-selected override path.
    pub fn load(asset_path: &Path, override_path: Option<&Path>) -> Result<Self, ActionStorageError> {
        let mut bindings = Self::from_validated(InputActionAsset::load(asset_path)?);
        if let Some(path) = override_path { bindings.load_overrides(path)?; }
        Ok(bindings)
    }

    /// Replace the user layer. Missing or corrupt files fall back to the project baseline.
    pub fn load_overrides(&mut self, path: &Path) -> Result<(), ActionStorageError> {
        let bytes = read_optional(path)?;
        self.explicit.clear();
        self.corrupt_overrides = false;
        if let Some(bytes) = bytes {
            match decode_ron::<UserInputOverrides>(&bytes) {
                Ok(user) if user.schema_version == schema_v1() => self.apply_overrides(path, user),
                _ => {
                    self.corrupt_overrides = true;
                    warn_once(path, "CorruptInputOverrides");
                }
            }
        }
        if self.resolve() { warn_once(path, "InputOverrideDisplacesDefault"); }
        Ok(())
    }

    pub fn save_overrides(&self, path: &Path) -> Result<(), ActionStorageError> {
        write_ron(path, &self.overrides())
    }

    fn apply_overrides(&mut self, path: &Path, user: UserInputOverrides) {
        for entry in user.overrides {
            // Check the two components independently so slashes cannot create another ID.
            if !valid_name(&entry.map) || !valid_name(&entry.action) {
                warn_once(path, "OrphanInputOverride");
                continue;
            }
            let id = format!("{}/{}", entry.map, entry.action);
            let Ok(key) = self.slot_key(&id, entry.slot) else {
                warn_once(path, "OrphanInputOverride");
                continue;
            };
            let Ok(binding) = validate_binding(entry.binding) else {
                warn_once(path, "UnsupportedPhysicalKey");
                continue;
            };
            self.set_explicit(key, binding);
        }
        let mut taken = HashSet::new();
        let duplicates: Vec<_> = self.explicit.iter().filter_map(|(&key, &binding)| {
            (binding.trigger != InputTrigger::Unbound && !taken.insert((key.0, binding))).then_some(key)
        }).collect();
        for key in duplicates {
            self.set_explicit(key, InputBinding::UNBOUND);
            warn_once(path, "DuplicateActionBinding");
        }
    }
}

fn warn_once(path: &Path, code: &'static str) {
    static REPORTED: OnceLock<Mutex<HashSet<(PathBuf, &'static str)>>> = OnceLock::new();
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.into());
    if REPORTED.get_or_init(Mutex::default).lock().insert((path.clone(), code)) {
        tracing::warn!(path = %path.display(), "{code}");
    }
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, ActionStorageError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(ActionStorageError::Io { path: path.into(), source }),
    }
}

fn decode_ron<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    let text = str::from_utf8(bytes).map_err(|err| err.to_string())?;
    ron::from_str(text).map_err(|err| err.to_string())
}

fn write_ron(path: &Path, value: &impl Serialize) -> Result<(), ActionStorageError> {
    let encoded = ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default())?;
    write_atomic(path, encoded.as_bytes()).map_err(|source| ActionStorageError::Io { path: path.into(), source })
}

fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let (temporary, mut file) = open_temporary(parent, path)?;
    let written = file.write_all(contents).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() { let _ = fs::remove_file(temporary); }
    result
}

fn open_temporary(parent: &Path, target: &Path) -> io::Result<(PathBuf, File)> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    loop {
        let path = parent.join(format!(".input-actions-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        if path.file_name() == target.file_name() { continue; }
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
}
