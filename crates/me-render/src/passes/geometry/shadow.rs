use super::*;
use crate::pbr_resources::{LOCAL_SHADOW_FACES, MAX_CSM_CASCADES, MAX_LOCAL_SHADOWS, ShadowPassUniform};

pub(crate) struct ShadowPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) bind_group_cache: Arc<std::sync::Mutex<crate::pbr_pipeline::PbrBindGroupCache>>,
    pub(crate) views: SceneTextureViews,
    pub(crate) mega: Arc<MegaBuffer>,
    pub(crate) skin_palette: wgpu::Buffer,
    pub(crate) morph_deltas: wgpu::Buffer,
    pub(crate) morph_weights: wgpu::Buffer,
    pub(crate) draws: Arc<Vec<DrawPacket>>,
    pub(crate) shadow_id: GraphResourceId,
    pub(crate) counters: Arc<GeometryCounters>,
    pub(crate) indirect: Option<Arc<IndexedMeshIndirect>>,
    pub(crate) reuse: crate::pbr_pipeline::shadow_cache::ShadowReuse,
    pub(crate) cascade_count: usize,
    pub(crate) dir_shadow_vps: [[[f32; 4]; 4]; MAX_CSM_CASCADES],
    pub(crate) shadow_wind_params: [f32; 4],
    pub(crate) shadow_wind_extra: [f32; 4],
    pub(crate) shadow_size: u32,
    pub(crate) local_shadow_ids: [Option<GraphResourceId>; MAX_LOCAL_SHADOWS],
    pub(crate) local_face_counts: [usize; MAX_LOCAL_SHADOWS],
    pub(crate) sun_layers: u32,
    pub(crate) shadow_layers: [u32; MAX_LOCAL_SHADOWS],
}

impl ShadowPassNode {
    #[allow(clippy::too_many_arguments)]
    fn render_shadow_target(
        &self,
        ctx: &mut PassContext<'_, '_>,
        target_view: &wgpu::TextureView,
        vp_bufs: &[wgpu::Buffer],
        atlas: Option<(u32, u32)>,
        label: &str,
        name: &'static str,
        layer: Option<u32>,
        totals: &mut MeshTotals,
    ) {
        let retained = layer.map_or(0, |slot| self.reuse.local_faces[slot as usize]);
        let load = if retained == 0 { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load };
        let desc = wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[],
            depth_stencil_attachment: Some(depth_attachment(target_view, load)),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        };
        let info = ctx.data.is_some().then(|| DebugPass::from_descriptor(&desc, Some(ctx.node), "", name, layer));
        let clear_started = info.as_ref().map(|_| me_gpu::time::Instant::now());
        let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
        let clear_encode_us = elapsed_us(clear_started);
        let mut drew = false;
        let view_base = layer.map_or(0, |slot| MAX_CSM_CASCADES + slot as usize * LOCAL_SHADOW_FACES);
        let directional = layer.is_none();
        let point = !directional && vp_bufs.len() == LOCAL_SHADOW_FACES;
        let light_layer_mask = layer.map_or(self.sun_layers, |slot| self.shadow_layers[slot as usize]);
        let mut indirect = self.indirect.as_deref().map(IndexedMeshIndirect::begin_pass);
        'views: for (ci, vp_buf) in vp_bufs.iter().enumerate() {
            if retained & (1 << ci) != 0 { continue; }
            // Reset prefix binding state per view: dynamic mesh and terrain draws replace VB/IB at the end of each view.
            let mut prefixes = PassMeshPrefixes::for_pass(&self.mega, ctx.data);
            let bg = crate::pbr_pipeline::PbrBindGroupCache::shadow(
                &self.bind_group_cache, ctx.gpu, &self.pipelines.shadow_bgl, vp_buf, &self.pipelines.objects_buf,
                &self.views.albedo, &self.views.material_sampler, &self.skin_palette, &self.morph_deltas, &self.morph_weights, label,
            );
            if let Some((columns, side)) = atlas {
                let x = ci as u32 % columns * side;
                let y = ci as u32 / columns * side;
                pass.set_viewport(x as f32, y as f32, side as f32, side as f32, 0.0, 1.0);
                pass.set_scissor_rect(x, y, side, side);
                // Attachment clears affect the entire atlas. Clear each dirty tile even when its last caster left.
                if retained != 0 {
                    pass.set_pipeline(self.pipelines.shadow_clear_pipeline(ctx.gpu));
                    pass.draw(0..3, 0..1);
                }
            }
            let mut current = None;
            pass.set_bind_group(0, &bg, &[]);
            let view_bit = 1u64 << (view_base + ci);
            let variant = |p: &DrawPacket| (p.shadow_mask & view_bit != 0).then(|| {
                let two_sided = p.cast_shadows == 2 || p.double_sided;
                let depth_only = directional && p.instanceable && !two_sided && !p.alpha_cutout && !p.dither_fade;
                (two_sided, depth_only)
            });
            for (pkt, count, (want_two_sided, depth_only)) in mesh_runs(&self.draws, false, variant) {
                let skinned = pkt.skin_mesh.is_some();
                let local_base = skinned || pkt.morphed || pkt.uv2_mesh.is_some();
                let state = (want_two_sided, skinned, depth_only);
                let queued = indirect.as_mut().is_some_and(|batch| {
                    let args = prefixes.as_ref().and_then(|prefix| prefix.indirect_args(pkt.mesh, local_base, pkt.obj_idx, count));
                    batch.push(&mut pass, totals, current.is_none_or(|(previous, _)| previous != state), args)
                });
                let pipeline = match current {
                    Some((previous, pipeline)) if previous == state => pipeline,
                    _ => {
                        let pipeline = if depth_only {
                            self.pipelines.directional_shadow_depth_pipeline(ctx.gpu)
                        } else if point {
                            self.pipelines.point_shadow_pipeline(ctx.gpu, want_two_sided, skinned)
                        } else {
                            self.pipelines.shadow_pipeline(ctx.gpu, want_two_sided, skinned)
                        };
                        pass.set_pipeline(&pipeline.raw);
                        current = Some((state, pipeline));
                        pipeline
                    }
                };
                let alloc = pkt.mesh;
                let offsets = bind_mesh_streams(&mut pass, &self.mega, pkt, alloc, prefixes.as_mut());
                drew = true;
                totals.record(count, alloc.index_count);
                if !queued && draw_mesh(ctx.data, &mut pass, pkt, pipeline, "shadow_caster", SHADOW_BINDINGS, alloc, offsets, count) {
                    break 'views;
                }
            }
            // Keep the queued draws inside this tile's viewport, scissor and bind group.
            if let Some(batch) = indirect.as_mut() { batch.flush(&mut pass, totals); }
            if let Some(dm) = self.pipelines.dynamic_meshes_if_init()
                && dm.draw_shadow(ctx.gpu, &self.pipelines, &mut pass, point, light_layer_mask) > 0
            {
                drew = true;
            }
            if directional && let Some(tp) = self.pipelines.terrain_if_init() {
                tp.draw_shadow(ctx.gpu, vp_buf, &mut pass, ci);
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
        let mut totals = MeshTotals::default();
        let mut reused = 0;
        if ctx.node.exec_step == 0 && self.reuse.sun.as_ref() == Some(shadow_view) {
            reused = self.cascade_count;
        } else {
            let vp_bufs = &self.pipelines.dir_shadow_vp_bufs[..self.cascade_count];
            for (buffer, &light_vp) in vp_bufs.iter().zip(&self.dir_shadow_vps) {
                let vp = ShadowPassUniform { light_vp, wind_params: self.shadow_wind_params, wind_extra: self.shadow_wind_extra };
                ctx.gpu.queue.write_buffer(buffer, 0, bytemuck::bytes_of(&vp));
            }
            self.render_shadow_target(
                ctx, shadow_view, vp_bufs,
                (self.cascade_count == 4).then_some((2, (self.shadow_size / 2).max(1))),
                "shadow_csm_pass", "shadow_csm_depth", None, &mut totals,
            );
        }
        const LOCAL_PASS_LABELS: [&str; MAX_LOCAL_SHADOWS] = [
            "shadow_local_pass[0]", "shadow_local_pass[1]", "shadow_local_pass[2]", "shadow_local_pass[3]",
            "shadow_local_pass[4]", "shadow_local_pass[5]", "shadow_local_pass[6]", "shadow_local_pass[7]",
        ];
        for (slot, id) in self.local_shadow_ids.into_iter().enumerate() {
            if ctx.is_stopped() { break; }
            let face_count = self.local_face_counts[slot];
            let Some(id) = id.filter(|_| face_count != 0) else { continue };
            let retained = self.reuse.local_faces[slot].count_ones() as usize;
            reused += retained;
            if retained == face_count { continue; }
            let view = ctx.view(id).expect("local shadow view");
            let name = ctx.node.resource(id).and_then(|resource| resource.label).expect("local shadow label");
            self.render_shadow_target(
                ctx, view, &self.pipelines.local_shadow_vp_bufs[slot][..face_count],
                (face_count == LOCAL_SHADOW_FACES).then_some((3, self.pipelines._local_shadow_tex.width() / 3)),
                LOCAL_PASS_LABELS[slot], name, Some(slot as u32), &mut totals,
            );
        }
        let _ = self.counters.shadow.set((totals, reused));
    }
}
