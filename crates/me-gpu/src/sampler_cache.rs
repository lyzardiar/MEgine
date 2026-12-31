//! Reusable `wgpu::Sampler` cache parameterized by address mode, filter mode, and anisotropy.

use crate::GpuDevice;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum SamplerAddressMode {
    #[default]
    Repeat,
    ClampToEdge,
    MirrorRepeat,
}

impl SamplerAddressMode {
    pub fn to_wgpu(self) -> wgpu::AddressMode {
        match self {
            Self::Repeat => wgpu::AddressMode::Repeat,
            Self::ClampToEdge => wgpu::AddressMode::ClampToEdge,
            Self::MirrorRepeat => wgpu::AddressMode::MirrorRepeat,
        }
    }
}

impl From<SamplerAddressMode> for wgpu::AddressMode {
    fn from(mode: SamplerAddressMode) -> Self {
        mode.to_wgpu()
    }
}

impl From<wgpu::AddressMode> for SamplerAddressMode {
    fn from(mode: wgpu::AddressMode) -> Self {
        match mode {
            wgpu::AddressMode::Repeat => Self::Repeat,
            wgpu::AddressMode::MirrorRepeat => Self::MirrorRepeat,
            wgpu::AddressMode::ClampToEdge | wgpu::AddressMode::ClampToBorder => Self::ClampToEdge,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum SamplerFilterMode {
    #[default]
    Linear,
    Nearest,
}

impl SamplerFilterMode {
    pub fn to_wgpu(self) -> wgpu::FilterMode {
        match self {
            Self::Linear => wgpu::FilterMode::Linear,
            Self::Nearest => wgpu::FilterMode::Nearest,
        }
    }

    pub fn to_wgpu_mipmap(self) -> wgpu::MipmapFilterMode {
        match self {
            Self::Linear => wgpu::MipmapFilterMode::Linear,
            Self::Nearest => wgpu::MipmapFilterMode::Nearest,
        }
    }
}

impl From<SamplerFilterMode> for wgpu::FilterMode {
    fn from(mode: SamplerFilterMode) -> Self {
        mode.to_wgpu()
    }
}

impl From<wgpu::FilterMode> for SamplerFilterMode {
    fn from(mode: wgpu::FilterMode) -> Self {
        match mode {
            wgpu::FilterMode::Linear => Self::Linear,
            wgpu::FilterMode::Nearest => Self::Nearest,
        }
    }
}

impl From<SamplerFilterMode> for wgpu::MipmapFilterMode {
    fn from(mode: SamplerFilterMode) -> Self {
        mode.to_wgpu_mipmap()
    }
}

impl From<wgpu::MipmapFilterMode> for SamplerFilterMode {
    fn from(mode: wgpu::MipmapFilterMode) -> Self {
        match mode {
            wgpu::MipmapFilterMode::Linear => Self::Linear,
            wgpu::MipmapFilterMode::Nearest => Self::Nearest,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct SamplerKey {
    pub wrap_u: SamplerAddressMode,
    pub wrap_v: SamplerAddressMode,
    pub wrap_w: SamplerAddressMode,
    pub filter: SamplerFilterMode,
    pub mip_filter: SamplerFilterMode,
    pub anisotropy: u8,
}

impl Default for SamplerKey {
    fn default() -> Self {
        Self {
            wrap_u: SamplerAddressMode::Repeat,
            wrap_v: SamplerAddressMode::Repeat,
            wrap_w: SamplerAddressMode::Repeat,
            filter: SamplerFilterMode::Linear,
            mip_filter: SamplerFilterMode::Linear,
            anisotropy: 1,
        }
    }
}

fn normalize_anisotropy(value: u8) -> u8 {
    match value {
        0 | 1 => 1,
        2 | 3 => 2,
        4..=7 => 4,
        8..=15 => 8,
        _ => 16,
    }
}

impl SamplerKey {
    /// Normalize anisotropy to a valid WebGPU/wgpu state.
    ///
    /// Software adapters and non-trilinear samplers always downgrade `anisotropy` to `1`.
    pub fn normalized(self, is_software: bool) -> Self {
        let anisotropy = if is_software
            || self.filter != SamplerFilterMode::Linear
            || self.mip_filter != SamplerFilterMode::Linear
        {
            1
        } else {
            normalize_anisotropy(self.anisotropy)
        };
        Self { anisotropy, ..self }
    }
}

#[derive(Default)]
pub struct SamplerCache {
    samplers: HashMap<SamplerKey, wgpu::Sampler>,
}

impl SamplerCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_or_create(&mut self, gpu: &GpuDevice, key: SamplerKey) -> wgpu::Sampler {
        let supports_aniso = !gpu.caps.is_software
            && gpu.adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::ANISOTROPIC_FILTERING);
        let key = key.normalized(!supports_aniso);
        self.samplers
            .entry(key)
            .or_insert_with(|| {
                gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("me-gpu-cached-sampler"),
                    address_mode_u: key.wrap_u.to_wgpu(),
                    address_mode_v: key.wrap_v.to_wgpu(),
                    address_mode_w: key.wrap_w.to_wgpu(),
                    mag_filter: key.filter.to_wgpu(),
                    min_filter: key.filter.to_wgpu(),
                    mipmap_filter: key.mip_filter.to_wgpu_mipmap(),
                    anisotropy_clamp: u16::from(key.anisotropy),
                    ..Default::default()
                })
            })
            .clone()
    }

    pub fn len(&self) -> usize {
        self.samplers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samplers.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampler_modes_and_keys_normalize_for_webgpu_constraints() {
        for mode in [
            SamplerAddressMode::Repeat,
            SamplerAddressMode::ClampToEdge,
            SamplerAddressMode::MirrorRepeat,
        ] {
            let wgpu_mode: wgpu::AddressMode = mode.into();
            assert_eq!(SamplerAddressMode::from(wgpu_mode), mode);
        }
        for mode in [SamplerFilterMode::Linear, SamplerFilterMode::Nearest] {
            assert_eq!(SamplerFilterMode::from(wgpu::FilterMode::from(mode)), mode);
            assert_eq!(SamplerFilterMode::from(wgpu::MipmapFilterMode::from(mode)), mode);
        }

        let base = SamplerKey::default();
        for (raw, expected) in [
            (0, 1),
            (1, 1),
            (2, 2),
            (3, 2),
            (4, 4),
            (7, 4),
            (8, 8),
            (15, 8),
            (16, 16),
            (64, 16),
        ] {
            assert_eq!(SamplerKey { anisotropy: raw, ..base }.normalized(false).anisotropy, expected);
        }
        assert_eq!(
            SamplerKey { filter: SamplerFilterMode::Nearest, anisotropy: 16, ..base }
                .normalized(false)
                .anisotropy,
            1
        );
        assert_eq!(
            SamplerKey { mip_filter: SamplerFilterMode::Nearest, anisotropy: 16, ..base }
                .normalized(false)
                .anisotropy,
            1
        );
        assert_eq!(SamplerKey { anisotropy: 16, ..base }.normalized(true).anisotropy, 1);
    }

    #[test]
    fn sampler_cache_creates_reuses_and_downgrades_headless() {
        let Ok(mut gpu) = GpuDevice::new_headless(crate::GpuDeviceConfig::default()) else {
            eprintln!("sampler cache check skipped: headless adapter unavailable");
            return;
        };
        std::sync::Arc::get_mut(&mut gpu).unwrap().caps.is_software = false;
        let mut cache = SamplerCache::new();
        assert!(cache.is_empty());

        let mut created = 0usize;
        for (wrap_u, wrap_v) in [
            (SamplerAddressMode::Repeat, SamplerAddressMode::Repeat),
            (SamplerAddressMode::ClampToEdge, SamplerAddressMode::MirrorRepeat),
            (SamplerAddressMode::MirrorRepeat, SamplerAddressMode::ClampToEdge),
        ] {
            for anisotropy in [1u8, 2, 4, 8, 16] {
                let key = SamplerKey {
                    wrap_u,
                    wrap_v,
                    wrap_w: SamplerAddressMode::ClampToEdge,
                    filter: SamplerFilterMode::Linear,
                    mip_filter: SamplerFilterMode::Linear,
                    anisotropy,
                };
                let first = cache.get_or_create(&gpu, key);
                created += 1;
                assert_eq!(cache.len(), created);
                let second = cache.get_or_create(&gpu, key);
                assert_eq!(cache.len(), created);
                assert_eq!(first, second);
            }
        }

        // Nearest filtering with anisotropy 16 must downgrade to 1 and share the cached handle.
        let nearest_base = SamplerKey {
            filter: SamplerFilterMode::Nearest,
            mip_filter: SamplerFilterMode::Nearest,
            anisotropy: 1,
            ..Default::default()
        };
        let nearest_1 = cache.get_or_create(&gpu, nearest_base);
        let nearest_16 = cache.get_or_create(&gpu, SamplerKey { anisotropy: 16, ..nearest_base });
        assert_eq!(nearest_1, nearest_16);
        assert_eq!(cache.len(), created + 1);

        // Software adapters force anisotropy = 1 and reuse the anisotropy = 1 entry.
        std::sync::Arc::get_mut(&mut gpu).unwrap().caps.is_software = true;
        let mut sw_cache = SamplerCache::new();
        let sw_1 = sw_cache.get_or_create(&gpu, SamplerKey { anisotropy: 1, ..Default::default() });
        let sw_16 = sw_cache.get_or_create(&gpu, SamplerKey { anisotropy: 16, ..Default::default() });
        assert_eq!(sw_1, sw_16);
        assert_eq!(sw_cache.len(), 1);
    }
}
