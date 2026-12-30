//! Forward+ PBR (Opaque + Alpha-Cutout + Transparent Glass) + 2048 Soft PCF Shadow +
//! 8-Layer Local Shadow Array + Half-Res Depth SSAO + 5-Mip Dual-Kawase Bloom + AgX ToneMap
//! executed strictly via `me_gpu::RenderGraph`.

use crate::extract::ExtractedScene;
use crate::frame_2d::{CanvasOverlay, Frame2d, FrameTarget};
use crate::pbr_resources::{SharedPipelines, LOCAL_SHADOW_FACES, MAX_CSM_CASCADES, MAX_LOCAL_SHADOWS};
#[cfg(all(feature = "anim", feature = "assets"))]
use crate::skinning_3d::SkinPaletteBuffer;
use crate::primitives::{builtin_meshes, extract_wireframe_indices, MeshMetadata};
use crate::textures::{MaterialTextureBank, MaterialTexturePlan};
use me_base::{CookedMesh, CookedVertex};
use me_gpu::{
    wgpu, GpuDevice, MegaBuffer, MeshAllocation, TransientTexturePool,
};
use std::sync::{Arc, Mutex, OnceLock};

pub mod frame_debug_3d;
#[cfg(all(feature = "anim", feature = "assets"))]
mod skinning;
#[cfg(feature = "assets")]
mod model_material;
#[cfg(feature = "assets")]
mod model_sections;
#[cfg(feature = "assets")]
pub use model_sections::PreviewModelSections;
#[cfg(feature = "assets")]
pub use model_material::MODEL_SOURCE_ALBEDO;
#[cfg(not(feature = "assets"))]
pub const MODEL_SOURCE_ALBEDO: u32 = (1 << 24) - 1;
#[cfg(test)]
mod project_texture_tests;
#[cfg(test)]
mod background_tests;
mod csm;
mod urp;
#[cfg(feature = "surface-shader")]
mod surface_preview;
mod dynamic_occlusion;
mod visibility;
pub(crate) mod shadow_cache;
#[cfg(test)]
mod point_shadow_fade_tests;
#[cfg(all(feature = "anim", feature = "assets"))]
mod pick_view;
#[cfg(all(feature = "anim", feature = "assets"))]
pub use pick_view::pick_scene_view;

mod capture;
pub use capture::CaptureStats;

pub(crate) struct BloomMipPyramid {
    base_size: (u32, u32),
    views: [wgpu::TextureView; 4],
}

const MAX_SHADOW_BG_CACHE: usize = MAX_CSM_CASCADES + MAX_LOCAL_SHADOWS * LOCAL_SHADOW_FACES;
const MAX_FORWARD_BG_CACHE: usize = 2;
const MAX_SSAO_BG_CACHE: usize = 2;
const MAX_POST_BG_CACHE: usize = 2;
const MAX_BLOOM_MIP_BG_CACHE: usize = 10;
const MAX_TONEMAP_BG_CACHE: usize = 2;

#[derive(Clone, Copy)]
pub(crate) enum PostTexCacheSlot {
    SsaoBlur,
    BloomMip,
    Resolve,
}

struct ShadowBgKey {
    vp_buf: wgpu::Buffer,
    objects_buf: wgpu::Buffer,
    albedo: wgpu::TextureView,
    material_sampler: wgpu::Sampler,
    skin_palette: wgpu::Buffer,
}

struct ForwardBgKey {
    globals_buf: wgpu::Buffer,
    objects_buf: wgpu::Buffer,
    lights_buf: wgpu::Buffer,
    shadow_view: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    albedo: wgpu::TextureView,
    normal: wgpu::TextureView,
    material_sampler: wgpu::Sampler,
    orm: wgpu::TextureView,
    emissive: wgpu::TextureView,
    env_hdr: wgpu::TextureView,
    reflection_probe: wgpu::TextureView,
    env_sampler: wgpu::Sampler,
    local_shadow_array_view: wgpu::TextureView,
    skin_palette: wgpu::Buffer,
}

struct SsaoBgKey {
    depth_view: wgpu::TextureView,
    ssao_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
}

struct PostTexBgKey {
    src_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
}

struct BloomPrefilterBgKey {
    src_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
    env_hdr_view: wgpu::TextureView,
    env_sampler: wgpu::Sampler,
}

struct TonemapBgKey {
    hdr_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
    env_hdr_view: wgpu::TextureView,
    env_sampler: wgpu::Sampler,
    bloom_view: wgpu::TextureView,
    ssao_view: wgpu::TextureView,
}

fn lru_hit<K>(entries: &mut Vec<(K, wgpu::BindGroup)>, matches: impl Fn(&K) -> bool) -> Option<wgpu::BindGroup> {
    let pos = entries.iter().position(|(key, _)| matches(key))?;
    if pos + 1 != entries.len() {
        let entry = entries.remove(pos);
        entries.push(entry);
    }
    Some(entries.last().unwrap().1.clone())
}

fn lru_store<K>(
    entries: &mut Vec<(K, wgpu::BindGroup)>,
    cap: usize,
    matches: impl Fn(&K) -> bool,
    key: K,
    bg: wgpu::BindGroup,
) -> wgpu::BindGroup {
    if let Some(hit) = lru_hit(entries, matches) {
        return hit;
    }
    if entries.len() >= cap {
        entries.remove(0);
    }
    entries.push((key, bg.clone()));
    bg
}

/// Steady-state LRU bind group cache keyed by exact resource identities.
#[derive(Default)]
pub(crate) struct PbrBindGroupCache {
    shadow: Vec<(ShadowBgKey, wgpu::BindGroup)>,
    forward: Vec<(ForwardBgKey, wgpu::BindGroup)>,
    ssao: Vec<(SsaoBgKey, wgpu::BindGroup)>,
    ssao_blur: Vec<(PostTexBgKey, wgpu::BindGroup)>,
    bloom_prefilter: Vec<(BloomPrefilterBgKey, wgpu::BindGroup)>,
    bloom_mip: Vec<(PostTexBgKey, wgpu::BindGroup)>,
    tonemap: Vec<(TonemapBgKey, wgpu::BindGroup)>,
    resolve: Vec<(PostTexBgKey, wgpu::BindGroup)>,
    depth_resolve: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
}

impl PbrBindGroupCache {
    fn clear(&mut self) {
        self.shadow.clear();
        self.forward.clear();
        self.ssao.clear();
        self.ssao_blur.clear();
        self.bloom_prefilter.clear();
        self.bloom_mip.clear();
        self.tonemap.clear();
        self.resolve.clear();
        self.depth_resolve.clear();
    }

    fn post_slot(&mut self, slot: PostTexCacheSlot) -> (&mut Vec<(PostTexBgKey, wgpu::BindGroup)>, usize) {
        match slot {
            PostTexCacheSlot::SsaoBlur => (&mut self.ssao_blur, MAX_POST_BG_CACHE),
            PostTexCacheSlot::BloomMip => (&mut self.bloom_mip, MAX_BLOOM_MIP_BG_CACHE),
            PostTexCacheSlot::Resolve => (&mut self.resolve, MAX_POST_BG_CACHE),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn shadow(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        vp_buf: &wgpu::Buffer,
        objects_buf: &wgpu::Buffer,
        albedo: &wgpu::TextureView,
        material_sampler: &wgpu::Sampler,
        skin_palette: &wgpu::Buffer,
        label: &str,
    ) -> wgpu::BindGroup {
        let matches = |k: &ShadowBgKey| {
            &k.vp_buf == vp_buf
                && &k.objects_buf == objects_buf
                && &k.albedo == albedo
                && &k.material_sampler == material_sampler
                && &k.skin_palette == skin_palette
        };
        if let Some(hit) = lru_hit(&mut cache.lock().unwrap().shadow, matches) {
            return hit;
        }
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: vp_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: objects_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(albedo) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(material_sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: skin_palette.as_entire_binding() },
            ],
        });
        let key = ShadowBgKey {
            vp_buf: vp_buf.clone(),
            objects_buf: objects_buf.clone(),
            albedo: albedo.clone(),
            material_sampler: material_sampler.clone(),
            skin_palette: skin_palette.clone(),
        };
        lru_store(&mut cache.lock().unwrap().shadow, MAX_SHADOW_BG_CACHE, matches, key, bg)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn forward(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        globals_buf: &wgpu::Buffer,
        objects_buf: &wgpu::Buffer,
        lights_buf: &wgpu::Buffer,
        shadow_view: &wgpu::TextureView,
        shadow_sampler: &wgpu::Sampler,
        albedo: &wgpu::TextureView,
        normal: &wgpu::TextureView,
        material_sampler: &wgpu::Sampler,
        orm: &wgpu::TextureView,
        emissive: &wgpu::TextureView,
        env_hdr: &wgpu::TextureView,
        reflection_probe: &wgpu::TextureView,
        env_sampler: &wgpu::Sampler,
        local_shadow_array_view: &wgpu::TextureView,
        skin_palette: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        let matches = |k: &ForwardBgKey| {
            &k.globals_buf == globals_buf
                && &k.objects_buf == objects_buf
                && &k.lights_buf == lights_buf
                && &k.shadow_view == shadow_view
                && &k.shadow_sampler == shadow_sampler
                && &k.albedo == albedo
                && &k.normal == normal
                && &k.material_sampler == material_sampler
                && &k.orm == orm
                && &k.emissive == emissive
                && &k.env_hdr == env_hdr
                && &k.reflection_probe == reflection_probe
                && &k.env_sampler == env_sampler
                && &k.local_shadow_array_view == local_shadow_array_view
                && &k.skin_palette == skin_palette
        };
        if let Some(hit) = lru_hit(&mut cache.lock().unwrap().forward, matches) {
            return hit;
        }
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-pbr-bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: objects_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: lights_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(shadow_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(shadow_sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(albedo) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(normal) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(material_sampler) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(orm) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(emissive) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(env_hdr) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(env_sampler) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(local_shadow_array_view) },
                wgpu::BindGroupEntry { binding: 13, resource: skin_palette.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::TextureView(reflection_probe) },
            ],
        });
        let key = ForwardBgKey {
            globals_buf: globals_buf.clone(),
            objects_buf: objects_buf.clone(),
            lights_buf: lights_buf.clone(),
            shadow_view: shadow_view.clone(),
            shadow_sampler: shadow_sampler.clone(),
            albedo: albedo.clone(),
            normal: normal.clone(),
            material_sampler: material_sampler.clone(),
            orm: orm.clone(),
            emissive: emissive.clone(),
            env_hdr: env_hdr.clone(),
            reflection_probe: reflection_probe.clone(),
            env_sampler: env_sampler.clone(),
            local_shadow_array_view: local_shadow_array_view.clone(),
            skin_palette: skin_palette.clone(),
        };
        lru_store(&mut cache.lock().unwrap().forward, MAX_FORWARD_BG_CACHE, matches, key, bg)
    }

    pub(crate) fn ssao(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        depth_view: &wgpu::TextureView,
        ssao_sampler: &wgpu::Sampler,
        globals_buf: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        let matches = |k: &SsaoBgKey| {
            &k.depth_view == depth_view && &k.ssao_sampler == ssao_sampler && &k.globals_buf == globals_buf
        };
        if let Some(hit) = lru_hit(&mut cache.lock().unwrap().ssao, matches) {
            return hit;
        }
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-ssao-bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(ssao_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: globals_buf.as_entire_binding() },
            ],
        });
        let key = SsaoBgKey {
            depth_view: depth_view.clone(),
            ssao_sampler: ssao_sampler.clone(),
            globals_buf: globals_buf.clone(),
        };
        lru_store(&mut cache.lock().unwrap().ssao, MAX_SSAO_BG_CACHE, matches, key, bg)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn post_tex(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        slot: PostTexCacheSlot,
        layout: &wgpu::BindGroupLayout,
        src_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
        globals_buf: &wgpu::Buffer,
        label: &str,
    ) -> wgpu::BindGroup {
        let matches = |k: &PostTexBgKey| {
            &k.src_view == src_view && &k.linear_sampler == linear_sampler && &k.globals_buf == globals_buf
        };
        if let Some(hit) = lru_hit(cache.lock().unwrap().post_slot(slot).0, matches) {
            return hit;
        }
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: globals_buf.as_entire_binding() },
            ],
        });
        let key = PostTexBgKey {
            src_view: src_view.clone(),
            linear_sampler: linear_sampler.clone(),
            globals_buf: globals_buf.clone(),
        };
        let mut guard = cache.lock().unwrap();
        let (entries, cap) = guard.post_slot(slot);
        lru_store(entries, cap, matches, key, bg)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn bloom_prefilter(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        src_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
        globals_buf: &wgpu::Buffer,
        env_hdr_view: &wgpu::TextureView,
        env_sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        let matches = |k: &BloomPrefilterBgKey| {
            &k.src_view == src_view
                && &k.linear_sampler == linear_sampler
                && &k.globals_buf == globals_buf
                && &k.env_hdr_view == env_hdr_view
                && &k.env_sampler == env_sampler
        };
        if let Some(hit) = lru_hit(&mut cache.lock().unwrap().bloom_prefilter, matches) {
            return hit;
        }
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bloom_prefilter"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(env_hdr_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(env_sampler) },
            ],
        });
        let key = BloomPrefilterBgKey {
            src_view: src_view.clone(),
            linear_sampler: linear_sampler.clone(),
            globals_buf: globals_buf.clone(),
            env_hdr_view: env_hdr_view.clone(),
            env_sampler: env_sampler.clone(),
        };
        lru_store(&mut cache.lock().unwrap().bloom_prefilter, MAX_POST_BG_CACHE, matches, key, bg)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tonemap(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        hdr_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
        globals_buf: &wgpu::Buffer,
        env_hdr_view: &wgpu::TextureView,
        env_sampler: &wgpu::Sampler,
        bloom_view: &wgpu::TextureView,
        ssao_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        let matches = |k: &TonemapBgKey| {
            &k.hdr_view == hdr_view
                && &k.linear_sampler == linear_sampler
                && &k.globals_buf == globals_buf
                && &k.env_hdr_view == env_hdr_view
                && &k.env_sampler == env_sampler
                && &k.bloom_view == bloom_view
                && &k.ssao_view == ssao_view
        };
        if let Some(hit) = lru_hit(&mut cache.lock().unwrap().tonemap, matches) {
            return hit;
        }
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-tm-bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(env_hdr_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(env_sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(bloom_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(ssao_view) },
            ],
        });
        let key = TonemapBgKey {
            hdr_view: hdr_view.clone(),
            linear_sampler: linear_sampler.clone(),
            globals_buf: globals_buf.clone(),
            env_hdr_view: env_hdr_view.clone(),
            env_sampler: env_sampler.clone(),
            bloom_view: bloom_view.clone(),
            ssao_view: ssao_view.clone(),
        };
        lru_store(&mut cache.lock().unwrap().tonemap, MAX_TONEMAP_BG_CACHE, matches, key, bg)
    }

    pub(crate) fn depth_resolve(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        depth_ms_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        let matches = |k: &wgpu::TextureView| k == depth_ms_view;
        if let Some(hit) = lru_hit(&mut cache.lock().unwrap().depth_resolve, matches) {
            return hit;
        }
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-depth-resolve-bg"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(depth_ms_view),
            }],
        });
        lru_store(&mut cache.lock().unwrap().depth_resolve, MAX_POST_BG_CACHE, matches, depth_ms_view.clone(), bg)
    }
}

/// Complete scene renderer executing Shadow -> HDR Forward+ PBR (Opaque + Glass) -> Depth SSAO
/// -> 5-Mip Dual-Kawase Bloom -> AgX ToneMap via `RenderGraph`.
pub struct SceneRenderer {
    pub(crate) reflection_probe: Option<crate::reflection_probe::ResidentReflectionProbe>,
    pub(crate) reflection_probe_scene: Option<std::path::PathBuf>,
    pub(crate) gpu: Arc<GpuDevice>,
    pub(crate) frame_debug_resources: Arc<()>,
    pub(crate) frame_2d: Frame2d,
    #[cfg(feature = "vfx")]
    particle_pipelines_3d: [Option<Arc<crate::particle_3d_frame::ParticlePipelines3D>>; 2],
    pipelines: Option<Arc<SharedPipelines>>,
    pipeline_format: wgpu::TextureFormat,
    #[cfg(feature = "surface-shader")]
    surface_preview: Option<surface_preview::SurfacePreview>,
    textures: MaterialTextureBank,
    pub(crate) environment_revision: u64,
    material_sampler_off: OnceLock<wgpu::Sampler>,
    material_sampler_8x: OnceLock<wgpu::Sampler>,
    material_layers: Arc<()>,
    mega_buffer: Arc<MegaBuffer>,
    builtin_mesh_count: usize,
    builtin_mega_cursors: (u64, u64),
    meshes: Vec<MeshAllocation>,
    wire_meshes: Vec<MeshAllocation>,
    mesh_meta: Vec<MeshMetadata>,
    mesh_index_fingerprints: Vec<[u8; 32]>,
    pick_meshes: Vec<crate::gizmo::PickMeshData>,
    #[cfg(feature = "assets")]
    model_materials: model_material::ModelTextures,
    #[cfg(all(feature = "anim", feature = "assets"))]
    skin_meshes: skinning::SkinMeshes,
    #[cfg(all(feature = "anim", feature = "assets"))]
    skin_palette: SkinPaletteBuffer,
    #[cfg(not(all(feature = "anim", feature = "assets")))]
    identity_skin_palette: wgpu::Buffer,
    scratch_gpu_objs: Vec<crate::pbr_resources::GpuDrawObject>,
    scratch_packets: Vec<crate::passes::DrawPacket>,
    geometry_indirect: OnceLock<Option<Arc<crate::passes::IndexedMeshIndirect>>>,
    pool: TransientTexturePool,
    shadow_masks: visibility::ShadowMaskCache,
    shadow_cache: shadow_cache::ShadowCaches,
    bind_group_cache: Arc<Mutex<PbrBindGroupCache>>,
    probe_bloom_allocations: u64,
    pub(crate) bloom_pyramid: Option<BloomMipPyramid>,
    idle_bloom_pyramid: Option<BloomMipPyramid>,
    reuse_viewport_attachments: bool,
    #[cfg(feature = "assets")]
    pub(crate) render_textures: crate::render_texture::RenderTexturePool,
}

impl SceneRenderer {
    /// Drop surface-size attachments while retaining pipelines and uploaded assets.
    pub fn release_frame_targets(&mut self) {
        self.pool.clear();
        self.shadow_cache.invalidate();
        self.bind_group_cache.lock().unwrap().clear();
        self.bloom_pyramid = None;
        self.idle_bloom_pyramid = None;
        self.frame_2d.release_frame_targets();
    }

    /// Cache temporary attachments for differently sized Editor viewports submitted in sequence.
    pub fn enable_viewport_attachment_reuse(&mut self) {
        if self.gpu.caps.is_software { return; }
        self.pool.set_idle_byte_budget(32 << 20);
        self.reuse_viewport_attachments = true;
    }

    pub fn new(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat) -> Self {
        Self::with_initial_material_plan(gpu, output_format, None)
    }

    pub fn with_initial_material_plan(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat, plan: Option<MaterialTexturePlan>) -> Self {
        // Android 2D scenes can run on GLES adapters with limited 3D pipeline capabilities.
        Self::with_startup(gpu, output_format, |gpu| MaterialTextureBank::with_initial_plan(gpu, plan), !cfg!(target_os = "android"))
    }

    /// Delay the studio HDR until the first URP draw. Project loading can install its own
    /// environment before that draw without uploading a second 11-level pyramid.
    pub fn with_project_startup(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat, plan: Option<MaterialTexturePlan>) -> Self {
        Self::with_startup(gpu, output_format, |gpu| MaterialTextureBank::with_project_startup(gpu, plan), !cfg!(target_os = "android"))
    }

    /// Each Web budget covers the deduplicated Base, Normal, ORM, and Emissive uploads and any
    /// slots reserved for later uploads. Layer zero is reserved automatically. An unknown
    /// budget keeps the adapter's default capacities. A prepared environment is installed
    /// before the first frame. Without one, the first URP render loads the studio environment.
    pub fn with_web_startup(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat, non_default_layers: Option<[u32; 4]>, prepared_environment: Option<&[u8]>) -> Result<Self, String> {
        let textures = MaterialTextureBank::with_web_startup(&gpu, non_default_layers, prepared_environment)?;
        Ok(Self::with_startup(gpu, output_format, |_| textures, false))
    }

    fn with_startup(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat, create_textures: impl FnOnce(&GpuDevice) -> MaterialTextureBank, prebuild_pipelines: bool) -> Self {
        let (vb_cap, ib_cap) = if cfg!(any(target_arch = "wasm32", target_os = "android")) {
            let limit = gpu.device.limits().max_buffer_size;
            ((64 * 1024 * 1024).min(limit), (32 * 1024 * 1024).min(limit))
        } else if gpu.caps.is_software {
            (32 * 1024 * 1024, 16 * 1024 * 1024)
        } else {
            (256 * 1024 * 1024, 128 * 1024 * 1024)
        };
        Self::with_builtin_meshes(gpu, output_format, create_textures, prebuild_pipelines, (vb_cap, ib_cap), Self::prepare_builtin_meshes())
    }

    fn prepare_builtin_meshes() -> impl Iterator<Item = (&'static str, CookedMesh, Vec<u32>)> {
        builtin_meshes().into_iter().map(|(name, mesh)| {
            let wire = extract_wireframe_indices(&mesh.indices);
            (name, mesh, wire)
        })
    }

    fn with_builtin_meshes(
        gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat, create_textures: impl FnOnce(&GpuDevice) -> MaterialTextureBank,
        prebuild_pipelines: bool, (vb_cap, ib_cap): (u64, u64), builtins: impl IntoIterator<Item = (&'static str, CookedMesh, Vec<u32>)>,
    ) -> Self {
        let mut mega = MegaBuffer::new(&gpu, vb_cap, ib_cap);
        let mut meshes = Vec::new();
        let mut wire_meshes = Vec::new();
        let mut mesh_meta = Vec::new();
        let mut mesh_index_fingerprints = Vec::new();
        let mut pick_meshes = Vec::new();
        for (name, builtin, wire_idx) in builtins {
            let id = meshes.len() as u32;
            let alloc = mega
                .allocate_mesh(&gpu, bytemuck::cast_slice(&builtin.vertices), std::mem::size_of::<CookedVertex>(), &builtin.indices)
                .expect("builtin mesh fits");
            let wire_alloc = mega
                .allocate_mesh(&gpu, &[], std::mem::size_of::<CookedVertex>(), &wire_idx)
                .expect("builtin wire fits");
            meshes.push(alloc);
            wire_meshes.push(wire_alloc);
            mesh_meta.push(MeshMetadata::from_cooked(id, name, None, true, &builtin));
            #[cfg(feature = "editor-gizmos")]
            mesh_index_fingerprints.push(crate::lod_draw_evidence::index_fingerprint(&builtin.indices));
            #[cfg(not(feature = "editor-gizmos"))]
            mesh_index_fingerprints.push([0u8; 32]);
            pick_meshes.push(crate::gizmo::PickMeshData::from_cooked(&builtin));
        }
        let builtin_mesh_count = meshes.len();
        let builtin_mega_cursors = mega.cursors();

        let textures = create_textures(&gpu);
        let environment_revision = textures.has_custom_environment_hdr as u64;
        #[cfg(all(feature = "anim", feature = "assets"))]
        let skin_palette = SkinPaletteBuffer::new(&gpu);
        #[cfg(not(all(feature = "anim", feature = "assets")))]
        let identity_skin_palette = {
            use wgpu::util::DeviceExt;
            gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("me-render-identity-skin-palette"),
                contents: bytemuck::cast_slice(&me_base::Mat4::IDENTITY.to_cols_array()),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            })
        };
        let mut renderer = Self {
            gpu,
            frame_debug_resources: Arc::new(()),
            frame_2d: Frame2d::default(),
            #[cfg(feature = "vfx")]
            particle_pipelines_3d: [None, None],
            pipelines: None,
            pipeline_format: output_format,
            #[cfg(feature = "surface-shader")]
            surface_preview: None,
            textures,
            reflection_probe: None,
            reflection_probe_scene: None,
            environment_revision,
            material_sampler_off: OnceLock::new(),
            material_sampler_8x: OnceLock::new(),
            material_layers: Arc::new(()),
            mega_buffer: Arc::new(mega),
            builtin_mesh_count,
            builtin_mega_cursors,
            meshes,
            wire_meshes,
            mesh_meta,
            mesh_index_fingerprints,
            pick_meshes,
            #[cfg(feature = "assets")]
            model_materials: Default::default(),
            #[cfg(all(feature = "anim", feature = "assets"))]
            skin_meshes: skinning::SkinMeshes::default(),
            #[cfg(all(feature = "anim", feature = "assets"))]
            skin_palette,
            #[cfg(not(all(feature = "anim", feature = "assets")))]
            identity_skin_palette,
            scratch_gpu_objs: Vec::new(),
            scratch_packets: Vec::new(),
            geometry_indirect: OnceLock::new(),
            pool: TransientTexturePool::new(),
            shadow_masks: visibility::ShadowMaskCache::default(),
            shadow_cache: shadow_cache::ShadowCaches::default(),
            bind_group_cache: Arc::new(Mutex::new(PbrBindGroupCache::default())),
            probe_bloom_allocations: 0,
            bloom_pyramid: None,
            idle_bloom_pyramid: None,
            reuse_viewport_attachments: false,
            #[cfg(feature = "assets")]
            render_textures: Default::default(),
        };
        if prebuild_pipelines { renderer.shared_pipelines(); }
        renderer
    }

    pub fn probe_urp_allocations(&self) -> [u64; 2] {
        [self.pool.probe_allocations(), self.probe_bloom_allocations]
    }

    fn shared_pipelines(&mut self) -> &Arc<SharedPipelines> {
        self.pipelines.get_or_insert_with(|| {
            let env_sampler = self.textures.env_sampler.clone();
            #[cfg(feature = "surface-shader")]
            if self.surface_preview.is_some() {
                return Arc::new(SharedPipelines::for_surface_preview(&self.gpu, self.pipeline_format, env_sampler));
            }
            Arc::new(SharedPipelines::new(&self.gpu, self.pipeline_format, env_sampler))
        })
    }

    /// Number of uploaded mesh slots, including built-in geometry.
    pub fn mesh_slot_count(&self) -> usize { self.meshes.len() }

    /// Cached project layers expire when the texture bank is reset or this renderer is dropped.
    pub fn material_layer_lifetime(&self) -> std::sync::Weak<()> { Arc::downgrade(&self.material_layers) }

    #[cfg(feature = "assets")]
    fn reset_model_materials(&mut self) {
        for &mesh in self.model_materials.sections.keys() {
            self.mesh_meta[mesh as usize].submesh_count = 1;
        }
        self.model_materials = Default::default();
    }

    pub fn clear_custom_assets(&mut self) {
        self.invalidate_frame_debug_resources();
        self.bind_group_cache.lock().unwrap().clear();
        if let Some(mega) = Arc::get_mut(&mut self.mega_buffer) {
            mega.reset_cursors(self.builtin_mega_cursors.0, self.builtin_mega_cursors.1);
            mega.clear_skin_vertices();
        }
        #[cfg(all(feature = "anim", feature = "assets"))]
        { self.skin_meshes = skinning::SkinMeshes::default(); }
        #[cfg(feature = "assets")]
        self.reset_model_materials();
        self.meshes.truncate(self.builtin_mesh_count);
        self.wire_meshes.truncate(self.builtin_mesh_count);
        self.mesh_meta.truncate(self.builtin_mesh_count);
        self.mesh_index_fingerprints.truncate(self.builtin_mesh_count);
        self.pick_meshes.truncate(self.builtin_mesh_count);
        self.textures.reset_custom_layers();
        self.material_layers = Arc::new(());
    }

    pub fn texture_target_sizes(
        &self,
        [need_albedo, need_normal, need_orm, need_emissive]: [u32; 4],
        max_size: u32,
    ) -> (u32, u32, u32, u32) {
        MaterialTextureBank::target_sizes_for_scene_with_cap(&self.gpu, need_albedo, need_normal, need_orm, need_emissive, max_size)
    }

    pub fn configure_textures_for_scene(
        &mut self,
        [need_albedo, need_normal, need_orm, need_emissive]: [u32; 4],
        sizes: (u32, u32, u32, u32),
    ) {
        self.invalidate_frame_debug_resources();
        self.bind_group_cache.lock().unwrap().clear();
        #[cfg(feature = "assets")]
        self.reset_model_materials();
        self.textures.configure_for_scene(&self.gpu, need_albedo, need_normal, need_orm, need_emissive, sizes);
        self.material_layers = Arc::new(());
    }

    pub fn material_texture_sizes(&self) -> (u32, u32, u32, u32) {
        let t = &self.textures;
        (t.albedo_texture.width(), t.normal_texture.width(), t.orm_texture.width(), t.emissive_texture.width())
    }

    /// New layers available in Base, Normal, ORM and Emission order.
    pub fn remaining_material_texture_layers(&self) -> [u32; 4] {
        self.textures.remaining_layers()
    }

    /// Identifies this renderer's current material texture bank. Reset and reconfiguration
    /// retire all previously resolved project layers, even when array dimensions are unchanged.
    pub fn project_texture_generation(&self) -> u64 {
        self.textures.project_texture_generation()
    }

    /// Find a resident layer by map role and BLAKE3 digest of the verified source bytes.
    pub fn project_texture_layer(&self, normal: bool, digest: [u8; 32]) -> Option<u32> {
        self.textures.project_texture_layer(normal, digest)
    }

    /// Upload decoded RGBA8 pixels once per source digest and role. Layers remain stable for
    /// the lifetime of the bank and share its allocation limit with all other material maps.
    pub fn upload_project_texture(&mut self, normal: bool, digest: [u8; 32], width: u32, height: u32, rgba: &[u8]) -> Result<u32, String> {
        self.textures.upload_project_texture(&self.gpu, normal, digest, width, height, rgba)
    }

    /// Publish a mip chain prepared for the current material texture bank.
    pub fn upload_project_texture_prepared(&mut self, normal: bool, digest: [u8; 32], mips: &[u8]) -> Result<u32, String> {
        self.textures.upload_project_texture_prepared(&self.gpu, normal, digest, mips)
    }

    /// Find a resident layer by material texture slot (`0`=Base, `1`=Normal, `2`=ORM, `3`=Emissive)
    /// and BLAKE3 digest of the verified source bytes.
    pub fn project_texture_layer_slot(&self, slot: usize, digest: [u8; 32]) -> Option<u32> {
        self.textures.project_texture_layer_slot(slot, digest)
    }

    pub fn project_texture_digest(&self, slot: usize, layer: u32) -> Option<[u8; 32]> {
        self.textures.project_texture_digest(slot, layer)
    }

    /// Upload decoded RGBA8 pixels once per source digest and material texture slot.
    pub fn upload_project_texture_slot(&mut self, slot: usize, digest: [u8; 32], width: u32, height: u32, rgba: &[u8]) -> Result<u32, String> {
        self.textures.upload_project_texture_slot(&self.gpu, slot, digest, width, height, rgba)
    }

    /// Publish a full RGBA8 mip chain prepared for the slot's current dimensions and map role.
    /// Slots are ordered Base, Normal, ORM and Emission.
    pub fn upload_project_texture_prepared_slot(&mut self, slot: usize, digest: [u8; 32], mips: &[u8]) -> Result<u32, String> {
        self.textures.upload_project_texture_prepared_slot(&self.gpu, slot, digest, mips)
    }

    /// Identity of the resources used by one ordinary, non-skinned preview.
    /// Mesh IDs and material array layers are append-only until a bank reset,
    /// which also advances project_texture_generation. HDR uploads are in-place.
    /// Reject unresolved layers and the model-source marker (an indirect binding).
    pub fn static_preview_resources(&self, mesh: u32, layers: [f32; 4]) -> Option<[u64; 2]> {
        let allocation = self.meshes.get(mesh as usize)?;
        #[cfg(feature = "assets")]
        if self.model_materials.sections.contains_key(&mesh) { return None; }
        #[cfg(all(feature = "anim", feature = "assets"))]
        let is_skinned = self.mesh_skin_joint_count(mesh).is_some();
        #[cfg(not(all(feature = "anim", feature = "assets")))]
        let is_skinned = false;
        if allocation.vertex_count == 0 || allocation.index_count < 3 || is_skinned {
            return None;
        }
        let bank = &self.textures;
        let counts = [bank.albedo_count(), bank.normal_count(), bank.orm_count(), bank.emissive_count()];
        if !layers.into_iter().zip(counts).all(|(layer, count)| {
            layer >= 0.0 && layer < count as f32 && layer.fract() == 0.0
        }) { return None; }
        Some([self.project_texture_generation(), self.environment_revision])
    }

    pub fn environment_texture_size(&self) -> (u32, u32, u32) {
        let t = &self.textures.env_hdr_texture;
        (t.width(), t.height(), t.mip_level_count())
    }

    pub fn upload_albedo_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> u32 {
        self.textures.upload_albedo_rgba(&self.gpu, w, h, rgba)
    }

    pub fn upload_normal_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> u32 {
        self.textures.upload_normal_rgba(&self.gpu, w, h, rgba)
    }

    pub fn upload_orm_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> u32 {
        self.textures.upload_orm_rgba(&self.gpu, w, h, rgba)
    }

    pub fn upload_emissive_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> u32 {
        self.textures.upload_emissive_rgba(&self.gpu, w, h, rgba)
    }

    pub fn upload_albedo_prepared(&mut self, mip_blob: &[u8]) -> u32 {
        self.textures.upload_albedo_prepared(&self.gpu, mip_blob)
    }

    pub fn upload_normal_prepared(&mut self, mip_blob: &[u8]) -> u32 {
        self.textures.upload_normal_prepared(&self.gpu, mip_blob)
    }

    pub fn upload_orm_prepared(&mut self, mip_blob: &[u8]) -> u32 {
        self.textures.upload_orm_prepared(&self.gpu, mip_blob)
    }

    pub fn upload_emissive_prepared(&mut self, mip_blob: &[u8]) -> u32 {
        self.textures.upload_emissive_prepared(&self.gpu, mip_blob)
    }

    #[cfg(feature = "env-ibl")]
    pub fn upload_environment_hdr_rgba32f(&mut self, w: u32, h: u32, rgba32f: &[f32]) {
        self.invalidate_frame_debug_resources();
        self.bind_group_cache.lock().unwrap().clear();
        self.environment_revision = self.environment_revision.wrapping_add(1);
        self.textures.upload_environment_hdr_rgba32f(&self.gpu, w, h, rgba32f);
    }

    pub fn upload_environment_hdr_f16(&mut self, f16_mip_blob: &[u8]) {
        self.invalidate_frame_debug_resources();
        self.bind_group_cache.lock().unwrap().clear();
        self.environment_revision = self.environment_revision.wrapping_add(1);
        self.textures.upload_environment_hdr_f16(&self.gpu, f16_mip_blob);
    }

    pub fn reset_default_environment(&mut self) {
        self.invalidate_frame_debug_resources();
        self.bind_group_cache.lock().unwrap().clear();
        self.environment_revision = self.environment_revision.wrapping_add(1);
        if !self.textures.environment_is_deferred() { self.textures.upload_default_studio_environment(&self.gpu); }
    }

    pub fn cpu_mesh(&self, mesh_id: u32) -> Option<&crate::gizmo::PickMeshData> { self.pick_meshes.get(mesh_id as usize) }

    pub fn upload_mesh(&mut self, mesh: &CookedMesh) -> Option<u32> {
        let next = self.meshes.len();
        self.upload_named_mesh(format!("Mesh #{next}"), None, mesh)
    }

    pub fn upload_named_mesh(
        &mut self,
        name: impl Into<String>,
        source_path: Option<String>,
        mesh: &CookedMesh,
    ) -> Option<u32> {
        self.upload_mesh_streams(name, source_path, mesh, None).map(|(id, _)| id)
    }

    fn upload_mesh_streams(
        &mut self, name: impl Into<String>, source_path: Option<String>, mesh: &CookedMesh, skin: Option<&[u8]>,
    ) -> Option<(u32, Option<me_gpu::resources::SkinMeshAllocation>)> {
        let mega = Arc::get_mut(&mut self.mega_buffer)?;
        let stride = std::mem::size_of::<CookedVertex>();
        let (alloc, skin_alloc, wire_alloc) = if let Some(skin) = skin {
            let wire_indices = extract_wireframe_indices(&mesh.indices);
            let (alloc, skin_alloc, wire) = mega.allocate_skinned_mesh(&self.gpu, &mesh.vertices, skin, &mesh.indices, &wire_indices)?;
            (alloc, Some(skin_alloc), wire)
        } else {
            let alloc = mega.allocate_mesh(&self.gpu, bytemuck::cast_slice(&mesh.vertices), stride, &mesh.indices)?;
            let mut wire = MeshAllocation { vertex_offset_bytes: 0, vertex_count: 0, index_offset_bytes: 0, index_count: 0 };
            if mesh.indices.len() <= 12_000 {
                let wire_indices = extract_wireframe_indices(&mesh.indices);
                if let Some(allocation) = mega.allocate_mesh(&self.gpu, &[], stride, &wire_indices) {
                    wire = allocation;
                }
            }
            (alloc, None, wire)
        };
        let id = self.meshes.len() as u32;
        self.meshes.push(alloc);
        self.wire_meshes.push(wire_alloc);
        let meta = MeshMetadata::from_cooked(id, name, source_path, false, mesh);
        self.mesh_meta.push(if skin.is_some() { meta.with_skin_stream() } else { meta });
        #[cfg(feature = "editor-gizmos")]
        self.mesh_index_fingerprints.push(crate::lod_draw_evidence::index_fingerprint(&mesh.indices));
        #[cfg(not(feature = "editor-gizmos"))]
        self.mesh_index_fingerprints.push([0u8; 32]);
        self.pick_meshes.push(crate::gizmo::PickMeshData::from_cooked(mesh));
        Some((id, skin_alloc))
    }

    pub fn pick_entity_ray_exact(
        &self,
        world: &mut me_ecs::World,
        ray: me_ecs::Ray3,
        allow: impl FnMut(me_ecs::Entity) -> bool,
    ) -> Option<me_ecs::RayHit3> {
        crate::gizmo::pick_scene_meshes(world, ray, &self.pick_meshes, allow, Some(self))
    }

    #[cfg(not(feature = "editor-gizmos"))]
    pub(crate) fn invalidate_frame_debug_resources(&mut self) {}

    pub fn mesh_metadata(&self, mesh_id: u32) -> Option<&MeshMetadata> {
        self.mesh_meta.get(mesh_id as usize)
    }

    pub fn all_meshes(&self) -> &[MeshMetadata] {
        &self.mesh_meta
    }

    pub fn render_to_view(
        &mut self,
        scene: &ExtractedScene,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        output_format: wgpu::TextureFormat,
    ) {
        self.render_to_view_with_depth(scene, target_view, None, width, height, output_format);
    }

    pub fn render_to_view_with_depth(
        &mut self,
        scene: &ExtractedScene,
        target_view: &wgpu::TextureView,
        external_depth: Option<&wgpu::TextureView>,
        width: u32,
        height: u32,
        output_format: wgpu::TextureFormat,
    ) {
        self.render_frame(scene, FrameTarget { color: target_view, depth: external_depth, size: [width, height], format: output_format }, CanvasOverlay::default());
    }
}
