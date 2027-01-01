//! Per-platform mesh compression import settings stored in `.meta` sidecars.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum MeshCompression {
    #[default]
    Off,
    Low,
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum MeshPlatformTarget {
    #[default]
    Desktop,
    Web,
    Android,
    Ios,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct MeshPlatformCompression {
    pub desktop: Option<MeshCompression>,
    pub web: Option<MeshCompression>,
    pub android: Option<MeshCompression>,
    pub ios: Option<MeshCompression>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct MeshImportSettings {
    pub compression: MeshCompression,
    pub platform_overrides: MeshPlatformCompression,
}

impl MeshImportSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn effective_compression(&self, target: MeshPlatformTarget) -> MeshCompression {
        let override_level = match target {
            MeshPlatformTarget::Desktop => self.platform_overrides.desktop,
            MeshPlatformTarget::Web => self.platform_overrides.web,
            MeshPlatformTarget::Android => self.platform_overrides.android,
            MeshPlatformTarget::Ios => self.platform_overrides.ios,
        };
        override_level.unwrap_or(self.compression)
    }

    pub fn compression_tag(level: MeshCompression) -> &'static [u8] {
        match level {
            MeshCompression::Off => b"mesh_cmp_off_v1",
            MeshCompression::Low => b"mesh_cmp_low_v1",
            MeshCompression::Medium => b"mesh_cmp_med_v1",
            MeshCompression::High => b"mesh_cmp_high_v1",
        }
    }
}
