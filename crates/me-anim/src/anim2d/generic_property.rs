//! Generic component property catalog and value domains for 2D/3D clip tracks.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum GenericValueKind {
    Scalar,
    Vec2,
    Vec3,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum GenericDomain {
    Unit01,
    NonNegative,
    PositiveMin,
    Light2DIntensity,
    Light2DRadius,
    FovDeg,
    AudioVolume,
    AudioPitch,
    Unbounded,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum GenericProperty {
    LocalScale,
    LocalRotationZ,
    RectSizeDelta,
    MeshBaseColor,
    MeshOpacity,
    MeshMetallic,
    MeshRoughness,
    MeshEmissive,
    PointLightColor,
    PointLightIntensity,
    PointLightRange,
    DirLightColor,
    DirLightIntensity,
    SpotLightColor,
    SpotLightIntensity,
    SpotLightRange,
    Light2DColor,
    Light2DIntensity,
    Light2DRadius,
    CameraFov,
    CameraOrthoSize,
    AudioVolume,
    AudioPitch,
    PostProcessWeight,
}

impl GenericProperty {
    pub const ALL: [Self; 24] = [
        Self::LocalScale, Self::LocalRotationZ, Self::RectSizeDelta,
        Self::MeshBaseColor, Self::MeshOpacity, Self::MeshMetallic, Self::MeshRoughness, Self::MeshEmissive,
        Self::PointLightColor, Self::PointLightIntensity, Self::PointLightRange,
        Self::DirLightColor, Self::DirLightIntensity,
        Self::SpotLightColor, Self::SpotLightIntensity, Self::SpotLightRange,
        Self::Light2DColor, Self::Light2DIntensity, Self::Light2DRadius,
        Self::CameraFov, Self::CameraOrthoSize,
        Self::AudioVolume, Self::AudioPitch,
        Self::PostProcessWeight,
    ];

    pub fn value_kind(self) -> GenericValueKind {
        match self {
            Self::LocalScale | Self::MeshBaseColor | Self::MeshEmissive | Self::PointLightColor | Self::DirLightColor | Self::SpotLightColor | Self::Light2DColor => GenericValueKind::Vec3,
            Self::RectSizeDelta => GenericValueKind::Vec2,
            _ => GenericValueKind::Scalar,
        }
    }

    pub fn domain(self) -> GenericDomain {
        match self {
            Self::LocalScale | Self::LocalRotationZ | Self::RectSizeDelta => GenericDomain::Unbounded,
            Self::MeshBaseColor | Self::MeshOpacity | Self::MeshMetallic | Self::MeshRoughness | Self::PointLightColor | Self::DirLightColor | Self::SpotLightColor | Self::Light2DColor | Self::PostProcessWeight => GenericDomain::Unit01,
            Self::MeshEmissive | Self::PointLightIntensity | Self::DirLightIntensity | Self::SpotLightIntensity => GenericDomain::NonNegative,
            Self::PointLightRange | Self::SpotLightRange | Self::CameraOrthoSize => GenericDomain::PositiveMin,
            Self::Light2DIntensity => GenericDomain::Light2DIntensity,
            Self::Light2DRadius => GenericDomain::Light2DRadius,
            Self::CameraFov => GenericDomain::FovDeg,
            Self::AudioVolume => GenericDomain::AudioVolume,
            Self::AudioPitch => GenericDomain::AudioPitch,
        }
    }

    pub fn axis_count(self) -> usize {
        match self.value_kind() {
            GenericValueKind::Scalar => 1,
            GenericValueKind::Vec2 => 2,
            GenericValueKind::Vec3 => 3,
        }
    }

    pub fn is_color(self) -> bool {
        matches!(self, Self::MeshBaseColor | Self::PointLightColor | Self::DirLightColor | Self::SpotLightColor | Self::Light2DColor)
    }

    pub fn is_canvas(self) -> bool {
        matches!(self, Self::RectSizeDelta)
    }

    pub fn category(self) -> &'static str {
        match self {
            Self::LocalScale | Self::LocalRotationZ => "Transform",
            Self::RectSizeDelta => "RectTransform",
            Self::MeshBaseColor | Self::MeshOpacity | Self::MeshMetallic | Self::MeshRoughness | Self::MeshEmissive => "Mesh",
            Self::PointLightColor | Self::PointLightIntensity | Self::PointLightRange | Self::DirLightColor | Self::DirLightIntensity | Self::SpotLightColor | Self::SpotLightIntensity | Self::SpotLightRange | Self::Light2DColor | Self::Light2DIntensity | Self::Light2DRadius => "Lighting",
            Self::CameraFov | Self::CameraOrthoSize => "Camera",
            Self::AudioVolume | Self::AudioPitch => "Audio",
            Self::PostProcessWeight => "Post-Process",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::LocalScale => "Transform · Scale",
            Self::LocalRotationZ => "Transform · Rotation Z",
            Self::RectSizeDelta => "Rect · Size Delta",
            Self::MeshBaseColor => "Mesh · Base Color",
            Self::MeshOpacity => "Mesh · Opacity",
            Self::MeshMetallic => "Mesh · Metallic",
            Self::MeshRoughness => "Mesh · Roughness",
            Self::MeshEmissive => "Mesh · Emissive",
            Self::PointLightColor => "Point Light · Color",
            Self::PointLightIntensity => "Point Light · Intensity",
            Self::PointLightRange => "Point Light · Range",
            Self::DirLightColor => "Dir Light · Color",
            Self::DirLightIntensity => "Dir Light · Intensity",
            Self::SpotLightColor => "Spot Light · Color",
            Self::SpotLightIntensity => "Spot Light · Intensity",
            Self::SpotLightRange => "Spot Light · Range",
            Self::Light2DColor => "Light 2D · Color",
            Self::Light2DIntensity => "Light 2D · Intensity",
            Self::Light2DRadius => "Light 2D · Radius",
            Self::CameraFov => "Camera · FOV",
            Self::CameraOrthoSize => "Camera · Ortho Size",
            Self::AudioVolume => "Audio · Volume",
            Self::AudioPitch => "Audio · Pitch",
            Self::PostProcessWeight => "Post-Process · Weight",
        }
    }

    pub fn component_name(self) -> &'static str {
        match self {
            Self::LocalScale | Self::LocalRotationZ => "LocalTransform",
            Self::RectSizeDelta => "RectTransform",
            Self::MeshBaseColor | Self::MeshOpacity | Self::MeshMetallic | Self::MeshRoughness | Self::MeshEmissive => "MeshRenderer",
            Self::PointLightColor | Self::PointLightIntensity | Self::PointLightRange => "PointLight",
            Self::DirLightColor | Self::DirLightIntensity => "DirectionalLight",
            Self::SpotLightColor | Self::SpotLightIntensity | Self::SpotLightRange => "SpotLight",
            Self::Light2DColor | Self::Light2DIntensity | Self::Light2DRadius => "Light2D",
            Self::CameraFov | Self::CameraOrthoSize => "Camera3D",
            Self::AudioVolume | Self::AudioPitch => "AudioSource",
            Self::PostProcessWeight => "PostProcessVolume3D",
        }
    }

    pub fn axis_labels(self) -> &'static [&'static str] {
        match self {
            Self::LocalScale => &["X", "Y", "Z"],
            Self::LocalRotationZ => &["Deg"],
            Self::RectSizeDelta => &["W", "H"],
            Self::MeshBaseColor | Self::MeshEmissive | Self::PointLightColor | Self::DirLightColor | Self::SpotLightColor | Self::Light2DColor => &["R", "G", "B"],
            Self::MeshOpacity => &["A"],
            Self::MeshMetallic => &["Metallic"],
            Self::MeshRoughness => &["Roughness"],
            Self::PointLightIntensity | Self::DirLightIntensity | Self::SpotLightIntensity | Self::Light2DIntensity => &["Intensity"],
            Self::PointLightRange | Self::SpotLightRange => &["Range"],
            Self::Light2DRadius => &["Radius"],
            Self::CameraFov => &["FOV"],
            Self::CameraOrthoSize => &["Size"],
            Self::AudioVolume => &["Volume"],
            Self::AudioPitch => &["Pitch"],
            Self::PostProcessWeight => &["Weight"],
        }
    }

    pub fn clamp_scalar(self, v: f32) -> f32 {
        let v = if v.is_nan() { 0.0 } else { v.clamp(f32::MIN, f32::MAX) };
        match self.domain() {
            GenericDomain::Unit01 => v.clamp(0.0, 1.0),
            GenericDomain::NonNegative => v.max(0.0),
            GenericDomain::PositiveMin => v.max(0.001),
            GenericDomain::Light2DIntensity => v.clamp(0.0, 64.0),
            GenericDomain::Light2DRadius => v.clamp(0.001, 1024.0),
            GenericDomain::FovDeg => v.clamp(1.0, 179.0),
            GenericDomain::AudioVolume => v.clamp(0.0, 2.0),
            GenericDomain::AudioPitch => v.clamp(0.05, 4.0),
            GenericDomain::Unbounded => v,
        }
    }

    pub fn is_valid_scalar(self, v: f32) -> bool {
        v.is_finite()
            && match self.domain() {
                GenericDomain::Unit01 => (0.0..=1.0).contains(&v),
                GenericDomain::NonNegative => v >= 0.0,
                GenericDomain::PositiveMin => v > 0.0,
                GenericDomain::Light2DIntensity => (0.0..=64.0).contains(&v),
                GenericDomain::Light2DRadius => v > 0.0 && v <= 1024.0,
                GenericDomain::FovDeg => (1.0..=179.0).contains(&v),
                GenericDomain::AudioVolume => (0.0..=2.0).contains(&v),
                GenericDomain::AudioPitch => (0.05..=4.0).contains(&v),
                GenericDomain::Unbounded => true,
            }
    }
}
