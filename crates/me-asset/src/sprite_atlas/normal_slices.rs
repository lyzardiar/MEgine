use super::{SourceContent, SpriteAtlasNormalSummary, invalid};
use crate::{AssetError, SpriteAssetIndex, SpriteKey, SpriteMode, SpriteRegion};
use me_base::AssetGuid;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct DerivedNormalSlices {
    pub entries: BTreeMap<SpriteKey, SpriteRegion>,
    pub summary: SpriteAtlasNormalSummary,
}

pub(super) fn derive(index: &SpriteAssetIndex, sources: &BTreeMap<AssetGuid, SourceContent>) -> Result<DerivedNormalSlices, AssetError> {
    if !sources.values().any(|source| !source.srgb) { return Ok(DerivedNormalSlices::default()); }

    let mut origins = BTreeMap::<SpriteKey, &str>::new();
    let mut entries = BTreeMap::<SpriteKey, SpriteRegion>::new();
    let mut paired = BTreeSet::new();
    let mut decoded_sizes = BTreeMap::new();
    for albedo in index.iter() {
        let settings = &albedo.meta.sprite;
        if settings.is_normal_unpaired() || albedo.meta.guid.is_zero() { continue; }
        if settings.normal_map_guid.is_some_and(|guid| !sources.contains_key(&guid)) { continue; }
        let Ok(Some(normal)) = index.normal_source_for(albedo, settings) else { continue };
        let normal_guid = normal.meta.guid;
        let Some(content) = sources.get(&normal_guid).filter(|source| !source.srgb) else { continue };
        if index.resolve(Some(albedo.meta.guid), "").is_err() { continue; }
        let Ok(size) = sources.get(&albedo.meta.guid).map_or_else(|| albedo.dimensions(), |source| Ok(source.size)) else { continue };
        let Ok(region) = settings.region(size, 0) else { continue };
        let pair = SpriteAssetIndex::validate_normal_pair(normal, 0, size, region, || {
            let decoded = decoded_sizes.entry(normal_guid).or_insert_with(|| {
                let image = crate::decode_source_image(&content.path, &content.bytes)?.into_rgba8();
                Ok::<_, image::ImageError>([image.width(), image.height()])
            });
            decoded.as_ref().copied().map_err(|err| AssetError::InvalidSprite(err.to_string()))
        });
        if pair.is_err() || settings.validate_slices(size).is_err() { continue; }
        paired.insert(normal_guid);
        // Automatic atlas membership uses a stable GUID. Manual slices retain their own layout.
        if settings.mode != SpriteMode::Multiple || settings.normal_map_guid != Some(normal_guid) || !normal.meta.sprite.slices.is_empty() { continue; }

        let normal_region = normal.meta.sprite.region(content.size, 0)?;
        for slice in &settings.slices {
            let key = SpriteKey { guid: normal_guid, slice_id: slice.id };
            if let Some(previous) = entries.get(&key) {
                if previous.rect_px != slice.rect_px {
                    return Err(invalid(format!("Normal {} slice #{} has conflicting rectangles {:?} from {} and {:?} from {}",
                        normal.relative, slice.id, previous.rect_px, origins[&key], slice.rect_px, albedo.relative)));
                }
            } else {
                origins.insert(key, &albedo.relative);
                entries.insert(key, SpriteRegion { rect_px: slice.rect_px, border: [0.0; 4], ..normal_region });
            }
        }
    }

    let summary = SpriteAtlasNormalSummary { paired_normal_textures: paired.len(), derived_slices: entries.len() };
    Ok(DerivedNormalSlices { entries, summary })
}

pub(super) fn hash_binding(hasher: &mut blake3::Hasher, index: &SpriteAssetIndex, guid: AssetGuid) -> Result<(), AssetError> {
    let settings = &index.resolve(Some(guid), "")?.meta.sprite;
    if settings.is_normal_unpaired() { return Ok(()); }
    hasher.update(b"ME-SpriteAtlas-NormalBinding-1");
    hasher.update(guid.as_bytes());
    if let Some(normal_guid) = settings.normal_map_guid {
        hasher.update(b"G");
        hasher.update(normal_guid.as_bytes());
    } else {
        let hint = settings.normal_map_path.trim();
        let path = index.path_hint(hint).ok().flatten();
        let path = path.as_deref().unwrap_or(hint);
        hasher.update(b"P");
        hasher.update(&(path.len() as u64).to_le_bytes());
        hasher.update(path.as_bytes());
    }
    Ok(())
}
