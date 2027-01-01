use super::*;
use wgpu::util::DrawIndexedIndirectArgs as IndexedMeshArgs;
use crate::pbr_resources::{ForwardMode, LOCAL_SHADOW_FACES, MAX_CSM_CASCADES, ShadowPassUniform};

#[cfg(not(target_arch = "wasm32"))]
mod forward_prewarm;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use forward_prewarm::ForwardPrewarm;

const SHADOW_BINDINGS: &[&str] = &["light view-projection", "objects", "albedo texture array", "material sampler", "skin matrices", "morph deltas", "morph weights"];
pub(super) const FORWARD_BINDINGS: &[&str] = &[
    "frame globals", "objects", "point lights", "shadow_csm_depth", "shadow comparison sampler",
    "albedo texture array", "normal texture array", "material sampler", "ORM texture array",
    "emissive texture array", "environment HDR", "environment sampler", "local shadow array", "skin matrices",
    "reflection probe", "cluster grid", "cluster indices", "morph deltas", "morph weights", "lightmap array",
];

impl DrawPacket {
    fn draws_color(&self) -> bool { self.color_visible && self.cast_shadows != 3 }

    fn opaque_forward(&self, msaa: bool) -> Option<(ForwardMode, Option<usize>)> {
        (self.draws_color() && !self.transparent).then(|| {
            let mode = if self.dither_fade && !self.alpha_cutout {
                ForwardMode::dithered(self.double_sided)
            } else {
                ForwardMode::opaque(self.double_sided, msaa && self.alpha_cutout)
            };
            (mode, self.surface_pipeline)
        })
    }

    fn draws_transparent(&self) -> bool { self.draws_color() && self.transparent }

    fn draws_wire(&self) -> bool { self.draws_color() && self.wire.index_count != 0 }
}

// Each shader indexes its object via instance_index. Never step across a filtered object,
// a skin stream, a pipeline change or a different mesh, even if later draws match again.
fn mesh_runs<'a, K: Eq + Copy + 'a>(draws: &'a [DrawPacket], variant: impl Fn(&DrawPacket) -> Option<K> + 'a)
    -> impl Iterator<Item = (&'a DrawPacket, u32, K)> + 'a
{
    let mut visible = draws.iter().filter_map(move |p| variant(p).map(|key| (p, key))).peekable();
    std::iter::from_fn(move || {
        let (first, key) = visible.next()?;
        let mut count = 1;
        if first.instanceable && first.hiz_arg_index.is_none() {
            while visible.next_if(|(p, k)| p.instanceable && p.hiz_arg_index.is_none() && *k == key && p.mesh_id == first.mesh_id && p.obj_idx == first.obj_idx + count).is_some() {
                count += 1;
            }
        }
        Some((first, count, key))
    })
}

fn draw_mesh(
    debug: &mut Option<&mut dyn FrameDebug3d>, pass: &mut wgpu::RenderPass<'_>, pkt: &DrawPacket,
    pipeline: &DebugPipeline, stage: &'static str, group: &'static [&'static str], indices: MeshAllocation, offsets: (u32, i32), instances: u32,
) -> bool {
    let (first_index, base_vertex) = offsets;
    let mesh = debug.as_ref().is_some_and(|debug| debug.captures_draw_events()).then(|| DebugMeshDraw {
        mesh_id: pkt.mesh_id, entity: pkt.entity, obj_idx: pkt.obj_idx,
        vertex_count: pkt.mesh.vertex_count, triangle_count: pkt.mesh.index_count / 3,
        vertex_offset_bytes: pkt.mesh.vertex_offset_bytes, index_offset_bytes: indices.index_offset_bytes,
        skin_stream_offset_bytes: pkt.skin_mesh.map(|stream| stream.vertex_offset_bytes), skin_info: pkt.skin_info,
        double_sided: pkt.double_sided || (stage == "shadow_caster" && pkt.cast_shadows == 2),
        transparent: pkt.transparent, texture_layers: pkt.texture_layers, lod_source: pkt.lod_source,
        #[cfg(feature = "editor-gizmos")]
        geometry_source: pkt.geometry_source.filter(|_| stage != "wireframe"),
    });
    let kind = DebugEventKind::DrawIndexed { indices: (first_index, first_index + indices.index_count), base_vertex, instances: (pkt.obj_idx, pkt.obj_idx + instances) };
    encode_draw(debug, pass, kind, stage, stage, Some(pipeline), group, mesh)
}

const MIN_INDIRECT_DRAWS: usize = 4;
const MAX_INDIRECT_DRAWS: usize = 256;
const INDIRECT_BUFFER_BUDGET: u64 = 1 << 20;

#[derive(Default)]
struct IndirectArgsQueue {
    args: Vec<IndexedMeshArgs>,
    pending_start: usize,
}

impl IndirectArgsQueue {
    fn needs_flush(&self, eligible: bool, state_changed: bool, batch_limit: usize, capacity: usize) -> bool {
        !eligible || state_changed || self.args.len() - self.pending_start >= batch_limit || self.args.len() >= capacity
    }

    fn take_pending(&mut self) -> std::ops::Range<usize> {
        let end = self.args.len();
        std::mem::replace(&mut self.pending_start, end)..end
    }

    fn discard(&mut self, start: usize) {
        self.args.truncate(start);
        self.pending_start = start;
    }
}

pub(crate) struct IndexedMeshIndirect {
    buffer: wgpu::Buffer,
    capacity: usize,
    queue: std::sync::Mutex<IndirectArgsQueue>,
}

impl IndexedMeshIndirect {
    pub(crate) const MIN_PACKETS: usize = MIN_INDIRECT_DRAWS;

    pub(crate) fn for_gpu(gpu: &me_gpu::GpuDevice) -> Option<Arc<Self>> {
        // Use the stricter count capability as a conservative device filter. For fixed
        // counts wgpu-hal also splits calls to honor the actual Vulkan device limit.
        if !cfg!(windows) || gpu.caps.backend != wgpu::Backend::Vulkan || gpu.caps.is_software
            || !gpu.caps.supports_multi_draw_indirect || !gpu.device.features().contains(wgpu::Features::INDIRECT_FIRST_INSTANCE)
            || !gpu.adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::INDIRECT_EXECUTION | wgpu::DownlevelFlags::BASE_VERTEX)
            || std::env::var_os("MENGINE_GEOMETRY_MDI").as_deref() == Some(std::ffi::OsStr::new("0")) {
            return None;
        }
        let limits = gpu.device.limits();
        let bytes = INDIRECT_BUFFER_BUDGET.min(limits.max_buffer_size).min(u64::from(limits.max_storage_buffer_binding_size));
        let stride = size_of::<IndexedMeshArgs>();
        let capacity = bytes as usize / stride;
        if capacity < MIN_INDIRECT_DRAWS { return None; }
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("geometry_indexed_indirect"),
            size: (capacity * stride) as u64,
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Some(Arc::new(Self { buffer, capacity, queue: Default::default() }))
    }

    fn begin_pass(&self) -> IndexedMeshBatch<'_> {
        IndexedMeshBatch { upload: self, queue: self.queue.lock().expect("geometry indirect queue") }
    }

    pub(crate) fn upload(&self, queue: &wgpu::Queue) {
        let mut args = self.queue.lock().expect("geometry indirect queue");
        debug_assert_eq!(args.pending_start, args.args.len());
        if !args.args.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&args.args));
            args.discard(0);
        }
    }
}

struct IndexedMeshBatch<'a> {
    upload: &'a IndexedMeshIndirect,
    queue: std::sync::MutexGuard<'a, IndirectArgsQueue>,
}

impl IndexedMeshBatch<'_> {
    fn push(&mut self, pass: &mut wgpu::RenderPass<'_>, totals: &mut MeshTotals, state_changed: bool, args: Option<IndexedMeshArgs>) -> bool {
        if self.queue.needs_flush(args.is_some(), state_changed, MAX_INDIRECT_DRAWS, self.upload.capacity) {
            self.flush(pass, totals);
        }
        let Some(args) = args.filter(|_| self.queue.args.len() < self.upload.capacity) else { return false; };
        self.queue.args.push(args);
        true
    }

    fn flush(&mut self, pass: &mut wgpu::RenderPass<'_>, totals: &mut MeshTotals) {
        let pending = self.queue.take_pending();
        let count = pending.len();
        if count >= MIN_INDIRECT_DRAWS {
            let offset = (pending.start * size_of::<IndexedMeshArgs>()) as u64;
            pass.multi_draw_indexed_indirect(&self.upload.buffer, offset, count as u32);
            totals.mdi_calls += 1;
            totals.mdi_draws += count;
        } else {
            let start = pending.start;
            for args in &self.queue.args[pending] {
                pass.draw_indexed(args.first_index..args.first_index + args.index_count, args.base_vertex,
                    args.first_instance..args.first_instance + args.instance_count);
            }
            self.queue.discard(start);
        }
    }
}

#[derive(Default)]
pub(super) struct PassMeshPrefixes {
    index_bytes: u64,
    vertex_bytes: u64,
    index_bound: bool,
    vertex_bound: bool,
}

impl PassMeshPrefixes {
    fn for_pass(mega: &MegaBuffer, debug: &Option<&mut dyn FrameDebug3d>) -> Option<Self> {
        let index_bytes = mega.initialized_index_prefix_bytes();
        let local_ranges = debug.as_ref().is_some_and(|trace| trace.captures_draw_events() || trace.wants_geometry_evidence());
        (index_bytes != 0 && !local_ranges).then(|| Self {
            index_bytes, vertex_bytes: mega.initialized_cooked_vertex_prefix_bytes(), ..Default::default()
        })
    }

    fn first_index(&self, indices: MeshAllocation) -> Option<u32> {
        let stride = size_of::<u32>() as u64;
        if indices.index_count == 0 || !indices.index_offset_bytes.is_multiple_of(stride) { return None; }
        let first = u32::try_from(indices.index_offset_bytes / stride).ok()?;
        let end = first.checked_add(indices.index_count)?;
        (u64::from(end) * stride <= self.index_bytes).then_some(first)
    }

    fn base_vertex(&self, mesh: MeshAllocation, skinned: bool) -> Option<i32> {
        let stride = size_of::<CookedVertex>() as u64;
        if self.vertex_bytes == 0 || skinned || mesh.vertex_count == 0 || !mesh.vertex_offset_bytes.is_multiple_of(stride) { return None; }
        let end = mesh.vertex_offset_bytes.checked_add(u64::from(mesh.vertex_count) * stride)?;
        if end > self.vertex_bytes || end / stride > i32::MAX as u64 + 1 { return None; }
        Some((mesh.vertex_offset_bytes / stride) as i32)
    }

    fn select_indices(&mut self, indices: MeshAllocation) -> Option<(u32, bool)> {
        let first = self.first_index(indices);
        let was_bound = std::mem::replace(&mut self.index_bound, first.is_some());
        first.map(|first| (first, !was_bound))
    }

    fn select_vertices(&mut self, mesh: MeshAllocation, skinned: bool) -> Option<(i32, bool)> {
        let base = self.base_vertex(mesh, skinned);
        let was_bound = std::mem::replace(&mut self.vertex_bound, base.is_some());
        base.map(|base| (base, !was_bound))
    }

    fn indirect_args(&self, mesh: MeshAllocation, skinned: bool, first_instance: u32, instance_count: u32) -> Option<IndexedMeshArgs> {
        first_instance.checked_add(instance_count)?;
        Some(IndexedMeshArgs {
            index_count: mesh.index_count, instance_count, first_index: self.first_index(mesh)?,
            base_vertex: self.base_vertex(mesh, skinned)?, first_instance,
        })
    }
}

pub(crate) fn prefix_indirect_args(mega: &MegaBuffer, mesh: MeshAllocation, skinned: bool, first_instance: u32, instance_count: u32) -> Option<IndexedMeshArgs> {
    let index_bytes = mega.initialized_index_prefix_bytes();
    let vertex_bytes = mega.initialized_cooked_vertex_prefix_bytes();
    (index_bytes != 0 && vertex_bytes != 0).then(|| PassMeshPrefixes { index_bytes, vertex_bytes, ..Default::default() })
        .and_then(|prefixes| prefixes.indirect_args(mesh, skinned, first_instance, instance_count))
}

pub(super) fn bind_mesh_streams(pass: &mut wgpu::RenderPass<'_>, mega: &MegaBuffer, packet: &DrawPacket, indices: MeshAllocation, mut prefixes: Option<&mut PassMeshPrefixes>) -> (u32, i32) {
    let mesh = packet.mesh;
    let local_base = packet.skin_mesh.is_some() || packet.morphed || packet.uv2_mesh.is_some();
    let base_vertex = if let Some(prefixes) = prefixes.as_deref_mut()
        && let Some((base, bind)) = prefixes.select_vertices(mesh, local_base)
    {
        if bind { pass.set_vertex_buffer(0, mega.vertex_buffer.slice(..prefixes.vertex_bytes)); }
        base
    } else {
        let vertex_bytes = u64::from(mesh.vertex_count) * size_of::<CookedVertex>() as u64;
        pass.set_vertex_buffer(0, mega.vertex_buffer.slice(mesh.vertex_offset_bytes..mesh.vertex_offset_bytes + vertex_bytes));
        0
    };
    if let Some(skin) = packet.skin_mesh {
        pass.set_vertex_buffer(1, mega.skin_vertex_buffer().expect("resident skin stream").slice(skin.byte_range()));
    } else if let Some(uv2) = packet.uv2_mesh {
        pass.set_vertex_buffer(1, mega.uv2_vertex_buffer().expect("resident uv2 stream").slice(uv2.byte_range()));
    }
    if let Some(prefixes) = prefixes
        && let Some((first, bind)) = prefixes.select_indices(indices)
    {
        if bind { pass.set_index_buffer(mega.index_buffer.slice(..prefixes.index_bytes), wgpu::IndexFormat::Uint32); }
        return (first, base_vertex);
    }
    let index_bytes = u64::from(indices.index_count) * std::mem::size_of::<u32>() as u64;
    pass.set_index_buffer(mega.index_buffer.slice(indices.index_offset_bytes..indices.index_offset_bytes + index_bytes), wgpu::IndexFormat::Uint32);
    (0, base_vertex)
}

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
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: target_view,
                depth_ops: Some(wgpu::Operations { load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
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
            for (pkt, count, (want_two_sided, depth_only)) in mesh_runs(&self.draws, variant) {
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
            if let Some(dm) = self.pipelines.dynamic_meshes_if_init() {
                if dm.draw_shadow(ctx.gpu, &self.pipelines, &mut pass, point, light_layer_mask) > 0 { drew = true; }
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
            if ctx.is_stopped() {
                break;
            }
            let face_count = self.local_face_counts[slot];
            if let Some(id) = id.filter(|_| face_count != 0) {
                let retained = self.reuse.local_faces[slot].count_ones() as usize;
                reused += retained;
                if retained == face_count { continue; }
                let view = ctx.view(id).expect("local shadow view");
                let name = ctx.node.resource(id).and_then(|resource| resource.label).expect("local shadow label");
                self.render_shadow_target(
                    ctx,
                    view,
                    &self.pipelines.local_shadow_vp_bufs[slot][..face_count],
                    (face_count == LOCAL_SHADOW_FACES).then_some((3, self.pipelines._local_shadow_tex.width() / 3)),
                    LOCAL_PASS_LABELS[slot],
                    name,
                    Some(slot as u32),
                    &mut totals,
                );
            }
        }
        let _ = self.counters.shadow.set((totals, reused));
    }
}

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
        let mut sorted: Vec<&DrawPacket> = draws
            .iter()
            .filter(|pkt| pkt.draws_transparent() && (!skip_standard_transparents || pkt.surface_pipeline.is_some()))
            .collect();
        if sorted.len() > 1 {
            sorted.sort_by(|a, b| {
                b.sort_depth
                    .total_cmp(&a.sort_depth)
                    .then_with(|| a.entity.to_bits().cmp(&b.entity.to_bits()))
                    .then_with(|| a.obj_idx.cmp(&b.obj_idx))
            });
        }
        let mut current = None;
        for pkt in sorted {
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
        for pkt in draws.iter() {
            if !pkt.draws_wire() { continue; }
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

impl RenderNode<Option<&mut dyn FrameDebug3d>> for ForwardPbrPassNode {
    fn name(&self) -> &str {
        if self.debug_mode == crate::DebugViewMode::Overdraw as u32 { "overdraw_count" } else { "forward_pbr" }
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let overdraw = self.debug_mode == crate::DebugViewMode::Overdraw as u32;
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let msaa_views = match (self.hdr_ms_id, self.depth_ms_id) {
            (Some(hm), Some(dm)) => Some((ctx.view(hm).expect("hdr msaa view"), ctx.view(dm).expect("depth msaa view"))),
            _ => None,
        };
        let msaa = msaa_views.is_some();
        let bg = crate::pbr_pipeline::PbrBindGroupCache::forward(
            &self.bind_group_cache,
            ctx.gpu,
            &self.pipelines.pbr_bgl,
            &self.pipelines.globals_buf,
            &self.pipelines.objects_buf,
            &self.pipelines.lights_buf,
            shadow_view,
            &self.pipelines.shadow_sampler,
            &self.views.albedo,
            &self.views.normal,
            &self.views.material_sampler,
            &self.views.orm,
            &self.views.emissive,
            &self.views.env_hdr,
            &self.views.reflection_probe,
            &self.pipelines.env_sampler,
            &self.pipelines.local_shadow_array_view,
            &self.skin_palette,
            &self.pipelines.clustered_lights.grid_buf,
            &self.pipelines.clustered_lights.indices_buf,
            &self.morph_deltas,
            &self.morph_weights,
            &self.views.lightmap_array,
        );
        let (color_target, resolve_target, pass_depth_view) = if let Some((hm, dm)) = msaa_views {
            (hm, Some(hdr_view), dm)
        } else {
            (hdr_view, None, depth_view)
        };
        let receiver_view = self.receiver_layers_id.map(|id| ctx.view(id).expect("decal receiver layers"));
        let attachments = [Some(wgpu::RenderPassColorAttachment {
                view: color_target,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: if self.load_hdr_color && msaa_views.is_none() {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(wgpu::Color {
                            r: self.clear[0] as f64,
                            g: self.clear[1] as f64,
                            b: self.clear[2] as f64,
                            a: self.clear[3] as f64,
                        })
                    },
                    store: wgpu::StoreOp::Store,
                },
            }), receiver_view.map(|view| wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })];
        let desc = wgpu::RenderPassDescriptor {
            label: Some(if overdraw { "overdraw_count_pass" } else { "forward_pbr_pass" }),
            color_attachments: &attachments[..1 + usize::from(receiver_view.is_some())],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: pass_depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        };
        let info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&desc, Some(ctx.node), "hdr_color", "main_depth", None);
            info.color_graph_id = Some(self.hdr_id);
            if msaa_views.is_some()
                && let Some(depth) = info.depth.as_mut()
            {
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
                for (pkt, count, (mode, surface)) in mesh_runs(&self.draws, |packet| packet.opaque_forward(msaa)) {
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

                if let Some(dm) = self.pipelines.dynamic_meshes_if_init() {
                    if dm.draw_forward(ctx.gpu, &self.pipelines, &mut pass, msaa, receiver_view.is_some()) > 0 { drew = true; }
                }

                if let Some(tp) = self.pipelines.terrain_if_init() {
                    let t_chunks = tp.draw_forward(ctx.gpu, &self.pipelines, &self.views, shadow_view, &mut pass, msaa, receiver_view.is_some());
                    if t_chunks > 0 { drew = true; }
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
            let resolve = self.pipelines.depth_resolve(ctx.gpu);
            let resolve_bg = crate::pbr_pipeline::PbrBindGroupCache::depth_resolve(
                &self.bind_group_cache,
                ctx.gpu,
                &resolve.depth_resolve_bgl,
                depth_ms_view,
            );
            let mut rpass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("depth_resolve_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&resolve.depth_resolve_pipeline.raw);
            rpass.set_bind_group(0, &resolve_bg, &[]);
            rpass.draw(0..3, 0..1);
        }
        finish_pass(ctx, info);
    }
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

impl RenderNode<Option<&mut dyn FrameDebug3d>> for ForwardTransparentPassNode {
    fn name(&self) -> &str {
        "forward_transparent"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let bg = crate::pbr_pipeline::PbrBindGroupCache::forward(
            &self.bind_group_cache, ctx.gpu, &self.pipelines.pbr_bgl,
            &self.pipelines.globals_buf, &self.pipelines.objects_buf, &self.pipelines.lights_buf,
            shadow_view, &self.pipelines.shadow_sampler,
            &self.views.albedo, &self.views.normal, &self.views.material_sampler,
            &self.views.orm, &self.views.emissive, &self.views.env_hdr, &self.views.reflection_probe,
            &self.pipelines.env_sampler, &self.pipelines.local_shadow_array_view, &self.skin_palette,
            &self.pipelines.clustered_lights.grid_buf, &self.pipelines.clustered_lights.indices_buf,
            &self.morph_deltas, &self.morph_weights, &self.views.lightmap_array,
        );
        let desc = wgpu::RenderPassDescriptor {
            label: Some("forward_transparent_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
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

#[cfg(test)]
mod index_prefix_tests {
    use super::*;

    fn allocation(index_offset_bytes: u64, index_count: u32) -> MeshAllocation {
        MeshAllocation { vertex_offset_bytes: 0, vertex_count: 3, index_offset_bytes, index_count }
    }

    #[test]
    fn shares_one_index_binding_across_static_and_skinned_draws_and_atlas_views() {
        let static_mesh = allocation(0, 3);
        let skinned_mesh = allocation(12, 3);
        let mut atlas = PassMeshPrefixes { index_bytes: 24, ..Default::default() };
        assert_eq!(atlas.select_indices(static_mesh), Some((0, true)));
        assert_eq!(atlas.select_indices(skinned_mesh), Some((3, false)));
        // The next atlas view still uses the same render pass.
        assert_eq!(atlas.select_indices(skinned_mesh), Some((3, false)));
        assert_eq!(atlas.select_indices(static_mesh), Some((0, false)));
        let mut next_pass = PassMeshPrefixes { index_bytes: 24, ..Default::default() };
        assert_eq!(next_pass.select_indices(skinned_mesh), Some((3, true)));
    }

    #[test]
    fn falls_back_to_local_ranges_and_rebinds_after_fallback() {
        let mut prefix = PassMeshPrefixes { index_bytes: 24, ..Default::default() };
        assert_eq!(prefix.select_indices(allocation(0, 3)), Some((0, true)));
        assert_eq!(prefix.select_indices(allocation(12, 4)), None);
        assert_eq!(prefix.select_indices(allocation(12, 3)), Some((3, true)));
        assert_eq!(prefix.select_indices(allocation(12, 0)), None);
        assert_eq!(prefix.select_indices(allocation(2, 3)), None);
        let offset = u64::from(u32::MAX) * 4;
        assert_eq!(PassMeshPrefixes { index_bytes: offset + 4, ..Default::default() }.select_indices(allocation(offset, 1)), None);
    }

    #[test]
    fn shares_static_vertex_binding_and_rebinds_after_skinned_draw() {
        let stride = size_of::<CookedVertex>() as u64;
        let first = allocation(0, 3);
        let second = MeshAllocation { vertex_offset_bytes: 3 * stride, ..allocation(12, 3) };
        let mut prefixes = PassMeshPrefixes { index_bytes: 24, vertex_bytes: 6 * stride, ..Default::default() };
        assert_eq!(prefixes.select_vertices(first, false), Some((0, true)));
        assert_eq!(prefixes.select_indices(first), Some((0, true)));
        assert_eq!(prefixes.select_vertices(second, false), Some((3, false)));
        assert_eq!(prefixes.select_vertices(second, true), None);
        assert_eq!(prefixes.select_indices(second), Some((3, false)));
        assert_eq!(prefixes.select_vertices(second, false), Some((3, true)));
    }

    #[test]
    fn rejects_vertex_ranges_outside_the_initialized_prefix_or_signed_index_limit() {
        let stride = size_of::<CookedVertex>() as u64;
        let mut prefixes = PassMeshPrefixes { vertex_bytes: 6 * stride, ..Default::default() };
        let mesh = MeshAllocation { vertex_offset_bytes: 3 * stride, ..allocation(0, 3) };
        assert_eq!(prefixes.select_vertices(mesh, false), Some((3, true)));
        assert_eq!(prefixes.select_vertices(MeshAllocation { vertex_offset_bytes: stride + 16, ..mesh }, false), None);
        assert_eq!(prefixes.select_vertices(mesh, false), Some((3, true)));
        assert_eq!(prefixes.select_vertices(MeshAllocation { vertex_count: 4, ..mesh }, false), None);
        assert_eq!(prefixes.select_vertices(MeshAllocation { vertex_count: 0, ..mesh }, false), None);
        let offset = i32::MAX as u64 * stride;
        prefixes.vertex_bytes = offset + 3 * stride;
        assert_eq!(prefixes.select_vertices(MeshAllocation { vertex_offset_bytes: offset, vertex_count: 1, ..mesh }, false), Some((i32::MAX, true)));
        assert_eq!(prefixes.select_vertices(MeshAllocation { vertex_offset_bytes: offset, ..mesh }, false), None);
        assert_eq!(PassMeshPrefixes::default().select_vertices(mesh, false), None);
    }

    #[test]
    fn indexed_indirect_args_keep_shared_offsets_and_instance_ranges() {
        let stride = size_of::<CookedVertex>() as u64;
        let mesh = MeshAllocation { vertex_offset_bytes: 6 * stride, ..allocation(28, 9) };
        let prefixes = PassMeshPrefixes { vertex_bytes: 9 * stride, index_bytes: 64, ..Default::default() };
        let args = prefixes.indirect_args(mesh, false, 23, 2).unwrap();
        assert_eq!(bytemuck::cast::<_, [u32; 5]>(args), [9, 2, 7, 6, 23]);
        assert!(prefixes.indirect_args(mesh, true, 23, 2).is_none());
        assert!(prefixes.indirect_args(mesh, false, u32::MAX, 2).is_none());
        assert!(prefixes.indirect_args(MeshAllocation { index_count: 10, ..mesh }, false, 23, 2).is_none());
        assert!(prefixes.indirect_args(MeshAllocation { vertex_count: 4, ..mesh }, false, 23, 2).is_none());
    }

    #[test]
    fn indexed_indirect_ranges_keep_order_and_reuse_only_discarded_slots() {
        let mut queue = IndirectArgsQueue::default();
        let args = |first_instance| IndexedMeshArgs { index_count: 3, instance_count: 1, first_index: 0, base_vertex: 0, first_instance };
        queue.args.extend((10..14).map(args));
        assert!(queue.needs_flush(true, false, 4, 12));
        let first_tile = queue.take_pending();
        assert_eq!(first_tile, 0..4);
        queue.args.extend((21..23).map(args));
        assert!(!queue.needs_flush(true, false, 4, 12));
        assert!(queue.needs_flush(false, false, 4, 12));
        assert!(queue.needs_flush(true, true, 4, 12));
        let short_run = queue.take_pending();
        assert_eq!(short_run, 4..6);
        queue.discard(short_run.start);
        queue.args.extend((30..34).map(args));
        assert!(queue.needs_flush(true, false, 256, 8));
        let second_tile = queue.take_pending();
        assert_eq!(second_tile, 4..8);
        assert_eq!(queue.args.iter().map(|args| args.first_instance).collect::<Vec<_>>(), [10, 11, 12, 13, 30, 31, 32, 33]);
        assert!(queue.take_pending().is_empty());
    }
}
