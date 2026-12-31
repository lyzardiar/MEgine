//! Persist `PostProcessVolume3D` components in RON and `rkyv` binary scenes.

use me_render::post_fx_settings::{
    COLOR_GRADING_DEFAULT_CONTRAST, COLOR_GRADING_DEFAULT_GAIN, COLOR_GRADING_DEFAULT_GAMMA,
    COLOR_GRADING_DEFAULT_LIFT, COLOR_GRADING_DEFAULT_SATURATION,
    COLOR_GRADING_DEFAULT_TEMPERATURE, COLOR_GRADING_DEFAULT_TINT, VIGNETTE_DEFAULT_COLOR,
    VIGNETTE_DEFAULT_INTENSITY, VIGNETTE_DEFAULT_ROUNDNESS, VIGNETTE_DEFAULT_SMOOTHNESS,
};
use me_render::{ColorGradingSettings, PostProcessVolume3D, PostProcessVolumeShape, VignetteSettings};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

fn default_true() -> bool { true }
fn default_weight() -> f32 { 1.0 }
fn default_zero() -> f32 { 0.0 }
fn default_lift() -> [f32; 3] { COLOR_GRADING_DEFAULT_LIFT }
fn default_gamma() -> [f32; 3] { COLOR_GRADING_DEFAULT_GAMMA }
fn default_gain() -> [f32; 3] { COLOR_GRADING_DEFAULT_GAIN }
fn default_smoothness() -> f32 { VIGNETTE_DEFAULT_SMOOTHNESS }
fn default_roundness() -> f32 { VIGNETTE_DEFAULT_ROUNDNESS }
fn default_vignette_color() -> [f32; 3] { VIGNETTE_DEFAULT_COLOR }

#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub enum SerializedPostProcessVolumeShape {
    Box { half_extents: [f32; 3] },
    Sphere { radius: f32 },
}

impl Default for SerializedPostProcessVolumeShape {
    fn default() -> Self {
        Self::Box { half_extents: [5.0, 5.0, 5.0] }
    }
}

impl From<PostProcessVolumeShape> for SerializedPostProcessVolumeShape {
    fn from(shape: PostProcessVolumeShape) -> Self {
        match shape {
            PostProcessVolumeShape::Box { half_extents } => Self::Box { half_extents },
            PostProcessVolumeShape::Sphere { radius } => Self::Sphere { radius },
        }
    }
}

impl From<SerializedPostProcessVolumeShape> for PostProcessVolumeShape {
    fn from(shape: SerializedPostProcessVolumeShape) -> Self {
        match shape {
            SerializedPostProcessVolumeShape::Box { half_extents } => Self::Box { half_extents },
            SerializedPostProcessVolumeShape::Sphere { radius } => Self::Sphere { radius },
        }
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedColorGradingSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_zero")]
    pub temperature: f32,
    #[serde(default = "default_zero")]
    pub tint: f32,
    #[serde(default = "default_zero")]
    pub contrast: f32,
    #[serde(default = "default_zero")]
    pub saturation: f32,
    #[serde(default = "default_lift")]
    pub lift: [f32; 3],
    #[serde(default = "default_gamma")]
    pub gamma: [f32; 3],
    #[serde(default = "default_gain")]
    pub gain: [f32; 3],
}

impl Default for SerializedColorGradingSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            temperature: COLOR_GRADING_DEFAULT_TEMPERATURE,
            tint: COLOR_GRADING_DEFAULT_TINT,
            contrast: COLOR_GRADING_DEFAULT_CONTRAST,
            saturation: COLOR_GRADING_DEFAULT_SATURATION,
            lift: COLOR_GRADING_DEFAULT_LIFT,
            gamma: COLOR_GRADING_DEFAULT_GAMMA,
            gain: COLOR_GRADING_DEFAULT_GAIN,
        }
    }
}

impl From<ColorGradingSettings> for SerializedColorGradingSettings {
    fn from(v: ColorGradingSettings) -> Self {
        Self {
            enabled: v.enabled,
            temperature: v.temperature,
            tint: v.tint,
            contrast: v.contrast,
            saturation: v.saturation,
            lift: v.lift,
            gamma: v.gamma,
            gain: v.gain,
        }
    }
}

impl From<SerializedColorGradingSettings> for ColorGradingSettings {
    fn from(v: SerializedColorGradingSettings) -> Self {
        Self {
            enabled: v.enabled,
            temperature: v.temperature,
            tint: v.tint,
            contrast: v.contrast,
            saturation: v.saturation,
            lift: v.lift,
            gamma: v.gamma,
            gain: v.gain,
        }
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedVignetteSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_zero")]
    pub intensity: f32,
    #[serde(default = "default_smoothness")]
    pub smoothness: f32,
    #[serde(default = "default_roundness")]
    pub roundness: f32,
    #[serde(default = "default_vignette_color")]
    pub color: [f32; 3],
}

impl Default for SerializedVignetteSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: VIGNETTE_DEFAULT_INTENSITY,
            smoothness: VIGNETTE_DEFAULT_SMOOTHNESS,
            roundness: VIGNETTE_DEFAULT_ROUNDNESS,
            color: VIGNETTE_DEFAULT_COLOR,
        }
    }
}

impl From<VignetteSettings> for SerializedVignetteSettings {
    fn from(v: VignetteSettings) -> Self {
        Self {
            enabled: v.enabled,
            intensity: v.intensity,
            smoothness: v.smoothness,
            roundness: v.roundness,
            color: v.color,
        }
    }
}

impl From<SerializedVignetteSettings> for VignetteSettings {
    fn from(v: SerializedVignetteSettings) -> Self {
        Self {
            enabled: v.enabled,
            intensity: v.intensity,
            smoothness: v.smoothness,
            roundness: v.roundness,
            color: v.color,
        }
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedPostProcessVolume3D {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub is_global: bool,
    #[serde(default)]
    pub shape: SerializedPostProcessVolumeShape,
    #[serde(default)]
    pub blend_distance: f32,
    #[serde(default = "default_weight")]
    pub weight: f32,
    #[serde(default)]
    pub priority: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure_ev: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bloom_intensity: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_grading: Option<SerializedColorGradingSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vignette: Option<SerializedVignetteSettings>,
}

impl Default for SerializedPostProcessVolume3D {
    fn default() -> Self {
        Self::from(&PostProcessVolume3D::default())
    }
}

impl From<&PostProcessVolume3D> for SerializedPostProcessVolume3D {
    fn from(v: &PostProcessVolume3D) -> Self {
        Self {
            enabled: v.enabled,
            is_global: v.is_global,
            shape: v.shape.into(),
            blend_distance: v.blend_distance,
            weight: v.weight,
            priority: v.priority,
            exposure_ev: v.exposure_ev,
            bloom_intensity: v.bloom_intensity,
            color_grading: v.color_grading.map(Into::into),
            vignette: v.vignette.map(Into::into),
        }
    }
}

impl From<PostProcessVolume3D> for SerializedPostProcessVolume3D {
    fn from(v: PostProcessVolume3D) -> Self {
        Self::from(&v)
    }
}

impl From<SerializedPostProcessVolume3D> for PostProcessVolume3D {
    fn from(v: SerializedPostProcessVolume3D) -> Self {
        Self {
            enabled: v.enabled,
            is_global: v.is_global,
            shape: v.shape.into(),
            blend_distance: v.blend_distance,
            weight: v.weight,
            priority: v.priority,
            exposure_ev: v.exposure_ev,
            bloom_intensity: v.bloom_intensity,
            color_grading: v.color_grading.map(Into::into),
            vignette: v.vignette.map(Into::into),
        }
    }
}

pub fn is_valid_post_process_volume(volume: &PostProcessVolume3D) -> bool {
    let shape_ok = match volume.shape {
        PostProcessVolumeShape::Box { half_extents } => {
            half_extents.into_iter().all(|e| e.is_finite() && e >= 0.0)
        }
        PostProcessVolumeShape::Sphere { radius } => radius.is_finite() && radius >= 0.0,
    };
    shape_ok
        && volume.blend_distance.is_finite()
        && volume.blend_distance >= 0.0
        && volume.weight.is_finite()
        && (0.0..=1.0).contains(&volume.weight)
        && volume.exposure_ev.is_none_or(|ev| ev.is_finite() && (-16.0..=16.0).contains(&ev))
        && volume.bloom_intensity.is_none_or(|b| b.is_finite() && (0.0..=8.0).contains(&b))
        && volume.color_grading.is_none_or(|cg| cg.is_valid())
        && volume.vignette.is_none_or(|vig| vig.is_valid())
}
