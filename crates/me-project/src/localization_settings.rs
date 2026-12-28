#![cfg_attr(not(feature = "ron-format"), allow(dead_code, unused_imports))]
//! Project language configuration and the isolated runtime preference.

use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{self, ErrorKind}, path::Path};

pub const PROJECT_LOCALIZATION_REL_PATH: &str = "ProjectSettings/LocalizationSettings.ron";
pub const USER_LOCALE_REL_PATH: &str = "Save/localization_user.ron";

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct StringTableRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guid: Option<AssetGuid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum StartupLocalePolicy {
    #[default]
    DefaultLocale,
    SavedUserPreferenceOrDefault,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProjectLocalizationSettings {
    pub schema_version: u32,
    pub default_locale: String,
    pub supported_locales: Vec<String>,
    #[serde(default)]
    pub startup_policy: StartupLocalePolicy,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fallback_chains: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub tables: Vec<StringTableRef>,
}

impl Default for ProjectLocalizationSettings {
    fn default() -> Self {
        Self { schema_version: 1, default_locale: "en-US".into(), supported_locales: vec!["en-US".into()], startup_policy: StartupLocalePolicy::default(), fallback_chains: BTreeMap::new(), tables: Vec::new() }
    }
}

pub fn normalize_locale_tag(tag: &str) -> Result<String, String> {
    let invalid = || format!("InvalidLocaleTag: {tag:?}");
    let cleaned = tag.trim_matches(|c: char| c.is_ascii_whitespace()).replace('_', "-");
    let mut parts = cleaned.split('-').peekable();
    let language = parts.next().ok_or_else(invalid)?;
    let alpha = |s: &str| s.bytes().all(|b| b.is_ascii_alphabetic());
    if !(2..=3).contains(&language.len()) || !alpha(language) { return Err(invalid()); }
    let mut result = language.to_ascii_lowercase();
    if let Some(script) = parts.next_if(|s| s.len() == 4 && alpha(s)) {
        result.push('-');
        result.push_str(&script[..1].to_ascii_uppercase());
        result.push_str(&script[1..].to_ascii_lowercase());
    }
    if let Some(region) = parts.next() {
        if !(region.len() == 2 && alpha(region) || region.len() == 3 && region.bytes().all(|b| b.is_ascii_digit())) { return Err(invalid()); }
        result.push('-');
        result.push_str(&region.to_ascii_uppercase());
    }
    if parts.next().is_some() { return Err(invalid()); }
    Ok(result)
}

fn normalize_list(values: Vec<String>) -> Result<Vec<String>, String> {
    let mut seen = BTreeSet::new();
    let mut normalized = Vec::new();
    for tag in values {
        let tag = normalize_locale_tag(&tag)?;
        if seen.insert(tag.clone()) { normalized.push(tag); }
    }
    Ok(normalized)
}

#[cfg(feature = "ron-format")]
impl ProjectLocalizationSettings {
    pub fn load(project: &Path) -> Result<Self, String> {
        match fs::read_to_string(project.join(PROJECT_LOCALIZATION_REL_PATH)) {
            Ok(text) => Self::from_ron(&text),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn from_ron(text: &str) -> Result<Self, String> {
        let settings: Self = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| error.to_string())?;
        settings.normalized()
    }

    pub fn normalized(mut self) -> Result<Self, String> {
        if self.schema_version != 1 { return Err(format!("UnsupportedLocalizationSettingsVersion: {}", self.schema_version)); }
        self.default_locale = normalize_locale_tag(&self.default_locale)?;
        self.supported_locales = normalize_list(self.supported_locales)?;
        if !self.supported_locales.contains(&self.default_locale) { return Err("DefaultLocaleNotSupported".into()); }
        let mut chains = BTreeMap::new();
        for (tag, fallback) in self.fallback_chains {
            let tag = normalize_locale_tag(&tag)?;
            if chains.insert(tag.clone(), normalize_list(fallback)?).is_some() { return Err(format!("DuplicateLocaleChain: {tag}")); }
        }
        let mut complete = BTreeSet::new();
        for tag in chains.keys() { check_cycle(&chains, tag, &mut BTreeSet::new(), &mut complete)?; }
        self.fallback_chains = chains;
        Ok(self)
    }

    pub fn save(&self, project: &Path) -> Result<(), String> {
        let settings = self.clone().normalized()?;
        write_pretty(&project.join(PROJECT_LOCALIZATION_REL_PATH), &settings)
    }

    pub fn startup_locale(&self, writable_root: &Path) -> String {
        if self.startup_policy == StartupLocalePolicy::SavedUserPreferenceOrDefault
            && let Ok(text) = read_user_locale(writable_root)
            && let Ok(preference) = ron::from_str::<UserLocale>(&text)
            && let Ok(tag) = normalize_locale_tag(&preference.locale)
            && self.supported_locales.contains(&tag) { return tag; }
        self.default_locale.clone()
    }
}

#[cfg(feature = "ron-format")]
pub fn save_user_locale(writable_root: &Path, tag: &str) -> Result<(), String> {
    let preference = UserLocale { locale: normalize_locale_tag(tag)? };
    write_user_locale(writable_root, &preference).map_err(|error| error.to_string())
}

#[derive(Serialize, Deserialize)]
struct UserLocale { locale: String }

fn read_user_locale(root: &Path) -> io::Result<String> {
    let path = root.join(USER_LOCALE_REL_PATH);
    #[cfg(any(unix, windows))]
    {
        use std::io::Read;
        let _root = crate::pin_plain_directory(root)?;
        let _save = crate::pin_plain_directory(&root.join("Save"))?;
        let mut text = String::new();
        crate::open_plain_file(&path, false, false)?.read_to_string(&mut text)?;
        Ok(text)
    }
    #[cfg(not(any(unix, windows)))]
    fs::read_to_string(path)
}

#[cfg(feature = "ron-format")]
fn write_user_locale(root: &Path, preference: &UserLocale) -> io::Result<()> {
    fs::create_dir_all(root)?;
    #[cfg(any(unix, windows))]
    let _root = crate::pin_plain_directory(root)?;
    let folder = root.join("Save");
    match fs::create_dir(&folder) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let path = root.join(USER_LOCALE_REL_PATH);
    #[cfg(any(unix, windows))]
    let _save = {
        let handle = crate::pin_plain_directory(&folder)?;
        match crate::open_plain_file(&path, false, false) {
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        handle
    };
    crate::atomic_ron(&path, preference, true).map_err(io::Error::other)
}

#[cfg(feature = "ron-format")]
fn write_pretty(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let folder = path.parent().ok_or_else(|| "Missing localization directory".to_owned())?;
    fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    crate::atomic_ron(path, value, true).map_err(|error| error.to_string())
}

fn check_cycle<'a>(chains: &'a BTreeMap<String, Vec<String>>, tag: &'a str, visiting: &mut BTreeSet<&'a str>, complete: &mut BTreeSet<&'a str>) -> Result<(), String> {
    if complete.contains(tag) { return Ok(()); }
    if !visiting.insert(tag) { return Err(format!("CyclicLocaleChain: {tag}")); }
    if let Some(fallback) = chains.get(tag) {
        for next in fallback { check_cycle(chains, next, visiting, complete)?; }
    }
    visiting.remove(tag);
    complete.insert(tag);
    Ok(())
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    fn scratch() -> crate::StagingDir {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_06f530b8");
        fs::create_dir_all(&root).unwrap();
        crate::StagingDir::new(&root).unwrap()
    }

    #[test]
    fn localization_settings_normalize_validate_and_keep_preferences_isolated() {
        let stage = scratch();
        let project = stage.path().join("Project");
        let writable = stage.path().join("Writable");
        assert_eq!(ProjectLocalizationSettings::load(&project).unwrap(), ProjectLocalizationSettings::default());
        assert!(!project.exists());
        assert_eq!(normalize_locale_tag(" ZH_hANT_tw\t").unwrap(), "zh-Hant-TW");
        assert_eq!(normalize_locale_tag("es_419").unwrap(), "es-419");
        for tag in ["", "zh--TW", "zh-TW-Hant", "en-GB-x-x", "汉"] { assert!(normalize_locale_tag(tag).is_err(), "{tag}"); }
        let mut settings = ProjectLocalizationSettings { supported_locales: vec!["en_us".into(), " ZH_Hant_tw ".into(), "en-US".into()], ..Default::default() };
        settings.save(&project).unwrap();
        settings = ProjectLocalizationSettings::load(&project).unwrap();
        assert_eq!(settings.supported_locales, ["en-US", "zh-Hant-TW"]);
        let config = project.join(PROJECT_LOCALIZATION_REL_PATH);
        let before = fs::read(&config).unwrap();

        save_user_locale(&writable, "zh_hant_TW").unwrap();
        assert_eq!(settings.startup_locale(&writable), "en-US");
        settings.startup_policy = StartupLocalePolicy::SavedUserPreferenceOrDefault;
        assert_eq!(settings.startup_locale(&writable), "zh-Hant-TW");
        save_user_locale(&writable, "fr-FR").unwrap();
        assert_eq!(settings.startup_locale(&writable), "en-US");
        assert_eq!(fs::read(config).unwrap(), before);
        assert!(!project.join("Save").exists());

        settings.fallback_chains = [("zh-tw".into(), vec!["zh-cn".into()]), ("zh-CN".into(), vec!["zh-TW".into()])].into();
        assert!(settings.normalized().unwrap_err().starts_with("CyclicLocaleChain"));
    }

    #[cfg(unix)]
    #[test]
    fn localization_preferences_reject_symlinks() {
        let stage = scratch();
        let inside = stage.path().join("inside");
        let outside = stage.path().join("outside");
        fs::create_dir(&inside).unwrap();
        save_user_locale(&outside, "fr-FR").unwrap();
        let before = fs::read(outside.join(USER_LOCALE_REL_PATH)).unwrap();
        let settings = ProjectLocalizationSettings { startup_policy: StartupLocalePolicy::SavedUserPreferenceOrDefault,
            supported_locales: vec!["en-US".into(), "fr-FR".into()], ..Default::default() };
        std::os::unix::fs::symlink(outside.join("Save"), inside.join("Save")).unwrap();
        assert!(save_user_locale(&inside, "en-US").is_err());
        assert_eq!(settings.startup_locale(&inside), "en-US");
        fs::remove_file(inside.join("Save")).unwrap();
        fs::create_dir(inside.join("Save")).unwrap();
        std::os::unix::fs::symlink(outside.join(USER_LOCALE_REL_PATH), inside.join(USER_LOCALE_REL_PATH)).unwrap();
        assert!(save_user_locale(&inside, "en-US").is_err());
        assert_eq!(settings.startup_locale(&inside), "en-US");
        assert_eq!(fs::read(outside.join(USER_LOCALE_REL_PATH)).unwrap(), before);
    }
}
