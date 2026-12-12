//! Editor preferences live under a project's Library. Pin each directory on
//! Windows, limit input before parsing, and replace files without truncating links.
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};

fn validate(name: &str) -> io::Result<()> {
    let path = Path::new(name);
    if path.parent() != Some(Path::new("Library/EditorLayouts"))
        || path.file_name().is_none()
        || name.contains(':')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid layout path",
        ));
    }
    Ok(())
}

fn pin_preferences(root: &Path, create: bool) -> io::Result<[fs::File; 3]> {
    let base = me_project::pin_plain_directory(root)?;
    let pin = |path: &Path| {
        if create
            && let Err(error) = fs::create_dir(path)
            && error.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(error);
        }
        me_project::pin_plain_directory(path)
    };
    let library = pin(&root.join("Library"))?;
    let layouts = pin(&root.join("Library/EditorLayouts"))?;
    Ok([base, library, layouts])
}

pub(crate) fn read(root: &Path, name: &str, max_bytes: u64) -> io::Result<String> {
    validate(name)?;
    let _pins = pin_preferences(root, false)?;
    let file = me_project::open_plain_file(&root.join(name), false, false)?;
    let mut data = String::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_string(&mut data)?;
    if data.len() as u64 > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Layout file is too large",
        ));
    }
    Ok(data)
}

pub(crate) fn write(root: &Path, name: &str, data: &str) -> io::Result<()> {
    validate(name)?;
    let _pins = pin_preferences(root, true)?;
    let path = root.join(name);
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file() || me_project::cache_paths::is_reparse_or_symlink(&meta) => {
            return Err(io::Error::other("Invalid layout file"));
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let stage = me_project::StagingDir::new(&root.join("Library/EditorLayouts"))
        .map_err(io::Error::other)?;
    let next = stage.path().join("preference");
    fs::File::create_new(&next)?.write_all(data.as_bytes())?;
    fs::rename(next, path)
}
