use super::*;

const SHADOW_BINDINGS: &[&str] = &["light view-projection", "objects", "albedo texture array", "material sampler"];
const FORWARD_BINDINGS: &[&str] = &[
    "frame globals", "objects", "point lights", "shadow_csm_depth", "shadow comparison sampler",
    "albedo texture array", "normal texture array", "material sampler", "ORM texture array",
    "emissive texture array", "environment HDR", "environment sampler", "local shadow array",
];

fn draw_mesh(
    debug: &mut Option<&mut dyn FrameDebug3d>, pass: &mut wgpu::RenderPass<'_>, pkt: &DrawPacket,
    pipeline: &DebugPipeline, stage: &'static str, group: &'static [&'static str], indices: MeshAllocation,
) -> bool {
    let mesh = debug.is_some().then(|| DebugMeshDraw {
        mesh_id: pkt.mesh_id, entity: pkt.entity, obj_idx: pkt.obj_idx,
        vertex_count: pkt.mesh.vertex_count, triangle_count: pkt.mesh.index_count / 3,
        vertex_offset_bytes: pkt.mesh.vertex_offset_bytes, index_offset_bytes: indices.index_offset_bytes,
        double_sided: pkt.double_sided || (stage == "shadow_caster" && pkt.cast_shadows == 2),
        transparent: pkt.transparent, texture_layers: pkt.texture_layers,
    });
    let kind = DebugEventKind::DrawIndexed { indices: (0, indices.index_count), base_vertex: 0, instances: (pkt.obj_idx, pkt.obj_idx + 1) };
    encode_draw(debug, pass, kind, stage, stage, Some(pipeline), group, mesh)
}

pub(crate) struct ShadowPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) views: SceneTextureViews,
    pub(crate) mega: Arc<MegaBuffer>,
    pub(crate) draws: Arc<Vec<DrawPacket>>,
    pub(crate) shadow_id: GraphResourceId,
    pub(crate) sun_shadows: bool,
    pub(crate) local_shadow_ids: [Option<GraphResourceId>; MAX_LOCAL_SHADOWS],
}

impl ShadowPassNode {
    fn render_shadow_target(
        &self,
        ctx: &mut PassContext<'_, '_>,
        target_view: &wgpu::TextureView,
        vp_buf: &wgpu::Buffer,
        draw_casters: bool,
        label: &str,
        name: &'static str,
        layer: Option<u32>,
    ) {
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.pipelines.shadow_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: vp_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.objects_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.views.albedo) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.pipelines.mat_sampler) },
            ],
        });
        let desc = wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: target_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        };
        let info = ctx.data.is_some().then(|| DebugPass::from_descriptor(&desc, Some(ctx.node), "", name, layer));
        let clear_started = info.as_ref().map(|_| std::time::Instant::now());
        let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
        let clear_encode_us = elapsed_us(clear_started);
        let mut drew = false;
        if draw_casters {
            let mut current_two_sided = false;
            pass.set_pipeline(&self.pipelines.shadow_pipeline.raw);
            pass.set_bind_group(0, &bg, &[]);
            for pkt in self.draws.iter() {
                if pkt.cast_shadows == 0 || pkt.transparent {
                    continue;
                }
                let want_two_sided = pkt.cast_shadows == 2 || pkt.double_sided;
                let pipeline = if want_two_sided { &self.pipelines.shadow_double_sided_pipeline } else { &self.pipelines.shadow_pipeline };
                if want_two_sided != current_two_sided {
                    pass.set_pipeline(&pipeline.raw);
                    current_two_sided = want_two_sided;
                }
                let alloc = pkt.mesh;
                let v_bytes = alloc.vertex_count as u64 * std::mem::size_of::<CookedVertex>() as u64;
                let i_bytes = alloc.index_count as u64 * std::mem::size_of::<u32>() as u64;
                pass.set_vertex_buffer(0, self.mega.vertex_buffer.slice(alloc.vertex_offset_bytes..alloc.vertex_offset_bytes + v_bytes));
                pass.set_index_buffer(self.mega.index_buffer.slice(alloc.index_offset_bytes..alloc.index_offset_bytes + i_bytes), wgpu::IndexFormat::Uint32);
                drew = true;
                if draw_mesh(ctx.data, &mut pass, pkt, pipeline, "shadow_caster", SHADOW_BINDINGS, alloc) {
                    break;
                }
            }
        }
        if !drew && info.is_some() {
            record_clear(ctx.data, "shadow depth clear", clear_encode_us);
        }
        close_pass(pass, info.as_ref());
        finish_pass(ctx, info);
    }
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for ShadowPassNode {
    fn name(&self) -> &str {
        "shadow_csm"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        self.render_shadow_target(
            ctx,
            shadow_view,
            &self.pipelines.dir_shadow_vp_buf,
            self.sun_shadows,
            "shadow_csm_pass",
            "shadow_csm_depth",
            None,
        );
        const LOCAL_PASS_LABELS: [&str; MAX_LOCAL_SHADOWS] = [
            "shadow_local_pass[0]", "shadow_local_pass[1]", "shadow_local_pass[2]", "shadow_local_pass[3]",
            "shadow_local_pass[4]", "shadow_local_pass[5]", "shadow_local_pass[6]", "shadow_local_pass[7]",
        ];
        for (slot, id) in self.local_shadow_ids.into_iter().enumerate() {
            if ctx.is_stopped() {
                break;
            }
            if let Some(id) = id {
                let view = ctx.view(id).expect("local shadow view");
                let name = ctx.node.resource(id).and_then(|resource| resource.label).expect("local shadow label");
                self.render_shadow_target(
                    ctx,
                    view,
                    &self.pipelines.local_shadow_vp_bufs[slot],
                    true,
                    LOCAL_PASS_LABELS[slot],
                    name,
                    Some(slot as u32),
                );
            }
        }
    }
}

pub(crate) struct ForwardPbrPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) views: SceneTextureViews,
    pub(crate) mega: Arc<MegaBuffer>,
    pub(crate) draws: Arc<Vec<DrawPacket>>,
    pub(crate) shadow_id: GraphResourceId,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) clear: [f32; 4],
    pub(crate) debug_mode: u32,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for ForwardPbrPassNode {
    fn name(&self) -> &str {
        "forward_pbr"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-pbr-bg"),
            layout: &self.pipelines.pbr_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.pipelines.globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.objects_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.lights_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(shadow_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.pipelines.shadow_sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&self.views.albedo) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&self.views.normal) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.pipelines.mat_sampler) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&self.views.orm) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&self.views.emissive) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&self.views.env_hdr) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(&self.pipelines.env_sampler) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&self.pipelines.local_shadow_array_view) },
            ],
        });
        let desc = wgpu::RenderPassDescriptor {
            label: Some("forward_pbr_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: self.clear[0] as f64,
                        g: self.clear[1] as f64,
                        b: self.clear[2] as f64,
                        a: self.clear[3] as f64,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        };
        let info = ctx.data.is_some().then(|| DebugPass::from_descriptor(&desc, Some(ctx.node), "hdr_color", "main_depth", None));
        let clear_started = info.as_ref().map(|_| std::time::Instant::now());
        let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
        let clear_encode_us = elapsed_us(clear_started);

        let mut drew = false;
        'geometry: {
            let stride = std::mem::size_of::<CookedVertex>() as u64;
            if self.debug_mode != 4 {
                // 1. Opaque & alpha-cutout geometry first (writes depth)
                let mut current_double = false;
                pass.set_pipeline(&self.pipelines.pbr_pipeline.raw);
                pass.set_bind_group(0, &bg, &[]);
                for pkt in self.draws.iter() {
                    if pkt.cast_shadows == 3 || pkt.transparent {
                        continue;
                    }
                    let pipeline = if pkt.double_sided { &self.pipelines.pbr_double_sided_pipeline } else { &self.pipelines.pbr_pipeline };
                    if pkt.double_sided != current_double {
                        pass.set_pipeline(&pipeline.raw);
                        current_double = pkt.double_sided;
                    }
                    let alloc = pkt.mesh;
                    let v_bytes = alloc.vertex_count as u64 * stride;
                    let i_bytes = alloc.index_count as u64 * 4;
                    pass.set_vertex_buffer(0, self.mega.vertex_buffer.slice(alloc.vertex_offset_bytes..alloc.vertex_offset_bytes + v_bytes));
                    pass.set_index_buffer(self.mega.index_buffer.slice(alloc.index_offset_bytes..alloc.index_offset_bytes + i_bytes), wgpu::IndexFormat::Uint32);
                    drew = true;
                    if draw_mesh(ctx.data, &mut pass, pkt, pipeline, "pbr_opaque", FORWARD_BINDINGS, alloc) {
                        break 'geometry;
                    }
                }

                // 2. Transparent glass & decals second (alpha-blended, depth test on, depth write off)
                let mut bound_trans = false;
                for pkt in self.draws.iter() {
                    if pkt.cast_shadows == 3 || !pkt.transparent {
                        continue;
                    }
                    if !bound_trans {
                        pass.set_pipeline(&self.pipelines.pbr_transparent_pipeline.raw);
                        pass.set_bind_group(0, &bg, &[]);
                        bound_trans = true;
                    }
                    let alloc = pkt.mesh;
                    let v_bytes = alloc.vertex_count as u64 * stride;
                    let i_bytes = alloc.index_count as u64 * 4;
                    pass.set_vertex_buffer(0, self.mega.vertex_buffer.slice(alloc.vertex_offset_bytes..alloc.vertex_offset_bytes + v_bytes));
                    pass.set_index_buffer(self.mega.index_buffer.slice(alloc.index_offset_bytes..alloc.index_offset_bytes + i_bytes), wgpu::IndexFormat::Uint32);
                    drew = true;
                    if draw_mesh(ctx.data, &mut pass, pkt, &self.pipelines.pbr_transparent_pipeline, "pbr_transparent", FORWARD_BINDINGS, alloc) {
                        break 'geometry;
                    }
                }
            }

            if self.debug_mode == 4 || self.debug_mode == 6 {
                pass.set_pipeline(&self.pipelines.wire_pipeline.raw);
                pass.set_bind_group(0, &bg, &[]);
                for pkt in self.draws.iter() {
                    if pkt.cast_shadows == 3 || pkt.wire.index_count == 0 {
                        continue;
                    }
                    let v_bytes = pkt.mesh.vertex_count as u64 * stride;
                    let w_bytes = pkt.wire.index_count as u64 * 4;
                    pass.set_vertex_buffer(0, self.mega.vertex_buffer.slice(pkt.mesh.vertex_offset_bytes..pkt.mesh.vertex_offset_bytes + v_bytes));
                    pass.set_index_buffer(self.mega.index_buffer.slice(pkt.wire.index_offset_bytes..pkt.wire.index_offset_bytes + w_bytes), wgpu::IndexFormat::Uint32);
                    drew = true;
                    if draw_mesh(ctx.data, &mut pass, pkt, &self.pipelines.wire_pipeline, "wireframe", FORWARD_BINDINGS, pkt.wire) {
                        break 'geometry;
                    }
                }
            }
        }
        if !drew && info.is_some() {
            record_clear(ctx.data, "forward color and depth clear", clear_encode_us);
        }
        close_pass(pass, info.as_ref());
        finish_pass(ctx, info);
    }
}
