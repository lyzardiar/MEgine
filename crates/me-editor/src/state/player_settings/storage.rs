use me_project::{ProjectError, atomic_ron_checked, open_plain_file, pin_plain_directory};
use std::{fs, io::{ErrorKind, Read}, path::Path};

const LIMIT: u64 = 128 * 1024;

#[derive(Default)]
pub(crate) struct FileState<T> {
    pub saved: T,
    revision: Option<Vec<u8>>,
    pub error: Option<String>,
}

impl<T: Default> FileState<T> {
    pub fn load(root: &Path, relative: &str, parse: fn(&[u8]) -> me_project::Result<T>) -> Self {
        let load = || {
            let revision = read(root, relative)?;
            let saved = revision.as_deref().map(parse).transpose()?.unwrap_or_default();
            Ok::<_, ProjectError>(Self { saved, revision, error: None })
        };
        load().unwrap_or_else(|e| Self { error: Some(e.message), ..Default::default() })
    }
}

impl<T: serde::Serialize + PartialEq> FileState<T> {
    pub fn apply(&mut self, root: &Path, relative: &str, next: T) -> Result<(), String> {
        if let Some(error) = &self.error { return Err(error.clone()); }
        if self.saved == next { return Ok(()); }
        let _root = pin_plain_directory(root).map_err(|e| e.to_string())?;
        let dir = root.join("ProjectSettings");
        if let Err(err) = fs::create_dir(&dir) && err.kind() != ErrorKind::AlreadyExists { return Err(err.to_string()); }
        let _dir = pin_plain_directory(&dir).map_err(|e| e.to_string())?;
        let bytes = atomic_ron_checked(&root.join(relative), &dir, &next, self.revision.is_some(), || {
            if read(root, relative)? != self.revision {
                return Err(ProjectError::new("SettingsChanged", "Changed on disk. Revert to load the latest file."));
            }
            Ok(())
        }).map_err(|e| e.message)?;
        self.saved = next;
        self.revision = Some(bytes);
        Ok(())
    }
}

fn read(root: &Path, relative: &str) -> me_project::Result<Option<Vec<u8>>> {
    let path = root.join(relative);
    let error = |err| ProjectError::at("ReadPlayerSettingsFailed", &path, err);
    let _root = pin_plain_directory(root).map_err(error)?;
    let _dir = match pin_plain_directory(&root.join("ProjectSettings")) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        result => result.map_err(error)?,
    };
    let file = match open_plain_file(&path, false, false) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        result => result.map_err(error)?,
    };
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes).map_err(error)?;
    if bytes.len() as u64 > LIMIT { return Err(ProjectError::at("PlayerSettingsTooLarge", &path, "File exceeds 128 KiB.")); }
    Ok(Some(bytes))
}
