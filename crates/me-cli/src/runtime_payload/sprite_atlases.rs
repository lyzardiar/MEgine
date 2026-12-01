//! Stage only the published generations needed by the runtime Sprite closure.

use super::copy_file;
use crate::cook::CookSummary;
use me_asset::{SpriteAssetIndex, SpriteAtlasCatalog, SpriteKey};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

// Match the published me-asset RON index so the package can retain the original generations.
#[derive(Deserialize, Serialize)]
struct PublishedCatalog {
    magic: String,
    schema_version: u32,
    atlases: Vec<PublishedAtlas>,
}

#[derive(Deserialize, Serialize)]
struct PublishedAtlas {
    guid: AssetGuid,
    content_key: String,
    generation: String,
}

pub(super) fn extend_payload(project: &Path, output: &Path, sprites: &SpriteAssetIndex, sprite_keys: &BTreeSet<SpriteKey>,
    summary: &CookSummary, sources: &mut BTreeSet<String>) -> Result<Option<(PathBuf, String)>, String>
{
    let normal_keys: Vec<_> = sprite_keys.iter().filter_map(|&key| summary.sprite_normals.extend_payload(key, sources)).collect();
    if summary.sprite_atlases_cooked == 0 { return Ok(None); }
    let catalog = SpriteAtlasCatalog::open(project, sprites).map_err(|err| err.to_string())?;
    let mut selected: BTreeSet<_> = sprite_keys.iter().copied().chain(normal_keys).filter_map(|key| catalog.lookup(key).map(|(manifest, _)| manifest.atlas_guid)).collect();
    // Tile packages already stage the full atlas authoring closure.
    selected.extend(summary.atlas_authors.iter().filter(|(_, path)| summary.tile_payload.contains(*path)).map(|(&guid, _)| guid));
    let mut pending: Vec<_> = selected.iter().copied().collect();
    while let Some(guid) = pending.pop() {
        let Some(manifest) = catalog.manifest(guid) else { continue; };
        for entry in &manifest.entries {
            if let Some(key) = summary.sprite_normals.extend_payload(entry.key, sources)
                && let Some((normal_atlas, _)) = catalog.lookup(key) && selected.insert(normal_atlas.atlas_guid)
            {
                pending.push(normal_atlas.atlas_guid);
            }
        }
    }
    if selected.is_empty() { return Ok(None); }

    let input_index = SpriteAtlasCatalog::index_path(project);
    let output_index = SpriteAtlasCatalog::index_path(output);
    let atlas_error = |err| format!("{}: {err}", input_index.display());
    let text = std::fs::read_to_string(&input_index).map_err(|err| atlas_error(err.to_string()))?;
    let mut published: PublishedCatalog = ron::from_str(&text).map_err(|err| atlas_error(err.to_string()))?;
    published.atlases.retain(|entry| selected.contains(&entry.guid));
    for guid in selected {
        let manifest = catalog.manifest(guid).filter(|_| catalog.is_current(guid)).ok_or_else(|| atlas_error(format!("atlas {guid} is stale")))?;
        let published_generation = catalog.generation(guid).ok_or_else(|| atlas_error(format!("missing atlas generation {guid}")))?;
        if !published.atlases.iter().any(|entry| entry.guid == guid && entry.generation == published_generation && entry.content_key == manifest.content_key) {
            return Err(atlas_error(format!("atlas {guid} changed during packaging")));
        }
        let author = summary.atlas_authors.get(&guid).ok_or_else(|| atlas_error(format!("missing atlas author asset {guid}")))?;
        sources.insert(author.clone());
        for entry in &manifest.entries {
            let source = sprites.resolve(Some(entry.key.guid), "").map_err(|err| format!("{author}: {err}"))?;
            sources.insert(source.relative.clone());
        }
        let output_generation = output_index.parent().expect("catalog has a parent").join("generations").join(published_generation);
        let first_page = catalog.page_path(manifest, 0).ok_or_else(|| format!("{author}: missing published first page"))?;
        let input_generation = first_page.parent().expect("published page has a generation directory");
        copy_file(&input_generation.join("manifest.ron"), &output_generation.join("manifest.ron"))?;
        for page in &manifest.pages {
            let path = catalog.page_path(manifest, page.page_index).ok_or_else(|| format!("{author}: missing published page {}", page.page_index))?;
            let filename = path.file_name().expect("published page has a filename");
            copy_file(&path, &output_generation.join(filename))?;
        }
    }
    let text = ron::ser::to_string(&published).map_err(|err| atlas_error(err.to_string()))?;
    Ok(Some((output_index, text)))
}
