//! Forward+ PBR (Opaque + Alpha-Cutout + Transparent Glass) + 2048 Soft PCF Shadow +
//! 8-Layer Local Shadow Array + Half-Res Depth SSAO + 5-Mip Dual-Kawase Bloom + AgX ToneMap
//! executed strictly via `me_gpu::RenderGraph`.

use crate::extract::ExtractedScene;
use crate::frame_2d::{CanvasOverlay, Frame2d, FrameTarget};
use crate::pbr_resources::SharedPipelines;
use crate::skinning_3d::SkinPaletteBuffer;
use crate::primitives::{builtin_meshes, extract_wireframe_indices, MeshMetadata};
use crate::textures::MaterialTextureBank;
use me_asset::{CookedMesh, CookedVertex};
use me_gpu::{
    wgpu, GpuDevice, MegaBuffer, MeshAllocation, TransientTexturePool,
};
use std::sync::{Arc, OnceLock};

pub mod frame_debug_3d;
mod skinning;
mod model_material;
pub use model_material::MODEL_SOURCE_ALBEDO;
#[cfg(test)]
mod project_texture_tests;
mod urp;
mod dynamic_occlusion;
mod pick_view;
pub use pick_view::pick_scene_view;

mod capture;
pub use capture::CaptureStats;

pub(crate) struct BloomMipPyramid {
    base_size: (u32, u32),
    views: [wgpu::TextureView; 4],
}

/// Complete scene renderer executing Shadow -> HDR Forward+ PBR (Opaque + Glass) -> Depth SSAO
/// -> 5-Mip Dual-Kawase Bloom -> AgX ToneMap via `RenderGraph`.
pub struct SceneRenderer {
    pub(crate) gpu: Arc<GpuDevice>,
    pub(crate) frame_debug_resources: Arc<()>,
    pub(crate) frame_2d: Frame2d,
    particle_pipelines_3d: Option<Arc<crate::particle_3d_frame::ParticlePipelines3D>>,
    pipelines: Option<Arc<SharedPipelines>>,
    pipeline_format: wgpu::TextureFormat,
    textures: MaterialTextureBank,
    environment_revision: u64,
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
    model_materials: model_material::ModelTextures,
    skin_meshes: skinning::SkinMeshes,
    skin_palette: SkinPaletteBuffer,
    pool: TransientTexturePool,
    probe_bloom_allocations: u64,
    pub(crate) bloom_pyramid: Option<BloomMipPyramid>,
    idle_bloom_pyramid: Option<BloomMipPyramid>,
    reuse_viewport_attachments: bool,
    pub(crate) render_textures: crate::render_texture::RenderTexturePool,
}

impl SceneRenderer {
    /// Drop surface-size attachments while retaining pipelines and uploaded assets.
    pub fn release_frame_targets(&mut self) {
        self.pool.clear();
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
        let (vb_cap, ib_cap) = if cfg!(any(target_arch = "wasm32", target_os = "android")) {
            let limit = gpu.device.limits().max_buffer_size;
            ((64 * 1024 * 1024).min(limit), (32 * 1024 * 1024).min(limit))
        } else if gpu.caps.is_software {
            (32 * 1024 * 1024, 16 * 1024 * 1024)
        } else {
            (256 * 1024 * 1024, 128 * 1024 * 1024)
        };
        let mut mega = MegaBuffer::new(&gpu, vb_cap, ib_cap);
        let mut meshes = Vec::new();
        let mut wire_meshes = Vec::new();
        let mut mesh_meta = Vec::new();
        let mut mesh_index_fingerprints = Vec::new();
        let mut pick_meshes = Vec::new();
        for (name, builtin) in builtin_meshes() {
            let id = meshes.len() as u32;
            let alloc = mega
                .allocate_mesh(&gpu, bytemuck::cast_slice(&builtin.vertices), std::mem::size_of::<CookedVertex>(), &builtin.indices)
                .expect("builtin mesh fits");
            let wire_idx = extract_wireframe_indices(&builtin.indices);
            let wire_alloc = mega
                .allocate_mesh(&gpu, &[], std::mem::size_of::<CookedVertex>(), &wire_idx)
                .expect("builtin wire fits");
            meshes.push(alloc);
            wire_meshes.push(wire_alloc);
            mesh_meta.push(MeshMetadata::from_cooked(id, name, None, true, &builtin));
            mesh_index_fingerprints.push(crate::lod_draw_evidence::index_fingerprint(&builtin.indices));
            pick_meshes.push(crate::gizmo::PickMeshData::from_cooked(&builtin));
        }
        let builtin_mesh_count = meshes.len();
        let builtin_mega_cursors = mega.cursors();

        let textures = MaterialTextureBank::new(&gpu);
        let skin_palette = SkinPaletteBuffer::new(&gpu);
        let mut renderer = Self {
            gpu,
            frame_debug_resources: Arc::new(()),
            frame_2d: Frame2d::default(),
            particle_pipelines_3d: None,
            pipelines: None,
            pipeline_format: output_format,
            textures,
            environment_revision: 0,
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
            model_materials: Default::default(),
            skin_meshes: skinning::SkinMeshes::default(),
            skin_palette,
            pool: TransientTexturePool::new(),
            probe_bloom_allocations: 0,
            bloom_pyramid: None,
            idle_bloom_pyramid: None,
            reuse_viewport_attachments: false,
            render_textures: Default::default(),
        };
        // Android 2D scenes can run on GLES adapters with limited 3D pipeline capabilities.
        if !cfg!(target_os = "android") { renderer.shared_pipelines(); }
        renderer
    }

    pub fn probe_urp_allocations(&self) -> [u64; 2] {
        [self.pool.probe_allocations(), self.probe_bloom_allocations]
    }

    fn shared_pipelines(&mut self) -> &Arc<SharedPipelines> {
        self.pipelines.get_or_insert_with(|| Arc::new(SharedPipelines::new(
            &self.gpu, self.pipeline_format, self.textures.env_sampler.clone(),
        )))
    }

    /// Cached project layers expire when the texture bank is reset or this renderer is dropped.
    pub fn material_layer_lifetime(&self) -> std::sync::Weak<()> { Arc::downgrade(&self.material_layers) }

    pub fn clear_custom_assets(&mut self) {
        self.invalidate_frame_debug_resources();
        if let Some(mega) = Arc::get_mut(&mut self.mega_buffer) {
            mega.reset_cursors(self.builtin_mega_cursors.0, self.builtin_mega_cursors.1);
            mega.clear_skin_vertices();
        }
        self.skin_meshes = skinning::SkinMeshes::default();
        self.meshes.truncate(self.builtin_mesh_count);
        self.wire_meshes.truncate(self.builtin_mesh_count);
        self.mesh_meta.truncate(self.builtin_mesh_count);
        self.mesh_index_fingerprints.truncate(self.builtin_mesh_count);
        self.pick_meshes.truncate(self.builtin_mesh_count);
        self.model_materials = Default::default();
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
        self.model_materials = Default::default();
        self.textures.configure_for_scene(&self.gpu, need_albedo, need_normal, need_orm, need_emissive, sizes);
        self.material_layers = Arc::new(());
    }

    pub fn material_texture_sizes(&self) -> (u32, u32, u32, u32) {
        let t = &self.textures;
        (t.albedo_texture.width(), t.normal_texture.width(), t.orm_texture.width(), t.emissive_texture.width())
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

    /// Find a resident layer by material texture slot (`0`=Base, `1`=Normal, `2`=ORM, `3`=Emissive)
    /// and BLAKE3 digest of the verified source bytes.
    pub fn project_texture_layer_slot(&self, slot: usize, digest: [u8; 32]) -> Option<u32> {
        self.textures.project_texture_layer_slot(slot, digest)
    }

    /// Upload decoded RGBA8 pixels once per source digest and material texture slot.
    pub fn upload_project_texture_slot(&mut self, slot: usize, digest: [u8; 32], width: u32, height: u32, rgba: &[u8]) -> Result<u32, String> {
        self.textures.upload_project_texture_slot(&self.gpu, slot, digest, width, height, rgba)
    }

    /// Identity of the resources used by one ordinary, non-skinned preview.
    /// Mesh IDs and material array layers are append-only until a bank reset,
    /// which also advances project_texture_generation. HDR uploads are in-place.
    /// Reject unresolved layers and the model-source marker (an indirect binding).
    pub fn static_preview_resources(&self, mesh: u32, layers: [f32; 4]) -> Option<[u64; 2]> {
        let allocation = self.meshes.get(mesh as usize)?;
        if allocation.vertex_count == 0 || allocation.index_count < 3 || self.mesh_skin_joint_count(mesh).is_some() {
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

    pub fn upload_environment_hdr_rgba32f(&mut self, w: u32, h: u32, rgba32f: &[f32]) {
        self.invalidate_frame_debug_resources();
        self.environment_revision = self.environment_revision.wrapping_add(1);
        self.textures.upload_environment_hdr_rgba32f(&self.gpu, w, h, rgba32f);
    }

    pub fn upload_environment_hdr_f16(&mut self, f16_mip_blob: &[u8]) {
        self.invalidate_frame_debug_resources();
        self.environment_revision = self.environment_revision.wrapping_add(1);
        self.textures.upload_environment_hdr_f16(&self.gpu, f16_mip_blob);
    }

    pub fn reset_default_environment(&mut self) {
        self.invalidate_frame_debug_resources();
        self.environment_revision = self.environment_revision.wrapping_add(1);
        self.textures.upload_default_studio_environment(&self.gpu);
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
        self.mesh_index_fingerprints.push(crate::lod_draw_evidence::index_fingerprint(&mesh.indices));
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
