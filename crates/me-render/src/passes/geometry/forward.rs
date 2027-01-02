use super::*;
use wgpu::util::DrawIndexedIndirectArgs as IndexedMeshArgs;

pub(crate) struct ForwardPbrPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) surface_pipelines: Vec<Arc<DebugPipeline>>,
    pub(crate) bind_group_cache: Arc<std::sync::Mutex<crate::pbr_pipeline::PbrBindGroupCache>>,
    pub(crate) views: SceneTextureViews,
    pub(crate) mega: Arc<MegaBuffer>,
    pub(crate) skin_palette: wgpu::Buffer,
    pub(crate) morph_deltas: wgpu::Buffer,
    pub(crate) morph_weights: wgpu::Buffer,
    pub(crate) draws: Arc<Vec<DrawPacket>>,
    #[cfg(feature = "vfx")]
    pub(crate) particles: Option<crate::particle_3d_frame::ParticleSubmission3D>,
    pub(crate) shadow_id: GraphResourceId,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) hdr_ms_id: Option<GraphResourceId>,
    pub(crate) depth_ms_id: Option<GraphResourceId>,
    pub(crate) clear: [f32; 4],
    pub(crate) load_hdr_color: bool,
    pub(crate) debug_mode: u32,
    pub(crate) receiver_layers_id: Option<GraphResourceId>,
    pub(crate) split_transparent: bool,
    pub(crate) counters: Arc<GeometryCounters>,
    pub(crate) indirect: Option<Arc<IndexedMeshIndirect>>,
    pub(crate) hiz_indirect: Option<wgpu::Buffer>,
}

/// Secondary forward pass executed only when projected decals split opaque from transparent draws.
/// Always runs on single-sample resolved `hdr_color` and `main_depth` with `LoadOp::Load`.
pub(crate) struct ForwardTransparentPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) surface_pipelines: Vec<Arc<DebugPipeline>>,
    pub(crate) bind_group_cache: Arc<std::sync::Mutex<crate::pbr_pipeline::PbrBindGroupCache>>,
    pub(crate) views: SceneTextureViews,
    pub(crate) mega: Arc<MegaBuffer>,
    pub(crate) skin_palette: wgpu::Buffer,
    pub(crate) morph_deltas: wgpu::Buffer,
    pub(crate) morph_weights: wgpu::Buffer,
    pub(crate) draws: Arc<Vec<DrawPacket>>,
    #[cfg(feature = "vfx")]
    pub(crate) particles: Option<crate::particle_3d_frame::ParticleSubmission3D>,
    pub(crate) shadow_id: GraphResourceId,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) debug_mode: u32,
    pub(crate) skip_standard_transparents: bool,
    pub(crate) counters: Arc<GeometryCounters>,
}

#[allow(clippy::too_many_arguments)]
fn draw_transparent_particles_wire(
    pass: &mut wgpu::RenderPass<'_>,
    debug: &mut Option<&mut dyn FrameDebug3d>,
    gpu: &me_gpu::GpuDevice,
    pipelines: &SharedPipelines,
    surface_pipelines: &[Arc<DebugPipeline>],
    mega: &MegaBuffer,
    draws: &[DrawPacket],
    bg: &wgpu::BindGroup,
    #[cfg(feature = "vfx")] particles: &Option<crate::particle_3d_frame::ParticleSubmission3D>,
    msaa: bool,
    debug_mode: u32,
    skip_standard_transparents: bool,
    drew: &mut bool,
    totals: &mut MeshTotals,
) {
    if debug_mode != 4 {
        let mut iter = draws
            .iter()
            .filter(|pkt| pkt.draws_transparent() && (!skip_standard_transparents || pkt.surface_pipeline.is_some()));
        let mut single = [None; 1];
        let mut owned_sorted: Vec<&DrawPacket> = Vec::new();
        let slice: &[&DrawPacket] = if let Some(first) = iter.next() {
            if let Some(second) = iter.next() {
                owned_sorted.push(first);
                owned_sorted.push(second);
                owned_sorted.extend(iter);
                owned_sorted.sort_by(|a, b| {
                    b.sort_depth
                        .total_cmp(&a.sort_depth)
                        .then_with(|| a.entity.to_bits().cmp(&b.entity.to_bits()))
                        .then_with(|| a.obj_idx.cmp(&b.obj_idx))
                });
                &owned_sorted
            } else {
                single[0] = Some(first);
                // Safe because `single[0]` is `Some(first)` right above.
                std::slice::from_ref(single[0].as_ref().unwrap())
            }
        } else {
            &[]
        };
        let mut current = None;
        for &pkt in slice {
            let skinned = pkt.skin_mesh.is_some();
            let lightmapped = !skinned && pkt.uv2_mesh.is_some();
            let state = (skinned, lightmapped, pkt.surface_pipeline);
            let pipeline = pkt.surface_pipeline.map_or_else(|| {
                if lightmapped {
                    pipelines.forward.get_lightmapped_with_receiver(gpu, msaa, ForwardMode::Transparent, false)
                } else {
                    pipelines.forward.get(gpu, msaa, ForwardMode::Transparent, skinned)
                }
            }, |index| surface_pipelines[index].as_ref());
            if current != Some(state) {
                pass.set_pipeline(&pipeline.raw);
                current = Some(state);
            }
            let alloc = pkt.mesh;
            let offsets = bind_mesh_streams(pass, mega, pkt, alloc, None);
            *drew = true;
            totals.record(1, alloc.index_count);
            if draw_mesh(debug, pass, pkt, pipeline, "pbr_transparent", FORWARD_BINDINGS, alloc, offsets, 1) { return; }
        }
    }
    #[cfg(feature = "vfx")]
    if let Some(particles) = particles {
        *drew = true;
        if particles.draw(pass, debug) { return; }
    }
    if debug_mode == 4 || debug_mode == 6 {
        #[cfg(feature = "vfx")]
        if particles.is_some() { pass.set_bind_group(0, bg, &[]); }
        let mut current = None;
        for pkt in draws.iter().filter(|pkt| pkt.draws_wire()) {
            let skinned = pkt.skin_mesh.is_some();
            let pipeline = pipelines.forward.get(gpu, msaa, ForwardMode::Wire, skinned);
            if current != Some(skinned) {
                pass.set_pipeline(&pipeline.raw);
                current = Some(skinned);
            }
            let offsets = bind_mesh_streams(pass, mega, pkt, pkt.wire, None);
            *drew = true;
            totals.record(1, 0);
            if draw_mesh(debug, pass, pkt, pipeline, "wireframe", FORWARD_BINDINGS, pkt.wire, offsets, 1) { return; }
        }
    }
    let _ = bg;
}

fn resolve_msaa_depth(
    ctx: &mut PassContext<'_, '_>,
    pipelines: &SharedPipelines,
    bind_group_cache: &std::sync::Mutex<crate::pbr_pipeline::PbrBindGroupCache>,
    depth_ms_view: &wgpu::TextureView,
    depth_view: &wgpu::TextureView,
) {
    let resolve = pipelines.depth_resolve(ctx.gpu);
    let resolve_bg = crate::pbr_pipeline::PbrBindGroupCache::depth_resolve(
        bind_group_cache, ctx.gpu, &resolve.depth_resolve_bgl, depth_ms_view,
    );
    let mut rpass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("depth_resolve_pass"),
        color_attachments: &[],
        depth_stencil_attachment: Some(depth_attachment(depth_view, wgpu::LoadOp::Clear(1.0))),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    rpass.set_pipeline(&resolve.depth_resolve_pipeline.raw);
    rpass.set_bind_group(0, &resolve_bg, &[]);
    rpass.draw(0..3, 0..1);
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for ForwardPbrPassNode {
    fn name(&self) -> &str {
        if self.debug_mode == crate::DebugViewMode::Overdraw as u32 { "overdraw_count" } else { "forward_pbr" }
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let overdraw = self.debug_mode == crate::DebugViewMode::Overdraw as u32;
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let msaa_views = self.hdr_ms_id.zip(self.depth_ms_id)
            .map(|(hm, dm)| (ctx.view(hm).expect("hdr msaa view"), ctx.view(dm).expect("depth msaa view")));
        let msaa = msaa_views.is_some();
        let bg = bind_forward_group(
            &self.bind_group_cache, ctx.gpu, &self.pipelines, &self.views, shadow_view,
            &self.skin_palette, &self.morph_deltas, &self.morph_weights,
        );
        let (color_target, resolve_target, pass_depth_view) = match msaa_views {
            Some((hm, dm)) => (hm, Some(hdr_view), dm),
            None => (hdr_view, None, depth_view),
        };
        let receiver_view = self.receiver_layers_id.map(|id| ctx.view(id).expect("decal receiver layers"));
        let color_load = if self.load_hdr_color && !msaa {
            wgpu::LoadOp::Load
        } else {
            wgpu::LoadOp::Clear(wgpu::Color {
                r: self.clear[0] as f64, g: self.clear[1] as f64,
                b: self.clear[2] as f64, a: self.clear[3] as f64,
            })
        };
        let attachments = [
            Some(wgpu::RenderPassColorAttachment {
                view: color_target, depth_slice: None, resolve_target,
                ops: wgpu::Operations { load: color_load, store: wgpu::StoreOp::Store },
            }),
            receiver_view.map(|view| wgpu::RenderPassColorAttachment {
                view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            }),
        ];
        let desc = wgpu::RenderPassDescriptor {
            label: Some(if overdraw { "overdraw_count_pass" } else { "forward_pbr_pass" }),
            color_attachments: &attachments[..1 + usize::from(receiver_view.is_some())],
            depth_stencil_attachment: Some(depth_attachment(pass_depth_view, wgpu::LoadOp::Clear(1.0))),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        };
        let info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&desc, Some(ctx.node), "hdr_color", "main_depth", None);
            info.color_graph_id = Some(self.hdr_id);
            if msaa && let Some(depth) = info.depth.as_mut() {
                depth.view = depth_view;
            }
            info
        });
        let clear_started = info.as_ref().map(|_| me_gpu::time::Instant::now());
        let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
        let clear_encode_us = elapsed_us(clear_started);

        let mut drew = false;
        let mut totals = MeshTotals::default();
        'geometry: {
            pass.set_bind_group(0, &bg, &[]);
            if overdraw {
                let pipelines = self.pipelines.overdraw_pipelines(ctx.gpu);
                let mut current = None;
                for packet in self.draws.iter().filter(|packet| packet.draws_color()) {
                    let faces = usize::from(packet.double_sided || packet.transparent);
                    let skinned = usize::from(packet.skin_mesh.is_some());
                    let pipeline = &pipelines[faces][skinned];
                    if current != Some((faces, skinned)) {
                        pass.set_pipeline(&pipeline.raw);
                        current = Some((faces, skinned));
                    }
                    let offsets = bind_mesh_streams(&mut pass, &self.mega, packet, packet.mesh, None);
                    drew = true;
                    totals.record(1, packet.mesh.index_count);
                    if draw_mesh(ctx.data, &mut pass, packet, pipeline, "overdraw_fragment_count", FORWARD_BINDINGS, packet.mesh, offsets, 1) {
                        break 'geometry;
                    }
                }
                break 'geometry;
            }
            if self.debug_mode != 4 {
                // 1. Opaque & alpha-cutout geometry first (writes depth)
                let mut prefixes = PassMeshPrefixes::for_pass(&self.mega, ctx.data);
                let mut indirect = self.indirect.as_deref().map(IndexedMeshIndirect::begin_pass);
                let mut current = None;
                for (pkt, count, (mode, surface)) in mesh_runs(&self.draws, self.hiz_indirect.is_some(), |packet| packet.opaque_forward(msaa)) {
                    let skinned = pkt.skin_mesh.is_some();
                    let lightmapped = !skinned && pkt.uv2_mesh.is_some();
                    let state = (mode, skinned, lightmapped, surface);
                    let hiz_arg = self.hiz_indirect.as_ref().zip(pkt.hiz_arg_index);
                    let queued = if hiz_arg.is_some() {
                        if let Some(batch) = indirect.as_mut() { batch.flush(&mut pass, &mut totals); }
                        false
                    } else {
                        indirect.as_mut().is_some_and(|batch| {
                            let args = prefixes.as_ref().and_then(|prefix| prefix.indirect_args(pkt.mesh, skinned || pkt.morphed || lightmapped, pkt.obj_idx, count));
                            batch.push(&mut pass, &mut totals, current != Some(state), args)
                        })
                    };
                    let pipeline = surface.map_or_else(|| {
                        if lightmapped {
                            self.pipelines.forward.get_lightmapped_with_receiver(ctx.gpu, msaa, mode, receiver_view.is_some())
                        } else {
                            self.pipelines.forward.get_with_receiver(ctx.gpu, msaa, mode, skinned, receiver_view.is_some())
                        }
                    }, |index| self.surface_pipelines[index].as_ref());
                    if current != Some(state) {
                        pass.set_pipeline(&pipeline.raw);
                        current = Some(state);
                    }
                    let alloc = pkt.mesh;
                    let offsets = bind_mesh_streams(&mut pass, &self.mega, pkt, alloc, prefixes.as_mut());
                    drew = true;
                    totals.record(count, alloc.index_count);
                    if let Some((hiz_buf, arg_idx)) = hiz_arg {
                        pass.draw_indexed_indirect(hiz_buf, u64::from(arg_idx) * size_of::<IndexedMeshArgs>() as u64);
                    } else if !queued && draw_mesh(ctx.data, &mut pass, pkt, pipeline, "pbr_opaque", FORWARD_BINDINGS, alloc, offsets, count) {
                        break 'geometry;
                    }
                }
                if let Some(batch) = indirect.as_mut() { batch.flush(&mut pass, &mut totals); }

                if let Some(dm) = self.pipelines.dynamic_meshes_if_init()
                    && dm.draw_forward(ctx.gpu, &self.pipelines, &mut pass, msaa, receiver_view.is_some()) > 0
                {
                    drew = true;
                }
                if let Some(tp) = self.pipelines.terrain_if_init() {
                    if tp.draw_forward(ctx.gpu, &self.pipelines, &self.bind_group_cache, &self.views, shadow_view, &mut pass, msaa, receiver_view.is_some()) > 0 {
                        drew = true;
                    }
                    pass.set_bind_group(0, &bg, &[]);
                }
                // The Depth view ends with the last depth-writing surface (including cutouts).
                if self.debug_mode == crate::DebugViewMode::Depth as u32 { break 'geometry; }
                // Projected decals, water, WBOIT, or mid-frame custom passes split opaque from transparent draws.
                if receiver_view.is_some() || self.split_transparent { break 'geometry; }
            }

            let mut skip_noop = drew;
            draw_transparent_particles_wire(
                &mut pass, ctx.data, ctx.gpu, &self.pipelines, &self.surface_pipelines, &self.mega, &self.draws, &bg,
                #[cfg(feature = "vfx")] &self.particles, msaa, self.debug_mode, false, &mut skip_noop, &mut totals,
            );
            drew = skip_noop;
        }
        let _ = self.counters.forward.set(totals);
        if !drew && info.is_some() {
            record_clear(ctx.data, "forward color and depth clear", clear_encode_us);
        }
        close_pass(pass, info.as_ref());

        // Resolve 4x MSAA depth into single-sample main_depth before end_pass so SSAO, editor
        // overlays, and Frame Debugger depth previews all read resolved single-sample depth.
        if let Some((_, depth_ms_view)) = msaa_views {
            resolve_msaa_depth(ctx, &self.pipelines, &self.bind_group_cache, depth_ms_view, depth_view);
        }
        finish_pass(ctx, info);
    }
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for ForwardTransparentPassNode {
    fn name(&self) -> &str {
        "forward_transparent"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let bg = bind_forward_group(
            &self.bind_group_cache, ctx.gpu, &self.pipelines, &self.views, shadow_view,
            &self.skin_palette, &self.morph_deltas, &self.morph_weights,
        );
        let desc = wgpu::RenderPassDescriptor {
            label: Some("forward_transparent_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(depth_attachment(depth_view, wgpu::LoadOp::Load)),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        };
        let info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&desc, Some(ctx.node), "hdr_color", "main_depth", None);
            info.color_graph_id = Some(self.hdr_id);
            info
        });
        let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
        pass.set_bind_group(0, &bg, &[]);
        let mut drew = false;
        let mut totals = MeshTotals::default();
        draw_transparent_particles_wire(
            &mut pass, ctx.data, ctx.gpu, &self.pipelines, &self.surface_pipelines, &self.mega, &self.draws, &bg,
            #[cfg(feature = "vfx")] &self.particles, false, self.debug_mode, self.skip_standard_transparents, &mut drew, &mut totals,
        );
        self.counters.add_transparent(&totals);
        close_pass(pass, info.as_ref());
        finish_pass(ctx, info);
    }
}
