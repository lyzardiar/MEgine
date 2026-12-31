//! Shared language selection and template resolution for the host and Canvas.

use me_asset::asset_table::{AssetTableAsset, AssetTableIndex, AssetTableSource};
use me_asset::string_table::{PluralCategory, StringTableEntry, StringTableIndex, StringTableSource, cldr_cardinal_category, valid_entry_key, visit_template};
use me_base::AssetGuid;
use me_ecs::Resource;
use me_project::localization_settings::{AssetTableRef, ProjectLocalizationSettings, StringTableRef, normalize_locale_tag};
#[cfg(not(target_arch = "wasm32"))]
use me_project::localization_settings::save_user_locale;
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub enum Param {
    Text(String),
    Int(i64),
    Float { value: f64, precision: u8 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum BindingWrite { Key(String), Param(String, Param), ClearParams }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resolution {
    pub text: String,
    pub level: u8,
    pub locale: Option<String>,
    pub table: Option<AssetGuid>,
    pub key: String,
    pub attempts: Vec<(u8, String)>,
    pub missing_params: BTreeSet<String>,
    pub nonfinite_params: BTreeSet<String>,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub settings: ProjectLocalizationSettings,
    pub tables: StringTableIndex,
}

impl Catalog {
    pub fn normalize_supported_locale(&self, tag: &str) -> Option<String> {
        let tag = normalize_locale_tag(tag).ok()?;
        let regional = tag.rsplit_once('-').is_some_and(|(_, region)| region.len() != 4);
        let language = tag.split('-').next();
        (self.settings.supported_locales.iter().any(|supported| supported == &tag || (regional && supported.split('-').next() == language))
            || self.settings.fallback_chains.contains_key(&tag)).then_some(tag)
    }

    pub fn entry(&self, table: Option<&StringTableRef>, id: Option<u64>, key: &str) -> Option<(&StringTableSource, &StringTableEntry)> {
        if let Some(reference) = table {
            let source = self.tables.resolve(reference)?;
            let entry = id.and_then(|id| source.table.entries.binary_search_by_key(&id, |entry| entry.entry_id).ok().map(|index| &source.table.entries[index]))
                .or_else(|| source.table.entries.iter().find(|entry| entry.key == key))?;
            return Some((source, entry));
        }
        self.settings.tables.iter().filter_map(|reference| self.tables.resolve(reference))
            .find_map(|source| source.table.entries.iter().find(|entry| entry.key == key).map(|entry| (source, entry)))
    }

    pub fn resolve(&self, active: &str, table: Option<&StringTableRef>, id: Option<u64>, key: &str, literal: &str, param: impl Fn(&str) -> Option<Param>) -> Resolution {
        if key.is_empty() && id.is_none() { return Resolution { text: literal.into(), ..Default::default() }; }
        let mut resolved = Resolution { table: table.and_then(|reference| reference.guid), key: key.into(), ..Default::default() };
        if let Some((source, entry)) = self.entry(table, id, key) {
            resolved.table = Some(source.guid);
            resolved.key.clone_from(&entry.key);
            for (level, tag) in self.candidates(active) {
                resolved.attempts.push((level, tag.into()));
                let Some(template) = entry.translations.get(tag).filter(|text| !text.is_empty()) else { continue; };
                resolved.level = level;
                resolved.locale = Some(tag.into());
                format_template(template, &mut resolved, param);
                return resolved;
            }
        }
        missing_resolution(&mut resolved, id);
        resolved
    }

    /// Resolve a pluralized string entry using CLDR cardinal rules and the 5-level fallback chain.
    ///
    /// For each locale candidate, checks `plural_translations[category]`, then
    /// `plural_translations[Other]`, then standard `translations[locale]`.
    /// Binds `{count}` to `Param::Int(count)` automatically when absent from `param`.
    pub fn resolve_plural(
        &self,
        active: &str,
        table: Option<&StringTableRef>,
        id: Option<u64>,
        key: &str,
        count: i64,
        literal: &str,
        param: impl Fn(&str) -> Option<Param>,
    ) -> Resolution {
        if key.is_empty() && id.is_none() { return Resolution { text: literal.into(), ..Default::default() }; }
        let mut resolved = Resolution { table: table.and_then(|reference| reference.guid), key: key.into(), ..Default::default() };
        if let Some((source, entry)) = self.entry(table, id, key) {
            resolved.table = Some(source.guid);
            resolved.key.clone_from(&entry.key);
            for (level, tag) in self.candidates(active) {
                resolved.attempts.push((level, tag.into()));
                let category = cldr_cardinal_category(tag, count);
                let template = entry.plural_translations.get(tag)
                    .and_then(|forms| {
                        forms.get(&category).filter(|text| !text.is_empty())
                            .or_else(|| forms.get(&PluralCategory::Other).filter(|text| !text.is_empty()))
                    })
                    .or_else(|| entry.translations.get(tag).filter(|text| !text.is_empty()));
                let Some(template) = template else { continue; };
                resolved.level = level;
                resolved.locale = Some(tag.into());
                format_template(template, &mut resolved, |name| {
                    param(name).or_else(|| (name == "count").then_some(Param::Int(count)))
                });
                return resolved;
            }
        }
        missing_resolution(&mut resolved, id);
        resolved
    }

    pub fn candidates<'a>(&'a self, active: &'a str) -> Vec<(u8, &'a str)> {
        locale_candidates(&self.settings, active)
    }
}

/// Walk the 5-level locale fallback chain (1: active, 2: explicit, 3: parents, 4: default).
pub fn locale_candidates<'a>(settings: &'a ProjectLocalizationSettings, active: &'a str) -> Vec<(u8, &'a str)> {
    fn explicit<'a>(settings: &'a ProjectLocalizationSettings, tag: &'a str, candidates: &mut Vec<(u8, &'a str)>, seen: &mut BTreeSet<&'a str>) {
        if let Some(chain) = settings.fallback_chains.get(tag) {
            for next in chain {
                if seen.insert(next) {
                    candidates.push((2, next));
                    explicit(settings, next, candidates, seen);
                }
            }
        }
    }
    fn parents(tag: &str) -> impl Iterator<Item = &str> {
        std::iter::successors(tag.rsplit_once('-').map(|(parent, _)| parent), |tag| tag.rsplit_once('-').map(|(parent, _)| parent))
    }
    let mut candidates = vec![(1, active)];
    let mut seen = BTreeSet::from([active]);
    explicit(settings, active, &mut candidates, &mut seen);
    let inherited = candidates.iter().flat_map(|(_, tag)| parents(tag)).filter(|tag| seen.insert(tag)).map(|tag| (3, tag)).collect::<Vec<_>>();
    candidates.extend(inherited);
    let default = settings.default_locale.as_str();
    candidates.extend(std::iter::once(default).chain(parents(default)).filter(|tag| seen.insert(tag)).map(|tag| (4, tag)));
    candidates
}

fn format_template(template: &str, resolved: &mut Resolution, param: impl Fn(&str) -> Option<Param>) {
    let output = std::cell::RefCell::new(String::with_capacity(template.len()));
    let _ = visit_template(template, |literal| output.borrow_mut().push_str(literal), |name| {
        let mut output = output.borrow_mut();
        match param(name) {
            Some(Param::Text(text)) => output.push_str(&text),
            Some(Param::Int(number)) => output.push_str(&number.to_string()),
            Some(Param::Float { value, precision }) if value.is_finite() => {
                let value = if value == 0.0 { 0.0 } else { value };
                output.push_str(&format!("{value:.precision$}", precision = usize::from(precision.min(6))));
            }
            Some(Param::Float { .. }) => {
                resolved.nonfinite_params.insert(name.into());
                output.push('0');
            }
            None => {
                resolved.missing_params.insert(name.into());
                output.push('{');
                output.push_str(name);
                output.push('}');
            }
        }
    });
    resolved.text = output.into_inner();
}

fn missing_resolution(resolved: &mut Resolution, id: Option<u64>) {
    resolved.level = 5;
    resolved.text = if valid_entry_key(&resolved.key) { format!("[!{}]", resolved.key) }
        else if let Some(id) = id { format!("[!#{id}]") } else { "[!invalid_key]".into() };
}

fn resolve_asset_in(settings: &ProjectLocalizationSettings, tables: &AssetTableIndex, active: &str, table: Option<&AssetTableRef>, key: &str) -> Option<AssetGuid> {
    let chain: Vec<String> = locale_candidates(settings, active).into_iter().map(|(_, tag)| tag.to_owned()).collect();
    if let Some(reference) = table {
        return tables.resolve(reference)?.table.resolve_guid(key, &chain);
    }
    settings.asset_tables.iter()
        .filter_map(|reference| tables.resolve(reference))
        .find_map(|source| source.table.resolve_guid(key, &chain))
}

/// Companion catalog for localized asset tables (`.locassets.ron`).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct AssetCatalog {
    pub settings: ProjectLocalizationSettings,
    pub tables: AssetTableIndex,
}

impl AssetCatalog {
    pub fn new(settings: ProjectLocalizationSettings, tables: AssetTableIndex) -> Self {
        Self { settings, tables }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn scan_project(project: &Path) -> Result<Self, String> {
        let settings = ProjectLocalizationSettings::load(project)?;
        let tables = AssetTableIndex::scan(project).map_err(|error| error.to_string())?;
        Ok(Self { settings, tables })
    }

    pub fn register(&mut self, source: AssetTableSource) {
        self.tables.register(source);
    }

    pub fn register_asset(&mut self, guid: AssetGuid, path: impl Into<String>, table: AssetTableAsset) {
        self.tables.register(AssetTableSource { guid, path: path.into(), table });
    }

    pub fn resolve_asset(&self, active: &str, table: Option<&AssetTableRef>, key: &str) -> Option<AssetGuid> {
        resolve_asset_in(&self.settings, &self.tables, active, table, key)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct LanguageSnapshot {
    pub catalog: Arc<Catalog>,
    pub locale: String,
}

impl Default for LanguageSnapshot {
    fn default() -> Self { Self { catalog: Arc::default(), locale: "en-US".into() } }
}

#[derive(Resource, Default)]
pub struct LocalizationRuntime {
    pub catalog: Arc<Catalog>,
    pub assets: Arc<AssetTableIndex>,
    active: String,
    pending: Option<String>,
    writable: Option<PathBuf>,
    warned_tags: BTreeSet<String>,
    warnings: BTreeSet<(Option<AssetGuid>, String, Option<String>, String, u8)>,
    default_fallbacks: BTreeSet<(String, String)>,
    pub locale_epoch: u64,
    pub table_revision: u64,
}

impl LocalizationRuntime {
    pub fn new(catalog: Catalog, writable: Option<&Path>) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let active = writable.map_or_else(|| catalog.settings.default_locale.clone(), |dir| catalog.settings.startup_locale(dir));
        #[cfg(target_arch = "wasm32")]
        let active = catalog.settings.default_locale.clone();
        Self { active, catalog: Arc::new(catalog), writable: writable.map(Path::to_owned), ..Self::default() }
    }

    pub fn for_preview_play(catalog: Catalog, project_root: &Path) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let active = catalog.settings.startup_locale(project_root);
        #[cfg(target_arch = "wasm32")]
        let active = { let _ = project_root; catalog.settings.default_locale.clone() };
        Self { active, catalog: Arc::new(catalog), ..Self::default() }
    }

    pub fn snapshot(&self) -> LanguageSnapshot {
        LanguageSnapshot { catalog: self.catalog.clone(), locale: self.pending.as_deref().unwrap_or_else(|| self.active_locale()).into() }
    }

    pub fn active_locale(&self) -> &str {
        if self.active.is_empty() { &self.catalog.settings.default_locale } else { &self.active }
    }

    /// The locale the next layout will use after applying the committed request.
    pub fn layout_locale(&self) -> &str { self.pending.as_deref().unwrap_or_else(|| self.active_locale()) }

    pub fn set_locale(&mut self, tag: &str) -> bool {
        match self.catalog.normalize_supported_locale(tag) {
            Some(tag) => {
                if self.pending.as_deref().unwrap_or(self.active_locale()) != tag { self.pending = Some(tag); }
                true
            }
            None => {
                if self.warned_tags.insert(tag.into()) { tracing::warn!(%tag, "Invalid or unsupported locale tag"); }
                false
            }
        }
    }

    pub fn apply_pending(&mut self) {
        let Some(tag) = self.pending.take() else { return; };
        if tag == self.active_locale() { return; }
        self.active = tag;
        self.locale_epoch = self.locale_epoch.wrapping_add(1);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(root) = &self.writable && let Err(error) = save_user_locale(root, &self.active) {
            tracing::warn!(%error, "Cannot save player language preference");
        }
    }

    pub fn reload(&mut self, catalog: Catalog) {
        if *self.catalog != catalog {
            self.catalog = Arc::new(catalog);
            self.table_revision = self.table_revision.wrapping_add(1);
        }
    }

    pub fn warning_count(&self) -> usize { self.warnings.len() }

    pub fn warn(&mut self, result: &Resolution) {
        if result.level == 4 && tracing::enabled!(tracing::Level::DEBUG)
            && let Some((_, active)) = result.attempts.first()
            && self.default_fallbacks.insert((result.key.clone(), active.clone()))
        {
            tracing::debug!(key = %result.key, %active, locale = ?result.locale, "Using project default language");
        }
        if result.level == 5 && self.warnings.insert((result.table, result.key.clone(), None, String::new(), 5)) {
            tracing::warn!(key = %result.key, table = ?result.table, "Missing localized string");
        }
        for (params, code, message) in [(&result.missing_params, 1, "Missing localization parameter"), (&result.nonfinite_params, 2, "Non-finite localization parameter")] {
            for name in params {
                if self.warnings.insert((result.table, result.key.clone(), result.locale.clone(), name.clone(), code)) {
                    tracing::warn!(key = %result.key, locale = ?result.locale, param = %name, "{message}");
                }
            }
        }
    }

    pub fn resolve(&self, key: &str, params: &BTreeMap<String, Param>) -> Resolution {
        let locale = self.pending.as_deref().unwrap_or(self.active_locale());
        self.catalog.resolve(locale, None, None, key, "", |name| params.get(name).cloned())
    }

    pub fn resolve_plural(&self, table: Option<&StringTableRef>, key: &str, count: i64, params: &BTreeMap<String, Param>) -> Resolution {
        let locale = self.pending.as_deref().unwrap_or(self.active_locale());
        self.catalog.resolve_plural(locale, table, None, key, count, "", |name| params.get(name).cloned())
    }

    pub fn register_asset_table(&mut self, source: AssetTableSource) {
        Arc::make_mut(&mut self.assets).register(source);
        self.table_revision = self.table_revision.wrapping_add(1);
    }

    pub fn reload_assets(&mut self, tables: AssetTableIndex) {
        if *self.assets != tables {
            self.assets = Arc::new(tables);
            self.table_revision = self.table_revision.wrapping_add(1);
        }
    }

    pub fn resolve_asset(&self, table: Option<&AssetTableRef>, key: &str) -> Option<AssetGuid> {
        let locale = self.pending.as_deref().unwrap_or(self.active_locale());
        resolve_asset_in(&self.catalog.settings, &self.assets, locale, table, key)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use me_asset::{
        AssetMeta, ImporterKind,
        asset_table::AssetTableEntry,
        string_table::{StringTableAsset, StringTableEntry},
    };
    use std::fs;

    fn test_catalog() -> (me_project::StagingDir, Catalog) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/b3_loc_api");
        fs::create_dir_all(&root).unwrap();
        let stage = me_project::StagingDir::new(&root).unwrap();
        let dir = stage.path().join("assets/Loc");
        fs::create_dir_all(&dir).unwrap();
        let rel = "assets/Loc/HUD.loctable.ron";
        let path = stage.path().join(rel);
        let table = StringTableAsset {
            schema_version: 1,
            table_name: "HUD".into(),
            next_entry_id: 4,
            entries: vec![
                StringTableEntry {
                    entry_id: 1,
                    key: "loot.coins".into(),
                    translations: [
                        ("en-US".into(), "{count} coins (plain)".into()),
                        ("zh-CN".into(), "{count} 枚金币".into()),
                    ].into(),
                    plural_translations: [
                        ("en".into(), BTreeMap::from([
                            (PluralCategory::One, "{count} coin from {src}".into()),
                            (PluralCategory::Other, "{count} coins from {src}".into()),
                        ])),
                        ("fr-FR".into(), BTreeMap::from([
                            (PluralCategory::One, "{count} pièce".into()),
                            (PluralCategory::Other, "{count} pièces".into()),
                        ])),
                        ("ru-RU".into(), BTreeMap::from([
                            (PluralCategory::One, "{count} монета".into()),
                            (PluralCategory::Few, "{count} монеты".into()),
                            (PluralCategory::Many, "{count} монет".into()),
                        ])),
                        ("pl-PL".into(), BTreeMap::from([
                            (PluralCategory::One, "{count} moneta".into()),
                            (PluralCategory::Few, "{count} monety".into()),
                            (PluralCategory::Many, "{count} monet".into()),
                        ])),
                        ("ar".into(), BTreeMap::from([
                            (PluralCategory::Zero, "لا عملات".into()),
                            (PluralCategory::One, "عملة واحدة".into()),
                            (PluralCategory::Two, "عملتان".into()),
                            (PluralCategory::Few, "{count} عملات".into()),
                            (PluralCategory::Many, "{count} عملة".into()),
                            (PluralCategory::Other, "{count} عملات (أخرى)".into()),
                        ])),
                    ].into(),
                    comment: String::new(),
                },
                StringTableEntry {
                    entry_id: 2,
                    key: "loot.fallback_other".into(),
                    translations: [("en-US".into(), "plain fallback".into())].into(),
                    plural_translations: [
                        ("en-US".into(), BTreeMap::from([(PluralCategory::Other, "other:{count}".into())])),
                    ].into(),
                    comment: String::new(),
                },
                StringTableEntry {
                    entry_id: 3,
                    key: "loot.plain_only".into(),
                    translations: [("en-US".into(), "only:{count}".into())].into(),
                    plural_translations: BTreeMap::new(),
                    comment: String::new(),
                },
            ],
        };
        table.save(&path).unwrap();
        let meta = AssetMeta::for_path(rel, ImporterKind::StringTable);
        meta.write(&path).unwrap();
        let settings = ProjectLocalizationSettings {
            default_locale: "en-US".into(),
            supported_locales: vec!["en-US".into(), "fr-FR".into(), "ru-RU".into(), "pl-PL".into(), "ar".into(), "zh-CN".into()],
            tables: vec![StringTableRef { guid: Some(meta.guid), path: rel.into() }],
            ..Default::default()
        };
        let tables = StringTableIndex::scan(stage.path()).unwrap();
        (stage, Catalog { settings, tables })
    }

    #[test]
    fn resolve_plural_covers_cldr_locales_autobind_and_fallback() {
        let (_stage, catalog) = test_catalog();
        let mut params: BTreeMap<String, Param> = BTreeMap::new();
        params.insert("src".into(), Param::Text("chest".into()));

        // en-US has standard translation at L1, plural forms on parent `en` at L3.
        let r = catalog.resolve_plural("en-US", None, None, "loot.coins", 1, "", |n| params.get(n).cloned());
        assert_eq!(r.level, 1);
        assert_eq!(r.text, "1 coins (plain)");

        let r = catalog.resolve_plural("en-GB", None, None, "loot.coins", 1, "", |n| params.get(n).cloned());
        assert_eq!(r.level, 3);
        assert_eq!(r.text, "1 coin from chest");

        // Auto-bound {count} when absent, explicit override when present.
        let r = catalog.resolve_plural("en-GB", None, None, "loot.coins", 5, "", |n| params.get(n).cloned());
        assert_eq!(r.text, "5 coins from chest");
        let r = catalog.resolve_plural("fr-FR", None, None, "loot.coins", 0, "", |_| None);
        assert_eq!(r.text, "0 pièce");
        let r = catalog.resolve_plural("fr-FR", None, None, "loot.coins", 2, "", |_| None);
        assert_eq!(r.text, "2 pièces");

        // Slavic / Polish / Arabic / CJK cardinal selection.
        assert_eq!(catalog.resolve_plural("ru-RU", None, None, "loot.coins", 21, "", |_| None).text, "21 монета");
        assert_eq!(catalog.resolve_plural("ru-RU", None, None, "loot.coins", 24, "", |_| None).text, "24 монеты");
        assert_eq!(catalog.resolve_plural("ru-RU", None, None, "loot.coins", 11, "", |_| None).text, "11 монет");
        assert_eq!(catalog.resolve_plural("pl-PL", None, None, "loot.coins", 21, "", |_| None).text, "21 monet");
        assert_eq!(catalog.resolve_plural("ar", None, None, "loot.coins", 0, "", |_| None).text, "لا عملات");
        assert_eq!(catalog.resolve_plural("ar", None, None, "loot.coins", 2, "", |_| None).text, "عملتان");
        assert_eq!(catalog.resolve_plural("ar", None, None, "loot.coins", 7, "", |_| None).text, "7 عملات");
        assert_eq!(catalog.resolve_plural("ar", None, None, "loot.coins", 15, "", |_| None).text, "15 عملة");
        assert_eq!(catalog.resolve_plural("ar", None, None, "loot.coins", 100, "", |_| None).text, "100 عملات (أخرى)");
        assert_eq!(catalog.resolve_plural("zh-CN", None, None, "loot.coins", 1, "", |_| None).text, "1 枚金币");

        // plural[category] missing -> plural[Other] -> standard translations[locale]
        assert_eq!(catalog.resolve_plural("en-US", None, None, "loot.fallback_other", 1, "", |_| None).text, "other:1");
        assert_eq!(catalog.resolve_plural("en-US", None, None, "loot.plain_only", 3, "", |_| None).text, "only:3");
    }

    #[test]
    fn resolve_asset_follows_fallback_chain_and_runtime_registration() {
        let en = AssetGuid::from_hash(b"tex:en");
        let zh = AssetGuid::from_hash(b"tex:zh");
        let table_guid = AssetGuid::from_hash(b"table:icons");
        let asset_ref = AssetTableRef { guid: Some(table_guid), path: "assets/Loc/Icons.locassets.ron".into() };
        let table = AssetTableAsset {
            schema_version: 1,
            table_id: table_guid,
            name: "Icons".into(),
            entries: vec![AssetTableEntry {
                entry_id: 1,
                key: "logo".into(),
                assets: [("en-US".into(), en), ("zh-CN".into(), zh)].into(),
                comment: String::new(),
            }],
        };
        let settings = ProjectLocalizationSettings {
            default_locale: "en-US".into(),
            supported_locales: vec!["en-US".into(), "zh-CN".into(), "zh-HK".into(), "fr-FR".into()],
            fallback_chains: [("zh-HK".into(), vec!["zh-CN".into()])].into(),
            asset_tables: vec![asset_ref.clone()],
            ..Default::default()
        };
        let mut runtime = LocalizationRuntime::new(Catalog { settings, tables: StringTableIndex::default() }, None);
        runtime.register_asset_table(AssetTableSource { guid: table_guid, path: asset_ref.path.clone(), table: table.clone() });

        assert_eq!(runtime.resolve_asset(None, "logo"), Some(en));
        assert!(runtime.set_locale("zh-HK"));
        assert_eq!(runtime.resolve_asset(None, "logo"), Some(zh));
        assert_eq!(runtime.resolve_asset(Some(&asset_ref), "logo"), Some(zh));
        runtime.apply_pending();
        assert!(runtime.set_locale("fr-FR"));
        assert_eq!(runtime.resolve_asset(None, "logo"), Some(en));
        assert_eq!(runtime.resolve_asset(None, "missing"), None);

        let mut asset_catalog = AssetCatalog::new(runtime.catalog.settings.clone(), AssetTableIndex::default());
        asset_catalog.register_asset(table_guid, asset_ref.path, table);
        assert_eq!(asset_catalog.resolve_asset("zh-HK", None, "logo"), Some(zh));
    }
}
