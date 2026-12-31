use crate::{AssetError, AssetMeta, ImporterKind, SpriteMode};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

#[cfg(test)]
mod enumeration_tests;

#[path = "sprite_normal.rs"]
mod normal;
pub use normal::{ResolvedSpriteNormal, SpriteNormalIssue, SpriteNormalMissingReason, SpriteNormalScaleIssue, effective_sprite_normal_scale};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct SpriteKey {
    pub guid: AssetGuid,
    pub slice_id: u32,
}

#[derive(Clone, Debug)]
pub struct SpriteAssetSource {
    pub path: PathBuf,
    pub relative: String,
    pub meta: AssetMeta,
}

impl SpriteAssetSource {
    pub fn dimensions(&self) -> Result<[u32; 2], AssetError> {
        let (w, h) = crate::source_image::file_dimensions(&self.path)?;
        Ok([w, h])
    }
}

#[derive(Default)]
pub struct SpriteAssetIndex {
    flat: bool,
    sources: BTreeMap<String, SpriteAssetSource>,
    by_guid: BTreeMap<AssetGuid, Vec<String>>,
    invalid_sidecars: BTreeMap<String, String>,
    other_importers: BTreeMap<String, (AssetGuid, ImporterKind)>,
    other_by_guid: BTreeMap<AssetGuid, Vec<String>>,
    authoring: Option<AuthoringSpriteChecks>,
}

struct AuthoringSpriteChecks {
    project: PathBuf,
    duplicate_guids: BTreeSet<AssetGuid>,
}

impl SpriteAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, AssetError> {
        Self::scan_with_authoring_checks(project, false)
    }

    /// Read-only scan for explicit saves. Includes cross-importer and orphan sidecar identities.
    pub fn scan_for_authoring(project: &Path) -> Result<Self, AssetError> {
        Self::scan_with_authoring_checks(project, true)
    }

    fn scan_with_authoring_checks(project: &Path, authoring: bool) -> Result<Self, AssetError> {
        let (flat, files) = project_asset_files(project)?;
        let mut index = Self { flat, ..Self::default() };
        if authoring {
            let mut seen = BTreeSet::new();
            let mut duplicate_guids = BTreeSet::new();
            for (relative, path) in &files {
                let Some(source_relative) = relative.strip_suffix(".meta") else { continue };
                let bytes = std::fs::read(path)?;
                if let Ok(meta) = AssetMeta::parse_bytes_with_legacy(&bytes, source_relative, ImporterKind::Sprite)
                    && !meta.guid.is_zero() && !seen.insert(meta.guid)
                {
                    duplicate_guids.insert(meta.guid);
                }
            }
            index.authoring = Some(AuthoringSpriteChecks { project: project.canonicalize()?, duplicate_guids });
        }
        for (relative, path) in files {
            if !is_image(&path) || !regular_file(&AssetMeta::sidecar_path(&path)) { continue; }
            let meta = if authoring { read_authoring_sprite_meta(&path, &relative) } else { AssetMeta::read(&path, &relative, ImporterKind::Sprite) };
            match meta {
                Ok(meta) if meta.importer == ImporterKind::Sprite => {
                    index.by_guid.entry(meta.guid).or_default().push(relative.clone());
                    index.sources.insert(relative.clone(), SpriteAssetSource { path, relative, meta });
                }
                Ok(meta) => {
                    index.other_by_guid.entry(meta.guid).or_default().push(relative.clone());
                    index.other_importers.insert(relative, (meta.guid, meta.importer));
                }
                Err(error) => { index.invalid_sidecars.insert(relative, error.to_string()); }
            }
        }
        Ok(index)
    }

    /// Resolve a saved Sprite identity, including its authored slice, without repairing broken links.
    pub fn resolve_for_authoring(&self, guid: Option<AssetGuid>, path: &str, slice_id: u32) -> Result<&SpriteAssetSource, AssetError> {
        let checks = self.authoring.as_ref().ok_or_else(|| AssetError::InvalidSprite("authoring requires scan_for_authoring".into()))?;
        let guid = guid.filter(|guid| !guid.is_zero());
        let mut hint = None;
        if !path.is_empty() {
            let relative = me_project::relative_path(Path::new(path)).map_err(|error| AssetError::InvalidSprite(error.to_string()))?;
            hint = self.path_hint(&relative.to_string_lossy())?;
            let mut candidate = checks.project.clone();
            let mut hint_exists = true;
            for part in relative.components() {
                candidate.push(part);
                match std::fs::symlink_metadata(&candidate) {
                    Ok(metadata) if crate::file::is_link(&metadata) => return Err(AssetError::InvalidSprite(format!("linked Sprite path hint: {path:?}"))),
                    Ok(_) => {}
                    Err(error) if matches!(error.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
                        hint_exists = false;
                        break;
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            let sidecar = AssetMeta::sidecar_path(&candidate);
            if hint_exists && let Some(expected) = guid
                && regular_file(&sidecar)
                && let Ok(meta) = AssetMeta::read(&candidate, path, ImporterKind::Sprite)
                && meta.guid != expected
            {
                return Err(AssetError::InvalidSprite(format!("identity conflict: {path} has GUID {}, reference requires {expected}", meta.guid)));
            }
        }
        let source = self.resolve_unambiguous(guid, hint.as_deref().unwrap_or_default())?;
        if source.meta.guid.is_zero() || checks.duplicate_guids.contains(&source.meta.guid) {
            return Err(AssetError::InvalidSprite(format!("zero or duplicate Sprite GUID {}", source.meta.guid)));
        }
        if slice_id != 0 && (source.meta.sprite.mode != SpriteMode::Multiple
            || source.meta.sprite.slices.iter().filter(|slice| slice.id == slice_id).take(2).count() != 1)
        {
            return Err(AssetError::InvalidSprite(format!("Sprite {} has no unique slice ID {slice_id} in Multiple mode", source.relative)));
        }
        me_project::contained_file(&checks.project, Path::new(&source.relative), "MissingSpriteSource")
            .map_err(|error| AssetError::InvalidSprite(error.to_string()))?;
        source.meta.sprite.region(source.dimensions()?, slice_id)?;
        Ok(source)
    }

    pub fn resolve(&self, guid: Option<AssetGuid>, path: &str) -> Result<&SpriteAssetSource, AssetError> {
        self.resolve_with_path_policy(guid, path, false)
    }

    /// A live path pointing to another asset conflicts with the GUID, even when the GUID resolves.
    pub fn resolve_unambiguous(&self, guid: Option<AssetGuid>, path: &str) -> Result<&SpriteAssetSource, AssetError> {
        self.resolve_with_path_policy(guid, path, true)
    }

    fn resolve_with_path_policy(&self, guid: Option<AssetGuid>, path: &str, reject_conflict: bool) -> Result<&SpriteAssetSource, AssetError> {
        let hint = self.path_hint(path)?;
        if let Some(guid) = guid {
            match self.by_guid.get(&guid).map(Vec::as_slice) {
                Some([relative]) => {
                    let source = &self.sources[relative];
                    if let Some(hint) = hint.as_ref().filter(|hint| *hint != relative) {
                        if reject_conflict && let Some(actual) = self.sources.get(hint).map(|source| source.meta.guid)
                            .or_else(|| self.other_importers.get(hint).map(|(guid, _)| *guid)).filter(|actual| *actual != guid)
                        {
                            return Err(AssetError::InvalidSprite(format!("identity conflict: {hint} has GUID {actual}, reference requires {guid}")));
                        }
                        tracing::debug!(%guid, old_path = path, new_path = %source.relative, "Sprite path hint is stale");
                    }
                    return Ok(source);
                }
                Some(paths) => return Err(AssetError::InvalidSprite(format!("duplicate Sprite GUID {guid}: {}", paths.join(", ")))),
                None => {}
            }
        }
        let relative = hint.as_deref().unwrap_or_default();
        if let Some(source) = self.sources.get(relative) {
            if let Some(guid) = guid {
                return Err(AssetError::InvalidSprite(format!("identity conflict: {relative} has GUID {}, scene or atlas requires {guid}", source.meta.guid)));
            }
            return Ok(source);
        }
        if let Some(error) = self.invalid_sidecars.get(relative) {
            return Err(AssetError::InvalidSprite(format!("{relative}: invalid Sprite sidecar: {error}")));
        }
        if let Some(&(actual, importer)) = self.other_importers.get(relative) {
            if let Some(guid) = guid.filter(|&guid| guid != actual) {
                return Err(AssetError::InvalidSprite(format!("identity conflict: {relative} has GUID {actual}, reference requires {guid}")));
            }
            return Err(AssetError::InvalidSprite(format!("{relative} uses {importer:?} importer, expected Sprite")));
        }
        let identity = guid.map_or_else(String::new, |guid| format!(" (GUID {guid})"));
        Err(AssetError::InvalidSprite(format!("missing Sprite source or sidecar: {relative}{identity}")))
    }

    pub(crate) fn path_hint(&self, path: &str) -> Result<Option<String>, AssetError> {
        if path.is_empty() { return Ok(None); }
        if self.flat {
            let path = me_project::relative_path(Path::new(path)).map_err(|err| AssetError::InvalidSprite(err.to_string()))?;
            return Ok(Some(path.to_string_lossy().replace('\\', "/")));
        }
        normalize_asset_path(path).map(Some)
    }

    pub fn iter(&self) -> impl Iterator<Item = &SpriteAssetSource> {
        self.sources.values()
    }
}

fn read_authoring_sprite_meta(path: &Path, relative: &str) -> Result<AssetMeta, AssetError> {
    let bytes = std::fs::read(AssetMeta::sidecar_path(path))?;
    if bytes.starts_with(me_base::MEBIN_MAGIC) { return AssetMeta::parse_bytes(&bytes); }
    let text = String::from_utf8(bytes).map_err(|err| AssetError::InvalidMeta(err.to_string()))?;
    let text = text.trim_start_matches('\u{feff}').trim();
    #[cfg(feature = "ron-format")]
    if let Ok(meta) = ron::from_str::<AssetMeta>(text) { return Ok(meta); }

    // The runtime's legacy reader can recover a GUID from a malformed document.
    // Explicit saves require a complete legacy document and a compatible importer.
    #[derive(Deserialize)]
    struct LegacySpriteMeta<'a> {
        guid: &'a str,
        importer: Option<&'a str>,
    }
    let invalid = || AssetError::InvalidSprite(format!("invalid Sprite sidecar: {relative}"));
    let legacy = if let Ok(legacy) = serde_json::from_str::<LegacySpriteMeta<'_>>(text) {
        legacy
    } else {
        let mut fields = BTreeMap::new();
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let (key, value) = line.split_once(':').ok_or_else(invalid)?;
            let (key, value) = (key.trim(), value.trim().trim_matches('"'));
            if !matches!(key, "schema" | "fileFormatVersion" | "guid" | "importer") || value.is_empty() || fields.insert(key, value).is_some() {
                return Err(invalid());
            }
        }
        LegacySpriteMeta { guid: fields.get("guid").copied().ok_or_else(invalid)?, importer: fields.get("importer").copied() }
    };
    let guid = legacy.guid.parse().map_err(|_| invalid())?;
    if legacy.importer.is_some_and(|name| !name.eq_ignore_ascii_case("sprite")) {
        return Err(AssetError::InvalidSprite(format!("{relative}: legacy sidecar importer is not Sprite")));
    }
    Ok(AssetMeta { guid, ..AssetMeta::for_path(relative, ImporterKind::Sprite) })
}

pub(crate) fn normalize_asset_path(path: &str) -> Result<String, AssetError> {
    let path = path.replace('\\', "/");
    let mut components = Path::new(&path).components();
    if path.contains(':') || components.next() != Some(Component::Normal("assets".as_ref())) {
        return Err(AssetError::InvalidSprite(format!("path must be relative to the project assets directory: {path:?}")));
    }
    let mut out = "assets".to_owned();
    for component in components {
        let Component::Normal(part) = component else {
            return Err(AssetError::InvalidSprite(format!("path escapes the project assets directory: {path:?}")));
        };
        let part = part.to_str().ok_or_else(|| AssetError::InvalidSprite("asset path is not UTF-8".into()))?;
        if part.starts_with('.') {
            return Err(AssetError::InvalidSprite(format!("hidden asset path is not importable: {path:?}")));
        }
        out.push('/');
        out.push_str(part);
    }
    Ok(out)
}

pub(crate) fn project_asset_files(project: &Path) -> Result<(bool, Vec<(String, PathBuf)>), AssetError> {
    let flat = me_project::asset_mount(project) == project;
    Ok((flat, files_for_layout(project, flat)?))
}

pub(crate) fn files_for_layout(project: &Path, flat: bool) -> Result<Vec<(String, PathBuf)>, AssetError> {
    if !flat { return asset_files(project); }
    let mut files = Vec::new();
    collect(project, "", &mut files)?;
    files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

pub(crate) fn asset_files(project: &Path) -> Result<Vec<(String, PathBuf)>, AssetError> {
    let root = project.join("assets");
    let metadata = match std::fs::symlink_metadata(&root) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err.into()),
    };
    if !metadata.is_dir() || crate::file::is_link(&metadata) {
        return Err(AssetError::InvalidSprite("project assets root must be a regular directory".into()));
    }
    let mut files = Vec::new();
    collect(&root, "assets", &mut files)?;
    files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

pub(crate) fn collect(dir: &Path, relative: &str, out: &mut Vec<(String, PathBuf)>) -> Result<(), AssetError> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else { continue };
        if relative.is_empty() && !me_project::asset_entry_visible(&entry) { continue; }
        let path = entry.path();
        let relative = if relative.is_empty() { name.to_owned() } else { format!("{relative}/{name}") };
        let metadata = entry.metadata()?;
        if crate::file::is_link(&metadata) { continue; }
        if metadata.is_dir() {
            // Windows returns the directory enumeration snapshot. Recheck before descending.
            #[cfg(windows)]
            {
                let current = std::fs::symlink_metadata(&path)?;
                if !current.is_dir() || crate::file::is_link(&current) { continue; }
            }
            collect(&path, &relative, out)?;
        } else if metadata.is_file() {
            out.push((relative, path));
        }
    }
    Ok(())
}

pub(crate) fn checked_folder(project: &Path, name: &str) -> Result<String, AssetError> {
    let relative = normalize_asset_path(name)?;
    let mut path = project.to_path_buf();
    for part in relative.split('/') {
        path.push(part);
        let metadata = std::fs::symlink_metadata(&path).map_err(|err| AssetError::InvalidSpriteAtlas(format!("folder {relative}: {err}")))?;
        if !metadata.is_dir() || crate::file::is_link(&metadata) {
            return Err(AssetError::InvalidSpriteAtlas(format!("folder {relative} must be a regular asset directory")));
        }
    }
    Ok(relative)
}

pub(crate) fn regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file() && !crate::file::is_link(&metadata))
}

fn is_image(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "tga" | "webp"))
}
