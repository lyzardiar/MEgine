//! Cook-time Sprite normal classification and original source payloads.

use me_asset::{SpriteAssetIndex, SpriteKey, SpriteNormalIssue, SpriteNormalMissingReason};
use me_base::AssetGuid;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub(crate) struct SpriteNormals {
    paired: BTreeMap<AssetGuid, (AssetGuid, String)>,
    owners: BTreeMap<AssetGuid, BTreeSet<String>>,
    // Keeping readable Sprite sources preserves their diagnostic on a packaged Player.
    rejected_sources: BTreeMap<AssetGuid, String>,
    pub(crate) broken_sources: BTreeSet<String>,
    pub(crate) skip_generic: BTreeSet<String>,
}

impl SpriteNormals {
    pub(crate) fn collect(sprites: &SpriteAssetIndex) -> Self {
        let mut normals = Self::default();
        for albedo in sprites.iter() {
            let guid = albedo.meta.guid;
            if albedo.meta.sprite.is_normal_unpaired() || sprites.resolve(Some(guid), "").is_err() { continue; }
            match sprites.resolve_normal_pair(SpriteKey { guid, slice_id: 0 }) {
                Ok(Some(pair)) => {
                    normals.paired.insert(guid, (pair.key.guid, pair.source.relative.clone()));
                    normals.owners.entry(pair.key.guid).or_default().insert(albedo.relative.clone());
                }
                Ok(None) | Err(SpriteNormalIssue::Missing { reason: SpriteNormalMissingReason::Albedo(_), .. }) => {}
                Err(issue) => {
                    let path = issue.normal_path();
                    match &issue {
                        SpriteNormalIssue::Missing { reason: SpriteNormalMissingReason::Decode(_), .. } => {
                            normals.broken_sources.insert(path.to_owned());
                        }
                        SpriteNormalIssue::Missing { reason: SpriteNormalMissingReason::Importer(_) | SpriteNormalMissingReason::Source(_), .. } => {
                            normals.skip_generic.insert(path.to_owned());
                        }
                        SpriteNormalIssue::ColorSpaceMismatch { .. } | SpriteNormalIssue::SizeMismatch { .. } => {
                            normals.rejected_sources.insert(guid, path.to_owned());
                        }
                        _ => {}
                    }
                    tracing::warn!(albedo_guid = %guid, albedo_path = %albedo.relative, normal_guid = ?issue.normal_guid(), normal_path = path, "{issue}; flat fallback");
                }
            }
        }
        normals
    }

    pub(crate) fn extend_payload(&self, key: SpriteKey, sources: &mut BTreeSet<String>) -> Option<SpriteKey> {
        if let Some(owners) = self.owners.get(&key.guid) {
            // Atlas generations can derive a normal's slices from albedos outside their author folder.
            sources.extend(owners.iter().cloned());
        }
        if let Some(path) = self.rejected_sources.get(&key.guid) { sources.insert(path.clone()); }
        let (guid, path) = self.paired.get(&key.guid)?;
        sources.insert(path.clone());
        Some(SpriteKey { guid: *guid, slice_id: key.slice_id })
    }
}
