use crate::{AssetError, AudioImportSettings, AudioLoadType, CookKey, CookedAudioClip, ImporterKind, cooker::audio::read_sidecar,
    load_cooked_audio_header, sprite_index::project_asset_files};
use me_base::AssetGuid;
use std::{collections::BTreeMap, fs::{self, File}, io::{self, Read}, path::{Component, Path, PathBuf}};

const CACHE_DIR: &str = "Library/Cache";
const AUDIO_STREAMS: &str = "Library/AudioStreams";
const LOCATORS: &str = "audio-index";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioAssetSource {
    pub guid: AssetGuid,
    pub relative: String,
    pub path: PathBuf,
    pub settings: AudioImportSettings,
}

pub struct AudioAssetIndex {
    project: PathBuf,
    sources: BTreeMap<AssetGuid, Vec<AudioAssetSource>>,
}

impl AudioAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, AssetError> {
        let project = project.canonicalize()?;
        let (_, files) = project_asset_files(&project)?;
        let mut index = Self::empty(project);
        for (relative, path) in files {
            if is_audio(&path) { index.add_file(relative, path)?; }
        }
        Ok(index)
    }

    /// Build an audio index from a reusable [`crate::ProjectFileSnapshot`] without re-walking disk.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_snapshot(snapshot: &crate::ProjectFileSnapshot) -> Result<Self, AssetError> {
        let project = snapshot.root().canonicalize()?;
        let mut index = Self::empty(project.clone());
        for (relative, _) in snapshot.files() {
            let path = project.join(relative);
            if is_audio(&path) { index.add_file(relative.clone(), path)?; }
        }
        Ok(index)
    }

    pub(crate) fn empty(project: PathBuf) -> Self {
        Self { project, sources: BTreeMap::new() }
    }

    pub(crate) fn add_file(&mut self, relative: String, path: PathBuf) -> Result<Option<AssetGuid>, AssetError> {
        let Some(meta) = read_sidecar(&path, &relative)? else { return Ok(None); };
        if meta.guid.is_zero() || !matches!(meta.importer, ImporterKind::Audio | ImporterKind::Raw) { return Ok(None); }
        self.sources.entry(meta.guid).or_default().push(AudioAssetSource { guid: meta.guid, relative, path, settings: meta.audio });
        Ok(Some(meta.guid))
    }

    /// Publish a single validated import without rescanning unrelated assets.
    pub fn update_source(&mut self, source: AudioAssetSource) {
        if self.sources.get(&source.guid).is_some_and(|entries| entries.contains(&source)) { return; }
        self.sources.retain(|_, entries| {
            entries.retain(|entry| entry.relative != source.relative);
            !entries.is_empty()
        });
        self.sources.entry(source.guid).or_default().push(source);
    }

    /// A path hint is diagnostic only. A moved source keeps its GUID and never resolves to a different asset.
    pub fn resolve(&self, guid: AssetGuid, hint: &str) -> Result<&AudioAssetSource, AssetError> {
        match self.sources.get(&guid).map(Vec::as_slice) {
            Some([source]) if regular(&self.project, Path::new(&source.relative))?.is_some() => Ok(source),
            Some(sources) if sources.len() > 1 => Err(AssetError::NotFound(format!("duplicate audio GUID {guid}: {}",
                sources.iter().map(|source| source.relative.as_str()).collect::<Vec<_>>().join(", ")))),
            _ => Err(AssetError::NotFound(format!("audio source {guid} ({hint})"))),
        }
    }

    pub fn resolve_backing(&self, guid: AssetGuid) -> Result<CookedAudioClip, AssetError> { resolve_audio_backing(&self.project, guid) }
}

/// Destination for a packaged streaming clip. Packagers copy the complete immutable MECOOK02 file.
pub fn audio_stream_path(project: &Path, guid: AssetGuid) -> PathBuf {
    project.join(AUDIO_STREAMS).join(format!("{guid}.mcook"))
}

/// Resolve a published streaming clip or a sharded cache clip without hashing or opening the authored source.
pub fn resolve_audio_backing(project: &Path, guid: AssetGuid) -> Result<CookedAudioClip, AssetError> {
    let root = project.canonicalize()?;
    if guid.is_zero() { return Err(AssetError::NotFound("zero audio GUID".into())); }
    if let Some(path) = regular(&root, &audio_stream_path(Path::new(""), guid))? {
        let clip = load_cooked_audio_header(&path)?;
        if clip.header.load_type != AudioLoadType::Streaming { return Err(corrupt("non-streaming clip in Library/AudioStreams")); }
        return check_identity(clip, guid);
    }

    let cache = Path::new(CACHE_DIR);
    let locator = cache.join(locator_path(guid));
    let path = regular(&root, &locator)?.ok_or_else(|| AssetError::NotFound(format!("audio backing for {guid}; cook or install the asset")))?;
    let hex = read_key(&path)?.hex();
    let relative = cache.join(&hex[..2]).join(format!("{hex}.mcook"));
    let path = regular(&root, &relative)?.ok_or_else(|| AssetError::NotFound(format!("sharded audio cache for {guid}")))?;
    check_identity(load_cooked_audio_header(&path)?, guid)
}

fn check_identity(clip: CookedAudioClip, guid: AssetGuid) -> Result<CookedAudioClip, AssetError> {
    if clip.header.guid != guid { return Err(corrupt("cooked audio backing GUID differs from requested GUID")); }
    Ok(clip)
}

#[allow(dead_code)]
pub(crate) fn publish_locator(cache: &Path, guid: AssetGuid, key: CookKey) -> Result<(), AssetError> {
    let root = cache.canonicalize()?;
    let relative = locator_path(guid);
    if let Some(path) = regular(&root, &relative)? && read_key(&path).is_ok_and(|existing| existing == key) { return Ok(()); }
    crate::file::atomic_write(&root.join(relative), &key.0)
}

/// Drop the mutable GUID lookup after a rejected import. Keep content-addressed
/// payloads and packaged streams intact, including files shared by other readers.
pub fn invalidate_audio_backing(project: &Path, guid: AssetGuid) -> Result<(), AssetError> {
    if guid.is_zero() { return Err(AssetError::NotFound("zero audio GUID".into())); }
    let root = project.canonicalize()?;
    if let Some(path) = regular(&root, &Path::new(CACHE_DIR).join(locator_path(guid)))? {
        match fs::remove_file(path) {
            Ok(()) => (),
            Err(err) if err.kind() == io::ErrorKind::NotFound => (),
            Err(err) => return Err(err.into()),
        }
    }
    Ok(())
}

fn locator_path(guid: AssetGuid) -> PathBuf { Path::new(LOCATORS).join(format!("{guid}.key")) }

fn read_key(path: &Path) -> Result<CookKey, AssetError> {
    let mut file = File::open(path)?;
    let mut key = [0; 32];
    if file.metadata()?.len() != key.len() as u64 { return Err(corrupt("invalid audio cache locator size")); }
    file.read_exact(&mut key)?;
    Ok(CookKey(key))
}

fn regular(root: &Path, relative: &Path) -> Result<Option<PathBuf>, AssetError> {
    let mut path = root.to_owned();
    let mut parts = relative.components().peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(part) = part else { return Err(corrupt("unsafe audio backing path")); };
        path.push(part);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.into()),
        };
        if crate::file::is_link(&metadata) || if parts.peek().is_some() { !metadata.is_dir() } else { !metadata.is_file() } {
            return Err(corrupt(format!("unsafe audio file component: {}", path.display())));
        }
    }
    let path = path.canonicalize()?;
    if !path.starts_with(root) { return Err(corrupt("audio file outside project")); }
    Ok(Some(path))
}

pub(crate) fn is_audio(path: &Path) -> bool {
    crate::cooker::audio::AudioSourceKind::from_path(path).is_some()
}

fn corrupt(message: impl Into<String>) -> AssetError { AssetError::CorruptCooked(message.into()) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalidating_audio_backing_removes_only_the_locator() {
        let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let cache = project.path().join(CACHE_DIR);
        fs::create_dir_all(&cache).unwrap();
        let guid = AssetGuid::from_hash(b"audio cache identity");
        let key = CookKey([7; 32]);
        publish_locator(&cache, guid, key).unwrap();
        let hex = key.hex();
        let payload = cache.join(&hex[..2]).join(format!("{hex}.mcook"));
        fs::create_dir_all(payload.parent().unwrap()).unwrap();
        fs::write(&payload, b"immutable cooked payload").unwrap();
        let locator = cache.join(locator_path(guid));

        invalidate_audio_backing(project.path(), guid).unwrap();
        invalidate_audio_backing(project.path(), guid).unwrap();

        assert!(!locator.exists());
        assert_eq!(fs::read(payload).unwrap(), b"immutable cooked payload");
    }
}
