use super::{MAX_BYTES, ScriptAssetReadError as Error};
use std::{fs::File, io::{self, Read}, path::Path};

pub(super) fn io_error(error: &io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::NotFound => Error::Missing,
        io::ErrorKind::InvalidInput | io::ErrorKind::NotADirectory | io::ErrorKind::IsADirectory => Error::InvalidFile,
        _ => Error::ReadFailed,
    }
}

pub(super) fn read(root: &Path, path: &str) -> Result<Vec<u8>, Error> {
    let file = open(root, path)?;
    if file.metadata().map_err(|error| io_error(&error))?.len() > MAX_BYTES as u64 { return Err(Error::TooLarge); }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|error| io_error(&error))?;
    if bytes.len() > MAX_BYTES { return Err(Error::TooLarge); }
    Ok(bytes)
}

#[cfg(any(unix, windows))]
fn open(root: &Path, relative: &str) -> Result<File, Error> {
    me_project::open_plain_single_link_file(&root.join(relative)).map_err(|error| match error.kind() {
        io::ErrorKind::Other => Error::InvalidFile,
        _ => io_error(&error),
    })
}

#[cfg(not(any(unix, windows)))]
fn open(_: &Path, _: &str) -> Result<File, Error> { Err(Error::Unavailable) }
