use me_project::{DirectoryFileId, StagingDir, directory_file_id, open_plain_file, rename_exclusive};
use std::{collections::BTreeMap, fs, io, path::{Path, PathBuf}, time::SystemTime};

pub(super) struct Output {
    stage: StagingDir,
    previous: Option<(DirectoryFileId, Snapshot)>,
}

type Snapshot = BTreeMap<PathBuf, Stamp>;

#[derive(Eq, PartialEq)]
struct Stamp {
    modified: SystemTime,
    directory: bool,
    length: u64,
    permissions: fs::Permissions,
}

impl Output {
    pub(super) fn prepare(output: &Path) -> io::Result<Self> {
        let parent = output.parent().ok_or_else(|| io::Error::other("output must have a parent directory"))?;
        fs::create_dir_all(parent)?;
        let stage = StagingDir::new(parent).map_err(io::Error::other)?;
        let previous = match fs::symlink_metadata(output) {
            Ok(meta) if meta.is_dir() && !crate::font_pack::reparse(&meta) => {
                let id = directory_file_id(output)?;
                let mut files = Snapshot::new();
                inspect(output, Path::new(""), Some(stage.path()), &mut files)?;
                Some((id, files))
            }
            Ok(_) => return Err(io::Error::other("expected a regular package output directory")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        Ok(Self { stage, previous })
    }

    pub(super) fn path(&self) -> &Path { self.stage.path() }

    pub(super) fn publish(self, output: &Path) -> io::Result<()> {
        let Self { stage, previous } = self;
        let Some((id, snapshot)) = previous else { return stage.publish(output).map_err(io::Error::other); };
        let backup = StagingDir::new(output.parent().expect("prepared output has a parent")).map_err(io::Error::other)?;
        let saved = backup.path().join("previous");
        rename_exclusive(output, &saved)?;
        let result = (|| {
            let mut current = Snapshot::new();
            inspect(&saved, Path::new(""), None, &mut current)?;
            if id != directory_file_id(&saved)? || snapshot != current {
                return Err(io::Error::other("output changed while the package was being built"));
            }
            stage.publish(output).map_err(io::Error::other)
        })();
        if let Err(error) = result {
            if let Err(restore) = rename_exclusive(&saved, output) {
                std::mem::forget(backup); // Keep the previous directory available when rollback is blocked.
                return Err(io::Error::other(format!("{error}; restore {} to {}: {restore}", saved.display(), output.display())));
            }
            return Err(error);
        }
        Ok(())
    }
}

fn inspect(root: &Path, relative: &Path, stage: Option<&Path>, files: &mut Snapshot) -> io::Result<()> {
    let source = root.join(relative);
    let meta = fs::symlink_metadata(&source)?;
    if crate::font_pack::reparse(&meta) || !meta.is_dir() && !meta.is_file() {
        return Err(io::Error::other(format!("{}: expected a regular output file or directory", source.display())));
    }
    let permissions = meta.permissions();
    let destination = stage.map(|stage| stage.join(relative));
    if meta.is_dir() {
        if let Some(path) = &destination && !relative.as_os_str().is_empty() { fs::create_dir(path)?; }
        for entry in fs::read_dir(&source)? { inspect(root, &relative.join(entry?.file_name()), stage, files)?; }
    } else if let Some(path) = &destination {
        io::copy(&mut open_plain_file(&source, false, false)?, &mut fs::File::create_new(path)?)?;
    }
    if let Some(path) = destination { fs::set_permissions(path, permissions.clone())?; }
    files.insert(relative.to_owned(), Stamp { modified: meta.modified()?, directory: meta.is_dir(), length: if meta.is_file() { meta.len() } else { 0 }, permissions });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_rebuild_preserves_files_and_does_not_publish_stale_output() {
        let root = StagingDir::new(&std::env::temp_dir()).unwrap();
        let output = root.path().join("Export");
        let stage = Output::prepare(&output).unwrap();
        fs::write(stage.path().join("user.txt"), b"user file").unwrap();
        stage.publish(&output).unwrap();

        let stage = Output::prepare(&output).unwrap();
        fs::write(stage.path().join("me-player"), b"new player").unwrap();
        fs::write(output.join("user.txt"), b"user file changed").unwrap();
        assert!(stage.publish(&output).unwrap_err().to_string().contains("output changed"));
        assert_eq!(fs::read(output.join("user.txt")).unwrap(), b"user file changed");
        assert!(!output.join("me-player").exists());

        let stage = Output::prepare(&output).unwrap();
        fs::write(stage.path().join("me-player"), b"new player").unwrap();
        stage.publish(&output).unwrap();
        assert_eq!(fs::read(output.join("user.txt")).unwrap(), b"user file changed");
        assert_eq!(fs::read(output.join("me-player")).unwrap(), b"new player");
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
