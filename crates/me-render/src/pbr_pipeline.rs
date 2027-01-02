//! Forward+ PBR (Opaque + Alpha-Cutout + Transparent Glass) + 2048 Soft PCF Shadow +
//! 8-Layer Local Shadow Array + Half-Res Depth SSAO + 5-Mip Dual-Kawase Bloom + AgX ToneMap
//! executed strictly via `me_gpu::RenderGraph`.

use crate::extract::ExtractedScene;
use crate::frame_2d::{CanvasOverlay, Frame2d, FrameTarget};
use crate::pbr_resources::SharedPipelines;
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
mod hiz_cull;
mod taa_state;
pub use hiz_cull::{OcclusionBackend, OcclusionFrameStats};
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

#[derive(Clone, Copy)]
pub(crate) struct PrevCameraState {
    key: (Option<me_ecs::Entity>, [u32; 2]),
    view_proj: me_base::Mat4,
    position: me_base::Vec3,
    forward: me_base::Vec3,
}

impl PrevCameraState {
    pub(crate) fn resolve(
        history: &mut Vec<Self>,
        key: (Option<me_ecs::Entity>, [u32; 2]),
        position: me_base::Vec3,
        forward: me_base::Vec3,
        view_proj: me_base::Mat4,
        cut: bool,
        record: bool,
    ) -> me_base::Mat4 {
        let prev = history.iter().find(|entry| entry.key == key).copied();
        let out = if cut {
            view_proj
        } else if let Some(p) = prev {
            let moved_far = position.distance(p.position) > 5.0;
            let flipped = forward.dot(p.forward) < 0.5;
            if moved_far || flipped { view_proj } else { p.view_proj }
        } else {
            view_proj
        };
        if record {
            if let Some(pos) = history.iter().position(|entry| entry.key == key) {
                history.remove(pos);
            } else if history.len() >= 4 {
                history.remove(0);
            }
            history.push(Self { key, view_proj, position, forward });
        }
        out
    }
}

mod bind_group_cache;
pub(crate) use bind_group_cache::{PbrBindGroupCache, PostTexCacheSlot};

/// Complete scene renderer executing Shadow -> HDR Forward+ PBR (Opaque + Glass) -> Depth SSAO
/// -> 5-Mip Dual-Kawase Bloom -> AgX ToneMap via `RenderGraph`.
pub struct SceneRenderer {
    pub(crate) reflection_probe: Option<crate::reflection_probe::ResidentReflectionProbe>,
    pub(crate) reflection_probe_scene: Option<std::path::PathBuf>,
    pub(crate) realtime_probes: crate::reflection_probe::RealtimeProbeRuntime,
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
    pub(crate) lightmap_bank: crate::lightmap_gpu::LightmapTextureBank,
    pub(crate) environment_revision: u64,
    material_sampler_off: OnceLock<wgpu::Sampler>,
    material_sampler_8x: OnceLock<wgpu::Sampler>,
    material_layers: Arc<()>,
    mega_buffer: Arc<MegaBuffer>,
    builtin_mesh_count: usize,
    builtin_mega_cursors: (u64, u64),
    meshes: Vec<MeshAllocation>,
    wire_meshes: Vec<MeshAllocation>,
    uv2_meshes: Vec<Option<me_gpu::resources::Uv2MeshAllocation>>,
    mesh_meta: Vec<MeshMetadata>,
    mesh_index_fingerprints: Vec<[u8; 32]>,
    pick_meshes: Vec<crate::gizmo::PickMeshData>,
    lod_mesh_identities: Vec<crate::lod_group::LodMeshIdentity>,
    #[cfg(feature = "assets")]
    model_materials: model_material::ModelTextures,
    #[cfg(all(feature = "anim", feature = "assets"))]
    skin_meshes: skinning::SkinMeshes,
    #[cfg(all(feature = "anim", feature = "assets"))]
    skin_palette: SkinPaletteBuffer,
    #[cfg(not(all(feature = "anim", feature = "assets")))]
    identity_skin_palette: wgpu::Buffer,
    pub(crate) morph: crate::morph_targets::MorphGpuBuffer,
    scratch_gpu_objs: Vec<crate::pbr_resources::GpuDrawObject>,
    scratch_packets: Vec<crate::passes::DrawPacket>,
    scratch_render_queues: Vec<i32>,
    scratch_hiz_deferred: Vec<Option<([f32; 3], [f32; 3], MeshAllocation)>>,
    scratch_sort_order: Vec<usize>,
    scratch_sorted_packets: Vec<crate::passes::DrawPacket>,
    scratch_sorted_objs: Vec<crate::pbr_resources::GpuDrawObject>,
    scratch_sorted_hiz: Vec<Option<([f32; 3], [f32; 3], MeshAllocation)>>,
    local_light_scratch: crate::local_lights::LocalLightScratch,
    cluster_scratch: crate::clustered_lights::ClusterCullScratch,
    last_cluster_backend: Option<crate::clustered_lights::ClusteredLightBackend>,
    last_objects_upload: Option<(u64, usize, [u64; 2])>,
    last_lights_upload: Option<(u64, usize, [u64; 2])>,
    geometry_indirect: OnceLock<Option<Arc<crate::passes::IndexedMeshIndirect>>>,
    pool: TransientTexturePool,
    last_pool_generation: u64,
    compiled_graph_cache: me_gpu::CompiledGraphCache,
    shadow_masks: visibility::ShadowMaskCache,
    shadow_cache: shadow_cache::ShadowCaches,
    hiz_cull: hiz_cull::HiZOcclusion,
    pub(crate) bind_group_cache: Arc<Mutex<PbrBindGroupCache>>,
    probe_bloom_allocations: u64,
    pub(crate) bloom_pyramid: Option<BloomMipPyramid>,
    idle_bloom_pyramid: Option<BloomMipPyramid>,
    prev_cameras: Vec<PrevCameraState>,
    taa_history: taa_state::TaaHistoryCache,
    reuse_viewport_attachments: bool,
    custom_passes: crate::CustomRenderPassRegistry,
    #[cfg(feature = "assets")]
    pub(crate) render_textures: crate::render_texture::RenderTexturePool,
}

impl SceneRenderer {
    /// Registers an injected custom render pass, replacing any existing pass with the same name.
    pub fn register_custom_pass(&self, pass: Arc<dyn crate::CustomRenderPass>) {
        self.custom_passes.register(pass);
    }

    /// Removes an injected custom render pass by name.
    pub fn unregister_custom_pass(&self, name: &str) -> bool {
        self.custom_passes.unregister(name)
    }

    /// Removes all injected custom render passes.
    pub fn clear_custom_passes(&self) {
        self.custom_passes.clear();
    }

    /// Returns registered custom passes sorted by `(injection_point, priority, order)`.
    pub fn custom_pass_names(&self) -> Vec<(crate::RenderPassInjectionPoint, i32, String)> {
        self.custom_passes.names()
    }

    /// Clear cached previous camera matrices so motion blur resets on the next frame.
    pub fn reset_motion_history(&mut self) {
        self.prev_cameras.clear();
        self.taa_history.clear();
    }

    /// Drop surface-size attachments while retaining pipelines and uploaded assets.
    pub fn release_frame_targets(&mut self) {
        self.pool.clear();
        self.last_pool_generation = self.pool.generation();
        self.compiled_graph_cache.clear();
        self.shadow_cache.invalidate();
        self.hiz_cull.invalidate();
        self.bind_group_cache.lock().unwrap().clear();
        if let Some(tp) = self.pipelines.as_ref().and_then(|p| p.terrain_if_init()) {
            tp.clear_frame_caches();
        }
        self.bloom_pyramid = None;
        self.idle_bloom_pyramid = None;
        self.prev_cameras.clear();
        self.taa_history.clear();
        self.cluster_scratch.invalidate();
        self.last_cluster_backend = None;
        self.last_objects_upload = None;
        self.last_lights_upload = None;
        self.realtime_probes.release_gpu();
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
        let mut lod_mesh_identities = Vec::new();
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
            let meta = MeshMetadata::from_cooked(id, name, None, true, &builtin);
            let pick = crate::gizmo::PickMeshData::from_cooked(&builtin);
            lod_mesh_identities.push(urp::compute_lod_mesh_identity(&meta, &pick));
            mesh_meta.push(meta);
            #[cfg(feature = "editor-gizmos")]
            mesh_index_fingerprints.push(crate::lod_draw_evidence::index_fingerprint(&builtin.indices));
            #[cfg(not(feature = "editor-gizmos"))]
            mesh_index_fingerprints.push([0u8; 32]);
            pick_meshes.push(pick);
        }
        let builtin_mesh_count = meshes.len();
        let builtin_mega_cursors = mega.cursors();

        let textures = create_textures(&gpu);
        let lightmap_bank = crate::lightmap_gpu::LightmapTextureBank::new(&gpu);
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
        let morph = crate::morph_targets::MorphGpuBuffer::new(&gpu);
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
            lightmap_bank,
            reflection_probe: None,
            reflection_probe_scene: None,
            realtime_probes: Default::default(),
            environment_revision,
            material_sampler_off: OnceLock::new(),
            material_sampler_8x: OnceLock::new(),
            material_layers: Arc::new(()),
            mega_buffer: Arc::new(mega),
            builtin_mesh_count,
            builtin_mega_cursors,
            meshes,
            wire_meshes,
            uv2_meshes: vec![None; builtin_mesh_count],
            mesh_meta,
            mesh_index_fingerprints,
            pick_meshes,
            lod_mesh_identities,
            #[cfg(feature = "assets")]
            model_materials: Default::default(),
            #[cfg(all(feature = "anim", feature = "assets"))]
            skin_meshes: skinning::SkinMeshes::default(),
            #[cfg(all(feature = "anim", feature = "assets"))]
            skin_palette,
            #[cfg(not(all(feature = "anim", feature = "assets")))]
            identity_skin_palette,
            morph,
            scratch_gpu_objs: Vec::new(),
            scratch_packets: Vec::new(),
            scratch_render_queues: Vec::new(),
            scratch_hiz_deferred: Vec::new(),
            scratch_sort_order: Vec::new(),
            scratch_sorted_packets: Vec::new(),
            scratch_sorted_objs: Vec::new(),
            scratch_sorted_hiz: Vec::new(),
            local_light_scratch: crate::local_lights::LocalLightScratch::default(),
            cluster_scratch: crate::clustered_lights::ClusterCullScratch::default(),
            last_cluster_backend: None,
            last_objects_upload: None,
            last_lights_upload: None,
            geometry_indirect: OnceLock::new(),
            pool: TransientTexturePool::new(),
            last_pool_generation: 0,
            compiled_graph_cache: me_gpu::CompiledGraphCache::default(),
            shadow_masks: visibility::ShadowMaskCache::default(),
            shadow_cache: shadow_cache::ShadowCaches::default(),
            hiz_cull: hiz_cull::HiZOcclusion::default(),
            bind_group_cache: Arc::new(Mutex::new(PbrBindGroupCache::default())),
            probe_bloom_allocations: 0,
            bloom_pyramid: None,
            idle_bloom_pyramid: None,
            prev_cameras: Vec::new(),
            taa_history: taa_state::TaaHistoryCache::default(),
            reuse_viewport_attachments: false,
            custom_passes: crate::CustomRenderPassRegistry::new(),
            #[cfg(feature = "assets")]
            render_textures: Default::default(),
        };
        if prebuild_pipelines { renderer.shared_pipelines(); }
        renderer
    }

    pub fn probe_urp_allocations(&self) -> [u64; 2] {
        [self.pool.probe_allocations(), self.probe_bloom_allocations]
    }

    /// Last recorded occlusion culling statistics (non-blocking).
    pub fn occlusion_stats(&self) -> OcclusionFrameStats {
        self.hiz_cull.last_stats()
    }

    /// Wait for the most recent GPU Hi-Z readback copy and return exact counts.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn flush_occlusion_stats(&mut self) -> OcclusionFrameStats {
        self.hiz_cull.flush_readback(&self.gpu)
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
        self.hiz_cull.invalidate();
        self.bind_group_cache.lock().unwrap().clear();
        self.lightmap_bank.clear();
        if let Some(mega) = Arc::get_mut(&mut self.mega_buffer) {
            mega.reset_cursors(self.builtin_mega_cursors.0, self.builtin_mega_cursors.1);
            mega.clear_skin_vertices();
            mega.clear_uv2_vertices();
        }
        #[cfg(all(feature = "anim", feature = "assets"))]
        { self.skin_meshes = skinning::SkinMeshes::default(); }
        self.morph.clear();
        #[cfg(feature = "assets")]
        self.reset_model_materials();
        self.meshes.truncate(self.builtin_mesh_count);
        self.wire_meshes.truncate(self.builtin_mesh_count);
        self.uv2_meshes.truncate(self.builtin_mesh_count);
        self.mesh_meta.truncate(self.builtin_mesh_count);
        self.mesh_index_fingerprints.truncate(self.builtin_mesh_count);
        self.pick_meshes.truncate(self.builtin_mesh_count);
        self.lod_mesh_identities.truncate(self.builtin_mesh_count);
        self.textures.reset_custom_layers();
        self.prev_cameras.clear();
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
        self.hiz_cull.invalidate();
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

    /// Registers GPU morph target deltas (position + normal) for a resident mesh ID.
    pub fn register_morph_targets(
        &mut self,
        mesh_id: u32,
        vertex_count: u32,
        targets: &[(&[[f32; 3]], &[[f32; 3]])],
    ) -> Option<crate::morph_targets::MorphMeshEntry> {
        self.morph.register_deltas(&self.gpu, mesh_id, vertex_count, targets)
    }

    pub fn upload_lightmap_atlas(&mut self, resolution: u32, slices_rgba16f: &[Vec<u16>]) {
        self.bind_group_cache.lock().unwrap().clear();
        self.lightmap_bank.upload_rgba16f(&self.gpu, resolution, slices_rgba16f);
    }

    pub fn clear_lightmap_atlas(&mut self) {
        self.bind_group_cache.lock().unwrap().clear();
        self.lightmap_bank.clear();
    }

    pub fn lightmap_slice_count(&self) -> u32 {
        self.lightmap_bank.slice_count()
    }

    /// Uploads a static mesh with a secondary UV2 lightmap coordinate stream.
    pub fn upload_lightmapped_mesh(&mut self, vertices: &[CookedVertex], uv2: &[[f32; 2]], indices: &[u32]) -> Option<u32> {
        let mega = Arc::get_mut(&mut self.mega_buffer)?;
        let wire_indices = if indices.len() <= 12_000 { extract_wireframe_indices(indices) } else { Vec::new() };
        let (alloc, uv2_alloc, wire) = mega.allocate_uv2_mesh(&self.gpu, vertices, uv2, indices, &wire_indices)?;
        let id = self.meshes.len() as u32;
        let (mut bmin, mut bmax) = (me_base::Vec3::splat(f32::INFINITY), me_base::Vec3::splat(f32::NEG_INFINITY));
        for v in vertices {
            let p = me_base::Vec3::from_array(v.position);
            bmin = bmin.min(p);
            bmax = bmax.max(p);
        }
        if !bmin.is_finite() { bmin = me_base::Vec3::ZERO; bmax = me_base::Vec3::ZERO; }
        let center = (bmin + bmax) * 0.5;
        let radius = vertices.iter().map(|v| (me_base::Vec3::from_array(v.position) - center).length()).fold(0.0f32, f32::max);
        let mesh = CookedMesh {
            vertices: vertices.to_vec(), indices: indices.to_vec(),
            aabb_min: bmin.to_array(), aabb_max: bmax.to_array(),
            sphere_center: center.to_array(), sphere_radius: radius,
        };
        self.meshes.push(alloc);
        self.wire_meshes.push(wire);
        self.uv2_meshes.push(Some(uv2_alloc));
        let meta = MeshMetadata::from_cooked(id, format!("Lightmapped Mesh #{id}"), None, false, &mesh);
        let pick = crate::gizmo::PickMeshData::from_cooked(&mesh);
        self.lod_mesh_identities.push(urp::compute_lod_mesh_identity(&meta, &pick));
        self.mesh_meta.push(meta);
        #[cfg(feature = "editor-gizmos")]
        self.mesh_index_fingerprints.push(crate::lod_draw_evidence::index_fingerprint(indices));
        #[cfg(not(feature = "editor-gizmos"))]
        self.mesh_index_fingerprints.push([0u8; 32]);
        self.pick_meshes.push(pick);
        Some(id)
    }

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
        self.uv2_meshes.push(None);
        let meta = MeshMetadata::from_cooked(id, name, source_path, false, mesh);
        let meta = if skin.is_some() { meta.with_skin_stream() } else { meta };
        let pick = crate::gizmo::PickMeshData::from_cooked(mesh);
        self.lod_mesh_identities.push(urp::compute_lod_mesh_identity(&meta, &pick));
        self.mesh_meta.push(meta);
        #[cfg(feature = "editor-gizmos")]
        self.mesh_index_fingerprints.push(crate::lod_draw_evidence::index_fingerprint(&mesh.indices));
        #[cfg(not(feature = "editor-gizmos"))]
        self.mesh_index_fingerprints.push([0u8; 32]);
        self.pick_meshes.push(pick);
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
