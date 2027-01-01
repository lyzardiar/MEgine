//! Project-wide HDRI skybox and default `SceneEnvironment` settings for `.mscene.ron` projects.

use serde::{Deserialize, Serialize};
#[cfg(feature = "ron-format")]
use std::io::ErrorKind;
use std::{fs, path::{Path, PathBuf}};

#[cfg(all(feature = "ron-format", any(unix, windows)))]
mod revision;
#[cfg(all(feature = "ron-format", any(unix, windows)))]
pub use revision::EnvironmentRevision;
mod sky_wind;
pub use sky_wind::{FoliageWindConfig, ProceduralSkyConfig};
mod wave9;
pub use wave9::{ProjectSsrSettings, ProjectVolumetricFogSettings};

pub const PROJECT_ENVIRONMENT_SETTINGS_REL_PATH: &str = "ProjectSettings/EnvironmentSettings.ron";
pub const MAX_BACKGROUND_INTENSITY: f32 = 16.0;

/// Project override for the directional light atlas and filter. Distance belongs to the scene.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MainLightShadows {
    pub resolution: u32,
    pub soft_shadows: bool,
    pub softness: f32,
}

impl MainLightShadows {
    pub fn is_valid(self) -> bool {
        matches!(self.resolution, 1024 | 2048 | 4096) && (0.2..=2.0).contains(&self.softness)
    }
}

/// Optional project-level Depth of Field settings in `EnvironmentSettings.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectDofSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_dof_focus_distance")]
    pub focus_distance: f32,
    #[serde(default = "default_dof_aperture")]
    pub aperture: f32,
    #[serde(default = "default_dof_max_blur")]
    pub max_blur: f32,
}

fn default_dof_focus_distance() -> f32 { 10.0 }
fn default_dof_aperture() -> f32 { 4.0 }
fn default_dof_max_blur() -> f32 { 8.0 }

impl Default for ProjectDofSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            focus_distance: default_dof_focus_distance(),
            aperture: default_dof_aperture(),
            max_blur: default_dof_max_blur(),
        }
    }
}

impl ProjectDofSettings {
    pub fn is_valid(self) -> bool {
        (0.1..=10_000.0).contains(&self.focus_distance)
            && (1.0..=32.0).contains(&self.aperture)
            && (0.0..=32.0).contains(&self.max_blur)
    }
}

/// Optional project-level camera Motion Blur settings in `EnvironmentSettings.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectMotionBlurSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_mb_intensity")]
    pub intensity: f32,
    #[serde(default = "default_mb_samples")]
    pub sample_count: u32,
    #[serde(default = "default_mb_max_step")]
    pub max_uv_step: f32,
}

fn default_mb_intensity() -> f32 { 0.5 }
fn default_mb_samples() -> u32 { 8 }
fn default_mb_max_step() -> f32 { 0.06 }

impl Default for ProjectMotionBlurSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: default_mb_intensity(),
            sample_count: default_mb_samples(),
            max_uv_step: default_mb_max_step(),
        }
    }
}

impl ProjectMotionBlurSettings {
    pub fn is_valid(self) -> bool {
        (0.0..=2.0).contains(&self.intensity)
            && (2..=16).contains(&self.sample_count)
            && (0.005..=0.25).contains(&self.max_uv_step)
    }
}

/// Optional project-level Color Grading settings in `EnvironmentSettings.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectColorGradingSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub temperature: f32,
    #[serde(default)]
    pub tint: f32,
    #[serde(default)]
    pub contrast: f32,
    #[serde(default)]
    pub saturation: f32,
    #[serde(default)]
    pub lift: [f32; 3],
    #[serde(default)]
    pub gamma: [f32; 3],
    #[serde(default = "default_cg_gain")]
    pub gain: [f32; 3],
}

fn default_cg_gain() -> [f32; 3] { [1.0; 3] }

impl Default for ProjectColorGradingSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            temperature: 0.0,
            tint: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            lift: [0.0; 3],
            gamma: [0.0; 3],
            gain: default_cg_gain(),
        }
    }
}

impl ProjectColorGradingSettings {
    pub fn is_valid(self) -> bool {
        let unit = |v: f32| v.is_finite() && (-1.0..=1.0).contains(&v);
        unit(self.temperature)
            && unit(self.tint)
            && unit(self.contrast)
            && unit(self.saturation)
            && self.lift.into_iter().all(unit)
            && self.gamma.into_iter().all(unit)
            && self.gain.into_iter().all(|v| v.is_finite() && (0.0..=4.0).contains(&v))
    }
}

/// Optional project-level Vignette settings in `EnvironmentSettings.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectVignetteSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub intensity: f32,
    #[serde(default = "default_vignette_smoothness")]
    pub smoothness: f32,
    #[serde(default = "default_vignette_roundness")]
    pub roundness: f32,
    #[serde(default)]
    pub color: [f32; 3],
}

fn default_vignette_smoothness() -> f32 { 0.4 }
fn default_vignette_roundness() -> f32 { 1.0 }

impl Default for ProjectVignetteSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: 0.0,
            smoothness: default_vignette_smoothness(),
            roundness: default_vignette_roundness(),
            color: [0.0; 3],
        }
    }
}

impl ProjectVignetteSettings {
    pub fn is_valid(self) -> bool {
        self.intensity.is_finite() && (0.0..=1.0).contains(&self.intensity)
            && self.smoothness.is_finite() && (0.01..=1.0).contains(&self.smoothness)
            && self.roundness.is_finite() && (0.0..=1.0).contains(&self.roundness)
            && self.color.into_iter().all(|c| c.is_finite() && (0.0..=1.0).contains(&c))
    }
}

fn default_true() -> bool { true }
fn default_ambient_intensity() -> f32 { 1.0 }
fn default_ibl_intensity() -> f32 { 0.85 }
fn default_exposure_ev() -> f32 { 0.0 }
fn default_bloom_enabled() -> bool { true }
fn default_bloom_intensity() -> f32 { 0.22 }
fn default_bloom_threshold() -> f32 { 1.15 }
fn default_ssao_enabled() -> bool { true }
fn default_ssao_radius() -> f32 { 0.35 }
fn default_fog_enabled() -> bool { false }
fn default_fog_color() -> [f32; 3] { [0.58, 0.72, 0.86] }
fn default_fog_density() -> f32 { 0.012 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectEnvironmentSettings {
    #[serde(default)]
    pub hdr_texture: Option<String>,
    #[serde(default = "default_true")]
    pub background_enabled: bool,
    #[serde(default)]
    pub background_intensity: Option<f32>,
    #[serde(default = "default_true")]
    pub tone_mapping: bool,
    #[serde(default = "default_ambient_intensity")]
    pub ambient_intensity: f32,
    #[serde(default = "default_ibl_intensity")]
    pub ibl_intensity: f32,
    #[serde(default = "default_exposure_ev")]
    pub exposure_ev: f32,
    #[serde(default = "default_bloom_enabled")]
    pub bloom_enabled: bool,
    #[serde(default = "default_bloom_intensity")]
    pub bloom_intensity: f32,
    #[serde(default = "default_bloom_threshold")]
    pub bloom_threshold: f32,
    #[serde(default = "default_ssao_enabled")]
    pub ssao_enabled: bool,
    #[serde(default = "default_ssao_radius")]
    pub ssao_radius: f32,
    #[serde(default = "default_fog_enabled")]
    pub fog_enabled: bool,
    #[serde(default = "default_fog_color")]
    pub fog_color: [f32; 3],
    #[serde(default = "default_fog_density")]
    pub fog_density: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_light_shadows: Option<MainLightShadows>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dof: Option<ProjectDofSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_blur: Option<ProjectMotionBlurSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_grading: Option<ProjectColorGradingSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vignette: Option<ProjectVignetteSettings>,
    #[serde(default, skip_serializing_if = "ProceduralSkyConfig::is_default")]
    pub procedural_sky: ProceduralSkyConfig,
    #[serde(default, skip_serializing_if = "FoliageWindConfig::is_default")]
    pub foliage_wind: FoliageWindConfig,
    #[serde(default, skip_serializing_if = "ProjectSsrSettings::is_default")]
    pub ssr: ProjectSsrSettings,
    #[serde(default, skip_serializing_if = "ProjectVolumetricFogSettings::is_default")]
    pub volumetric_fog: ProjectVolumetricFogSettings,
    #[serde(default, skip_serializing_if = "crate::quality_settings::ProjectTransparencyMode::is_default")]
    pub transparency_mode: crate::quality_settings::ProjectTransparencyMode,
}

impl Default for ProjectEnvironmentSettings {
    fn default() -> Self {
        Self {
            hdr_texture: None,
            background_enabled: true,
            background_intensity: None,
            tone_mapping: true,
            ambient_intensity: default_ambient_intensity(),
            ibl_intensity: default_ibl_intensity(),
            exposure_ev: default_exposure_ev(),
            bloom_enabled: default_bloom_enabled(),
            bloom_intensity: default_bloom_intensity(),
            bloom_threshold: default_bloom_threshold(),
            ssao_enabled: default_ssao_enabled(),
            ssao_radius: default_ssao_radius(),
            fog_enabled: default_fog_enabled(),
            fog_color: default_fog_color(),
            fog_density: default_fog_density(),
            main_light_shadows: None,
            dof: None,
            motion_blur: None,
            color_grading: None,
            vignette: None,
            procedural_sky: ProceduralSkyConfig::default(),
            foliage_wind: FoliageWindConfig::default(),
            ssr: ProjectSsrSettings::default(),
            volumetric_fog: ProjectVolumetricFogSettings::default(),
            transparency_mode: crate::quality_settings::ProjectTransparencyMode::default(),
        }
    }
}

impl ProjectEnvironmentSettings {
    #[cfg(feature = "ron-format")]
    pub fn from_ron_bytes(bytes: &[u8]) -> crate::Result<Self> {
        let invalid = |message: String| crate::ProjectError::new("InvalidEnvironmentSettings", message);
        let text = std::str::from_utf8(bytes).map_err(|e| invalid(e.to_string()))?;
        let mut settings: Self = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| invalid(e.to_string()))?;
        settings.background_intensity = settings.background_intensity.filter(|value| value.is_finite());
        if settings.main_light_shadows.is_some_and(|shadows| !shadows.is_valid()) {
            return Err(invalid("Main light shadows require a 1024, 2048 or 4096 atlas and softness in 0.2..=2.0".into()));
        }
        if settings.dof.is_some_and(|dof| !dof.is_valid()) {
            return Err(invalid("DOF settings out of range".into()));
        }
        if settings.motion_blur.is_some_and(|mb| !mb.is_valid()) {
            return Err(invalid("Motion blur settings out of range".into()));
        }
        if settings.color_grading.is_some_and(|cg| !cg.is_valid()) {
            return Err(invalid("Color grading settings out of range".into()));
        }
        if settings.vignette.is_some_and(|v| !v.is_valid()) {
            return Err(invalid("Vignette settings out of range".into()));
        }
        if !settings.procedural_sky.is_valid() {
            return Err(invalid("Procedural sky settings out of range".into()));
        }
        if !settings.foliage_wind.is_valid() {
            return Err(invalid("Foliage wind settings out of range".into()));
        }
        if !settings.ssr.is_valid() {
            return Err(invalid("SSR settings out of range".into()));
        }
        if !settings.volumetric_fog.is_valid() {
            return Err(invalid("Volumetric fog settings out of range".into()));
        }
        if !settings.is_valid() { return Err(invalid("Environment settings out of range".into())); }
        Ok(settings)
    }

    /// Load `ProjectSettings/EnvironmentSettings.ron` if present and valid.
    /// Returns `None` when missing, unreadable, malformed, or out of range.
    #[cfg(feature = "ron-format")]
    pub fn load(project_root: &Path) -> Option<Self> {
        let path = project_root.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return None,
            Err(error) => {
                eprintln!("ProjectEnvironmentSettings: failed to read {}: {error}", path.display());
                return None;
            }
        };
        Self::from_ron_bytes(&bytes).inspect_err(|error| eprintln!("ProjectEnvironmentSettings: {}: {error}", path.display())).ok()
    }

    /// Resolve `hdr_texture` as a regular file contained inside `project_root`.
    pub fn resolve_hdr_path(&self, project_root: &Path) -> Option<PathBuf> {
        let rel = self.hdr_texture.as_deref().map(str::trim).filter(|s| !s.is_empty())?;
        let root = fs::canonicalize(project_root).ok()?;
        crate::contained_file(&root, Path::new(rel), "MissingHdrTexture").ok()
    }

    fn is_valid(&self) -> bool {
        let ranges = [
            (self.background_intensity.unwrap_or(0.0), 0.0, MAX_BACKGROUND_INTENSITY),
            (self.ambient_intensity, 0.0, 8.0),
            (self.ibl_intensity, 0.0, 8.0),
            (self.exposure_ev, -12.0, 12.0),
            (self.bloom_intensity, 0.0, 8.0),
            (self.bloom_threshold, 0.0, 16.0),
            (self.ssao_radius, 0.0, 8.0),
            (self.fog_density, 0.0, 1.0),
        ];
        ranges.into_iter().all(|(value, min, max)| (min..=max).contains(&value))
            && self.fog_color.into_iter().all(|c| (0.0..=1.0).contains(&c))
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    fn write_settings(project: &Path, ron_text: &str) {
        let path = project.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, ron_text).unwrap();
    }

    #[test]
    fn environment_settings_missing_returns_none() {
        let temp = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        assert_eq!(ProjectEnvironmentSettings::load(temp.path()), None);
    }

    #[test]
    fn environment_settings_parses_defaults_and_rejects_invalid() {
        let temp = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = temp.path();

        write_settings(project, "()");
        assert_eq!(ProjectEnvironmentSettings::load(project), Some(ProjectEnvironmentSettings::default()));

        write_settings(project, "(ambient_intensity: 0.45, fog_enabled: true)");
        assert_eq!(
            ProjectEnvironmentSettings::load(project),
            Some(ProjectEnvironmentSettings {
                ambient_intensity: 0.45,
                fog_enabled: true,
                ..ProjectEnvironmentSettings::default()
            })
        );

        write_settings(project, "(ambient_intensity: ");
        assert_eq!(ProjectEnvironmentSettings::load(project), None);

        write_settings(project, "(exposure_ev: 99.0)");
        assert_eq!(ProjectEnvironmentSettings::load(project), None);

        write_settings(project, "(fog_color: (0.5, -0.1, 0.5))");
        assert_eq!(ProjectEnvironmentSettings::load(project), None);
    }

    #[test]
    fn environment_settings_validates_background_gain_and_ignores_nonfinite_gain() {
        let temp = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = temp.path();
        for value in ["-0.25", "16.25"] {
            write_settings(project, &format!("(background_intensity: Some({value}))"));
            assert_eq!(ProjectEnvironmentSettings::load(project), None);
        }
        for value in ["NaN", "inf", "-inf"] {
            write_settings(project, &format!("(background_intensity: Some({value}), ibl_intensity: 0.25)"));
            let settings = ProjectEnvironmentSettings::load(project).unwrap();
            assert_eq!((settings.background_intensity, settings.ibl_intensity), (None, 0.25));
        }
    }

    #[test]
    fn environment_settings_parses_full_ron_and_resolves_hdr() {
        let temp = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = temp.path().join("project");
        let outside = temp.path().join("outside.hdr");
        let hdr = project.join("assets/Textures/experiment.hdr");
        fs::create_dir_all(hdr.parent().unwrap()).unwrap();
        fs::write(&hdr, b"hdr").unwrap();
        fs::write(&outside, b"hdr").unwrap();

        write_settings(
            &project,
            r#"(
                hdr_texture: Some("assets/Textures/experiment.hdr"),
                background_enabled: false,
                background_intensity: Some(0.0),
                tone_mapping: false,
                ambient_intensity: 0.4,
                ibl_intensity: 1.25,
                exposure_ev: -0.5,
                bloom_enabled: false,
                bloom_intensity: 0.3,
                bloom_threshold: 1.8,
                ssao_enabled: false,
                ssao_radius: 0.6,
                fog_enabled: true,
                fog_color: (0.2, 0.3, 0.4),
                fog_density: 0.025,
            )"#,
        );

        let loaded = ProjectEnvironmentSettings::load(&project).unwrap();
        assert_eq!(
            loaded,
            ProjectEnvironmentSettings {
                hdr_texture: Some("assets/Textures/experiment.hdr".into()),
                background_enabled: false,
                background_intensity: Some(0.0),
                tone_mapping: false,
                ambient_intensity: 0.4,
                ibl_intensity: 1.25,
                exposure_ev: -0.5,
                bloom_enabled: false,
                bloom_intensity: 0.3,
                bloom_threshold: 1.8,
                ssao_enabled: false,
                ssao_radius: 0.6,
                fog_enabled: true,
                fog_color: [0.2, 0.3, 0.4],
                fog_density: 0.025,
                main_light_shadows: None,
                dof: None,
                motion_blur: None,
                color_grading: None,
                vignette: None,
                procedural_sky: ProceduralSkyConfig::default(),
                foliage_wind: FoliageWindConfig::default(),
                ssr: ProjectSsrSettings::default(),
                volumetric_fog: ProjectVolumetricFogSettings::default(),
                transparency_mode: crate::quality_settings::ProjectTransparencyMode::default(),
            }
        );
        assert_eq!(loaded.resolve_hdr_path(&project), Some(fs::canonicalize(&hdr).unwrap()));

        let escape = ProjectEnvironmentSettings { hdr_texture: Some("../outside.hdr".into()), ..Default::default() };
        assert_eq!(escape.resolve_hdr_path(&project), None);

        let missing = ProjectEnvironmentSettings { hdr_texture: Some("assets/Textures/missing.hdr".into()), ..Default::default() };
        assert_eq!(missing.resolve_hdr_path(&project), None);
    }

    #[test]
    fn color_grading_and_vignette_ron_roundtrip_and_legacy_omission() {
        let temp = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = temp.path();

        // Legacy RON omitting both sections loads as None.
        write_settings(project, "(exposure_ev: 0.25)");
        let legacy = ProjectEnvironmentSettings::load(project).unwrap();
        assert_eq!(legacy.color_grading, None);
        assert_eq!(legacy.vignette, None);
        let serialized_legacy = ron::to_string(&legacy).unwrap();
        assert!(!serialized_legacy.contains("color_grading"));
        assert!(!serialized_legacy.contains("vignette"));

        let authored = ProjectEnvironmentSettings {
            color_grading: Some(ProjectColorGradingSettings {
                enabled: true,
                temperature: 0.35,
                tint: -0.15,
                contrast: 0.2,
                saturation: -0.3,
                lift: [0.01, 0.0, -0.02],
                gamma: [0.1, 0.05, -0.05],
                gain: [1.1, 1.0, 0.9],
            }),
            vignette: Some(ProjectVignetteSettings {
                enabled: true,
                intensity: 0.45,
                smoothness: 0.6,
                roundness: 0.8,
                color: [0.05, 0.02, 0.08],
            }),
            ..Default::default()
        };
        let ron_text = ron::to_string(&authored).unwrap();
        let roundtrip = ProjectEnvironmentSettings::from_ron_bytes(ron_text.as_bytes()).unwrap();
        assert_eq!(roundtrip, authored);

        // Out-of-range values are rejected cleanly.
        assert!(ProjectEnvironmentSettings::from_ron_bytes(b"(color_grading: Some((gain: (5.0, 1.0, 1.0))))").is_err());
        assert!(ProjectEnvironmentSettings::from_ron_bytes(b"(vignette: Some((smoothness: 0.0)))").is_err());
    }
}
