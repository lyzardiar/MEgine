//! Validated authoring and Cook data for Canvas string tables.

use crate::{AssetError, AssetMeta, ImporterKind, cooker::envelope};
use me_base::AssetGuid;
use me_project::localization_settings::{StringTableRef, normalize_locale_tag};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

pub const STRING_TABLE_SUFFIX: &str = ".loctable.ron";
const COOK_HEADER: &[u8] = b"MEStringTable01";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct StringTableAsset {
    pub schema_version: u32,
    pub table_name: String,
    pub next_entry_id: u64,
    pub entries: Vec<StringTableEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct StringTableEntry {
    pub entry_id: u64,
    pub key: String,
    pub translations: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
}

#[derive(Debug, thiserror::Error)]
pub enum LocalizationImportError {
    #[error("UnsupportedStringTableVersion: {0}")]
    UnsupportedVersion(u32),
    #[error("DuplicateOrZeroEntryId: {0}")]
    DuplicateOrZeroEntryId(u64),
    #[error("InvalidNextEntryId: {0}")]
    InvalidNextEntryId(u64),
    #[error("DuplicateEntryKey: {0}")]
    DuplicateEntryKey(String),
    #[error("InvalidEntryKey: {0:?}")]
    InvalidEntryKey(String),
    #[error("{0}")]
    InvalidLocaleTag(String),
    #[error("DuplicateLocale: {0}")]
    DuplicateLocale(String),
    #[error("MalformedPlaceholderSyntax: {key} / {locale} at byte {byte_offset}")]
    MalformedPlaceholderSyntax { key: String, locale: String, byte_offset: usize },
    #[error("InvalidStringTableSidecar: {0}")]
    InvalidSidecar(String),
}

impl StringTableAsset {
    pub fn new(table_name: String) -> Self { Self { schema_version: 1, table_name, next_entry_id: 1, entries: Vec::new() } }

    pub fn add_entry(&mut self) -> Result<&mut StringTableEntry, LocalizationImportError> {
        let entry_id = self.next_entry_id;
        self.next_entry_id = entry_id.checked_add(1).filter(|_| entry_id > 0).ok_or(LocalizationImportError::InvalidNextEntryId(entry_id))?;
        let mut key = format!("new_entry_{entry_id}");
        let mut suffix = 1;
        while self.entries.iter().any(|row| row.key == key) {
            key = format!("new_entry_{entry_id}_{suffix}");
            suffix += 1;
        }
        self.entries.push(StringTableEntry { entry_id, key, translations: BTreeMap::new(), comment: String::new() });
        Ok(self.entries.last_mut().unwrap())
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron(text: &str) -> Result<Self, AssetError> {
        Ok(ron::from_str::<Self>(text.trim_start_matches('\u{feff}'))?.normalized()?)
    }

    pub fn normalized(mut self) -> Result<Self, LocalizationImportError> {
        use LocalizationImportError as Error;
        if self.schema_version != 1 { return Err(Error::UnsupportedVersion(self.schema_version)); }
        let mut ids = BTreeSet::new();
        let mut keys = BTreeSet::new();
        for entry in &mut self.entries {
            if entry.entry_id == 0 || !ids.insert(entry.entry_id) { return Err(Error::DuplicateOrZeroEntryId(entry.entry_id)); }
            if !valid_entry_key(&entry.key) { return Err(Error::InvalidEntryKey(entry.key.clone())); }
            if !keys.insert(entry.key.clone()) { return Err(Error::DuplicateEntryKey(entry.key.clone())); }
            let mut translations = BTreeMap::new();
            for (locale, template) in std::mem::take(&mut entry.translations) {
                let locale = normalize_locale_tag(&locale).map_err(Error::InvalidLocaleTag)?;
                visit_template(&template, |_| {}, |_| {}).map_err(|byte_offset| Error::MalformedPlaceholderSyntax {
                    key: entry.key.clone(), locale: locale.clone(), byte_offset,
                })?;
                if translations.insert(locale.clone(), template).is_some() { return Err(Error::DuplicateLocale(locale)); }
            }
            entry.translations = translations;
        }
        if self.next_entry_id <= ids.last().copied().unwrap_or(0) { return Err(Error::InvalidNextEntryId(self.next_entry_id)); }
        self.entries.sort_by_key(|entry| entry.entry_id);
        Ok(self)
    }

    #[cfg(feature = "ron-format")]
    pub fn save(&self, path: &Path) -> Result<(), AssetError> {
        let text = ron::ser::to_string_pretty(&self.clone().normalized()?, ron::ser::PrettyConfig::default())?;
        crate::file::atomic_write(path, text.as_bytes())
    }

    pub fn cook(&self) -> Result<Vec<u8>, AssetError> {
        let normalized = self.clone().normalized()?;
        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&normalized).map_err(envelope::corrupt)?;
        envelope::encode_native(COOK_HEADER, &payload)
    }

    pub fn cook_into(&self, cache: &crate::CookCache) -> Result<PathBuf, AssetError> {
        let bytes = self.cook()?;
        let key = crate::CookKey::compute(&bytes, &[], COOK_HEADER);
        let path = cache.path_for(key);
        if fs::read(&path).is_ok_and(|prior| prior == bytes) { return Ok(path); }
        cache.write_encoded(key, &bytes)
    }

    pub fn from_cooked(bytes: &[u8]) -> Result<Self, AssetError> {
        let parts = envelope::decode(bytes)?;
        if parts.header != COOK_HEADER { return Err(envelope::corrupt("invalid string table header")); }
        let payload = envelope::aligned_header(&parts.payload);
        let table = rkyv::from_bytes::<Self, rkyv::rancor::Error>(&payload).map_err(envelope::corrupt)?;
        Ok(table.normalized()?)
    }
}

pub fn valid_entry_key(key: &str) -> bool {
    (1..=128).contains(&key.len()) && key.split(['.', '/', ':', '-']).all(|part| {
        !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

pub fn valid_param_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && (name.as_bytes()[0].is_ascii_alphabetic() || name.as_bytes()[0] == b'_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn visit_template(template: &str, mut literal: impl FnMut(&str), mut param: impl FnMut(&str)) -> Result<(), usize> {
    let bytes = template.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() {
        let Some(offset) = bytes[pos..].iter().position(|byte| matches!(byte, b'{' | b'}')) else {
            literal(&template[pos..]);
            break;
        };
        let brace = pos + offset;
        literal(&template[pos..brace]);
        if bytes.get(brace + 1) == Some(&bytes[brace]) {
            literal(&template[brace..brace + 1]);
            pos = brace + 2;
        } else if bytes[brace] == b'{' {
            let end = bytes[brace + 1..].iter().position(|&byte| byte == b'}').ok_or(brace)? + brace + 1;
            let name = &template[brace + 1..end];
            if !valid_param_name(name) { return Err(brace); }
            param(name);
            pos = end + 1;
        } else {
            return Err(brace);
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringTableSource {
    pub guid: AssetGuid,
    pub path: String,
    pub table: StringTableAsset,
}

impl StringTableSource {
    pub fn reference(&self) -> StringTableRef { StringTableRef { guid: Some(self.guid), path: self.path.clone() } }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StringTableIndex {
    sources: Vec<StringTableSource>,
}

impl StringTableIndex {
    pub fn paths(project: &Path) -> Result<Vec<(String, PathBuf)>, AssetError> {
        let (_, files) = crate::sprite_index::project_asset_files(project)?;
        Ok(files.into_iter().filter(|(name, _)| is_string_table(name)).collect())
    }

    pub fn scan(project: &Path) -> Result<Self, AssetError> {
        let mut sources = Vec::new();
        for (relative, path) in Self::paths(project)? {
            match Self::read(&relative, &path) {
                Ok(source) => sources.push(source),
                Err(error) => tracing::warn!(asset = %relative, %error, "String table import failed"),
            }
        }
        sources.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(Self { sources })
    }

    pub fn read(relative: &str, path: &Path) -> Result<StringTableSource, AssetError> {
        let meta = AssetMeta::parse_bytes(&fs::read(AssetMeta::sidecar_path(path))?)?;
        if meta.schema_version != crate::meta::ASSET_META_SCHEMA_VERSION || meta.importer != ImporterKind::StringTable || meta.guid.is_zero() {
            return Err(LocalizationImportError::InvalidSidecar(relative.into()).into());
        }
        let bytes = fs::read(path)?;
        let table = if bytes.starts_with(b"MECOOK02") || bytes.starts_with(b"MECOOK2R") {
            StringTableAsset::from_cooked(&bytes)?
        } else {
            #[cfg(feature = "ron-format")]
            { StringTableAsset::from_ron(std::str::from_utf8(&bytes).map_err(envelope::corrupt)?)? }
            #[cfg(not(feature = "ron-format"))]
            { return Err(AssetError::InvalidMeta("RON format support is disabled".into())); }
        };
        Ok(StringTableSource { guid: meta.guid, path: relative.into(), table })
    }

    pub fn sources(&self) -> &[StringTableSource] { &self.sources }

    pub fn resolve(&self, reference: &StringTableRef) -> Option<&StringTableSource> {
        if let Some(guid) = reference.guid.filter(|guid| !guid.is_zero()) {
            let mut matches = self.sources.iter().filter(|source| source.guid == guid);
            let first = matches.next();
            if first.is_some() { return first.filter(|_| matches.next().is_none()); }
        }
        self.sources.iter().find(|source| source.path == reference.path.replace('\\', "/"))
    }
}

pub fn is_string_table(path: &str) -> bool { path.to_ascii_lowercase().ends_with(STRING_TABLE_SUFFIX) }

#[cfg(test)]
mod tests {
    use super::*;

    fn string_table() -> StringTableAsset {
        StringTableAsset {
            schema_version: 1,
            table_name: "Quest".into(),
            next_entry_id: 3,
            entries: vec![
                StringTableEntry { entry_id: 2, key: "quest:step-1/title".into(), translations: [(" ZH_cn ".into(), "金币 {gold}".into())].into(), comment: String::new() },
                StringTableEntry { entry_id: 1, key: "hud.confirm".into(), translations: [("en_us".into(), "{{{player}}}".into())].into(), comment: "Action".into() },
            ],
        }
    }

    #[test]
    fn string_table_preserves_stable_ids_and_normalized_cook() {
        let mut table = string_table().normalized().unwrap();
        assert_eq!(table.entries.iter().map(|row| row.entry_id).collect::<Vec<_>>(), [1, 2]);
        table.entries[0].key = "hud.confirm_retry".into();
        table.entries.remove(1);
        assert_eq!(table.add_entry().unwrap().entry_id, 3);
        assert_eq!(table.entries[0].translations["en-US"], "{{{player}}}");
        let cooked = table.cook().unwrap();
        assert!(cooked.starts_with(b"MECOOK02"));
        assert_eq!(StringTableAsset::from_cooked(&cooked).unwrap(), table);
        assert_eq!(StringTableAsset::from_ron(&ron::to_string(&table).unwrap()).unwrap(), table);
        let mut output = String::new();
        let mut slots = Vec::new();
        visit_template("先{{{player}}}", |text| output.push_str(text), |name| slots.push(name.to_owned())).unwrap();
        assert_eq!(output, "先{}");
        assert_eq!(slots, ["player"]);
    }

    #[test]
    fn string_table_rejects_invalid_import_and_preserves_saved_table() {
        use LocalizationImportError as Error;
        let mut bad = string_table();
        bad.entries[0].entry_id = 0;
        assert!(matches!(bad.normalized(), Err(Error::DuplicateOrZeroEntryId(0))));
        let mut bad = string_table();
        bad.entries[0].key = bad.entries[1].key.clone();
        assert!(matches!(bad.normalized(), Err(Error::DuplicateEntryKey(_))));
        let mut bad = string_table();
        bad.entries[0].key = "quest..broken".into();
        assert!(matches!(bad.normalized(), Err(Error::InvalidEntryKey(_))));
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_06f530b8");
        fs::create_dir_all(&root).unwrap();
        let stage = me_project::StagingDir::new(&root).unwrap();
        let path = stage.path().join("Quest.loctable.ron");
        let mut table = string_table();
        table.save(&path).unwrap();
        let original = fs::read(&path).unwrap();
        for template in ["金币{0}", "金币{}", "金币{gold", "金币}"] {
            table.entries[0].translations.insert(" ZH_cn ".into(), template.into());
            assert!(matches!(table.clone().normalized(), Err(Error::MalformedPlaceholderSyntax { byte_offset: 6, .. })));
            assert!(table.save(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), original);
        }
    }
}
