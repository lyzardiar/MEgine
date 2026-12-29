//! Shared desktop, Web and Android runtime Sprite dependency staging.

use super::{AuthoredSprites, Collection};
use crate::package_scenes::PackageScenes;
use me_scene::SceneAsset;
use crate::build_cmd::BuildError;
use crate::cook::{CookSummary, cook_web_sprites, cook_with_sprites};
use crate::web_cook::SpriteCodec;
use me_asset::{AssetMeta, SpriteAssetIndex, SpriteAtlasCatalog};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};

pub(crate) struct SpritePayload {
    pub(crate) authored: AuthoredSprites,
    sprites: SpriteAssetIndex,
    web_cache: Option<PathBuf>,
}

// Preserve the asset cooker's published metadata while selecting the needed generations.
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

impl SpritePayload {
    pub(crate) fn cook_for_windows(project: &Path, scenes: &PackageScenes) -> Result<(CookSummary, Self), BuildError> {
        let sprites = SpriteAssetIndex::scan(project).map_err(|error| error.to_string())?;
        let authored = AuthoredSprites::collect(project, &sprites, &scenes.startup, scenes.runtime_records(), Collection::Windows)?;
        let summary = cook_with_sprites(project, false, &sprites, &authored)?;
        Ok((summary, Self { authored, sprites, web_cache: None }))
    }

    pub(crate) fn cook_for_web<'a>(project: &Path, startup: &Path, scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>) -> Result<(CookSummary, Self), String> {
        let payload = Self::selected(project, startup, scenes)?;
        let root = crate::web_cook::web_cache_root(project)?;
        payload.cook_mobile(project, root)
    }

    pub(crate) fn preflight_android<'a>(project: &Path, startup: &Path, scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>) -> Result<Self, String> {
        let payload = Self::selected(project, startup, scenes)?;
        payload.authored.validate_pixels(&payload.sprites)?;
        Ok(payload)
    }

    fn selected<'a>(project: &Path, startup: &Path, scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>) -> Result<Self, String> {
        let sprites = SpriteAssetIndex::scan(project).map_err(|error| error.to_string())?;
        let authored = AuthoredSprites::collect(project, &sprites, startup, scenes, Collection::Web).map_err(String::from)?;
        Ok(Self { authored, sprites, web_cache: None })
    }

    pub(crate) fn cook_mobile(mut self, project: &Path, root: PathBuf) -> Result<(CookSummary, Self), String> {
        let summary = cook_web_sprites(project, &self.sprites, &self.authored, &root)?;
        self.web_cache = Some(root);
        Ok((summary, self))
    }

    pub(crate) fn stage(&self, project: &Path, output: &Path, summary: &CookSummary) -> Result<(), String> {
        self.stage_assets(project, output, summary).map(|_| ())
    }

    pub(crate) fn stage_assets(&self, project: &Path, output: &Path, summary: &CookSummary) -> Result<BTreeMap<String, String>, String> {
        let mut keys = self.authored.keys.clone();
        keys.extend(summary.tile_dependencies.iter().map(|dep| dep.sprite));
        keys.extend(summary.rule_tile_dependencies.iter().filter(|dep| summary.tile_payload.contains(&dep.tile_path)).map(|dep| dep.sprite));
        keys.extend(summary.rule_tile_variant_dependencies.iter().flat_map(|variant| variant.sprites.iter().map(|dep| dep.sprite)));
        let mut sources = summary.tile_payload.clone();
        sources.extend(self.authored.motions.iter().cloned());
        sources.extend(self.authored.shared_sprite_assets.iter().cloned());
        let mut normal_keys = BTreeSet::new();
        for &key in &keys {
            let source = self.sprites.resolve(Some(key.guid), "").map_err(|error| error.to_string())?;
            sources.insert(source.relative.clone());
            normal_keys.extend(summary.sprite_normals.include(key, &mut sources));
        }

        let atlas_dir = self.web_cache.as_ref().map(|cache| cache.join("sprite-atlas"));
        let (catalog, index_path) = match atlas_dir {
            Some(dir) => (SpriteAtlasCatalog::open_in(project, &self.sprites, &dir), dir.join("catalog.ron")),
            None => (SpriteAtlasCatalog::open(project, &self.sprites), SpriteAtlasCatalog::index_path(project)),
        };
        let catalog = catalog.map_err(|error| error.to_string())?;
        let mut normal_guids: BTreeSet<_> = normal_keys.iter().map(|key| key.guid).collect();
        let mut atlases: BTreeSet<_> = keys.into_iter().chain(normal_keys).filter_map(|key| catalog.lookup(key).map(|(manifest, _)| manifest.atlas_guid)).collect();
        let mut pending: Vec<_> = atlases.iter().copied().collect();
        while let Some(guid) = pending.pop() {
            let author = summary.atlas_authors.get(&guid).ok_or_else(|| format!("missing published Sprite Atlas author {guid}"))?;
            sources.insert(author.clone());
            let manifest = catalog.manifest(guid).expect("selected current Sprite Atlas");
            for entry in &manifest.entries {
                let source = self.sprites.resolve(Some(entry.key.guid), "").map_err(|error| format!("{author}: {error}"))?;
                sources.insert(source.relative.clone());
                if let Some(normal) = summary.sprite_normals.include(entry.key, &mut sources) {
                    normal_guids.insert(normal.guid);
                    if let Some((atlas, _)) = catalog.lookup(normal) && atlases.insert(atlas.atlas_guid) {
                        pending.push(atlas.atlas_guid);
                    }
                }
            }
        }
        let cache = self.web_cache.as_ref().map(|root| me_asset::CookCache::new(root, 4 * 1024 * 1024 * 1024))
            .transpose().map_err(|error| error.to_string())?;
        let codec = if cache.is_some() { SpriteCodec::configured()? } else { SpriteCodec::Rgba8 };
        let mut web_textures = BTreeMap::new();
        for relative in sources {
            let source = project.join(&relative);
            let target = output.join(&relative);
            copy_file(&source, &target)?;
            copy_file(&AssetMeta::sidecar_path(&source), &AssetMeta::sidecar_path(&target))?;
            if let Some(cache) = &cache && let Ok(sprite) = self.sprites.resolve(None, &relative) {
                let codec = if normal_guids.contains(&sprite.meta.guid) { &SpriteCodec::Rgba8 } else { &codec };
                let cooked = codec.stage(cache, output, &target, sprite.meta.sprite.srgb)
                    .map_err(|error| format!("{relative}: {error}"))?;
                web_textures.insert(relative, cooked);
            }
        }
        stage_catalog(&index_path, output, &catalog, &atlases)?;
        Ok(web_textures)
    }
}

fn stage_catalog(input: &Path, output: &Path, catalog: &SpriteAtlasCatalog, atlases: &BTreeSet<AssetGuid>) -> Result<(), String> {
    let target = SpriteAtlasCatalog::index_path(output);
    if atlases.is_empty() && !input.is_file() && !target.is_file() { return Ok(()); }
    let mut published = if !atlases.is_empty() && input.is_file() {
        let text = std::fs::read_to_string(&input).map_err(|error| format!("{}: {error}", input.display()))?;
        ron::from_str::<PublishedCatalog>(&text).map_err(|error| format!("{}: {error}", input.display()))?
    } else {
        PublishedCatalog { magic: "ME-SPRITE-ATLAS-CATALOG".into(), schema_version: 1, atlases: Vec::new() }
    };
    published.atlases.retain(|entry| atlases.contains(&entry.guid));
    for &guid in atlases {
        let manifest = catalog.manifest(guid).expect("selected current Sprite Atlas");
        let generation = catalog.generation(guid).expect("selected published Sprite Atlas");
        if !published.atlases.iter().any(|entry| entry.guid == guid && entry.generation == generation && entry.content_key == manifest.content_key) {
            return Err(format!("Sprite Atlas {guid} changed during packaging"));
        }
        let output_dir = target.parent().expect("Sprite Atlas catalog has a parent").join("generations").join(generation);
        let first = catalog.page_path(manifest, 0).ok_or_else(|| format!("Sprite Atlas {guid} has no first page"))?;
        copy_file(&first.with_file_name("manifest.ron"), &output_dir.join("manifest.ron"))?;
        for page in &manifest.pages {
            let path = catalog.page_path(manifest, page.page_index).ok_or_else(|| format!("Sprite Atlas {guid} is missing page {}", page.page_index))?;
            copy_file(&path, &output_dir.join(path.file_name().expect("Sprite Atlas page filename")))?;
        }
    }
    let parent = target.parent().expect("Sprite Atlas catalog has a parent");
    std::fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    me_project::atomic_ron(&target, &published, true).map_err(|error| error.to_string())
}

fn copy_file(source: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() { std::fs::create_dir_all(parent).map_err(|error| error.to_string())?; }
    std::fs::copy(source, target).map_err(|error| format!("package {}: {error}", source.display()))?;
    Ok(())
}
