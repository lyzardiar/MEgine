//! Validated authoring data and index for localized asset tables (`.locassets.ron`).

use crate::{AssetError, AssetMeta, string_table::valid_entry_key};
use me_base::AssetGuid;
use me_project::localization_settings::{AssetTableRef, normalize_locale_tag};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

pub const ASSET_TABLE_EXTENSION: &str = ".locassets.ron";
pub const ASSET_TABLE_SCHEMA_VERSION: u32 = 1;

/// Return `true` if `path` uses the localization asset table suffix (`.locassets.ron`).
pub fn is_asset_table_path(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(ASSET_TABLE_EXTENSION)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct AssetTableEntry {
    pub entry_id: u32,
    pub key: String,
    pub assets: BTreeMap<String, AssetGuid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct AssetTableAsset {
    pub schema_version: u32,
    pub table_id: AssetGuid,
    pub name: String,
    pub entries: Vec<AssetTableEntry>,
}

#[derive(Debug, thiserror::Error)]
pub enum AssetTableError {
    #[error("UnsupportedAssetTableVersion: {0}")]
    UnsupportedVersion(u32),
    #[error("ZeroAssetTableId")]
    ZeroTableId,
    #[error("DuplicateOrZeroEntryId: {0}")]
    DuplicateOrZeroEntryId(u32),
    #[error("InvalidEntryKey: {0:?}")]
    InvalidEntryKey(String),
    #[error("DuplicateEntryKey: {0}")]
    DuplicateEntryKey(String),
    #[error("{0}")]
    InvalidLocaleTag(String),
    #[error("DuplicateLocale: {0}")]
    DuplicateLocale(String),
    #[error("ZeroAssetGuid: {key} / {locale}")]
    ZeroAssetGuid { key: String, locale: String },
    #[error("InvalidAssetTableSidecar: {0}")]
    InvalidSidecar(String),
}

impl AssetTableAsset {
    pub fn new(table_id: AssetGuid, name: String) -> Self {
        Self {
            schema_version: ASSET_TABLE_SCHEMA_VERSION,
            table_id,
            name,
            entries: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<(), AssetTableError> {
        let _ = self.clone().normalized()?;
        Ok(())
    }

    pub fn normalized(mut self) -> Result<Self, AssetTableError> {
        use AssetTableError as Error;
        if self.schema_version != ASSET_TABLE_SCHEMA_VERSION {
            return Err(Error::UnsupportedVersion(self.schema_version));
        }
        if self.table_id.is_zero() {
            return Err(Error::ZeroTableId);
        }
        let mut ids = BTreeSet::new();
        let mut keys = BTreeSet::new();
        for entry in &mut self.entries {
            if entry.entry_id == 0 || !ids.insert(entry.entry_id) {
                return Err(Error::DuplicateOrZeroEntryId(entry.entry_id));
            }
            if !valid_entry_key(&entry.key) {
                return Err(Error::InvalidEntryKey(entry.key.clone()));
            }
            if !keys.insert(entry.key.clone()) {
                return Err(Error::DuplicateEntryKey(entry.key.clone()));
            }
            let mut assets = BTreeMap::new();
            for (locale, guid) in std::mem::take(&mut entry.assets) {
                let locale = normalize_locale_tag(&locale).map_err(Error::InvalidLocaleTag)?;
                if guid.is_zero() {
                    return Err(Error::ZeroAssetGuid {
                        key: entry.key.clone(),
                        locale,
                    });
                }
                if assets.insert(locale.clone(), guid).is_some() {
                    return Err(Error::DuplicateLocale(locale));
                }
            }
            entry.assets = assets;
        }
        self.entries.sort_by_key(|entry| entry.entry_id);
        Ok(self)
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron(text: &str) -> Result<Self, AssetError> {
        Ok(ron::from_str::<Self>(text.trim_start_matches('\u{feff}'))?.normalized()?)
    }

    #[cfg(feature = "ron-format")]
    pub fn load(path: &Path) -> Result<Self, AssetError> {
        let text = fs::read_to_string(path)?;
        Self::from_ron(&text)
    }

    #[cfg(feature = "ron-format")]
    pub fn save(&self, path: &Path) -> Result<(), AssetError> {
        let text = ron::ser::to_string_pretty(&self.clone().normalized()?, ron::ser::PrettyConfig::default())?;
        crate::file::atomic_write(path, text.as_bytes())
    }

    /// Resolve a localized asset GUID for `key` by walking `locale_chain` in order.
    pub fn resolve_guid(&self, key: &str, locale_chain: &[String]) -> Option<AssetGuid> {
        let entry = self.entries.iter().find(|entry| entry.key == key)?;
        for tag in locale_chain {
            if let Some(guid) = entry.assets.get(tag).copied().filter(|guid| !guid.is_zero()) {
                return Some(guid);
            }
            if let Ok(normalized) = normalize_locale_tag(tag)
                && normalized != *tag
                && let Some(guid) = entry.assets.get(&normalized).copied().filter(|guid| !guid.is_zero())
            {
                return Some(guid);
            }
        }
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetTableSource {
    pub guid: AssetGuid,
    pub path: String,
    pub table: AssetTableAsset,
}

impl AssetTableSource {
    pub fn reference(&self) -> AssetTableRef {
        AssetTableRef {
            guid: Some(self.guid),
            path: self.path.clone(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetTableIndex {
    sources: Vec<AssetTableSource>,
}

impl AssetTableIndex {
    pub fn from_sources(mut sources: Vec<AssetTableSource>) -> Self {
        sources.sort_by(|left, right| left.path.cmp(&right.path));
        Self { sources }
    }

    pub fn register(&mut self, source: AssetTableSource) {
        self.sources.retain(|existing| existing.guid != source.guid && existing.path != source.path);
        self.sources.push(source);
        self.sources.sort_by(|left, right| left.path.cmp(&right.path));
    }

    pub fn paths(project: &Path) -> Result<Vec<(String, PathBuf)>, AssetError> {
        let (_, files) = crate::sprite_index::project_asset_files(project)?;
        Ok(files.into_iter().filter(|(name, _)| is_asset_table_path(name)).collect())
    }

    pub fn scan(project: &Path) -> Result<Self, AssetError> {
        let mut sources = Vec::new();
        for (relative, path) in Self::paths(project)? {
            match Self::read(&relative, &path) {
                Ok(source) => sources.push(source),
                Err(error) => tracing::warn!(asset = %relative, %error, "Asset table import failed"),
            }
        }
        sources.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(Self { sources })
    }

    pub fn read(relative: &str, path: &Path) -> Result<AssetTableSource, AssetError> {
        let meta = AssetMeta::parse_bytes(&fs::read(AssetMeta::sidecar_path(path))?)?;
        if meta.schema_version != crate::meta::ASSET_META_SCHEMA_VERSION || meta.guid.is_zero() {
            return Err(AssetTableError::InvalidSidecar(relative.into()).into());
        }
        #[cfg(feature = "ron-format")]
        let table = AssetTableAsset::load(path)?;
        #[cfg(not(feature = "ron-format"))]
        let table: AssetTableAsset = {
            let _ = path;
            return Err(AssetError::InvalidMeta("RON format support is disabled".into()));
        };
        Ok(AssetTableSource {
            guid: meta.guid,
            path: relative.into(),
            table,
        })
    }

    pub fn sources(&self) -> &[AssetTableSource] {
        &self.sources
    }

    pub fn resolve(&self, reference: &AssetTableRef) -> Option<&AssetTableSource> {
        if let Some(guid) = reference.guid.filter(|guid| !guid.is_zero()) {
            let mut matches = self.sources.iter().filter(|source| source.guid == guid);
            let first = matches.next();
            if first.is_some() {
                return first.filter(|_| matches.next().is_none());
            }
        }
        let target = reference.path.replace('\\', "/");
        self.sources.iter().find(|source| source.path == target)
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    fn guid(seed: &[u8]) -> AssetGuid {
        AssetGuid::from_hash(seed)
    }

    fn sample_table() -> AssetTableAsset {
        AssetTableAsset {
            schema_version: ASSET_TABLE_SCHEMA_VERSION,
            table_id: guid(b"asset-table:ui"),
            name: "UI".into(),
            entries: vec![
                AssetTableEntry {
                    entry_id: 2,
                    key: "banner.title".into(),
                    assets: [
                        ("en_us".into(), guid(b"banner:en")),
                        (" ZH_cn ".into(), guid(b"banner:zh")),
                    ]
                    .into(),
                    comment: "Main title banner".into(),
                },
                AssetTableEntry {
                    entry_id: 1,
                    key: "icon.badge".into(),
                    assets: [("en".into(), guid(b"badge:en"))].into(),
                    comment: String::new(),
                },
            ],
        }
    }

    #[test]
    fn asset_table_load_save_validate_and_fallback() {
        assert!(is_asset_table_path("assets/Loc/UI.locassets.ron"));
        assert!(is_asset_table_path("assets/Loc/UI.LOCASSETS.RON"));
        assert!(!is_asset_table_path("assets/Loc/UI.loctable.ron"));

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/b3_loc_assets");
        fs::create_dir_all(&root).unwrap();
        let stage = me_project::StagingDir::new(&root).unwrap();
        let path = stage.path().join("UI.locassets.ron");

        let table = sample_table();
        table.save(&path).unwrap();
        let loaded = AssetTableAsset::load(&path).unwrap();
        assert_eq!(loaded.entries.iter().map(|entry| entry.entry_id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(loaded.entries[1].assets["zh-CN"], guid(b"banner:zh"));
        assert_eq!(loaded.entries[1].assets["en-US"], guid(b"banner:en"));

        let chain = vec!["zh-Hant".into(), "zh_cn".into(), "en-US".into()];
        assert_eq!(loaded.resolve_guid("banner.title", &chain), Some(guid(b"banner:zh")));
        assert_eq!(loaded.resolve_guid("banner.title", &["fr-FR".into(), "en-US".into()]), Some(guid(b"banner:en")));
        assert_eq!(loaded.resolve_guid("banner.title", &["fr-FR".into()]), None);
        assert_eq!(loaded.resolve_guid("missing", &chain), None);
    }

    #[test]
    fn asset_table_rejects_invalid_entries_and_guids() {
        let mut bad = sample_table();
        bad.schema_version = 99;
        assert!(matches!(bad.validate(), Err(AssetTableError::UnsupportedVersion(99))));

        let mut bad = sample_table();
        bad.table_id = AssetGuid::ZERO;
        assert!(matches!(bad.validate(), Err(AssetTableError::ZeroTableId)));

        let mut bad = sample_table();
        bad.entries[0].entry_id = 0;
        assert!(matches!(bad.validate(), Err(AssetTableError::DuplicateOrZeroEntryId(0))));

        let mut bad = sample_table();
        bad.entries[0].entry_id = bad.entries[1].entry_id;
        assert!(matches!(bad.validate(), Err(AssetTableError::DuplicateOrZeroEntryId(1))));

        let mut bad = sample_table();
        bad.entries[0].key = bad.entries[1].key.clone();
        assert!(matches!(bad.validate(), Err(AssetTableError::DuplicateEntryKey(_))));

        let mut bad = sample_table();
        bad.entries[0].key = "bad..key".into();
        assert!(matches!(bad.validate(), Err(AssetTableError::InvalidEntryKey(_))));

        let mut bad = sample_table();
        bad.entries[0].assets.insert("en-US".into(), guid(b"dup"));
        assert!(matches!(bad.validate(), Err(AssetTableError::DuplicateLocale(loc)) if loc == "en-US"));

        let mut bad = sample_table();
        bad.entries[0].assets.insert("ja-JP".into(), AssetGuid::ZERO);
        assert!(matches!(bad.validate(), Err(AssetTableError::ZeroAssetGuid { locale, .. }) if locale == "ja-JP"));

        let mut bad = sample_table();
        bad.entries[0].assets.insert("not_a_locale_tag_here".into(), guid(b"x"));
        assert!(matches!(bad.validate(), Err(AssetTableError::InvalidLocaleTag(_))));
    }
}
