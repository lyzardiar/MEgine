use super::{MAX_BYTES, Program, is_shader, normalize, validate_reference};
use crate::{AssetMeta, ImporterKind, mesh_texture::{native_root, read_native}};
use me_base::AssetGuid;
use me_platform::{Vfs, VfsError};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};

const MAX_META: usize = 64 * 1024;

pub struct Source {
    pub path: String,
    pub bytes: Vec<u8>,
    pub meta: Option<Vec<u8>>,
    pub guid: Option<AssetGuid>,
    pub program: Program,
}

impl Source {
    pub fn binary_metadata(&self) -> Result<Option<Vec<u8>>, String> {
        self.meta.as_deref().map(|bytes| {
            AssetMeta::parse_bytes_with_legacy(bytes, &self.path, ImporterKind::Shader)
                .and_then(|meta| meta.encode_bin()).map_err(|error| format!("{}.meta: {error}", self.path))
        }).transpose()
    }
}

enum Storage {
    Native(PathBuf),
    Mounted(Vfs),
}

pub struct Index {
    storage: Storage,
    flat: bool,
    files: BTreeSet<String>,
    sidecars: BTreeMap<String, Result<AssetGuid, String>>,
    guids: BTreeMap<AssetGuid, Option<String>>,
}

impl Index {
    pub fn scan(project: &Path) -> Result<Self, String> {
        let root = native_root(project)?;
        let (flat, files) = crate::sprite_index::project_asset_files(&root).map_err(|error| error.to_string())?;
        Self::build(Storage::Native(root), flat, files.into_iter().map(|(path, _)| path))
    }

    pub fn from_vfs(vfs: &Vfs, files: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Self, String> {
        let files = files.into_iter().map(|path| path.as_ref().to_owned()).collect::<Vec<_>>();
        let flat = !files.iter().any(|path| path.starts_with("assets/") && is_shader(path.strip_suffix(".meta").unwrap_or(path)));
        Self::build(Storage::Mounted(vfs.clone()), flat, files)
    }

    fn build(storage: Storage, flat: bool, files: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut index = Self { storage, flat, files: BTreeSet::new(), sidecars: BTreeMap::new(), guids: BTreeMap::new() };
        for file in files {
            let path = file.strip_suffix(".meta").unwrap_or(&file);
            if !is_shader(path) { continue; }
            let path = normalize(path, flat)?;
            if file.ends_with(".meta") {
                let id = index.storage.metadata(&path).and_then(|entry| {
                    entry.map(|(id, _)| id).ok_or_else(|| format!("Missing surface shader metadata: {path}.meta"))
                });
                if let Ok(guid) = id {
                    index.guids.entry(guid).and_modify(|owner| {
                        if owner.as_deref() != Some(&path) { *owner = None; }
                    }).or_insert_with(|| Some(path.clone()));
                }
                index.sidecars.insert(path, id);
            } else {
                index.files.insert(path);
            }
        }
        Ok(index)
    }

    pub fn resolve(&self, guid: Option<AssetGuid>, hint: &str) -> Result<Source, String> {
        validate_reference(guid, hint)?;
        let hint = if hint.is_empty() { String::new() } else { normalize(hint, self.flat)? };
        let path = match guid {
            Some(id) => match self.guids.get(&id) {
                Some(Some(path)) => path.as_str(),
                Some(None) => return Err(format!("Duplicate surface shader GUID {id} ({hint})")),
                None => return Err(format!("Missing surface shader GUID {id} ({hint})")),
            },
            None => &hint,
        };
        if !self.files.contains(path) {
            return Err(format!("Missing surface shader: {path}"));
        }
        let indexed = self.sidecars.get(path).cloned().transpose()?;
        if let Some(id) = indexed && self.guids.get(&id) == Some(&None) {
            return Err(format!("Duplicate surface shader GUID {id} ({path})"));
        }
        let meta = self.storage.metadata(path)?;
        if meta.as_ref().map(|(id, _)| *id) != indexed {
            return Err(format!("Surface shader identity changed while loading: {path}"));
        }
        let bytes = self.storage.read(path, MAX_BYTES)?.ok_or_else(|| format!("Missing surface shader: {path}"))?;
        let text = std::str::from_utf8(&bytes).map_err(|error| format!("{path}: {error}"))?.trim_start_matches('\u{feff}');
        let program = Program::compile(text).map_err(|error| format!("{path}: {error}"))?;
        Ok(Source { path: path.into(), bytes, meta: meta.map(|(_, bytes)| bytes), guid: indexed, program })
    }
}

impl Storage {
    fn metadata(&self, path: &str) -> Result<Option<(AssetGuid, Vec<u8>)>, String> {
        let Some(bytes) = self.read(&format!("{path}.meta"), MAX_META)? else { return Ok(None); };
        let metadata = AssetMeta::parse_bytes_with_legacy(&bytes, path, ImporterKind::Shader)
            .map_err(|error| format!("{path}.meta: {error}"))?;
        if metadata.importer != ImporterKind::Shader || metadata.guid.is_zero()
            || !(1..=crate::meta::ASSET_META_SCHEMA_VERSION).contains(&metadata.schema_version)
        {
            return Err(format!("{path}.meta: invalid surface shader metadata"));
        }
        Ok(Some((metadata.guid, bytes)))
    }

    fn read(&self, path: &str, limit: usize) -> Result<Option<Vec<u8>>, String> {
        let vfs = match self {
            Self::Native(root) => return read_native(root, path, limit),
            Self::Mounted(vfs) => vfs,
        };
        if let Some(os) = vfs.resolve_os_path(path) {
            let root = os.ancestors().nth(Path::new(path).components().count())
                .ok_or_else(|| format!("Invalid surface shader mount: {path}"))?;
            return read_native(&native_root(root)?, path, limit);
        }
        let stamp = match vfs.stamp(path) {
            Ok(stamp) => stamp,
            Err(VfsError::NotFound(_)) => return Ok(None),
            Err(error) => return Err(format!("{path}: {error}")),
        };
        if stamp.len > limit as u64 { return Err(format!("{path} exceeds {limit} bytes")); }
        let bytes = vfs.read_shared_bytes(path).map_err(|error| format!("{path}: {error}"))?;
        if bytes.len() as u64 != stamp.len { return Err(format!("{path}: inconsistent VFS length")); }
        Ok(Some(bytes.to_vec()))
    }
}
