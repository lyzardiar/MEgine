use super::*;
use super::frame_debug_3d::{FrameDebug3d, begin_graph_submit};
use super::visibility::{Bounds, Frustum};
use crate::passes::{
    BloomPyramidPassNode, DrawPacket, ForwardPbrPassNode, PostResolvePassNode, SceneTextureViews,
    ShadowPassNode, SsaoBlurPassNode, SsaoPassNode, ToneMapPassNode,
};
use crate::pbr_resources::{
    FrameGlobals, GpuDrawObject, ShadowPassUniform, MAX_DRAWS,
    LocalShadowMatrices, SHADOW_SIZE_SW,
};
use crate::pipeline_asset::{AnisotropicMode, AntiAliasingMode, UpscalingFilter};
use crate::extract::CameraClearFlags;
use crate::frame_2d::{CanvasPaint, Frame2dStats};
#[cfg(feature = "vfx")]
use crate::particle_3d_frame::ParticleSubmission3D;
use crate::lod_group::{LodMeshIdentity, LodPlanResources, LodScenePreviewOverride, LodViewPlan, plan_view};
#[cfg(feature = "editor-gizmos")]
use crate::lod_draw_evidence::{GeometryCameraEvidence, GeometryColorDecision, GeometrySourceEvidence};
use me_base::Vec3;
use me_gpu::{PassAccess, RenderGraph, ResourceDesc};
use std::collections::HashMap;

const MAX_IDLE_BLOOM_BYTES: u64 = 8 << 20;

#[derive(Default)]
pub(super) struct UrpOutput {
    pub(super) linear_capture: bool,
    #[cfg(feature = "surface-shader")]
    pub(super) required_surface: Option<[u8; 32]>,
}

#[cfg(test)]
mod tests;

fn directional_shadow_size(scene: &ExtractedScene, software: bool) -> Option<u32> {
    if scene.debug_mode == crate::DebugViewMode::Overdraw || !scene.dir_light.is_some_and(|light| {
        light.cast_shadows && light.shadow_strength != Some(0.0) && light.shadow_distance != Some(0.0)
    }) {
        return None;
    }
    Some(if software { SHADOW_SIZE_SW } else { scene.pipeline.main_light_shadow_resolution.size() })
}

fn shadow_attachment(size: u32) -> ResourceDesc {
    ResourceDesc {
        width: size, height: size, format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        sample_count: 1,
    }
}

impl SceneRenderer {
    /// The 4096x4096 depth target required by a visible Scene or Game view is
    /// larger than the entire idle cache. Keep one only while it is in use,
    /// so a smaller Inspector pass does not evict it on every frame.
    pub fn prepare_viewport_shadows<'a>(&mut self, views: impl Iterator<Item = &'a ExtractedScene>) {
        if !self.reuse_viewport_attachments { return; }
        let size = views
            .filter(|view| view.has_3d_draws())
            .filter_map(|view| directional_shadow_size(view, self.gpu.caps.is_software))
            .max()
            .filter(|&size| size == 4096);
        self.pool.set_frame_attachment(size.map(shadow_attachment));
        self.shadow_cache.release_retired_sun_views(&self.pool);
    }

    fn material_sampler(&self, mode: AnisotropicMode) -> &wgpu::Sampler {
        if self.gpu.caps.is_software {
            return &self.textures.sampler;
        }
        let cached = match mode {
            AnisotropicMode::Disabled => &self.material_sampler_off,
            AnisotropicMode::PerTexture8x => &self.material_sampler_8x,
            AnisotropicMode::Forced16x => return &self.textures.sampler,
        };
        cached.get_or_init(|| self.gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-material-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: mode.clamp_count(),
            ..Default::default()
        }))
    }

    fn ensure_bloom_pyramid(&mut self, width: u32, height: u32) -> [wgpu::TextureView; 4] {
        let base = ((width / 2).max(16), (height / 2).max(16));
        if let Some(ref p) = self.bloom_pyramid
            && p.base_size == base
        {
            return p.views.clone();
        }
        let reuse = self.reuse_viewport_attachments && self.frame_2d.render_texture_label.is_none();
        let pyramid = if reuse && self.idle_bloom_pyramid.as_ref().is_some_and(|p| p.base_size == base) {
            self.idle_bloom_pyramid.take().expect("matching idle bloom pyramid")
        } else {
            let pyramid = self.create_bloom_pyramid(base);
            self.probe_bloom_allocations += pyramid.views.len() as u64;
            pyramid
        };
        let views = pyramid.views.clone();
        let previous = self.bloom_pyramid.replace(pyramid);
        if reuse {
            self.idle_bloom_pyramid = previous.filter(|pyramid| {
                let bytes = pyramid.views.iter().map(|view| {
                    let tex = view.texture();
                    u64::from(tex.width()) * u64::from(tex.height()) * 8
                }).sum::<u64>();
                bytes <= MAX_IDLE_BLOOM_BYTES
            });
        }
        views
    }

    fn create_bloom_pyramid(&self, base: (u32, u32)) -> BloomMipPyramid {
        let mut cw = base.0;
        let mut ch = base.1;
        let views = std::array::from_fn(|i| {
            cw = (cw / 2).max(4);
            ch = (ch / 2).max(4);
            let tex = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&format!("me-render-bloom-mip{}", i + 1)),
                size: wgpu::Extent3d { width: cw, height: ch, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            tex.create_view(&Default::default())
        });
        BloomMipPyramid { base_size: base, views }
    }

    /// Encode the 3D graph for the selected viewport. A stopped session skips the entire submit.
    pub fn render_urp_with_debug(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, debug: Option<&mut dyn FrameDebug3d>) {
        let _ = self.render_urp_frame(scene, target, None, debug);
    }

    /// Prepare this viewport's camera and selected submissions using the current resident meshes.
    pub fn build_lod_view_plan(&self, scene: &ExtractedScene, size: [u32; 2], preview: Option<LodScenePreviewOverride>) -> LodViewPlan {
        let resources = LodPlanResources { generation: Arc::clone(&self.frame_debug_resources), mesh_slots: self.meshes.len() };
        plan_view(scene, size, self.gpu.device.limits().max_texture_dimension_2d, resources, preview, |draw| {
            let id = draw.mesh_id;
            let valid = self.meshes.get(id as usize).is_some_and(|mesh| mesh.vertex_count > 0 && mesh.index_count >= 3);
            if !valid { return Some(crate::LodMemberIssueKind::MeshUnavailable); }
            #[cfg(all(feature = "anim", feature = "assets"))]
            { crate::lod_group::lod_skin_issue(scene, draw, self.mesh_skin_joint_count(id)) }
            #[cfg(not(all(feature = "anim", feature = "assets")))]
            { None }
        }, |id| self.lod_mesh_identity(id))
    }

    /// Replay prepared draws with their captured camera. Supply the matching scene snapshot for
    /// its lights, materials and skin poses. An invalid resource generation or target is rejected.
    pub fn render_urp_with_lod_plan(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, plan: &LodViewPlan, debug: Option<&mut dyn FrameDebug3d>) -> bool {
        self.render_urp_frame(scene, target, Some(plan), debug).is_ok()
    }

    pub(crate) fn render_urp_frame(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, plan: Option<&LodViewPlan>, debug: Option<&mut dyn FrameDebug3d>)
        -> Result<Option<crate::GeometryFrameStats>, ()>
    {
        self.render_urp_with_hud(scene, target, plan, debug, None)
    }

    pub(crate) fn render_urp_with_hud(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, plan: Option<&LodViewPlan>, debug: Option<&mut dyn FrameDebug3d>, hud: Option<(CanvasPaint<'_>, &mut Frame2dStats)>)
        -> Result<Option<crate::GeometryFrameStats>, ()>
    {
        #[cfg(feature = "surface-shader")]
        if self.surface_preview.is_some() { return Err(()); }
        if plan.is_some_and(|plan| plan.target_size() != target.size || !Arc::ptr_eq(&plan.resources.generation, &self.frame_debug_resources)) {
            return Err(());
        }
        if target.size.contains(&0) || plan.is_some_and(LodViewPlan::is_suspended) || debug.as_ref().is_some_and(|capture| capture.stopped()) {
            return Ok(None);
        }
        let auto_plan = (plan.is_none() && !scene.lod_groups.is_empty()).then(|| self.build_lod_view_plan(scene, target.size, None));
        Ok(self.encode_urp(scene, target, plan.or(auto_plan.as_ref()), debug, UrpOutput::default(), hud))
    }

    #[cfg(all(feature = "env-ibl", feature = "ron-format", not(target_arch = "wasm32")))]
    pub(crate) fn render_urp_probe(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>) {
        let plan = (!scene.lod_groups.is_empty()).then(|| self.build_lod_view_plan(scene, target.size, None));
        self.encode_urp(scene, target, plan.as_ref(), None, UrpOutput { linear_capture: true, ..Default::default() }, None);
    }

    fn lod_mesh_identity(&self, id: u32) -> LodMeshIdentity {
        // FNV-1a with explicit little-endian words gives stable values on all hosts.
        let mut hash = 0xcbf29ce484222325_u64;
        let mut update = |bytes: &[u8]| {
            for &byte in bytes { hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3); }
        };
        let meta = &self.mesh_meta[id as usize];
        if meta.is_builtin {
            update(b"builtin\0");
            update(meta.name.as_bytes());
        } else if let Some(path) = meta.source_path.as_deref().filter(|path| !path.is_empty()) {
            update(b"asset\0");
            for byte in path.bytes() { update(&[if byte == b'\\' { b'/' } else { byte }]); }
            update(b"\0");
            update(meta.name.as_bytes());
        } else {
            update(b"geometry\0");
            let mesh = &self.pick_meshes[id as usize];
            update(&(mesh.positions.len() as u64).to_le_bytes());
            for &position in &mesh.positions {
                for axis in position { update(&axis.to_bits().to_le_bytes()); }
            }
            for &index in &mesh.indices { update(&index.to_le_bytes()); }
        }
        LodMeshIdentity(hash)
    }

    pub(super) fn encode_urp(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, plan: Option<&LodViewPlan>, mut debug: Option<&mut dyn FrameDebug3d>, output: UrpOutput, hud: Option<(CanvasPaint<'_>, &mut Frame2dStats)>)
        -> Option<crate::GeometryFrameStats>
    {
        let FrameTarget { color: target_view, depth: external_depth, size: [width, height], format: output_format } = target;
        me_base::profile_function!();
        use crate::render_cpu_profile::{self, Phase};
        let prepare = Phase::UrpPrepare.enter();
        let linear_capture = output.linear_capture;
        #[cfg(feature = "surface-shader")]
        let needs_studio_environment = {
            if self.surface_preview.is_some() != output.required_surface.is_some() { return None; }
            output.required_surface.is_none()
        };
        #[cfg(not(feature = "surface-shader"))]
        let needs_studio_environment = true;
        if needs_studio_environment { self.textures.ensure_environment(&self.gpu); }
        let pipelines = Arc::clone(self.shared_pipelines());
        let urp = &scene.pipeline;
        let camera = plan.map_or(&scene.camera, |plan| &plan.camera);
        let reflection_probe = self.reflection_probe.as_ref().filter(|_| !linear_capture);
        let probe_view = reflection_probe.map_or(&self.textures.env_hdr_view, |resident| &resident.view);
        let [first_probe, extra_reflection_probes @ ..] = reflection_probe.map_or([[0.0; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES], |resident| resident.bounds);
        let solid_clear = camera.clear_flags == CameraClearFlags::SolidColor || !scene.env.background_enabled;
        let overdraw = scene.debug_mode == crate::DebugViewMode::Overdraw;
        let depth_view = scene.debug_mode == crate::DebugViewMode::Depth;
        let unfiltered_debug = overdraw || depth_view;
        #[cfg(feature = "surface-shader")]
        let mut surface_view = scene.surface_shaders.as_deref()
            .filter(|_| !unfiltered_debug && scene.debug_mode != crate::DebugViewMode::Wireframe)
            .map(|assignments| pipelines.forward.surfaces.view(assignments));
        let draws = plan.map_or_else(|| &scene.draws[..scene.draws.len().min(MAX_DRAWS)], LodViewPlan::draws);
        let draw_count = draws.len();
        // Keep a sampleable clear depth for the shared bindings and Frame Debugger.
        let sun_resolution = directional_shadow_size(scene, self.gpu.caps.is_software);
        let shadow_size = sun_resolution.unwrap_or(1);
        let dir_light = scene.dir_light.unwrap_or(crate::extract::ExtractedDirLight {
            source: None,
            cast_shadows: false,
            direction: Vec3::new(-0.4, -0.8, -0.4).normalize(),
            color: Vec3::new(1.0, 0.96, 0.88),
            intensity: if urp.fallback_directional_light { 3.0 } else { 0.0 },
            ..Default::default()
        });
        let msaa_4x = urp.anti_aliasing == AntiAliasingMode::Msaa4x
            && !unfiltered_debug
            && self.gpu.caps.supports_msaa_4x
            && !self.gpu.caps.is_software;
        let msaa_samples = if msaa_4x { 4 } else { 1 };
        let csm = sun_resolution.map(|size| super::csm::CsmPlan::build(camera, [width, height], dir_light.direction, urp.shadow_distance, dir_light.shadow_distance, size, draw_count)).unwrap_or_default();

        let local_lights = (!overdraw).then(|| crate::local_lights::LocalLightPlan::for_camera(scene, camera));
        let gpu_lights = local_lights.as_ref().map(|lights| lights.gpu_lights()).unwrap_or_default();
        const NO_LOCAL_SHADOWS: LocalShadowMatrices = [[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
        let local_shadow_matrices = local_lights.as_ref().map_or(&NO_LOCAL_SHADOWS, |lights| &lights.shadow_matrices);
        let mut local_vps = [[[[0.0; 4]; 4]; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
        let local_face_counts = std::array::from_fn(|slot| {
            let faces = &local_shadow_matrices[slot];
            let mut count = 0;
            for vp in faces.iter().map_while(Option::as_ref) {
                local_vps[slot][count] = vp.to_cols_array_2d();
                count += 1;
            }
            count
        });

        let view_proj_mat = plan.map_or_else(|| scene.frame_projection([width, height], None).view_proj(), |plan| plan.view_proj);
        #[cfg(feature = "vfx")]
        let particles = if unfiltered_debug || linear_capture { None } else {
            ParticleSubmission3D::prepare(&scene.particle_draws_3d, camera, view_proj_mat, &self.gpu,
                msaa_samples, &mut self.particle_pipelines_3d, &mut self.frame_2d.textures)
        };
        #[cfg(not(feature = "vfx"))]
        let particles: Option<()> = None;
        let geometry_evidence = debug.as_ref().is_some_and(|trace| trace.wants_geometry_evidence());
        #[cfg(feature = "editor-gizmos")]
        if let Some(trace) = debug.as_deref_mut().filter(|_| geometry_evidence) {
            let evidence = (camera.view.is_finite() && view_proj_mat.is_finite()).then(|| GeometryCameraEvidence {
                entity_bits: scene.active_camera.map(|entity| entity.to_bits()),
                projection: camera.projection,
                view: camera.view.to_cols_array(),
                view_projection: view_proj_mat.to_cols_array(),
            });
            trace.geometry_view(evidence, scene, plan);
        }
        let inv_view_proj_mat = view_proj_mat.inverse();

        let env = &scene.env;
        let srgb_to_lin = |c: f32| {
            let x = c.clamp(0.0, 1.0);
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        let fog_lin = [
            srgb_to_lin(env.fog_color[0]),
            srgb_to_lin(env.fog_color[1]),
            srgb_to_lin(env.fog_color[2]),
            if env.fog_enabled { env.fog_density.clamp(0.0, 0.5) } else { 0.0 },
        ];
        let clear_color = if solid_clear {
            camera.clear_color.map(|channel| channel.clamp(0.0, 1.0))
        } else if camera.clear_color[3] <= 0.0 || self.textures.has_custom_environment_hdr {
            // A loaded HDRI uses empty sky coverage. The studio fallback retains the camera clear.
            [0.0, 0.0, 0.0, 0.0]
        } else {
            camera.clear_color
        };
        let globals = FrameGlobals {
            view_proj: view_proj_mat.to_cols_array_2d(),
            inv_view_proj: inv_view_proj_mat.to_cols_array_2d(),
            light_vp: csm.light_vps[0],
            camera_pos: camera.position.extend(1.0).to_array(),
            dir_light_dir: dir_light.direction.extend(f32::from(sun_resolution.is_some())).to_array(),
            dir_light_color: dir_light.color.extend(dir_light.intensity).to_array(),
            fog_color: fog_lin,
            env_post: [
                env.exposure_ev.clamp(-6.0, 6.0),
                if env.bloom_enabled { env.bloom_intensity.clamp(0.0, 4.0) } else { 0.0 },
                env.bloom_threshold.clamp(0.05, 8.0),
                if env.ssao_enabled && urp.ssao_intensity > 0.0 { env.ssao_radius.clamp(0.0, 3.0) } else { 0.0 },
            ],
            amb_ibl: [
                env.ambient_intensity.clamp(0.0, 6.0),
                env.ibl_intensity.clamp(0.0, 6.0),
                1.0 / shadow_size as f32,
                env.sky_gain(),
            ],
            params: [
                gpu_lights.len() as u32,
                scene.debug_mode as u32,
                urp.tonemap_mode as u32,
                u32::from(output_format.is_srgb()) | (u32::from(msaa_4x) << 1) | (u32::from(!env.tone_mapping) << 2) | (u32::from(linear_capture) << 3)
                    | (reflection_probe.map_or(0, |resident| resident.count) << 4),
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
                {
                    #[cfg(feature = "vfx")]
                    { f32::from(particles.as_ref().is_some_and(ParticleSubmission3D::has_additive)) }
                    #[cfg(not(feature = "vfx"))]
                    { let _ = &particles; 0.0 }
                },
            ],
            local_shadow_vp: local_vps,
            clear_srgb: clear_color,
            csm_vp: [csm.light_vps[1], csm.light_vps[2], csm.light_vps[3]],
            csm_splits: csm.splits,
            cam_forward: csm.cam_forward,
            directional_shadow: [
                dir_light.shadow_strength.unwrap_or(1.0),
                dir_light.shadow_bias.unwrap_or(-1.0),
                dir_light.shadow_normal_bias.unwrap_or(-1.0),
                dir_light.shadow_distance.unwrap_or(0.0),
            ],
            reflection_probe: first_probe,
            extra_reflection_probes,
            // GLES cannot query the level count in the shader. Both views span their full mip chains.
            environment_mip_counts: [self.textures.env_hdr_texture.mip_level_count(), probe_view.texture().mip_level_count()],
            #[cfg(feature = "surface-shader")]
            surface_time: if scene.surface_time.is_finite() { scene.surface_time.max(0.0) } else { 0.0 },
            #[cfg(not(feature = "surface-shader"))]
            surface_time: 0.0,
            emissive_scale: env.emissive_scale,
        };
        self.gpu.queue.write_buffer(&pipelines.globals_buf, 0, bytemuck::bytes_of(&globals));

        let mut gpu_objs = std::mem::take(&mut self.scratch_gpu_objs);
        gpu_objs.clear();
        gpu_objs.reserve(draw_count);
        let mut packets = std::mem::take(&mut self.scratch_packets);
        packets.clear();
        packets.reserve(draw_count);
        let mesh_slots = plan.map_or(&self.meshes[..], |plan| &self.meshes[..plan.resources.mesh_slots]);
        #[cfg(all(feature = "anim", feature = "assets"))]
        self.skin_palette.begin_view();
        #[cfg(all(feature = "anim", feature = "assets"))]
        let preview = self.skin_meshes.begin_view(draws);
        let frustum = Frustum::camera(view_proj_mat, scene.debug_mode);
        let shadow_views = self.shadow_masks.begin_view(&csm.light_vps[..csm.cascade_count], local_shadow_matrices, draw_count);
        let (mut culled_meshes, mut culled_shadow_instances) = (0, 0);
        let individual_draws = geometry_evidence || debug.as_ref().is_some_and(|trace| trace.captures_draw_events());
        // Truncated frame-debugger replays must also be able to inspect the geometry behind an occluder.
        let hidden = (scene.debug_mode == crate::DebugViewMode::Lit && !individual_draws).then(|| {
            super::dynamic_occlusion::hidden_draws(draws, &self.mesh_meta, plan, camera.view, view_proj_mat, [width, height])
        });
        #[cfg(feature = "assets")]
        let (mut remaining_sections, texture_generation) = (MAX_DRAWS, self.project_texture_generation());
        for (draw_index, d) in draws.iter().enumerate() {
            #[cfg(feature = "assets")]
            if remaining_sections == 0 { break; }
            #[cfg(all(feature = "anim", feature = "assets"))]
            let (skin_info, skin_mesh) = self.skin_meshes.resolve(d, &scene.skin_matrices, &mut self.skin_palette);
            #[cfg(not(all(feature = "anim", feature = "assets")))]
            let (skin_info, skin_mesh): ([u32; 4], Option<me_gpu::resources::SkinMeshAllocation>) = ([0; 4], None);
            let Some(&mesh) = mesh_slots.get(d.mesh_id as usize) else { continue; };
            let lod = plan.and_then(|plan| plan.draw_source(d.entity));
            #[cfg(all(feature = "anim", feature = "assets"))]
            let animated = d.skin.is_some() || skin_mesh.is_some();
            #[cfg(not(all(feature = "anim", feature = "assets")))]
            let animated = skin_mesh.is_some();
            let bounds = Bounds::for_draw(self.pick_meshes.get(d.mesh_id as usize), d.model, animated);
            let color_visible = lod.map_or_else(|| frustum.intersects(bounds), |(_, visible)| visible)
                && !hidden.as_ref().is_some_and(|mask| mask.get(draw_index) == Some(&true));
            let cast_shadows = d.render_flags[2].round() as u8;
            culled_meshes += usize::from(!color_visible && cast_shadows != 3);
            let wire = self.wire_meshes.get(d.mesh_id as usize).copied().unwrap_or(MeshAllocation {
                vertex_offset_bytes: 0, vertex_count: 0, index_offset_bytes: 0, index_count: 0,
            });
            let mut caster_mask = None;
            #[cfg(feature = "assets")]
            let sections = self.model_materials.draw_sections(d, texture_generation, scene.preview_model_sections.as_ref(), &mut remaining_sections);
            #[cfg(not(feature = "assets"))]
            let sections = std::iter::once(());
            for _section in sections {
                #[cfg(feature = "assets")]
                let (d, (mesh, wire)) = _section.map_or((*d, (mesh, wire)), |section| (section.draw(*d), section.meshes(mesh, wire)));
                let transparent = d.is_transparent();
                let shadow_mask = if cast_shadows == 0 || transparent || shadow_views == 0 { 0 } else { *caster_mask.get_or_insert_with(|| {
                    // Only the resolved GPU pose can bound a caster. Draw-by-draw captures retain all skin submissions.
                    #[cfg(all(feature = "anim", feature = "assets"))]
                    let shadow_bounds = if skin_mesh.is_some() && !individual_draws {
                        self.mesh_meta.get(d.mesh_id as usize).and_then(|meta| meta.skin_bounds.as_ref())
                            .zip(self.skin_palette.resolved_matrices(skin_info))
                            .and_then(|(skin, palette)| skin.shadow_bounds(d.model, palette)).map(Bounds::from_pose)
                    } else { bounds };
                    #[cfg(not(all(feature = "anim", feature = "assets")))]
                    let shadow_bounds = bounds;
                    let mask = self.shadow_masks.mask(draw_index, shadow_bounds);
                    culled_shadow_instances += (shadow_views - mask.count_ones()) as usize;
                    mask
                }) };
                // Only captured draws need stable source slots. Keep off-camera casters in the shared buffer.
                if !individual_draws && shadow_mask == 0 && (!color_visible || cast_shadows == 3 || (depth_view && transparent)) {
                    continue;
                }
                let mut mr_model = d.metallic_roughness_model;
                #[cfg(feature = "assets")]
                { mr_model[3] = self.model_materials.resolve(d.mesh_id, mr_model[3]); }
                let obj_idx = gpu_objs.len() as u32;
                gpu_objs.push(GpuDrawObject {
                    model: d.model.to_cols_array_2d(),
                    base_color: d.base_color,
                    mr_model,
                    emissive: env.draw_emissive(d.emissive),
                    uv_st: d.uv_scale_offset,
                    flags: d.render_flags,
                    tex_extra: d.tex_extra,
                    skin_info,
                });
                #[cfg(feature = "editor-gizmos")]
                let geometry_source = geometry_evidence.then(|| GeometrySourceEvidence {
                    renderer_stable_id: lod.map(|(source, _)| source.member_stable_id).or(d.stable_id),
                    mesh_identity: lod.map_or_else(|| self.lod_mesh_identity(d.mesh_id), |(source, _)| source.mesh_identity).0,
                    index_sha256: {
                        let fingerprint = self.mesh_index_fingerprints[d.mesh_id as usize];
                        #[cfg(feature = "assets")]
                        let fingerprint = _section.map_or(fingerprint, |section| section.fingerprint);
                        fingerprint
                    },
                    color_decision: match (color_visible, cast_shadows, scene.debug_mode) {
                        (false, _, _) => GeometryColorDecision::OutsideFrustum,
                        (_, 3, _) => GeometryColorDecision::ShadowsOnly,
                        (_, _, crate::DebugViewMode::Wireframe) => GeometryColorDecision::WireframeOnly,
                        _ => GeometryColorDecision::Eligible,
                    },
                    cast_shadows,
                });
                packets.push(DrawPacket {
                    obj_idx,
                    entity: d.entity,
                    mesh_id: d.mesh_id,
                    surface_pipeline: {
                        #[cfg(feature = "surface-shader")]
                        {
                            surface_view.as_mut().filter(|_| color_visible && cast_shadows != 3).and_then(|view| {
                                use crate::pbr_resources::ForwardMode;
                                let mode = if transparent { ForwardMode::Transparent } else {
                                    ForwardMode::opaque(d.tex_extra[3] > 0.5, msaa_4x && d.tex_extra[2] > 0.001)
                                };
                                view.packet(&self.gpu, &pipelines.forward, d.entity, msaa_4x, mode, skin_mesh.is_some())
                            })
                        }
                        #[cfg(not(feature = "surface-shader"))]
                        { None }
                    },
                    texture_layers: if individual_draws {
                        [mr_model[3], d.emissive[3], d.tex_extra[0], d.tex_extra[1]].map(|layer| layer.round() as u32)
                    } else { [0; 4] },
                    mesh,
                    wire,
                    skin_mesh,
                    skin_info,
                    cast_shadows,
                    shadow_mask,
                    double_sided: d.tex_extra[3] > 0.5,
                    alpha_cutout: d.tex_extra[2] > 0.001,
                    transparent,
                    instanceable: {
                        #[cfg(feature = "assets")]
                        let single_section = _section.is_none();
                        #[cfg(not(feature = "assets"))]
                        let single_section = true;
                        #[cfg(all(feature = "anim", feature = "assets"))]
                        { single_section && !individual_draws && d.skin.is_none() && skin_mesh.is_none() && !transparent }
                        #[cfg(not(all(feature = "anim", feature = "assets")))]
                        { single_section && !individual_draws && skin_mesh.is_none() && !transparent }
                    },
                    color_visible,
                    lod_source: lod.map(|(source, _)| source),
                    #[cfg(feature = "editor-gizmos")]
                    geometry_source,
                });
            }
        }
        #[cfg(feature = "surface-shader")]
        let surface_pipelines = surface_view.map(|view| view.into_pipelines()).unwrap_or_default();
        #[cfg(not(feature = "surface-shader"))]
        let surface_pipelines = Vec::new();
        #[cfg(feature = "surface-shader")]
        if let Some(key) = output.required_surface
            && !super::surface_preview::uses_requested_surface(scene, &packets, surface_pipelines.len(), key)
        {
            self.scratch_gpu_objs = gpu_objs;
            packets.clear();
            self.scratch_packets = packets;
            return None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let mut forward_prewarm = if prepare.is_active() && render_cpu_profile::wants_forward_prewarm()
            && !debug.as_ref().is_some_and(|capture| capture.captures_draw_events()) {
            crate::passes::ForwardPrewarm::start(&self.gpu, &pipelines, &packets, msaa_4x, scene.debug_mode)
        } else { None };
        #[cfg(all(feature = "anim", feature = "assets"))]
        {
            self.skin_meshes.finish_view(preview);
            self.skin_palette.upload(&self.gpu);
        }
        if !gpu_objs.is_empty() {
            self.gpu.queue.write_buffer(&pipelines.objects_buf, 0, bytemuck::cast_slice(&gpu_objs));
        }

        if !gpu_lights.is_empty() {
            self.gpu.queue.write_buffer(&pipelines.lights_buf, 0, bytemuck::cast_slice(&gpu_lights));
        }

        let views = SceneTextureViews {
            albedo: self.textures.albedo_view.clone(),
            normal: self.textures.normal_view.clone(),
            orm: self.textures.orm_view.clone(),
            emissive: self.textures.emissive_view.clone(),
            env_hdr: self.textures.env_hdr_view.clone(),
            reflection_probe: probe_view.clone(),
            material_sampler: self.material_sampler(urp.anisotropic_filtering).clone(),
        };
        // A sun-only viewport does not import or write any persistent local layer.
        let sun_only_history = self.reuse_viewport_attachments && local_face_counts.iter().all(|&count| count == 0);
        let reuse = if individual_draws || shadow_views == 0 {
            self.shadow_cache.invalidate();
            Default::default()
        } else {
            self.shadow_cache.history(sun_only_history).prepare(&packets, &gpu_objs, &csm, local_shadow_matrices, &self.material_layers,
                self.textures.albedo_count(), urp.anisotropic_filtering)
        };
        // A retained face keeps both its depth tile and its projection.
        for (slot, &count) in local_face_counts.iter().enumerate() {
            for face in 0..count {
                if reuse.local_faces[slot] & (1 << face) != 0 { continue; }
                let vp = ShadowPassUniform { light_vp: local_vps[slot][face] };
                self.gpu.queue.write_buffer(&pipelines.local_shadow_vp_bufs[slot][face], 0, bytemuck::bytes_of(&vp));
            }
        }
        let indirect = if !individual_draws && scene.debug_mode == crate::DebugViewMode::Lit
            && packets.len() >= crate::passes::IndexedMeshIndirect::MIN_PACKETS
            && self.mega_buffer.initialized_cooked_vertex_prefix_bytes() != 0 && self.mega_buffer.initialized_index_prefix_bytes() != 0 {
            self.geometry_indirect.get_or_init(|| crate::passes::IndexedMeshIndirect::for_gpu(&self.gpu)).clone()
        } else { None };
        let packets_arc = Arc::new(packets);
        let mut graph = RenderGraph::with_context();
        let tex_desc = |w, h, format, usage| ResourceDesc { width: w, height: h, format, usage, sample_count: 1 };
        let half_w = (width / 2).max(16);
        let half_h = (height / 2).max(16);
        let (ao_w, ao_h) = if urp.ssao_full_resolution && !self.gpu.caps.is_software {
            (width.max(16), height.max(16))
        } else {
            (half_w, half_h)
        };

        let shadow_id = graph.create_transient(shadow_attachment(shadow_size));
        let depth_desc = tex_desc(
            width, height, wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth_id = if external_depth.is_some() { graph.import_external(depth_desc) } else { graph.create_transient(depth_desc) };
        let color_usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
        let hdr_id = graph.create_transient(tex_desc(
            width, height, wgpu::TextureFormat::Rgba16Float,
            color_usage,
        ));
        let (hdr_ms_id, depth_ms_id) = if msaa_4x {
            let hm = graph.create_transient(ResourceDesc {
                width, height, format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT, sample_count: 4,
            });
            let dm = graph.create_transient(ResourceDesc {
                width, height, format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, sample_count: 4,
            });
            graph.label_resource(hm, "hdr_color_msaa");
            graph.label_resource(dm, "main_depth_msaa");
            (Some(hm), Some(dm))
        } else {
            (None, None)
        };
        let ao_desc = || tex_desc(
            ao_w, ao_h, wgpu::TextureFormat::Rgba16Float,
            color_usage,
        );
        let ssao_raw_id = graph.create_transient(ao_desc());
        let ssao_id = graph.create_transient(ao_desc());
        // Match fs_tonemap's intensity cutoff. An unused binding can alias HDR without a mip chain.
        let bloom_active = !unfiltered_debug && globals.env_post[1] > 0.001;
        let bloom_id = if !bloom_active { hdr_id } else {
            let id = graph.create_transient(tex_desc(half_w, half_h, wgpu::TextureFormat::Rgba16Float, color_usage));
            graph.label_resource(id, "bloom_mip0");
            id
        };
        let out_id = graph.import_external(tex_desc(width, height, output_format, target_view.texture().usage()));
        let ldr_id = if linear_capture { out_id } else { graph.create_transient(tex_desc(
            width, height, wgpu::TextureFormat::Rgba16Float,
            color_usage,
        )) };
        for (id, label) in [
            (shadow_id, "shadow_csm_depth"), (depth_id, "main_depth"), (hdr_id, "hdr_color"),
            (ssao_raw_id, "ssao_raw"), (ssao_id, "ssao_blurred"),
            (ldr_id, "tonemapped_color"), (out_id, "viewport_color"),
        ] {
            graph.label_resource(id, label);
        }
        let mut ext = HashMap::with_capacity(2 + MAX_LOCAL_SHADOWS + 4);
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
        if let (Some(hm), Some(dm)) = (hdr_ms_id, depth_ms_id) {
            forward_access.push(PassAccess::Write(hm));
            forward_access.push(PassAccess::Write(dm));
        }
        const LOCAL_DEPTH_LABELS: [&str; MAX_LOCAL_SHADOWS] = [
            "shadow_local_depth[0]", "shadow_local_depth[1]", "shadow_local_depth[2]", "shadow_local_depth[3]",
            "shadow_local_depth[4]", "shadow_local_depth[5]", "shadow_local_depth[6]", "shadow_local_depth[7]",
        ];
        let local_shadow_ids = std::array::from_fn(|slot| {
            if local_face_counts[slot] == 0 { return None; }
            let view = &pipelines.local_shadow_layer_views[slot];
            let id = import_view(view, LOCAL_DEPTH_LABELS[slot]);
            ext.insert(id, view);
            let retained = reuse.local_faces[slot].count_ones() as usize;
            if retained < local_face_counts[slot] {
                if retained != 0 { shadow_access.push(PassAccess::Read(id)); }
                shadow_access.push(PassAccess::Write(id));
            }
            forward_access.push(PassAccess::Read(id));
            Some(id)
        });
        // Keep the bound count texture separate from effects that filter or re-expose it.
        let bloom_mip_views = bloom_active.then(|| self.ensure_bloom_pyramid(width, height));
        let bloom = bloom_mip_views.as_ref().map(|views| {
            let mut access = vec![PassAccess::Read(hdr_id), PassAccess::Write(bloom_id)];
            let names = ["bloom_mip1", "bloom_mip2", "bloom_mip3", "bloom_mip4"];
            let ids = std::array::from_fn(|index| {
                let view = &views[index];
                let id = import_view(view, names[index]);
                ext.insert(id, view);
                access.push(PassAccess::Write(id));
                id
            });
            (ids, access)
        });

        let counters = Arc::new(crate::passes::GeometryCounters::default());
        graph.add_pass(
            Box::new(ShadowPassNode {
                counters: Arc::clone(&counters),
                indirect: indirect.clone(),
                pipelines: Arc::clone(&pipelines),
                bind_group_cache: Arc::clone(&self.bind_group_cache),
                views: views.clone(),
                mega: Arc::clone(&self.mega_buffer),
                #[cfg(all(feature = "anim", feature = "assets"))]
                skin_palette: self.skin_palette.buffer.clone(),
                #[cfg(not(all(feature = "anim", feature = "assets")))]
                skin_palette: self.identity_skin_palette.clone(),
                draws: Arc::clone(&packets_arc),
                shadow_id,
                reuse,
                cascade_count: csm.cascade_count,
                dir_shadow_vps: csm.light_vps,
                shadow_size,
                local_shadow_ids,
                local_face_counts,
            }),
            &shadow_access,
        );
        #[cfg(not(target_arch = "wasm32"))]
        let deferred = forward_prewarm.take_if(|_| render_cpu_profile::join_at_forward()).map(crate::passes::ForwardPrewarm::defer);
        let forward_node = |node: ForwardPbrPassNode| -> Box<dyn me_gpu::RenderNode<_>> {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(worker) = &deferred { return Box::new(worker.wrap(node)); }
            Box::new(node)
        };
        graph.add_pass(
            forward_node(ForwardPbrPassNode {
                indirect: indirect.clone(),
                surface_pipelines,
                pipelines: Arc::clone(&pipelines),
                bind_group_cache: Arc::clone(&self.bind_group_cache),
                views: views.clone(),
                mega: Arc::clone(&self.mega_buffer),
                #[cfg(all(feature = "anim", feature = "assets"))]
                skin_palette: self.skin_palette.buffer.clone(),
                #[cfg(not(all(feature = "anim", feature = "assets")))]
                skin_palette: self.identity_skin_palette.clone(),
                draws: Arc::clone(&packets_arc),
                #[cfg(feature = "vfx")]
                particles,
                shadow_id,
                depth_id,
                hdr_id,
                hdr_ms_id,
                depth_ms_id,
                clear: if depth_view { [1.0; 4] } else if solid_clear || overdraw { [0.0; 4] } else { clear_color },
                debug_mode: scene.debug_mode as u32,
                counters: Arc::clone(&counters),
            }),
            &forward_access,
        );
        graph.add_pass(
            Box::new(SsaoPassNode {
                pipelines: Arc::clone(&pipelines),
                bind_group_cache: Arc::clone(&self.bind_group_cache),
                depth_id,
                ssao_raw_id,
                coverage_only: false,
            }),
            &[PassAccess::Read(depth_id), PassAccess::Write(ssao_raw_id)],
        );
        graph.add_pass(
            Box::new(SsaoBlurPassNode {
                pipelines: Arc::clone(&pipelines),
                bind_group_cache: Arc::clone(&self.bind_group_cache),
                ssao_raw_id,
                ssao_id,
            }),
            &[PassAccess::Read(ssao_raw_id), PassAccess::Write(ssao_id)],
        );
        if let Some((mip_ids, access)) = bloom {
            graph.add_pass(
                Box::new(BloomPyramidPassNode {
                    pipelines: Arc::clone(&pipelines),
                    bind_group_cache: Arc::clone(&self.bind_group_cache),
                    env_hdr_view: views.env_hdr.clone(),
                    hdr_id,
                    bloom_out_id: bloom_id,
                    mip_ids,
                }),
                &access,
            );
        }
        // Atmosphere fog still needs depth coverage when occlusion is disabled.
        // Keeping both SSAO producers disconnected lets the graph cull them.
        const fn tonemap_inputs(ao: &'static str) -> [[&'static str; 7]; 2] {
            [
                ["hdr_color", "linear sampler", "frame globals", "environment HDR", "environment sampler", "hdr_color", ao],
                ["hdr_color", "linear sampler", "frame globals", "environment HDR", "environment sampler", "bloom_mip0", ao],
            ]
        }
        const AO: [[&str; 7]; 2] = tonemap_inputs("ssao_blurred");
        const FOG: [[&str; 7]; 2] = tonemap_inputs("depth_coverage");
        const UNUSED: [[&str; 7]; 2] = tonemap_inputs("hdr_color");
        let (ssao_input, bindings) = if !unfiltered_debug && globals.env_post[3] > 0.001 {
            (ssao_id, &AO)
        } else if !unfiltered_debug && fog_lin[3] > 0.0001 {
            let coverage = graph.create_transient(ao_desc());
            graph.label_resource(coverage, "depth_coverage");
            graph.add_pass(
                Box::new(SsaoPassNode {
                    pipelines: Arc::clone(&pipelines),
                    bind_group_cache: Arc::clone(&self.bind_group_cache),
                    depth_id,
                    ssao_raw_id: coverage,
                    coverage_only: true,
                }),
                &[PassAccess::Read(depth_id), PassAccess::Write(coverage)],
            );
            (coverage, &FOG)
        } else {
            // Neither occlusion nor atmospheric fog reads the SSAO channels.
            (hdr_id, &UNUSED)
        };
        let mut tonemap_access = vec![PassAccess::Read(hdr_id)];
        if bloom_id != hdr_id { tonemap_access.push(PassAccess::Read(bloom_id)); }
        if ssao_input != hdr_id { tonemap_access.push(PassAccess::Read(ssao_input)); }
        tonemap_access.push(PassAccess::Write(ldr_id));
        graph.add_pass(
            Box::new(ToneMapPassNode {
                pipelines: Arc::clone(&pipelines),
                bind_group_cache: Arc::clone(&self.bind_group_cache),
                env_hdr_view: views.env_hdr,
                hdr_id,
                bloom_id,
                ssao_input,
                texture_bindings: &bindings[usize::from(bloom_active)],
                out_id: ldr_id,
            }),
            &tonemap_access,
        );
        if !linear_capture {
            graph.add_pass(
                Box::new(PostResolvePassNode {
                    pipelines: Arc::clone(&pipelines),
                    bind_group_cache: Arc::clone(&self.bind_group_cache),
                    ldr_id,
                    out_id,
                    output_format,
                }),
                &[PassAccess::Read(ldr_id), PassAccess::Write(out_id)],
            );
        }
        graph.mark_output(out_id);

        let compiled = graph.compile().expect("valid PBR RenderGraph");
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(worker) = forward_prewarm { worker.join(); }
        drop(prepare);
        let encode = Phase::UrpEncode.enter();
        if encode.is_active() { render_cpu_profile::poll_before_urp_encode(&self.gpu.device); }
        const ENCODER_LABEL: &str = "me-render-frame-encoder";
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: self.frame_2d.render_texture_label.as_deref().or(Some(ENCODER_LABEL)),
        });
        begin_graph_submit(&mut debug, ENCODER_LABEL, &graph, &compiled);
        let allocations_before = encode.is_active().then(|| self.pool.probe_allocations());
        graph.execute_with_context(&compiled, &self.gpu, &mut self.pool, &mut encoder, &ext, &mut debug);
        // A stopped or culled graph can skip Forward. Propagate worker errors before submitting.
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(worker) = deferred { worker.join(); }
        if let Some(before) = allocations_before {
            render_cpu_profile::record_urp_transient_allocations(self.pool.probe_allocations() - before);
        }
        if let Some(capture) = debug.as_deref_mut() {
            capture.end_submit(&mut encoder);
        }
        drop(encode);
        // All passes use disjoint ranges of this renderer's buffer. The queue orders
        // this upload before the current submission and after previous camera submissions.
        if let Some(indirect) = indirect { Phase::IndirectUpload.measure(|| indirect.upload(&self.gpu.queue)); }
        let submission = if let Some((canvas, stats)) = hud {
            // PostResolve has finished. The HUD pass still loads and stores the resolved color.
            (stats.overlay, stats.canvas_effects) = self.frame_2d.paint_canvas(&self.gpu, &mut encoder, &target, canvas, &mut None);
            render_cpu_profile::Submission::Combined
        } else { render_cpu_profile::Submission::Urp };
        render_cpu_profile::submit(&self.gpu.queue, encoder, submission);
        let _cleanup = Phase::UrpCleanup.enter();
        if debug.as_ref().is_some_and(|trace| trace.stopped()) || counters.forward.get().is_none() || counters.shadow.get().is_none() {
            self.shadow_cache.invalidate();
        } else {
            self.shadow_cache.finish(sun_only_history, &compiled, &self.pool, shadow_id, &ext);
        }
        drop(graph);
        self.scratch_gpu_objs = gpu_objs;
        if let Ok(mut recovered) = Arc::try_unwrap(packets_arc) {
            recovered.clear();
            self.scratch_packets = recovered;
        }
        let (shadow, reused) = counters.shadow.get()?;
        counters.forward.get().map(|forward| crate::GeometryFrameStats {
            mesh_draws: forward.draws,
            mesh_mdi_calls: forward.mdi_calls,
            mesh_mdi_draws: forward.mdi_draws,
            mesh_instances: forward.instances,
            mesh_triangles: forward.triangles,
            culled_meshes,
            shadow_draws: shadow.draws,
            shadow_mdi_calls: shadow.mdi_calls,
            shadow_mdi_draws: shadow.mdi_draws,
            shadow_instances: shadow.instances,
            culled_shadow_instances,
            reused_shadow_views: *reused,
            local_lights_uploaded: gpu_lights.len(),
            resolved_msaa_depth: msaa_4x && external_depth.is_some(),
        })
    }
}
