use super::*;
use wgpu::util::DrawIndexedIndirectArgs as IndexedMeshArgs;
use crate::pbr_resources::ForwardMode;

mod forward;
#[cfg(not(target_arch = "wasm32"))]
mod forward_prewarm;
mod shadow;

pub(crate) use forward::{ForwardPbrPassNode, ForwardTransparentPassNode};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use forward_prewarm::ForwardPrewarm;
pub(crate) use shadow::ShadowPassNode;

const SHADOW_BINDINGS: &[&str] = &["light view-projection", "objects", "albedo texture array", "material sampler", "skin matrices", "morph deltas", "morph weights"];
pub(super) const FORWARD_BINDINGS: &[&str] = &[
    "frame globals", "objects", "point lights", "shadow_csm_depth", "shadow comparison sampler",
    "albedo texture array", "normal texture array", "material sampler", "ORM texture array",
    "emissive texture array", "environment HDR", "environment sampler", "local shadow array", "skin matrices",
    "reflection probe", "cluster grid", "cluster indices", "morph deltas", "morph weights", "lightmap array",
];

fn depth_attachment(view: &wgpu::TextureView, load: wgpu::LoadOp<f32>) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations { load, store: wgpu::StoreOp::Store }),
        stencil_ops: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn bind_forward_group(
    cache: &std::sync::Mutex<crate::pbr_pipeline::PbrBindGroupCache>,
    gpu: &me_gpu::GpuDevice,
    pipelines: &SharedPipelines,
    views: &SceneTextureViews,
    shadow_view: &wgpu::TextureView,
    skin_palette: &wgpu::Buffer,
    morph_deltas: &wgpu::Buffer,
    morph_weights: &wgpu::Buffer,
) -> wgpu::BindGroup {
    crate::pbr_pipeline::PbrBindGroupCache::forward(
        cache, gpu, &pipelines.pbr_bgl,
        &pipelines.globals_buf, &pipelines.objects_buf, &pipelines.lights_buf,
        shadow_view, &pipelines.shadow_sampler,
        &views.albedo, &views.normal, &views.material_sampler,
        &views.orm, &views.emissive, &views.env_hdr, &views.reflection_probe,
        &pipelines.env_sampler, &pipelines.local_shadow_array_view, skin_palette,
        &pipelines.clustered_lights.grid_buf, &pipelines.clustered_lights.indices_buf,
        morph_deltas, morph_weights, &views.lightmap_array,
    )
}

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

#[cfg(test)]
pub(crate) fn opaque_forward_key(packet: &DrawPacket, msaa: bool) -> Option<(ForwardMode, Option<usize>)> {
    packet.opaque_forward(msaa)
}

// Each shader indexes its object via instance_index. Never step across a filtered object,
// a skin stream, a pipeline change or a different mesh, even if later draws match again.
// Pass `respect_hiz = false` for shadow passes, which render from light views and do not use
// camera Hi-Z indirect arguments, preserving static shadow instancing when GPU Hi-Z is active.
pub(crate) fn mesh_runs<'a, K: Eq + Copy + 'a>(draws: &'a [DrawPacket], respect_hiz: bool, variant: impl Fn(&DrawPacket) -> Option<K> + 'a)
    -> impl Iterator<Item = (&'a DrawPacket, u32, K)> + 'a
{
    let mut visible = draws.iter().filter_map(move |p| variant(p).map(|key| (p, key))).peekable();
    std::iter::from_fn(move || {
        let (first, key) = visible.next()?;
        let mut count = 1;
        if first.instanceable && (!respect_hiz || first.hiz_arg_index.is_none()) {
            while visible.next_if(|(p, k)| p.instanceable && (!respect_hiz || p.hiz_arg_index.is_none()) && *k == key && p.mesh_id == first.mesh_id && p.obj_idx == first.obj_idx + count).is_some() {
                count += 1;
            }
        }
        Some((first, count, key))
    })
}

#[allow(clippy::too_many_arguments)]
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
