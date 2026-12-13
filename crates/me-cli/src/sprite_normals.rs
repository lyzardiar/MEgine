//! Cook-time Sprite normal validation and runtime dependency staging.

use me_asset::{SpriteAssetIndex, SpriteKey, SpriteNormalIssue, SpriteNormalMissingReason};
use me_base::AssetGuid;
use std::collections::{BTreeMap, BTreeSet};

mod authored;
mod payload;
pub(crate) use authored::{AuthoredSprites, Collection};
pub(crate) use payload::SpritePayload;

#[derive(Clone, Debug, Default)]
pub(crate) struct SpriteNormals {
    paired: BTreeMap<AssetGuid, (AssetGuid, String)>,
    owners: BTreeMap<AssetGuid, BTreeSet<String>>,
    rejected_sources: BTreeMap<AssetGuid, String>,
    pub(crate) broken_sources: BTreeMap<String, AssetGuid>,
    pub(crate) skip_generic: BTreeSet<String>,
    pub(crate) unavailable: BTreeSet<(Option<AssetGuid>, String)>,
    issues: Vec<(AssetGuid, String, SpriteNormalIssue)>,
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
                Err(mut issue) => {
                    if let SpriteNormalIssue::ColorSpaceMismatch { normal_guid, normal_path } = &issue
                        && let Ok(source) = sprites.resolve(Some(*normal_guid), "")
                        && let Err(error) = std::fs::read(&source.path)
                            .map_err(me_asset::AssetError::from)
                            .and_then(|bytes| me_asset::decode_source_image(&source.path, &bytes).map_err(Into::into))
                    {
                        issue = SpriteNormalIssue::Missing { normal_guid: Some(*normal_guid), normal_path: normal_path.clone(), reason: SpriteNormalMissingReason::Decode(error.to_string()) };
                    }
                    let path = issue.normal_path();
                    match &issue {
                        SpriteNormalIssue::Missing { normal_guid: Some(normal_guid), reason: SpriteNormalMissingReason::Decode(_), .. } => {
                            normals.broken_sources.insert(path.to_owned(), *normal_guid);
                            normals.unavailable.insert((Some(*normal_guid), path.to_owned()));
                        }
                        SpriteNormalIssue::Missing { normal_guid, reason: SpriteNormalMissingReason::Importer(_) | SpriteNormalMissingReason::Source(_), .. } => {
                            normals.skip_generic.insert(path.to_owned());
                            normals.unavailable.insert((*normal_guid, path.to_owned()));
                        }
                        SpriteNormalIssue::ColorSpaceMismatch { .. } | SpriteNormalIssue::SizeMismatch { .. } => {
                            normals.rejected_sources.insert(guid, path.to_owned());
                        }
                        _ => {}
                    }
                    normals.issues.push((guid, albedo.relative.clone(), issue));
                }
            }
        }
        normals
    }

    pub(crate) fn report(&self) {
        for (guid, albedo, issue) in &self.issues {
            tracing::warn!(albedo_guid = %guid, albedo_path = %albedo, normal_guid = ?issue.normal_guid(), normal_path = issue.normal_path(), "{issue}; flat fallback");
        }
    }

    fn include(&self, key: SpriteKey, sources: &mut BTreeSet<String>) -> Option<SpriteKey> {
        if let Some(owners) = self.owners.get(&key.guid) { sources.extend(owners.iter().cloned()); }
        if let Some(path) = self.rejected_sources.get(&key.guid) { sources.insert(path.clone()); }
        let (guid, path) = self.paired.get(&key.guid)?;
        sources.insert(path.clone());
        Some(SpriteKey { guid: *guid, slice_id: key.slice_id })
    }
}
