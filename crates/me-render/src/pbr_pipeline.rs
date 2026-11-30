//! Forward+ PBR (Opaque + Alpha-Cutout + Transparent Glass) + 2048 Soft PCF Shadow +
//! 8-Layer Local Shadow Array + Half-Res Depth SSAO + 5-Mip Dual-Kawase Bloom + AgX ToneMap
//! executed strictly via `me_gpu::RenderGraph`.

use crate::extract::{CameraClearFlags, ExtractedScene};
use crate::frame_2d::{CanvasDraw, CanvasOverlay, CanvasPaint, Frame2d, FrameTarget};
use crate::passes::{
    BloomPyramidPassNode, DrawPacket, ForwardPbrPassNode, PostResolvePassNode, SceneTextureViews,
    ShadowPassNode, SsaoBlurPassNode, SsaoPassNode, ToneMapPassNode,
};
use crate::pbr_resources::{
    FrameGlobals, GpuDrawObject, GpuPointLight, ShadowPassUniform, SharedPipelines, MAX_DRAWS,
    MAX_LIGHTS, MAX_LOCAL_SHADOWS, SHADOW_SIZE_SW,
};
use crate::pipeline_asset::{AntiAliasingMode, UpscalingFilter};
use crate::primitives::{
    create_capsule_mesh, create_cube_mesh, create_cylinder_mesh, create_plane_mesh,
    create_quad_mesh, create_sphere_mesh, extract_wireframe_indices, MeshMetadata,
};
use crate::textures::MaterialTextureBank;
use me_asset::{CookedMesh, CookedVertex};
use me_base::Vec3;
use me_gpu::{
    wgpu, GpuDevice, GpuError, MegaBuffer, MeshAllocation, OffscreenCaptureTarget, PassAccess,
    RenderGraph, ResourceDesc, TransientTexturePool,
};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct CaptureStats {
    pub width: u32,
    pub height: u32,
    pub mean_luma: f32,
    pub clipped_white_ratio: f32,
    pub dark_pixel_ratio: f32,
    pub draw_count: usize,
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

        Self {
            gpu,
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
            pool: TransientTexturePool::new(),
            bloom_pyramid: None,
        }
    }

    pub fn clear_custom_assets(&mut self) {
        if let Some(mega) = Arc::get_mut(&mut self.mega_buffer) {
            mega.reset_cursors(self.builtin_mega_cursors.0, self.builtin_mega_cursors.1);
        }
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
        self.textures.upload_environment_hdr_rgba32f(&self.gpu, w, h, rgba32f);
    }

    pub fn upload_environment_hdr_f16(&mut self, f16_mip_blob: &[u8]) {
        self.textures.upload_environment_hdr_f16(&self.gpu, f16_mip_blob);
    }

    pub fn reset_default_environment(&mut self) {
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
        let mega = Arc::get_mut(&mut self.mega_buffer)?;
        let stride = std::mem::size_of::<CookedVertex>();
        let alloc = mega.allocate_mesh(&self.gpu, bytemuck::cast_slice(&mesh.vertices), stride, &mesh.indices)?;
        let wire_alloc = if mesh.indices.len() <= 12_000 {
            let wire_idx = extract_wireframe_indices(&mesh.indices);
            mega.allocate_mesh(&self.gpu, &[], stride, &wire_idx)
                .unwrap_or(MeshAllocation { vertex_offset_bytes: 0, vertex_count: 0, index_offset_bytes: 0, index_count: 0 })
        } else {
            MeshAllocation { vertex_offset_bytes: 0, vertex_count: 0, index_offset_bytes: 0, index_count: 0 }
        };
        let id = self.meshes.len() as u32;
        self.meshes.push(alloc);
        self.wire_meshes.push(wire_alloc);
        self.mesh_meta.push(MeshMetadata::from_cooked(id, name, source_path, false, mesh));
        self.pick_meshes.push(crate::gizmo::PickMeshData::from_cooked(mesh));
        Some(id)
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

    fn ensure_bloom_pyramid(&mut self, width: u32, height: u32) -> Vec<wgpu::TextureView> {
        let base = ((width / 2).max(16), (height / 2).max(16));
        if let Some(ref p) = self.bloom_pyramid
            && p.base_size == base
        {
            return p.views.clone();
        }
        let mut textures = Vec::with_capacity(4);
        let mut views = Vec::with_capacity(4);
        let mut cw = base.0;
        let mut ch = base.1;
        for i in 0..4 {
            cw = (cw / 2).max(4);
            ch = (ch / 2).max(4);
            let tex = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&format!("me-render-bloom-mip{}", i + 1)),
                size: wgpu::Extent3d { width: cw, height: ch, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&Default::default());
            textures.push(tex);
            views.push(view);
        }
        let ret = views.clone();
        self.bloom_pyramid = Some(BloomMipPyramid { base_size: base, _textures: textures, views });
        ret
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

    pub(crate) fn render_urp(
        &mut self,
        scene: &ExtractedScene,
        target_view: &wgpu::TextureView,
        external_depth: Option<&wgpu::TextureView>,
        width: u32,
        height: u32,
        output_format: wgpu::TextureFormat,
    ) {
        me_base::profile_function!();
        let urp = &scene.pipeline;
        let solid_clear = scene.camera.clear_flags == CameraClearFlags::SolidColor;
        let draw_count = scene.draws.len().min(MAX_DRAWS);
        let shadow_size = if self.gpu.caps.is_software {
            SHADOW_SIZE_SW
        } else {
            urp.main_light_shadow_resolution.size()
        };
        let dir_light = scene.dir_light.unwrap_or(crate::extract::ExtractedDirLight {
            direction: Vec3::new(-0.4, -0.8, -0.4).normalize(),
            color: Vec3::new(1.0, 0.96, 0.88),
            intensity: 3.0,
        });
        let row2 = scene.camera.view.row(2);
        let cam_forward = Vec3::new(-row2.x, -row2.y, -row2.z).normalize_or_zero();
        let half_cfg = (urp.shadow_distance * 0.5).clamp(8.0, 60.0);
        let (shadow_center, shadow_half) = if draw_count > 12 {
            (scene.camera.position + cam_forward * (half_cfg * 0.52), half_cfg)
        } else {
            (Vec3::ZERO, half_cfg.min(16.0))
        };
        let up_ref = if dir_light.direction.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
        let light_pos = shadow_center - dir_light.direction * 55.0;
        let light_view = glam::camera::rh::view::look_at_mat4(light_pos, shadow_center, up_ref);
        let light_proj = glam::camera::rh::proj::directx::orthographic(
            -shadow_half, shadow_half, -shadow_half, shadow_half, 0.5, 140.0,
        );

        let dir_light_vp = (light_proj * light_view).to_cols_array_2d();
        self.gpu.queue.write_buffer(
            &self.pipelines.dir_shadow_vp_buf,
            0,
            bytemuck::bytes_of(&ShadowPassUniform { light_vp: dir_light_vp }),
        );

        // Select up to 8 strongest elevated local lights around the camera's look focus to cast
        // real 1024x1024 GPU shadows (works identically at street level AND from overhead angles!).
        let pt_count = scene.point_lights.len().min(MAX_LIGHTS);
        let look_focus = scene.camera.position + cam_forward * 9.0;
        let mut local_candidates: Vec<(f32, usize)> = Vec::new();
        for (idx, pl) in scene.point_lights[..pt_count].iter().enumerate() {
            if pl.intensity < 6.0 || pl.position.y < 1.2 {
                continue;
            }
            let dist_focus = (pl.position - look_focus).length().max(0.5);
            let to_cam = pl.position - scene.camera.position;
            let cam_dist = to_cam.length().max(0.5);
            let in_front = to_cam.dot(cam_forward) / cam_dist;
            if dist_focus > 40.0 || (in_front < -0.35 && dist_focus > 16.0) {
                continue;
            }
            let view_boost = 0.50 + in_front.clamp(-0.2, 1.0) * 0.50;
            let score = pl.intensity * view_boost / (dist_focus + 2.5);
            local_candidates.push((score, idx));
        }
        local_candidates.sort_by(|a, b| b.0.total_cmp(&a.0));

        let mut local_vps = [me_base::Mat4::IDENTITY.to_cols_array_2d(); MAX_LOCAL_SHADOWS];
        let mut local_indices = [[-1i32; 4]; 2];
        let mut local_active = [false; MAX_LOCAL_SHADOWS];
        let mut chosen_pos: Vec<Vec3> = Vec::with_capacity(MAX_LOCAL_SHADOWS);
        let max_local_slots = if urp.additional_light_shadows { MAX_LOCAL_SHADOWS } else { 0 };
        for &(_, pl_idx) in &local_candidates {
            if chosen_pos.len() >= max_local_slots {
                break;
            }
            let pl = scene.point_lights[pl_idx];
            // Only deduplicate nearly coincident bulbs (< 0.5m) so closely spaced hero key lights
            // (e.g. Bike_MenuStand + PointLight_027 at 1.69m) BOTH cast real GPU shadows!
            if chosen_pos.iter().any(|p| p.distance_squared(pl.position) < 0.25) {
                continue;
            }
            let slot = chosen_pos.len();
            chosen_pos.push(pl.position);
            let target = Vec3::new(pl.position.x, pl.position.y - 4.0, pl.position.z);
            let lv = glam::camera::rh::view::look_at_mat4(pl.position, target, Vec3::Z);
            let lp = glam::camera::rh::proj::directx::perspective(
                142.0f32.to_radians(),
                1.0,
                0.55,
                pl.range.clamp(8.0, 22.0),
            );
            let vp = (lp * lv).to_cols_array_2d();
            local_vps[slot] = vp;
            local_indices[slot / 4][slot % 4] = pl_idx as i32;
            local_active[slot] = true;
            self.gpu.queue.write_buffer(
                &self.pipelines.local_shadow_vp_bufs[slot],
                0,
                bytemuck::bytes_of(&ShadowPassUniform { light_vp: vp }),
            );
        }

        let view_proj_mat = scene.frame_projection([width, height], None).view_proj();
        let inv_view_proj_mat = view_proj_mat.inverse();

        let env = &scene.env;
        let fog_lin = [
            env.fog_color[0].clamp(0.0, 1.0).powf(2.2),
            env.fog_color[1].clamp(0.0, 1.0).powf(2.2),
            env.fog_color[2].clamp(0.0, 1.0).powf(2.2),
            if env.fog_enabled { env.fog_density.clamp(0.0, 0.5) } else { 0.0 },
        ];
        let globals = FrameGlobals {
            view_proj: view_proj_mat.to_cols_array_2d(),
            inv_view_proj: inv_view_proj_mat.to_cols_array_2d(),
            light_vp: dir_light_vp,
            camera_pos: scene.camera.position.extend(1.0).to_array(),
            dir_light_dir: dir_light.direction.extend(0.0).to_array(),
            dir_light_color: dir_light.color.extend(dir_light.intensity).to_array(),
            fog_color: fog_lin,
            env_post: [
                env.exposure_ev.clamp(-6.0, 6.0),
                if env.bloom_enabled { env.bloom_intensity.clamp(0.0, 4.0) } else { 0.0 },
                env.bloom_threshold.clamp(0.05, 8.0),
                if env.ssao_enabled { env.ssao_radius.clamp(0.0, 3.0) } else { 0.0 },
            ],
            amb_ibl: [
                env.ambient_intensity.clamp(0.0, 6.0),
                env.ibl_intensity.clamp(0.0, 6.0),
                1.0 / shadow_size as f32,
                env.ibl_intensity.clamp(0.04, 4.0),
            ],
            params: [
                pt_count as u32,
                scene.debug_mode as u32,
                urp.tonemap_mode as u32,
                u32::from(output_format.is_srgb()),
            ],
            urp_params: [
                urp.texture_mip_bias.clamp(-1.5, 1.0),
                urp.ssao_intensity.clamp(0.0, 2.0),
                urp.ssao_direct_lighting_strength.clamp(0.0, 1.0),
                if urp.upscaling_filter == UpscalingFilter::FidelityFxCas {
                    urp.cas_sharpness.clamp(0.0, 1.0)
                } else {
                    0.0
                },
            ],
            urp_extra: [
                if urp.soft_shadows { urp.shadow_softness.clamp(0.2, 2.0) } else { 0.18 },
                if urp.anti_aliasing == AntiAliasingMode::FxaaQuality { 1.0 } else { 0.0 },
                f32::from(solid_clear),
                0.0,
            ],
            local_shadow_vp: local_vps,
            local_shadow_indices: local_indices,
            clear_srgb: scene.camera.clear_color.map(|channel| channel.clamp(0.0, 1.0)),
        };
        self.gpu.queue.write_buffer(&self.pipelines.globals_buf, 0, bytemuck::bytes_of(&globals));

        let mut gpu_objs = Vec::with_capacity(draw_count);
        let mut packets = Vec::with_capacity(draw_count);
        for d in &scene.draws[..draw_count] {
            if let Some(&mesh) = self.meshes.get(d.mesh_id as usize) {
                let wire = self.wire_meshes.get(d.mesh_id as usize).copied().unwrap_or(MeshAllocation {
                    vertex_offset_bytes: 0, vertex_count: 0, index_offset_bytes: 0, index_count: 0,
                });
                let obj_idx = gpu_objs.len() as u32;
                gpu_objs.push(GpuDrawObject {
                    model: d.model.to_cols_array_2d(),
                    base_color: d.base_color,
                    mr_model: d.metallic_roughness_model,
                    emissive: d.emissive,
                    uv_st: d.uv_scale_offset,
                    flags: d.render_flags,
                    tex_extra: d.tex_extra,
                });
                packets.push(DrawPacket {
                    obj_idx,
                    mesh,
                    wire,
                    cast_shadows: d.render_flags[2].round() as u8,
                    double_sided: d.tex_extra[3] > 0.5,
                    transparent: d.is_transparent(),
                });
            }
        }
        if !gpu_objs.is_empty() {
            self.gpu.queue.write_buffer(&self.pipelines.objects_buf, 0, bytemuck::cast_slice(&gpu_objs));
        }

        let pt_count = scene.point_lights.len().min(MAX_LIGHTS);
        if pt_count > 0 {
            let gpu_pts: Vec<GpuPointLight> = scene.point_lights[..pt_count]
                .iter()
                .map(|p| GpuPointLight {
                    pos_range: p.position.extend(p.range).to_array(),
                    color_intensity: p.color.extend(p.intensity).to_array(),
                })
                .collect();
            self.gpu.queue.write_buffer(&self.pipelines.lights_buf, 0, bytemuck::cast_slice(&gpu_pts));
        }

        let views = SceneTextureViews {
            albedo: self.textures.albedo_view.clone(),
            normal: self.textures.normal_view.clone(),
            orm: self.textures.orm_view.clone(),
            emissive: self.textures.emissive_view.clone(),
            env_hdr: self.textures.env_hdr_view.clone(),
        };
        let bloom_mip_views = self.ensure_bloom_pyramid(width, height);

        let packets = Arc::new(packets);
        let mut graph = RenderGraph::new();
        let tex_desc = |w, h, format, usage| ResourceDesc { width: w, height: h, format, usage, sample_count: 1 };
        let half_w = (width / 2).max(16);
        let half_h = (height / 2).max(16);
        let (ao_w, ao_h) = if urp.ssao_full_resolution && !self.gpu.caps.is_software {
            (width.max(16), height.max(16))
        } else {
            (half_w, half_h)
        };

        let shadow_id = graph.create_transient(tex_desc(
            shadow_size, shadow_size, wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let depth_desc = tex_desc(
            width, height, wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth_id = if external_depth.is_some() { graph.import_external(depth_desc) } else { graph.create_transient(depth_desc) };
        let hdr_id = graph.create_transient(tex_desc(
            width, height, wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let ssao_raw_id = graph.create_transient(tex_desc(
            ao_w, ao_h, wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let ssao_id = graph.create_transient(tex_desc(
            ao_w, ao_h, wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let bloom_id = graph.create_transient(tex_desc(
            half_w, half_h, wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let ldr_id = graph.create_transient(tex_desc(
            width, height, wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let out_id = graph.import_external(tex_desc(width, height, output_format, wgpu::TextureUsages::RENDER_ATTACHMENT));

        graph.add_pass(
            Box::new(ShadowPassNode {
                pipelines: Arc::clone(&self.pipelines),
                views: views.clone(),
                mega: Arc::clone(&self.mega_buffer),
                draws: Arc::clone(&packets),
                shadow_id,
                sun_shadows: scene.dir_light.is_some(),
                local_active,
            }),
            &[PassAccess::Write(shadow_id)],
        );
        graph.add_pass(
            Box::new(ForwardPbrPassNode {
                pipelines: Arc::clone(&self.pipelines),
                views: views.clone(),
                mega: Arc::clone(&self.mega_buffer),
                draws: packets,
                shadow_id,
                depth_id,
                hdr_id,
                clear: if solid_clear { [0.0; 4] } else { scene.camera.clear_color },
                debug_mode: scene.debug_mode as u32,
            }),
            &[PassAccess::Read(shadow_id), PassAccess::Write(depth_id), PassAccess::Write(hdr_id)],
        );
        graph.add_pass(
            Box::new(SsaoPassNode {
                pipelines: Arc::clone(&self.pipelines),
                depth_id,
                ssao_raw_id,
            }),
            &[PassAccess::Read(depth_id), PassAccess::Write(ssao_raw_id)],
        );
        graph.add_pass(
            Box::new(SsaoBlurPassNode {
                pipelines: Arc::clone(&self.pipelines),
                ssao_raw_id,
                ssao_id,
            }),
            &[PassAccess::Read(ssao_raw_id), PassAccess::Write(ssao_id)],
        );
        graph.add_pass(
            Box::new(BloomPyramidPassNode {
                pipelines: Arc::clone(&self.pipelines),
                hdr_id,
                bloom_out_id: bloom_id,
                mip_views: bloom_mip_views,
            }),
            &[PassAccess::Read(hdr_id), PassAccess::Write(bloom_id)],
        );
        graph.add_pass(
            Box::new(ToneMapPassNode {
                pipelines: Arc::clone(&self.pipelines),
                env_hdr_view: views.env_hdr,
                hdr_id,
                bloom_id,
                ssao_id,
                out_id: ldr_id,
            }),
            &[PassAccess::Read(hdr_id), PassAccess::Read(bloom_id), PassAccess::Read(ssao_id), PassAccess::Write(ldr_id)],
        );
        graph.add_pass(
            Box::new(PostResolvePassNode {
                pipelines: Arc::clone(&self.pipelines),
                ldr_id,
                out_id,
            }),
            &[PassAccess::Read(ldr_id), PassAccess::Write(out_id)],
        );
        graph.mark_output(out_id);

        let compiled = graph.compile().expect("valid PBR RenderGraph");
        let mut ext = HashMap::new();
        ext.insert(out_id, target_view);
        if let Some(dv) = external_depth {
            ext.insert(depth_id, dv);
        }

        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("me-render-frame-encoder"),
        });
        graph.execute(&compiled, &self.gpu, &mut self.pool, &mut encoder, &ext);
        self.gpu.queue.submit(Some(encoder.finish()));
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
        self.render_composed_frame(scene, FrameTarget { color: &target.view, depth: None, size: [width, height], format: target.format }, canvas);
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
            },
        ))
    }
}
