//! Single-layer Sprite overrides for a RuleTile family.

use crate::tile::{asset_destination, ensure_vacant, path_hint, publish_pair};
use crate::{AssetError, AssetMeta, ImporterKind, RuleTileAsset, RuleTileSpriteRef, SpriteKey, TileAssetIndex};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const VERSION: u32 = 1;
const EXTENSION: &str = ".ruletilevariant.ron";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RuleTileBaseRef {
    pub guid: AssetGuid,
    pub path: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RuleTileOverrideSprite {
    pub guid: AssetGuid,
    pub slice_id: u32,
    pub path: String,
}

impl RuleTileOverrideSprite {
    pub fn new(key: SpriteKey, path: impl Into<String>) -> Self {
        Self { guid: key.guid, slice_id: key.slice_id, path: path.into() }
    }

    pub fn key(&self) -> SpriteKey { SpriteKey { guid: self.guid, slice_id: self.slice_id } }

    fn normalize(&mut self) -> Result<(), AssetError> {
        if self.guid.is_zero() { return Err(invalid("override Sprite GUID must be nonzero")); }
        self.path = normalized_hint(&self.path)?.unwrap_or_default();
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RuleTileRuleOverride {
    pub rule_id: u32,
    pub sprite: RuleTileOverrideSprite,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RuleTileVariantAsset {
    pub version: u32,
    pub base: RuleTileBaseRef,
    #[serde(default)]
    pub default_override: Option<RuleTileOverrideSprite>,
    #[serde(default)]
    pub rule_overrides: Vec<RuleTileRuleOverride>,
}

#[derive(Clone, Debug)]
pub struct RuleTileVariantAssetSource {
    pub path: PathBuf,
    pub relative: String,
    pub meta: AssetMeta,
    pub asset: RuleTileVariantAsset,
}

impl RuleTileVariantAsset {
    pub const MAX_OVERRIDES: usize = RuleTileAsset::MAX_RULES;

    pub fn new(base: RuleTileBaseRef) -> Self {
        Self { version: VERSION, base, default_override: None, rule_overrides: Vec::new() }
    }

    pub fn is_asset_path(path: &Path) -> bool {
        path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.to_ascii_lowercase().ends_with(EXTENSION))
    }

    /// Read the authoring file. Use TileAssetIndex to resolve its sidecar and base identity.
    #[cfg(feature = "ron-format")]
    pub fn load(path: &Path) -> Result<Self, AssetError> {
        let text = std::fs::read_to_string(path)?;
        let mut asset: Self = ron::from_str(text.trim_start_matches('\u{feff}'))?;
        asset.normalize()?;
        Ok(asset)
    }

    pub fn validate(&self) -> Result<(), AssetError> { self.clone().normalize() }

    /// Look up an authored slot, including overrides whose rules are dormant.
    pub fn sprite_override(&self, rule_id: Option<u32>) -> Option<&RuleTileOverrideSprite> {
        match rule_id {
            None => self.default_override.as_ref(),
            Some(id) => self.rule_overrides.iter().find(|entry| entry.rule_id == id).map(|entry| &entry.sprite),
        }
    }

    /// Enumerate authored overrides for the default and enabled rules in base evaluation order.
    pub fn active_overrides<'a>(&'a self, base: &'a RuleTileAsset) -> impl Iterator<Item = RuleTileSpriteRef<'a>> + 'a {
        base.sprite_dependencies().filter_map(|slot| {
            let sprite = self.sprite_override(slot.rule_id)?;
            Some(RuleTileSpriteRef { sprite: sprite.key(), sprite_path: &sprite.path, ..slot })
        })
    }

    #[cfg(feature = "ron-format")]
    pub fn create(&self, project: &Path, relative: &str) -> Result<RuleTileVariantAssetSource, AssetError> {
        let (relative, path) = destination(project, relative)?;
        let sidecar = AssetMeta::sidecar_path(&path);
        ensure_vacant(&path).and_then(|()| ensure_vacant(&sidecar))?;
        let mut asset = self.clone();
        asset.normalize()?;
        let index = TileAssetIndex::scan(project)?;
        let base = index.resolve_rule_tile(asset.base.guid, &asset.base.path)?;
        asset.base.path = base.source.relative.clone();
        let mut meta = AssetMeta::for_path(&relative, ImporterKind::RuleTileVariant);
        loop {
            meta.guid = AssetGuid::from_hash(crate::file::unique_name().as_bytes());
            if !meta.guid.is_zero() && !index.contains_guid(meta.guid) { break; }
        }
        let asset_text = ron::ser::to_string_pretty(&asset, ron::ser::PrettyConfig::default())?;
        let sidecar_text = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default())?;
        publish_pair(&path, asset_text.as_bytes(), &sidecar, sidecar_text.as_bytes())?;
        Ok(RuleTileVariantAssetSource { path, relative, meta, asset })
    }

    /// Replace the complete authoring snapshot by GUID, preserving the sidecar and dormant rows.
    #[cfg(feature = "ron-format")]
    pub fn update(&self, project: &Path, relative: &str, guid: AssetGuid) -> Result<RuleTileVariantAssetSource, AssetError> {
        self.update_checked(project, relative, guid, |_| Ok(()))
    }

    /// Recheck the resolved destination immediately before publishing a prepared snapshot.
    #[cfg(feature = "ron-format")]
    pub fn update_checked(&self, project: &Path, relative: &str, guid: AssetGuid, mut check: impl FnMut(&Path) -> std::io::Result<()>) -> Result<RuleTileVariantAssetSource, AssetError> {
        let mut asset = self.clone();
        asset.normalize()?;
        let index = TileAssetIndex::scan(project)?;
        let mut source = index.resolve_rule_tile_variant_source(guid, relative)?.clone();
        destination(project, &source.relative)?;
        let text = ron::ser::to_string_pretty(&asset, ron::ser::PrettyConfig::default())?;
        crate::file::atomic_replace(&source.path, text.as_bytes(), || check(&source.path))?;
        source.asset = asset;
        Ok(source)
    }

    fn normalize(&mut self) -> Result<(), AssetError> {
        if self.version != VERSION { return Err(AssetError::UnsupportedRuleTileVariantVersion(self.version)); }
        if self.base.guid.is_zero() { return Err(invalid("base RuleTile GUID must be nonzero")); }
        self.base.path = normalized_hint(&self.base.path)?.ok_or_else(|| invalid("base RuleTile path hint is required"))?;
        if self.rule_overrides.len() > Self::MAX_OVERRIDES { return Err(invalid(format!("at most {} rule overrides are allowed", Self::MAX_OVERRIDES))); }
        let mut ids = BTreeSet::new();
        if let Some(sprite) = &mut self.default_override { sprite.normalize()?; }
        for entry in &mut self.rule_overrides {
            if entry.rule_id == 0 || !ids.insert(entry.rule_id) { return Err(invalid(format!("invalid or duplicate rule ID {}", entry.rule_id))); }
            entry.sprite.normalize()?;
        }
        self.rule_overrides.sort_unstable_by_key(|entry| entry.rule_id);
        Ok(())
    }
}

fn normalized_hint(path: &str) -> Result<Option<String>, AssetError> {
    path_hint(path).map_err(|error| invalid(crate::tile::diagnostic(&error)))
}

fn destination(project: &Path, relative: &str) -> Result<(String, PathBuf), AssetError> {
    let relative = normalized_hint(relative)?.filter(|path| RuleTileVariantAsset::is_asset_path(Path::new(path)))
        .ok_or_else(|| invalid("expected an assets/.../<Name>.ruletilevariant.ron path"))?;
    let path = asset_destination(project, &relative)?;
    Ok((relative, path))
}

fn invalid(reason: impl Into<String>) -> AssetError { AssetError::InvalidRuleTileVariant(reason.into()) }
