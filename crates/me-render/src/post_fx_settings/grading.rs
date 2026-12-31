//! Color Grading and Vignette post-processing settings plus CPU reference math
//! mirroring `shaders/tonemap_agx.wgsl`.

use serde::{Deserialize, Serialize};

pub const COLOR_GRADING_DEFAULT_TEMPERATURE: f32 = 0.0;
pub const COLOR_GRADING_DEFAULT_TINT: f32 = 0.0;
pub const COLOR_GRADING_DEFAULT_CONTRAST: f32 = 0.0;
pub const COLOR_GRADING_DEFAULT_SATURATION: f32 = 0.0;
pub const COLOR_GRADING_DEFAULT_LIFT: [f32; 3] = [0.0; 3];
pub const COLOR_GRADING_DEFAULT_GAMMA: [f32; 3] = [0.0; 3];
pub const COLOR_GRADING_DEFAULT_GAIN: [f32; 3] = [1.0; 3];

pub const VIGNETTE_DEFAULT_INTENSITY: f32 = 0.0;
pub const VIGNETTE_DEFAULT_SMOOTHNESS: f32 = 0.4;
pub const VIGNETTE_DEFAULT_ROUNDNESS: f32 = 1.0;
pub const VIGNETTE_DEFAULT_COLOR: [f32; 3] = [0.0; 3];

fn default_zero() -> f32 { 0.0 }
fn default_lift() -> [f32; 3] { COLOR_GRADING_DEFAULT_LIFT }
fn default_gamma() -> [f32; 3] { COLOR_GRADING_DEFAULT_GAMMA }
fn default_gain() -> [f32; 3] { COLOR_GRADING_DEFAULT_GAIN }
fn default_vignette_smoothness() -> f32 { VIGNETTE_DEFAULT_SMOOTHNESS }
fn default_vignette_roundness() -> f32 { VIGNETTE_DEFAULT_ROUNDNESS }
fn default_vignette_color() -> [f32; 3] { VIGNETTE_DEFAULT_COLOR }

#[inline]
fn clamp_or(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { fallback }
}

/// Packed uniform vectors for `FrameGlobals` color grading fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorGradingGpuUniforms {
    /// `[temperature, tint, contrast, saturation]`
    pub params: [f32; 4],
    /// `[lift.r, lift.g, lift.b, enabled]`
    pub lift: [f32; 4],
    /// `[gamma.r, gamma.g, gamma.b, 0.0]`
    pub gamma: [f32; 4],
    /// `[gain.r, gain.g, gain.b, 0.0]`
    pub gain: [f32; 4],
}

/// Color grading parameters stored on `SceneEnvironment` (applied in linear post-exposure space).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorGradingSettings {
    #[serde(default)]
    pub enabled: bool,
    /// Warm (+) / cool (-) white balance shift in `-1.0..=1.0`.
    #[serde(default = "default_zero")]
    pub temperature: f32,
    /// Magenta (+) / green (-) white balance shift in `-1.0..=1.0`.
    #[serde(default = "default_zero")]
    pub tint: f32,
    /// Linear mid-gray contrast offset in `-1.0..=1.0` (`0.0` = neutral `1.0x`).
    #[serde(default = "default_zero")]
    pub contrast: f32,
    /// Saturation offset in `-1.0..=1.0` (`0.0` = neutral `1.0x`, `-1.0` = grayscale).
    #[serde(default = "default_zero")]
    pub saturation: f32,
    /// Shadow offset (RGB) in `-1.0..=1.0`.
    #[serde(default = "default_lift")]
    pub lift: [f32; 3],
    /// Midtone power adjustment (RGB) in `-1.0..=1.0` (`0.0` = exponent `1.0`).
    #[serde(default = "default_gamma")]
    pub gamma: [f32; 3],
    /// Highlight multiplier (RGB) in `0.0..=4.0` (`1.0` = neutral).
    #[serde(default = "default_gain")]
    pub gain: [f32; 3],
}

impl Default for ColorGradingSettings {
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

impl ColorGradingSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_valid(&self) -> bool {
        let unit = |v: f32| v.is_finite() && (-1.0..=1.0).contains(&v);
        unit(self.temperature)
            && unit(self.tint)
            && unit(self.contrast)
            && unit(self.saturation)
            && self.lift.into_iter().all(unit)
            && self.gamma.into_iter().all(unit)
            && self.gain.into_iter().all(|v| v.is_finite() && (0.0..=4.0).contains(&v))
    }

    /// Returns finite, clamped parameters for shader upload and CPU evaluation.
    pub fn validated(&self) -> Self {
        Self {
            enabled: self.enabled,
            temperature: clamp_or(self.temperature, -1.0, 1.0, COLOR_GRADING_DEFAULT_TEMPERATURE),
            tint: clamp_or(self.tint, -1.0, 1.0, COLOR_GRADING_DEFAULT_TINT),
            contrast: clamp_or(self.contrast, -1.0, 1.0, COLOR_GRADING_DEFAULT_CONTRAST),
            saturation: clamp_or(self.saturation, -1.0, 1.0, COLOR_GRADING_DEFAULT_SATURATION),
            lift: self.lift.map(|c| clamp_or(c, -1.0, 1.0, 0.0)),
            gamma: self.gamma.map(|c| clamp_or(c, -1.0, 1.0, 0.0)),
            gain: self.gain.map(|c| clamp_or(c, 0.0, 4.0, 1.0)),
        }
    }

    pub fn is_neutral(&self) -> bool {
        let v = self.validated();
        v.temperature.abs() <= 1e-5
            && v.tint.abs() <= 1e-5
            && v.contrast.abs() <= 1e-5
            && v.saturation.abs() <= 1e-5
            && v.lift.into_iter().all(|c| c.abs() <= 1e-5)
            && v.gamma.into_iter().all(|c| c.abs() <= 1e-5)
            && v.gain.into_iter().all(|c| (c - 1.0).abs() <= 1e-5)
    }

    pub fn is_active(&self) -> bool {
        self.enabled && !self.is_neutral()
    }

    pub fn gpu_uniforms(&self) -> ColorGradingGpuUniforms {
        self.gpu_uniforms_with_active(true)
    }

    pub fn gpu_uniforms_with_active(&self, allow_active: bool) -> ColorGradingGpuUniforms {
        let v = self.validated();
        let active = allow_active && self.is_active();
        ColorGradingGpuUniforms {
            params: [v.temperature, v.tint, v.contrast, v.saturation],
            lift: [v.lift[0], v.lift[1], v.lift[2], f32::from(active)],
            gamma: [v.gamma[0], v.gamma[1], v.gamma[2], 0.0],
            gain: [v.gain[0], v.gain[1], v.gain[2], 0.0],
        }
    }
}

/// CPU mirror of `apply_color_grading` in `shaders/tonemap_agx.wgsl`.
pub fn apply_color_grading_cpu(rgb: [f32; 3], settings: ColorGradingSettings) -> [f32; 3] {
    let v = settings.validated();
    if !v.is_active() {
        return rgb;
    }
    let wb = [
        (1.0 + v.temperature * 0.25 + v.tint * 0.10).max(0.05),
        (1.0 - v.tint * 0.20).max(0.05),
        (1.0 - v.temperature * 0.25 + v.tint * 0.10).max(0.05),
    ];
    let mut c = [
        (rgb[0] * wb[0]).max(0.0),
        (rgb[1] * wb[1]).max(0.0),
        (rgb[2] * wb[2]).max(0.0),
    ];
    // Lift / Gamma / Gain (ASC CDL-style in linear space).
    for i in 0..3 {
        let linear = (c[i] * v.gain[i] + v.lift[i]).max(0.0);
        let exp = 2.0_f32.powf(-v.gamma[i]);
        c[i] = if linear <= 0.0 { 0.0 } else { linear.max(1e-6).powf(exp) };
    }
    // Contrast around linear mid-gray (0.18).
    let pivot = 0.18_f32;
    let c_factor = 1.0 + v.contrast;
    for ch in &mut c {
        *ch = ((*ch - pivot) * c_factor + pivot).max(0.0);
    }
    // Saturation using Rec.709 luminance weights.
    let luma = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
    let sat_factor = 1.0 + v.saturation;
    for ch in &mut c {
        *ch = (luma + (*ch - luma) * sat_factor).max(0.0);
    }
    c
}

/// Vignette parameters stored on `SceneEnvironment` (applied in display sRGB space).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VignetteSettings {
    #[serde(default)]
    pub enabled: bool,
    /// Strength in `0.0..=1.0`.
    #[serde(default = "default_zero")]
    pub intensity: f32,
    /// Edge transition softness in `0.01..=1.0`.
    #[serde(default = "default_vignette_smoothness")]
    pub smoothness: f32,
    /// Corner shape blend from box (`0.0`) to circular (`1.0`).
    #[serde(default = "default_vignette_roundness")]
    pub roundness: f32,
    /// Vignette tint color in sRGB `0.0..=1.0`.
    #[serde(default = "default_vignette_color")]
    pub color: [f32; 3],
}

impl Default for VignetteSettings {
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

impl VignetteSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_valid(&self) -> bool {
        self.intensity.is_finite() && (0.0..=1.0).contains(&self.intensity)
            && self.smoothness.is_finite() && (0.01..=1.0).contains(&self.smoothness)
            && self.roundness.is_finite() && (0.0..=1.0).contains(&self.roundness)
            && self.color.into_iter().all(|c| c.is_finite() && (0.0..=1.0).contains(&c))
    }

    pub fn validated(&self) -> Self {
        Self {
            enabled: self.enabled,
            intensity: clamp_or(self.intensity, 0.0, 1.0, VIGNETTE_DEFAULT_INTENSITY),
            smoothness: clamp_or(self.smoothness, 0.01, 1.0, VIGNETTE_DEFAULT_SMOOTHNESS),
            roundness: clamp_or(self.roundness, 0.0, 1.0, VIGNETTE_DEFAULT_ROUNDNESS),
            color: self.color.map(|c| clamp_or(c, 0.0, 1.0, 0.0)),
        }
    }

    pub fn is_active(&self) -> bool {
        let v = self.validated();
        v.enabled && v.intensity > 1e-4
    }

    /// Packed uniform `[intensity, smoothness, roundness, enabled]` for `FrameGlobals.vignette_params`.
    pub fn gpu_params(&self) -> [f32; 4] {
        self.gpu_params_with_active(true)
    }

    pub fn gpu_params_with_active(&self, allow_active: bool) -> [f32; 4] {
        let v = self.validated();
        let active = allow_active && self.is_active();
        [v.intensity, v.smoothness, v.roundness, f32::from(active)]
    }

    /// Packed uniform `[r, g, b, aspect]` for `FrameGlobals.vignette_color`.
    pub fn gpu_color(&self, aspect: f32) -> [f32; 4] {
        let v = self.validated();
        let asp = if aspect.is_finite() && aspect > 0.0 { aspect.max(0.05) } else { 1.0 };
        [v.color[0], v.color[1], v.color[2], asp]
    }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// CPU mirror of `apply_vignette` in `shaders/tonemap_agx.wgsl`.
pub fn apply_vignette_cpu(rgb: [f32; 3], uv: [f32; 2], aspect: f32, settings: VignetteSettings) -> [f32; 3] {
    let v = settings.validated();
    if !v.is_active() {
        return rgb;
    }
    let dx_raw = (uv[0] - 0.5).abs() * 2.0;
    let dy_raw = (uv[1] - 0.5).abs() * 2.0;
    let asp = if aspect.is_finite() && aspect > 0.0 { aspect.max(0.05) } else { 1.0 };
    let aspect_scale = 1.0 + (asp - 1.0) * v.roundness;
    let dx = dx_raw * aspect_scale;
    let dist_circ = (dx * dx + dy_raw * dy_raw).sqrt();
    let dist_box = dx_raw.max(dy_raw);
    let dist = dist_box + (dist_circ - dist_box) * v.roundness;
    let edge_start = (1.0 - v.smoothness).max(0.0);
    let edge_end = 1.0 + v.smoothness.max(0.01) * 0.5;
    let vig = smoothstep(edge_start, edge_end, dist * (0.65 + v.intensity * 0.55));
    let factor = (vig * v.intensity).clamp(0.0, 1.0);
    [
        rgb[0] + (v.color[0] - rgb[0]) * factor,
        rgb[1] + (v.color[1] - rgb[1]) * factor,
        rgb[2] + (v.color[2] - rgb[2]) * factor,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: [f32; 3], b: [f32; 3], eps: f32) -> bool {
        (a[0] - b[0]).abs() < eps && (a[1] - b[1]).abs() < eps && (a[2] - b[2]).abs() < eps
    }

    #[test]
    fn color_grading_defaults_validation_and_identity() {
        let def = ColorGradingSettings::default();
        assert!(!def.enabled);
        assert!(def.is_default());
        assert!(def.is_valid());
        assert!(def.is_neutral());
        assert!(!def.is_active());
        assert_eq!(def.gpu_uniforms().lift[3], 0.0);

        let sample = [0.2, 0.5, 0.8];
        assert_eq!(apply_color_grading_cpu(sample, def), sample);
        assert_eq!(apply_color_grading_cpu(sample, ColorGradingSettings { enabled: true, ..def }), sample);

        let bad = ColorGradingSettings {
            enabled: true,
            temperature: f32::NAN,
            tint: 5.0,
            contrast: -9.0,
            saturation: 2.0,
            lift: [-2.0, f32::INFINITY, 2.0],
            gamma: [-3.0, 0.0, 3.0],
            gain: [-1.0, 1.0, 10.0],
        };
        assert!(!bad.is_valid());
        let fixed = bad.validated();
        assert_eq!(fixed.temperature, 0.0);
        assert_eq!(fixed.tint, 1.0);
        assert_eq!(fixed.contrast, -1.0);
        assert_eq!(fixed.saturation, 1.0);
        assert_eq!(fixed.lift, [-1.0, 0.0, 1.0]);
        assert_eq!(fixed.gamma, [-1.0, 0.0, 1.0]);
        assert_eq!(fixed.gain, [0.0, 1.0, 4.0]);
    }

    #[test]
    fn color_grading_temperature_tint_contrast_saturation_and_lgg() {
        let neutral = [0.5, 0.5, 0.5];
        let warm = apply_color_grading_cpu(neutral, ColorGradingSettings { enabled: true, temperature: 0.6, ..Default::default() });
        assert!(warm[0] > warm[2], "warm temperature should boost R over B: {warm:?}");
        let cool = apply_color_grading_cpu(neutral, ColorGradingSettings { enabled: true, temperature: -0.6, ..Default::default() });
        assert!(cool[2] > cool[0], "cool temperature should boost B over R: {cool:?}");

        let magenta = apply_color_grading_cpu(neutral, ColorGradingSettings { enabled: true, tint: 0.6, ..Default::default() });
        assert!(magenta[0] > magenta[1] && magenta[2] > magenta[1], "positive tint shifts magenta: {magenta:?}");
        let green = apply_color_grading_cpu(neutral, ColorGradingSettings { enabled: true, tint: -0.6, ..Default::default() });
        assert!(green[1] > green[0] && green[1] > green[2], "negative tint shifts green: {green:?}");

        let bright = apply_color_grading_cpu([0.6; 3], ColorGradingSettings { enabled: true, contrast: 0.5, ..Default::default() });
        let dark = apply_color_grading_cpu([0.05; 3], ColorGradingSettings { enabled: true, contrast: 0.5, ..Default::default() });
        assert!(bright[0] > 0.6 && dark[0] < 0.05);

        let gray = apply_color_grading_cpu([0.9, 0.2, 0.1], ColorGradingSettings { enabled: true, saturation: -1.0, ..Default::default() });
        assert!((gray[0] - gray[1]).abs() < 1e-5 && (gray[1] - gray[2]).abs() < 1e-5);
        assert!(approx(gray, [0.9 * 0.2126 + 0.2 * 0.7152 + 0.1 * 0.0722; 3], 1e-5));

        let lifted = apply_color_grading_cpu([0.0; 3], ColorGradingSettings { enabled: true, lift: [0.1, 0.2, 0.3], ..Default::default() });
        assert!(approx(lifted, [0.1, 0.2, 0.3], 1e-5));

        let mid_up = apply_color_grading_cpu([0.5; 3], ColorGradingSettings { enabled: true, gamma: [0.5; 3], ..Default::default() });
        let mid_down = apply_color_grading_cpu([0.5; 3], ColorGradingSettings { enabled: true, gamma: [-0.5; 3], ..Default::default() });
        assert!(mid_up[0] > 0.5 && mid_down[0] < 0.5);

        let gained = apply_color_grading_cpu([0.25, 0.25, 0.25], ColorGradingSettings { enabled: true, gain: [2.0, 1.0, 0.5], ..Default::default() });
        assert!(approx(gained, [0.5, 0.25, 0.125], 1e-5));
    }

    #[test]
    fn vignette_preserves_center_attenuates_corners_and_respects_color() {
        let def = VignetteSettings::default();
        assert!(!def.enabled);
        assert!(def.is_default());
        assert!(def.is_valid());
        assert!(!def.is_active());
        assert_eq!(def.gpu_params()[3], 0.0);

        let white = [1.0, 1.0, 1.0];
        assert_eq!(apply_vignette_cpu(white, [0.0, 0.0], 16.0 / 9.0, def), white);

        let vig = VignetteSettings {
            enabled: true,
            intensity: 0.7,
            smoothness: 0.4,
            roundness: 1.0,
            color: [0.0, 0.0, 0.0],
        };
        assert!(vig.is_active());
        let center = apply_vignette_cpu(white, [0.5, 0.5], 1.0, vig);
        let corner = apply_vignette_cpu(white, [0.0, 0.0], 1.0, vig);
        let edge = apply_vignette_cpu(white, [0.5, 0.0], 1.0, vig);
        assert_eq!(center, white);
        assert!(corner[0] < edge[0] && edge[0] < center[0], "center={center:?}, edge={edge:?}, corner={corner:?}");

        let tinted = VignetteSettings { color: [1.0, 0.0, 0.0], intensity: 0.8, ..vig };
        let t_corner = apply_vignette_cpu([0.0, 0.0, 0.0], [1.0, 1.0], 1.0, tinted);
        assert!(t_corner[0] > 0.7 && t_corner[1] < 1e-5 && t_corner[2] < 1e-5);
        assert_eq!(tinted.gpu_color(f32::NAN)[3], 1.0);
        assert_eq!(tinted.gpu_color(16.0 / 9.0)[3], 16.0 / 9.0);
    }
}
