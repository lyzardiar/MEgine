use super::{Receipt, metadata};
use crate::project_panel::preview_stamp::FileStamp;
use me_project::{DirectoryFileId, directory_file_id, open_plain_file, opened_file_id, pin_plain_directory};
use std::{collections::BTreeMap, ffi::OsString, fs, io::{Error, Read, Result}, path::Path};

const MAX_ENTRIES: usize = 65_536;
const MAX_DEPTH: usize = 128;

pub(super) struct Snapshot {
    project: DirectoryFileId,
    source_parent: DirectoryFileId,
    destination_parent: DirectoryFileId,
    asset: Entry,
    sidecar: Option<FileVersion>,
}

enum Entry {
    File(FileVersion),
    Directory(DirectoryFileId, BTreeMap<OsString, Entry>),
}

struct FileVersion {
    identity: DirectoryFileId,
    stamp: FileStamp,
    hash: blake3::Hash,
}

impl Snapshot {
    pub(super) fn capture(project: &Path, receipt: &Receipt) -> Result<Self> {
        let mut entries = 0;
        Ok(Self {
            project: directory_file_id(project)?,
            source_parent: parent_id(&receipt.source)?,
            destination_parent: parent_id(&receipt.destination)?,
            asset: Entry::capture(&receipt.source, 0, &mut entries)?,
            sidecar: if receipt.paired { Some(FileVersion::capture(&receipt.source_meta, None)?) } else { None },
        })
    }

    pub(super) fn check(&self, project: &Path, receipt: &Receipt, redo: bool) -> Result<()> {
        if self.project != directory_file_id(project)? { return Err(changed(project)); }
        let (from, to) = if redo { (self.source_parent, self.destination_parent) } else { (self.destination_parent, self.source_parent) };
        for (path, expected) in [(&receipt.source, from), (&receipt.destination, to)] {
            if parent_id(path)? != expected { return Err(changed(path.parent().expect("asset path has a parent"))); }
        }
        self.asset.check(&receipt.source)?;
        match (&self.sidecar, receipt.paired) {
            (Some(expected), true) => { FileVersion::capture(&receipt.source_meta, Some(expected))?; }
            (None, false) => {}
            _ => return Err(changed(&receipt.source_meta)),
        }
        Ok(())
    }
}

impl Entry {
    fn capture(path: &Path, depth: usize, entries: &mut usize) -> Result<Self> {
        *entries += 1;
        if depth > MAX_DEPTH || *entries > MAX_ENTRIES {
            return Err(Error::other(format!("Asset history folder limit exceeded at {}", path.display())));
        }
        let info = metadata(path)?.ok_or_else(|| changed(path))?;
        if info.is_file() { return Ok(Self::File(FileVersion::capture(path, None)?)); }
        read_directory(path, |id, items| {
            let mut children = BTreeMap::new();
            for item in items {
                let item = item?;
                children.insert(item.file_name(), Self::capture(&item.path(), depth + 1, entries)?);
            }
            Ok(Self::Directory(id, children))
        })
    }

    fn check(&self, path: &Path) -> Result<()> {
        match self {
            Self::File(expected) => { FileVersion::capture(path, Some(expected))?; }
            Self::Directory(id, children) => {
                read_directory(path, |current, items| {
                    if current != *id { return Err(changed(path)); }
                    let mut seen = 0;
                    for item in items {
                        let item = item?;
                        let child = item.path();
                        children.get(&item.file_name()).ok_or_else(|| changed(&child))?.check(&child)?;
                        seen += 1;
                    }
                    if seen != children.len() { return Err(changed(path)); }
                    Ok(())
                })?;
            }
        }
        Ok(())
    }
}

impl FileVersion {
    fn capture(path: &Path, expected: Option<&Self>) -> Result<Self> {
        let mut file = open_plain_file(path, false, false).map_err(|error| at_path(path, error))?;
        let stamp = FileStamp::from_open(&file).ok_or_else(|| changed(path))?;
        let identity = opened_file_id(&file).map_err(|error| at_path(path, error))?;
        if let Some(expected) = expected {
            if identity != expected.identity || stamp.len != expected.stamp.len { return Err(changed(path)); }
            if stamp.has_change_token() && stamp == expected.stamp { return Ok(Self { identity, stamp, hash: expected.hash }); }
        }
        // A rename can change ctime without changing the file. Only reread files
        // whose stamp differs, and hash contents without buffering large assets.
        let hash = blake3::Hasher::new().update_reader((&mut file).take(stamp.len)).map_err(|error| at_path(path, error))?.finalize();
        let current = open_plain_file(path, false, false).map_err(|error| at_path(path, error))?;
        if FileStamp::from_open(&current) != Some(stamp) || opened_file_id(&current).map_err(|error| at_path(path, error))? != identity
            || expected.is_some_and(|expected| expected.hash != hash) { return Err(changed(path)); }
        Ok(Self { identity, stamp, hash })
    }
}

fn read_directory<T>(path: &Path, read: impl FnOnce(DirectoryFileId, fs::ReadDir) -> Result<T>) -> Result<T> {
    let directory = pin_plain_directory(path).map_err(|error| at_path(path, error))?;
    let id = opened_file_id(&directory).map_err(|error| at_path(path, error))?;
    let modified = directory.metadata()?.modified()?;
    let result = read(id, fs::read_dir(path).map_err(|error| at_path(path, error))?)?;
    let current = pin_plain_directory(path).map_err(|error| at_path(path, error))?;
    if opened_file_id(&current).map_err(|error| at_path(path, error))? != id || current.metadata()?.modified()? != modified { return Err(changed(path)); }
    Ok(result)
}

fn parent_id(path: &Path) -> Result<DirectoryFileId> {
    let parent = path.parent().ok_or_else(|| changed(path))?;
    directory_file_id(parent).map_err(|error| at_path(parent, error))
}

fn changed(path: &Path) -> Error { Error::other(format!("Asset history path changed: {}", path.display())) }

fn at_path(path: &Path, error: Error) -> Error { Error::new(error.kind(), format!("{}: {error}", path.display())) }
