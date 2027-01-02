//! Local and global `PostProcessVolume3D` component plus pure CPU blending solver.

use super::{ColorGradingSettings, VignetteSettings};
use crate::extract::SceneEnvironment;
use me_base::Vec3;
use me_ecs::{Component, WorldTransform};
use serde::{Deserialize, Serialize};

fn default_true() -> bool { true }
fn default_volume_weight() -> f32 { 1.0 }

/// Bounding shape for a local `PostProcessVolume3D`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PostProcessVolumeShape {
    /// Axis-aligned box in local volume space (`half_extents` per axis, meters).
    Box { half_extents: [f32; 3] },
    /// Sphere in local volume space (`radius`, meters).
    Sphere { radius: f32 },
}

impl Default for PostProcessVolumeShape {
    fn default() -> Self {
        Self::Box { half_extents: [5.0, 5.0, 5.0] }
    }
}

/// ECS component defining a global or local post-processing override volume.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PostProcessVolume3D {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub is_global: bool,
    #[serde(default)]
    pub shape: PostProcessVolumeShape,
    /// Exterior world-space falloff distance (meters) over which influence blends from `0` to `weight`.
    #[serde(default)]
    pub blend_distance: f32,
    /// Influence multiplier in `0.0..=1.0`.
    #[serde(default = "default_volume_weight")]
    pub weight: f32,
    /// Higher priorities blend after (on top of) lower priorities.
    #[serde(default)]
    pub priority: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure_ev: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bloom_intensity: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_grading: Option<ColorGradingSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vignette: Option<VignetteSettings>,
}

impl Default for PostProcessVolume3D {
    fn default() -> Self {
        Self {
            enabled: true,
            is_global: false,
            shape: PostProcessVolumeShape::default(),
            blend_distance: 2.0,
            weight: 1.0,
            priority: 0,
            exposure_ev: None,
            bloom_intensity: None,
            color_grading: None,
            vignette: None,
        }
    }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

fn world_exterior_distance(wt: &WorldTransform, camera_pos: [f32; 3], shape: PostProcessVolumeShape) -> Option<f32> {
    let mat = wt.to_mat4();
    let det = mat.determinant();
    if !det.is_finite() || det.abs() < 1e-8 {
        return None;
    }
    let cam = Vec3::from_array(camera_pos);
    let local_p = mat.inverse().transform_point3(cam);
    if !local_p.is_finite() {
        return None;
    }
    match shape {
        PostProcessVolumeShape::Box { half_extents } => {
            let he = Vec3::new(
                if half_extents[0].is_finite() { half_extents[0].max(0.0) } else { 0.0 },
                if half_extents[1].is_finite() { half_extents[1].max(0.0) } else { 0.0 },
                if half_extents[2].is_finite() { half_extents[2].max(0.0) } else { 0.0 },
            );
            let q = local_p.abs() - he;
            if q.x <= 0.0 && q.y <= 0.0 && q.z <= 0.0 {
                return Some(0.0);
            }
            let closest_local = local_p.clamp(-he, he);
            let closest_world = mat.transform_point3(closest_local);
            Some((cam - closest_world).length())
        }
        PostProcessVolumeShape::Sphere { radius } => {
            let r = if radius.is_finite() { radius.max(0.0) } else { 0.0 };
            let len = local_p.length();
            if len <= r {
                return Some(0.0);
            }
            let closest_local = local_p * (r / len);
            let closest_world = mat.transform_point3(closest_local);
            Some((cam - closest_world).length())
        }
    }
}

fn volume_blend_factor(wt: &WorldTransform, camera_pos: [f32; 3], volume: &PostProcessVolume3D) -> f32 {
    if !volume.enabled {
        return 0.0;
    }
    let w = if volume.weight.is_finite() { volume.weight.clamp(0.0, 1.0) } else { 0.0 };
    if w <= 0.0 {
        return 0.0;
    }
    if volume.is_global {
        return w;
    }
    let Some(dist) = world_exterior_distance(wt, camera_pos, volume.shape) else {
        return 0.0;
    };
    if dist <= 0.0 {
        return w;
    }
    let blend_dist = if volume.blend_distance.is_finite() { volume.blend_distance.max(0.0) } else { 0.0 };
    if blend_dist <= 0.0 {
        return 0.0;
    }
    (1.0 - dist / blend_dist).clamp(0.0, 1.0) * w
}

fn blend_color_grading(base: ColorGradingSettings, target: ColorGradingSettings, t: f32) -> ColorGradingSettings {
    let b = base.validated();
    let dst = target.validated();
    if !b.enabled && !dst.enabled {
        return b;
    }
    let (src, dst_vals, enabled) = match (b.enabled, dst.enabled) {
        (true, true) => (b, dst, true),
        (false, true) => (ColorGradingSettings::default(), dst, true),
        (true, false) => (b, ColorGradingSettings::default(), t < 1.0 - 1e-6),
        (false, false) => return b,
    };
    ColorGradingSettings {
        enabled,
        temperature: lerp(src.temperature, dst_vals.temperature, t),
        tint: lerp(src.tint, dst_vals.tint, t),
        contrast: lerp(src.contrast, dst_vals.contrast, t),
        saturation: lerp(src.saturation, dst_vals.saturation, t),
        lift: lerp3(src.lift, dst_vals.lift, t),
        gamma: lerp3(src.gamma, dst_vals.gamma, t),
        gain: lerp3(src.gain, dst_vals.gain, t),
    }.validated()
}

fn blend_vignette(base: VignetteSettings, target: VignetteSettings, t: f32) -> VignetteSettings {
    let b = base.validated();
    let dst = target.validated();
    if !b.enabled && !dst.enabled {
        return b;
    }
    match (b.enabled, dst.enabled) {
        (true, true) => VignetteSettings {
            enabled: true,
            intensity: lerp(b.intensity, dst.intensity, t),
            smoothness: lerp(b.smoothness, dst.smoothness, t),
            roundness: lerp(b.roundness, dst.roundness, t),
            color: lerp3(b.color, dst.color, t),
        }.validated(),
        // Keep target shape/color when fading in from disabled so corners do not pop.
        (false, true) => VignetteSettings {
            enabled: true,
            intensity: lerp(0.0, dst.intensity, t),
            smoothness: dst.smoothness,
            roundness: dst.roundness,
            color: dst.color,
        }.validated(),
        (true, false) => VignetteSettings {
            enabled: t < 1.0 - 1e-6,
            intensity: lerp(b.intensity, 0.0, t),
            smoothness: b.smoothness,
            roundness: b.roundness,
            color: b.color,
        }.validated(),
        (false, false) => b,
    }
}

/// Evaluates all enabled `PostProcessVolume3D` entries against `camera_pos` on top of `base`.
/// Volumes are sorted by `(priority, stable_order)` ascending so higher priority blends on top.
pub fn evaluate_post_process_volumes(
    base: &SceneEnvironment,
    camera_pos: [f32; 3],
    volumes: &[(&WorldTransform, &PostProcessVolume3D)],
) -> SceneEnvironment {
    if volumes.is_empty() {
        return *base;
    }
    evaluate_post_process_volumes_iter(base, camera_pos, volumes.iter().copied())
}

pub(crate) fn evaluate_post_process_volumes_iter<'a>(
    base: &SceneEnvironment,
    camera_pos: [f32; 3],
    volumes: impl IntoIterator<Item = (&'a WorldTransform, &'a PostProcessVolume3D)>,
) -> SceneEnvironment {
    let mut env = *base;
    let mut ordered: Vec<(usize, &WorldTransform, &PostProcessVolume3D)> = volumes
        .into_iter()
        .enumerate()
        .filter(|(_, (_, vol))| vol.enabled)
        .map(|(idx, (wt, vol))| (idx, wt, vol))
        .collect();
    if ordered.is_empty() {
        return env;
    }
    ordered.sort_by_key(|(idx, _, vol)| (vol.priority, *idx));

    for (_, wt, vol) in ordered {
        let t = volume_blend_factor(wt, camera_pos, vol);
        if t <= 0.0 {
            continue;
        }
        if let Some(exposure) = vol.exposure_ev.filter(|v| v.is_finite()) {
            env.exposure_ev = lerp(env.exposure_ev, exposure, t);
        }
        if let Some(bloom) = vol.bloom_intensity.filter(|v| v.is_finite()) {
            env.bloom_intensity = lerp(env.bloom_intensity, bloom.max(0.0), t);
        }
        if let Some(cg) = vol.color_grading {
            env.color_grading = blend_color_grading(env.color_grading, cg, t);
        }
        if let Some(vig) = vol.vignette {
            env.vignette = blend_vignette(env.vignette, vig, t);
        }
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::{Affine3A, Quat};

    fn tr(pos: [f32; 3]) -> WorldTransform {
        WorldTransform::from_affine(Affine3A::from_translation(Vec3::from_array(pos)))
    }

    #[test]
    fn box_volume_blend_distance_and_oriented_transform() {
        let base = SceneEnvironment { exposure_ev: 0.0, bloom_intensity: 0.2, ..Default::default() };
        let rot = Quat::from_rotation_y(std::f32::consts::FRAC_PI_4);
        let wt = WorldTransform::from_affine(Affine3A::from_rotation_translation(rot, Vec3::ZERO));
        let vol = PostProcessVolume3D {
            shape: PostProcessVolumeShape::Box { half_extents: [2.0, 2.0, 2.0] },
            blend_distance: 4.0,
            weight: 1.0,
            exposure_ev: Some(2.0),
            bloom_intensity: Some(1.0),
            ..Default::default()
        };

        let inside = evaluate_post_process_volumes(&base, [0.0, 0.0, 0.0], &[(&wt, &vol)]);
        assert!((inside.exposure_ev - 2.0).abs() < 1e-5);
        assert!((inside.bloom_intensity - 1.0).abs() < 1e-5);

        // Move 2.0m past the +X face in rotated local space (halfway through blend_distance=4.0).
        let half_pos = rot * Vec3::new(4.0, 0.0, 0.0);
        let halfway = evaluate_post_process_volumes(&base, half_pos.to_array(), &[(&wt, &vol)]);
        assert!((halfway.exposure_ev - 1.0).abs() < 1e-4, "expected 1.0 got {}", halfway.exposure_ev);
        assert!((halfway.bloom_intensity - 0.6).abs() < 1e-4, "expected 0.6 got {}", halfway.bloom_intensity);

        let far_pos = rot * Vec3::new(10.0, 0.0, 0.0);
        let outside = evaluate_post_process_volumes(&base, far_pos.to_array(), &[(&wt, &vol)]);
        assert_eq!(outside.exposure_ev, 0.0);
    }

    #[test]
    fn sphere_volume_falloff_weight_and_disabled() {
        let base = SceneEnvironment { exposure_ev: 0.0, ..Default::default() };
        let wt = tr([10.0, 0.0, 0.0]);
        let mut vol = PostProcessVolume3D {
            shape: PostProcessVolumeShape::Sphere { radius: 2.0 },
            blend_distance: 2.0,
            weight: 0.5,
            exposure_ev: Some(4.0),
            ..Default::default()
        };
        let inside = evaluate_post_process_volumes(&base, [11.0, 0.0, 0.0], &[(&wt, &vol)]);
        assert!((inside.exposure_ev - 2.0).abs() < 1e-5);

        let mid = evaluate_post_process_volumes(&base, [13.0, 0.0, 0.0], &[(&wt, &vol)]);
        assert!((mid.exposure_ev - 1.0).abs() < 1e-5);

        let out = evaluate_post_process_volumes(&base, [14.5, 0.0, 0.0], &[(&wt, &vol)]);
        assert_eq!(out.exposure_ev, 0.0);

        vol.enabled = false;
        let disabled = evaluate_post_process_volumes(&base, [10.0, 0.0, 0.0], &[(&wt, &vol)]);
        assert_eq!(disabled.exposure_ev, 0.0);
    }

    #[test]
    fn priority_and_global_vs_local_blending_with_grading_and_vignette() {
        let base = SceneEnvironment::default();
        let wt = tr([0.0, 0.0, 0.0]);
        let global = PostProcessVolume3D {
            is_global: true,
            priority: 0,
            weight: 1.0,
            exposure_ev: Some(-1.0),
            color_grading: Some(ColorGradingSettings {
                enabled: true,
                temperature: 0.4,
                ..Default::default()
            }),
            vignette: Some(VignetteSettings {
                enabled: true,
                intensity: 0.6,
                ..Default::default()
            }),
            ..Default::default()
        };
        let local_hi = PostProcessVolume3D {
            is_global: false,
            shape: PostProcessVolumeShape::Sphere { radius: 5.0 },
            priority: 10,
            weight: 0.5,
            exposure_ev: Some(3.0),
            color_grading: Some(ColorGradingSettings {
                enabled: true,
                temperature: -0.4,
                ..Default::default()
            }),
            vignette: Some(VignetteSettings {
                enabled: true,
                intensity: 0.2,
                ..Default::default()
            }),
            ..Default::default()
        };
        // Even if passed in reverse order, higher priority (10) must blend on top of priority (0).
        let res = evaluate_post_process_volumes(&base, [0.0, 0.0, 0.0], &[(&wt, &local_hi), (&wt, &global)]);
        assert!((res.exposure_ev - 1.0).abs() < 1e-5);
        assert!(res.color_grading.enabled);
        assert!(res.color_grading.temperature.abs() < 1e-5);
        assert!(res.vignette.enabled);
        assert!((res.vignette.intensity - 0.4).abs() < 1e-5);

        // Far outside local sphere: global still applies everywhere.
        let far = evaluate_post_process_volumes(&base, [100.0, 0.0, 0.0], &[(&wt, &local_hi), (&wt, &global)]);
        assert!((far.exposure_ev - (-1.0)).abs() < 1e-5);
        assert!((far.color_grading.temperature - 0.4).abs() < 1e-5);
        assert!((far.vignette.intensity - 0.6).abs() < 1e-5);
    }

    #[test]
    fn tie_priority_preserves_stable_order() {
        let base = SceneEnvironment::default();
        let wt = tr([0.0, 0.0, 0.0]);
        let first = PostProcessVolume3D { is_global: true, priority: 5, exposure_ev: Some(1.0), ..Default::default() };
        let second = PostProcessVolume3D { is_global: true, priority: 5, exposure_ev: Some(4.0), ..Default::default() };
        assert_eq!(evaluate_post_process_volumes(&base, [0.0; 3], &[(&wt, &first), (&wt, &second)]).exposure_ev, 4.0);
        assert_eq!(evaluate_post_process_volumes(&base, [0.0; 3], &[(&wt, &second), (&wt, &first)]).exposure_ev, 1.0);
    }
}
