//! Read-only validation of an Atlas authoring candidate.

use super::{SourceHashCache, SpriteAtlas, invalid, packing, prepare, read_authors};
use crate::{AssetError, AssetMeta, ImporterKind, SpriteAssetIndex};
use std::path::Path;

/// Resolve an unsaved Atlas using the same preparation and packing rules as publication.
pub fn validate_atlas_draft(project: &Path, path: &Path, author: &SpriteAtlas, pack: bool) -> Result<(), AssetError> {
    author.validate_parameters()?;
    let relative = path.strip_prefix(project).unwrap_or(path).to_string_lossy().replace('\\', "/");
    let meta = AssetMeta::read(path, &relative, ImporterKind::SpriteAtlas)
        .map_err(|err| invalid(format!("{relative}: read Atlas sidecar: {err}")))?;
    if meta.importer != ImporterKind::SpriteAtlas || meta.guid.is_zero() {
        return Err(invalid(format!("{relative}: sidecar requires a nonzero GUID and SpriteAtlas importer")));
    }
    let (authors, warnings) = read_authors(project)?;
    if let Some(warning) = warnings.iter().find(|warning| warning.starts_with("duplicate Atlas GUID") && warning.contains(&meta.guid.to_string())) {
        return Err(invalid(warning));
    }
    if author.entries.is_empty() && !pack { return Ok(()); }
    if pack && let Some(warning) = warnings.iter().find(|warning| !warning.starts_with(&format!("{relative}:"))) {
        return Err(invalid(warning));
    }
    let index = SpriteAssetIndex::scan(project)?;
    let mut hash_cache = SourceHashCache::new();
    let prepared = prepare(project, &index, meta.guid, author, &mut hash_cache)?;
    for (guid, (other, other_path)) in authors {
        if guid == meta.guid { continue; }
        let other = match prepare(project, &index, guid, &other, &mut hash_cache) {
            Ok(other) => other,
            Err(err) if pack => return Err(invalid(format!("{other_path} ({guid}): {err}"))),
            Err(_) => continue,
        };
        if let Some(key) = other.entries.keys().find(|key| prepared.entries.contains_key(key)) {
            let source = index.resolve(Some(key.guid), "")?;
            return Err(invalid(format!("Ownership conflict: {} / Sprite GUID {} slice #{} belongs to both {relative} ({}) and {other_path} ({guid})",
                source.relative, key.guid, key.slice_id, meta.guid)));
        }
    }
    if pack { packing::validate_layout(&prepared)?; }
    Ok(())
}
