//! Project font stack persistence and the four on-disk configuration states.

use crate::{ProjectError, Result, atomic_ron};
use me_base::{FontAssetRef, FontFaceKey, MAX_FALLBACK_FONTS};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io::ErrorKind, path::{Path, PathBuf}};

pub const PROJECT_FONT_SETTINGS_REL_PATH: &str = "ProjectSettings/FontSettings.ron";
const SCHEMA_VERSION: u32 = 1;

fn default_schema_v1() -> u32 { SCHEMA_VERSION }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFontSettings {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_font: Option<FontAssetRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback_fonts: Vec<FontAssetRef>,
    #[serde(default)]
    pub allow_system_fallback: bool,
}

impl Default for ProjectFontSettings {
    fn default() -> Self {
        Self { schema_version: SCHEMA_VERSION, default_font: None, fallback_fonts: Vec::new(), allow_system_fallback: false }
    }
}

#[derive(Clone, Debug)]
pub enum ProjectFontSettingsState {
    Legacy,
    Deterministic(ProjectFontSettings),
    HostFallback(ProjectFontSettings),
    Quarantined(ProjectError),
}

impl ProjectFontSettingsState {
    pub fn for_runtime(self) -> (ProjectFontSettings, Option<ProjectError>) {
        match self {
            Self::Legacy => (ProjectFontSettings::legacy_default(), None),
            Self::Deterministic(settings) | Self::HostFallback(settings) => (settings, None),
            Self::Quarantined(error) => (ProjectFontSettings::legacy_default(), Some(error)),
        }
    }
}

impl ProjectFontSettings {
    pub fn legacy_default() -> Self { Self { allow_system_fallback: true, ..Self::default() } }

    /// A missing file preserves the host fallback used by legacy projects. Build callers receive errors for corrupt settings.
    pub fn load(project: &Path) -> Result<Self> {
        Ok(read(project)?.unwrap_or_else(Self::legacy_default))
    }

    pub fn load_state(project: &Path) -> ProjectFontSettingsState {
        match read(project) {
            Ok(None) => ProjectFontSettingsState::Legacy,
            Ok(Some(settings)) if settings.allow_system_fallback => ProjectFontSettingsState::HostFallback(settings),
            Ok(Some(settings)) => ProjectFontSettingsState::Deterministic(settings),
            Err(error) => ProjectFontSettingsState::Quarantined(error),
        }
    }

    /// Decode configuration bytes read from disk or a packaged VFS.
    pub fn from_ron(text: &str) -> Result<Self> {
        let settings: Self = ron::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|error| ProjectError::at("InvalidFontSettings", Path::new(PROJECT_FONT_SETTINGS_REL_PATH), error))?;
        settings.validate()?;
        Ok(settings)
    }

    /// Parse the same settings from a verified preload entry.
    pub fn from_ron_bytes(bytes: &[u8]) -> Result<Self> {
        let text = std::str::from_utf8(bytes)
            .map_err(|error| ProjectError::at("InvalidFontSettings", Path::new(PROJECT_FONT_SETTINGS_REL_PATH), error))?;
        Self::from_ron(text)
    }

    pub fn ordered_refs(&self) -> impl Iterator<Item = &FontAssetRef> {
        self.default_font.iter().chain(&self.fallback_fonts)
    }

    /// Keep the first occurrence of each resolved face and retain every unresolved author's slot.
    pub fn dedup_resolved(&mut self, mut resolve: impl FnMut(&FontAssetRef) -> Option<FontFaceKey>) -> usize {
        let mut seen = HashSet::new();
        if let Some(key) = self.default_font.as_ref().and_then(&mut resolve) { seen.insert(key); }
        let previous = self.fallback_fonts.len();
        self.fallback_fonts.retain(|reference| resolve(reference).is_none_or(|key| seen.insert(key)));
        previous - self.fallback_fonts.len()
    }

    pub fn save(&self, project: &Path) -> Result<()> {
        self.validate()?;
        let exists = read(project)?.is_some();
        write(self, project, exists)
    }

    /// The explicit reset action can replace quarantined bytes with deterministic defaults.
    pub fn overwrite_default(project: &Path) -> Result<()> { write(&Self::default(), project, true) }

    fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ProjectError::new("UnsupportedFontSettingsVersion", format!("{} (expected {SCHEMA_VERSION})", self.schema_version)));
        }
        if self.fallback_fonts.len() > MAX_FALLBACK_FONTS {
            return Err(ProjectError::new("TooManyFallbackFonts", format!("{} (maximum {MAX_FALLBACK_FONTS})", self.fallback_fonts.len())));
        }
        Ok(())
    }
}

fn read(project: &Path) -> Result<Option<ProjectFontSettings>> {
    let (path, exists) = settings_path(project)?;
    if !exists { return Ok(None); }
    let text = fs::read_to_string(&path).map_err(|error| ProjectError::at("ReadFontSettingsFailed", &path, error))?;
    ProjectFontSettings::from_ron(&text).map(Some)
}

fn write(settings: &ProjectFontSettings, project: &Path, replace: bool) -> Result<()> {
    let (path, _) = settings_path(project)?;
    let parent = path.parent().expect("fixed font settings parent");
    fs::create_dir_all(parent).map_err(|error| ProjectError::at("WriteFontSettingsFailed", parent, error))?;
    atomic_ron(&path, settings, replace)
}

fn settings_path(project: &Path) -> Result<(PathBuf, bool)> {
    let path = project.join(PROJECT_FONT_SETTINGS_REL_PATH);
    for (entry, directory) in [(path.parent().unwrap(), true), (path.as_path(), false)] {
        let meta = match fs::symlink_metadata(entry) {
            Ok(meta) => meta,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok((path.clone(), false)),
            Err(error) => return Err(ProjectError::at("ReadFontSettingsFailed", entry, error)),
        };
        #[cfg(windows)]
        let link = std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0;
        #[cfg(not(windows))]
        let link = meta.is_symlink();
        if link || (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
            return Err(ProjectError::at("InvalidFontSettingsPath", entry, "expected a regular file or directory"));
        }
    }
    Ok((path, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::AssetGuid;

    #[test]
    fn font_settings_four_states_and_quarantine() {
        let temp = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = temp.path();
        let path = project.join(PROJECT_FONT_SETTINGS_REL_PATH);
        assert!(matches!(ProjectFontSettings::load_state(project), ProjectFontSettingsState::Legacy));
        assert_eq!(ProjectFontSettings::load(project).unwrap(), ProjectFontSettings::legacy_default());
        assert!(!path.parent().unwrap().exists());

        ProjectFontSettings::default().save(project).unwrap();
        assert!(matches!(ProjectFontSettings::load_state(project), ProjectFontSettingsState::Deterministic(value) if !value.allow_system_fallback));
        ProjectFontSettings::legacy_default().save(project).unwrap();
        assert!(matches!(ProjectFontSettings::load_state(project), ProjectFontSettingsState::HostFallback(value) if value.allow_system_fallback));

        for (invalid, code) in [("(schema_version:", "InvalidFontSettings"), ("(schema_version: 2)", "UnsupportedFontSettingsVersion")] {
            fs::write(&path, invalid).unwrap();
            let state = ProjectFontSettings::load_state(project);
            assert!(matches!(state, ProjectFontSettingsState::Quarantined(_)));
            let (runtime, error) = state.for_runtime();
            assert!(runtime.allow_system_fallback);
            assert_eq!(error.unwrap().code, code);
            assert_eq!(ProjectFontSettings::load(project).unwrap_err().code, code);
            assert!(ProjectFontSettings::default().save(project).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
        }
        ProjectFontSettings::overwrite_default(project).unwrap();
        assert_eq!(ProjectFontSettings::load(project).unwrap(), ProjectFontSettings::default());
        assert_eq!(ProjectFontSettings::from_ron("()").unwrap(), ProjectFontSettings::default());
    }

    #[test]
    fn font_settings_dedup_resolved_face_keeps_order_and_broken_slots() {
        let face = AssetGuid::from_hash(b"collection");
        let font = |path: &str| FontAssetRef { guid: Some(face), path: path.into() };
        let mut settings = ProjectFontSettings {
            default_font: Some(font("assets/Main.ttc")),
            fallback_fonts: vec![font("assets/Main alias.ttc"), font("assets/Missing.ttc"), font("assets/Other face.ttc"),
                font("assets/Missing.ttc"), font("assets/Other alias.ttc")],
            ..ProjectFontSettings::default()
        };
        let removed = settings.dedup_resolved(|reference| {
            (!reference.path.contains("Missing")).then_some(FontFaceKey { guid: face, face_index: u32::from(reference.path.contains("Other")) })
        });
        assert_eq!(removed, 2);
        assert_eq!(settings.ordered_refs().map(|reference| reference.path.as_str()).collect::<Vec<_>>(),
            ["assets/Main.ttc", "assets/Missing.ttc", "assets/Other face.ttc", "assets/Missing.ttc"]);
        settings.fallback_fonts = vec![font("assets/Unresolved.ttc"); MAX_FALLBACK_FONTS];
        assert!(settings.validate().is_ok());
        settings.fallback_fonts.push(font("assets/Seventeenth.ttc"));
        let raw = ron::to_string(&settings).unwrap();
        assert_eq!(ProjectFontSettings::from_ron(&raw).unwrap_err().code, "TooManyFallbackFonts");
    }
}
