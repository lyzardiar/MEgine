//! A pointer press or F2 can be separated from the actual move by an
//! arbitrary amount of time. Keep identities without decoding or hashing
//! the file or its (potentially large) sprite metadata on the input thread.
use crate::{project_panel::preview_stamp::FileStamp, state::EditorState};
use std::{
    fs::{self, File},
    io::{Error, ErrorKind, Result},
    path::Path,
    time::SystemTime,
};

#[derive(Debug)]
pub(crate) struct MoveSource {
    asset: Asset,
    sidecar: Option<SourceFile>,
}

#[derive(Debug)]
enum Asset {
    File(SourceFile),
    Folder(me_project::DirectoryFileId, SystemTime),
}

#[derive(Debug)]
struct SourceFile {
    file: File,
    stamp: FileStamp,
}

impl SourceFile {
    fn open(path: &Path) -> Result<Self> {
        let file = me_project::open_plain_file(path, false, false)?;
        let stamp = FileStamp::from_open(&file)
            .ok_or_else(|| Error::other("Cannot identify asset file"))?;
        Ok(Self { file, stamp })
    }

    fn matches(&self, now: &Self) -> bool {
        self.stamp == now.stamp
            && me_project::same_open_file(&self.file, &now.file).unwrap_or(false)
    }
}

impl MoveSource {
    pub(crate) fn capture(state: &EditorState, path: &Path) -> Result<Self> {
        let _parents = super::trash::pin_asset_parents(state, path)?;
        let meta = fs::symlink_metadata(path)?;
        let asset = if meta.is_dir() {
            Asset::Folder(me_project::directory_file_id(path)?, meta.modified()?)
        } else {
            Asset::File(SourceFile::open(path)?)
        };
        let sidecar = match SourceFile::open(&me_asset::AssetMeta::sidecar_path(path)) {
            Ok(file) => Some(file),
            Err(err) if err.kind() == ErrorKind::NotFound => None,
            Err(err) => return Err(err),
        };
        Ok(Self { asset, sidecar })
    }

    pub(crate) fn current(&self, state: &EditorState, path: &Path) -> bool {
        let Ok(now) = Self::capture(state, path) else {
            return false;
        };
        let same_asset = match (&self.asset, &now.asset) {
            (Asset::File(before), Asset::File(after)) => before.matches(after),
            (Asset::Folder(a, old), Asset::Folder(b, new)) => a == b && old == new,
            _ => false,
        };
        same_asset && match (&self.sidecar, &now.sidecar) {
            (Some(before), Some(after)) => before.matches(after),
            (None, None) => true,
            _ => false,
        }
    }
}
