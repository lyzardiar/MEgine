//! Forward+ PBR (Opaque + Alpha-Cutout + Transparent Glass) + 2048 Soft PCF Shadow +
//! 8-Layer Local Shadow Array + Half-Res Depth SSAO + 5-Mip Dual-Kawase Bloom + AgX ToneMap
//! executed strictly via `me_gpu::RenderGraph`.

use crate::extract::ExtractedScene;
use crate::frame_2d::{CanvasDraw, CanvasOverlay, CanvasPaint, Frame2d, FrameTarget};
use crate::pbr_resources::SharedPipelines;
use crate::skinning_3d::SkinPaletteBuffer;
use crate::primitives::{
    create_capsule_mesh, create_cube_mesh, create_cylinder_mesh, create_plane_mesh,
    create_quad_mesh, create_sphere_mesh, extract_wireframe_indices, MeshMetadata,
};
use crate::textures::MaterialTextureBank;
use me_asset::{CookedMesh, CookedVertex};
use me_gpu::{
    wgpu, GpuDevice, GpuError, MegaBuffer, MeshAllocation, OffscreenCaptureTarget, TransientTexturePool,
};
use std::sync::Arc;

pub mod frame_debug_3d;
mod skinning;
mod urp;

#[derive(Clone, Debug)]
pub struct CaptureStats {
    pub width: u32,
    pub height: u32,
    pub mean_luma: f32,
    pub clipped_white_ratio: f32,
    pub dark_pixel_ratio: f32,
    pub draw_count: usize,
    pub frame_2d: crate::Frame2dStats,
}

struct BloomMipPyramid {
    base_size: (u32, u32),
    _textures: Vec<wgpu::Texture>,
    views: Vec<wgpu::TextureView>,
}

/// Complete scene renderer executing Shadow -> HDR Forward+ PBR (Opaque + Glass) -> Depth SSAO
/// -> 5-Mip Dual-Kawase Bloom -> AgX ToneMap via `RenderGraph`.
pub struct SceneRenderer {
    pub(crate) gpu: Arc<GpuDevice>,
    pub(crate) frame_debug_resources: Arc<()>,
    pub(crate) frame_2d: Frame2d,
    pipelines: Arc<SharedPipelines>,
    textures: MaterialTextureBank,
    mega_buffer: Arc<MegaBuffer>,
    builtin_mesh_count: usize,
    builtin_mega_cursors: (u64, u64),
    meshes: Vec<MeshAllocation>,
    wire_meshes: Vec<MeshAllocation>,
    mesh_meta: Vec<MeshMetadata>,
    pick_meshes: Vec<crate::gizmo::PickMeshData>,
    skin_meshes: skinning::SkinMeshes,
    skin_palette: SkinPaletteBuffer,
    pool: TransientTexturePool,
    bloom_pyramid: Option<BloomMipPyramid>,
}

impl SceneRenderer {
    pub fn new(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat) -> Self {
        let (vb_cap, ib_cap) = if gpu.caps.is_software {
            (32 * 1024 * 1024, 16 * 1024 * 1024)
        } else {
            (256 * 1024 * 1024, 128 * 1024 * 1024)
        };
        let mut mega = MegaBuffer::new(&gpu, vb_cap, ib_cap);
        let mut meshes = Vec::new();
        let mut wire_meshes = Vec::new();
        let mut mesh_meta = Vec::new();
        let mut pick_meshes = Vec::new();
        for (name, builtin) in [
            ("Cube", create_cube_mesh(0.5)),
            ("Sphere", create_sphere_mesh(0.5, 24, 32)),
            ("Plane", create_plane_mesh(10.0)),
            ("Capsule", create_capsule_mesh(0.5, 1.0, 12, 24)),
            ("Cylinder", create_cylinder_mesh(0.5, 2.0, 24)),
            ("Quad", create_quad_mesh(0.5)),
        ] {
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
            pick_meshes.push(crate::gizmo::PickMeshData::from_cooked(&builtin));
        }
        let builtin_mesh_count = meshes.len();
        let builtin_mega_cursors = mega.cursors();

        let textures = MaterialTextureBank::new(&gpu);
        let pipelines = Arc::new(SharedPipelines::new(
            &gpu,
            output_format,
            textures.sampler.clone(),
            textures.env_sampler.clone(),
        ));

        let skin_palette = SkinPaletteBuffer::new(&gpu);
        Self {
            gpu,
            frame_debug_resources: Arc::new(()),
            frame_2d: Frame2d::default(),
            pipelines,
            textures,
            mega_buffer: Arc::new(mega),
            builtin_mesh_count,
            builtin_mega_cursors,
            meshes,
            wire_meshes,
            mesh_meta,
            pick_meshes,
            skin_meshes: skinning::SkinMeshes::default(),
            skin_palette,
            pool: TransientTexturePool::new(),
            bloom_pyramid: None,
        }
    }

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
        self.pick_meshes.truncate(self.builtin_mesh_count);
        self.textures.reset_custom_layers();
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
        self.textures.configure_for_scene(&self.gpu, need_albedo, need_normal, need_orm, need_emissive, sizes);
    }

    pub fn material_texture_sizes(&self) -> (u32, u32, u32, u32) {
        let t = &self.textures;
        (t.albedo_texture.width(), t.normal_texture.width(), t.orm_texture.width(), t.emissive_texture.width())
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
        self.textures.upload_environment_hdr_rgba32f(&self.gpu, w, h, rgba32f);
    }

    pub fn upload_environment_hdr_f16(&mut self, f16_mip_blob: &[u8]) {
        self.invalidate_frame_debug_resources();
        self.textures.upload_environment_hdr_f16(&self.gpu, f16_mip_blob);
    }

    pub fn reset_default_environment(&mut self) {
        self.invalidate_frame_debug_resources();
        self.textures.upload_default_studio_environment(&self.gpu);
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
        self.mesh_meta.push(MeshMetadata::from_cooked(id, name, source_path, false, mesh));
        self.pick_meshes.push(crate::gizmo::PickMeshData::from_cooked(mesh));
        Some((id, skin_alloc))
    }

    pub fn pick_entity_ray_exact(
        &self,
        world: &mut me_ecs::World,
        ray: me_ecs::Ray3,
        allow: impl FnMut(me_ecs::Entity) -> bool,
    ) -> Option<me_ecs::RayHit3> {
        crate::gizmo::pick_entity_ray_meshes(world, ray, &self.pick_meshes, allow)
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

    pub fn render_headless_capture(
        &mut self,
        scene: &ExtractedScene,
        width: u32,
        height: u32,
    ) -> Result<(Vec<u8>, CaptureStats), GpuError> {
        self.render_headless_capture_with_canvas(scene, width, height, CanvasOverlay::default())
    }

    pub fn render_headless_capture_with_canvas(
        &mut self, scene: &ExtractedScene, width: u32, height: u32, canvas: CanvasOverlay<'_>,
    ) -> Result<(Vec<u8>, CaptureStats), GpuError> {
        self.capture_composed_frame(scene, width, height, CanvasPaint::Overlay(canvas))
    }

    pub fn render_headless_capture_with_draws(
        &mut self, scene: &ExtractedScene, width: u32, height: u32, canvas: CanvasDraw<'_>,
    ) -> Result<(Vec<u8>, CaptureStats), GpuError> {
        self.capture_composed_frame(scene, width, height, CanvasPaint::Ordered(canvas))
    }

    fn capture_composed_frame(
        &mut self, scene: &ExtractedScene, width: u32, height: u32, canvas: CanvasPaint<'_>,
    ) -> Result<(Vec<u8>, CaptureStats), GpuError> {
        let target = OffscreenCaptureTarget::new(&self.gpu, width, height);
        let frame_2d = self.render_composed_frame(scene, FrameTarget { color: &target.view, depth: None, size: [width, height], format: target.format }, canvas);
        let rgba = target.readback_rgba8(&self.gpu)?;
        let pixel_count = (width * height).max(1) as f32;
        let mut luma_sum = 0.0f64;
        let mut clipped = 0u32;
        let mut dark = 0u32;
        for px in rgba.as_chunks::<4>().0 {
            let l = (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32) / 255.0;
            luma_sum += l as f64;
            if px[0] >= 252 && px[1] >= 252 && px[2] >= 252 {
                clipped += 1;
            }
            if l < 0.03 {
                dark += 1;
            }
        }
        Ok((
            rgba,
            CaptureStats {
                width,
                height,
                mean_luma: (luma_sum / pixel_count as f64) as f32,
                clipped_white_ratio: clipped as f32 / pixel_count,
                dark_pixel_ratio: dark as f32 / pixel_count,
                draw_count: scene.draws.len(),
                frame_2d,
            },
        ))
    }
}
