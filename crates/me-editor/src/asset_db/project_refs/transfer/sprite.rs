use super::disk;
use me_asset::{AssetMeta, ImporterKind, SpriteImportSettings};
use me_base::AssetGuid;
use std::path::Path;

pub(super) fn supports(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "tga" | "webp"))
}

fn typed_sidecar(path: &Path, remaining: &mut u64) -> Result<Option<AssetMeta>, String> {
    let bytes = disk::read_document(&AssetMeta::sidecar_path(path), remaining)?;
    // Discovery has validated the sidecar identity, including GUID-only formats.
    Ok(AssetMeta::parse_bytes(&bytes).ok())
}

pub(super) fn settings(path: &Path, guid: AssetGuid, remaining: &mut u64) -> Result<Option<SpriteImportSettings>, String> {
    if !supports(path) { return Ok(None); }
    let Some(meta) = typed_sidecar(path, remaining)? else { return Ok(Some(SpriteImportSettings::default())); };
    if meta.guid != guid { return Err("Sprite identity changed during the scan".into()); }
    Ok((meta.importer == ImporterKind::Sprite).then_some(meta.sprite))
}

pub(super) fn visit(path: &Path, remaining: &mut u64, emit: impl FnOnce(Option<AssetGuid>, &str, &mut u64) -> Result<(), String>) -> Result<(), String> {
    let Some(meta) = typed_sidecar(path, remaining)? else { return Ok(()); };
    if meta.importer != ImporterKind::Sprite || meta.sprite.is_normal_unpaired() { return Ok(()); }
    if let Some(guid) = meta.sprite.normal_map_guid {
        if guid.is_zero() || guid == meta.guid { return Err(format!("Unresolved Sprite normal map · invalid GUID {guid}")); }
        return emit(Some(guid), "", remaining);
    }
    let hint = me_project::relative_path(Path::new(meta.sprite.normal_map_path.trim()))
        .map_err(|err| format!("Unresolved Sprite normal map · {err}"))?;
    emit(None, &hint.to_string_lossy().replace('\\', "/"), remaining)
}

pub(super) fn check_target(path: &Path, remaining: &mut u64) -> Result<(), String> {
    if !supports(path) || typed_sidecar(path, remaining)?.is_some_and(|meta| meta.importer != ImporterKind::Sprite) {
        return Err("Unresolved Sprite normal map · expected a Sprite texture".into());
    }
    Ok(())
}
