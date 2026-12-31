//! Sampler key mapping and `SamplerCache` helpers for `MaterialTextureBank`.

use super::MaterialTextureBank;
use crate::pipeline_asset::AnisotropicMode;
use me_gpu::{wgpu, GpuDevice, SamplerAddressMode, SamplerFilterMode, SamplerKey};

pub fn material_sampler_key(mode: AnisotropicMode) -> SamplerKey {
    SamplerKey {
        wrap_u: SamplerAddressMode::Repeat,
        wrap_v: SamplerAddressMode::Repeat,
        wrap_w: SamplerAddressMode::ClampToEdge,
        filter: SamplerFilterMode::Linear,
        mip_filter: SamplerFilterMode::Linear,
        anisotropy: mode.clamp_count() as u8,
    }
}

pub fn environment_sampler_key() -> SamplerKey {
    SamplerKey {
        wrap_u: SamplerAddressMode::Repeat,
        wrap_v: SamplerAddressMode::ClampToEdge,
        wrap_w: SamplerAddressMode::ClampToEdge,
        filter: SamplerFilterMode::Linear,
        mip_filter: SamplerFilterMode::Linear,
        anisotropy: 1,
    }
}

#[cfg(feature = "assets")]
pub fn wrap_mode_to_sampler(mode: me_asset::meta::TextureWrapMode) -> SamplerAddressMode {
    match mode {
        me_asset::meta::TextureWrapMode::Repeat => SamplerAddressMode::Repeat,
        me_asset::meta::TextureWrapMode::Clamp => SamplerAddressMode::ClampToEdge,
        me_asset::meta::TextureWrapMode::Mirror => SamplerAddressMode::MirrorRepeat,
    }
}

#[cfg(feature = "assets")]
pub fn sampler_key_from_import(
    settings: me_asset::TextureImportSettings,
    filter: SamplerFilterMode,
    mode: AnisotropicMode,
) -> SamplerKey {
    let anisotropy = match mode {
        AnisotropicMode::Disabled => 1,
        AnisotropicMode::PerTexture8x => settings.effective_anisotropy(8),
        AnisotropicMode::Forced16x => 16,
    };
    SamplerKey {
        wrap_u: wrap_mode_to_sampler(settings.wrap_u),
        wrap_v: wrap_mode_to_sampler(settings.wrap_v),
        wrap_w: SamplerAddressMode::ClampToEdge,
        filter,
        mip_filter: filter,
        anisotropy,
    }
}

impl MaterialTextureBank {
    pub fn sampler_for(&self, gpu: &GpuDevice, key: SamplerKey) -> wgpu::Sampler {
        self.sampler_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_or_create(gpu, key)
    }

    #[cfg(feature = "assets")]
    pub fn sampler_for_import(
        &self,
        gpu: &GpuDevice,
        settings: me_asset::TextureImportSettings,
        filter: SamplerFilterMode,
        mode: AnisotropicMode,
    ) -> wgpu::Sampler {
        self.sampler_for(gpu, sampler_key_from_import(settings, filter, mode))
    }

    #[cfg(test)]
    pub(crate) fn sampler_cache_len(&self) -> usize {
        self.sampler_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }
}

#[cfg(all(test, feature = "assets"))]
mod tests {
    use super::*;
    use me_asset::{meta::TextureWrapMode, TextureImportSettings};

    #[test]
    fn sampler_key_maps_wrap_modes_and_anisotropy_policy() {
        let base = TextureImportSettings {
            wrap_u: TextureWrapMode::Clamp,
            wrap_v: TextureWrapMode::Mirror,
            anisotropy: 0,
            ..Default::default()
        };

        let auto_8 = sampler_key_from_import(base, SamplerFilterMode::Linear, AnisotropicMode::PerTexture8x);
        assert_eq!(
            auto_8,
            SamplerKey {
                wrap_u: SamplerAddressMode::ClampToEdge,
                wrap_v: SamplerAddressMode::MirrorRepeat,
                wrap_w: SamplerAddressMode::ClampToEdge,
                filter: SamplerFilterMode::Linear,
                mip_filter: SamplerFilterMode::Linear,
                anisotropy: 8,
            }
        );

        let override_4 = TextureImportSettings { anisotropy: 4, ..base };
        assert_eq!(
            sampler_key_from_import(override_4, SamplerFilterMode::Linear, AnisotropicMode::PerTexture8x).anisotropy,
            4
        );
        assert_eq!(
            sampler_key_from_import(override_4, SamplerFilterMode::Linear, AnisotropicMode::Disabled).anisotropy,
            1
        );
        assert_eq!(
            sampler_key_from_import(override_4, SamplerFilterMode::Linear, AnisotropicMode::Forced16x).anisotropy,
            16
        );

        let override_16 = TextureImportSettings { anisotropy: 16, ..base };
        assert_eq!(
            sampler_key_from_import(override_16, SamplerFilterMode::Linear, AnisotropicMode::PerTexture8x).anisotropy,
            16
        );
        assert_eq!(
            sampler_key_from_import(override_16, SamplerFilterMode::Linear, AnisotropicMode::Disabled).anisotropy,
            1
        );
    }

    #[test]
    fn material_texture_bank_caches_imported_samplers() {
        let Ok(gpu) = GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()) else {
            eprintln!("material texture sampler cache check skipped: headless adapter unavailable");
            return;
        };
        let bank = MaterialTextureBank::new(&gpu);
        let initial = bank.sampler_cache_len();
        assert_eq!(initial, 2);

        let default_key = material_sampler_key(AnisotropicMode::Forced16x);
        assert_eq!(bank.sampler_for(&gpu, default_key), bank.sampler);
        assert_eq!(bank.sampler_cache_len(), initial);

        let settings = TextureImportSettings {
            wrap_u: TextureWrapMode::Clamp,
            wrap_v: TextureWrapMode::Mirror,
            anisotropy: 4,
            ..Default::default()
        };
        let first = bank.sampler_for_import(&gpu, settings, SamplerFilterMode::Linear, AnisotropicMode::PerTexture8x);
        let second = bank.sampler_for_import(&gpu, settings, SamplerFilterMode::Linear, AnisotropicMode::PerTexture8x);
        assert_eq!(first, second);
        assert_eq!(bank.sampler_cache_len(), initial + 1);

        let nearest_16 = bank.sampler_for_import(
            &gpu,
            TextureImportSettings { anisotropy: 16, ..settings },
            SamplerFilterMode::Nearest,
            AnisotropicMode::Forced16x,
        );
        let nearest_1 = bank.sampler_for_import(
            &gpu,
            TextureImportSettings { anisotropy: 1, ..settings },
            SamplerFilterMode::Nearest,
            AnisotropicMode::Disabled,
        );
        assert_eq!(nearest_16, nearest_1);
        assert_eq!(bank.sampler_cache_len(), initial + 2);
    }
}
