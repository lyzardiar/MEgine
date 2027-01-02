//! Post-processing settings and CPU-side math helpers for Depth of Field, Motion Blur,
//! Color Grading, Vignette, and `PostProcessVolume3D`.

mod grading;
mod volume;

pub use grading::{
    COLOR_GRADING_DEFAULT_CONTRAST, COLOR_GRADING_DEFAULT_GAIN, COLOR_GRADING_DEFAULT_GAMMA,
    COLOR_GRADING_DEFAULT_LIFT, COLOR_GRADING_DEFAULT_SATURATION, COLOR_GRADING_DEFAULT_TEMPERATURE,
    COLOR_GRADING_DEFAULT_TINT, ColorGradingGpuUniforms, ColorGradingSettings,
    VIGNETTE_DEFAULT_COLOR, VIGNETTE_DEFAULT_INTENSITY, VIGNETTE_DEFAULT_ROUNDNESS,
    VIGNETTE_DEFAULT_SMOOTHNESS, VignetteSettings, apply_color_grading_cpu, apply_vignette_cpu,
};
pub use volume::{PostProcessVolume3D, PostProcessVolumeShape, evaluate_post_process_volumes};
pub(crate) use volume::evaluate_post_process_volumes_iter;

use me_base::Mat4;
use serde::{Deserialize, Serialize};

pub const DOF_DEFAULT_FOCUS_DISTANCE: f32 = 10.0;
pub const DOF_DEFAULT_APERTURE: f32 = 4.0;
pub const DOF_DEFAULT_MAX_BLUR: f32 = 8.0;
pub const DOF_MIN_FOCUS_DISTANCE: f32 = 0.1;
pub const DOF_MAX_FOCUS_DISTANCE: f32 = 10_000.0;
pub const DOF_MIN_APERTURE: f32 = 1.0;
pub const DOF_MAX_APERTURE: f32 = 32.0;
pub const DOF_MAX_BLUR_LIMIT: f32 = 32.0;

fn default_focus_distance() -> f32 { DOF_DEFAULT_FOCUS_DISTANCE }
fn default_aperture() -> f32 { DOF_DEFAULT_APERTURE }
fn default_max_blur() -> f32 { DOF_DEFAULT_MAX_BLUR }

/// Thin-lens Depth of Field parameters stored on `SceneEnvironment`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DofSettings {
    #[serde(default)]
    pub enabled: bool,
    /// Distance from the camera along its forward axis to the sharp focal plane (meters).
    #[serde(default = "default_focus_distance")]
    pub focus_distance: f32,
    /// Lens f-stop (1.0..=32.0). Smaller values produce stronger out-of-focus blur.
    #[serde(default = "default_aperture")]
    pub aperture: f32,
    /// Maximum blur radius in full-resolution pixels (0.0..=32.0).
    #[serde(default = "default_max_blur")]
    pub max_blur: f32,
}

impl Default for DofSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            focus_distance: DOF_DEFAULT_FOCUS_DISTANCE,
            aperture: DOF_DEFAULT_APERTURE,
            max_blur: DOF_DEFAULT_MAX_BLUR,
        }
    }
}

impl DofSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_valid(&self) -> bool {
        (DOF_MIN_FOCUS_DISTANCE..=DOF_MAX_FOCUS_DISTANCE).contains(&self.focus_distance)
            && (DOF_MIN_APERTURE..=DOF_MAX_APERTURE).contains(&self.aperture)
            && (0.0..=DOF_MAX_BLUR_LIMIT).contains(&self.max_blur)
    }

    /// Returns finite, clamped parameters for shader upload.
    pub fn validated(&self) -> Self {
        let clamp_or = |v: f32, lo: f32, hi: f32, fallback: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { fallback }
        };
        Self {
            enabled: self.enabled,
            focus_distance: clamp_or(self.focus_distance, DOF_MIN_FOCUS_DISTANCE, DOF_MAX_FOCUS_DISTANCE, DOF_DEFAULT_FOCUS_DISTANCE),
            aperture: clamp_or(self.aperture, DOF_MIN_APERTURE, DOF_MAX_APERTURE, DOF_DEFAULT_APERTURE),
            max_blur: clamp_or(self.max_blur, 0.0, DOF_MAX_BLUR_LIMIT, DOF_DEFAULT_MAX_BLUR),
        }
    }

    pub fn is_active(&self) -> bool {
        let v = self.validated();
        v.enabled && v.max_blur > 0.05
    }

    /// Packed uniform `[focus_distance, aperture, max_blur, enabled]` for `FrameGlobals.dof_params`.
    pub fn gpu_params(&self) -> [f32; 4] {
        let v = self.validated();
        [v.focus_distance, v.aperture, v.max_blur, f32::from(self.is_active())]
    }
}

/// Signed circle of confusion in `[-1.0, 1.0]` matching `shaders/post_dof.wgsl`.
/// Negative values denote foreground (closer than `focus_distance`); positive values denote background.
pub fn compute_dof_coc(view_z: f32, settings: DofSettings) -> f32 {
    let v = settings.validated();
    let z = view_z.max(0.05);
    let focal_scale = 2.8 / v.aperture;
    (((z - v.focus_distance) / z) * focal_scale).clamp(-1.0, 1.0)
}

pub const MOTION_BLUR_DEFAULT_INTENSITY: f32 = 0.5;
pub const MOTION_BLUR_DEFAULT_SAMPLES: u32 = 8;
pub const MOTION_BLUR_DEFAULT_MAX_UV_STEP: f32 = 0.06;
pub const MOTION_BLUR_MIN_SAMPLES: u32 = 2;
pub const MOTION_BLUR_MAX_SAMPLES: u32 = 16;

fn default_mb_intensity() -> f32 { MOTION_BLUR_DEFAULT_INTENSITY }
fn default_mb_samples() -> u32 { MOTION_BLUR_DEFAULT_SAMPLES }
fn default_mb_max_step() -> f32 { MOTION_BLUR_DEFAULT_MAX_UV_STEP }

/// Camera motion blur parameters (depth reprojection via `prev_view_proj`).
/// Note: v1 covers camera-only motion vectors; per-object velocity is not included.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionBlurSettings {
    #[serde(default)]
    pub enabled: bool,
    /// Shutter/velocity scale in `0.0..=2.0`.
    #[serde(default = "default_mb_intensity")]
    pub intensity: f32,
    /// Symmetric tap count along the reprojected velocity vector (`2..=16`).
    #[serde(default = "default_mb_samples")]
    pub sample_count: u32,
    /// Maximum velocity clamp in UV space (`0.005..=0.25`).
    #[serde(default = "default_mb_max_step")]
    pub max_uv_step: f32,
}

impl Default for MotionBlurSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: MOTION_BLUR_DEFAULT_INTENSITY,
            sample_count: MOTION_BLUR_DEFAULT_SAMPLES,
            max_uv_step: MOTION_BLUR_DEFAULT_MAX_UV_STEP,
        }
    }
}

impl MotionBlurSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_valid(&self) -> bool {
        self.intensity.is_finite() && (0.0..=2.0).contains(&self.intensity)
            && (MOTION_BLUR_MIN_SAMPLES..=MOTION_BLUR_MAX_SAMPLES).contains(&self.sample_count)
            && self.max_uv_step.is_finite() && (0.005..=0.25).contains(&self.max_uv_step)
    }

    pub fn validated(&self) -> Self {
        let clamp_or = |v: f32, lo: f32, hi: f32, fallback: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { fallback }
        };
        Self {
            enabled: self.enabled,
            intensity: clamp_or(self.intensity, 0.0, 2.0, MOTION_BLUR_DEFAULT_INTENSITY),
            sample_count: self.sample_count.clamp(MOTION_BLUR_MIN_SAMPLES, MOTION_BLUR_MAX_SAMPLES),
            max_uv_step: clamp_or(self.max_uv_step, 0.005, 0.25, MOTION_BLUR_DEFAULT_MAX_UV_STEP),
        }
    }

    pub fn is_active(&self) -> bool {
        let v = self.validated();
        v.enabled && v.intensity > 0.001
    }

    /// Packed uniform `[intensity, sample_count, enabled, max_uv_step]` for `FrameGlobals.motion_blur_params`.
    pub fn gpu_params(&self) -> [f32; 4] {
        let v = self.validated();
        [v.intensity, v.sample_count as f32, f32::from(self.is_active()), v.max_uv_step]
    }
}

/// CPU mirror of `shaders/post_motion_blur.wgsl` camera reprojection velocity in UV space.
pub fn compute_reprojected_velocity(
    uv: [f32; 2],
    depth: f32,
    inv_view_proj: Mat4,
    prev_view_proj: Mat4,
    settings: MotionBlurSettings,
) -> [f32; 2] {
    let v = settings.validated();
    if v.intensity <= 0.001 {
        return [0.0, 0.0];
    }
    let d = if depth >= 0.99995 { 0.9999 } else { depth };
    let ndc_x = uv[0] * 2.0 - 1.0;
    let ndc_y = 1.0 - uv[1] * 2.0;
    let wp = inv_view_proj * me_base::Vec4::new(ndc_x, ndc_y, d, 1.0);
    let inv_w = if wp.w < 0.0 { -1.0 / wp.w.abs().max(1e-5) } else { 1.0 / wp.w.abs().max(1e-5) };
    let world_pos = wp.truncate() * inv_w;
    let prev_clip = prev_view_proj * world_pos.extend(1.0);
    if prev_clip.w <= 1e-4 {
        return [0.0, 0.0];
    }
    let prev_ndc_x = prev_clip.x / prev_clip.w;
    let prev_ndc_y = prev_clip.y / prev_clip.w;
    let prev_uv = [prev_ndc_x * 0.5 + 0.5, 0.5 - prev_ndc_y * 0.5];
    let mut vx = (uv[0] - prev_uv[0]) * v.intensity;
    let mut vy = (uv[1] - prev_uv[1]) * v.intensity;
    let len = (vx * vx + vy * vy).sqrt();
    if len > v.max_uv_step {
        let scale = v.max_uv_step / len;
        vx *= scale;
        vy *= scale;
    }
    [vx, vy]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dof_settings_defaults_validation_and_gpu_params() {
        let def = DofSettings::default();
        assert!(!def.enabled);
        assert!(!def.is_active());
        assert!(def.is_default());
        assert!(def.is_valid());
        assert_eq!(def.gpu_params()[3], 0.0);

        let bad = DofSettings {
            enabled: true,
            focus_distance: f32::NAN,
            aperture: -2.0,
            max_blur: 999.0,
        };
        assert!(!bad.is_valid());
        let clamped = bad.validated();
        assert_eq!(clamped.focus_distance, DOF_DEFAULT_FOCUS_DISTANCE);
        assert_eq!(clamped.aperture, DOF_MIN_APERTURE);
        assert_eq!(clamped.max_blur, DOF_MAX_BLUR_LIMIT);
        assert!(bad.is_active());
        assert_eq!(bad.gpu_params(), [DOF_DEFAULT_FOCUS_DISTANCE, DOF_MIN_APERTURE, DOF_MAX_BLUR_LIMIT, 1.0]);

        let zero_blur = DofSettings { enabled: true, max_blur: 0.0, ..Default::default() };
        assert!(!zero_blur.is_active());
    }

    #[test]
    fn dof_coc_math_handles_focus_foreground_background_and_f_stop() {
        let wide = DofSettings { enabled: true, focus_distance: 10.0, aperture: 1.4, max_blur: 10.0 };
        let narrow = DofSettings { aperture: 16.0, ..wide };

        assert!(compute_dof_coc(10.0, wide).abs() < 1e-6);
        assert!(compute_dof_coc(10.0, narrow).abs() < 1e-6);

        let fg = compute_dof_coc(5.0, wide);
        let bg = compute_dof_coc(20.0, wide);
        assert!(fg < -0.5, "foreground CoC must be strongly negative: {fg}");
        assert!(bg > 0.5, "background CoC must be strongly positive: {bg}");

        let bg_wide = compute_dof_coc(15.0, wide);
        let bg_narrow = compute_dof_coc(15.0, narrow);
        assert!(bg_wide > bg_narrow * 5.0, "smaller f-stop must blur more: wide={bg_wide}, narrow={bg_narrow}");
        assert_eq!(compute_dof_coc(0.01, wide), -1.0);
        assert_eq!(compute_dof_coc(1000.0, wide), 1.0);
    }

    #[test]
    fn motion_blur_settings_and_reprojection_velocity() {
        use me_base::Vec3;
        let def = MotionBlurSettings::default();
        assert!(!def.enabled);
        assert!(!def.is_active());
        assert!(def.is_default());
        assert!(def.is_valid());

        let bad = MotionBlurSettings { enabled: true, intensity: 5.0, sample_count: 99, max_uv_step: f32::NAN };
        assert!(!bad.is_valid());
        let fixed = bad.validated();
        assert_eq!(fixed.intensity, 2.0);
        assert_eq!(fixed.sample_count, MOTION_BLUR_MAX_SAMPLES);
        assert_eq!(fixed.max_uv_step, MOTION_BLUR_DEFAULT_MAX_UV_STEP);

        let settings = MotionBlurSettings { enabled: true, intensity: 1.0, sample_count: 8, max_uv_step: 0.25 };
        let proj = glam::camera::rh::proj::directx::perspective(60.0f32.to_radians(), 16.0 / 9.0, 0.1, 100.0);
        let view_a = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y);
        let view_b = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 5.0), Vec3::new(1.0, 0.0, 0.0), Vec3::Y);
        let vp_a = proj * view_a;
        let vp_b = proj * view_b;

        let static_v = compute_reprojected_velocity([0.5, 0.5], 0.9, vp_a.inverse(), vp_a, settings);
        assert!(static_v[0].abs() < 1e-5 && static_v[1].abs() < 1e-5, "static camera must yield zero velocity");

        let rot_v = compute_reprojected_velocity([0.5, 0.5], 0.9, vp_b.inverse(), vp_a, settings);
        assert!(rot_v[0].abs() > 0.01 && rot_v[1].abs() < 1e-4, "horizontal yaw must yield horizontal velocity: {rot_v:?}");

        let behind = compute_reprojected_velocity([0.5, 0.5], 0.9, vp_a.inverse(), -vp_a, settings);
        assert_eq!(behind, [0.0, 0.0]);
    }
}
