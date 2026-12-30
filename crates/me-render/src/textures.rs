//! GPU 2D-Array PBR material texture bank (`albedo` sRGB, `normal` linear, `orm` linear
//! Occlusion/Roughness/Metallic, `emissive` sRGB) + spherically convolved `Rgba16Float`
//! equirectangular HDRI environment map for `me-render`.
//!
//! Supports per-scene adaptive array allocation (`configure_for_scene`) so medium scenes like
//! UE4 Sun Temple run all 48 Albedo/Normal/ORM maps at native 1024x1024 while massive 254-material
//! scenes like Bistro run 1024x1024 Albedo + 512x512 Normal/ORM cleanly within VRAM budgets.

#[cfg(feature = "env-ibl")]
pub(crate) mod env_ibl;
mod layout;
mod prepare;
#[cfg(test)]
mod tests;

#[cfg(feature = "env-ibl")]
pub use env_ibl::{decode_radiance_hdr_rgba32f, prepare_environment_hdr_f16, prepare_environment_hdr_f16_with_sun_exclusion};
pub use layout::MaterialTexturePlan;
pub use prepare::{prepare_texture_mips_rgba, prepared_mip_chain_byte_len};

use layout::{TextureLayout, layers_for_scene};
use me_gpu::{wgpu, GpuDevice};
use std::{collections::HashMap, sync::{OnceLock, atomic::{AtomicU64, Ordering}}};

pub const ENV_HDR_WIDTH: u32 = 2048;
pub const ENV_HDR_HEIGHT: u32 = 1024;
pub const ENV_HDR_MIPS: u32 = 11; // mip 0 = sharp 2K skybox, mip 1..6 = GGX specular, mip 7..10 = SH9 diffuse irradiance

/// Total byte length of a pre-convolved `Rgba16Float` 11-mip equirectangular HDRI pyramid.
pub fn prepared_env_hdr_byte_len() -> usize {
    env_hdr_byte_len(ENV_HDR_WIDTH, ENV_HDR_HEIGHT, ENV_HDR_MIPS)
}

fn env_hdr_byte_len(mut lw: u32, mut lh: u32, mips: u32) -> usize {
    let mut total = 0usize;
    for _ in 0..mips {
        total += (lw * lh * 8) as usize;
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    total
}

const WHITE_MAP: [u8; 4] = [255; 4];
const FLAT_NORMAL_MAP: [u8; 4] = [128, 128, 255, 255];

fn next_project_texture_generation() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub struct MaterialTextureBank {
    pub albedo_size: u32,
    pub normal_size: u32,
    pub orm_size: u32,
    pub emissive_size: u32,
    pub albedo_max_layers: u32,
    pub normal_max_layers: u32,
    pub orm_max_layers: u32,
    pub emissive_max_layers: u32,
    pub albedo_texture: wgpu::Texture,
    pub albedo_view: wgpu::TextureView,
    pub normal_texture: wgpu::Texture,
    pub normal_view: wgpu::TextureView,
    pub orm_texture: wgpu::Texture,
    pub orm_view: wgpu::TextureView,
    pub emissive_texture: wgpu::Texture,
    pub emissive_view: wgpu::TextureView,
    pub env_hdr_texture: wgpu::Texture,
    pub env_hdr_view: wgpu::TextureView,
    pub(crate) has_custom_environment_hdr: bool,
    pub sampler: wgpu::Sampler,
    pub env_sampler: wgpu::Sampler,
    next_albedo_layer: u32,
    /// Maximum uploaded alpha over all texels and mip levels, indexed by layer.
    pub(crate) albedo_max_alpha: Vec<u8>,
    /// Level-zero Alpha for Scene picking. Constant layers need only their scalar bound.
    pub(crate) albedo_pick_alpha: Vec<Option<Box<[u8]>>>,
    next_normal_layer: u32,
    next_orm_layer: u32,
    next_emissive_layer: u32,
    planned_startup: bool,
    project_generation: u64,
    // Base, Normal, ORM, and Emissive can read the same bytes, but require different storage and mips.
    project_layers: [HashMap<[u8; 32], u32>; 4],
}

enum InitialEnvironment<'a> {
    Studio,
    DeferredStudio,
    Prepared(&'a [u8]),
}

impl MaterialTextureBank {
    pub fn new(gpu: &GpuDevice) -> Self {
        Self::with_initial_plan(gpu, None)
    }

    pub(crate) fn with_initial_plan(gpu: &GpuDevice, plan: Option<MaterialTexturePlan>) -> Self {
        Self::with_native_plan(gpu, plan, InitialEnvironment::Studio)
    }

    pub(crate) fn with_project_startup(gpu: &GpuDevice, plan: Option<MaterialTexturePlan>) -> Self {
        Self::with_native_plan(gpu, plan, InitialEnvironment::DeferredStudio)
    }

    #[cfg(feature = "surface-shader")]
    pub(crate) fn for_surface_preview(gpu: &GpuDevice) -> Self {
        Self::with_layout(gpu, TextureLayout { sizes: [1; 4], layers: [1; 4] }, false, InitialEnvironment::DeferredStudio)
    }

    fn with_native_plan(gpu: &GpuDevice, plan: Option<MaterialTexturePlan>, environment: InitialEnvironment<'_>) -> Self {
        let device_max = gpu.device.limits().max_texture_array_layers;
        let software = gpu.caps.is_software;
        let defaults = TextureLayout::defaults(software, device_max);
        let layout = plan.map_or(defaults, |plan| plan.layout(software, device_max).keep_same_size_capacity(defaults));
        Self::with_layout(gpu, layout, plan.is_some(), environment)
    }

    pub(crate) fn with_web_startup(gpu: &GpuDevice, non_default_layers: Option<[u32; 4]>, prepared_environment: Option<&[u8]>) -> Result<Self, String> {
        let environment = match prepared_environment {
            Some(blob) if blob.len() == prepared_env_hdr_byte_len() => InitialEnvironment::Prepared(blob),
            Some(blob) => return Err(format!("Prepared HDR has {} bytes, expected {}", blob.len(), prepared_env_hdr_byte_len())),
            None => InitialEnvironment::DeferredStudio,
        };
        let device_max = gpu.device.limits().max_texture_array_layers;
        let layout = match non_default_layers {
            Some(layers) => TextureLayout::web_compact(layers, device_max)?,
            None => TextureLayout::defaults(gpu.caps.is_software, device_max),
        };
        Ok(Self::with_layout(gpu, layout, false, environment))
    }

    fn with_layout(gpu: &GpuDevice, layout: TextureLayout, planned_startup: bool, environment: InitialEnvironment<'_>) -> Self {
        let [albedo_size, normal_size, orm_size, emissive_size] = layout.sizes;
        let [albedo_max_layers, normal_max_layers, orm_max_layers, emissive_max_layers] = layout.layers;

        let (albedo_texture, albedo_view) = create_array_tex(gpu, "me-render-albedo-array", albedo_size, albedo_max_layers, wgpu::TextureFormat::Rgba8UnormSrgb, WHITE_MAP);
        let (normal_texture, normal_view) = create_array_tex(gpu, "me-render-normal-array", normal_size, normal_max_layers, wgpu::TextureFormat::Rgba8Unorm, FLAT_NORMAL_MAP);
        let (orm_texture, orm_view) = create_array_tex(gpu, "me-render-orm-array", orm_size, orm_max_layers, wgpu::TextureFormat::Rgba8Unorm, WHITE_MAP);
        let (emissive_texture, emissive_view) = create_array_tex(gpu, "me-render-emissive-array", emissive_size, emissive_max_layers, wgpu::TextureFormat::Rgba8UnormSrgb, WHITE_MAP);

        let (env_hdr_texture, env_hdr_view) = create_environment_texture(gpu, !matches!(&environment, InitialEnvironment::DeferredStudio));

        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-material-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: if gpu.caps.is_software { 1 } else { 16 },
            ..Default::default()
        });
        let env_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-env-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let mut bank = Self {
            albedo_size,
            normal_size,
            orm_size,
            emissive_size,
            albedo_max_layers,
            normal_max_layers,
            orm_max_layers,
            emissive_max_layers,
            albedo_texture,
            albedo_view,
            normal_texture,
            normal_view,
            orm_texture,
            orm_view,
            emissive_texture,
            emissive_view,
            env_hdr_texture,
            env_hdr_view,
            has_custom_environment_hdr: false,
            sampler,
            env_sampler,
            next_albedo_layer: 1,
            albedo_max_alpha: vec![255],
            albedo_pick_alpha: vec![None],
            next_normal_layer: 1,
            next_orm_layer: 1,
            next_emissive_layer: 1,
            planned_startup,
            project_generation: next_project_texture_generation(),
            project_layers: Default::default(),
        };
        match environment {
            InitialEnvironment::Studio => bank.upload_default_studio_environment(gpu),
            InitialEnvironment::DeferredStudio => {}
            InitialEnvironment::Prepared(blob) => bank.upload_environment_hdr_f16(gpu, blob),
        }
        bank
    }

    pub fn target_sizes_for_scene_with_cap(
        gpu: &GpuDevice,
        need_albedo: u32,
        need_normal: u32,
        need_orm: u32,
        need_emissive: u32,
        max_cap: u32,
    ) -> (u32, u32, u32, u32) {
        MaterialTexturePlan::new([need_albedo, need_normal, need_orm, need_emissive], max_cap).target_sizes(gpu)
    }

    /// Allocate the same dimensions used by the baker, even when a source failed to decode.
    pub fn configure_for_scene(
        &mut self,
        gpu: &GpuDevice,
        need_albedo: u32,
        need_normal: u32,
        need_orm: u32,
        need_emissive: u32,
        (a_size, n_size, o_size, e_size): (u32, u32, u32, u32),
    ) {
        let device_max = gpu.device.limits().max_texture_array_layers;
        let mut layout = TextureLayout { sizes: [a_size, n_size, o_size, e_size], layers: layers_for_scene(device_max, [need_albedo, need_normal, need_orm, need_emissive]) };
        let first = std::mem::take(&mut self.planned_startup);
        if first { layout = layout.keep_same_size_capacity(TextureLayout::defaults(gpu.caps.is_software, device_max)); }
        let resize = |old_size, old_layers, size, layers| size != old_size || layers > old_layers || (first && layers < old_layers);
        let [a_layers, n_layers, o_layers, e_layers] = layout.layers;
        if resize(self.albedo_size, self.albedo_max_layers, a_size, a_layers) {
            let (tex, view) = create_array_tex(gpu, "me-render-albedo-array", a_size, a_layers, wgpu::TextureFormat::Rgba8UnormSrgb, WHITE_MAP);
            self.albedo_texture = tex;
            self.albedo_view = view;
            self.albedo_size = a_size;
            self.albedo_max_layers = a_layers;
        }
        if resize(self.normal_size, self.normal_max_layers, n_size, n_layers) {
            let (tex, view) = create_array_tex(gpu, "me-render-normal-array", n_size, n_layers, wgpu::TextureFormat::Rgba8Unorm, FLAT_NORMAL_MAP);
            self.normal_texture = tex;
            self.normal_view = view;
            self.normal_size = n_size;
            self.normal_max_layers = n_layers;
        }
        if resize(self.orm_size, self.orm_max_layers, o_size, o_layers) {
            let (tex, view) = create_array_tex(gpu, "me-render-orm-array", o_size, o_layers, wgpu::TextureFormat::Rgba8Unorm, WHITE_MAP);
            self.orm_texture = tex;
            self.orm_view = view;
            self.orm_size = o_size;
            self.orm_max_layers = o_layers;
        }
        if resize(self.emissive_size, self.emissive_max_layers, e_size, e_layers) {
            let (tex, view) = create_array_tex(gpu, "me-render-emissive-array", e_size, e_layers, wgpu::TextureFormat::Rgba8UnormSrgb, WHITE_MAP);
            self.emissive_texture = tex;
            self.emissive_view = view;
            self.emissive_size = e_size;
            self.emissive_max_layers = e_layers;
        }
        self.reset_custom_layers();
    }

    pub fn reset_custom_layers(&mut self) {
        self.next_albedo_layer = 1;
        self.albedo_max_alpha.truncate(1);
        self.albedo_pick_alpha.truncate(1);
        self.next_normal_layer = 1;
        self.next_orm_layer = 1;
        self.next_emissive_layer = 1;
        self.project_generation = next_project_texture_generation();
        for layers in &mut self.project_layers { layers.clear(); }
    }

    pub(crate) fn project_texture_generation(&self) -> u64 { self.project_generation }

    pub(crate) fn project_texture_layer(&self, normal: bool, digest: [u8; 32]) -> Option<u32> {
        self.project_texture_layer_slot(usize::from(normal), digest)
    }

    pub(crate) fn upload_project_texture(&mut self, gpu: &GpuDevice, normal: bool, digest: [u8; 32], width: u32, height: u32, rgba: &[u8]) -> Result<u32, String> {
        self.upload_project_texture_slot(gpu, usize::from(normal), digest, width, height, rgba)
    }

    pub(crate) fn project_texture_layer_slot(&self, slot: usize, digest: [u8; 32]) -> Option<u32> {
        self.project_layers.get(slot)?.get(&digest).copied()
    }

    pub(crate) fn project_texture_digest(&self, slot: usize, layer: u32) -> Option<[u8; 32]> {
        if layer == 0 { return None; }
        self.project_layers.get(slot)?.iter().find_map(|(&digest, &mapped)| (mapped == layer).then_some(digest))
    }

    pub(crate) fn upload_project_texture_prepared(&mut self, gpu: &GpuDevice, normal: bool, digest: [u8; 32], mips: &[u8]) -> Result<u32, String> {
        self.upload_project_texture_prepared_slot(gpu, usize::from(normal), digest, mips)
    }

    pub(crate) fn upload_project_texture_prepared_slot(&mut self, gpu: &GpuDevice, slot: usize, digest: [u8; 32], mips: &[u8]) -> Result<u32, String> {
        let (size, role, upload): (u32, &str, fn(&mut Self, &GpuDevice, &[u8]) -> u32) = match slot {
            0 => (self.albedo_size, "Base", Self::upload_albedo_prepared),
            1 => (self.normal_size, "Normal", Self::upload_normal_prepared),
            2 => (self.orm_size, "ORM", Self::upload_orm_prepared),
            3 => (self.emissive_size, "Emissive", Self::upload_emissive_prepared),
            _ => return Err("Invalid material texture slot".into()),
        };
        if mips.len() != prepared_mip_chain_byte_len(size) {
            return Err(format!("Invalid {role} map mip chain ({size}×{size}, {} bytes)", mips.len()));
        }
        if let Some(layer) = self.project_texture_layer_slot(slot, digest) { return Ok(layer); }
        let layer = upload(self, gpu, mips);
        if layer == 0 { return Err(format!("{role} map texture array is full")); }
        self.project_layers[slot].insert(digest, layer);
        Ok(layer)
    }

    pub(crate) fn upload_project_texture_slot(&mut self, gpu: &GpuDevice, slot: usize, digest: [u8; 32], width: u32, height: u32, rgba: &[u8]) -> Result<u32, String> {
        if slot >= 4 {
            return Err("Invalid material texture slot".into());
        }
        let len = width.checked_mul(height).and_then(|pixels| pixels.checked_mul(4));
        if width == 0 || height == 0 || len.map(|len| len as usize) != Some(rgba.len()) {
            return Err(format!("Invalid RGBA8 project texture ({width}×{height}, {} bytes)", rgba.len()));
        }
        if let Some(layer) = self.project_texture_layer_slot(slot, digest) { return Ok(layer); }
        let (layer, role) = match slot {
            0 => (self.upload_albedo_rgba(gpu, width, height, rgba), "Base"),
            1 => (self.upload_normal_rgba(gpu, width, height, rgba), "Normal"),
            2 => (self.upload_orm_rgba(gpu, width, height, rgba), "ORM"),
            3 => (self.upload_emissive_rgba(gpu, width, height, rgba), "Emissive"),
            _ => unreachable!(),
        };
        if layer == 0 {
            return Err(format!("{role} map texture array is full"));
        }
        self.project_layers[slot].insert(digest, layer);
        Ok(layer)
    }

    pub(crate) fn has_albedo_capacity(&self) -> bool {
        self.next_albedo_layer < self.albedo_max_layers
    }

    pub(crate) fn remaining_layers(&self) -> [u32; 4] {
        [
            self.albedo_max_layers.saturating_sub(self.next_albedo_layer),
            self.normal_max_layers.saturating_sub(self.next_normal_layer),
            self.orm_max_layers.saturating_sub(self.next_orm_layer),
            self.emissive_max_layers.saturating_sub(self.next_emissive_layer),
        ]
    }

    pub fn upload_albedo_rgba(&mut self, gpu: &GpuDevice, w: u32, h: u32, rgba: &[u8]) -> u32 {
        if self.next_albedo_layer >= self.albedo_max_layers || w == 0 || h == 0 {
            return 0;
        }
        let blob = prepare_texture_mips_rgba(w, h, rgba, self.albedo_size, true, false);
        self.upload_albedo_prepared(gpu, &blob)
    }

    pub fn upload_normal_rgba(&mut self, gpu: &GpuDevice, w: u32, h: u32, rgba: &[u8]) -> u32 {
        if self.next_normal_layer >= self.normal_max_layers || w == 0 || h == 0 {
            return 0;
        }
        let blob = prepare_texture_mips_rgba(w, h, rgba, self.normal_size, false, true);
        self.upload_normal_prepared(gpu, &blob)
    }

    pub fn upload_orm_rgba(&mut self, gpu: &GpuDevice, w: u32, h: u32, rgba: &[u8]) -> u32 {
        if self.next_orm_layer >= self.orm_max_layers || w == 0 || h == 0 {
            return 0;
        }
        let blob = prepare_texture_mips_rgba(w, h, rgba, self.orm_size, false, false);
        self.upload_orm_prepared(gpu, &blob)
    }

    pub fn upload_emissive_rgba(&mut self, gpu: &GpuDevice, w: u32, h: u32, rgba: &[u8]) -> u32 {
        if self.next_emissive_layer >= self.emissive_max_layers || w == 0 || h == 0 {
            return 0;
        }
        let blob = prepare_texture_mips_rgba(w, h, rgba, self.emissive_size, true, false);
        self.upload_emissive_prepared(gpu, &blob)
    }

    pub fn upload_albedo_prepared(&mut self, gpu: &GpuDevice, mip_blob: &[u8]) -> u32 {
        if self.next_albedo_layer >= self.albedo_max_layers
            || mip_blob.len() < prepared_mip_chain_byte_len(self.albedo_size)
        {
            return 0;
        }
        let layer = self.next_albedo_layer;
        self.next_albedo_layer += 1;
        let bytes = &mip_blob[..prepared_mip_chain_byte_len(self.albedo_size)];
        let pixels = self.albedo_size as usize * self.albedo_size as usize;
        let (min, max) = bytes.chunks_exact(4).map(|pixel| pixel[3])
            .fold((255u8, 0u8), |(lo, hi), a| (lo.min(a), hi.max(a)));
        self.albedo_max_alpha.push(max);
        self.albedo_pick_alpha.push((min != max).then(|| {
            bytes.chunks_exact(4).take(pixels).map(|pixel| pixel[3]).collect()
        }));
        upload_prepared_mips(gpu, &self.albedo_texture, layer, self.albedo_size, mip_blob);
        layer
    }

    pub fn upload_normal_prepared(&mut self, gpu: &GpuDevice, mip_blob: &[u8]) -> u32 {
        if self.next_normal_layer >= self.normal_max_layers
            || mip_blob.len() < prepared_mip_chain_byte_len(self.normal_size)
        {
            return 0;
        }
        let layer = self.next_normal_layer;
        self.next_normal_layer += 1;
        upload_prepared_mips(gpu, &self.normal_texture, layer, self.normal_size, mip_blob);
        layer
    }

    pub fn upload_orm_prepared(&mut self, gpu: &GpuDevice, mip_blob: &[u8]) -> u32 {
        if self.next_orm_layer >= self.orm_max_layers
            || mip_blob.len() < prepared_mip_chain_byte_len(self.orm_size)
        {
            return 0;
        }
        let layer = self.next_orm_layer;
        self.next_orm_layer += 1;
        upload_prepared_mips(gpu, &self.orm_texture, layer, self.orm_size, mip_blob);
        layer
    }

    pub fn upload_emissive_prepared(&mut self, gpu: &GpuDevice, mip_blob: &[u8]) -> u32 {
        if self.next_emissive_layer >= self.emissive_max_layers
            || mip_blob.len() < prepared_mip_chain_byte_len(self.emissive_size)
        {
            return 0;
        }
        let layer = self.next_emissive_layer;
        self.next_emissive_layer += 1;
        upload_prepared_mips(gpu, &self.emissive_texture, layer, self.emissive_size, mip_blob);
        layer
    }

    /// Upload a linear-light RGBA32F equirectangular HDRI and generate a spherically convolved
    /// roughness & SH9 irradiance mip chain (`Rgba16Float`, 2048x1024, 11 mips).
    #[cfg(feature = "env-ibl")]
    pub fn upload_environment_hdr_rgba32f(
        &mut self,
        gpu: &GpuDevice,
        w: u32,
        h: u32,
        rgba32f: &[f32],
    ) {
        if let Some(blob) = prepare_environment_hdr_f16(w, h, rgba32f) {
            self.upload_environment_hdr_f16(gpu, &blob);
        }
    }

    /// Upload a pre-convolved `Rgba16Float` 11-mip HDRI pyramid produced by `prepare_environment_hdr_f16`.
    pub fn upload_environment_hdr_f16(&mut self, gpu: &GpuDevice, f16_mip_blob: &[u8]) {
        if f16_mip_blob.len() < prepared_env_hdr_byte_len() {
            return;
        }
        if self.environment_is_deferred() {
            (self.env_hdr_texture, self.env_hdr_view) = create_environment_texture(gpu, true);
        }
        upload_hdr_pyramid(gpu, &self.env_hdr_texture, f16_mip_blob);
        self.has_custom_environment_hdr = true;
    }

    /// Warm the same CPU mip chain used by a new renderer while native graphics initializes.
    pub fn prewarm_studio_environment() {
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        let _ = std::thread::Builder::new().name("studio-environment".into()).spawn(Self::studio_environment);
    }

    fn studio_environment() -> std::borrow::Cow<'static, [u8]> {
        #[cfg(not(feature = "env-ibl"))]
        {
            return std::borrow::Cow::Owned(Vec::new());
        }
        #[cfg(feature = "env-ibl")]
        {
        let build = || {
            const DEF_W: u32 = 256;
            const DEF_H: u32 = 128;
            let mut pixels = vec![0.0f32; (DEF_W * DEF_H * 4) as usize];
            let sun_dir = me_base::Vec3::new(0.45, 0.55, 0.70).normalize();
            let fill_dir = me_base::Vec3::new(-0.75, 0.30, -0.58).normalize();
            for y in 0..DEF_H {
                let v = (y as f32 + 0.5) / DEF_H as f32;
                let theta = v * std::f32::consts::PI;
                let (sin_t, cos_t) = theta.sin_cos();
                for x in 0..DEF_W {
                    let u = (x as f32 + 0.5) / DEF_W as f32;
                    let phi = (u - 0.5) * std::f32::consts::TAU;
                    let (sin_p, cos_p) = phi.sin_cos();
                    let dir = me_base::Vec3::new(sin_t * cos_p, cos_t, sin_t * sin_p);
                    let up = dir.y;
                    let mut col = if up >= 0.0 {
                        me_base::Vec3::new(0.84, 0.92, 0.98)
                            .lerp(me_base::Vec3::new(0.24, 0.50, 0.92), up.powf(0.55))
                    } else {
                        me_base::Vec3::new(0.34, 0.37, 0.33)
                            .lerp(me_base::Vec3::new(0.18, 0.20, 0.19), (-up).powf(0.5))
                    };
                    let sun_dot = dir.dot(sun_dir).max(0.0);
                    col += me_base::Vec3::new(1.0, 0.94, 0.82) * (sun_dot.powf(160.0) * 18.0 + sun_dot.powf(16.0) * 1.1);
                    let fill_dot = dir.dot(fill_dir).max(0.0);
                    col += me_base::Vec3::new(0.75, 0.86, 1.0) * fill_dot.powf(8.0) * 0.45;
                    let i = ((y * DEF_W + x) * 4) as usize;
                    pixels[i] = col.x;
                    pixels[i + 1] = col.y;
                    pixels[i + 2] = col.z;
                    pixels[i + 3] = 1.0;
                }
            }
            prepare_environment_hdr_f16(DEF_W, DEF_H, &pixels).expect("valid default studio HDR")
        };
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        {
            static CACHED: OnceLock<Vec<u8>> = OnceLock::new();
            std::borrow::Cow::Borrowed(CACHED.get_or_init(build))
        }
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        { std::borrow::Cow::Owned(build()) }
        }
    }

    pub(crate) fn ensure_environment(&mut self, gpu: &GpuDevice) {
        if self.environment_is_deferred() { self.upload_default_studio_environment(gpu); }
    }

    pub(crate) fn environment_is_deferred(&self) -> bool { self.env_hdr_texture.width() == 1 }

    pub fn upload_default_studio_environment(&mut self, gpu: &GpuDevice) {
        let blob = Self::studio_environment();
        if !blob.is_empty() {
            self.upload_environment_hdr_f16(gpu, &blob);
        }
        self.has_custom_environment_hdr = false;
    }

    pub fn albedo_count(&self) -> u32 {
        self.next_albedo_layer
    }

    pub fn normal_count(&self) -> u32 {
        self.next_normal_layer
    }

    pub fn orm_count(&self) -> u32 {
        self.next_orm_layer
    }

    pub fn emissive_count(&self) -> u32 {
        self.next_emissive_layer
    }
}

pub(crate) fn upload_hdr_pyramid(gpu: &GpuDevice, texture: &wgpu::Texture, blob: &[u8]) {
    let mut offset = 0;
    for mip in 0..texture.mip_level_count() {
        let (width, height) = ((texture.width() >> mip).max(1), (texture.height() >> mip).max(1));
        let end = offset + (width * height * 8) as usize;
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &blob[offset..end],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 8), rows_per_image: Some(height) },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        offset = end;
    }
}

fn create_environment_texture(gpu: &GpuDevice, full: bool) -> (wgpu::Texture, wgpu::TextureView) {
    let (width, height, mip_level_count) = if full { (ENV_HDR_WIDTH, ENV_HDR_HEIGHT, ENV_HDR_MIPS) } else { (1, 1, 1) };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("me-render-env-hdr-equirect"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn create_array_tex(
    gpu: &GpuDevice,
    label: &str,
    size: u32,
    layers: u32,
    format: wgpu::TextureFormat,
    fallback: [u8; 4],
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: layers,
        },
        mip_level_count: size.ilog2() + 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    upload_solid_layer_with_mips(gpu, &tex, 0, size, fallback);
    (tex, view)
}

fn upload_prepared_mips(
    gpu: &GpuDevice,
    texture: &wgpu::Texture,
    layer: u32,
    base_size: u32,
    mip_blob: &[u8],
) {
    let mip_count = base_size.ilog2() + 1;
    let mut cur_size = base_size;
    let mut off = 0usize;
    for mip in 0..mip_count {
        let len = (cur_size * cur_size * 4) as usize;
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: mip,
                origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                aspect: wgpu::TextureAspect::All,
            },
            &mip_blob[off..off + len],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(cur_size * 4),
                rows_per_image: Some(cur_size),
            },
            wgpu::Extent3d {
                width: cur_size,
                height: cur_size,
                depth_or_array_layers: 1,
            },
        );
        off += len;
        if cur_size <= 1 {
            break;
        }
        cur_size = (cur_size / 2).max(1);
    }
}

fn upload_solid_layer_with_mips(gpu: &GpuDevice, texture: &wgpu::Texture, layer: u32, base_size: u32, pixel: [u8; 4]) {
    let pixels = pixel.repeat((base_size * base_size) as usize);
    let mip_count = base_size.ilog2() + 1;
    let mut cur_size = base_size;
    for mip in 0..mip_count {
        let len = (cur_size * cur_size * 4) as usize;
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture, mip_level: mip, origin: wgpu::Origin3d { x: 0, y: 0, z: layer }, aspect: wgpu::TextureAspect::All,
            },
            &pixels[..len],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cur_size * 4), rows_per_image: Some(cur_size) },
            wgpu::Extent3d { width: cur_size, height: cur_size, depth_or_array_layers: 1 },
        );
        if cur_size <= 1 { break; }
        cur_size = (cur_size / 2).max(1);
    }
}
