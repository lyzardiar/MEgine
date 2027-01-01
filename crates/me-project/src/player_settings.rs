//! Desktop application identity and interactive window settings. Capture hosts own their viewport.
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};

pub const PLAYER_SETTINGS_PATH: &str = "ProjectSettings/Player.ron";
pub const MAX_TITLE_CHARS: usize = 128;
pub const MAX_WINDOW_DIMENSION: u32 = 16_384;
pub const MAX_APPLICATION_ID_BYTES: usize = 255;
pub const MAX_VERSION_BYTES: usize = 128;
pub const MAX_SPLASH_DURATION_SECONDS: f32 = 15.0;
pub const MAX_SPLASH_FADE_OUT_SECONDS: f32 = 5.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SplashSettings {
    pub enabled: bool,
    pub logo_guid: Option<AssetGuid>,
    pub background_color: [f32; 4],
    pub duration_seconds: f32,
    pub fade_out_seconds: f32,
}

impl Default for SplashSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            logo_guid: None,
            background_color: [0.06, 0.07, 0.09, 1.0],
            duration_seconds: 1.5,
            fade_out_seconds: 0.4,
        }
    }
}

impl SplashSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn sanitized(&self) -> Self {
        let default = Self::default();
        let background_color = [
            if self.background_color[0].is_finite() { self.background_color[0].clamp(0.0, 1.0) } else { default.background_color[0] },
            if self.background_color[1].is_finite() { self.background_color[1].clamp(0.0, 1.0) } else { default.background_color[1] },
            if self.background_color[2].is_finite() { self.background_color[2].clamp(0.0, 1.0) } else { default.background_color[2] },
            if self.background_color[3].is_finite() { self.background_color[3].clamp(0.0, 1.0) } else { default.background_color[3] },
        ];
        let duration_seconds = if self.duration_seconds.is_finite() {
            self.duration_seconds.clamp(0.0, MAX_SPLASH_DURATION_SECONDS)
        } else {
            default.duration_seconds
        };
        let fade_out_seconds = if self.fade_out_seconds.is_finite() {
            self.fade_out_seconds.clamp(0.0, MAX_SPLASH_FADE_OUT_SECONDS)
        } else {
            default.fade_out_seconds
        };
        Self {
            enabled: self.enabled,
            logo_guid: self.logo_guid,
            background_color,
            duration_seconds,
            fade_out_seconds,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowMode {
    #[default]
    Windowed,
    Maximized,
    Borderless,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectPlayerSettings {
    pub schema_version: u32,
    pub title: String,
    /// Physical pixels. None preserves Canvas portrait fitting and the player's defaults.
    pub resolution: Option<[u32; 2]>,
    pub mode: WindowMode,
    pub resizable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Source texture identity. Desktop packages contain a separate, bounded PNG.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_icon: Option<AssetGuid>,
    #[serde(default, skip_serializing_if = "SplashSettings::is_default")]
    pub splash: SplashSettings,
}

impl Default for ProjectPlayerSettings {
    fn default() -> Self {
        Self {
            schema_version: 1, title: "MEngine v2 Player".into(), resolution: None, mode: WindowMode::Windowed, resizable: true,
            application_id: None, version: None, window_icon: None, splash: SplashSettings::default(),
        }
    }
}

impl ProjectPlayerSettings {
    pub fn validate(&self) -> crate::Result<()> {
        let invalid = |message: String| crate::ProjectError::at("InvalidPlayerSettings", std::path::Path::new(PLAYER_SETTINGS_PATH), message);
        if self.schema_version != 1 { return Err(invalid("expected schema_version 1".into())); }
        if self.title.trim().is_empty() || self.title.chars().count() > MAX_TITLE_CHARS || self.title.chars().any(char::is_control) {
            return Err(invalid(format!("Use 1–{MAX_TITLE_CHARS} characters for the window title without control characters.")));
        }
        if self.resolution.is_some_and(|size| size.iter().any(|side| !(1..=MAX_WINDOW_DIMENSION).contains(side))) {
            return Err(invalid(format!("Width and height must each be 1–{MAX_WINDOW_DIMENSION} pixels.")));
        }
        if let Some(id) = &self.application_id {
            let valid_part = |part: &str| part.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
            if id.len() > MAX_APPLICATION_ID_BYTES || !id.contains('.') || !id.split('.').all(valid_part) {
                return Err(invalid("Use a dotted application ID such as com.studio.game. Start each part with a letter.".into()));
            }
        }
        if self.version.as_ref().is_some_and(|v| v.len() > MAX_VERSION_BYTES || semver::Version::parse(v).is_err()) {
            return Err(invalid("Use a semantic version such as 1.0.0 or 1.0.0-beta.1.".into()));
        }
        if self.window_icon.is_some_and(|guid| guid.is_zero()) { return Err(invalid("The window icon requires a nonzero texture GUID.".into())); }
        if self.splash.logo_guid.is_some_and(|guid| guid.is_zero()) {
            return Err(invalid("The splash logo requires a nonzero texture GUID.".into()));
        }
        if !self.splash.duration_seconds.is_finite() || !(0.0..=MAX_SPLASH_DURATION_SECONDS).contains(&self.splash.duration_seconds) {
            return Err(invalid(format!("Splash duration_seconds must be finite within 0.0..={MAX_SPLASH_DURATION_SECONDS}.")));
        }
        if !self.splash.fade_out_seconds.is_finite() || !(0.0..=MAX_SPLASH_FADE_OUT_SECONDS).contains(&self.splash.fade_out_seconds) {
            return Err(invalid(format!("Splash fade_out_seconds must be finite within 0.0..={MAX_SPLASH_FADE_OUT_SECONDS}.")));
        }
        if self.splash.background_color.iter().any(|c| !c.is_finite() || !(0.0..=1.0).contains(c)) {
            return Err(invalid("Splash background_color channels must be finite within 0.0..=1.0.".into()));
        }
        Ok(())
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron(bytes: &[u8]) -> crate::Result<Self> {
        let invalid = |message: String| crate::ProjectError::at("InvalidPlayerSettings", std::path::Path::new(PLAYER_SETTINGS_PATH), message);
        let text = std::str::from_utf8(bytes).map_err(|err| invalid(err.to_string()))?;
        let settings: Self = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|err| invalid(err.to_string()))?;
        settings.validate()?;
        Ok(settings)
    }

    #[cfg(feature = "ron-format")]
    pub fn load(root: &std::path::Path) -> crate::Result<Self> {
        load_settings(root, PLAYER_SETTINGS_PATH, "ReadPlayerSettingsFailed", Self::from_ron)
    }
}

#[cfg(feature = "ron-format")]
pub(crate) fn load_settings<T: Default>(root: &std::path::Path, relative: &str, code: &str, parse: fn(&[u8]) -> crate::Result<T>) -> crate::Result<T> {
    use std::{fs, io::{ErrorKind, Read}, path::Path};
    const LIMIT: u64 = 128 * 1024;
    let path = root.join(relative);
    let io_error = |err| crate::ProjectError::at(code, &path, err);
    match fs::symlink_metadata(&path) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(err) => return Err(io_error(err)),
        Ok(_) => {}
    }
    let root = root.canonicalize().map_err(io_error)?;
    let file = crate::contained_file(&root, Path::new(relative), code)?;
    let mut bytes = Vec::new();
    fs::File::open(file).map_err(io_error)?.take(LIMIT + 1).read_to_end(&mut bytes).map_err(io_error)?;
    if bytes.len() as u64 > LIMIT { return Err(crate::ProjectError::at(code, &path, "File exceeds 128 KiB.")); }
    parse(&bytes)
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    #[test]
    fn player_settings_identity_is_optional_validated_and_round_trips() {
        let mut value = ProjectPlayerSettings::from_ron(br#"(title:"Legacy")"#).unwrap();
        assert!(value.application_id.is_none() && value.version.is_none() && value.window_icon.is_none());
        value.application_id = Some("com.Studio_2.Star".into());
        value.version = Some("1.8.0-rc.2+pc.99".into());
        value.window_icon = Some(AssetGuid::from_hash(b"Star"));
        assert_eq!(ProjectPlayerSettings::from_ron(ron::to_string(&value).unwrap().as_bytes()).unwrap(), value);
        for id in ["", "one", ".example", "com.", "com..game", "a.1studio", "com.公司", "com.name ", "a.b/c", &"a.".repeat(130)] {
            assert!(ProjectPlayerSettings { application_id: Some(id.into()), ..value.clone() }.validate().is_err(), "{id}");
        }
        for version in ["", "1", "1.0", "v1.0.0", "1.01.0", "1.0.0 ", &format!("1.0.0-{}", "a".repeat(128))] {
            assert!(ProjectPlayerSettings { version: Some(version.into()), ..value.clone() }.validate().is_err(), "{version}");
        }
        value.window_icon = Some(AssetGuid([0; 16]));
        assert!(value.validate().is_err());
    }

    #[test]
    fn player_settings_defaults_round_trip_and_invalid_inputs() {
        let dir = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = dir.path();
        assert_eq!(ProjectPlayerSettings::load(root).unwrap(), ProjectPlayerSettings::default());
        assert!(!root.join("ProjectSettings").exists());
        std::fs::create_dir(root.join("ProjectSettings")).unwrap();
        let path = root.join(PLAYER_SETTINGS_PATH);
        for mode in [WindowMode::Windowed, WindowMode::Maximized, WindowMode::Borderless] {
            let settings = ProjectPlayerSettings { title: "星港 · Player".into(), resolution: Some([720, 1280]), mode, resizable: false, ..Default::default() };
            let ron = ron::to_string(&settings).unwrap();
            std::fs::write(&path, format!("\u{feff}{ron}")).unwrap();
            assert_eq!(ProjectPlayerSettings::load(root).unwrap(), settings);
        }
        for bad in ["(schema_version:0)", "(title:\" \")", "(title:\"a\\nb\")", "(resolution:Some((0,800)))",
            "(resolution:Some((1920,16385)))", "(resolution:Some((16,)))", "(mode:Unknown)", "(vsync:true)", "broken"] {
            std::fs::write(&path, bad).unwrap();
            assert!(ProjectPlayerSettings::load(root).is_err(), "{bad}");
        }
        assert!(ProjectPlayerSettings { title: "界".repeat(MAX_TITLE_CHARS + 1), ..Default::default() }.validate().is_err());
    }

    #[test]
    fn splash_settings_defaults_sanitizes_validates_and_preserves_legacy_ron() {
        let legacy = ProjectPlayerSettings::from_ron(br#"(title:"Legacy")"#).unwrap();
        assert!(legacy.splash.is_default());
        assert!(!ron::to_string(&legacy).unwrap().contains("splash"));

        let mut settings = legacy;
        settings.splash = SplashSettings {
            enabled: true,
            logo_guid: Some(AssetGuid::from_hash(b"logo")),
            background_color: [0.1, 0.2, 0.3, 1.0],
            duration_seconds: 2.5,
            fade_out_seconds: 0.75,
        };
        assert!(!settings.splash.is_default());
        let ron_text = ron::to_string(&settings).unwrap();
        assert_eq!(ProjectPlayerSettings::from_ron(ron_text.as_bytes()).unwrap(), settings);

        let dirty = SplashSettings {
            enabled: true,
            logo_guid: None,
            background_color: [f32::NAN, -0.5, 2.0, f32::INFINITY],
            duration_seconds: 99.0,
            fade_out_seconds: f32::NAN,
        };
        let clean = dirty.sanitized();
        let def = SplashSettings::default();
        assert_eq!(clean.background_color, [def.background_color[0], 0.0, 1.0, def.background_color[3]]);
        assert_eq!(clean.duration_seconds, MAX_SPLASH_DURATION_SECONDS);
        assert_eq!(clean.fade_out_seconds, def.fade_out_seconds);

        assert!(ProjectPlayerSettings { splash: SplashSettings { logo_guid: Some(AssetGuid::ZERO), ..Default::default() }, ..Default::default() }.validate().is_err());
        assert!(ProjectPlayerSettings { splash: SplashSettings { duration_seconds: 16.0, ..Default::default() }, ..Default::default() }.validate().is_err());
        assert!(ProjectPlayerSettings { splash: SplashSettings { fade_out_seconds: -0.1, ..Default::default() }, ..Default::default() }.validate().is_err());
        assert!(ProjectPlayerSettings { splash: SplashSettings { background_color: [0.0, f32::NAN, 0.0, 1.0], ..Default::default() }, ..Default::default() }.validate().is_err());
    }
}
