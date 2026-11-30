use super::*;
use super::frame_debug_3d::FrameDebug3d;
use crate::local_lights::LocalLightPlan;
use crate::passes::{
    BloomPyramidPassNode, DrawPacket, ForwardPbrPassNode, PostResolvePassNode, SceneTextureViews,
    ShadowPassNode, SsaoBlurPassNode, SsaoPassNode, ToneMapPassNode,
};
use crate::pbr_resources::{
    FrameGlobals, GpuDrawObject, ShadowPassUniform, MAX_DRAWS, MAX_LOCAL_SHADOWS, SHADOW_SIZE_SW,
    LOCAL_SHADOW_SIZE_HW, LOCAL_SHADOW_SIZE_SW,
};
use crate::pipeline_asset::{AntiAliasingMode, UpscalingFilter};
use crate::extract::CameraClearFlags;
use me_base::Vec3;
use me_gpu::{PassAccess, RenderGraph, ResourceDesc};
use std::collections::HashMap;

impl SceneRenderer {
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

    pub(crate) fn render_urp(
        &mut self,
        scene: &ExtractedScene,
        target_view: &wgpu::TextureView,
        external_depth: Option<&wgpu::TextureView>,
        width: u32,
        height: u32,
        output_format: wgpu::TextureFormat,
    ) {
        self.render_urp_with_debug(scene, FrameTarget { color: target_view, depth: external_depth, size: [width, height], format: output_format }, None);
    }

    /// Encode the 3D graph for the selected viewport. A stopped session skips the entire submit.
    pub fn render_urp_with_debug(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, mut debug: Option<&mut dyn FrameDebug3d>) {
        if target.size.contains(&0) || debug.as_ref().is_some_and(|capture| capture.stopped()) {
            return;
        }
        let FrameTarget { color: target_view, depth: external_depth, size: [width, height], format: output_format } = target;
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

        let local_lights = LocalLightPlan::new(scene);
        let gpu_lights = local_lights.gpu_lights();
        let mut local_vps = [me_base::Mat4::IDENTITY.to_cols_array_2d(); MAX_LOCAL_SHADOWS];
        for (slot, vp) in local_lights.shadow_matrices.iter().enumerate() {
            let Some(vp) = vp else { continue };
            local_vps[slot] = vp.to_cols_array_2d();
            self.gpu.queue.write_buffer(
                &self.pipelines.local_shadow_vp_bufs[slot],
                0,
                bytemuck::bytes_of(&ShadowPassUniform { light_vp: local_vps[slot] }),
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
                gpu_lights.len() as u32,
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
                1.0 / if self.gpu.caps.is_software { LOCAL_SHADOW_SIZE_SW } else { LOCAL_SHADOW_SIZE_HW } as f32,
            ],
            local_shadow_vp: local_vps,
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
                    entity: d.entity,
                    mesh_id: d.mesh_id,
                    texture_layers: [d.metallic_roughness_model[3], d.emissive[3], d.tex_extra[0], d.tex_extra[1]].map(|layer| layer.round() as u32),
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

        if !gpu_lights.is_empty() {
            self.gpu.queue.write_buffer(&self.pipelines.lights_buf, 0, bytemuck::cast_slice(&gpu_lights));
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
        let mut graph = RenderGraph::with_context();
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
        let out_id = graph.import_external(tex_desc(width, height, output_format, target_view.texture().usage()));
        for (id, label) in [
            (shadow_id, "shadow_csm_depth"), (depth_id, "main_depth"), (hdr_id, "hdr_color"),
            (ssao_raw_id, "ssao_raw"), (ssao_id, "ssao_blurred"), (bloom_id, "bloom_mip0"),
            (ldr_id, "tonemapped_color"), (out_id, "viewport_color"),
        ] {
            graph.label_resource(id, label);
        }
        let mut ext = HashMap::new();
        ext.insert(out_id, target_view);
        if let Some(dv) = external_depth {
            ext.insert(depth_id, dv);
        }
        let mut import_view = |view: &wgpu::TextureView, label| {
            let tex = view.texture();
            let id = graph.import_external(tex_desc(tex.width(), tex.height(), tex.format(), tex.usage()));
            graph.label_resource(id, label);
            id
        };
        let mut shadow_access = vec![PassAccess::Write(shadow_id)];
        let mut forward_access = vec![PassAccess::Read(shadow_id), PassAccess::Write(depth_id), PassAccess::Write(hdr_id)];
        const LOCAL_DEPTH_LABELS: [&str; MAX_LOCAL_SHADOWS] = [
            "shadow_local_depth[0]", "shadow_local_depth[1]", "shadow_local_depth[2]", "shadow_local_depth[3]",
            "shadow_local_depth[4]", "shadow_local_depth[5]", "shadow_local_depth[6]", "shadow_local_depth[7]",
        ];
        let local_shadow_ids = std::array::from_fn(|slot| {
            local_lights.shadow_matrices[slot]?;
            let view = &self.pipelines.local_shadow_layer_views[slot];
            let id = import_view(view, LOCAL_DEPTH_LABELS[slot]);
            ext.insert(id, view);
            shadow_access.push(PassAccess::Write(id));
            forward_access.push(PassAccess::Read(id));
            Some(id)
        });
        let mut bloom_access = vec![PassAccess::Read(hdr_id), PassAccess::Write(bloom_id)];
        let mip_names = ["bloom_mip1", "bloom_mip2", "bloom_mip3", "bloom_mip4"];
        let mip_ids = std::array::from_fn(|index| {
            let view = &bloom_mip_views[index];
            let id = import_view(view, mip_names[index]);
            ext.insert(id, view);
            bloom_access.push(PassAccess::Write(id));
            id
        });

        graph.add_pass(
            Box::new(ShadowPassNode {
                pipelines: Arc::clone(&self.pipelines),
                views: views.clone(),
                mega: Arc::clone(&self.mega_buffer),
                draws: Arc::clone(&packets),
                shadow_id,
                sun_shadows: scene.dir_light.is_some(),
                local_shadow_ids,
            }),
            &shadow_access,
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
            &forward_access,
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
                mip_ids,
            }),
            &bloom_access,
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
        const ENCODER_LABEL: &str = "me-render-frame-encoder";
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some(ENCODER_LABEL),
        });
        if let Some(capture) = debug.as_deref_mut() {
            capture.graph_compiled(compiled.culled_pass_count);
            capture.begin_submit(ENCODER_LABEL);
        }
        graph.execute_with_context(&compiled, &self.gpu, &mut self.pool, &mut encoder, &ext, &mut debug);
        if let Some(capture) = debug {
            capture.end_submit(&mut encoder);
        }
        self.gpu.queue.submit(Some(encoder.finish()));
    }
}
