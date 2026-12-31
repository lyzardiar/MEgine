//! Project-wide collision pairs. Scene layers keep their numeric identity across renames.
use serde::{Deserialize, Serialize};

pub const PHYSICS_LAYERS_PATH: &str = "ProjectSettings/PhysicsLayers.ron";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectPhysicsLayers {
    pub schema_version: u32,
    pub layers_2d: [u32; 32],
    pub layers_3d: [u32; 32],
}

impl Default for ProjectPhysicsLayers {
    fn default() -> Self { Self { schema_version: 1, layers_2d: [u32::MAX; 32], layers_3d: [u32::MAX; 32] } }
}

impl ProjectPhysicsLayers {
    pub fn allows(&self, is_3d: bool, a: u8, b: u8) -> bool {
        let rows = if is_3d { &self.layers_3d } else { &self.layers_2d };
        a < 32 && b < 32 && rows[a as usize] & (1 << b) != 0
    }

    /// Change both directions, including the diagonal. Invalid or unchanged pairs are no-ops.
    pub fn set_pair(&mut self, is_3d: bool, a: u8, b: u8, enabled: bool) -> bool {
        if a >= 32 || b >= 32 || self.allows(is_3d, a, b) == enabled { return false; }
        let rows = if is_3d { &mut self.layers_3d } else { &mut self.layers_2d };
        for (row, bit) in [(a, b), (b, a)] {
            if enabled { rows[row as usize] |= 1 << bit; } else { rows[row as usize] &= !(1 << bit); }
        }
        true
    }

    pub fn validate(&self) -> crate::Result<()> {
        let invalid = |message: String| crate::ProjectError::at("InvalidPhysicsLayers", std::path::Path::new(PHYSICS_LAYERS_PATH), message);
        if self.schema_version != 1 { return Err(invalid("expected schema_version 1".into())); }
        for (is_3d, label) in [(false, "2D"), (true, "3D")] {
            for a in 0..32 {
                for b in 0..a {
                    if self.allows(is_3d, a, b) != self.allows(is_3d, b, a) {
                        return Err(invalid(format!("{label} layers {b} and {a} must agree in both directions")));
                    }
                }
            }
        }
        Ok(())
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron(bytes: &[u8]) -> crate::Result<Self> {
        let invalid = |message: String| crate::ProjectError::at("InvalidPhysicsLayers", std::path::Path::new(PHYSICS_LAYERS_PATH), message);
        let text = std::str::from_utf8(bytes).map_err(|err| invalid(err.to_string()))?;
        let settings: Self = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|err| invalid(err.to_string()))?;
        settings.validate()?;
        Ok(settings)
    }

    #[cfg(feature = "ron-format")]
    pub fn load(root: &std::path::Path) -> crate::Result<Self> {
        crate::player_settings::load_settings(root, PHYSICS_LAYERS_PATH, "ReadPhysicsLayersFailed", Self::from_ron)
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    #[test]
    fn physics_layers_pairs_round_trip_and_keep_dimensions_independent() {
        let mut layers = ProjectPhysicsLayers::from_ron(b"()").unwrap();
        assert_eq!(layers, ProjectPhysicsLayers::default());
        assert!(layers.set_pair(false, 0, 31, false));
        assert!(!layers.allows(false, 31, 0));
        assert!(!layers.set_pair(false, 31, 0, false));
        assert!(layers.allows(true, 31, 0));
        assert!(layers.set_pair(true, 31, 31, false));
        assert!(!layers.allows(true, 31, 31));
        assert!(!layers.set_pair(true, 0, 32, false));
        assert!(!layers.allows(false, 255, 0));
        let text = ron::to_string(&layers).unwrap();
        assert_eq!(ProjectPhysicsLayers::from_ron(format!("\u{feff}{text}").as_bytes()).unwrap(), layers);
        assert!(layers.set_pair(false, 31, 0, true));
        assert!(layers.set_pair(true, 31, 31, true));
        assert_eq!(layers, ProjectPhysicsLayers::default());
    }

    #[test]
    fn physics_layers_reject_asymmetric_malformed_or_future_settings() {
        let mut layers = ProjectPhysicsLayers::default();
        layers.layers_3d[30] &= !(1 << 31);
        assert!(ProjectPhysicsLayers::from_ron(ron::to_string(&layers).unwrap().as_bytes()).unwrap_err().message.contains("3D layers 30 and 31"));
        for text in ["(schema_version:2)", "(layers_2d:(1,2))", "(layers3d:())"] {
            assert!(ProjectPhysicsLayers::from_ron(text.as_bytes()).is_err());
        }
    }
}
