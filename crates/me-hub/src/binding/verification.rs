use super::{Target, changed};
use crate::install::{Install, ROLES};
use me_project::{DirectoryFileId, ENGINE_FILE, ProjectError, Result, Role, contained_file, directory_file_id, open_plain_file, same_absolute_path, same_open_file};
use serde::{Deserialize, Serialize};
use std::{fs::File, io::Read, path::{Path, PathBuf}, sync::atomic::AtomicBool, time::SystemTime};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Stamp {
    pub target: Target,
    pub directory: DirectoryFileId,
    manifest: [u8; 32],
}

pub(super) struct Installed {
    pub install: Install,
    pub stamp: Stamp,
}

impl Installed {
    pub fn read(path: &Path) -> Result<Self> {
        let unavailable = |err| ProjectError::at("EngineUnavailable", path, err);
        let directory = directory_file_id(path).map_err(unavailable)?;
        let root = path.canonicalize().map_err(unavailable)?;
        if !same_absolute_path(path, &root) { return Err(changed(path)); }
        let mut text = String::new();
        open_plain_file(&root.join(ENGINE_FILE), false, false).and_then(|mut file| file.read_to_string(&mut text)).map_err(unavailable)?;
        let install = Install::parse(root, &text)?;
        let stamp = Stamp { target: Target::of(&install), directory, manifest: *blake3::hash(text.as_bytes()).as_bytes() };
        Ok(Self { install, stamp })
    }

    pub fn executables(&self) -> Result<Vec<Executable>> {
        ROLES.into_iter().filter(|role| self.install.manifest.executable(*role).is_some()).map(|role| self.executable(role)).collect()
    }

    fn executable(&self, role: Role) -> Result<Executable> {
        let root = &self.install.root;
        let relative = self.install.manifest.executable(role).ok_or_else(|| changed(root))?;
        let path = contained_file(root, relative, "EngineUnavailable")?;
        let unavailable = |err| ProjectError::at("EngineUnavailable", &path, err);
        let file = open_plain_file(&path, false, false).map_err(unavailable)?;
        let meta = file.metadata().map_err(unavailable)?;
        let modified = meta.modified().map_err(unavailable)?;
        Ok(Executable { root: root.clone(), role, path, file, size: meta.len(), modified })
    }
}

// Keep the approved files open so replacing an executable cannot silently reuse its path.
#[derive(Debug)]
pub(super) struct Executable {
    root: PathBuf,
    role: Role,
    path: PathBuf,
    file: File,
    size: u64,
    modified: SystemTime,
}

impl Executable {
    fn matches(&self, other: &Self) -> bool {
        self.root == other.root && self.role == other.role && self.path == other.path && self.modified == other.modified
            && self.size == other.size && same_open_file(&self.file, &other.file).unwrap_or(false)
    }
}

impl super::Draft {
    pub(super) fn verify_files(&self, current: &Self) -> Result<()> {
        if self.token != current.token || self.from != current.from || self.to != current.to || self.pinned != current.pinned
            || self.executables.len() != current.executables.len()
            || !self.executables.iter().zip(current.executables.iter()).all(|(a, b)| a.matches(b))
        {
            return Err(changed(&self.root));
        }
        Ok(())
    }

    pub(super) fn probe(&self, cancel: &AtomicBool) -> Result<()> {
        for stamp in [&self.change.old, &self.change.new] {
            let item = Installed::read(&stamp.target.root)?;
            if &item.stamp != stamp { return Err(changed(&stamp.target.root)); }
            for executable in self.executables.iter().filter(|exe| exe.root == stamp.target.root) {
                // A preceding role probe can take seconds. Check this role again just before starting it.
                if !executable.matches(&item.executable(executable.role)?) { return Err(changed(&executable.path)); }
                item.install.probe_executable(executable.role, &executable.path, cancel)?;
            }
            if self.change.old == self.change.new { break; }
        }
        Ok(())
    }
}
