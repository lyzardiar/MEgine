//! A single sRGB atlas and at most one draw per active UI layer.
use super::{Layer, Source, cache::Cache};
use me_gpu::{GpuDevice, wgpu};
use me_ui::UiRect;
use std::{collections::HashMap, ops::Range};

pub(super) const UPLOADS_PER_FRAME: usize = 16;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    side: u32,
    pub edge: u32,
}

impl Layout {
    pub(super) fn detail(limit: u32) -> Self {
        Self { side: 1, edge: super::DETAIL_EDGE.min(limit) }
    }

    pub fn new(count: usize, limit: u32) -> Self {
        let side = ((count as f64).sqrt().ceil() as u32).next_power_of_two().max(4);
        // Large grids trade resolution for density, keeping the atlas within 25 MiB.
        let edge = (limit.min(2560) / side).clamp(1, 160);
        Self { side, edge }
    }

    pub(super) fn can_hold(&self, count: usize) -> bool {
        count <= (self.side * self.side) as usize
    }

    pub fn fits(&self, count: usize) -> bool {
        let capacity = (self.side * self.side) as usize;
        // Hysteresis avoids reallocating on every scroll across a size threshold.
        self.can_hold(count) && (self.side == 4 || count > capacity / 8)
    }

    fn origin(&self, slot: u32) -> [u32; 2] {
        [slot % self.side * self.edge, slot / self.side * self.edge]
    }
}

pub(super) struct Cell<'a> {
    pub inspector: bool,
    pub source: &'a Source,
    pub rect: UiRect,
    pub scissor: [u32; 4],
    pub layer: Layer,
    output: Option<(usize, [u32; 2])>,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    bounds: [f32; 4],
    clipped: [f32; 4],
    image: [f32; 4],
    nearest: u32,
}

impl<'a> Cell<'a> {
    pub(super) fn for_host(source: &'a Source, inspector: bool, rect: UiRect, scissor: [u32; 4],
        layer: Layer, hosts: &[UiRect]) -> Option<Self> {
        let mut cell = Self { source, inspector, rect, scissor, layer, output: None };
        if hosts.is_empty() { return Some(cell); }
        for (index, host) in hosts.iter().enumerate() {
            let [x, y, w, h] = scissor;
            let left = x.max(host.x as u32);
            let top = y.max(host.y as u32);
            let right = (x + w).min((host.x + host.width) as u32);
            let bottom = (y + h).min((host.y + host.height) as u32);
            if right <= left || bottom <= top { continue; }
            cell.scissor = [left - host.x as u32, top - host.y as u32, right - left, bottom - top];
            cell.rect.x -= host.x;
            cell.rect.y -= host.y;
            cell.output = Some((index, [host.width as u32, host.height as u32]));
            return Some(cell);
        }
        None
    }

    fn instance(&self, size: [u32; 2], origin: [u32; 2], extent: [u32; 2]) -> Instance {
        let [x, y, w, h] = self.scissor.map(|v| v as f32);
        let size = self.output.map_or(size, |(_, size)| size);
        let [sx, sy] = size.map(|v| 2.0 / v as f32);
        let mut rect = self.rect;
        if self.inspector {
            // The shader expects a square UV frame. Fit the actual thumbnail to the
            // rectangular Inspector first; its scissor still belongs to the original viewport.
            let fit = (rect.width / extent[0] as f32).min(rect.height / extent[1] as f32);
            let square = fit * extent[0].max(extent[1]) as f32;
            rect.x += (rect.width - square) * 0.5;
            rect.y += (rect.height - square) * 0.5;
            rect.width = square;
            rect.height = square;
        }
        Instance {
            bounds: [x * sx - 1.0, 1.0 - y * sy, w * sx, -h * sy],
            clipped: [(x - rect.x) / rect.width, (y - rect.y) / rect.height, w / rect.width, h / rect.height],
            image: [origin[0] as f32, origin[1] as f32, extent[0] as f32, extent[1] as f32],
            nearest: 0,
        }
    }
}

pub(super) fn pipeline(gpu: &GpuDevice, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Project previews"), source: wgpu::ShaderSource::Wgsl(include_str!("atlas.wgsl").into()),
    });
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Project previews"), layout: None,
        vertex: wgpu::VertexState {
            module: &shader, entry_point: Some("vs"), compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Uint32],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
        depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
    })
}

pub(super) struct Atlas {
    pub layout: Layout,
    pipeline: wgpu::RenderPipeline,
    texture: wgpu::Texture,
    bind: wgpu::BindGroup,
    buffer: wgpu::Buffer,
    resident: HashMap<Source, (u32, u64)>,
    free: Vec<u32>,
    instances: Vec<Instance>,
    ranges: Vec<(Layer, usize, Range<u32>)>,
    #[cfg(test)]
    pub(super) last_uploads: usize,
}

impl Atlas {
    pub fn new(gpu: &GpuDevice, format: wgpu::TextureFormat, pipeline: wgpu::RenderPipeline, layout: Layout) -> Self {
        let pixels = layout.side * layout.edge;
        let capacity = layout.side * layout.side;
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Project preview atlas"),
            size: wgpu::Extent3d { width: pixels, height: pixels, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: if format.is_srgb() { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm },
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[],
        });
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            min_filter: wgpu::FilterMode::Linear, mag_filter: wgpu::FilterMode::Linear, ..Default::default()
        });
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None, layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let buffer = instance_buffer(gpu, capacity as usize);
        Self {
            layout, pipeline, texture, bind, buffer, resident: HashMap::default(),
            #[cfg(test)]
            last_uploads: 0,
            free: (0..capacity).rev().collect(), instances: Vec::new(), ranges: Default::default(),
        }
    }

    pub fn update(&mut self, gpu: &GpuDevice, size: [u32; 2], cells: &[Cell<'_>], cache: &Cache, capture: bool) {
        let mut uploads = 0;
        let mut next = Vec::with_capacity(cells.len());
        self.ranges.clear();
        // Present the active picker promptly without increasing the frame's upload budget.
        // The compositor sets draw order independently of upload order.
        for layer in [Layer::Popup, Layer::Base, Layer::Floating] {
            for cell in cells.iter().filter(|cell| cell.layer == layer) {
                let Some(entry) = cache.visible(cell.source) else { continue };
                let Some(image) = &entry.pixels else { continue };
                let previous = self.resident.get(cell.source).copied();
                let slot = if let Some((slot, version)) = previous && version == entry.version {
                    slot
                } else {
                    if !capture && uploads >= UPLOADS_PER_FRAME { continue; }
                    let slot = if let Some((slot, _)) = previous {
                        // A changed file can reuse its own slot but never its old pixels.
                        slot
                    } else {
                        if self.free.is_empty() {
                            recycle_slots(&mut self.resident, &mut self.free, cache, capture);
                        }
                        let Some(slot) = self.free.pop() else { continue };
                        slot
                    };
                    let [x, y] = self.layout.origin(slot);
                    let mut dst = self.texture.as_image_copy();
                    dst.origin = wgpu::Origin3d { x, y, z: 0 };
                    gpu.queue.write_texture(dst, image.as_raw(), wgpu::TexelCopyBufferLayout {
                        offset: 0, bytes_per_row: Some(image.width() * 4), rows_per_image: Some(image.height()),
                    }, wgpu::Extent3d { width: image.width(), height: image.height(), depth_or_array_layers: 1 });
                    self.resident.insert(cell.source.to_owned(), (slot, entry.version));
                    uploads += 1;
                    slot
                };
                let mut instance = cell.instance(size, self.layout.origin(slot), [image.width(), image.height()]);
                instance.nearest = u32::from(cell.inspector && cache.nearest_frame());
                let host = cell.output.map_or(0, |(host, _)| host);
                let index = next.len() as u32;
                if let Some((last_layer, last_host, range)) = self.ranges.last_mut()
                    && (*last_layer, *last_host) == (layer, host) {
                    range.end += 1;
                } else {
                    self.ranges.push((layer, host, index..index + 1));
                }
                next.push(instance);
            }
        }
        #[cfg(test)]
        { self.last_uploads = uploads; }
        if next != self.instances {
            // One floating preview may be split into several visible scissor rectangles.
            // These share a texture slot but require a vertex instance per fragment.
            if (next.len() * size_of::<Instance>()) as u64 > self.buffer.size() {
                self.buffer = instance_buffer(gpu, next.len().next_power_of_two());
            }
            if !next.is_empty() { gpu.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&next)); }
            self.instances = next;
        }
    }

    pub(super) fn clear_draws(&mut self) {
        self.instances.clear();
        self.ranges.clear();
        #[cfg(test)]
        { self.last_uploads = 0; }
    }

    #[cfg(test)]
    pub(super) fn draw_count(&self) -> usize { self.instances.len() }

    pub fn draw(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, host: usize, layer: Layer) {
        let mut ranges = self.ranges.iter().filter(|(l, h, _)| (*l, *h) == (layer, host)).peekable();
        if ranges.peek().is_none() { return; }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Project previews"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        for (_, _, range) in ranges { pass.draw(0..4, range.clone()); }
    }
}

fn instance_buffer(gpu: &GpuDevice, capacity: usize) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Project preview instances"), size: (capacity * size_of::<Instance>()) as u64,
        mapped_at_creation: false, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
    })
}

/// Keep recently hidden images in otherwise unused atlas slots. This only
/// scans the map when a new image actually needs space, never on an idle frame.
fn recycle_slots(resident: &mut HashMap<Source, (u32, u64)>, free: &mut Vec<u32>, cache: &Cache, capture: bool) {
    let mut ages: Vec<_> = resident.iter()
        .filter_map(|(key, (_, version))| cache.eviction_rank(key, *version))
        .collect();
    if ages.is_empty() {
        // The hidden Project can occupy every slot. A new visible Inspector or
        // picker tile may reclaim one held slot without discarding the warm grid.
        if let Some(key) = resident.keys().find(|key| cache.visible(key).is_none()).cloned()
            && let Some((slot, _)) = resident.remove(&key)
        {
            free.push(slot);
        }
        return;
    }
    // Reclaim one upload budget at a time. A one-shot capture can fill the
    // whole texture at once and must not displace any of its remaining draws.
    let n = if capture { ages.len() } else { UPLOADS_PER_FRAME.min(ages.len()) };
    let cutoff = *ages.select_nth_unstable(n - 1).1;
    resident.retain(|key, (slot, version)| {
        let evict = cache.eviction_rank(key, *version).is_some_and(|last| last <= cutoff);
        if evict { free.push(*slot); }
        !evict
    });
}

#[cfg(test)]
#[test]
fn project_atlas_keeps_recent_pixels_and_pins_visible_sources_during_eviction() {
    let stage = crate::project_panel::tests::stage();
    let mut resident = HashMap::new();
    let mut cache = Cache::default();
    let mut free = Vec::new();
    let images: Vec<_> = (0..64u32).map(|i| {
        let path = stage.path().join("assets").join(format!("tile-{i}.png"));
        image::RgbaImage::from_pixel(4, 4, image::Rgba([i as u8, 0, 0, 255])).save(&path).unwrap();
        Source { path, crop: None }
    }).collect();
    for group in [0..20, 20..44, 44..64] {
        cache.begin(1, 32);
        cache.request_many(images[group.clone()].iter(), true);
        for i in group {
            let entry = cache.visible(&images[i]).unwrap();
            assert!(entry.pixels.is_some());
            resident.insert(images[i].clone(), (i as u32, entry.version));
        }
    }
    recycle_slots(&mut resident, &mut free, &cache, false);
    free.sort_unstable();
    assert_eq!(free, (0u32..20).collect::<Vec<_>>());
    assert_eq!(resident.len(), 44);
    // A capture may reclaim all hidden cells but not the current 20 visible ones.
    recycle_slots(&mut resident, &mut free, &cache, true);
    assert_eq!(resident.len(), 20);
    assert!(images[44..].iter().all(|key| resident.contains_key(key)));
    // Unchanged files keep their slots only after revalidation in the new index.
    cache.begin(2, 32);
    assert!(images[44..].iter().all(|key| cache.visible(key).is_none()));
    cache.request_many(images[44..].iter(), true);
    recycle_slots(&mut resident, &mut free, &cache, false);
    assert_eq!(resident.len(), 20);
    assert!(images[44..].iter().all(|key| {
        cache.visible(key).unwrap().version == resident[key].1
    }));
    // Reusing the path with new content must still release every stale slot.
    for key in &images[44..] {
        image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 255, 0, 255])).save(&key.path).unwrap();
    }
    cache.begin(3, 32);
    cache.request_many(images[44..].iter(), true);
    recycle_slots(&mut resident, &mut free, &cache, false);
    assert!(resident.is_empty());
    free.sort_unstable();
    assert_eq!(free, (0u32..64).collect::<Vec<_>>());
}

#[cfg(test)]
#[test]
#[ignore = "reads back filtered sprite edges from a headless GPU"]
fn project_alpha_preview_hides_transparent_rgb_in_adjacent_atlas_cells() {
    use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget};
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 96, 48);
    let stage = crate::project_panel::tests::stage();
    let sources = [1, 2].map(|channel| {
        let path = stage.path().join(format!("hidden-{channel}.png"));
        let mut hidden = [0; 4];
        hidden[channel] = 255;
        image::RgbaImage::from_fn(2, 2, |x, _| image::Rgba(if x == 0 { [255, 0, 0, 255] } else { hidden }))
            .save(&path).unwrap();
        Source { path, crop: None }
    });
    // Shift by a whole number of checkerboard periods so only hidden RGB changes.
    let cells = [0, 1].map(|i| Cell {
        output: None, source: &sources[i], inspector: false, layer: Layer::Base, scissor: [i as u32 * 48, 0, 48, 48],
        rect: UiRect { x: i as f32 * 48.0, y: 0.0, width: 48.0, height: 48.0 },
    });
    let mut cache = Cache::default();
    cache.begin(1, 32);
    cache.request_many(sources.iter(), true);
    let mut atlas = Atlas::new(&gpu, target.format, pipeline(&gpu, target.format), Layout::new(2, 128));
    atlas.update(&gpu, [96, 48], &cells, &cache, true);
    assert_eq!(atlas.draw_count(), 2);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    atlas.draw(&mut encoder, &target.view, 0, Layer::Base);
    gpu.queue.submit([encoder.finish()]);
    let bytes = target.readback_rgba8(&gpu).unwrap();
    for row in bytes.chunks_exact(96 * 4) {
        let (left, right) = row.split_at(48 * 4);
        assert!(left.iter().zip(right).all(|(&a, &b)| a.abs_diff(b) <= 1));
        let middle = &left[24 * 4..25 * 4];
        assert!(middle[0] > 150 && middle[0] < 225 && middle[1] == middle[2], "{middle:?}");
    }
}

#[cfg(test)]
#[test]
fn atlas_budget_and_clipped_uvs() {
    for count in [1, 24, 64, 190, 256, 288, 500, 1200, 4096] {
        let layout = Layout::new(count, 8192);
        let pixels = layout.side * layout.edge;
        let bytes = 4 * pixels * pixels;
        assert!(layout.fits(count) && bytes <= 25 * 1024 * 1024);
        let [x, y] = layout.origin(count as u32 - 1);
        assert!(x + layout.edge <= pixels && y + layout.edge <= pixels);
        eprintln!("Project atlas visible={count} edge={} rgba_bytes={bytes}", layout.edge);
    }
    let clipped = Cell {
        output: None,
        inspector: false,
        source: &Source { path: "a.png".into(), crop: None },
        rect: UiRect { x: 0.0, y: 8.0, width: 64.0, height: 64.0 },
        scissor: [0, 8, 64, 16],
        layer: Layer::Base,
    };
    let data = clipped.instance([800, 500], [3, 4], [40, 10]);
    assert_eq!(data.clipped, [0.0, 0.0, 1.0, 0.25]);
    assert_eq!(data.image, [3.0, 4.0, 40.0, 10.0]);
}
#[cfg(test)]
#[test]
fn asset_preview_drawer_aspect_fit_uses_available_width_and_keeps_portraits_square_pixelled() {
    let source = Source { path: "asset.mat.ron".into(), crop: None };
    let cell = Cell { output: None, source: &source, inspector: true, layer: Layer::Base,
        rect: UiRect { x: 0.0, y: 0.0, width: 400.0, height: 200.0 }, scissor: [0, 0, 400, 200] };
    // The shader samples a centered image inside these square UVs. A 2:1 source spans the whole frame.
    assert_eq!(cell.instance([400, 200], [0, 0], [160, 80]).clipped, [0.0, 0.25, 1.0, 0.5]);
    assert_eq!(cell.instance([400, 200], [0, 0], [80, 160]).clipped, [-0.5, 0.0, 2.0, 1.0]);
}

#[cfg(test)]
#[test]
fn detached_thumbnail_keeps_its_uv_and_uses_host_pixels_for_projection() {
    let source = Source { path: "test.png".into(), crop: None };
    let main = UiRect { x: 0., y: 0., width: 100., height: 72. };
    let dock = UiRect { x: 32768., y: 16., width: 80., height: 40. };
    let rect = UiRect { x: 32764., y: 20., width: 32., height: 32. };
    let cell = Cell::for_host(&source, false, rect, [32764, 20, 32, 32], Layer::Base, &[main, dock]).unwrap();
    assert_eq!(cell.output, Some((1, [80, 40])));
    assert_eq!(cell.scissor, [0, 4, 28, 32]);
    let instance = cell.instance([32848, 72], [0, 0], [32, 32]);
    assert_eq!(instance.clipped, [0.125, 0., 0.875, 1.]);
    assert_eq!(instance.bounds[0], -1.);
    assert!(Cell::for_host(&source, false, rect, [32764, 20, 32, 32], Layer::Base, &[main]).is_none());
}
