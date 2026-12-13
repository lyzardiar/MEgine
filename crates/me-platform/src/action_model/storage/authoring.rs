//! Project authoring only. Runtime user overrides have a separate write path.
use super::*;

fn redirected(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    { use std::os::windows::fs::MetadataExt; meta.file_attributes() & 0x400 != 0 }
    #[cfg(not(windows))]
    { meta.is_symlink() }
}

fn check_entry(path: &Path, directory: bool) -> io::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if redirected(&meta) || !(if directory { meta.is_dir() } else { meta.is_file() }) {
        return Err(io::Error::other(format!("Expected a plain project path at {}", path.display())));
    }
    Ok(())
}

pub(super) fn check_path(path: &Path) -> io::Result<()> {
    // The selected root, ProjectSettings, and the actual file must be ordinary
    // entries. In particular, a dangling link is not an absent project asset.
    for dir in path.ancestors().skip(1).take(2).filter(|p| !p.as_os_str().is_empty()) {
        check_entry(dir, true)?;
    }
    check_entry(path, false)
}

pub(super) fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    check_path(path)?;
    read_optional(path)
}

#[cfg(windows)]
fn pin_directory(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    // BACKUP_SEMANTICS | OPEN_REPARSE_POINT, sharing read/write but not delete.
    let file = OpenOptions::new().access_mode(0).custom_flags(0x02000000 | 0x00200000)
        .share_mode(1 | 2).open(path)?;
    let meta = file.metadata()?;
    if redirected(&meta) || !meta.is_dir() { return Err(io::Error::other("Invalid project settings directory")); }
    Ok(file)
}

pub(super) fn publish(path: &Path, contents: &[u8], revision: Option<&[u8]>) -> io::Result<bool> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    check_path(path)?;
    if revision.is_none() { fs::create_dir_all(parent)?; }
    #[cfg(windows)]
    let _directory = pin_directory(parent)?;
    check_path(path)?;

    // The stage doubles as an exclusive, cross-process writer reservation.
    // Never truncate or remove a pre-existing stage, even after a crash.
    let mut name = path.file_name().ok_or_else(|| io::Error::other("Missing asset filename"))?.to_owned();
    name.push(".saving");
    let stage = parent.join(name);
    let mut file = OpenOptions::new().write(true).create_new(true).open(&stage).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::other(format!("Save in progress or interrupted. Check {} before retrying.", stage.display()))
        } else { error }
    })?;
    let result = (|| {
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        if read(&stage)?.as_deref() != Some(contents) || read(path)?.as_deref() != revision {
            return Ok(false);
        }
        if revision.is_none() {
            // An unrelated creator can win even after the final revision check.
            match fs::hard_link(&stage, path) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
                other => other?,
            }
        } else {
            fs::rename(&stage, path)?;
        }
        Ok(true)
    })();
    // Successful rename transferred the reservation. Another writer can
    // already own that filename, so never unlink it after a replacement.
    if (revision.is_none() || !matches!(result, Ok(true))) && check_path(&stage).is_ok() {
        let _ = fs::remove_file(&stage);
    }
    result
}
