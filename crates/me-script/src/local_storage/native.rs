//! Per-user, per-project preferences. A package and Editor Play
//! never share a store, even if run from the same development directory.
use super::LocalValues;
use crate::ScriptSessionMode;
use me_project::{ProjectError, atomic_bytes_checked, cache_paths::is_reparse_or_symlink};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

// Even all-control-character UTF-8 data fits after JSON escaping.
const FILE_LIMIT: u64 = 2 * 1024 * 1024;

pub(crate) struct Store {
    folder: PathBuf,
    fingerprint: Option<blake3::Hash>,
}

fn data_home() -> Option<PathBuf> {
    let absolute = |name: &str| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    if cfg!(windows) {
        absolute("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        absolute("HOME").map(|home| home.join("Library/Application Support"))
    } else if cfg!(target_os = "linux") {
        absolute("XDG_DATA_HOME").or_else(|| absolute("HOME").map(|home| home.join(".local/share")))
    } else {
        None
    }
}

fn namespace(root: &Path, mode: ScriptSessionMode) -> String {
    let realm = match mode {
        ScriptSessionMode::Editor => "editor",
        ScriptSessionMode::Player => "player",
    };
    let digest = blake3::hash(root.as_os_str().as_encoded_bytes());
    format!("{realm}-{digest}")
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

fn check_folder(folder: &Path, create: bool) -> io::Result<()> {
    for dir in folder.ancestors().take(3).collect::<Vec<_>>().into_iter().rev() {
        if create {
            match fs::create_dir(dir) {
                Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
                _ => {}
            }
        }
        match dir.symlink_metadata() {
            Err(e) if !create && e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Ok(m) if m.is_dir() && !is_reparse_or_symlink(&m) => {}
            Ok(_) => return Err(invalid("expected a regular storage directory")),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn regular(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && !is_reparse_or_symlink(&m) && m.len() <= FILE_LIMIT => Ok(true),
        Ok(_) => Err(invalid("invalid, linked or oversized storage file")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn read_bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    if !regular(path)? { return Ok(None); }
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(FILE_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > FILE_LIMIT { return Err(invalid("oversized storage file")); }
    Ok(Some(bytes))
}

impl Store {
    pub(crate) fn private_player(home: &Path) -> io::Result<(Self, LocalValues)> {
        if !home.is_absolute() { return Err(invalid("expected an absolute private data path")); }
        let meta = home.symlink_metadata()?;
        if !meta.is_dir() || is_reparse_or_symlink(&meta) { return Err(invalid("invalid private data directory")); }
        Self::load(home.join("MEngine").join("LocalStorage").join("player"))
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    #[cfg(test)]
    pub(crate) fn open_in(folder: PathBuf) -> io::Result<(Self, LocalValues)> {
        Self::load(folder)
    }

    pub(crate) fn open(root: &Path, mode: ScriptSessionMode) -> Option<(Self, LocalValues)> {
        if root.as_os_str().is_empty() { return None; }
        let home = data_home()?;
        let root = root.canonicalize().ok()?;
        let folder = home.join("MEngine").join("LocalStorage").join(namespace(&root, mode));
        match Self::load(folder) {
            Ok(pair) => Some(pair),
            Err(error) => {
                tracing::warn!(%error, "Could not read project storage. Keeping the existing file and using memory for this run.");
                None
            }
        }
    }

    fn load(folder: PathBuf) -> io::Result<(Self, LocalValues)> {
        check_folder(&folder, false)?;
        let bytes = read_bytes(&folder.join("values-v1.json"))?;
        let mut values = LocalValues::default();
        if let Some(bytes) = &bytes {
            let entries = crate::sourcemap::json::parse_string_map(bytes).map_err(|e| invalid(e.0))?;
            for (key, value) in entries {
                if !values.set(&key, Some(&value)) { return Err(invalid("project storage exceeds quota")); }
            }
        }
        let fingerprint = bytes.as_deref().map(blake3::hash);
        Ok((Self { folder, fingerprint }, values))
    }

    // Commit one snapshot per successful script callback. Treat another
    // session's newer file as a conflict and never overwrite its changes.
    pub(crate) fn save(&mut self, values: &LocalValues) -> io::Result<()> {
        let path = self.folder.join("values-v1.json");
        let lock_path = self.folder.join("writer.lock");
        if let Some(home) = self.folder.ancestors().nth(3) { fs::create_dir_all(home)?; }
        check_folder(&self.folder, true)?;
        regular(&lock_path)?;
        let lock = fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(&lock_path)?;
        lock.try_lock().map_err(io::Error::other)?;
        let entries = values.entries.iter().map(|(key, value)| (key.as_str(), value.as_ref())).collect::<BTreeMap<_, _>>();
        let bytes = crate::sourcemap::json::encode_string_map(entries);
        let fingerprint = blake3::hash(&bytes);
        atomic_bytes_checked(&path, &self.folder, &bytes, self.fingerprint.is_some(), || {
            let disk = read_bytes(&path).map_err(|e| ProjectError::at("LocalStorageRead", &path, e))?;
            if disk.as_deref().map(blake3::hash) != self.fingerprint {
                return Err(ProjectError::at("LocalStorageConflict", &path, "file changed during this run"));
            }
            Ok(())
        }).map_err(io::Error::other)?;
        self.fingerprint = Some(fingerprint);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_storage_persists_only_successful_writes_and_protects_other_sessions() {
        let temp = me_project::StagingDir::new(&env::temp_dir()).unwrap();
        let scope = namespace(temp.path(), ScriptSessionMode::Player);
        assert_ne!(scope, namespace(temp.path(), ScriptSessionMode::Editor));
        assert_ne!(scope, namespace(&temp.path().join("other"), ScriptSessionMode::Player));
        let folder = temp.path().join("MEngine/LocalStorage").join(scope);
        let (mut a, mut data) = Store::load(folder.clone()).unwrap();
        let (mut stale, _) = Store::load(folder.clone()).unwrap();
        assert!(!folder.exists());
        assert!(data.set("../速度", Some("20")));
        a.save(&data).unwrap();
        let (mut b, restored) = Store::load(folder.clone()).unwrap();
        assert_eq!(restored, data);
        assert!(data.set("../速度", Some("40")));
        a.save(&data).unwrap();
        assert!(stale.save(&restored).is_err());
        assert!(b.save(&restored).is_err());
        assert_eq!(Store::load(folder.clone()).unwrap().1, data);
        let file = folder.join("values-v1.json");
        fs::write(&file, b"external change").unwrap();
        assert!(a.save(&data).is_err());
        assert!(Store::load(folder.clone()).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"external change");
        fs::write(&file, vec![0u8; FILE_LIMIT as usize + 1]).unwrap();
        assert!(Store::load(folder).is_err());
    }

    #[test]
    fn local_storage_does_not_replace_a_directory_or_locked_save() {
        let temp = me_project::StagingDir::new(&env::temp_dir()).unwrap();
        let folder = temp.path().join("MEngine/LocalStorage/scope");
        fs::create_dir_all(&folder).unwrap();
        let (mut store, data) = Store::load(folder.clone()).unwrap();
        let lock = fs::File::create(folder.join("writer.lock")).unwrap();
        lock.try_lock().unwrap();
        assert!(store.save(&data).is_err());
        drop(lock);
        fs::create_dir(folder.join("values-v1.json")).unwrap();
        assert!(store.save(&data).is_err());
        assert!(Store::load(folder).is_err());
    }
}
