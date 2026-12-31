use super::{
    MAX_BYTES, Program,
    graph::{ResolvedSubGraph, SubGraphAsset, SubGraphResolver},
    is_shader, is_subgraph, is_surface_asset, normalize, validate_reference, validate_subgraph_reference,
};
use crate::{AssetMeta, ImporterKind, mesh_texture::{native_root, read_native}};
use me_base::AssetGuid;
use me_platform::{Vfs, VfsError};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};

const MAX_META: usize = 64 * 1024;

#[derive(Clone, Debug)]
pub struct SubGraphDependency {
    pub path: String,
    pub bytes: Vec<u8>,
    pub meta: Option<Vec<u8>>,
    pub guid: Option<AssetGuid>,
}

impl SubGraphDependency {
    pub fn binary_metadata(&self) -> Result<Option<Vec<u8>>, String> {
        self.meta.as_deref().map(|bytes| {
            AssetMeta::parse_bytes_with_legacy(bytes, &self.path, ImporterKind::Shader)
                .and_then(|meta| meta.encode_bin()).map_err(|error| format!("{}.meta: {error}", self.path))
        }).transpose()
    }
}

pub struct Source {
    pub path: String,
    pub bytes: Vec<u8>,
    pub meta: Option<Vec<u8>>,
    pub guid: Option<AssetGuid>,
    pub program: Program,
    pub dependencies: Vec<SubGraphDependency>,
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
    subgraphs: BTreeSet<String>,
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
        let flat = !files.iter().any(|path| path.starts_with("assets/") && is_surface_asset(path.strip_suffix(".meta").unwrap_or(path)));
        Self::build(Storage::Mounted(vfs.clone()), flat, files)
    }

    fn build(storage: Storage, flat: bool, files: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut index = Self { storage, flat, files: BTreeSet::new(), subgraphs: BTreeSet::new(), sidecars: BTreeMap::new(), guids: BTreeMap::new() };
        for file in files {
            let path = file.strip_suffix(".meta").unwrap_or(&file);
            if !is_surface_asset(path) { continue; }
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
            } else if is_subgraph(&path) {
                index.subgraphs.insert(path);
            } else if is_shader(&path) {
                index.files.insert(path);
            }
        }
        Ok(index)
    }

    pub fn list_subgraphs(&self) -> Vec<(Option<AssetGuid>, String)> {
        self.subgraphs.iter().map(|path| {
            let guid = self.sidecars.get(path).and_then(|res| res.as_ref().ok().copied());
            (guid, path.clone())
        }).collect()
    }

    fn load_checked(&self, guid: Option<AssetGuid>, hint: &str, expected_set: &BTreeSet<String>, kind_label: &str) -> Result<(String, Vec<u8>, Option<Vec<u8>>, Option<AssetGuid>), String> {
        let hint = if hint.is_empty() { String::new() } else { normalize(hint, self.flat)? };
        let path = match guid {
            Some(id) => match self.guids.get(&id) {
                Some(Some(path)) => path.as_str(),
                Some(None) => return Err(format!("Duplicate {kind_label} GUID {id} ({hint})")),
                None => return Err(format!("Missing {kind_label} GUID {id} ({hint})")),
            },
            None => &hint,
        };
        if !expected_set.contains(path) {
            return Err(format!("Missing {kind_label}: {path}"));
        }
        let indexed = self.sidecars.get(path).cloned().transpose()?;
        if let Some(id) = indexed && self.guids.get(&id) == Some(&None) {
            return Err(format!("Duplicate {kind_label} GUID {id} ({path})"));
        }
        let meta = self.storage.metadata(path)?;
        if meta.as_ref().map(|(id, _)| *id) != indexed {
            return Err(format!("Surface shader identity changed while loading: {path}"));
        }
        let bytes = self.storage.read(path, MAX_BYTES)?.ok_or_else(|| format!("Missing {kind_label}: {path}"))?;
        Ok((path.into(), bytes, meta.map(|(_, bytes)| bytes), indexed))
    }

    pub fn resolve(&self, guid: Option<AssetGuid>, hint: &str) -> Result<Source, String> {
        validate_reference(guid, hint)?;
        let (path, bytes, meta, indexed) = self.load_checked(guid, hint, &self.files, "surface shader")?;
        let text = std::str::from_utf8(&bytes).map_err(|error| format!("{path}: {error}"))?.trim_start_matches('\u{feff}');
        let (program, resolved_deps) = Program::compile_with(text, self).map_err(|error| format!("{path}: {error}"))?;
        let dependencies = resolved_deps.into_iter().map(|dep| SubGraphDependency {
            path: dep.path,
            bytes: dep.bytes,
            meta: dep.meta,
            guid: dep.guid,
        }).collect();
        Ok(Source { path, bytes, meta, guid: indexed, program, dependencies })
    }

    pub fn resolve_subgraph(&self, guid: Option<AssetGuid>, hint: &str) -> Result<ResolvedSubGraph, String> {
        validate_subgraph_reference(guid, hint)?;
        let (path, bytes, meta, indexed) = self.load_checked(guid, hint, &self.subgraphs, "surface subgraph")?;
        let text = std::str::from_utf8(&bytes).map_err(|error| format!("{path}: {error}"))?.trim_start_matches('\u{feff}');
        let asset = SubGraphAsset::from_ron(text).map_err(|error| format!("{path}: {error}"))?;
        Ok(ResolvedSubGraph { path, guid: indexed, asset, bytes, meta })
    }
}

impl SubGraphResolver for Index {
    fn resolve_subgraph(&self, guid: Option<AssetGuid>, hint: &str) -> Result<ResolvedSubGraph, String> {
        Index::resolve_subgraph(self, guid, hint)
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
