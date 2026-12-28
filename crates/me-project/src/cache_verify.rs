#![cfg_attr(not(feature = "ron-format"), allow(dead_code, unused_imports))]
#[cfg(feature = "ron-format")]
use crate::cache_inspect::read_ron;
use crate::{ProjectError, Result, cache_inspect::{CacheInspectionReport, CacheSubcategoryKind, inspect_resolved_cache}, cache_paths::*};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, io::Read, path::Path};

pub const COOK_RECEIPT_PREFIX: &str = "MENGINE_HUB_COOK ";

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CacheCookReceipt {
    pub textures_cooked: usize,
    pub meshes_cooked: usize,
    pub sprite_atlases_cooked: usize,
    pub sprite_atlas_pages: usize,
}

#[derive(Deserialize)]
struct Catalog { magic: String, schema_version: u32, atlases: Vec<Atlas> }

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd, Deserialize)]
struct AtlasGuid([u8; 16]);

#[derive(Deserialize)]
struct Atlas { guid: AtlasGuid, content_key: String, generation: String }

#[derive(Deserialize)]
struct Manifest { magic: String, schema_version: u32, atlas_guid: AtlasGuid, content_key: String, pages: Vec<Page> }

#[derive(Deserialize)]
struct Page { page_index: u32 }

#[cfg(feature = "ron-format")]
pub fn verify_rebuilt_cache(root: &Path, cooked: CacheCookReceipt) -> Result<CacheInspectionReport> {
    let report = inspect_resolved_cache(root);
    let cache = root.join("Library/Cache");
    let error = |message| ProjectError::at("InvalidRebuiltCache", &cache, message);
    if !report.reparse_violations.is_empty() || !report.io_errors.is_empty()
        || report.subcategories.iter().any(|class| class.dirty_file_count != 0)
    {
        return Err(error("rebuilt cache contains blocked or incomplete entries"));
    }
    let cooked_entries = report.subcategories.iter().find(|class| class.kind == CacheSubcategoryKind::CookedAssets).unwrap().valid_entry_count;
    if (cooked.textures_cooked != 0 || cooked.meshes_cooked != 0) && cooked_entries == 0 {
        return Err(error("Cook reported assets without writing a cooked entry"));
    }
    if metadata(&cache).map_err(|err| invalid(&cache, err))?.is_some() {
        let mut dirs = vec![cache.clone()];
        while let Some(dir) = dirs.pop() {
            for path in entries(&dir).map_err(|err| invalid(&dir, err))? {
                let meta = fs::symlink_metadata(&path).map_err(|err| invalid(&path, err))?;
                if is_reparse_or_symlink(&meta) || path.file_name().unwrap().to_string_lossy().starts_with(".stage-") {
                    return Err(invalid(&path, "blocked or incomplete entry"));
                }
                if meta.is_dir() { dirs.push(path); }
                else if path.extension().is_some_and(|ext| ext == "mcook") {
                    let mut header = [0; 44];
                    fs::File::open(&path).and_then(|mut file| file.read_exact(&mut header)).map_err(|err| invalid(&path, err))?;
                    if &header[..8] != b"MECOOK02" { return Err(invalid(&path, "invalid MECOOK02 header")); }
                }
            }
        }
    }
    verify_atlases(&cache.join("sprite-atlas"), cooked)?;
    Ok(report)
}

#[cfg(feature = "ron-format")]
fn verify_atlases(root: &Path, cooked: CacheCookReceipt) -> Result<()> {
    let catalog_path = root.join("catalog.ron");
    let catalog = if metadata(&catalog_path).map_err(|err| invalid(&catalog_path, err))?.is_some() {
        let catalog = read_ron::<Catalog>(&catalog_path).map_err(|err| invalid(&catalog_path, err))?
            .ok_or_else(|| invalid(&catalog_path, "invalid atlas catalog RON"))?;
        if catalog.magic != "ME-SPRITE-ATLAS-CATALOG" || catalog.schema_version != 1 {
            return Err(invalid(&catalog_path, "invalid atlas catalog header"));
        }
        catalog.atlases
    } else { Vec::new() };
    if catalog.len() != cooked.sprite_atlases_cooked { return Err(invalid(&catalog_path, "atlas count differs from Cook")); }

    let generations = root.join("generations");
    let mut published = BTreeSet::new();
    let mut guids = BTreeSet::new();
    let mut pages = 0;
    for atlas in catalog {
        if atlas.generation.is_empty() || !atlas.generation.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
            || atlas.guid.0 == [0; 16] || !guids.insert(atlas.guid) || !published.insert(atlas.generation.clone().into())
        {
            return Err(invalid(&catalog_path, "invalid or duplicate atlas generation"));
        }
        let dir = generations.join(atlas.generation);
        let manifest_path = dir.join("manifest.ron");
        let manifest = read_ron::<Manifest>(&manifest_path).map_err(|err| invalid(&manifest_path, err))?
            .ok_or_else(|| invalid(&manifest_path, "invalid atlas manifest RON"))?;
        if manifest.magic != "ME-SPRITE-ATLAS" || manifest.schema_version != 1 || manifest.atlas_guid != atlas.guid
            || manifest.content_key != atlas.content_key || manifest.pages.is_empty()
        {
            return Err(invalid(&manifest_path, "atlas manifest does not match catalog"));
        }
        let mut expected = BTreeSet::from(["manifest.ron".into()]);
        for (index, page) in manifest.pages.into_iter().enumerate() {
            if page.page_index >= 64 || page.page_index as usize != index {
                return Err(invalid(&manifest_path, "invalid or duplicate atlas page"));
            }
            let leaf = format!("page-{:02}.mcook", page.page_index);
            let path = dir.join(&leaf);
            let meta = fs::symlink_metadata(&path).map_err(|err| invalid(&path, err))?;
            if !meta.is_file() || is_reparse_or_symlink(&meta) { return Err(invalid(&path, "atlas page is not a regular file")); }
            expected.insert(leaf.into());
            pages += 1;
        }
        if children(&dir)? != expected { return Err(invalid(&dir, "atlas pages differ from manifest")); }
    }
    if pages != cooked.sprite_atlas_pages || children(&generations)? != published {
        return Err(invalid(&generations, "atlas page count differs from Cook or generations remain unreferenced"));
    }
    Ok(())
}

fn children(path: &Path) -> Result<BTreeSet<std::ffi::OsString>> {
    if metadata(path).map_err(|err| invalid(path, err))?.is_none() { return Ok(BTreeSet::new()); }
    Ok(entries(path).map_err(|err| invalid(path, err))?.into_iter().map(|entry| entry.file_name().unwrap().to_owned()).collect())
}

fn invalid(path: &Path, message: impl std::fmt::Display) -> ProjectError { ProjectError::at("InvalidRebuiltCache", path, message) }
