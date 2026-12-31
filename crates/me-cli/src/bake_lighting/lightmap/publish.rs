use me_project::{ProjectError, atomic_bytes_checked, open_plain_single_link_file};
use std::{fs, io::{ErrorKind, Read}, path::{Path, PathBuf}};

pub(super) struct Revision {
    pub path: PathBuf,
    pub bytes: Option<Vec<u8>>,
}

fn read(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
        Ok(_) => {
            let mut bytes = Vec::new();
            open_plain_single_link_file(path)?.read_to_end(&mut bytes)?;
            Ok(Some(bytes))
        }
    }
}

impl Revision {
    pub fn read(path: PathBuf) -> Result<Self, String> {
        let bytes = read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self { path, bytes })
    }

    pub fn required(&self) -> Result<&[u8], String> {
        self.bytes.as_deref().ok_or_else(|| format!("missing lightmap input {}", self.path.display()))
    }

    fn check(&self, expected: Option<&[u8]>) -> me_project::Result<()> {
        let current = read(&self.path).map_err(|e| ProjectError::at("BakeConflict", &self.path, e))?;
        if current.as_deref() != expected { return Err(ProjectError::at("BakeConflict", &self.path, "changed during lightmap bake")); }
        Ok(())
    }

    fn rollback(&self, published: &[u8]) -> Result<(), String> {
        let check = || self.check(Some(published));
        if let Some(previous) = &self.bytes {
            atomic_bytes_checked(&self.path, self.path.parent().unwrap(), previous, true, check).map_err(|e| e.to_string())
        } else {
            check().map_err(|e| e.to_string())?;
            fs::remove_file(&self.path).map_err(|e| e.to_string())
        }
    }
}

// The scene, if bound, is last. Never roll back bytes that another writer has replaced.
pub(super) fn write(inputs: &[&Revision], outputs: &[(&Revision, Vec<u8>)]) -> Result<(), String> {
    for (index, (file, next)) in outputs.iter().enumerate() {
        if file.bytes.as_ref() == Some(next) { continue; }
        let result = atomic_bytes_checked(&file.path, file.path.parent().unwrap(), next, file.bytes.is_some(), || {
            for input in inputs { input.check(input.bytes.as_deref())?; }
            for (i, (item, bytes)) in outputs.iter().enumerate() {
                item.check(if i < index { Some(bytes) } else { item.bytes.as_deref() })?;
            }
            Ok(())
        });
        if let Err(error) = result {
            let mut message = error.to_string();
            for (item, bytes) in outputs[..index].iter().rev() {
                if item.bytes.as_ref() != Some(bytes) && let Err(e) = item.rollback(bytes) {
                    message.push_str(&format!(". Failed to roll back {}: {e}", item.path.display()));
                }
            }
            return Err(message);
        }
    }
    Ok(())
}
