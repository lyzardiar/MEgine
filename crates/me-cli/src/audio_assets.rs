//! Bridge the shared audio importer to project Cook and desktop Build.

mod payload;

use me_asset::{AssetMeta, AudioLoadType, CookCache, ImporterKind, import_audio};
use std::{fs, path::{Component, Path, PathBuf}};

pub(crate) use payload::{CookedAudio, stage_windows, validate};

pub(crate) fn cook(cache: &CookCache, cache_dir: &Path, source: &Path, relative: &str) -> Result<(CookedAudio, u64), String> {
    let sidecar = AssetMeta::sidecar_path(source);
    match fs::symlink_metadata(&sidecar) {
        Ok(metadata) if !metadata.is_file() || crate::cook::is_link(&metadata) => return Err("audio sidecar must be a regular file".into()),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let source_bytes = fs::metadata(source).map_err(|error| error.to_string())?.len();
    let (meta, path): (AssetMeta, PathBuf) = import_audio(cache, source, relative).map_err(|error| error.to_string())?;
    if meta.importer != ImporterKind::Audio || meta.guid.is_zero() { return Err("invalid audio importer or zero GUID".into()); }
    let cache_relative = path.strip_prefix(cache_dir).map_err(|_| format!("audio artifact is outside Library/Cache: {}", path.display()))?;
    if cache_relative.extension().is_none_or(|extension| extension != "mcook")
        || cache_relative.components().any(|component| !matches!(component, Component::Normal(_)))
        || !fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file() && !crate::cook::is_link(&metadata))
    {
        return Err(format!("invalid audio cache artifact: {}", path.display()));
    }
    let cache_relative = cache_relative.to_owned();
    Ok((CookedAudio { guid: meta.guid, cache_relative, streaming: meta.audio.load_type == AudioLoadType::Streaming }, source_bytes))
}
