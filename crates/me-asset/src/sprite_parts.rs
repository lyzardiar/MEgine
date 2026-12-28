//! Shared Sprite skeleton and part library authoring records.

use crate::sprite_index::{project_asset_files, regular_file};
use crate::{AssetError, AssetMeta, ImporterKind, Skeleton2DAsset, SpriteAssetIndex, SpriteAssetSource, SpriteRigError, SpriteSkinMesh2D};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpriteSkeleton2DAsset {
    pub version: u32,
    pub skeleton: Skeleton2DAsset,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpriteParts2DAsset {
    pub version: u32,
    pub skeleton_guid: AssetGuid,
    #[serde(default)]
    pub skeleton_path: String,
    pub next_category_id: u32,
    pub categories: Vec<SpritePartCategory2D>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpritePartCategory2D {
    pub id: u32,
    pub name: String,
    pub next_part_id: u32,
    pub parts: Vec<SpritePart2D>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpritePart2D {
    pub id: u32,
    pub name: String,
    pub skeleton_guid: AssetGuid,
    #[serde(default)]
    pub bind_origin: [f32; 2],
    pub mesh: SpriteSkinMesh2D,
}

impl SpriteSkeleton2DAsset {
    pub const EXTENSION: &str = ".spriteskeleton.ron";

    pub fn is_asset_path(path: &Path) -> bool { has_extension(path, Self::EXTENSION) }

    #[cfg(feature = "ron-format")]
    pub fn read_draft(path: &Path) -> Result<Self, AssetError> { read_asset(path) }

    pub fn validate(&self) -> Result<(), AssetError> {
        if self.version != 1 { return Err(invalid(format!("unsupported Sprite skeleton version {}", self.version))); }
        self.skeleton.inverse_bind_matrices().map_err(rig_error)?;
        Ok(())
    }
}

impl SpriteParts2DAsset {
    pub const EXTENSION: &str = ".spriteparts.ron";

    pub fn is_asset_path(path: &Path) -> bool { has_extension(path, Self::EXTENSION) }

    #[cfg(feature = "ron-format")]
    pub fn read_draft(path: &Path) -> Result<Self, AssetError> { read_asset(path) }

    pub fn category(&self, id: u32) -> Option<&SpritePartCategory2D> {
        self.categories.iter().find(|category| category.id == id)
    }

    /// Check the library structure independently of individual part payloads.
    pub fn validate_ids(&self) -> Result<(), AssetError> {
        if self.version != 1 || self.skeleton_guid.is_zero() {
            return Err(invalid(format!("invalid Sprite parts version ({}) or skeleton GUID", self.version)));
        }
        check_ids(self.next_category_id, self.categories.iter().map(|category| category.id), "category")?;
        for category in &self.categories {
            check_ids(category.next_part_id, category.parts.iter().map(|part| part.id), &format!("category #{} part", category.id))?;
        }
        Ok(())
    }

    /// Keep the allocation cursor when deleting entries or restoring authoring snapshots.
    pub fn add_category(&mut self, name: String) -> Result<u32, AssetError> {
        let id = allocate(&mut self.next_category_id, self.categories.iter().map(|category| category.id), "category")?;
        self.categories.push(SpritePartCategory2D { id, name, next_part_id: 1, parts: Vec::new() });
        Ok(id)
    }
}

impl SpritePartCategory2D {
    pub fn part(&self, id: u32) -> Option<&SpritePart2D> {
        self.parts.iter().find(|part| part.id == id)
    }

    /// Assign a fresh ID while preserving the source skeleton identity of a copied part.
    pub fn add_part(&mut self, mut part: SpritePart2D) -> Result<u32, AssetError> {
        let id = allocate(&mut self.next_part_id, self.parts.iter().map(|entry| entry.id), "part")?;
        part.id = id;
        self.parts.push(part);
        Ok(id)
    }
}

impl SpritePart2D {
    /// Validate one part using the resolved library skeleton. Siblings may be inspected independently.
    pub fn validate<'a>(&self, skeleton_guid: AssetGuid, skeleton: &Skeleton2DAsset, sprites: &'a SpriteAssetIndex) -> Result<&'a SpriteAssetSource, AssetError> {
        if skeleton_guid.is_zero() || self.skeleton_guid != skeleton_guid {
            return Err(invalid(format!("skeleton GUID {} does not match library skeleton {skeleton_guid}", self.skeleton_guid)));
        }
        if !self.bind_origin.into_iter().all(f32::is_finite) {
            return Err(invalid("non-finite part bind origin"));
        }
        self.mesh.validate_for_skeleton(skeleton).map_err(rig_error)?;
        if self.mesh.source_sprite_guid.is_zero() { return Err(invalid("missing source Sprite GUID")); }
        let source = sprites.resolve(Some(self.mesh.source_sprite_guid), &self.mesh.source_sprite_path)?;
        source.meta.sprite.region(source.dimensions()?, self.mesh.source_sprite_slice_id)?;
        Ok(source)
    }
}

/// GUID lookup shared by authoring and packaged project readers. Path hints are diagnostic.
#[derive(Default)]
pub struct SpritePartsAssetIndex {
    sources: BTreeMap<AssetGuid, Vec<SpriteAssetSource>>,
}

impl SpritePartsAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, AssetError> {
        let (_, files) = project_asset_files(project)?;
        let mut index = Self::default();
        for (relative, path) in files {
            let importer = if SpriteSkeleton2DAsset::is_asset_path(&path) { ImporterKind::SpriteSkeleton2D }
                else if SpriteParts2DAsset::is_asset_path(&path) { ImporterKind::SpriteParts2D }
                else { continue };
            if !regular_file(&AssetMeta::sidecar_path(&path)) { continue; }
            if let Ok(meta) = AssetMeta::read(&path, &relative, importer) && !meta.guid.is_zero() {
                index.sources.entry(meta.guid).or_default().push(SpriteAssetSource { path, relative, meta });
            }
        }
        Ok(index)
    }

    #[cfg(feature = "ron-format")]
    pub fn load_skeleton(&self, guid: AssetGuid, hint: &str) -> Result<(&SpriteAssetSource, SpriteSkeleton2DAsset), AssetError> {
        let source = self.resolve(guid, hint, ImporterKind::SpriteSkeleton2D)?;
        let asset = SpriteSkeleton2DAsset::read_draft(&source.path)?;
        asset.validate()?;
        Ok((source, asset))
    }

    #[cfg(feature = "ron-format")]
    pub fn load_library(&self, guid: AssetGuid, hint: &str) -> Result<(&SpriteAssetSource, SpriteParts2DAsset), AssetError> {
        let source = self.resolve(guid, hint, ImporterKind::SpriteParts2D)?;
        let asset = SpriteParts2DAsset::read_draft(&source.path)?;
        asset.validate_ids()?;
        Ok((source, asset))
    }

    fn resolve(&self, guid: AssetGuid, hint: &str, importer: ImporterKind) -> Result<&SpriteAssetSource, AssetError> {
        match self.sources.get(&guid).map(Vec::as_slice) {
            Some([source]) if source.meta.importer == importer => Ok(source),
            Some([source]) => Err(invalid(format!("{}: expected {importer:?}, found {:?}", source.relative, source.meta.importer))),
            Some(sources) => Err(invalid(format!("duplicate shared Sprite asset GUID {guid}: {}", sources.iter().map(|source| source.relative.as_str()).collect::<Vec<_>>().join(", ")))),
            None => Err(invalid(format!("missing {importer:?} GUID {guid} (path hint {hint:?})"))),
        }
    }
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.to_ascii_lowercase().ends_with(extension))
}

#[cfg(feature = "ron-format")]
fn read_asset<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, AssetError> {
    let text = std::fs::read_to_string(path)?;
    ron::from_str(&text).map_err(|error| invalid(format!("{}: {error}", path.display())))
}

fn check_ids(next: u32, ids: impl Iterator<Item = u32>, label: &str) -> Result<(), AssetError> {
    let mut seen = BTreeSet::new();
    if next == 0 { return Err(invalid(format!("{label} allocation cursor is zero"))); }
    for id in ids {
        if id == 0 || id >= next || !seen.insert(id) {
            return Err(invalid(format!("invalid or repeated {label} ID {id} (allocation cursor {next})")));
        }
    }
    Ok(())
}

fn allocate(next: &mut u32, ids: impl Iterator<Item = u32>, label: &str) -> Result<u32, AssetError> {
    let id = *next;
    check_ids(id, ids, label)?;
    *next = id.checked_add(1).ok_or_else(|| invalid(format!("{label} ID space exhausted")))?;
    Ok(id)
}

fn rig_error(error: SpriteRigError) -> AssetError { invalid(error.to_string()) }

fn invalid(message: impl Into<String>) -> AssetError { AssetError::InvalidSprite(message.into()) }
