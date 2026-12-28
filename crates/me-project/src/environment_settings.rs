//! Project-wide HDRI skybox and default `SceneEnvironment` settings for `.mscene.ron` projects.

use serde::{Deserialize, Serialize};
#[cfg(feature = "ron-format")]
use std::io::ErrorKind;
use std::{fs, path::{Path, PathBuf}};

pub const PROJECT_ENVIRONMENT_SETTINGS_REL_PATH: &str = "ProjectSettings/EnvironmentSettings.ron";
pub const MAX_BACKGROUND_INTENSITY: f32 = 16.0;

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
        }
    }
}

impl ProjectEnvironmentSettings {
    /// Load `ProjectSettings/EnvironmentSettings.ron` if present and valid.
    /// Returns `None` when missing, unreadable, malformed, or out of range.
    #[cfg(feature = "ron-format")]
    pub fn load(project_root: &Path) -> Option<Self> {
        let path = project_root.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return None,
            Err(error) => {
                eprintln!("ProjectEnvironmentSettings: failed to read {}: {error}", path.display());
                return None;
            }
        };
        let mut settings: Self = match ron::from_str(text.trim_start_matches('\u{feff}')) {
            Ok(settings) => settings,
            Err(error) => {
                eprintln!("ProjectEnvironmentSettings: failed to parse {}: {error}", path.display());
                return None;
            }
        };
        settings.background_intensity = settings.background_intensity.filter(|value| value.is_finite());
        if !settings.is_valid() {
            eprintln!("ProjectEnvironmentSettings: ignored out-of-range values in {}", path.display());
            return None;
        }
        Some(settings)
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
            }
        );
        assert_eq!(loaded.resolve_hdr_path(&project), Some(fs::canonicalize(&hdr).unwrap()));

        let escape = ProjectEnvironmentSettings { hdr_texture: Some("../outside.hdr".into()), ..Default::default() };
        assert_eq!(escape.resolve_hdr_path(&project), None);

        let missing = ProjectEnvironmentSettings { hdr_texture: Some("assets/Textures/missing.hdr".into()), ..Default::default() };
        assert_eq!(missing.resolve_hdr_path(&project), None);
    }
}
