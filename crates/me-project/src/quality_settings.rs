//! Project quality presets persisted in `ProjectSettings/QualitySettings.ron`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

pub const QUALITY_SETTINGS_PATH: &str = "ProjectSettings/QualitySettings.ron";
pub const QUALITY_SETTINGS_SCHEMA_VERSION: u32 = 1;
pub const MAX_QUALITY_PRESETS: usize = 16;
pub const MAX_QUALITY_NAME_CHARS: usize = 64;
pub const MIN_RENDER_SCALE: f32 = 0.5;
pub const MAX_RENDER_SCALE: f32 = 2.0;
pub const MIN_SHADOW_DISTANCE: f32 = 1.0;
pub const MAX_SHADOW_DISTANCE: f32 = 160.0;
pub const MAX_SHADOW_CASCADES: u8 = 4;

/// Base URP quality tier matching `me_render::UrpQualityTier`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum QualityTier {
    Performant,
    Balanced,
    HighFidelity,
    #[default]
    Ultra,
}

/// Anti-aliasing policy matching `me_render::AntiAliasingMode`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum QualityAntiAliasing {
    Disabled,
    FxaaQuality,
    #[default]
    Msaa4x,
    Taa,
}

/// Anisotropic texture filtering policy matching `me_render::AnisotropicMode`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum QualityAnisotropicFiltering {
    Disabled,
    PerTexture8x,
    #[default]
    Forced16x,
}

/// Target platform key for per-platform quality level overrides.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum QualityPlatform {
    #[default]
    Desktop,
    Web,
    Android,
    Ios,
}

/// Transparency rendering technique shared by quality presets and environment settings.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum ProjectTransparencyMode {
    #[default]
    SortedAlpha,
    WeightedBlendedOit,
}

impl ProjectTransparencyMode {
    pub fn is_default(&self) -> bool {
        *self == Self::SortedAlpha
    }
}

/// Single named project quality preset mapped to `RenderPipelineAsset` settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct QualityPresetDef {
    pub name: String,
    pub base_tier: QualityTier,
    pub render_scale: f32,
    pub anti_aliasing: QualityAntiAliasing,
    pub shadow_resolution: u32,
    pub shadow_cascades: u8,
    pub shadow_distance: f32,
    pub ssao_enabled: bool,
    pub bloom_enabled: bool,
    pub hdr_enabled: bool,
    pub anisotropic_filtering: QualityAnisotropicFiltering,
    #[serde(default, skip_serializing_if = "ProjectTransparencyMode::is_default")]
    pub transparency_mode: ProjectTransparencyMode,
}

impl Default for QualityPresetDef {
    fn default() -> Self {
        Self::ultra()
    }
}

impl QualityPresetDef {
    pub fn performant() -> Self {
        Self {
            name: "Performant".into(),
            base_tier: QualityTier::Performant,
            render_scale: 1.0,
            anti_aliasing: QualityAntiAliasing::Disabled,
            shadow_resolution: 1024,
            shadow_cascades: 1,
            shadow_distance: 55.0,
            ssao_enabled: false,
            bloom_enabled: false,
            hdr_enabled: true,
            anisotropic_filtering: QualityAnisotropicFiltering::Disabled,
            transparency_mode: ProjectTransparencyMode::SortedAlpha,
        }
    }

    pub fn balanced() -> Self {
        Self {
            name: "Balanced".into(),
            base_tier: QualityTier::Balanced,
            render_scale: 1.0,
            anti_aliasing: QualityAntiAliasing::FxaaQuality,
            shadow_resolution: 2048,
            shadow_cascades: 2,
            shadow_distance: 64.0,
            ssao_enabled: true,
            bloom_enabled: true,
            hdr_enabled: true,
            anisotropic_filtering: QualityAnisotropicFiltering::PerTexture8x,
            transparency_mode: ProjectTransparencyMode::SortedAlpha,
        }
    }

    pub fn high_fidelity() -> Self {
        Self {
            name: "HighFidelity".into(),
            base_tier: QualityTier::HighFidelity,
            render_scale: 1.0,
            anti_aliasing: QualityAntiAliasing::Msaa4x,
            shadow_resolution: 4096,
            shadow_cascades: 3,
            shadow_distance: 72.0,
            ssao_enabled: true,
            bloom_enabled: true,
            hdr_enabled: true,
            anisotropic_filtering: QualityAnisotropicFiltering::Forced16x,
            transparency_mode: ProjectTransparencyMode::SortedAlpha,
        }
    }

    pub fn ultra() -> Self {
        Self {
            name: "Ultra".into(),
            base_tier: QualityTier::Ultra,
            render_scale: 1.25,
            anti_aliasing: QualityAntiAliasing::Msaa4x,
            shadow_resolution: 4096,
            shadow_cascades: 4,
            shadow_distance: 72.0,
            ssao_enabled: true,
            bloom_enabled: true,
            hdr_enabled: true,
            anisotropic_filtering: QualityAnisotropicFiltering::Forced16x,
            transparency_mode: ProjectTransparencyMode::SortedAlpha,
        }
    }
}

/// Project-wide quality preset table and active preset index.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectQualitySettings {
    pub schema_version: u32,
    pub active_level: usize,
    pub presets: Vec<QualityPresetDef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub platform_overrides: BTreeMap<QualityPlatform, usize>,
}

impl Default for ProjectQualitySettings {
    fn default() -> Self {
        Self {
            schema_version: QUALITY_SETTINGS_SCHEMA_VERSION,
            // Matches `RenderPipelineAsset::default()` (`UrpQualityTier::Ultra`).
            active_level: 3,
            presets: vec![
                QualityPresetDef::performant(),
                QualityPresetDef::balanced(),
                QualityPresetDef::high_fidelity(),
                QualityPresetDef::ultra(),
            ],
            platform_overrides: BTreeMap::new(),
        }
    }
}

impl ProjectQualitySettings {
    pub fn validate(&self) -> crate::Result<()> {
        let invalid = |message: String| {
            crate::ProjectError::at(
                "InvalidQualitySettings",
                Path::new(QUALITY_SETTINGS_PATH),
                message,
            )
        };
        if self.schema_version != QUALITY_SETTINGS_SCHEMA_VERSION {
            return Err(invalid(format!(
                "expected schema_version {QUALITY_SETTINGS_SCHEMA_VERSION}"
            )));
        }
        if self.presets.is_empty() || self.presets.len() > MAX_QUALITY_PRESETS {
            return Err(invalid(format!(
                "presets must contain between 1 and {MAX_QUALITY_PRESETS} entries"
            )));
        }
        if self.active_level >= self.presets.len() {
            return Err(invalid(format!(
                "active_level {} is out of range for {} preset(s)",
                self.active_level,
                self.presets.len()
            )));
        }
        for (&platform, &level) in &self.platform_overrides {
            if level >= self.presets.len() {
                return Err(invalid(format!(
                    "platform override {platform:?} level {level} is out of range for {} preset(s)",
                    self.presets.len()
                )));
            }
        }
        let mut seen = HashSet::with_capacity(self.presets.len());
        for (index, preset) in self.presets.iter().enumerate() {
            let trimmed = preset.name.trim();
            if trimmed.is_empty()
                || preset.name.chars().count() > MAX_QUALITY_NAME_CHARS
                || preset.name.chars().any(char::is_control)
            {
                return Err(invalid(format!(
                    "preset {index}: name must be 1..={MAX_QUALITY_NAME_CHARS} printable characters"
                )));
            }
            if !seen.insert(trimmed.to_lowercase()) {
                return Err(invalid(format!(
                    "preset {index}: duplicate name \"{trimmed}\""
                )));
            }
            if !preset.render_scale.is_finite()
                || !(MIN_RENDER_SCALE..=MAX_RENDER_SCALE).contains(&preset.render_scale)
            {
                return Err(invalid(format!(
                    "preset \"{trimmed}\": render_scale must be finite within {MIN_RENDER_SCALE}..={MAX_RENDER_SCALE}"
                )));
            }
            if !matches!(preset.shadow_resolution, 1024 | 2048 | 4096) {
                return Err(invalid(format!(
                    "preset \"{trimmed}\": shadow_resolution must be 1024, 2048, or 4096"
                )));
            }
            if !(1..=MAX_SHADOW_CASCADES).contains(&preset.shadow_cascades) {
                return Err(invalid(format!(
                    "preset \"{trimmed}\": shadow_cascades must be within 1..={MAX_SHADOW_CASCADES}"
                )));
            }
            if !preset.shadow_distance.is_finite()
                || !(MIN_SHADOW_DISTANCE..=MAX_SHADOW_DISTANCE).contains(&preset.shadow_distance)
            {
                return Err(invalid(format!(
                    "preset \"{trimmed}\": shadow_distance must be finite within {MIN_SHADOW_DISTANCE}..={MAX_SHADOW_DISTANCE}"
                )));
            }
        }
        Ok(())
    }

    pub fn active_preset(&self) -> &QualityPresetDef {
        self.presets
            .get(self.active_level)
            .or_else(|| self.presets.first())
            .expect("validated ProjectQualitySettings has at least one preset")
    }

    pub fn active_level_for_platform(&self, platform: QualityPlatform) -> usize {
        self.platform_overrides
            .get(&platform)
            .copied()
            .filter(|&level| level < self.presets.len())
            .unwrap_or(self.active_level)
    }

    pub fn active_preset_for_platform(&self, platform: QualityPlatform) -> &QualityPresetDef {
        let level = self.active_level_for_platform(platform);
        self.presets
            .get(level)
            .or_else(|| self.presets.first())
            .expect("validated ProjectQualitySettings has at least one preset")
    }

    pub fn set_platform_override(
        &mut self,
        platform: QualityPlatform,
        level: Option<usize>,
    ) -> Result<(), String> {
        match level {
            Some(index) if index >= self.presets.len() => Err(format!(
                "platform override {platform:?} level {index} is out of range for {} preset(s)",
                self.presets.len()
            )),
            Some(index) => {
                self.platform_overrides.insert(platform, index);
                Ok(())
            }
            None => {
                self.platform_overrides.remove(&platform);
                Ok(())
            }
        }
    }

    pub fn active_preset_mut(&mut self) -> &mut QualityPresetDef {
        let index = if self.active_level < self.presets.len() {
            self.active_level
        } else {
            0
        };
        self.presets
            .get_mut(index)
            .expect("validated ProjectQualitySettings has at least one preset")
    }

    pub fn level_name(&self, index: usize) -> Option<&str> {
        self.presets.get(index).map(|preset| preset.name.as_str())
    }

    pub fn find_level_by_name(&self, name: &str) -> Option<usize> {
        let needle = name.trim();
        if needle.is_empty() {
            return None;
        }
        self.presets
            .iter()
            .position(|preset| preset.name.trim().eq_ignore_ascii_case(needle))
            .or_else(|| {
                let lowered = needle.to_lowercase();
                self.presets
                    .iter()
                    .position(|preset| preset.name.trim().to_lowercase() == lowered)
            })
    }

    pub fn set_active_level(&mut self, index: usize) -> bool {
        if index >= self.presets.len() {
            return false;
        }
        self.active_level = index;
        true
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron(bytes: &[u8]) -> crate::Result<Self> {
        let invalid = |message: String| {
            crate::ProjectError::at(
                "InvalidQualitySettings",
                Path::new(QUALITY_SETTINGS_PATH),
                message,
            )
        };
        let text = std::str::from_utf8(bytes).map_err(|err| invalid(err.to_string()))?;
        let settings: Self =
            ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|err| invalid(err.to_string()))?;
        settings.validate()?;
        Ok(settings)
    }

    #[cfg(feature = "ron-format")]
    pub fn load(root: &Path) -> crate::Result<Self> {
        crate::player_settings::load_settings(
            root,
            QUALITY_SETTINGS_PATH,
            "ReadQualitySettingsFailed",
            Self::from_ron,
        )
    }

    #[cfg(feature = "ron-format")]
    pub fn save(&self, root: &Path) -> crate::Result<()> {
        self.validate()?;
        let path = root.join(QUALITY_SETTINGS_PATH);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| crate::ProjectError::at("WriteQualitySettingsFailed", parent, err))?;
        }
        crate::atomic_ron(&path, self, true)
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    #[test]
    fn quality_settings_default_has_four_valid_presets_matching_ultra_default() {
        let settings = ProjectQualitySettings::default();
        assert_eq!(settings.schema_version, QUALITY_SETTINGS_SCHEMA_VERSION);
        assert_eq!(settings.presets.len(), 4);
        assert_eq!(settings.active_level, 3);
        assert_eq!(settings.active_preset().name, "Ultra");
        assert_eq!(settings.active_preset().base_tier, QualityTier::Ultra);
        assert_eq!(settings.active_preset().render_scale, 1.25);
        assert_eq!(settings.active_preset().shadow_resolution, 4096);
        assert_eq!(
            settings.active_preset().anisotropic_filtering,
            QualityAnisotropicFiltering::Forced16x
        );
        settings.validate().unwrap();
    }

    #[test]
    fn quality_settings_missing_file_returns_default_and_roundtrips_with_bom() {
        let dir = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = dir.path();
        assert_eq!(
            ProjectQualitySettings::load(root).unwrap(),
            ProjectQualitySettings::default()
        );
        assert!(!root.join("ProjectSettings").exists());

        let mut custom = ProjectQualitySettings::default();
        custom.active_level = 1;
        custom.presets[1].render_scale = 0.85;
        custom.presets[1].shadow_cascades = 3;
        custom.presets.push(QualityPresetDef {
            name: "Cinematic".into(),
            base_tier: QualityTier::Ultra,
            render_scale: 1.5,
            anti_aliasing: QualityAntiAliasing::Msaa4x,
            shadow_resolution: 4096,
            shadow_cascades: 4,
            shadow_distance: 120.0,
            ssao_enabled: true,
            bloom_enabled: true,
            hdr_enabled: true,
            anisotropic_filtering: QualityAnisotropicFiltering::Forced16x,
            transparency_mode: ProjectTransparencyMode::WeightedBlendedOit,
        });
        custom.save(root).unwrap();
        assert_eq!(ProjectQualitySettings::load(root).unwrap(), custom);

        let path = root.join(QUALITY_SETTINGS_PATH);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("\u{feff}{text}")).unwrap();
        assert_eq!(ProjectQualitySettings::load(root).unwrap(), custom);
    }

    #[test]
    fn quality_settings_lookup_is_case_insensitive() {
        let settings = ProjectQualitySettings::default();
        assert_eq!(settings.find_level_by_name("performant"), Some(0));
        assert_eq!(settings.find_level_by_name("BALANCED"), Some(1));
        assert_eq!(settings.find_level_by_name(" highfidelity "), Some(2));
        assert_eq!(settings.find_level_by_name("uLtRa"), Some(3));
        assert_eq!(settings.find_level_by_name(""), None);
        assert_eq!(settings.find_level_by_name("   "), None);
        assert_eq!(settings.find_level_by_name("Unknown"), None);
    }

    #[test]
    fn quality_settings_rejects_invalid_configurations() {
        let base = ProjectQualitySettings::default();

        assert!(ProjectQualitySettings { schema_version: 2, ..base.clone() }.validate().is_err());
        assert!(ProjectQualitySettings { presets: Vec::new(), active_level: 0, ..base.clone() }.validate().is_err());
        assert!(ProjectQualitySettings { active_level: 4, ..base.clone() }.validate().is_err());

        let too_many = (0..=MAX_QUALITY_PRESETS)
            .map(|i| QualityPresetDef { name: format!("Tier{i}"), ..Default::default() })
            .collect();
        assert!(ProjectQualitySettings { presets: too_many, active_level: 0, ..base.clone() }.validate().is_err());

        let mut dup = base.clone();
        dup.presets[1].name = "performant".into();
        assert!(dup.validate().is_err());

        let cases = [
            |s: &mut ProjectQualitySettings| s.presets[0].name = "  ".into(),
            |s: &mut ProjectQualitySettings| s.presets[0].name = "Bad\nName".into(),
            |s: &mut ProjectQualitySettings| s.presets[0].name = "A".repeat(MAX_QUALITY_NAME_CHARS + 1),
            |s: &mut ProjectQualitySettings| s.presets[0].render_scale = f32::NAN,
            |s: &mut ProjectQualitySettings| s.presets[0].render_scale = 0.25,
            |s: &mut ProjectQualitySettings| s.presets[0].render_scale = 2.5,
            |s: &mut ProjectQualitySettings| s.presets[0].shadow_resolution = 512,
            |s: &mut ProjectQualitySettings| s.presets[0].shadow_cascades = 0,
            |s: &mut ProjectQualitySettings| s.presets[0].shadow_cascades = 5,
            |s: &mut ProjectQualitySettings| s.presets[0].shadow_distance = f32::INFINITY,
            |s: &mut ProjectQualitySettings| s.presets[0].shadow_distance = 0.0,
            |s: &mut ProjectQualitySettings| s.presets[0].shadow_distance = 200.0,
        ];
        for (idx, mutate) in cases.into_iter().enumerate() {
            let mut settings = base.clone();
            mutate(&mut settings);
            assert!(settings.validate().is_err(), "case {idx} should fail validation");
        }

        assert!(ProjectQualitySettings::from_ron(b"(unknown_field:1)").is_err());
        assert!(ProjectQualitySettings::from_ron(b"broken").is_err());
    }

    #[test]
    fn quality_settings_platform_overrides_and_transparency_mode() {
        let mut settings = ProjectQualitySettings::default();
        let default_ron = ron::to_string(&settings).unwrap();
        assert!(!default_ron.contains("platform_overrides"));
        assert!(!default_ron.contains("transparency_mode"));
        assert_eq!(settings.active_level_for_platform(QualityPlatform::Android), settings.active_level);

        settings.set_platform_override(QualityPlatform::Android, Some(0)).unwrap();
        settings.set_platform_override(QualityPlatform::Web, Some(1)).unwrap();
        settings.presets[0].transparency_mode = ProjectTransparencyMode::WeightedBlendedOit;
        assert_eq!(settings.active_level_for_platform(QualityPlatform::Android), 0);
        assert_eq!(settings.active_preset_for_platform(QualityPlatform::Android).name, "Performant");
        assert_eq!(settings.active_preset_for_platform(QualityPlatform::Android).transparency_mode, ProjectTransparencyMode::WeightedBlendedOit);
        assert_eq!(settings.active_level_for_platform(QualityPlatform::Ios), 3);

        let ron_text = ron::to_string(&settings).unwrap();
        assert_eq!(ProjectQualitySettings::from_ron(ron_text.as_bytes()).unwrap(), settings);

        assert!(settings.set_platform_override(QualityPlatform::Desktop, Some(4)).is_err());
        settings.platform_overrides.insert(QualityPlatform::Ios, 99);
        assert!(settings.validate().is_err());
        assert_eq!(settings.active_level_for_platform(QualityPlatform::Ios), 3);

        settings.set_platform_override(QualityPlatform::Ios, None).unwrap();
        settings.validate().unwrap();
    }

    #[test]
    fn quality_settings_taa_roundtrips_and_validates() {
        let mut settings = ProjectQualitySettings::default();
        settings.presets[2].anti_aliasing = QualityAntiAliasing::Taa;
        settings.validate().unwrap();

        let ron_text = ron::to_string(&settings).unwrap();
        assert!(ron_text.contains("Taa"));
        let decoded = ProjectQualitySettings::from_ron(ron_text.as_bytes()).unwrap();
        assert_eq!(decoded, settings);
        assert_eq!(decoded.presets[2].anti_aliasing, QualityAntiAliasing::Taa);
    }
}
