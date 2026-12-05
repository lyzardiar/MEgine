//! Shared language selection and template resolution for the host and Canvas.

use me_asset::string_table::{StringTableEntry, StringTableIndex, StringTableSource, valid_entry_key, visit_template};
use me_base::AssetGuid;
use me_ecs::Resource;
use me_project::localization_settings::{ProjectLocalizationSettings, StringTableRef, normalize_locale_tag, save_user_locale};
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
        self.find_entry(table, id, key, |_, _| {})
    }

    /// Reports each reference reached by the entry lookup, including unresolved references.
    pub fn searched_tables<'a>(&'a self, table: Option<&'a StringTableRef>, id: Option<u64>, key: &str) -> Vec<(&'a StringTableRef, Option<&'a StringTableSource>)> {
        let mut searched = Vec::new();
        self.find_entry(table, id, key, |reference, source| searched.push((reference, source)));
        searched
    }

    fn find_entry<'a, 'r>(&'a self, table: Option<&'r StringTableRef>, id: Option<u64>, key: &str, mut visit: impl FnMut(&'r StringTableRef, Option<&'a StringTableSource>)) -> Option<(&'a StringTableSource, &'a StringTableEntry)> where 'a: 'r {
        let id = if table.is_some() { id } else { None };
        table.map_or(self.settings.tables.as_slice(), std::slice::from_ref).iter().find_map(|reference| {
            let source = self.tables.resolve(reference);
            visit(reference, source);
            let source = source?;
            let entry = id.and_then(|id| source.table.entries.binary_search_by_key(&id, |entry| entry.entry_id).ok().map(|index| &source.table.entries[index]))
                .or_else(|| source.table.entries.iter().find(|entry| entry.key == key))?;
            Some((source, entry))
        })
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
                return resolved;
            }
        }
        resolved.level = 5;
        resolved.text = if valid_entry_key(&resolved.key) { format!("[!{}]", resolved.key) }
            else if let Some(id) = id { format!("[!#{id}]") } else { "[!invalid_key]".into() };
        resolved
    }

    pub fn candidates<'a>(&'a self, active: &'a str) -> Vec<(u8, &'a str)> {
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
        explicit(&self.settings, active, &mut candidates, &mut seen);
        let inherited = candidates.iter().flat_map(|(_, tag)| parents(tag)).filter(|tag| seen.insert(tag)).map(|tag| (3, tag)).collect::<Vec<_>>();
        candidates.extend(inherited);
        let default = self.settings.default_locale.as_str();
        candidates.extend(std::iter::once(default).chain(parents(default)).filter(|tag| seen.insert(tag)).map(|tag| (4, tag)));
        candidates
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
        let active = writable.map_or_else(|| catalog.settings.default_locale.clone(), |dir| catalog.settings.startup_locale(dir));
        Self { active, catalog: Arc::new(catalog), writable: writable.map(Path::to_owned), ..Self::default() }
    }

    pub fn for_preview_play(catalog: Catalog, project_root: &Path) -> Self {
        let active = catalog.settings.startup_locale(project_root);
        Self { active, catalog: Arc::new(catalog), ..Self::default() }
    }

    pub fn snapshot(&self) -> LanguageSnapshot {
        LanguageSnapshot { catalog: self.catalog.clone(), locale: self.pending.as_deref().unwrap_or_else(|| self.active_locale()).into() }
    }

    pub fn active_locale(&self) -> &str {
        if self.active.is_empty() { &self.catalog.settings.default_locale } else { &self.active }
    }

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
}
