//! Validated authoring and Cook data for Canvas string tables.

use crate::{AssetError, AssetMeta, ImporterKind, cooker::envelope};
use me_base::AssetGuid;
use me_project::localization_settings::{StringTableRef, normalize_locale_tag};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

#[path = "string_table_csv.rs"]
mod csv;
#[path = "string_table_plural.rs"]
mod plural;

pub use plural::{PluralCategory, cldr_cardinal_category};

pub const STRING_TABLE_SUFFIX: &str = ".loctable.ron";
const LEGACY_COOK_HEADER: &[u8] = b"MEStringTable01";
const COOK_HEADER: &[u8] = b"MEStringTable02";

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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plural_translations: BTreeMap<String, BTreeMap<PluralCategory, String>>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
}

#[derive(Clone, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
struct LegacyStringTableAsset {
    schema_version: u32,
    table_name: String,
    next_entry_id: u64,
    entries: Vec<LegacyStringTableEntry>,
}

#[derive(Clone, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
struct LegacyStringTableEntry {
    entry_id: u64,
    key: String,
    translations: BTreeMap<String, String>,
    comment: String,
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
        self.entries.push(StringTableEntry { entry_id, key, translations: BTreeMap::new(), plural_translations: BTreeMap::new(), comment: String::new() });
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
            let mut plural_translations = BTreeMap::new();
            for (locale, forms) in std::mem::take(&mut entry.plural_translations) {
                let locale = normalize_locale_tag(&locale).map_err(Error::InvalidLocaleTag)?;
                for template in forms.values() {
                    visit_template(template, |_| {}, |_| {}).map_err(|byte_offset| Error::MalformedPlaceholderSyntax {
                        key: entry.key.clone(), locale: locale.clone(), byte_offset,
                    })?;
                }
                if plural_translations.insert(locale.clone(), forms).is_some() { return Err(Error::DuplicateLocale(locale)); }
            }
            entry.plural_translations = plural_translations;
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
        let payload = envelope::aligned_header(&parts.payload);
        let table = if parts.header == COOK_HEADER {
            rkyv::from_bytes::<Self, rkyv::rancor::Error>(&payload).map_err(envelope::corrupt)?
        } else if parts.header == LEGACY_COOK_HEADER {
            let legacy = rkyv::from_bytes::<LegacyStringTableAsset, rkyv::rancor::Error>(&payload).map_err(envelope::corrupt)?;
            Self {
                schema_version: legacy.schema_version,
                table_name: legacy.table_name,
                next_entry_id: legacy.next_entry_id,
                entries: legacy.entries.into_iter().map(|entry| StringTableEntry {
                    entry_id: entry.entry_id,
                    key: entry.key,
                    translations: entry.translations,
                    plural_translations: BTreeMap::new(),
                    comment: entry.comment,
                }).collect(),
            }
        } else {
            return Err(envelope::corrupt("invalid string table header"));
        };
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
                StringTableEntry { entry_id: 2, key: "quest:step-1/title".into(), translations: [(" ZH_cn ".into(), "金币 {gold}".into())].into(), plural_translations: BTreeMap::new(), comment: String::new() },
                StringTableEntry { entry_id: 1, key: "hud.confirm".into(), translations: [("en_us".into(), "{{{player}}}".into())].into(), plural_translations: BTreeMap::new(), comment: "Action".into() },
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

    #[test]
    fn string_table_plural_roundtrip_validation_and_legacy_cooked_compat() {
        let mut table = StringTableAsset::new("Inventory".into());
        let entry = table.add_entry().unwrap();
        entry.key = "items.apple".into();
        entry.translations.insert("en-US".into(), "{count} apples".into());
        entry.plural_translations.insert(
            " EN_us ".into(),
            BTreeMap::from([
                (PluralCategory::One, "{count} apple".into()),
                (PluralCategory::Other, "{count} apples".into()),
            ]),
        );

        let normalized = table.normalized().unwrap();
        assert_eq!(normalized.entries[0].plural_translations["en-US"][&PluralCategory::One], "{count} apple");
        let ron_text = ron::to_string(&normalized).unwrap();
        assert!(ron_text.contains("one:") && ron_text.contains("other:"), "{ron_text}");
        assert_eq!(StringTableAsset::from_ron(&ron_text).unwrap(), normalized);

        let cooked = normalized.cook().unwrap();
        assert_eq!(StringTableAsset::from_cooked(&cooked).unwrap(), normalized);

        // Legacy .loctable.ron without plural_translations still deserializes cleanly.
        let legacy_ron = r#"(schema_version: 1, table_name: "Old", next_entry_id: 2, entries: [(entry_id: 1, key: "ok", translations: {"en-US": "OK"})])"#;
        let loaded = StringTableAsset::from_ron(legacy_ron).unwrap();
        assert!(loaded.entries[0].plural_translations.is_empty());

        // Legacy MEStringTable01 cooked payload still decodes cleanly.
        let legacy = LegacyStringTableAsset {
            schema_version: 1,
            table_name: "Old".into(),
            next_entry_id: 2,
            entries: vec![LegacyStringTableEntry {
                entry_id: 1,
                key: "ok".into(),
                translations: [("en-US".into(), "OK".into())].into(),
                comment: String::new(),
            }],
        };
        let legacy_payload = rkyv::to_bytes::<rkyv::rancor::Error>(&legacy).unwrap();
        let legacy_cooked = envelope::encode_native(LEGACY_COOK_HEADER, &legacy_payload).unwrap();
        assert_eq!(StringTableAsset::from_cooked(&legacy_cooked).unwrap(), loaded);

        // Duplicate normalized plural locale and invalid placeholders are rejected.
        let mut bad_dup = normalized.clone();
        bad_dup.entries[0].plural_translations.insert("en_US".into(), BTreeMap::from([(PluralCategory::Other, "x".into())]));
        assert!(matches!(bad_dup.normalized(), Err(LocalizationImportError::DuplicateLocale(loc)) if loc == "en-US"));

        let mut bad_ph = normalized;
        bad_ph.entries[0].plural_translations.insert("en-US".into(), BTreeMap::from([(PluralCategory::One, "{0} apple".into())]));
        assert!(matches!(bad_ph.normalized(), Err(LocalizationImportError::MalformedPlaceholderSyntax { byte_offset: 0, .. })));
    }

    #[test]
    fn cldr_cardinal_category_matches_major_locales() {
        use PluralCategory::{Few, Many, One, Other, Two, Zero};
        for loc in ["zh-CN", "ja-JP", "ko-KR", "vi", "th", "id", "ms"] {
            for n in [0, 1, 2, 5, 21, -1] {
                assert_eq!(cldr_cardinal_category(loc, n), Other, "{loc} {n}");
            }
        }
        assert_eq!(cldr_cardinal_category("en-US", 0), Other);
        assert_eq!(cldr_cardinal_category("en-US", 1), One);
        assert_eq!(cldr_cardinal_category("en-US", 2), Other);
        assert_eq!(cldr_cardinal_category("fr-FR", 0), One);
        assert_eq!(cldr_cardinal_category("fr-FR", 1), One);
        assert_eq!(cldr_cardinal_category("fr-FR", 2), Other);
        assert_eq!(cldr_cardinal_category("ru-RU", 1), One);
        assert_eq!(cldr_cardinal_category("ru-RU", 2), Few);
        assert_eq!(cldr_cardinal_category("ru-RU", 5), Many);
        assert_eq!(cldr_cardinal_category("ru-RU", 11), Many);
        assert_eq!(cldr_cardinal_category("ru-RU", 21), One);
        assert_eq!(cldr_cardinal_category("ru-RU", 24), Few);
        assert_eq!(cldr_cardinal_category("pl-PL", 1), One);
        assert_eq!(cldr_cardinal_category("pl-PL", 2), Few);
        assert_eq!(cldr_cardinal_category("pl-PL", 12), Many);
        assert_eq!(cldr_cardinal_category("pl-PL", 21), Many);
        assert_eq!(cldr_cardinal_category("ar", 0), Zero);
        assert_eq!(cldr_cardinal_category("ar", 1), One);
        assert_eq!(cldr_cardinal_category("ar", 2), Two);
        assert_eq!(cldr_cardinal_category("ar", 3), Few);
        assert_eq!(cldr_cardinal_category("ar", 11), Many);
        assert_eq!(cldr_cardinal_category("ar", 100), Other);
        assert_eq!(cldr_cardinal_category("xx", -1), One);
        assert_eq!(cldr_cardinal_category("xx", 0), Other);
    }
}
