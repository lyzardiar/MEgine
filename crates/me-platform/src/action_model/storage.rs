use super::*;
use parking_lot::Mutex;
#[cfg(feature = "ron-format")]
use std::fs::File;
#[cfg(not(feature = "ron-format"))]
use std::fs;
#[cfg(feature = "ron-format")]
use std::fs::{self, OpenOptions};
use std::io;
#[cfg(feature = "ron-format")]
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(feature = "ron-format")]
use std::str;
use std::sync::OnceLock;
#[cfg(feature = "ron-format")]
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(feature = "ron-format")]
mod authoring;
#[cfg(feature = "ron-format")]
mod patch;

pub const INPUT_ACTIONS_PATH: &str = "ProjectSettings/InputActions.ron";
pub const INPUT_OVERRIDES_PATH: &str = "Save/input_overrides.ron";

#[derive(Debug, thiserror::Error)]
pub enum ActionStorageError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("{path}: {message}")]
    InvalidAsset { path: PathBuf, message: String },
    #[error("{path}: asset changed on disk")]
    AssetChanged { path: PathBuf },
    #[cfg(feature = "ron-format")]
    #[error("could not encode RON: {0}")]
    Encode(#[from] ron::Error),
}

impl InputActionAsset {
    /// Read an asset path. A missing file uses in-memory defaults without creating a directory.
    pub fn load(path: &Path) -> Result<Self, ActionStorageError> {
        Self::read_model(path).map(|(asset, _)| asset)
    }

    /// Read the model and its exact disk baseline from the same snapshot.
    #[cfg(feature = "ron-format")]
    pub fn load_with_revision(path: &Path) -> Result<(Self, Option<Vec<u8>>), ActionStorageError> {
        authoring::check_path(path).map_err(|error| io_error(path, error))?;
        Self::read_model(path)
    }

    fn read_model(path: &Path) -> Result<(Self, Option<Vec<u8>>), ActionStorageError> {
        let Some(bytes) = read_optional(path).map_err(|source| io_error(path, source))? else {
            return Ok((Self::builtin_default(), None));
        };
        let invalid = |message| ActionStorageError::InvalidAsset { path: path.into(), message };
        let mut asset: Self = Self::decode_bytes(&bytes).map_err(invalid)?;
        if asset.validate().map_err(|err| invalid(err.to_string()))? { warn_once(path, "DuplicateActionBinding"); }
        Ok((asset, Some(bytes)))
    }

    /// Authoring-only save. Runtime callers save an `ActionBindings` override file instead.
    #[cfg(feature = "ron-format")]
    pub fn save(&self, path: &Path) -> Result<(), ActionStorageError> {
        let revision = authoring::read(path).map_err(|error| io_error(path, error))?;
        self.save_if_revision(path, revision.as_deref()).map(|_| ())
    }

    /// Replace a project asset only if its bytes match the loaded baseline.
    /// A missing baseline is valid for creation. Return the bytes written as the new baseline.
    #[cfg(feature = "ron-format")]
    pub fn save_if_revision(&self, path: &Path, revision: Option<&[u8]>) -> Result<Vec<u8>, ActionStorageError> {
        static PROJECT_ACTIONS_IO: Mutex<()> = Mutex::new(());
        let _guard = PROJECT_ACTIONS_IO.lock();
        let changed = || ActionStorageError::AssetChanged { path: path.into() };
        if authoring::read(path).map_err(|error| io_error(path, error))?.as_deref() != revision {
            return Err(changed());
        }
        let mut asset = self.clone();
        if asset.validate().map_err(|err| ActionStorageError::InvalidAsset { path: path.into(), message: err.to_string() })? {
            warn_once(path, "DuplicateActionBinding");
        }
        let encoded = match revision {
            None => encode_ron(&asset)?,
            Some(before) => str::from_utf8(before).ok().and_then(|text| patch::encode(text, &asset))
                .ok_or_else(|| ActionStorageError::InvalidAsset {
                    path: path.into(),
                    message: "Cannot safely preserve RON comments or extra fields. Original unchanged. Review the file and reload.".into(),
                })?,
        };
        if Some(encoded.as_slice()) != revision
            && !authoring::publish(path, &encoded, revision).map_err(|error| io_error(path, error))?
        {
            return Err(changed());
        }
        Ok(encoded)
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
    #[cfg(feature = "ron-format")]
    pub fn load_overrides(&mut self, path: &Path) -> Result<(), ActionStorageError> {
        let bytes = read_optional(path).map_err(|source| io_error(path, source))?;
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

    #[cfg(not(feature = "ron-format"))]
    pub fn load_overrides(&mut self, _path: &Path) -> Result<(), ActionStorageError> {
        self.explicit.clear();
        self.corrupt_overrides = false;
        self.resolve();
        Ok(())
    }

    #[cfg(feature = "ron-format")]
    pub fn save_overrides(&self, path: &Path) -> Result<(), ActionStorageError> {
        write_ron(path, &self.overrides())
    }

    #[cfg(feature = "ron-format")]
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

fn io_error(path: &Path, source: io::Error) -> ActionStorageError {
    ActionStorageError::Io { path: path.into(), source }
}

fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(source),
    }
}

#[cfg(feature = "ron-format")]
fn decode_ron<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    let text = str::from_utf8(bytes).map_err(|err| err.to_string())?;
    ron::from_str(text).map_err(|err| err.to_string())
}

#[cfg(feature = "ron-format")]
fn write_ron(path: &Path, value: &impl Serialize) -> Result<(), ActionStorageError> {
    let encoded = encode_ron(value)?;
    write_atomic(path, &encoded, || Ok(true)).map_err(|source| io_error(path, source))?;
    Ok(())
}

#[cfg(feature = "ron-format")]
fn encode_ron(value: &impl Serialize) -> Result<Vec<u8>, ron::Error> {
    ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default()).map(String::into_bytes)
}

#[cfg(feature = "ron-format")]
fn write_atomic(path: &Path, contents: &[u8], can_replace: impl FnOnce() -> io::Result<bool>) -> io::Result<bool> {
    let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let (temporary, mut file) = open_temporary(parent, path)?;
    let written = file.write_all(contents).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| {
        if !can_replace()? { return Ok(false); }
        fs::rename(&temporary, path)?;
        Ok(true)
    });
    if !matches!(result, Ok(true)) { let _ = fs::remove_file(temporary); }
    result
}

#[cfg(feature = "ron-format")]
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
