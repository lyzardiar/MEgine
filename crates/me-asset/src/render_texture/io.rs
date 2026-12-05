use super::{Bytes, MAX_METADATA_BYTES, RenderTextureError};
use me_platform::{Vfs, VfsError};
use std::{fs, io::{self, Read}, path::{Path, PathBuf}, sync::Arc};

pub(super) fn check_native_path(root: &Path, relative: &Path) -> Result<(), RenderTextureError> {
    let error = || RenderTextureError::OutOfBoundsRenderTexturePath(relative.display().to_string());
    let mut full = root.to_owned();
    for segment in relative {
        full.push(segment);
        let metadata = match full.symlink_metadata() {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()), // stale hint for a moved GUID
            Err(_) => return Err(error()),
        };
        if metadata.file_type().is_symlink() { return Err(error()); }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 { return Err(error()); }
        }
    }
    if full.is_dir() { return Ok(()); } // used during discovery as well
    me_project::contained_file(root, relative, "MissingRenderTexture").map(|_| ()).map_err(|_| error())
}

pub(super) fn read_native(root: &Path, path: &str) -> Bytes {
    check_native_path(root, Path::new(path))?;
    let error = |err: io::Error| {
        if err.kind() == io::ErrorKind::NotFound { RenderTextureError::MissingRenderTexture(path.into()) }
        else { RenderTextureError::InvalidRenderTexture(format!("{path}: {err}")) }
    };
    let file = fs::File::open(root.join(path)).map_err(error)?;
    if !file.metadata().map_err(error)?.is_file() {
        return Err(RenderTextureError::OutOfBoundsRenderTexturePath(path.into()));
    }
    let mut bytes = Vec::new();
    file.take(MAX_METADATA_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(error)?;
    bounded(path, bytes.into())
}

pub(super) fn check_vfs_path(vfs: &Vfs, path: &str) -> Result<(), RenderTextureError> {
    if let Some(root) = vfs_os_root(vfs, path)? {
        check_native_path(&root, Path::new(path))?;
    }
    Ok(())
}

fn vfs_os_root(vfs: &Vfs, path: &str) -> Result<Option<PathBuf>, RenderTextureError> {
    let Some(native) = vfs.resolve_os_path(path) else { return Ok(None); };
    let error = || RenderTextureError::OutOfBoundsRenderTexturePath(path.into());
    let root = native.ancestors().nth(Path::new(path).components().count()).ok_or_else(error)?;
    root.canonicalize().map(Some).map_err(|_| error())
}

pub(super) fn read_vfs(vfs: &Vfs, path: &str) -> Bytes {
    if let Some(root) = vfs_os_root(vfs, path)? { return read_native(&root, path); }
    if vfs.stamp(path).is_ok_and(|stamp| stamp.len > MAX_METADATA_BYTES as u64) {
        return Err(oversized(path));
    }
    let bytes = vfs.read_shared_bytes(path).map_err(|err| match err {
        VfsError::NotFound(_) => RenderTextureError::MissingRenderTexture(path.into()),
        _ => RenderTextureError::InvalidRenderTexture(format!("{path}: {err}")),
    })?;
    bounded(path, bytes)
}

fn bounded(path: &str, bytes: Arc<[u8]>) -> Bytes {
    if bytes.len() > MAX_METADATA_BYTES { return Err(oversized(path)); }
    Ok(bytes)
}

fn oversized(path: &str) -> RenderTextureError {
    RenderTextureError::InvalidRenderTexture(format!("{path}: metadata exceeds 64 KiB"))
}
