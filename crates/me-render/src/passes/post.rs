use super::*;

fn fullscreen(
    ctx: &mut PassContext<'_, '_>, label: &'static str, target_name: &'static str,
    target_id: GraphResourceId, link_external: bool, pipeline: &DebugPipeline, bind_group: &wgpu::BindGroup,
    load: wgpu::LoadOp<wgpu::Color>, bindings: &'static [&'static str],
) {
    let view = ctx.view(target_id).expect("fullscreen output view");
    let desc = wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view, depth_slice: None, resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    };
    let info = ctx.data.is_some().then(|| {
        let mut info = DebugPass::from_descriptor(&desc, Some(ctx.node), target_name, "", None);
        info.color_graph_id = Some(target_id);
        info.color_link_external = link_external;
        info
    });
    let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
    pass.set_pipeline(&pipeline.raw);
    pass.set_bind_group(0, bind_group, &[]);
    encode_draw(ctx.data, &mut pass, DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) }, "post_fullscreen", label, Some(pipeline), bindings, None);
    close_pass(pass, info.as_ref());
    finish_pass(ctx, info);
}

pub(crate) struct SsaoPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) ssao_raw_id: GraphResourceId,
    pub(crate) coverage_only: bool,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for SsaoPassNode {
    fn name(&self) -> &str {
        if self.coverage_only { "depth_coverage" } else { "ssao_half" }
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-ssao-bg"),
            layout: &self.pipelines.ssao_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.ssao_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });
        let (label, output) = if self.coverage_only { ("depth_coverage_pass", "depth_coverage") } else { ("ssao_half_pass", "ssao_raw") };
        fullscreen(ctx, label, output, self.ssao_raw_id, false, &self.pipelines.ssao_pipeline, &bg, wgpu::LoadOp::Clear(wgpu::Color::WHITE), &["main_depth", "point sampler", "frame globals"]);
    }
}

pub(crate) struct SsaoBlurPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) ssao_raw_id: GraphResourceId,
    pub(crate) ssao_id: GraphResourceId,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for SsaoBlurPassNode {
    fn name(&self) -> &str {
        "ssao_blur"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let src_view = ctx.view(self.ssao_raw_id).expect("ssao raw view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-ssao-blur-bg"),
            layout: &self.pipelines.post_tex_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });
        fullscreen(ctx, "ssao_blur_pass", "ssao_blurred", self.ssao_id, false, &self.pipelines.ssao_blur_pipeline, &bg, wgpu::LoadOp::Clear(wgpu::Color::WHITE), &["ssao_raw", "linear sampler", "frame globals"]);
    }
}

/// 5-Mip Jimenez Prefilter + Dual-Kawase Pyramid Bloom pass executing inside one RenderGraph node.
pub(crate) struct BloomPyramidPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) bloom_out_id: GraphResourceId,
    pub(crate) mip_ids: [GraphResourceId; 4],
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for BloomPyramidPassNode {
    fn name(&self) -> &str {
        "bloom_5mip_kawase"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let mip0_view = ctx.view(self.bloom_out_id).expect("bloom out view");

        let run_step = |ctx: &mut PassContext<'_, '_>, pipeline, src, dst_id, load, label, target_name, bindings| {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.pipelines.post_tex_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.globals_buf.as_entire_binding() },
                ],
            });
            fullscreen(ctx, label, target_name, dst_id, false, pipeline, &bg, load, bindings);
        };

        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        run_step(ctx, &self.pipelines.bloom_prefilter_pipeline, hdr_view, self.bloom_out_id, clear, "bloom_prefilter", "bloom_mip0",
            &["hdr_color", "linear sampler", "frame globals"]);
        if ctx.is_stopped() {
            return;
        }
        let [mip1, mip2, mip3, mip4] = self.mip_ids.map(|id| ctx.view(id).expect("bloom mip view"));
        let mips = [mip0_view, mip1, mip2, mip3, mip4];
        let mip_ids = [self.bloom_out_id, self.mip_ids[0], self.mip_ids[1], self.mip_ids[2], self.mip_ids[3]];
        let steps = [
            (0, 1, "bloom_down1", false),
            (1, 2, "bloom_down2", false),
            (2, 3, "bloom_down3", false),
            (3, 4, "bloom_down4", false),
            (4, 3, "bloom_up3", true),
            (3, 2, "bloom_up2", true),
            (2, 1, "bloom_up1", true),
            (1, 0, "bloom_up0", true),
        ];
        const MIP_NAMES: [&str; 5] = ["bloom_mip0", "bloom_mip1", "bloom_mip2", "bloom_mip3", "bloom_mip4"];
        const MIP_BINDINGS: [&[&str]; 5] = [
            &[MIP_NAMES[0], "linear sampler", "frame globals"],
            &[MIP_NAMES[1], "linear sampler", "frame globals"],
            &[MIP_NAMES[2], "linear sampler", "frame globals"],
            &[MIP_NAMES[3], "linear sampler", "frame globals"],
            &[MIP_NAMES[4], "linear sampler", "frame globals"],
        ];
        for (src, dst, label, upsample) in steps {
            let (pipeline, load) = if upsample { (&self.pipelines.bloom_up_pipeline, wgpu::LoadOp::Load) }
                else { (&self.pipelines.bloom_down_pipeline, clear) };
            run_step(ctx, pipeline, mips[src], mip_ids[dst], load, label, MIP_NAMES[dst], MIP_BINDINGS[src]);
            if ctx.is_stopped() {
                break;
            }
        }
    }
}

pub(crate) struct ToneMapPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) env_hdr_view: wgpu::TextureView,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) bloom_id: GraphResourceId,
    pub(crate) ssao_input: GraphResourceId,
    pub(crate) texture_bindings: &'static [&'static str],
    pub(crate) out_id: GraphResourceId,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for ToneMapPassNode {
    fn name(&self) -> &str {
        "tonemap_agx"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let bloom_view = ctx.view(self.bloom_id).expect("bloom view");
        let ssao_view = ctx.view(self.ssao_input).expect("occlusion or coverage view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-tm-bg"),
            layout: &self.pipelines.tonemap_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.env_hdr_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.pipelines.env_sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(bloom_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(ssao_view) },
            ],
        });
        fullscreen(ctx, "tonemap_agx_pass", "tonemapped_color", self.out_id, false, &self.pipelines.tonemap_pipeline, &bg, wgpu::LoadOp::Clear(wgpu::Color::BLACK), self.texture_bindings);
    }
}

pub(crate) struct PostResolvePassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) ldr_id: GraphResourceId,
    pub(crate) out_id: GraphResourceId,
    pub(crate) output_format: wgpu::TextureFormat,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for PostResolvePassNode {
    fn name(&self) -> &str {
        "resolve_cas_fxaa"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let ldr_view = ctx.view(self.ldr_id).expect("ldr view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-resolve-bg"),
            layout: &self.pipelines.post_tex_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(ldr_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });
        let pipeline = if self.output_format == wgpu::TextureFormat::Rgba8UnormSrgb {
            self.pipelines.resolve_capture_pipeline.as_ref().unwrap_or(&self.pipelines.resolve_pipeline)
        } else { &self.pipelines.resolve_pipeline };
        fullscreen(ctx, "resolve_cas_fxaa_pass", "viewport_color", self.out_id, true, pipeline, &bg, wgpu::LoadOp::Clear(wgpu::Color::BLACK), &["tonemapped_color", "linear sampler", "frame globals"]);
    }
}
