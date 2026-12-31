//! Project defaults for interactive native player presentation.

use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const FRAME_PACING_PATH: &str = "ProjectSettings/FramePacing.ron";
pub const MAX_TARGET_FRAME_RATE: u32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectFramePacing {
    pub schema_version: u32,
    pub target_frame_rate: Option<u32>,
    pub vsync: bool,
}

impl Default for ProjectFramePacing {
    fn default() -> Self { Self { schema_version: 1, target_frame_rate: None, vsync: true } }
}

impl ProjectFramePacing {
    pub fn frame_period(self) -> Option<Duration> {
        self.target_frame_rate.filter(|rate| (1..=MAX_TARGET_FRAME_RATE).contains(rate))
            .map(|rate| Duration::from_secs_f64(1.0 / f64::from(rate)))
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron(bytes: &[u8]) -> crate::Result<Self> {
        let invalid = |message: String| crate::ProjectError::at("InvalidFramePacing", std::path::Path::new(FRAME_PACING_PATH), message);
        let text = std::str::from_utf8(bytes).map_err(|error| invalid(error.to_string()))?;
        let settings: Self = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| invalid(error.to_string()))?;
        if settings.schema_version != 1 { return Err(invalid("expected schema_version 1".into())); }
        if settings.target_frame_rate.is_some() && settings.frame_period().is_none() {
            return Err(invalid(format!("target_frame_rate must be None or an integer from 1 to {MAX_TARGET_FRAME_RATE}")));
        }
        Ok(settings)
    }

    #[cfg(feature = "ron-format")]
    pub fn load(root: &std::path::Path) -> crate::Result<Self> {
        use std::{fs, io::ErrorKind, path::Path};
        let path = root.join(FRAME_PACING_PATH);
        let io_error = |error| crate::ProjectError::at("ReadFramePacingFailed", &path, error);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(io_error(error)),
            Ok(_) => {}
        }
        let root = root.canonicalize().map_err(io_error)?;
        let file = crate::contained_file(&root, Path::new(FRAME_PACING_PATH), "ReadFramePacingFailed")?;
        Self::from_ron(&fs::read(file).map_err(io_error)?)
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    #[test]
    fn frame_pacing_defaults_and_rate_bounds() {
        assert_eq!(ProjectFramePacing::from_ron(b"()").unwrap(), ProjectFramePacing::default());
        let settings = ProjectFramePacing::from_ron(b"(target_frame_rate:Some(25),vsync:false)").unwrap();
        assert_eq!(settings.frame_period(), Some(Duration::from_millis(40)));
        assert!(!settings.vsync);
        for input in ["(schema_version:2)", "(target_frame_rate:Some(0))", "(target_frame_rate:Some(1001))", "(target_frame_rate:Some(1.5))"] {
            assert!(ProjectFramePacing::from_ron(input.as_bytes()).is_err(), "{input}");
        }
    }
}
