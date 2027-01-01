use super::*;
use super::frame_debug_3d::{FrameDebug3d, begin_graph_submit};
use super::visibility::{Bounds, Frustum};
use crate::passes::{
    BloomPyramidPassNode, DecalPassNode, DofPassNode, DrawPacket, ForwardPbrPassNode,
    ForwardTransparentPassNode, MotionBlurPassNode, PostResolvePassNode, SceneTextureViews,
    ShadowPassNode, SsaoBlurPassNode, SsaoPassNode, SsrPassNode, TaaPassNode, ToneMapPassNode,
    VolumetricFogPassNode, WaterPassNode, WboitPassNode,
};
use crate::pbr_resources::{
    FrameGlobals, ShadowPassUniform, LOCAL_SHADOW_FACES, MAX_CSM_CASCADES, MAX_DRAWS,
    MAX_LOCAL_SHADOWS, LocalShadowMatrices, SHADOW_SIZE_SW,
};
use crate::pipeline_asset::{AnisotropicMode, AntiAliasingMode, UpscalingFilter};
use crate::extract::CameraClearFlags;
use crate::frame_2d::{CanvasPaint, Frame2dStats};
#[cfg(feature = "vfx")]
use crate::particle_3d_frame::ParticleSubmission3D;
use crate::lod_group::{LodMeshIdentity, LodPlanResources, LodScenePreviewOverride, LodViewPlan, plan_view};
#[cfg(feature = "editor-gizmos")]
use crate::lod_draw_evidence::GeometryCameraEvidence;
use me_base::Vec3;
use me_gpu::{PassAccess, RenderGraph, ResourceDesc};
use std::collections::HashMap;

mod graph;
mod packets;

const MAX_IDLE_BLOOM_BYTES: u64 = 8 << 20;

#[derive(Default)]
pub(super) struct UrpOutput {
    pub(super) linear_capture: bool,
    #[cfg(feature = "surface-shader")]
    pub(super) required_surface: Option<[u8; 32]>,
}

#[cfg(test)]
mod tests;

pub(super) fn should_split_for_mid(
    decals_active: bool,
    waters_active: bool,
    wboit_active: bool,
    custom_mid_active: bool,
) -> bool {
    decals_active || waters_active || wboit_active || custom_mid_active
}

#[cfg(any(test, feature = "vfx", feature = "surface-shader"))]
pub(super) fn use_transparent_msaa(msaa_4x: bool, split_for_mid: bool) -> bool {
    msaa_4x && !split_for_mid
}

fn directional_shadow_size(scene: &ExtractedScene, software: bool) -> Option<u32> {
    if scene.debug_mode == crate::DebugViewMode::Overdraw || !scene.dir_light.is_some_and(|light| {
        light.cast_shadows && light.shadow_strength != Some(0.0) && light.shadow_distance != Some(0.0) && scene.target_layers_3d(light.source) != 0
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

pub(super) fn compute_lod_mesh_identity(meta: &MeshMetadata, mesh: &crate::gizmo::PickMeshData) -> LodMeshIdentity {
    // FNV-1a with explicit little-endian words gives stable values on all hosts.
    let mut hash = 0xcbf29ce484222325_u64;
    let mut update = |bytes: &[u8]| {
        for &byte in bytes { hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3); }
    };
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
        update(&(mesh.positions.len() as u64).to_le_bytes());
        for &position in &mesh.positions {
            for axis in position { update(&axis.to_bits().to_le_bytes()); }
        }
        for &index in &mesh.indices { update(&index.to_le_bytes()); }
    }
    LodMeshIdentity(hash)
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
        cached.get_or_init(|| self.textures.sampler_for(&self.gpu, crate::textures::material_sampler_key(mode)))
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
        self.render_urp_probe_face(scene, target);
    }

    pub(crate) fn render_urp_probe_face(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>) {
        let plan = (!scene.lod_groups.is_empty()).then(|| self.build_lod_view_plan(scene, target.size, None));
        self.encode_urp(scene, target, plan.as_ref(), None, UrpOutput { linear_capture: true, ..Default::default() }, None);
    }

    fn lod_mesh_identity(&self, id: u32) -> LodMeshIdentity {
        self.lod_mesh_identities[id as usize]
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
        let probe_view = reflection_probe.map_or(&self.textures.env_hdr_view, |resident| &resident.view).clone();
        let [first_probe, extra_reflection_probes @ ..] = reflection_probe.map_or([[0.0; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES], |resident| resident.bounds);
        let (reflection_probe_boxes_min, reflection_probe_boxes_max) = match reflection_probe {
            Some(resident) => self.realtime_probes.probe_boxes(&scene.reflection_probes, &resident.band_for_slot),
            None => (
                [[0.0; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES],
                [[0.0; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES],
            ),
        };
        let solid_clear = camera.clear_flags == CameraClearFlags::SolidColor || !scene.env.background_enabled;
        let overdraw = scene.debug_mode == crate::DebugViewMode::Overdraw;
        let depth_view = scene.debug_mode == crate::DebugViewMode::Depth;
        let unfiltered_debug = overdraw || depth_view;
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
        let sun_layers = scene.target_layers_3d(dir_light.source);
        let env = scene.effective_env();
        let env = &env;
        let allow_custom_passes = !linear_capture && scene.debug_mode == crate::DebugViewMode::Lit;
        let snap = |point| {
            if allow_custom_passes { self.custom_passes.snapshot_for(point) } else { Vec::new() }
        };
        let custom_before_opaque = snap(crate::RenderPassInjectionPoint::BeforeOpaque);
        let custom_after_opaque = snap(crate::RenderPassInjectionPoint::AfterOpaque);
        let custom_before_transparent = snap(crate::RenderPassInjectionPoint::BeforeTransparent);
        let custom_after_transparent = snap(crate::RenderPassInjectionPoint::AfterTransparent);
        let custom_before_post = snap(crate::RenderPassInjectionPoint::BeforePostProcess);
        let custom_after_post = snap(crate::RenderPassInjectionPoint::AfterPostProcess);
        let is_gl = self.gpu.caps.backend == wgpu::Backend::Gl;
        let is_perspective = matches!(camera.projection, crate::extract::CameraProjection::Perspective { .. });
        let decals_active = !unfiltered_debug && !linear_capture && scene.debug_mode != crate::DebugViewMode::Wireframe
            && !is_gl && scene.decals.iter().any(|decal| scene.target_layers_3d(Some(decal.entity)) != 0);
        let ssr_active = env.ssr.is_active() && !unfiltered_debug && !linear_capture
            && scene.debug_mode == crate::DebugViewMode::Lit && !is_gl && is_perspective;
        let vol_fog_active = env.volumetric_fog.is_active() && !unfiltered_debug && !linear_capture
            && scene.debug_mode == crate::DebugViewMode::Lit && !is_gl && is_perspective;
        let taa_active = urp.anti_aliasing == AntiAliasingMode::Taa && !unfiltered_debug && !linear_capture
            && scene.debug_mode == crate::DebugViewMode::Lit && !is_gl && is_perspective;
        let internal_size = taa_state::compute_internal_size([width, height], urp.render_scale, taa_active);
        let [iw, ih] = internal_size;
        let waters_active = allow_custom_passes && !scene.water_surfaces.is_empty();
        let wboit_requested = allow_custom_passes
            && env.transparency_mode == crate::TransparencyMode::WeightedBlendedOit
            && !is_gl;
        let custom_mid_active = !custom_after_opaque.is_empty() || !custom_before_transparent.is_empty();
        let split_for_mid = should_split_for_mid(decals_active, waters_active, wboit_requested, custom_mid_active) || ssr_active;
        let msaa_4x = urp.anti_aliasing == AntiAliasingMode::Msaa4x
            && !unfiltered_debug
            && custom_before_opaque.is_empty()
            && self.gpu.caps.supports_msaa_4x
            && !self.gpu.caps.is_software
            && (!(decals_active || ssr_active) || self.gpu.adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::MULTISAMPLED_SHADING));
        // Mid-frame passes resolve opaque samples before the single-sample transparent pass.
        #[cfg(any(feature = "vfx", feature = "surface-shader"))]
        let transparent_msaa = use_transparent_msaa(msaa_4x, split_for_mid);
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

        let fp = plan.is_none().then(|| scene.frame_projection([width, height], None));
        let unjittered_view_proj_mat = plan.map_or_else(|| fp.as_ref().expect("frame proj").view_proj(), |plan| plan.view_proj);
        let taa_slot = (taa_active && !is_gl).then(|| {
            self.taa_history.resolve_slot(&self.gpu.device, (scene.active_camera, [width, height]), internal_size, scene.camera_cut || linear_capture)
        });
        let view_proj_mat = if let Some(ref slot) = taa_slot {
            let [jx, jy] = slot.curr_jitter_ndc;
            if let Some(ref fp) = fp {
                taa_state::apply_projection_jitter(fp.projection, jx, jy) * fp.view
            } else {
                let proj = camera.projection_for_target(width, height);
                taa_state::apply_projection_jitter(proj, jx, jy) * camera.view
            }
        } else {
            unjittered_view_proj_mat
        };
        #[cfg(feature = "vfx")]
        let particles = if unfiltered_debug || linear_capture { None } else {
            ParticleSubmission3D::prepare(&scene.particle_draws_3d, camera, view_proj_mat, &self.gpu,
                if transparent_msaa { 4 } else { 1 }, &mut self.particle_pipelines_3d, &mut self.frame_2d.textures)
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

        let srgb_to_lin = |c: f32| {
            let x = c.clamp(0.0, 1.0);
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        let fog_lin = [
            srgb_to_lin(env.fog_color[0]),
            srgb_to_lin(env.fog_color[1]),
            srgb_to_lin(env.fog_color[2]),
            if env.fog_enabled && !vol_fog_active { env.fog_density.clamp(0.0, 0.5) } else { 0.0 },
        ];
        let clear_color = if solid_clear {
            camera.clear_color.map(|channel| channel.clamp(0.0, 1.0))
        } else if camera.clear_color[3] <= 0.0 || self.textures.has_custom_environment_hdr {
            // A loaded HDRI uses empty sky coverage. The studio fallback retains the camera clear.
            [0.0, 0.0, 0.0, 0.0]
        } else {
            camera.clear_color
        };
        let cam_row2 = camera.view.row(2);
        let cam_fwd = Vec3::new(-cam_row2.x, -cam_row2.y, -cam_row2.z).normalize_or_zero();
        let cam_fwd = if cam_fwd.length_squared() < 1e-4 { Vec3::NEG_Z } else { cam_fwd };
        let dof_active = !unfiltered_debug && !linear_capture && env.dof.is_active();
        let motion_blur_active = !unfiltered_debug && !linear_capture && env.motion_blur.is_active();
        let cg_allow = !unfiltered_debug && !linear_capture;
        let cg_uniforms = env.color_grading.gpu_uniforms_with_active(cg_allow);
        let vig_aspect = width as f32 / height.max(1) as f32;
        let prev_view_proj_mat = PrevCameraState::resolve(
            &mut self.prev_cameras,
            (scene.active_camera, [width, height]),
            camera.position,
            cam_fwd,
            unjittered_view_proj_mat,
            scene.camera_cut || linear_capture,
            !linear_capture && !unfiltered_debug,
        );
        let (sky_params, sky_zenith, sky_horizon, sky_ground) = env.procedural_sky.to_gpu_uniforms();
        let (wind_params, wind_extra) = env.foliage_wind.to_gpu_uniforms();
        let surface_time = if scene.surface_time.is_finite() { scene.surface_time.max(0.0) } else { 0.0 };
        let shadow_wind_extra = [wind_extra[0], surface_time, 0.0, 0.0];
        let proj_for_cluster = camera.projection_for_target(width, height);
        let cluster_nf = crate::clustered_lights::extract_perspective_near_far(proj_for_cluster);
        let cluster_backend = crate::clustered_lights::ClusteredLightBackend::select(&self.gpu, urp.clustered_lighting);
        let cluster_active = !overdraw
            && gpu_lights.len() > crate::clustered_lights::CLUSTER_MIN_LIGHTS
            && cluster_backend != crate::clustered_lights::ClusteredLightBackend::Disabled
            && cluster_nf.is_some();
        let (cluster_params_0, cluster_params_1) = if let (true, Some((near, far))) = (cluster_active, cluster_nf) {
            let (log_z_scale, log_z_bias) = crate::clustered_lights::cluster_log_z_params(near, far);
            (
                [1.0 / iw.max(1) as f32, 1.0 / ih.max(1) as f32, log_z_scale, log_z_bias],
                [crate::clustered_lights::CLUSTER_GRID_X, crate::clustered_lights::CLUSTER_GRID_Y, crate::clustered_lights::CLUSTER_GRID_Z, 1],
            )
        } else {
            ([0.0; 4], [crate::clustered_lights::CLUSTER_GRID_X, crate::clustered_lights::CLUSTER_GRID_Y, crate::clustered_lights::CLUSTER_GRID_Z, 0])
        };
        let (ssr_params_0, ssr_params_1) = env.ssr.gpu_params(internal_size, ssr_active);
        let (vol_fog_params_0, vol_fog_params_1, vol_fog_scatter) = env.volumetric_fog.gpu_params(vol_fog_active);
        let taa_weight = if urp.taa_history_weight.is_finite() { urp.taa_history_weight.clamp(0.0, 0.99) } else { 0.90 };
        let base_cas = if urp.upscaling_filter == UpscalingFilter::FidelityFxCas {
            urp.cas_sharpness.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cas_sharpness = if taa_active && urp.upscaling_filter == UpscalingFilter::FidelityFxCas && urp.render_scale < 0.999 {
            base_cas.max(0.25)
        } else {
            base_cas
        };
        let (taa_jitter_params, taa_history_valid) = taa_slot.as_ref().map_or(([0.0; 4], 0.0), |slot| {
            ([slot.curr_jitter_ndc[0], slot.curr_jitter_ndc[1], slot.prev_jitter_ndc[0], slot.prev_jitter_ndc[1]], f32::from(slot.history_valid))
        });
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
                cas_sharpness,
            ],
            urp_extra: [
                if urp.soft_shadows { urp.shadow_softness.clamp(0.2, 2.0) } else { 0.18 },
                if urp.anti_aliasing == AntiAliasingMode::FxaaQuality && !taa_active { 1.0 } else { 0.0 },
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
            cam_forward: if sun_resolution.is_some() { csm.cam_forward } else { cam_fwd.extend(0.0).to_array() },
            directional_shadow: [
                dir_light.shadow_strength.unwrap_or(1.0),
                dir_light.shadow_bias.unwrap_or(-1.0),
                dir_light.shadow_normal_bias.unwrap_or(-1.0),
                dir_light.shadow_distance.unwrap_or(0.0),
            ],
            reflection_probe: first_probe,
            extra_reflection_probes,
            dof_params: if dof_active { env.dof.gpu_params() } else { [env.dof.focus_distance, env.dof.aperture, env.dof.max_blur, 0.0] },
            prev_view_proj: prev_view_proj_mat.to_cols_array_2d(),
            motion_blur_params: if motion_blur_active { env.motion_blur.gpu_params() } else { [0.0, env.motion_blur.sample_count as f32, 0.0, env.motion_blur.max_uv_step] },
            light_layer_masks: [sun_layers, 0, 0, 0],
            color_grading_params: cg_uniforms.params,
            color_grading_lift: cg_uniforms.lift,
            color_grading_gamma: cg_uniforms.gamma,
            color_grading_gain: cg_uniforms.gain,
            vignette_params: env.vignette.gpu_params_with_active(cg_allow),
            vignette_color: env.vignette.gpu_color(vig_aspect),
            reflection_probe_boxes_min,
            reflection_probe_boxes_max,
            // GLES cannot query the level count in the shader. Both views span their full mip chains.
            environment_mip_counts: [self.textures.env_hdr_texture.mip_level_count(), probe_view.texture().mip_level_count()],
            surface_time,
            emissive_scale: env.emissive_scale,
            sky_params,
            sky_zenith,
            sky_horizon,
            sky_ground,
            wind_params,
            wind_extra,
            cluster_params_0,
            cluster_params_1,
            unjittered_view_proj: unjittered_view_proj_mat.to_cols_array_2d(),
            taa_jitter_params,
            taa_params: [taa_weight, cas_sharpness, f32::from(taa_slot.is_some()), taa_history_valid],
            ssr_params_0,
            ssr_params_1,
            vol_fog_params_0,
            vol_fog_params_1,
            vol_fog_scatter,
        };
        self.gpu.queue.write_buffer(&pipelines.globals_buf, 0, bytemuck::bytes_of(&globals));

        let individual_draws = geometry_evidence || debug.as_ref().is_some_and(|trace| trace.captures_draw_events());
        let (occ_backend, occ_fallback) = self.hiz_cull.backend_for(&self.gpu, urp.occlusion_culling);
        let hiz_eligible = occ_backend == super::hiz_cull::OcclusionBackend::GpuHiZ
            && !individual_draws && scene.debug_mode == crate::DebugViewMode::Lit && !linear_capture
            && !taa_active && internal_size == [width, height];
        if hiz_eligible { self.hiz_cull.clear_candidates(); }
        let cpu_occlusion_active = occ_backend == super::hiz_cull::OcclusionBackend::CpuCoarse
            && !individual_draws && scene.debug_mode == crate::DebugViewMode::Lit;
        let local_shadow_layers = local_lights.as_ref().map_or([0; MAX_LOCAL_SHADOWS], |lights| lights.shadow_layers);
        let Some(packets::PreparedUrpPackets {
            gpu_objs,
            mut packets,
            dynamic_mesh_obj_indices,
            surface_pipelines,
            culled_meshes,
            occluded_meshes: cpu_occluded,
            culled_shadow_instances,
            shadow_views,
        }) = self.prepare_urp_packets(packets::UrpPacketParams {
            scene,
            plan,
            draws,
            camera_view: camera.view,
            view_proj_mat,
            viewport_size: internal_size,
            pipelines: &pipelines,
            msaa_4x,
            #[cfg(feature = "surface-shader")]
            transparent_msaa,
            #[cfg(feature = "surface-shader")]
            decal_receivers: decals_active || ssr_active,
            depth_view,
            individual_draws,
            geometry_evidence,
            cascade_vps: &csm.light_vps[..csm.cascade_count],
            local_shadow_matrices,
            shadow_layers: local_shadow_layers,
            sun_layers,
            hiz_eligible,
            cpu_occlusion_active,
            #[cfg(feature = "surface-shader")]
            required_surface: output.required_surface,
        }) else {
            if !linear_capture { self.hiz_cull.skip_history(); }
            return None;
        };
        let hiz_frame = super::hiz_cull::HiZFrame {
            view_proj: view_proj_mat, depth_size: [width, height], msaa_4x,
            albedo_count: self.textures.albedo_count(), sampler: urp.anisotropic_filtering, mip_bias: globals.urp_params[0],
        };
        let (can_cull, trackable) = if hiz_eligible {
            self.hiz_cull.begin_gpu_frame(&self.gpu, &hiz_frame, &self.frame_debug_resources, &mut packets, &gpu_objs)
        } else { (false, false) };
        let prepared_hiz_cull = can_cull.then(|| self.hiz_cull.prepare_cull(&self.gpu, view_proj_mat, [width, height])).flatten();
        let hiz_build = trackable.then(|| self.hiz_cull.prepare_build(&self.gpu, [width, height]));
        let hiz_indirect = prepared_hiz_cull.as_ref().map(|c| c.indirect_args.clone());
        if !hiz_eligible && !linear_capture {
            if occ_backend == super::hiz_cull::OcclusionBackend::CpuCoarse {
                self.hiz_cull.record_non_gpu(occ_backend, occ_fallback, cpu_occluded, draws.len());
            } else if occ_backend == super::hiz_cull::OcclusionBackend::Disabled {
                self.hiz_cull.record_non_gpu(occ_backend, occ_fallback, 0, 0);
            } else {
                self.hiz_cull.skip_history();
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let mut forward_prewarm = if prepare.is_active() && render_cpu_profile::wants_forward_prewarm()
            && !debug.as_ref().is_some_and(|capture| capture.captures_draw_events()) {
            crate::passes::ForwardPrewarm::start(&self.gpu, &pipelines, &packets, msaa_4x, scene.debug_mode)
        } else { None };
        #[cfg(all(feature = "anim", feature = "assets"))]
        self.skin_palette.upload(&self.gpu);
        if !gpu_objs.is_empty() {
            let raw: &[u64] = bytemuck::cast_slice(&gpu_objs);
            let mut h0: u64 = 0xcbf2_9ce4_8422_2325;
            let mut h1: u64 = 0x9e37_79b9_7f4a_7c15;
            for &word in raw {
                h0 = (h0 ^ word).wrapping_mul(0x0000_0100_0000_01b3);
                h1 = (h1.rotate_left(13) ^ word).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            }
            let sig = (pipelines.objects_buf_id, gpu_objs.len(), [h0, h1]);
            if self.last_objects_upload != Some(sig) {
                self.gpu.queue.write_buffer(&pipelines.objects_buf, 0, bytemuck::cast_slice(&gpu_objs));
                self.last_objects_upload = Some(sig);
            }
        }

        if !gpu_lights.is_empty() {
            self.gpu.queue.write_buffer(&pipelines.lights_buf, 0, bytemuck::cast_slice(&gpu_lights));
        }
        let cluster_cull = if let (true, Some((near, far))) = (cluster_active, cluster_nf) {
            if cluster_backend == crate::clustered_lights::ClusteredLightBackend::GpuCompute {
                pipelines.clustered_lights.prepare_dispatch(
                    &self.gpu, &pipelines.lights_buf, camera.view, proj_for_cluster, near, far, gpu_lights.len() as u32,
                )
            } else {
                let mut grid = Vec::new();
                let mut indices = Vec::new();
                crate::clustered_lights::cull_clusters_cpu(
                    camera.view, proj_for_cluster, near, far, &gpu_lights, &mut grid, &mut indices,
                );
                pipelines.clustered_lights.upload_cpu(&self.gpu, &grid, &indices);
                None
            }
        } else {
            None
        };

        let terrain_dirty = if !overdraw && (!scene.terrains.is_empty() || pipelines.terrain_if_init().is_some()) {
            pipelines.terrain(&self.gpu).prepare_terrains(
                &self.gpu,
                &scene.terrains,
                &scene.render_receiver_layers_3d,
                camera.position,
                view_proj_mat,
            )
        } else {
            false
        };
        let dynamic_mesh_dirty = if !overdraw && (!scene.dynamic_meshes.is_empty() || pipelines.dynamic_meshes_if_init().is_some()) {
            pipelines.dynamic_meshes().prepare_dynamic_meshes(
                &self.gpu,
                &scene.dynamic_meshes,
                &dynamic_mesh_obj_indices,
                &scene.render_receiver_layers_3d,
            )
        } else {
            false
        };
        if terrain_dirty || dynamic_mesh_dirty {
            self.shadow_cache.invalidate();
        }
        let views = SceneTextureViews {
            albedo: self.textures.albedo_view.clone(),
            normal: self.textures.normal_view.clone(),
            orm: self.textures.orm_view.clone(),
            emissive: self.textures.emissive_view.clone(),
            env_hdr: self.textures.env_hdr_view.clone(),
            reflection_probe: probe_view,
            lightmap_array: self.lightmap_bank.view().clone(),
            material_sampler: self.material_sampler(urp.anisotropic_filtering).clone(),
        };
        // A sun-only viewport does not import or write any persistent local layer.
        let sun_only_history = self.reuse_viewport_attachments && local_face_counts.iter().all(|&count| count == 0);
        let reuse = if linear_capture {
            if sun_resolution.is_some() || local_face_counts.iter().any(|&count| count > 0) {
                self.shadow_cache.invalidate();
            }
            Default::default()
        } else if individual_draws || shadow_views == 0 {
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
                let vp = ShadowPassUniform { light_vp: local_vps[slot][face], wind_params, wind_extra: shadow_wind_extra };
                self.gpu.queue.write_buffer(&pipelines.local_shadow_vp_bufs[slot][face], 0, bytemuck::bytes_of(&vp));
            }
        }
        let indirect = if !individual_draws && scene.debug_mode == crate::DebugViewMode::Lit
            && packets.len() >= crate::passes::IndexedMeshIndirect::MIN_PACKETS
            && self.mega_buffer.initialized_cooked_vertex_prefix_bytes() != 0 && self.mega_buffer.initialized_index_prefix_bytes() != 0 {
            self.geometry_indirect.get_or_init(|| crate::passes::IndexedMeshIndirect::for_gpu(&self.gpu)).clone()
        } else { None };
        let packets_arc = Arc::new(packets);
        let has_standard_transparents = packets_arc
            .iter()
            .any(|p| p.color_visible && p.cast_shadows != 3 && p.transparent && p.surface_pipeline.is_none());
        let wboit_active = wboit_requested && has_standard_transparents;
        // Match fs_tonemap's intensity cutoff. An unused binding can alias HDR without a mip chain.
        let bloom_active = !unfiltered_debug && globals.env_post[1] > 0.001;
        let bloom_mip_views = bloom_active.then(|| self.ensure_bloom_pyramid(width, height));
        #[cfg(not(target_arch = "wasm32"))]
        let deferred = forward_prewarm.take_if(|_| render_cpu_profile::join_at_forward()).map(crate::passes::ForwardPrewarm::defer);
        #[cfg(all(feature = "anim", feature = "assets"))]
        let skin_palette = &self.skin_palette.buffer;
        #[cfg(not(all(feature = "anim", feature = "assets")))]
        let skin_palette = &self.identity_skin_palette;
        let hiz_build_ref = hiz_build.as_ref().map(|b| (b.clone_node(), &b.mip0_view));
        let taa_views = taa_slot.as_ref().map(|slot| (&slot.prev_view, &slot.curr_view));
        let graph_external_depth = external_depth.filter(|_| internal_size == [width, height]);
        let graph::UrpGraph { graph, ext, shadow_id, counters } = graph::build_urp_graph(
            graph::UrpGraphParams {
                target_view,
                external_depth: graph_external_depth,
                size: [width, height],
                internal_size,
                output_format,
                pipelines: &pipelines,
                bind_group_cache: &self.bind_group_cache,
                views,
                mega: &self.mega_buffer,
                skin_palette,
                morph_deltas: &self.morph.deltas_buf,
                morph_weights: &self.morph.weights_buf,
                packets: &packets_arc,
                surface_pipelines,
                indirect: indirect.clone(),
                hiz_indirect,
                hiz_build: hiz_build_ref,
                #[cfg(feature = "vfx")]
                particles,
                reuse,
                cascade_count: csm.cascade_count,
                dir_shadow_vps: csm.light_vps,
                shadow_wind_params: wind_params,
                shadow_wind_extra,
                shadow_size,
                local_face_counts,
                sun_layers,
                shadow_layers: local_shadow_layers,
                bloom_mip_views: bloom_mip_views.as_ref(),
                ssao_full_resolution: urp.ssao_full_resolution,
                is_software: self.gpu.caps.is_software,
                ssao_active: !unfiltered_debug && globals.env_post[3] > 0.001,
                fog_active: !unfiltered_debug && fog_lin[3] > 0.0001,
                dof_active,
                motion_blur_active,
                ssr_active,
                vol_fog_active,
                taa_views,
                decals: decals_active.then(|| Arc::new(scene.decals.iter().filter_map(|decal| {
                    let mask = scene.target_layers_3d(Some(decal.entity));
                    (mask != 0).then_some((*decal, mask))
                }).collect())),
                waters: waters_active.then(|| Arc::new(scene.water_surfaces.clone())),
                wboit_active,
                split_for_mid,
                surface_time,
                custom_before_opaque,
                custom_after_opaque,
                custom_before_transparent,
                custom_after_transparent,
                custom_before_post,
                custom_after_post,
                msaa_4x,
                linear_capture,
                clear: if depth_view { [1.0; 4] } else if solid_clear || overdraw { [0.0; 4] } else { clear_color },
                debug_mode: scene.debug_mode as u32,
            },
            |node| {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(worker) = &deferred { return Box::new(worker.wrap(node)); }
                Box::new(node)
            },
        );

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
        if let Some(cull) = &cluster_cull { cull.encode(&mut encoder); }
        if let Some(cull) = &prepared_hiz_cull { cull.encode(&mut encoder); }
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
        if hiz_eligible {
            let ok = !debug.as_ref().is_some_and(|trace| trace.stopped()) && counters.forward.get().is_some();
            let built_hiz = hiz_build.as_ref().is_some_and(|build| build.was_encoded());
            self.hiz_cull.finish_frame(hiz_frame, &self.frame_debug_resources, built_hiz && ok);
        }
        if !linear_capture {
            if debug.as_ref().is_some_and(|trace| trace.stopped()) || counters.forward.get().is_none() || counters.shadow.get().is_none() {
                self.shadow_cache.invalidate();
            } else {
                self.shadow_cache.finish(sun_only_history, &compiled, &self.pool, shadow_id, &ext);
            }
        }
        drop(graph);
        self.scratch_gpu_objs = gpu_objs;
        if let Ok(mut recovered) = Arc::try_unwrap(packets_arc) {
            recovered.clear();
            self.scratch_packets = recovered;
        }
        let (shadow, reused) = counters.shadow.get()?;
        let occluded_meshes = if hiz_eligible {
            self.hiz_cull.last_occluded()
        } else {
            cpu_occluded
        };
        let (t_draws, t_instances, t_triangles) = counters.transparent_totals();
        counters.forward.get().map(|forward| crate::GeometryFrameStats {
            mesh_draws: forward.draws + t_draws,
            mesh_mdi_calls: forward.mdi_calls,
            mesh_mdi_draws: forward.mdi_draws,
            mesh_instances: forward.instances + t_instances,
            mesh_triangles: forward.triangles + t_triangles,
            culled_meshes: culled_meshes + if hiz_eligible { occluded_meshes } else { 0 },
            occluded_meshes,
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
