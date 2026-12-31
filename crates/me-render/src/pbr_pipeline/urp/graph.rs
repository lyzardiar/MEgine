use super::*;
use me_gpu::GraphResourceId;

pub(super) struct UrpGraphParams<'a> {
    pub(super) target_view: &'a wgpu::TextureView,
    pub(super) external_depth: Option<&'a wgpu::TextureView>,
    pub(super) size: [u32; 2],
    pub(super) output_format: wgpu::TextureFormat,
    pub(super) pipelines: &'a Arc<SharedPipelines>,
    pub(super) bind_group_cache: &'a Arc<Mutex<PbrBindGroupCache>>,
    pub(super) views: SceneTextureViews,
    pub(super) mega: &'a Arc<MegaBuffer>,
    pub(super) skin_palette: &'a wgpu::Buffer,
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
    pub(super) shadow_size: u32,
    pub(super) local_face_counts: [usize; MAX_LOCAL_SHADOWS],
    pub(super) bloom_mip_views: Option<&'a [wgpu::TextureView; 4]>,
    pub(super) ssao_full_resolution: bool,
    pub(super) is_software: bool,
    pub(super) ssao_active: bool,
    pub(super) fog_active: bool,
    pub(super) dof_active: bool,
    pub(super) motion_blur_active: bool,
    pub(super) decals: Option<Arc<Vec<(crate::ExtractedDecal, u32)>>>,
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
        output_format,
        pipelines,
        bind_group_cache,
        views,
        mega,
        skin_palette,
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
        shadow_size,
        local_face_counts,
        bloom_mip_views,
        ssao_full_resolution,
        is_software,
        ssao_active,
        fog_active,
        dof_active,
        motion_blur_active,
        decals,
        msaa_4x,
        linear_capture,
        clear,
        debug_mode,
    } = params;
    let mut graph = RenderGraph::with_context();
    let tex_desc = |w, h, format, usage| ResourceDesc { width: w, height: h, format, usage, sample_count: 1 };
    let half_w = (width / 2).max(16);
    let half_h = (height / 2).max(16);
    let (ao_w, ao_h) = if ssao_full_resolution && !is_software {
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
    let bloom_active = bloom_mip_views.is_some();
    let (dof_targets, mut post_hdr_id) = if dof_active {
        let coc_id = graph.create_transient(tex_desc(half_w, half_h, wgpu::TextureFormat::Rgba16Float, color_usage));
        let gather_id = graph.create_transient(tex_desc(half_w, half_h, wgpu::TextureFormat::Rgba16Float, color_usage));
        let out_hdr_id = graph.create_transient(tex_desc(width, height, wgpu::TextureFormat::Rgba16Float, color_usage));
        graph.label_resource(coc_id, "dof_coc_half");
        graph.label_resource(gather_id, "dof_gather_half");
        graph.label_resource(out_hdr_id, "dof_color");
        (Some((coc_id, gather_id, out_hdr_id)), out_hdr_id)
    } else {
        (None, hdr_id)
    };
    let mb_input_id = post_hdr_id;
    let mb_out_id = if motion_blur_active {
        let id = graph.create_transient(tex_desc(width, height, wgpu::TextureFormat::Rgba16Float, color_usage));
        graph.label_resource(id, "motion_blur_color");
        post_hdr_id = id;
        Some(id)
    } else {
        None
    };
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
    let mut ext = HashMap::with_capacity(2 + MAX_LOCAL_SHADOWS + 4);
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
    let receiver_layers_id = decals.as_ref().map(|_| {
        let id = graph.create_transient(ResourceDesc {
            width, height, format: super::super::super::passes::DECAL_RECEIVER_FORMAT,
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
            draws: Arc::clone(packets),
            shadow_id,
            reuse,
            cascade_count,
            dir_shadow_vps,
            shadow_size,
            local_shadow_ids,
            local_face_counts,
        }),
        &shadow_access,
    );
    let split_for_decals = decals.is_some();
    let (forward_surface, transparent_surface) = if split_for_decals {
        (surface_pipelines.clone(), surface_pipelines)
    } else {
        (surface_pipelines, Vec::new())
    };
    #[cfg(feature = "vfx")]
    let (forward_particles, transparent_particles) = if split_for_decals { (None, particles) } else { (particles, None) };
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
            draws: Arc::clone(packets),
            #[cfg(feature = "vfx")]
            particles: forward_particles,
            shadow_id,
            depth_id,
            hdr_id,
            hdr_ms_id,
            depth_ms_id,
            clear,
            debug_mode,
            receiver_layers_id,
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
        let mut transparent_access = vec![PassAccess::Read(shadow_id), PassAccess::Read(depth_id), PassAccess::Write(hdr_id)];
        for id in local_shadow_ids.iter().flatten() { transparent_access.push(PassAccess::Read(*id)); }
        graph.add_pass(
            Box::new(ForwardTransparentPassNode {
                pipelines: Arc::clone(pipelines),
                surface_pipelines: transparent_surface,
                bind_group_cache: Arc::clone(bind_group_cache),
                views: views.clone(),
                mega: Arc::clone(mega),
                skin_palette: skin_palette.clone(),
                draws: Arc::clone(packets),
                #[cfg(feature = "vfx")]
                particles: transparent_particles,
                shadow_id,
                depth_id,
                hdr_id,
                debug_mode,
                counters: Arc::clone(&counters),
            }),
            &transparent_access,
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
    if let Some((coc_id, gather_id, out_hdr_id)) = dof_targets {
        graph.add_pass(
            Box::new(DofPassNode {
                pipelines: Arc::clone(pipelines),
                hdr_id,
                depth_id,
                coc_id,
                gather_id,
                out_id: out_hdr_id,
            }),
            &[PassAccess::Read(hdr_id), PassAccess::Read(depth_id), PassAccess::Write(coc_id), PassAccess::Write(gather_id), PassAccess::Write(out_hdr_id)],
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
    graph.mark_output(out_id);
    UrpGraph { graph, ext, shadow_id, counters }
}
