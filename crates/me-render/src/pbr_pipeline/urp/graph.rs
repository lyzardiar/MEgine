use super::*;
use me_gpu::GraphResourceId;

pub(super) struct UrpGraphParams<'a> {
    pub(super) target_view: &'a wgpu::TextureView,
    pub(super) external_depth: Option<&'a wgpu::TextureView>,
    pub(super) size: [u32; 2],
    pub(super) internal_size: [u32; 2],
    pub(super) output_format: wgpu::TextureFormat,
    pub(super) pipelines: &'a Arc<SharedPipelines>,
    pub(super) bind_group_cache: &'a Arc<Mutex<PbrBindGroupCache>>,
    pub(super) views: SceneTextureViews,
    pub(super) mega: &'a Arc<MegaBuffer>,
    pub(super) skin_palette: &'a wgpu::Buffer,
    pub(super) morph_deltas: &'a wgpu::Buffer,
    pub(super) morph_weights: &'a wgpu::Buffer,
    pub(super) packets: &'a Arc<Vec<DrawPacket>>,
    pub(super) surface_pipelines: Vec<Arc<super::super::frame_debug_3d::DebugPipeline>>,
    pub(super) indirect: Option<Arc<crate::passes::IndexedMeshIndirect>>,
    pub(super) hiz_indirect: Option<wgpu::Buffer>,
    pub(super) hiz_build: Option<(super::super::hiz_cull::HiZBuildPassNode, &'a wgpu::TextureView)>,
    #[cfg(feature = "vfx")]
    pub(super) particles: Option<ParticleSubmission3D>,
    pub(super) reuse: super::super::shadow_cache::ShadowReuse,
    pub(super) cascade_count: usize,
    pub(super) dir_shadow_vps: [[[f32; 4]; 4]; MAX_CSM_CASCADES],
    pub(super) shadow_wind_params: [f32; 4],
    pub(super) shadow_wind_extra: [f32; 4],
    pub(super) shadow_size: u32,
    pub(super) local_face_counts: [usize; MAX_LOCAL_SHADOWS],
    pub(super) sun_layers: u32,
    pub(super) shadow_layers: [u32; MAX_LOCAL_SHADOWS],
    pub(super) bloom_mip_views: Option<&'a [wgpu::TextureView; 4]>,
    pub(super) ssao_full_resolution: bool,
    pub(super) is_software: bool,
    pub(super) ssao_active: bool,
    pub(super) fog_active: bool,
    pub(super) dof_active: bool,
    pub(super) motion_blur_active: bool,
    pub(super) ssr_active: bool,
    pub(super) vol_fog_active: bool,
    pub(super) taa_views: Option<(&'a wgpu::TextureView, &'a wgpu::TextureView)>,
    pub(super) decals: Option<Arc<Vec<(crate::ExtractedDecal, u32)>>>,
    pub(super) waters: Option<Arc<Vec<crate::ExtractedWaterSurface>>>,
    pub(super) wboit_active: bool,
    pub(super) split_for_mid: bool,
    pub(super) surface_time: f32,
    pub(super) custom_before_opaque: Vec<Arc<dyn crate::CustomRenderPass>>,
    pub(super) custom_after_opaque: Vec<Arc<dyn crate::CustomRenderPass>>,
    pub(super) custom_before_transparent: Vec<Arc<dyn crate::CustomRenderPass>>,
    pub(super) custom_after_transparent: Vec<Arc<dyn crate::CustomRenderPass>>,
    pub(super) custom_before_post: Vec<Arc<dyn crate::CustomRenderPass>>,
    pub(super) custom_after_post: Vec<Arc<dyn crate::CustomRenderPass>>,
    pub(super) msaa_4x: bool,
    pub(super) linear_capture: bool,
    pub(super) clear: [f32; 4],
    pub(super) debug_mode: u32,
}

pub(super) struct UrpGraph<'a, 'd> {
    pub(super) graph: RenderGraph<Option<&'d mut dyn FrameDebug3d>>,
    pub(super) ext: HashMap<GraphResourceId, &'a wgpu::TextureView>,
    pub(super) shadow_id: GraphResourceId,
    pub(super) counters: Arc<crate::passes::GeometryCounters>,
}

pub(super) fn build_urp_graph<'a, 'd>(
    params: UrpGraphParams<'a>,
    wrap_forward: impl FnOnce(ForwardPbrPassNode) -> Box<dyn me_gpu::RenderNode<Option<&'d mut dyn FrameDebug3d>>>,
) -> UrpGraph<'a, 'd> {
    let UrpGraphParams {
        target_view,
        external_depth,
        size: [width, height],
        internal_size: [iw, ih],
        output_format,
        pipelines,
        bind_group_cache,
        views,
        mega,
        skin_palette,
        morph_deltas,
        morph_weights,
        packets,
        surface_pipelines,
        indirect,
        hiz_indirect,
        hiz_build,
        #[cfg(feature = "vfx")]
        particles,
        reuse,
        cascade_count,
        dir_shadow_vps,
        shadow_wind_params,
        shadow_wind_extra,
        shadow_size,
        local_face_counts,
        sun_layers,
        shadow_layers,
        bloom_mip_views,
        ssao_full_resolution,
        is_software,
        ssao_active,
        fog_active,
        dof_active,
        motion_blur_active,
        ssr_active,
        vol_fog_active,
        taa_views,
        decals,
        waters,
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
        clear,
        debug_mode,
    } = params;
    let mut graph = RenderGraph::with_context();
    let tex_desc = |w, h, format, usage| ResourceDesc { width: w, height: h, format, usage, sample_count: 1 };
    let half_w = (width / 2).max(16);
    let half_h = (height / 2).max(16);
    let int_half_w = (iw / 2).max(1);
    let int_half_h = (ih / 2).max(1);
    let (ao_w, ao_h) = if ssao_full_resolution && !is_software {
        (iw.max(16), ih.max(16))
    } else {
        ((iw / 2).max(16), (ih / 2).max(16))
    };

    let shadow_id = graph.create_transient(shadow_attachment(shadow_size));
    let depth_desc = tex_desc(
        iw, ih, wgpu::TextureFormat::Depth32Float,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
    );
    let depth_id = if external_depth.is_some() { graph.import_external(depth_desc) } else { graph.create_transient(depth_desc) };
    let color_usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
    let hdr_id = graph.create_transient(tex_desc(
        iw, ih, wgpu::TextureFormat::Rgba16Float,
        color_usage,
    ));
    let (hdr_ms_id, depth_ms_id) = if msaa_4x {
        let hm = graph.create_transient(ResourceDesc {
            width: iw, height: ih, format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, sample_count: 4,
        });
        let dm = graph.create_transient(ResourceDesc {
            width: iw, height: ih, format: wgpu::TextureFormat::Depth32Float,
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
    let bloom_active = bloom_mip_views.is_some();
    let ssr_targets = ssr_active.then(|| {
        let copy_id = graph.create_transient(tex_desc(iw, ih, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING));
        let trace_id = graph.create_transient(tex_desc(int_half_w, int_half_h, wgpu::TextureFormat::Rgba16Float, color_usage));
        let out_id = graph.create_transient(tex_desc(iw, ih, wgpu::TextureFormat::Rgba16Float, color_usage));
        let resolved_rec = msaa_4x.then(|| {
            let rid = graph.create_transient(tex_desc(iw, ih, super::super::super::passes::DECAL_RECEIVER_FORMAT, color_usage));
            graph.label_resource(rid, "decal_receiver_resolved");
            rid
        });
        graph.label_resource(copy_id, "ssr_opaque_copy");
        graph.label_resource(trace_id, "ssr_trace_half");
        graph.label_resource(out_id, "ssr_hdr");
        (copy_id, trace_id, out_id, resolved_rec)
    });
    let mut mid_hdr_id = ssr_targets.map_or(hdr_id, |(_, _, out_id, _)| out_id);
    let vol_fog_targets = vol_fog_active.then(|| {
        let half_id = graph.create_transient(tex_desc(int_half_w, int_half_h, wgpu::TextureFormat::Rgba16Float, color_usage));
        let out_id = graph.create_transient(tex_desc(iw, ih, wgpu::TextureFormat::Rgba16Float, color_usage));
        graph.label_resource(half_id, "vol_fog_half");
        graph.label_resource(out_id, "vol_fog_hdr");
        (half_id, out_id)
    });
    let vol_fog_input_id = mid_hdr_id;
    if let Some((_, out_id)) = vol_fog_targets { mid_hdr_id = out_id; }
    let (dof_targets, mut post_hdr_id) = if dof_active {
        let coc_id = graph.create_transient(tex_desc(int_half_w, int_half_h, wgpu::TextureFormat::Rgba16Float, color_usage));
        let coc_dilated_id = graph.create_transient(tex_desc(int_half_w, int_half_h, wgpu::TextureFormat::Rgba16Float, color_usage));
        let gather_id = graph.create_transient(tex_desc(int_half_w, int_half_h, wgpu::TextureFormat::Rgba16Float, color_usage));
        let out_hdr_id = graph.create_transient(tex_desc(iw, ih, wgpu::TextureFormat::Rgba16Float, color_usage));
        graph.label_resource(coc_id, "dof_coc_half");
        graph.label_resource(coc_dilated_id, "dof_coc_dilated_half");
        graph.label_resource(gather_id, "dof_gather_half");
        graph.label_resource(out_hdr_id, "dof_color");
        (Some((coc_id, coc_dilated_id, gather_id, out_hdr_id)), out_hdr_id)
    } else {
        (None, mid_hdr_id)
    };
    let mb_input_id = post_hdr_id;
    let mb_out_id = if motion_blur_active {
        let id = graph.create_transient(tex_desc(iw, ih, wgpu::TextureFormat::Rgba16Float, color_usage));
        graph.label_resource(id, "motion_blur_color");
        post_hdr_id = id;
        Some(id)
    } else {
        None
    };
    let taa_input_id = post_hdr_id;
    let mut ext = HashMap::with_capacity(4 + MAX_LOCAL_SHADOWS + 4);
    let taa_ids = taa_views.map(|(prev_view, curr_view)| {
        let import_taa = |graph: &mut RenderGraph<_>, view: &wgpu::TextureView, label| {
            let tex = view.texture();
            let id = graph.import_external(tex_desc(tex.width(), tex.height(), tex.format(), tex.usage()));
            graph.label_resource(id, label);
            id
        };
        let prev_id = import_taa(&mut graph, prev_view, "taa_history_prev");
        let curr_id = import_taa(&mut graph, curr_view, "taa_history_out");
        ext.insert(prev_id, prev_view);
        ext.insert(curr_id, curr_view);
        post_hdr_id = curr_id;
        (prev_id, curr_id)
    });
    let bloom_id = if !bloom_active { post_hdr_id } else {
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
    ext.insert(out_id, target_view);
    if let Some(dv) = external_depth {
        ext.insert(depth_id, dv);
    }
    let mut shadow_access = vec![PassAccess::Write(shadow_id)];
    let mut forward_access = vec![PassAccess::Read(shadow_id), PassAccess::Write(depth_id), PassAccess::Write(hdr_id)];
    if let (Some(hm), Some(dm)) = (hdr_ms_id, depth_ms_id) {
        forward_access.push(PassAccess::Write(hm));
        forward_access.push(PassAccess::Write(dm));
    }
    let receiver_layers_id = (decals.is_some() || ssr_active).then(|| {
        let id = graph.create_transient(ResourceDesc {
            width: iw, height: ih, format: super::super::super::passes::DECAL_RECEIVER_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            sample_count: if msaa_4x { 4 } else { 1 },
        });
        graph.label_resource(id, "decal_receiver_layers");
        forward_access.push(PassAccess::Write(id));
        id
    });
    let mut import_view = |view: &wgpu::TextureView, label| {
        let tex = view.texture();
        let id = graph.import_external(tex_desc(tex.width(), tex.height(), tex.format(), tex.usage()));
        graph.label_resource(id, label);
        id
    };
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
    let bloom = bloom_mip_views.map(|views| {
        let mut access = vec![PassAccess::Read(post_hdr_id), PassAccess::Write(bloom_id)];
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
            pipelines: Arc::clone(pipelines),
            bind_group_cache: Arc::clone(bind_group_cache),
            views: views.clone(),
            mega: Arc::clone(mega),
            skin_palette: skin_palette.clone(),
            morph_deltas: morph_deltas.clone(),
            morph_weights: morph_weights.clone(),
            draws: Arc::clone(packets),
            shadow_id,
            reuse,
            cascade_count,
            dir_shadow_vps,
            shadow_wind_params,
            shadow_wind_extra,
            shadow_size,
            local_shadow_ids,
            local_face_counts,
            sun_layers,
            shadow_layers,
        }),
        &shadow_access,
    );
    let (forward_surface, transparent_surface) = if split_for_mid {
        (surface_pipelines.clone(), surface_pipelines)
    } else {
        (surface_pipelines, Vec::new())
    };
    #[cfg(feature = "vfx")]
    let (forward_particles, transparent_particles) = if split_for_mid { (None, particles) } else { (particles, None) };
    let load_hdr_color = !custom_before_opaque.is_empty();
    push_custom_pass(&mut graph, "custom_before_opaque", custom_before_opaque, &pipelines.globals_buf, hdr_id, None, Some(clear), [iw, ih], surface_time);
    graph.add_pass(
        wrap_forward(ForwardPbrPassNode {
            indirect,
            hiz_indirect,
            surface_pipelines: forward_surface,
            pipelines: Arc::clone(pipelines),
            bind_group_cache: Arc::clone(bind_group_cache),
            views: views.clone(),
            mega: Arc::clone(mega),
            skin_palette: skin_palette.clone(),
            morph_deltas: morph_deltas.clone(),
            morph_weights: morph_weights.clone(),
            draws: Arc::clone(packets),
            #[cfg(feature = "vfx")]
            particles: forward_particles,
            shadow_id,
            depth_id,
            hdr_id,
            hdr_ms_id,
            depth_ms_id,
            clear,
            load_hdr_color,
            debug_mode,
            receiver_layers_id,
            split_transparent: split_for_mid,
            counters: Arc::clone(&counters),
        }),
        &forward_access,
    );
    // Attachment loads blend in writer order. Declaring HDR reads would depend on later writers.
    if let (Some(decals), Some(receiver_layers_id)) = (decals, receiver_layers_id) {
        let decal_depth_id = depth_ms_id.unwrap_or(depth_id);
        let mut decal_access = vec![PassAccess::Read(decal_depth_id), PassAccess::Read(receiver_layers_id), PassAccess::Write(hdr_id)];
        if let Some(id) = hdr_ms_id { decal_access.push(PassAccess::Write(id)); }
        graph.add_pass(
            Box::new(DecalPassNode {
                pipelines: Arc::clone(pipelines),
                views: views.clone(),
                decals,
                depth_id: decal_depth_id,
                receiver_layers_id,
                hdr_ms_id,
                hdr_id,
            }),
            &decal_access,
        );
    }
    let scene_hdr_id = ssr_targets.map_or(hdr_id, |(_, _, out_id, _)| out_id);
    if let (Some((copy_id, trace_id, out_id, resolved_rec)), Some(receiver_id)) = (ssr_targets, receiver_layers_id) {
        let mut ssr_access = vec![
            PassAccess::Read(hdr_id),
            PassAccess::Read(depth_id),
            PassAccess::Read(receiver_id),
            PassAccess::Write(copy_id),
            PassAccess::Write(trace_id),
            PassAccess::Write(out_id),
        ];
        if let Some(rid) = resolved_rec { ssr_access.push(PassAccess::Write(rid)); }
        graph.add_pass(
            Box::new(SsrPassNode {
                pipelines: Arc::clone(pipelines),
                hdr_id,
                depth_id,
                receiver_id,
                receiver_resolved_id: resolved_rec,
                opaque_copy_id: copy_id,
                trace_half_id: trace_id,
                out_id,
                internal_size: [iw, ih],
            }),
            &ssr_access,
        );
    }
    if let Some(waters) = waters {
        let water_copy_id = graph.create_transient(tex_desc(
            iw, ih, wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        graph.label_resource(water_copy_id, "water_opaque_copy");
        graph.add_pass(
            Box::new(WaterPassNode {
                pipelines: Arc::clone(pipelines),
                env_hdr_view: views.env_hdr.clone(),
                waters,
                depth_id,
                hdr_id: scene_hdr_id,
                water_copy_id,
            }),
            &[PassAccess::Read(depth_id), PassAccess::Write(water_copy_id), PassAccess::Write(scene_hdr_id)],
        );
    }
    push_custom_pass(&mut graph, "custom_after_opaque", custom_after_opaque, &pipelines.globals_buf, scene_hdr_id, Some(depth_id), None, [iw, ih], surface_time);
    push_custom_pass(&mut graph, "custom_before_transparent", custom_before_transparent, &pipelines.globals_buf, scene_hdr_id, Some(depth_id), None, [iw, ih], surface_time);
    if wboit_active {
        let wboit_accum_id = graph.create_transient(tex_desc(iw, ih, wgpu::TextureFormat::Rgba16Float, color_usage));
        let wboit_reveal_id = graph.create_transient(tex_desc(iw, ih, wgpu::TextureFormat::R8Unorm, color_usage));
        graph.label_resource(wboit_accum_id, "wboit_accum");
        graph.label_resource(wboit_reveal_id, "wboit_reveal");
        let mut wboit_access = vec![PassAccess::Read(shadow_id), PassAccess::Read(depth_id), PassAccess::Write(wboit_accum_id), PassAccess::Write(wboit_reveal_id), PassAccess::Write(scene_hdr_id)];
        for id in local_shadow_ids.iter().flatten() { wboit_access.push(PassAccess::Read(*id)); }
        graph.add_pass(
            Box::new(WboitPassNode {
                pipelines: Arc::clone(pipelines),
                bind_group_cache: Arc::clone(bind_group_cache),
                views: views.clone(),
                mega: Arc::clone(mega),
                skin_palette: skin_palette.clone(),
                morph_deltas: morph_deltas.clone(),
                morph_weights: morph_weights.clone(),
                draws: Arc::clone(packets),
                shadow_id,
                depth_id,
                accum_id: wboit_accum_id,
                reveal_id: wboit_reveal_id,
                hdr_id: scene_hdr_id,
                counters: Arc::clone(&counters),
            }),
            &wboit_access,
        );
    }
    if split_for_mid {
        let mut transparent_access = vec![PassAccess::Read(shadow_id), PassAccess::Read(depth_id), PassAccess::Write(scene_hdr_id)];
        for id in local_shadow_ids.iter().flatten() { transparent_access.push(PassAccess::Read(*id)); }
        graph.add_pass(
            Box::new(ForwardTransparentPassNode {
                pipelines: Arc::clone(pipelines),
                surface_pipelines: transparent_surface,
                bind_group_cache: Arc::clone(bind_group_cache),
                views: views.clone(),
                mega: Arc::clone(mega),
                skin_palette: skin_palette.clone(),
                morph_deltas: morph_deltas.clone(),
                morph_weights: morph_weights.clone(),
                draws: Arc::clone(packets),
                #[cfg(feature = "vfx")]
                particles: transparent_particles,
                shadow_id,
                depth_id,
                hdr_id: scene_hdr_id,
                debug_mode,
                skip_standard_transparents: wboit_active,
                counters: Arc::clone(&counters),
            }),
            &transparent_access,
        );
    }
    push_custom_pass(&mut graph, "custom_after_transparent", custom_after_transparent, &pipelines.globals_buf, scene_hdr_id, Some(depth_id), None, [iw, ih], surface_time);
    push_custom_pass(&mut graph, "custom_before_post", custom_before_post, &pipelines.globals_buf, scene_hdr_id, Some(depth_id), None, [iw, ih], surface_time);
    if let Some((half_id, out_id)) = vol_fog_targets {
        graph.add_pass(
            Box::new(VolumetricFogPassNode {
                pipelines: Arc::clone(pipelines),
                hdr_id: vol_fog_input_id,
                depth_id,
                shadow_id,
                half_id,
                out_id,
            }),
            &[PassAccess::Read(vol_fog_input_id), PassAccess::Read(depth_id), PassAccess::Read(shadow_id), PassAccess::Write(half_id), PassAccess::Write(out_id)],
        );
    }
    graph.add_pass(
        Box::new(SsaoPassNode {
            pipelines: Arc::clone(pipelines),
            bind_group_cache: Arc::clone(bind_group_cache),
            depth_id,
            ssao_raw_id,
            coverage_only: false,
        }),
        &[PassAccess::Read(depth_id), PassAccess::Write(ssao_raw_id)],
    );
    graph.add_pass(
        Box::new(SsaoBlurPassNode {
            pipelines: Arc::clone(pipelines),
            bind_group_cache: Arc::clone(bind_group_cache),
            ssao_raw_id,
            ssao_id,
        }),
        &[PassAccess::Read(ssao_raw_id), PassAccess::Write(ssao_id)],
    );
    if let Some((coc_id, coc_dilated_id, gather_id, out_hdr_id)) = dof_targets {
        graph.add_pass(
            Box::new(DofPassNode {
                pipelines: Arc::clone(pipelines),
                hdr_id: mid_hdr_id,
                depth_id,
                coc_id,
                coc_dilated_id,
                gather_id,
                out_id: out_hdr_id,
            }),
            &[PassAccess::Read(mid_hdr_id), PassAccess::Read(depth_id), PassAccess::Write(coc_id), PassAccess::Write(coc_dilated_id), PassAccess::Write(gather_id), PassAccess::Write(out_hdr_id)],
        );
    }
    if let Some(out_id) = mb_out_id {
        graph.add_pass(
            Box::new(MotionBlurPassNode {
                pipelines: Arc::clone(pipelines),
                hdr_id: mb_input_id,
                depth_id,
                out_id,
            }),
            &[PassAccess::Read(mb_input_id), PassAccess::Read(depth_id), PassAccess::Write(out_id)],
        );
    }
    if let Some((prev_history_id, out_id)) = taa_ids {
        graph.add_pass(
            Box::new(TaaPassNode {
                pipelines: Arc::clone(pipelines),
                hdr_id: taa_input_id,
                depth_id,
                prev_history_id,
                out_id,
            }),
            &[PassAccess::Read(taa_input_id), PassAccess::Read(depth_id), PassAccess::Read(prev_history_id), PassAccess::Write(out_id)],
        );
    }
    if let Some((mip_ids, access)) = bloom {
        graph.add_pass(
            Box::new(BloomPyramidPassNode {
                pipelines: Arc::clone(pipelines),
                bind_group_cache: Arc::clone(bind_group_cache),
                env_hdr_view: views.env_hdr.clone(),
                hdr_id: post_hdr_id,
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
    let (ssao_input, bindings) = if ssao_active {
        (ssao_id, &AO)
    } else if fog_active {
        let coverage = graph.create_transient(ao_desc());
        graph.label_resource(coverage, "depth_coverage");
        graph.add_pass(
            Box::new(SsaoPassNode {
                pipelines: Arc::clone(pipelines),
                bind_group_cache: Arc::clone(bind_group_cache),
                depth_id,
                ssao_raw_id: coverage,
                coverage_only: true,
            }),
            &[PassAccess::Read(depth_id), PassAccess::Write(coverage)],
        );
        (coverage, &FOG)
    } else {
        // Neither occlusion nor atmospheric fog reads the SSAO channels.
        (post_hdr_id, &UNUSED)
    };
    let mut tonemap_access = vec![PassAccess::Read(post_hdr_id)];
    if bloom_id != post_hdr_id { tonemap_access.push(PassAccess::Read(bloom_id)); }
    if ssao_input != post_hdr_id { tonemap_access.push(PassAccess::Read(ssao_input)); }
    tonemap_access.push(PassAccess::Write(ldr_id));
    graph.add_pass(
        Box::new(ToneMapPassNode {
            pipelines: Arc::clone(pipelines),
            bind_group_cache: Arc::clone(bind_group_cache),
            env_hdr_view: views.env_hdr,
            hdr_id: post_hdr_id,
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
                pipelines: Arc::clone(pipelines),
                bind_group_cache: Arc::clone(bind_group_cache),
                ldr_id,
                out_id,
                output_format,
            }),
            &[PassAccess::Read(ldr_id), PassAccess::Write(out_id)],
        );
    }
    if let Some((mut node, mip0_view)) = hiz_build {
        let tex = mip0_view.texture();
        let hiz_id = graph.import_external(tex_desc(tex.width(), tex.height(), tex.format(), tex.usage()));
        graph.label_resource(hiz_id, "hiz_pyramid");
        ext.insert(hiz_id, mip0_view);
        // The Hi-Z pass needs all samples. The resolved depth keeps only the nearest sample.
        node.depth_id = depth_ms_id.unwrap_or(depth_id);
        let hiz_depth_id = node.depth_id;
        graph.add_pass(
            Box::new(node),
            &[PassAccess::Read(hiz_depth_id), PassAccess::Write(hiz_id)],
        );
        graph.mark_output(hiz_id);
    }
    push_custom_pass(&mut graph, "custom_after_post", custom_after_post, &pipelines.globals_buf, out_id, None, None, [width, height], surface_time);
    graph.mark_output(out_id);
    UrpGraph { graph, ext, shadow_id, counters }
}

#[allow(clippy::too_many_arguments)]
fn push_custom_pass<'d>(
    graph: &mut RenderGraph<Option<&'d mut dyn FrameDebug3d>>,
    label: &'static str,
    passes: Vec<Arc<dyn crate::CustomRenderPass>>,
    globals_buffer: &wgpu::Buffer,
    color_id: GraphResourceId,
    depth_id: Option<GraphResourceId>,
    clear_color: Option<[f32; 4]>,
    size: [u32; 2],
    surface_time: f32,
) {
    if passes.is_empty() { return; }
    let node = Box::new(CustomInjectPassNode {
        label, passes, globals_buffer: globals_buffer.clone(),
        color_id, depth_id, clear_color, size, surface_time,
    });
    if let Some(depth_id) = depth_id {
        graph.add_pass(node, &[PassAccess::Read(depth_id), PassAccess::Write(color_id)]);
    } else {
        graph.add_pass(node, &[PassAccess::Write(color_id)]);
    }
}

struct CustomInjectPassNode {
    label: &'static str,
    passes: Vec<Arc<dyn crate::CustomRenderPass>>,
    globals_buffer: wgpu::Buffer,
    color_id: GraphResourceId,
    depth_id: Option<GraphResourceId>,
    clear_color: Option<[f32; 4]>,
    size: [u32; 2],
    surface_time: f32,
}

impl me_gpu::RenderNode<Option<&mut dyn FrameDebug3d>> for CustomInjectPassNode {
    fn name(&self) -> &str {
        self.label
    }

    fn execute(&self, ctx: &mut me_gpu::RenderPassContext<'_, Option<&mut dyn FrameDebug3d>>) {
        let Some(color_view) = ctx.view(self.color_id) else { return };
        if let Some(clear) = self.clear_color {
            let color = wgpu::Color { r: clear[0] as f64, g: clear[1] as f64, b: clear[2] as f64, a: clear[3] as f64 };
            let _ = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("custom_before_opaque_clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(color), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
        }
        let depth_view = self.depth_id.and_then(|id| ctx.view(id));
        for pass in &self.passes {
            if !pass.is_enabled() {
                continue;
            }
            let mut custom_ctx = crate::CustomRenderPassContext {
                gpu: ctx.gpu,
                encoder: ctx.encoder,
                color_view,
                depth_view,
                size: self.size,
                globals_buffer: &self.globals_buffer,
                surface_time: self.surface_time,
            };
            pass.execute(&mut custom_ctx);
        }
    }
}
