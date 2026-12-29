#[cfg(feature = "ron-format")]
use super::from_bytes;
use super::{PhysicsMaterial2DAsset, bounded_read, check_directory, is_material_path};
use crate::{AssetMeta, ImporterKind, meta::ASSET_META_SCHEMA_VERSION};
use me_base::{AssetGuid, normalize_material_guid};
use serde::Deserialize;
use std::{collections::{BTreeMap, BTreeSet, HashSet}, fs, io, path::{Path, PathBuf}, sync::OnceLock};

#[derive(Clone, Debug)]
struct Entry {
    guid: Result<AssetGuid, String>,
    asset: Result<PhysicsMaterial2DAsset, String>,
    source_present: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MaterialIndex {
    by_guid: BTreeMap<AssetGuid, Vec<String>>,
    by_path: BTreeMap<String, Entry>,
    project: PathBuf,
    typed_data_guids: OnceLock<Result<BTreeSet<AssetGuid>, String>>,
}

impl MaterialIndex {
    pub fn scan(project: &Path) -> Result<Self, String> {
        let root = project.canonicalize().map_err(|error| format!("{}: {error}", project.display()))?;
        check_directory(&root)?;
        let mount = me_project::asset_mount(&root);
        match fs::symlink_metadata(&mount) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(format!("{}: {error}", mount.display())),
            Ok(_) => {}
        }
        let mut paths = BTreeMap::new();
        let mut directories = vec![mount];
        while let Some(dir) = directories.pop() {
            check_directory(&dir)?;
            let entries = fs::read_dir(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
            for entry in entries {
                let entry = entry.map_err(|error| format!("{}: {error}", dir.display()))?;
                if !me_project::asset_entry_visible(&entry) { continue; }
                let kind = entry.file_type().map_err(|error| error.to_string())?;
                let path = entry.path();
                if kind.is_dir() {
                    directories.push(path);
                } else if kind.is_file() {
                    if is_material_path(&path) {
                        paths.insert(path, true);
                    } else if path.extension().is_some_and(|ext| ext == "meta") {
                        let source = path.with_extension("");
                        if is_material_path(&source) { paths.entry(source).or_insert(false); }
                    }
                }
            }
        }
        Ok(Self::collect(&root, paths))
    }

    /// Build from an existing editor discovery pass, without walking the project again.
    pub fn from_paths<'a>(project: &Path, paths: impl IntoIterator<Item = &'a Path>) -> Result<Self, String> {
        let supplied = std::path::absolute(project).map_err(|error| error.to_string())?;
        let root = project.canonicalize().map_err(|error| format!("{}: {error}", project.display()))?;
        let mount = me_project::asset_mount(&root);
        let mut checked = HashSet::new();
        let mut files = BTreeMap::new();
        for path in paths {
            if !is_material_path(path) { continue; }
            let relative = path.strip_prefix(&supplied).or_else(|_| path.strip_prefix(&root))
                .map_err(|_| format!("material path outside project: {}", path.display()))?;
            let safe = me_project::relative_path(relative).map_err(|error| error.to_string())?;
            if safe != relative { return Err(format!("invalid material path: {}", path.display())); }
            let source = root.join(relative);
            if !source.starts_with(&mount) { continue; }
            let mut dir = root.clone();
            if let Some(parent) = relative.parent() {
                for component in parent {
                    dir.push(component);
                    if checked.insert(dir.clone()) { check_directory(&dir)?; }
                }
            }
            let present = match source.symlink_metadata() {
                Ok(meta) => meta.is_file() && !crate::file::is_link(&meta),
                Err(error) if error.kind() == io::ErrorKind::NotFound => false,
                Err(error) => return Err(format!("{}: {error}", source.display())),
            };
            files.insert(source, present);
        }
        Ok(Self::collect(&root, files))
    }

    fn collect(root: &Path, paths: BTreeMap<PathBuf, bool>) -> Self {
        let mut index = Self { project: root.to_owned(), ..Self::default() };
        for (path, source_present) in paths {
            let Ok(relative) = path.strip_prefix(root) else { continue; };
            if !me_project::relative_path(relative).is_ok_and(|safe| safe == relative) { continue; }
            let Some(relative) = relative.to_str() else { continue; };
            let key = relative.replace('\\', "/");
            index.observe(&key, &path, source_present);
        }
        index
    }

    fn observe(&mut self, path: &str, source: &Path, source_present: bool) {
        let metadata = bounded_read(&AssetMeta::sidecar_path(source));
        let (identity, guid) = match metadata {
            Ok(bytes) => parse_identity(&bytes),
            Err(error) => (None, Err(error)),
        };
        if let Some(raw) = identity {
            self.by_guid.entry(raw).or_default().push(path.to_owned());
        }
        #[cfg(feature = "ron-format")]
        let asset = if !source_present {
            Err("MissingAsset: material source is missing or is not a regular file".into())
        } else {
            guid.as_ref().map_err(Clone::clone).and_then(|_| bounded_read(source)).and_then(|bytes| from_bytes(&bytes))
        };
        #[cfg(not(feature = "ron-format"))]
        let asset = if !source_present {
            Err("MissingAsset: material source is missing or is not a regular file".into())
        } else {
            Err("InvalidAsset: RON format support is disabled".into())
        };
        self.by_path.insert(path.into(), Entry { guid, asset, source_present });
    }

    /// Includes recognizable but broken and duplicated identities, for typed dependency diagnostics.
    pub fn contains_guid(&self, guid: AssetGuid) -> bool { self.by_guid.contains_key(&guid) }

    /// Only a script rebind by path needs the identity index. Invalid payloads cannot erase a GUID.
    pub fn contains_typed_data_guid(&self, guid: AssetGuid) -> Result<bool, &str> {
        if self.project.as_os_str().is_empty() { return Ok(false); }
        self.typed_data_guids.get_or_init(|| {
            let entries = crate::project_data::scan(&self.project).map_err(|error| error.to_string())?;
            Ok(entries.into_iter().filter_map(|(id, path)| crate::project_data::typed::is_typed_path(&path).then_some(id)).collect())
        }).as_ref().map(|ids| ids.contains(&guid)).map_err(String::as_str)
    }

    pub fn unique_path(&self, guid: AssetGuid) -> Result<&str, String> {
        match self.by_guid.get(&guid).map(Vec::as_slice) {
            Some([path]) => Ok(path),
            Some(paths) => Err(format!("DuplicateGuid {guid}: {}", paths.join(", "))),
            None => Err(format!("MissingAsset: PhysicsMaterial2D {guid}")),
        }
    }

    fn hint_entry(&self, hint: &str) -> Result<(&str, &Entry), String> {
        // Only previously discovered regular files under the asset mount can be addressed.
        let relative = me_project::relative_path(Path::new(hint)).map_err(|err| err.to_string())?;
        let key = relative.to_string_lossy().replace('\\', "/");
        self.by_path.get_key_value(&key).map(|(path, entry)| (path.as_str(), entry))
            .ok_or_else(|| format!("MissingAsset: PhysicsMaterial2D {hint}"))
    }

    /// Valid unique sidecar identity even when the contents of the source need repair.
    pub fn identity_for_path(&self, hint: &str) -> Result<AssetGuid, String> {
        let (path, entry) = self.hint_entry(hint)?;
        if !entry.source_present { return Err(format!("MissingAsset: {path}")); }
        let guid = entry.guid.as_ref().map_err(|error| format!("{path}: {error}"))?;
        self.unique_path(*guid)?;
        Ok(*guid)
    }

    pub fn resolve(&self, guid: Option<AssetGuid>, hint: &str) -> Result<(AssetGuid, String, PhysicsMaterial2DAsset), String> {
        let guid = normalize_material_guid(guid);
        let (path, entry) = if let Some(guid) = guid.filter(|guid| self.contains_guid(*guid)) {
            let path = self.unique_path(guid)?;
            (path, &self.by_path[path])
        } else {
            if hint.is_empty() { return Err(format!("MissingAsset: PhysicsMaterial2D {guid:?} has no path hint")); }
            self.hint_entry(hint)?
        };
        let id = entry.guid.as_ref().map_err(|error| format!("{path}: {error}"))?;
        self.unique_path(*id)?;
        let asset = entry.asset.as_ref().map_err(|error| format!("{path}: {error}"))?;
        Ok((*id, path.to_owned(), asset.clone()))
    }

    pub fn entries(&self) -> impl Iterator<Item = (AssetGuid, &str)> {
        self.by_path.iter().filter_map(|(path, entry)| {
            let guid = *entry.guid.as_ref().ok()?;
            (entry.asset.is_ok() && self.by_guid[&guid].len() == 1).then_some((guid, path.as_str()))
        })
    }
}

fn parse_identity(bytes: &[u8]) -> (Option<AssetGuid>, Result<AssetGuid, String>) {
    #[derive(Deserialize)]
    struct GuidProbe { guid: AssetGuid }

    if bytes.starts_with(me_base::MEBIN_MAGIC) {
        let meta = match AssetMeta::parse_bytes(bytes) {
            Ok(meta) => meta,
            Err(error) => return (None, Err(format!("InvalidAsset: malformed material sidecar: {error}"))),
        };
        let guid = normalize_material_guid(Some(meta.guid));
        let validated = if meta.schema_version != ASSET_META_SCHEMA_VERSION || meta.importer != ImporterKind::PhysicsMaterial2D {
            Err("InvalidAsset: expected a schema 2 PhysicsMaterial2D sidecar".into())
        } else {
            guid.ok_or_else(|| "InvalidAsset: zero material GUID in sidecar".into())
        };
        return (guid, validated);
    }
    #[cfg(not(feature = "ron-format"))]
    return (None, Err("InvalidAsset: RON format support is disabled; expected MEBIN01 binary metadata".into()));
    #[cfg(feature = "ron-format")]
    {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let meta = match ron::de::from_bytes::<AssetMeta>(bytes) {
            Ok(meta) => meta,
            Err(error) => {
                let claimed = ron::de::from_bytes::<GuidProbe>(bytes).ok().map(|probe| probe.guid);
                return (normalize_material_guid(claimed), Err(format!("InvalidAsset: malformed material sidecar: {error}")));
            }
        };
        let guid = normalize_material_guid(Some(meta.guid));
        let validated = if meta.schema_version != ASSET_META_SCHEMA_VERSION || meta.importer != ImporterKind::PhysicsMaterial2D {
            Err("InvalidAsset: expected a schema 2 PhysicsMaterial2D sidecar".into())
        } else {
            guid.ok_or_else(|| "InvalidAsset: zero material GUID in sidecar".into())
        };
        (guid, validated)
    }
}
