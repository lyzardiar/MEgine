#![cfg_attr(not(feature = "ron-format"), allow(dead_code, unused_imports))]
use super::{NavMeshAssetError, NavMeshAssetIndex, NavMeshAssetSource, Storage, NAVMESH_SUFFIX, checked_path, duplicate};
use crate::{AssetMeta, ImporterKind, file};
use me_base::AssetGuid;
use me_nav::{NavMeshArchiveV1, NavMeshFormatError};
use std::{fs, io, path::Path};

fn safe_name(name: &str, fallback: &str) -> String {
    let name: String = name.trim().chars().take(48).map(|c| {
        if c.is_whitespace() || c.is_control() || "<>:\"/\\|?*.".contains(c) { '_' } else { c }
    }).collect();
    if name.is_empty() { fallback.into() }
    else if me_base::fs_safe::is_windows_reserved_device_name(&name) { format!("_{}", name.chars().take(47).collect::<String>()) }
    else { name }
}

pub fn default_navmesh_path(scene: &str, entity: &str) -> String {
    format!("assets/NavMeshes/{}_{}{NAVMESH_SUFFIX}", safe_name(scene, "Untitled"), safe_name(entity, "Surface"))
}

#[cfg(feature = "ron-format")]
#[derive(Debug, thiserror::Error)]
pub enum NavMeshPublishError {
    #[error(transparent)]
    Asset(#[from] NavMeshAssetError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Archive(#[from] NavMeshFormatError),
    #[error(transparent)]
    Metadata(#[from] ron::Error),
}

/// Publish to an existing identity or allocate a new path. Successful rebakes
/// with an existing sidecar leave every byte of that sidecar intact.
#[cfg(feature = "ron-format")]
pub fn publish_navmesh(project: &Path, saved_guid: Option<AssetGuid>, saved_path: &str, scene: &str, entity: &str, stable_id: u64,
    archive: &NavMeshArchiveV1) -> Result<(AssetGuid, String), NavMeshPublishError> {
    publish(project, saved_guid, saved_path, scene, entity, stable_id, archive, false)
}

#[cfg(feature = "ron-format")]
pub fn repair_navmesh(project: &Path, guid: AssetGuid, path: &str, archive: &NavMeshArchiveV1) -> Result<(AssetGuid, String), NavMeshPublishError> {
    publish(project, Some(guid), path, "", "", 0, archive, true)
}

/// Reuse an identical bound asset, or publish a fresh pair without replacing either file.
#[cfg(feature = "ron-format")]
pub fn publish_navmesh_revision(project: &Path, saved_guid: Option<AssetGuid>, saved_path: &str, scene: &str, entity: &str,
    archive: &NavMeshArchiveV1) -> Result<(AssetGuid, String), NavMeshPublishError> {
    let _publish = PUBLISH.lock();
    let index = NavMeshAssetIndex::scan(project)?;
    let binary = me_nav::encode_navmesh(archive)?;
    let saved_guid = saved_guid.filter(|guid| !guid.is_zero());
    if let Ok(Some(source)) = index.resolve(saved_guid, saved_path)
        && saved_guid.is_none_or(|guid| guid == source.guid)
        && (source.binary.as_ref() == binary.as_slice() || !source.binary.starts_with(me_nav::NAVMESH_BIN_MAGIC)
            && source.decode().is_ok_and(|previous| me_nav::encode_navmesh(&previous).is_ok_and(|geometry| geometry == binary)))
    {
        return Ok((source.guid, source.path));
    }
    publish_revision_pair(&index, scene, entity, saved_guid.is_none() && saved_path.is_empty(), &binary)
}

/// Publish a changed area table as a new asset while the exact source remains current.
#[cfg(feature = "ron-format")]
pub fn publish_navmesh_area_revision(project: &Path, source: &NavMeshAssetSource, scene: &str, entity: &str, areas: &[u8])
    -> Result<(AssetGuid, String), NavMeshPublishError> {
    let (archive, previous) = me_nav::decode_navmesh_with_areas(&source.binary)?;
    let binary = (previous.as_slice() != areas).then(|| me_nav::encode_navmesh_with_areas(&archive, areas)).transpose()?;
    let _publish = PUBLISH.lock();
    let index = NavMeshAssetIndex::scan(project)?;
    let current = index.resolve(Some(source.guid), &source.path)?
        .filter(|current| current.guid == source.guid && current.path == source.path
            && current.binary == source.binary && current.sidecar == source.sidecar)
        .ok_or_else(|| NavMeshAssetError::CorruptNavMesh(format!("{}: navigation asset changed since it was loaded", source.path)))?;
    if index.read(&format!("{}.meta", current.path))? != source.sidecar {
        return Err(NavMeshAssetError::CorruptNavMesh(format!("{}: navigation sidecar changed during publication", current.path)).into());
    }
    let Some(binary) = binary else { return Ok((current.guid, current.path)); };
    publish_revision_pair(&index, scene, entity, false, &binary)
}

#[cfg(feature = "ron-format")]
fn publish_revision_pair(index: &NavMeshAssetIndex, scene: &str, entity: &str, mut use_base: bool, binary: &[u8])
    -> Result<(AssetGuid, String), NavMeshPublishError> {
    let Storage::Native(root) = &index.storage else { unreachable!() };
    // Leave room for the GUID suffix even when scene and entity names use multibyte characters.
    let base = format!("assets/NavMeshes/{:.20}_{:.20}{NAVMESH_SUFFIX}", safe_name(scene, "Untitled"), safe_name(entity, "Surface"));
    let stem = base.strip_suffix(NAVMESH_SUFFIX).expect("generated suffix");
    loop {
        let guid = AssetGuid::from_hash(file::unique_name().as_bytes());
        if index.by_guid.contains_key(&guid) { continue; }
        let path = if use_base { base.clone() } else { format!("{stem}_{guid}{NAVMESH_SUFFIX}") };
        use_base = false;
        let sidecar_path = format!("{path}.meta");
        let full = checked_path(root, &path)?;
        let sidecar = checked_path(root, &sidecar_path)?;
        if full.exists() || sidecar.exists() { continue; }
        let mut meta = AssetMeta::for_path(&path, ImporterKind::NavMesh3D);
        meta.guid = guid;
        let metadata = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default())?;
        if let Some(parent) = full.parent() { fs::create_dir_all(parent)?; }
        checked_path(root, &path)?;
        checked_path(root, &sidecar_path)?;
        match file::publish_pair(&full, binary, &sidecar, metadata.as_bytes()) {
            Ok(()) => return Ok((guid, path)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
}

#[cfg(feature = "ron-format")]
static PUBLISH: parking_lot::Mutex<()> = parking_lot::const_mutex(());

#[cfg(feature = "ron-format")]
fn publish(project: &Path, saved_guid: Option<AssetGuid>, saved_path: &str, scene: &str, entity: &str, stable_id: u64,
    archive: &NavMeshArchiveV1, repair: bool) -> Result<(AssetGuid, String), NavMeshPublishError> {
    let _publish = PUBLISH.lock();
    let index = NavMeshAssetIndex::scan(project)?;
    let Storage::Native(root) = &index.storage else { unreachable!() };
    let occupied = |path: &str| -> io::Result<bool> {
        Ok(checked_path(root, path)?.exists() || checked_path(root, &format!("{path}.meta"))?.exists())
    };
    let saved_guid = saved_guid.filter(|guid| !guid.is_zero());
    let path = if saved_path.is_empty() && saved_guid.is_none() {
        let base = default_navmesh_path(scene, entity);
        if occupied(&base)? {
            let stem = base.strip_suffix(NAVMESH_SUFFIX).expect("generated suffix");
            let path = format!("{stem}_{stable_id}{NAVMESH_SUFFIX}");
            if occupied(&path)? { return Err(io::Error::new(io::ErrorKind::AlreadyExists, path).into()); }
            path
        } else { base }
    } else {
        index.binding_path(saved_guid, saved_path)?.0
    };
    let indexed_meta = index.sidecars.get(&path);
    let repair_sidecar = if repair {
        let Some((_, bytes)) = indexed_meta.and_then(|meta| meta.as_ref().ok())
            .filter(|(meta, _)| Some(meta.guid) == saved_guid && path == saved_path) else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Play repair requires the original navigation path and matching sidecar GUID").into());
        };
        Some(bytes)
    } else { None };
    let binary = me_nav::encode_navmesh(archive)?;
    let full = checked_path(root, &path)?;
    let sidecar_relative = format!("{path}.meta");
    let sidecar = checked_path(root, &sidecar_relative)?;
    let guard = || {
        checked_path(root, &path)?;
        checked_path(root, &sidecar_relative)?;
        if let Some(bytes) = repair_sidecar && fs::read(&sidecar)?.as_slice() != bytes.as_ref() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Navigation sidecar changed during Play repair"));
        }
        Ok(())
    };
    let guid = if let Some(meta) = indexed_meta {
        let (meta, _) = meta.as_ref().map_err(Clone::clone)?;
        if index.by_guid[&meta.guid].len() != 1 { return Err(duplicate(meta.guid).into()); }
        file::atomic_replace(&full, &binary, guard)?;
        meta.guid
    } else {
        let mut meta = AssetMeta::for_path(&path, ImporterKind::NavMesh3D);
        meta.guid = saved_guid.unwrap_or_else(|| loop {
            let guid = AssetGuid::from_hash(file::unique_name().as_bytes());
            if !index.by_guid.contains_key(&guid) { break guid; }
        });
        let metadata = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default())?;
        if let Some(parent) = full.parent() { fs::create_dir_all(parent)?; }
        guard()?;
        if full.exists() {
            // Repair a binary with no sidecar without losing the existing binary on error.
            let staged = sidecar.with_file_name(format!(".navmesh-{}.tmp", file::unique_name()));
            file::atomic_replace(&staged, metadata.as_bytes(), guard)?;
            let linked = fs::hard_link(&staged, &sidecar);
            let _ = fs::remove_file(staged);
            linked?;
            if let Err(error) = file::atomic_replace(&full, &binary, guard) {
                fs::remove_file(&sidecar)?;
                return Err(error.into());
            }
        } else {
            file::publish_pair(&full, &binary, &sidecar, metadata.as_bytes())?;
        }
        meta.guid
    };
    Ok((guid, path))
}
