//! Generic GUID-indexed sidecar discovery and lookup helpers.

use crate::sprite_index::regular_file;
use crate::{AssetError, AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_platform::vfs::{Vfs, normalize_virtual_path};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub(crate) struct GuidAssetEntry<M> { pub(crate) path: PathBuf, pub(crate) relative: String, pub(crate) meta: M }

pub(crate) enum GuidLookup<'a, M> { Unique(&'a GuidAssetEntry<M>), Duplicate(&'a [GuidAssetEntry<M>]), Missing }

pub(crate) struct GuidAssetIndex<M> { entries: BTreeMap<AssetGuid, Vec<GuidAssetEntry<M>>> }

impl<M> Default for GuidAssetIndex<M> {
    fn default() -> Self { Self { entries: BTreeMap::new() } }
}

impl<M> GuidAssetIndex<M> {
    pub(crate) fn from_files(
        files: &[(String, PathBuf)],
        classify: impl Fn(&str, &Path) -> Option<ImporterKind>,
        accept: impl Fn(&AssetMeta) -> bool,
        mut map_meta: impl FnMut(&Path, &str, AssetMeta) -> M,
        label: &str,
    ) -> Self {
        let mut entries = BTreeMap::<AssetGuid, Vec<GuidAssetEntry<M>>>::new();
        for (relative, path) in files {
            let Some(importer) = classify(relative, path) else { continue };
            if !regular_file(&AssetMeta::sidecar_path(path)) { continue; }
            match AssetMeta::read(path, relative, importer) {
                Ok(meta) if accept(&meta) => entries.entry(meta.guid).or_default().push(GuidAssetEntry {
                    path: path.clone(), relative: relative.clone(), meta: map_meta(path, relative, meta),
                }),
                Ok(_) => {}
                Err(error) => tracing::debug!(%relative, %error, "Invalid {label} sidecar"),
            }
        }
        Self { entries }
    }

    pub(crate) fn from_vfs(vfs: &Vfs, mounted_paths: &[String], matches_path: impl Fn(&str) -> bool, mut map_meta: impl FnMut(AssetMeta) -> M, label: &str) -> Result<Self, String> {
        let mut paths = BTreeSet::new();
        for path in mounted_paths.iter().filter(|p| matches_path(p)) {
            paths.insert(normalize_virtual_path(path).map_err(|e| e.to_string())?);
        }
        let mut entries = BTreeMap::<AssetGuid, Vec<GuidAssetEntry<M>>>::new();
        for relative in paths {
            let meta = vfs.read_shared_bytes(&format!("{relative}.meta")).map_err(|e| e.to_string())
                .and_then(|bytes| AssetMeta::parse_bytes(&bytes).map_err(|e| e.to_string()));
            match meta {
                Ok(meta) => entries.entry(meta.guid).or_default().push(GuidAssetEntry {
                    path: PathBuf::from(&relative), relative, meta: map_meta(meta),
                }),
                Err(error) => tracing::debug!(%relative, %error, "Invalid or missing VFS {label} sidecar"),
            }
        }
        Ok(Self { entries })
    }

    pub(crate) fn lookup(&self, guid: AssetGuid) -> GuidLookup<'_, M> {
        match self.entries.get(&guid).map(Vec::as_slice) {
            Some([entry]) => GuidLookup::Unique(entry),
            Some(list) => GuidLookup::Duplicate(list),
            None => GuidLookup::Missing,
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&AssetGuid, &[GuidAssetEntry<M>])> {
        self.entries.iter().map(|(guid, list)| (guid, list.as_slice()))
    }
    pub(crate) fn len(&self) -> usize { self.entries.len() }
    pub(crate) fn is_empty(&self) -> bool { self.entries.is_empty() }
}

impl GuidAssetIndex<ImporterKind> {
    pub(crate) fn resolve_importer(&self, guid: AssetGuid, expected: ImporterKind, label: &str) -> Result<&Path, String> {
        match self.lookup(guid) {
            GuidLookup::Unique(s) if s.meta == expected => Ok(&s.path),
            GuidLookup::Unique(s) => Err(format!("{label} {guid} has importer {:?}, expected {expected:?}: {}", s.meta, s.relative)),
            GuidLookup::Duplicate(paths) => Err(format!("duplicate {label} GUID {guid}: {}", join_relatives(paths))),
            GuidLookup::Missing => Err(format!("missing {label} asset or sidecar: {guid}")),
        }
    }
}

pub(crate) fn join_relatives<M>(entries: &[GuidAssetEntry<M>]) -> String {
    entries.iter().map(|e| e.relative.as_str()).collect::<Vec<_>>().join(", ")
}

pub(crate) fn scan_table_sources<S>(files: Vec<(String, PathBuf)>, read: impl Fn(&str, &Path) -> Result<S, AssetError>, path_of: impl Fn(&S) -> &str, label: &str) -> Vec<S> {
    let mut sources = Vec::new();
    for (relative, path) in files {
        match read(&relative, &path) {
            Ok(source) => sources.push(source),
            Err(error) => tracing::warn!(asset = %relative, %error, "{label} import failed"),
        }
    }
    sources.sort_by(|a, b| path_of(a).cmp(path_of(b)));
    sources
}

pub(crate) fn resolve_table_source<'a, S>(sources: &'a [S], guid: Option<AssetGuid>, path: &str, guid_of: impl Fn(&S) -> AssetGuid, path_of: impl Fn(&S) -> &str) -> Option<&'a S> {
    if let Some(guid) = guid.filter(|g| !g.is_zero()) {
        let mut matches = sources.iter().filter(|s| guid_of(s) == guid);
        if let Some(first) = matches.next() { return matches.next().is_none().then_some(first); }
    }
    let target = path.replace('\\', "/");
    sources.iter().find(|s| path_of(s) == target)
}
