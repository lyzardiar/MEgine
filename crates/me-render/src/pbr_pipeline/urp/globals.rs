use super::*;

pub(super) fn safe_inv_view_proj(view_proj: me_base::Mat4) -> me_base::Mat4 {
    if !view_proj.is_finite() {
        return me_base::Mat4::IDENTITY;
    }
    let det = view_proj.determinant();
    if !det.is_finite() || det.abs() <= 1e-12 {
        return me_base::Mat4::IDENTITY;
    }
    let inv = view_proj.inverse();
    if inv.is_finite() { inv } else { me_base::Mat4::IDENTITY }
}

pub(super) fn resolve_cluster_nf(view: me_base::Mat4, proj_for_cluster: me_base::Mat4) -> Option<(f32, f32)> {
    if !view.is_finite() {
        return None;
    }
    crate::clustered_lights::extract_perspective_near_far(proj_for_cluster)
        .filter(|&(near, far)| crate::clustered_lights::valid_cluster_projection(proj_for_cluster, near, far).is_some())
}

pub(super) struct FrameGlobalsInput<'a> {
    pub(super) env: &'a crate::SceneEnvironment,
    pub(super) urp: &'a crate::RenderPipelineAsset,
    pub(super) camera: &'a crate::ExtractedCamera,
    pub(super) size: [u32; 2],
    pub(super) internal_size: [u32; 2],
    pub(super) output_format: wgpu::TextureFormat,
    pub(super) debug_mode: u32,
    pub(super) msaa_4x: bool,
    pub(super) linear_capture: bool,
    pub(super) solid_clear: bool,
    pub(super) clear_color: [f32; 4],
    pub(super) fog_lin: [f32; 4],
    pub(super) cam_fwd: Vec3,
    pub(super) view_proj_mat: me_base::Mat4,
    pub(super) inv_view_proj_mat: me_base::Mat4,
    pub(super) unjittered_view_proj_mat: me_base::Mat4,
    pub(super) prev_view_proj_mat: me_base::Mat4,
    pub(super) csm: &'a super::super::csm::CsmPlan,
    pub(super) sun_resolution: Option<u32>,
    pub(super) shadow_size: u32,
    pub(super) sun_layers: u32,
    pub(super) dir_light: crate::extract::ExtractedDirLight,
    pub(super) gpu_lights_len: usize,
    pub(super) local_vps: [[[[f32; 4]; 4]; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS],
    pub(super) first_probe: [f32; 4],
    pub(super) extra_reflection_probes: [[f32; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES - 1],
    pub(super) reflection_probe_count: u32,
    pub(super) reflection_probe_boxes_min: [[f32; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES],
    pub(super) reflection_probe_boxes_max: [[f32; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES],
    pub(super) env_mip_counts: [u32; 2],
    pub(super) surface_time: f32,
    pub(super) wind_params: [f32; 4],
    pub(super) wind_extra: [f32; 4],
    pub(super) dof_active: bool,
    pub(super) motion_blur_active: bool,
    pub(super) cg_allow: bool,
    pub(super) ssr_active: bool,
    pub(super) vol_fog_active: bool,
    pub(super) taa_active: bool,
    pub(super) taa_slot: Option<&'a super::super::taa_state::TaaFrameSlot>,
    pub(super) cluster_active: bool,
    pub(super) cluster_nf: Option<(f32, f32)>,
    pub(super) has_additive_particles: bool,
}

pub(super) fn build_frame_globals(input: FrameGlobalsInput<'_>) -> FrameGlobals {
    let FrameGlobalsInput {
        env, urp, camera, size: [width, height], internal_size, output_format, debug_mode,
        msaa_4x, linear_capture, solid_clear, clear_color, fog_lin, cam_fwd,
        view_proj_mat, inv_view_proj_mat, unjittered_view_proj_mat, prev_view_proj_mat,
        csm, sun_resolution, shadow_size, sun_layers, dir_light, gpu_lights_len, local_vps,
        first_probe, extra_reflection_probes, reflection_probe_count,
        reflection_probe_boxes_min, reflection_probe_boxes_max, env_mip_counts,
        surface_time, wind_params, wind_extra, dof_active, motion_blur_active, cg_allow,
        ssr_active, vol_fog_active, taa_active, taa_slot, cluster_active, cluster_nf,
        has_additive_particles,
    } = input;

    let [iw, ih] = internal_size;
    let cg_uniforms = env.color_grading.gpu_uniforms_with_active(cg_allow);
    let vig_aspect = width as f32 / height.max(1) as f32;
    let (sky_params, sky_zenith, sky_horizon, sky_ground) = env.procedural_sky.to_gpu_uniforms();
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
    let (taa_jitter_params, taa_history_valid) = taa_slot.map_or(([0.0; 4], 0.0), |slot| {
        ([slot.curr_jitter_ndc[0], slot.curr_jitter_ndc[1], slot.prev_jitter_ndc[0], slot.prev_jitter_ndc[1]], f32::from(slot.history_valid))
    });

    FrameGlobals {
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
            gpu_lights_len as u32,
            debug_mode,
            urp.tonemap_mode as u32,
            u32::from(output_format.is_srgb()) | (u32::from(msaa_4x) << 1) | (u32::from(!env.tone_mapping) << 2) | (u32::from(linear_capture) << 3)
                | (reflection_probe_count << 4),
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
            f32::from(has_additive_particles),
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
        environment_mip_counts: env_mip_counts,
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
    }
}
