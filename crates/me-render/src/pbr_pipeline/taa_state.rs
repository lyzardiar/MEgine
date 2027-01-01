//! Temporal Anti-Aliasing (TAA) Halton jitter, projection helper, and persistent history cache.

use me_base::Mat4;
use me_ecs::Entity;
use me_gpu::wgpu;

/// 16-sample Halton(2, 3) low-discrepancy sequence mapped to `[-0.5, 0.5]`.
pub(crate) fn halton_2_3(index: u32) -> [f32; 2] {
    fn halton(mut i: u32, base: u32) -> f32 {
        let mut f = 1.0_f32;
        let mut r = 0.0_f32;
        let inv_base = 1.0_f32 / base as f32;
        while i > 0 {
            f *= inv_base;
            r += f * (i % base) as f32;
            i /= base;
        }
        r
    }
    let sample = (index % 16) + 1;
    [halton(sample, 2) - 0.5, halton(sample, 3) - 0.5]
}

/// Apply a subpixel NDC offset `(jx_ndc, jy_ndc)` to a column-major perspective projection matrix.
///
/// For right-handed perspective where `clip.w = proj.z_axis.w * view_z` (`proj.z_axis.w = -1`),
/// adding `j * proj.z_axis.w` into `proj.z_axis.{x, y}` shifts projected NDC by exactly `+j`.
pub(crate) fn apply_projection_jitter(mut proj: Mat4, jx_ndc: f32, jy_ndc: f32) -> Mat4 {
    if proj.z_axis.w.abs() > 1e-6 {
        proj.z_axis.x += jx_ndc * proj.z_axis.w;
        proj.z_axis.y += jy_ndc * proj.z_axis.w;
    }
    proj
}

/// Compute clamped internal render resolution for TAA temporal upscaling.
pub(crate) fn compute_internal_size(display_size: [u32; 2], render_scale: f32, taa_active: bool) -> [u32; 2] {
    let [w, h] = display_size;
    if !taa_active || !render_scale.is_finite() || render_scale >= 0.999 {
        return display_size;
    }
    let scale = render_scale.clamp(0.25, 1.0);
    let iw = (w as f32 * scale).round().clamp(64.0_f32.min(w.max(1) as f32), w.max(1) as f32) as u32;
    let ih = (h as f32 * scale).round().clamp(64.0_f32.min(h.max(1) as f32), h.max(1) as f32) as u32;
    [iw.max(1), ih.max(1)]
}

/// Per-frame ping-pong history views and jitter values resolved for one camera viewport.
pub(crate) struct TaaFrameSlot {
    pub(crate) prev_view: wgpu::TextureView,
    pub(crate) curr_view: wgpu::TextureView,
    pub(crate) curr_jitter_ndc: [f32; 2],
    pub(crate) prev_jitter_ndc: [f32; 2],
    pub(crate) history_valid: bool,
}

struct TaaHistoryEntry {
    key: (Option<Entity>, [u32; 2]),
    _textures: [wgpu::Texture; 2],
    views: [wgpu::TextureView; 2],
    write_idx: usize,
    frame_index: u32,
    prev_jitter_ndc: [f32; 2],
    last_internal_size: [u32; 2],
    valid: bool,
}

impl TaaHistoryEntry {
    fn new(device: &wgpu::Device, key: (Option<Entity>, [u32; 2]), internal_size: [u32; 2]) -> Self {
        let [w, h] = key.1;
        let desc = |label| wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        };
        let t0 = device.create_texture(&desc("me-render-taa-history-0"));
        let t1 = device.create_texture(&desc("me-render-taa-history-1"));
        let v0 = t0.create_view(&Default::default());
        let v1 = t1.create_view(&Default::default());
        Self {
            key,
            _textures: [t0, t1],
            views: [v0, v1],
            write_idx: 0,
            frame_index: 0,
            prev_jitter_ndc: [0.0; 2],
            last_internal_size: internal_size,
            valid: false,
        }
    }
}

/// LRU cache (cap 4) of persistent ping-pong TAA history targets keyed by `(camera_entity, display_size)`.
#[derive(Default)]
pub(crate) struct TaaHistoryCache {
    entries: Vec<TaaHistoryEntry>,
}

impl TaaHistoryCache {
    const MAX_ENTRIES: usize = 4;

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(crate) fn resolve_slot(
        &mut self,
        device: &wgpu::Device,
        key: (Option<Entity>, [u32; 2]),
        internal_size: [u32; 2],
        camera_cut: bool,
    ) -> TaaFrameSlot {
        let entry = if let Some(pos) = self.entries.iter().position(|e| e.key == key) {
            let e = self.entries.remove(pos);
            self.entries.push(e);
            self.entries.last_mut().expect("pushed entry")
        } else {
            if self.entries.len() >= Self::MAX_ENTRIES {
                self.entries.remove(0);
            }
            self.entries.push(TaaHistoryEntry::new(device, key, internal_size));
            self.entries.last_mut().expect("pushed entry")
        };

        let history_valid = entry.valid && !camera_cut && entry.last_internal_size == internal_size;
        let jitter_px = halton_2_3(entry.frame_index);
        let curr_jitter_ndc = [
            jitter_px[0] * 2.0 / internal_size[0].max(1) as f32,
            jitter_px[1] * 2.0 / internal_size[1].max(1) as f32,
        ];
        let prev_jitter_ndc = if history_valid { entry.prev_jitter_ndc } else { curr_jitter_ndc };

        let read_idx = 1 - entry.write_idx;
        let prev_view = entry.views[read_idx].clone();
        let curr_view = entry.views[entry.write_idx].clone();

        entry.write_idx = read_idx;
        entry.frame_index = entry.frame_index.wrapping_add(1);
        entry.prev_jitter_ndc = curr_jitter_ndc;
        entry.last_internal_size = internal_size;
        entry.valid = true;

        TaaFrameSlot { prev_view, curr_view, curr_jitter_ndc, prev_jitter_ndc, history_valid }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::Vec4;

    #[test]
    fn halton_2_3_is_bounded_and_unique_over_16_samples() {
        let samples: Vec<[f32; 2]> = (0..16).map(halton_2_3).collect();
        for (i, s) in samples.iter().enumerate() {
            assert!((-0.5..=0.5).contains(&s[0]), "x out of range at {i}: {}", s[0]);
            assert!((-0.5..=0.5).contains(&s[1]), "y out of range at {i}: {}", s[1]);
            for (j, other) in samples.iter().enumerate().skip(i + 1) {
                let d = (s[0] - other[0]).hypot(s[1] - other[1]);
                assert!(d > 1e-4, "duplicate Halton sample {i} and {j}");
            }
        }
        assert_eq!(halton_2_3(0), halton_2_3(16));
    }

    #[test]
    fn apply_projection_jitter_matches_exact_ndc_offset() {
        let proj = crate::extract::ExtractedCamera::default().proj;
        let jx_ndc = 0.375 * 2.0 / 1280.0;
        let jy_ndc = -0.25 * 2.0 / 720.0;
        let jittered = apply_projection_jitter(proj, jx_ndc, jy_ndc);
        for p in [
            Vec4::new(0.0, 0.0, -5.0, 1.0),
            Vec4::new(1.7, -0.9, -3.2, 1.0),
            Vec4::new(-4.0, 2.5, -25.0, 1.0),
        ] {
            let cu = proj * p;
            let cj = jittered * p;
            let ndc_u = cu.truncate() / cu.w;
            let ndc_j = cj.truncate() / cj.w;
            assert!((ndc_j.x - ndc_u.x - jx_ndc).abs() < 1e-6, "dx mismatch: {} vs {}", ndc_j.x - ndc_u.x, jx_ndc);
            assert!((ndc_j.y - ndc_u.y - jy_ndc).abs() < 1e-6, "dy mismatch: {} vs {}", ndc_j.y - ndc_u.y, jy_ndc);
            assert!((ndc_j.z - ndc_u.z).abs() < 1e-6, "dz changed");
        }
    }

    #[test]
    fn internal_size_clamps_and_respects_taa_flag() {
        assert_eq!(compute_internal_size([1280, 720], 0.5, false), [1280, 720]);
        assert_eq!(compute_internal_size([1280, 720], 1.25, true), [1280, 720]);
        assert_eq!(compute_internal_size([1280, 720], 0.5, true), [640, 360]);
        assert_eq!(compute_internal_size([1280, 720], 0.01, true), [320, 180]);
        assert_eq!(compute_internal_size([100, 100], 0.25, true), [64, 64]);
        assert_eq!(compute_internal_size([32, 32], 0.5, true), [32, 32]);
    }

    #[test]
    fn taa_history_cache_handles_invalidation_and_lru_cap() {
        let Ok(gpu) = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()) else {
            return;
        };
        let mut cache = TaaHistoryCache::default();
        let k0 = (Some(Entity::from_bits(1)), [64, 64]);
        let s0 = cache.resolve_slot(&gpu.device, k0, [64, 64], false);
        assert!(!s0.history_valid, "first frame must invalidate");
        let s1 = cache.resolve_slot(&gpu.device, k0, [64, 64], false);
        assert!(s1.history_valid, "second matching frame must be valid");
        assert_eq!(s1.prev_jitter_ndc, s0.curr_jitter_ndc);
        assert_ne!(s1.curr_view, s0.curr_view, "ping-pong must swap write target");
        assert_eq!(s1.prev_view, s0.curr_view, "ping-pong must read previous write target");

        let s_cut = cache.resolve_slot(&gpu.device, k0, [64, 64], true);
        assert!(!s_cut.history_valid, "camera_cut must invalidate");
        let s_resize = cache.resolve_slot(&gpu.device, k0, [32, 32], false);
        assert!(!s_resize.history_valid, "internal_size mismatch must invalidate");

        for id in 2..=5 {
            cache.resolve_slot(&gpu.device, (Some(Entity::from_bits(id)), [64, 64]), [64, 64], false);
        }
        assert_eq!(cache.entries.len(), TaaHistoryCache::MAX_ENTRIES);
        let evicted = cache.resolve_slot(&gpu.device, k0, [64, 64], false);
        assert!(!evicted.history_valid, "LRU evicted entry must restart invalid");
        cache.clear();
        assert!(cache.entries.is_empty());
    }
}
