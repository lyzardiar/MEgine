//! GPU 2D-Array PBR material texture bank (`albedo` sRGB, `normal` linear, `orm` linear
//! Occlusion/Roughness/Metallic, `emissive` sRGB) + GGX-convolved mipmapped `Rgba16Float`
//! equirectangular HDRI environment map for `me-render`.
//!
//! Supports per-scene adaptive array allocation (`configure_for_scene`) so medium scenes like
//! UE4 Sun Temple run all 48 Albedo/Normal/ORM maps at native 1024x1024 while massive 254-material
//! scenes like Bistro run 1024x1024 Albedo + 512x512 Normal/ORM cleanly within VRAM budgets.

use me_gpu::{wgpu, GpuDevice};
use std::{collections::HashMap, sync::{OnceLock, atomic::{AtomicU64, Ordering}}};

pub const ENV_HDR_WIDTH: u32 = 2048;
pub const ENV_HDR_HEIGHT: u32 = 1024;
pub const ENV_HDR_MIPS: u32 = 11; // mip 0 = sharp 2K skybox, mip 1..9 = GGX specular, mip 10 = diffuse irradiance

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
    project_generation: u64,
    // Base, Normal, ORM, and Emissive can read the same bytes, but require different storage and mips.
    project_layers: [HashMap<[u8; 32], u32>; 4],
}

impl MaterialTextureBank {
    pub fn new(gpu: &GpuDevice) -> Self {
        let device_max = gpu.device.limits().max_texture_array_layers;
        let (albedo_size, normal_size, orm_size, emissive_size, max_l, em_l) = if gpu.caps.is_software {
            (256u32, 256u32, 256u32, 128u32, device_max.clamp(16, 64), device_max.clamp(8, 32))
        } else {
            (512u32, 512u32, 512u32, 256u32, device_max.clamp(32, 64), device_max.clamp(16, 32))
        };

        let (albedo_texture, albedo_view) = create_array_tex(gpu, "me-render-albedo-array", albedo_size, max_l, wgpu::TextureFormat::Rgba8UnormSrgb);
        let (normal_texture, normal_view) = create_array_tex(gpu, "me-render-normal-array", normal_size, max_l, wgpu::TextureFormat::Rgba8Unorm);
        let (orm_texture, orm_view) = create_array_tex(gpu, "me-render-orm-array", orm_size, max_l, wgpu::TextureFormat::Rgba8Unorm);
        let (emissive_texture, emissive_view) = create_array_tex(gpu, "me-render-emissive-array", emissive_size, em_l, wgpu::TextureFormat::Rgba8UnormSrgb);

        let env_hdr_texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-render-env-hdr-equirect"),
            size: wgpu::Extent3d {
                width: ENV_HDR_WIDTH,
                height: ENV_HDR_HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: ENV_HDR_MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let env_hdr_view = env_hdr_texture.create_view(&wgpu::TextureViewDescriptor::default());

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
            albedo_max_layers: max_l,
            normal_max_layers: max_l,
            orm_max_layers: max_l,
            emissive_max_layers: em_l,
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
            sampler,
            env_sampler,
            next_albedo_layer: 1,
            albedo_max_alpha: vec![255],
            albedo_pick_alpha: vec![None],
            next_normal_layer: 1,
            next_orm_layer: 1,
            next_emissive_layer: 1,
            project_generation: next_project_texture_generation(),
            project_layers: Default::default(),
        };
        bank.init_layer_zero_fallbacks(gpu);
        bank.upload_default_studio_environment(gpu);
        bank
    }

    fn init_layer_zero_fallbacks(&self, gpu: &GpuDevice) {
        upload_solid_layer_with_mips(gpu, &self.albedo_texture, 0, self.albedo_size, [255, 255, 255, 255]);
        upload_solid_layer_with_mips(gpu, &self.orm_texture, 0, self.orm_size, [255, 255, 255, 255]);
        upload_solid_layer_with_mips(gpu, &self.emissive_texture, 0, self.emissive_size, [255, 255, 255, 255]);
        upload_solid_layer_with_mips(gpu, &self.normal_texture, 0, self.normal_size, [128, 128, 255, 255]);
    }

    pub fn target_sizes_for_scene_with_cap(
        gpu: &GpuDevice,
        need_albedo: u32,
        need_normal: u32,
        need_orm: u32,
        need_emissive: u32,
        max_cap: u32,
    ) -> (u32, u32, u32, u32) {
        let cap = max_cap.clamp(1, 2048);
        let device_max = gpu.device.limits().max_texture_array_layers;
        let a_layers = (need_albedo + 4).clamp(16, device_max.min(320));
        let n_layers = (need_normal + 4).clamp(16, device_max.min(320));
        let o_layers = (need_orm + 4).clamp(16, device_max.min(320));
        let e_layers = (need_emissive + 4).clamp(8, device_max.min(128));
        if gpu.caps.is_software {
            (256.min(cap), 256.min(cap), 256.min(cap), 128.min(cap))
        } else {
            let a_sz = if a_layers <= 40 { 2048 } else if a_layers <= 260 { 1024 } else { 512 };
            let n_sz = if n_layers <= 40 { 2048 } else if n_layers <= 180 { 1024 } else { 512 };
            let o_sz = if o_layers <= 40 { 2048 } else if o_layers <= 180 { 1024 } else { 512 };
            let e_sz = if e_layers <= 24 { 1024 } else if e_layers <= 64 { 512 } else { 256 };
            (a_sz.min(cap), n_sz.min(cap), o_sz.min(cap), e_sz.min(cap))
        }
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
        let a_layers = (need_albedo + 4).clamp(16, device_max.min(320));
        let n_layers = (need_normal + 4).clamp(16, device_max.min(320));
        let o_layers = (need_orm + 4).clamp(16, device_max.min(320));
        let e_layers = (need_emissive + 4).clamp(8, device_max.min(128));
        if a_size != self.albedo_size || a_layers > self.albedo_max_layers {
            let (tex, view) = create_array_tex(gpu, "me-render-albedo-array", a_size, a_layers, wgpu::TextureFormat::Rgba8UnormSrgb);
            self.albedo_texture = tex;
            self.albedo_view = view;
            self.albedo_size = a_size;
            self.albedo_max_layers = a_layers;
        }
        if n_size != self.normal_size || n_layers > self.normal_max_layers {
            let (tex, view) = create_array_tex(gpu, "me-render-normal-array", n_size, n_layers, wgpu::TextureFormat::Rgba8Unorm);
            self.normal_texture = tex;
            self.normal_view = view;
            self.normal_size = n_size;
            self.normal_max_layers = n_layers;
        }
        if o_size != self.orm_size || o_layers > self.orm_max_layers {
            let (tex, view) = create_array_tex(gpu, "me-render-orm-array", o_size, o_layers, wgpu::TextureFormat::Rgba8Unorm);
            self.orm_texture = tex;
            self.orm_view = view;
            self.orm_size = o_size;
            self.orm_max_layers = o_layers;
        }
        if e_size != self.emissive_size || e_layers > self.emissive_max_layers {
            let (tex, view) = create_array_tex(gpu, "me-render-emissive-array", e_size, e_layers, wgpu::TextureFormat::Rgba8UnormSrgb);
            self.emissive_texture = tex;
            self.emissive_view = view;
            self.emissive_size = e_size;
            self.emissive_max_layers = e_layers;
        }
        self.reset_custom_layers();
        self.init_layer_zero_fallbacks(gpu);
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

    /// Upload a linear-light RGBA32F equirectangular HDRI and generate a smooth, GGX-convolved
    /// roughness & irradiance mip chain (`Rgba16Float`, 512x256, 9 mips).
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

    /// Upload a pre-convolved `Rgba16Float` 9-mip HDRI pyramid produced by `prepare_environment_hdr_f16`.
    pub fn upload_environment_hdr_f16(&mut self, gpu: &GpuDevice, f16_mip_blob: &[u8]) {
        if f16_mip_blob.len() < prepared_env_hdr_byte_len() {
            return;
        }
        let mut lw = ENV_HDR_WIDTH;
        let mut lh = ENV_HDR_HEIGHT;
        let mut off = 0usize;
        for mip in 0..ENV_HDR_MIPS {
            let len = (lw * lh * 8) as usize;
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.env_hdr_texture,
                    mip_level: mip,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &f16_mip_blob[off..off + len],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(lw * 8),
                    rows_per_image: Some(lh),
                },
                wgpu::Extent3d {
                    width: lw,
                    height: lh,
                    depth_or_array_layers: 1,
                },
            );
            off += len;
            lw = (lw / 2).max(1);
            lh = (lh / 2).max(1);
        }
    }

    pub fn upload_default_studio_environment(&mut self, gpu: &GpuDevice) {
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
                        me_base::Vec3::new(0.95, 0.88, 0.78).lerp(me_base::Vec3::new(0.24, 0.46, 0.86), up.powf(0.55)) * 1.3
                    } else {
                        me_base::Vec3::new(0.56, 0.48, 0.40).lerp(me_base::Vec3::new(0.18, 0.15, 0.12), (-up).powf(0.5))
                    };
                    let sun_dot = dir.dot(sun_dir).max(0.0);
                    col += me_base::Vec3::new(1.0, 0.92, 0.78) * (sun_dot.powf(120.0) * 14.0 + sun_dot.powf(12.0) * 1.3);
                    let fill_dot = dir.dot(fill_dir).max(0.0);
                    col += me_base::Vec3::new(0.65, 0.78, 1.0) * fill_dot.powf(8.0) * 0.8;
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
        let blob = {
            static CACHED: OnceLock<Vec<u8>> = OnceLock::new();
            CACHED.get_or_init(build)
        };
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        let blob = build();
        self.upload_environment_hdr_f16(gpu, &blob);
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

fn create_array_tex(
    gpu: &GpuDevice,
    label: &str,
    size: u32,
    layers: u32,
    format: wgpu::TextureFormat,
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
    (tex, view)
}

fn srgb_to_linear_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0.0f32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let v = i as f32 / 255.0;
            *slot = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        }
        t
    })
}

fn linear_to_srgb_lut() -> &'static [u8; 4097] {
    static LUT: OnceLock<[u8; 4097]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0u8; 4097];
        for (i, slot) in t.iter_mut().enumerate() {
            let v = i as f32 / 4096.0;
            let e = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
            *slot = (e.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        t
    })
}

fn renormalize_normals(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let nx = px[0] as f32 * (2.0 / 255.0) - 1.0;
        let ny = px[1] as f32 * (2.0 / 255.0) - 1.0;
        let nz = (px[2] as f32 * (2.0 / 255.0) - 1.0).max(0.05);
        let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-5);
        px[0] = ((nx * inv * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
        px[1] = ((ny * inv * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
        px[2] = ((nz * inv * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
        px[3] = 255;
    }
}

/// Total byte length of a flat RGBA8 full mipmap chain starting at square `base_size`.
pub fn prepared_mip_chain_byte_len(base_size: u32) -> usize {
    let mut s = base_size;
    let mut total = 0usize;
    loop {
        total += (s * s * 4) as usize;
        if s <= 1 {
            break;
        }
        s = (s / 2).max(1);
    }
    total
}

/// CPU-parallel-safe helper: resizes an RGBA8 image to `target_size`, optionally renormalizes
/// normal vectors, and generates the entire mip chain into one contiguous byte buffer.
pub fn prepare_texture_mips_rgba(
    w: u32,
    h: u32,
    rgba: &[u8],
    target_size: u32,
    srgb: bool,
    is_normal: bool,
) -> Vec<u8> {
    let mut cur = resample_rgba_bilinear(w, h, rgba, target_size);
    if is_normal {
        renormalize_normals(&mut cur);
    }
    let mut out = Vec::with_capacity(prepared_mip_chain_byte_len(target_size));
    let s2l = if srgb { Some(srgb_to_linear_lut()) } else { None };
    let l2s = if srgb { Some(linear_to_srgb_lut()) } else { None };
    let mut cur_size = target_size;
    loop {
        out.extend_from_slice(&cur);
        if cur_size <= 1 {
            break;
        }
        let next_size = (cur_size / 2).max(1);
        cur = downsample_rgba_2x2(&cur, cur_size as usize, next_size as usize, s2l, l2s);
        if is_normal {
            renormalize_normals(&mut cur);
        }
        cur_size = next_size;
    }
    out
}

/// Total byte length of a pre-convolved `Rgba16Float` 9-mip equirectangular HDRI pyramid.
pub fn prepared_env_hdr_byte_len() -> usize {
    let mut lw = ENV_HDR_WIDTH;
    let mut lh = ENV_HDR_HEIGHT;
    let mut total = 0usize;
    for _ in 0..ENV_HDR_MIPS {
        total += (lw * lh * 8) as usize;
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    total
}

/// CPU-parallel-safe helper: resamples and GGX-convolves an equirectangular RGBA32F HDRI into a
/// contiguous 9-mip `Rgba16Float` pyramid ready for instant GPU upload or disk caching.
pub fn prepare_environment_hdr_f16(w: u32, h: u32, rgba32f: &[f32]) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || rgba32f.len() < (w * h * 4) as usize {
        return None;
    }
    let mut out = Vec::with_capacity(prepared_env_hdr_byte_len());
    let mut level = resample_hdr_equirect(w, h, rgba32f, ENV_HDR_WIDTH, ENV_HDR_HEIGHT);
    let mut lw = ENV_HDR_WIDTH;
    let mut lh = ENV_HDR_HEIGHT;
    for mip in 0..ENV_HDR_MIPS {
        let upload_buf: std::borrow::Cow<'_, [f32]> = if mip <= 1 {
            std::borrow::Cow::Borrowed(&level)
        } else {
            let passes = match mip { 2 => 2, 3 => 4, 4 => 7, 5 => 10, _ => 13 };
            std::borrow::Cow::Owned(blur_hdr_equirect(&level, lw, lh, passes))
        };
        pack_rgba32f_to_f16_into(&upload_buf, &mut out);
        if mip + 1 < ENV_HDR_MIPS {
            let (nw, nh) = ((lw / 2).max(1), (lh / 2).max(1));
            let next = downsample_hdr_2x2(&upload_buf, lw, lh, nw, nh);
            drop(upload_buf);
            level = next;
            lw = nw;
            lh = nh;
        }
    }
    Some(out)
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
    let pixels: Vec<u8> = pixel.into_iter().cycle().take((base_size * base_size * 4) as usize).collect();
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

fn downsample_rgba_2x2(
    src: &[u8],
    sw: usize,
    nw: usize,
    s2l: Option<&[f32; 256]>,
    l2s: Option<&[u8; 4097]>,
) -> Vec<u8> {
    let mut out = vec![0u8; nw * nw * 4];
    let row_stride = sw * 4;
    if let (Some(s2l), Some(l2s)) = (s2l, l2s) {
        for y in 0..nw {
            let r0 = &src[(y * 2) * row_stride..(y * 2 + 1) * row_stride];
            let r1 = &src[(y * 2 + 1) * row_stride..(y * 2 + 2) * row_stride];
            let dst = &mut out[y * nw * 4..(y + 1) * nw * 4];
            for x in 0..nw {
                let sx = x * 8;
                let dx = x * 4;
                let r = (s2l[r0[sx] as usize] + s2l[r0[sx + 4] as usize] + s2l[r1[sx] as usize] + s2l[r1[sx + 4] as usize]) * 0.25;
                let g = (s2l[r0[sx + 1] as usize] + s2l[r0[sx + 5] as usize] + s2l[r1[sx + 1] as usize] + s2l[r1[sx + 5] as usize]) * 0.25;
                let b = (s2l[r0[sx + 2] as usize] + s2l[r0[sx + 6] as usize] + s2l[r1[sx + 2] as usize] + s2l[r1[sx + 6] as usize]) * 0.25;
                let a = (r0[sx + 3] as u32 + r0[sx + 7] as u32 + r1[sx + 3] as u32 + r1[sx + 7] as u32 + 2) >> 2;
                dst[dx] = l2s[(r * 4096.0 + 0.5).clamp(0.0, 4096.0) as usize];
                dst[dx + 1] = l2s[(g * 4096.0 + 0.5).clamp(0.0, 4096.0) as usize];
                dst[dx + 2] = l2s[(b * 4096.0 + 0.5).clamp(0.0, 4096.0) as usize];
                dst[dx + 3] = a as u8;
            }
        }
    } else {
        for y in 0..nw {
            let r0 = &src[(y * 2) * row_stride..(y * 2 + 1) * row_stride];
            let r1 = &src[(y * 2 + 1) * row_stride..(y * 2 + 2) * row_stride];
            let dst = &mut out[y * nw * 4..(y + 1) * nw * 4];
            for x in 0..nw {
                let sx = x * 8;
                let dx = x * 4;
                dst[dx] = ((r0[sx] as u32 + r0[sx + 4] as u32 + r1[sx] as u32 + r1[sx + 4] as u32 + 2) >> 2) as u8;
                dst[dx + 1] = ((r0[sx + 1] as u32 + r0[sx + 5] as u32 + r1[sx + 1] as u32 + r1[sx + 5] as u32 + 2) >> 2) as u8;
                dst[dx + 2] = ((r0[sx + 2] as u32 + r0[sx + 6] as u32 + r1[sx + 2] as u32 + r1[sx + 6] as u32 + 2) >> 2) as u8;
                dst[dx + 3] = ((r0[sx + 3] as u32 + r0[sx + 7] as u32 + r1[sx + 3] as u32 + r1[sx + 7] as u32 + 2) >> 2) as u8;
            }
        }
    }
    out
}

fn resample_rgba_bilinear(sw: u32, sh: u32, src: &[u8], dst: u32) -> Vec<u8> {
    let expected = (sw * sh * 4) as usize;
    if sw == dst && sh == dst && src.len() >= expected {
        return src[..expected].to_vec();
    }
    let mut out = vec![255u8; (dst * dst * 4) as usize];
    if src.len() < expected || sw == 0 || sh == 0 {
        return out;
    }
    if dst != 0 && sw >= dst * 2 && sh >= dst * 2 && sw.is_multiple_of(dst) && sh.is_multiple_of(dst) {
        let bx = (sw / dst) as usize;
        let by = (sh / dst) as usize;
        // A large source can have valid RGBA8 dimensions while a box-filter sum exceeds u32.
        let count = (bx * by) as u64;
        let half = count / 2;
        let swu = sw as usize;
        let dstu = dst as usize;
        for y in 0..dstu {
            for x in 0..dstu {
                let mut acc = [0u64; 4];
                for oy in 0..by {
                    let row = (y * by + oy) * swu;
                    for ox in 0..bx {
                        let si = (row + x * bx + ox) * 4;
                        acc[0] += u64::from(src[si]);
                        acc[1] += u64::from(src[si + 1]);
                        acc[2] += u64::from(src[si + 2]);
                        acc[3] += u64::from(src[si + 3]);
                    }
                }
                let di = (y * dstu + x) * 4;
                out[di] = ((acc[0] + half) / count) as u8;
                out[di + 1] = ((acc[1] + half) / count) as u8;
                out[di + 2] = ((acc[2] + half) / count) as u8;
                out[di + 3] = ((acc[3] + half) / count) as u8;
            }
        }
        return out;
    }
    let scale_x = sw as f32 / dst as f32;
    let scale_y = sh as f32 / dst as f32;
    let swi = (sw - 1) as f32;
    let shi = (sh - 1) as f32;
    for y in 0..dst {
        let fy = ((y as f32 + 0.5) * scale_y - 0.5).clamp(0.0, shi);
        let y0 = fy.floor() as u32;
        let y1 = (y0 + 1).min(sh - 1);
        let ty = fy - y0 as f32;
        for x in 0..dst {
            let fx = ((x as f32 + 0.5) * scale_x - 0.5).clamp(0.0, swi);
            let x0 = fx.floor() as u32;
            let x1 = (x0 + 1).min(sw - 1);
            let tx = fx - x0 as f32;
            let i00 = ((y0 * sw + x0) * 4) as usize;
            let i10 = ((y0 * sw + x1) * 4) as usize;
            let i01 = ((y1 * sw + x0) * 4) as usize;
            let i11 = ((y1 * sw + x1) * 4) as usize;
            let di = ((y * dst + x) * 4) as usize;
            let w00 = (1.0 - tx) * (1.0 - ty);
            let w10 = tx * (1.0 - ty);
            let w01 = (1.0 - tx) * ty;
            let w11 = tx * ty;
            for c in 0..4 {
                let v = src[i00 + c] as f32 * w00
                    + src[i10 + c] as f32 * w10
                    + src[i01 + c] as f32 * w01
                    + src[i11 + c] as f32 * w11;
                out[di + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

fn resample_hdr_equirect(sw: u32, sh: u32, src: &[f32], dw: u32, dh: u32) -> Vec<f32> {
    let mut out = vec![0.0f32; (dw * dh * 4) as usize];
    for y in 0..dh {
        let v = (y as f32 + 0.5) / dh as f32;
        let fy = (v * sh as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
        let y0 = fy.floor() as u32;
        let y1 = (y0 + 1).min(sh - 1);
        let ty = fy - y0 as f32;
        for x in 0..dw {
            let u = (x as f32 + 0.5) / dw as f32;
            let fx = (u * sw as f32 - 0.5).rem_euclid(sw as f32);
            let x0 = fx.floor() as u32 % sw;
            let x1 = (x0 + 1) % sw;
            let tx = fx - fx.floor();
            let i00 = ((y0 * sw + x0) * 4) as usize;
            let i10 = ((y0 * sw + x1) * 4) as usize;
            let i01 = ((y1 * sw + x0) * 4) as usize;
            let i11 = ((y1 * sw + x1) * 4) as usize;
            let di = ((y * dw + x) * 4) as usize;
            let w00 = (1.0 - tx) * (1.0 - ty);
            let w10 = tx * (1.0 - ty);
            let w01 = (1.0 - tx) * ty;
            let w11 = tx * ty;
            for c in 0..3 {
                let val = src[i00 + c] * w00 + src[i10 + c] * w10 + src[i01 + c] * w01 + src[i11 + c] * w11;
                out[di + c] = if val.is_finite() { val.clamp(0.0, 32.0) } else { 0.0 };
            }
            out[di + 3] = 1.0;
        }
    }
    out
}

/// Separable 5-tap Gaussian convolution on an equirectangular HDRI (seamless wrap in U, clamp in V).
fn blur_hdr_equirect(src: &[f32], w: u32, h: u32, passes: usize) -> Vec<f32> {
    let wu = w as usize;
    let hu = h as usize;
    let mut cur = src.to_vec();
    let mut tmp = vec![0.0f32; cur.len()];
    let weights = [0.0625f32, 0.25, 0.375, 0.25, 0.0625];
    for _ in 0..passes {
        // Horizontal wrap pass
        for y in 0..hu {
            let row = y * wu;
            for x in 0..wu {
                let mut acc = [0.0f32; 3];
                for (k, &wt) in weights.iter().enumerate() {
                    let dx = k as isize - 2;
                    let sx = ((x as isize + dx).rem_euclid(wu as isize)) as usize;
                    let si = (row + sx) * 4;
                    acc[0] += cur[si] * wt;
                    acc[1] += cur[si + 1] * wt;
                    acc[2] += cur[si + 2] * wt;
                }
                let di = (row + x) * 4;
                tmp[di] = acc[0];
                tmp[di + 1] = acc[1];
                tmp[di + 2] = acc[2];
                tmp[di + 3] = 1.0;
            }
        }
        // Vertical clamp pass
        for y in 0..hu {
            for x in 0..wu {
                let mut acc = [0.0f32; 3];
                for (k, &wt) in weights.iter().enumerate() {
                    let dy = k as isize - 2;
                    let sy = (y as isize + dy).clamp(0, hu as isize - 1) as usize;
                    let si = (sy * wu + x) * 4;
                    acc[0] += tmp[si] * wt;
                    acc[1] += tmp[si + 1] * wt;
                    acc[2] += tmp[si + 2] * wt;
                }
                let di = (y * wu + x) * 4;
                cur[di] = acc[0];
                cur[di + 1] = acc[1];
                cur[di + 2] = acc[2];
                cur[di + 3] = 1.0;
            }
        }
    }
    cur
}

fn downsample_hdr_2x2(src: &[f32], sw: u32, sh: u32, nw: u32, nh: u32) -> Vec<f32> {
    let mut out = vec![0.0f32; (nw * nh * 4) as usize];
    for y in 0..nh {
        let sy0 = (y * 2).min(sh - 1);
        let sy1 = (y * 2 + 1).min(sh - 1);
        for x in 0..nw {
            let sx0 = (x * 2) % sw;
            let sx1 = (x * 2 + 1) % sw;
            let i00 = ((sy0 * sw + sx0) * 4) as usize;
            let i10 = ((sy0 * sw + sx1) * 4) as usize;
            let i01 = ((sy1 * sw + sx0) * 4) as usize;
            let i11 = ((sy1 * sw + sx1) * 4) as usize;
            let di = ((y * nw + x) * 4) as usize;
            for c in 0..3 {
                out[di + c] = (src[i00 + c] + src[i10 + c] + src[i01 + c] + src[i11 + c]) * 0.25;
            }
            out[di + 3] = 1.0;
        }
    }
    out
}

fn f32_to_f16_bits(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let frac = bits & 0x7fffff;
    if exp == 255 {
        return sign | 0x7c00 | if frac != 0 { 0x0200 } else { 0 };
    }
    let new_exp = exp - 127 + 15;
    if new_exp >= 31 {
        return sign | 0x7c00;
    }
    if new_exp <= 0 {
        if new_exp < -10 {
            return sign;
        }
        let mant = (frac | 0x800000) >> (1 - new_exp + 13);
        return sign | (mant as u16);
    }
    sign | ((new_exp as u16) << 10) | ((frac >> 13) as u16)
}

fn pack_rgba32f_to_f16_into(rgba32f: &[f32], out: &mut Vec<u8>) {
    out.reserve(rgba32f.len() * 2);
    for &v in rgba32f {
        out.extend_from_slice(&f32_to_f16_bits(v).to_le_bytes());
    }
}
