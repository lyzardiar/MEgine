//! A single sRGB atlas and at most one draw per active UI layer.
use super::cache::Cache;
use me_gpu::{GpuDevice, wgpu};
use me_ui::UiRect;
use std::{collections::HashMap, path::{Path, PathBuf}};

const UPLOADS_PER_FRAME: usize = 16;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    side: u32,
    pub edge: u32,
}

impl Layout {
    pub fn new(count: usize, limit: u32) -> Self {
        let side = ((count as f64).sqrt().ceil() as u32).next_power_of_two().max(4);
        // Large grids trade resolution for density, keeping the atlas within 25 MiB.
        let edge = (limit.min(2560) / side).clamp(1, 160);
        Self { side, edge }
    }

    pub fn fits(&self, count: usize) -> bool {
        let capacity = (self.side * self.side) as usize;
        // Hysteresis avoids reallocating on every scroll across a size threshold.
        count <= capacity && (self.side == 4 || count > capacity / 8)
    }

    fn origin(&self, slot: u32) -> [u32; 2] {
        [slot % self.side * self.edge, slot / self.side * self.edge]
    }
}

pub(super) struct Cell<'a> {
    pub path: &'a Path,
    pub crop: Option<[u32; 4]>,
    pub rect: UiRect,
    pub scissor: [u32; 4],
    pub floating: bool,
}

type Instance = [[f32; 4]; 3];

// Use only whole thumbnail texels inside a sprite. Invalid or sub-texel crops
// leave the normal icon visible instead of sampling a neighboring sprite.
fn region(original: [u32; 2], scaled: [u32; 2], crop: Option<[u32; 4]>) -> Option<[u32; 4]> {
    let Some([x, y, w, h]) = crop else { return Some([0, 0, scaled[0], scaled[1]]) };
    let axis = |offset: u32, length: u32, full: u32, small: u32| {
        let end = offset.checked_add(length)?;
        if full == 0 || end > full { return None; }
        let first = (u64::from(offset) * u64::from(small)).div_ceil(u64::from(full)) as u32;
        let last = (u64::from(end) * u64::from(small) / u64::from(full)) as u32;
        (last > first).then(|| (first, last - first))
    };
    let (left, width) = axis(x, w, original[0], scaled[0])?;
    let (top, height) = axis(y, h, original[1], scaled[1])?;
    Some([left, top, width, height])
}

impl Cell<'_> {
    fn instance(&self, size: [u32; 2], origin: [u32; 2], region: [u32; 4]) -> Instance {
        let [x, y, w, h] = self.scissor.map(|v| v as f32);
        let [sx, sy] = size.map(|v| 2.0 / v as f32);
        let rect = self.rect;
        [
            [x * sx - 1.0, 1.0 - y * sy, w * sx, -h * sy],
            [(x - rect.x) / rect.width, (y - rect.y) / rect.height, w / rect.width, h / rect.height],
            [(origin[0] + region[0]) as f32, (origin[1] + region[1]) as f32, region[2] as f32, region[3] as f32],
        ]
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
                attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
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
    resident: HashMap<PathBuf, (u32, u64)>,
    free: Vec<u32>,
    instances: Vec<Instance>,
    base_count: u32,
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
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Project preview instances"), size: u64::from(capacity) * size_of::<Instance>() as u64,
            mapped_at_creation: false, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        Self {
            layout, pipeline, texture, bind, buffer, resident: HashMap::default(),
            free: (0..capacity).rev().collect(), instances: Vec::new(), base_count: 0,
        }
    }

    pub fn update(&mut self, gpu: &GpuDevice, size: [u32; 2], cells: &[Cell<'_>], cache: &Cache, capture: bool) {
        self.resident.retain(|path, (slot, version)| {
            let keep = cache.visible(path).is_some_and(|entry| entry.version == *version);
            if !keep { self.free.push(*slot); }
            keep
        });
        let mut uploads = 0;
        let mut next = Vec::with_capacity(cells.len());
        for floating in [false, true] {
            for cell in cells.iter().filter(|cell| cell.floating == floating) {
                let Some(entry) = cache.visible(cell.path) else { continue };
                let Some(preview) = &entry.pixels else { continue };
                let image = &preview.image;
                let Some(bounds) = region(preview.original, [image.width(), image.height()], cell.crop) else { continue };
                let slot = if let Some(&(slot, _)) = self.resident.get(cell.path) {
                    slot
                } else {
                    if !capture && uploads >= UPLOADS_PER_FRAME { continue; }
                    let Some(slot) = self.free.pop() else { continue };
                    let [x, y] = self.layout.origin(slot);
                    let mut dst = self.texture.as_image_copy();
                    dst.origin = wgpu::Origin3d { x, y, z: 0 };
                    gpu.queue.write_texture(dst, image.as_raw(), wgpu::TexelCopyBufferLayout {
                        offset: 0, bytes_per_row: Some(image.width() * 4), rows_per_image: Some(image.height()),
                    }, wgpu::Extent3d { width: image.width(), height: image.height(), depth_or_array_layers: 1 });
                    self.resident.insert(cell.path.to_owned(), (slot, entry.version));
                    uploads += 1;
                    slot
                };
                next.push(cell.instance(size, self.layout.origin(slot), bounds));
            }
            if !floating { self.base_count = next.len() as u32; }
        }
        if next != self.instances {
            if !next.is_empty() { gpu.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&next)); }
            self.instances = next;
        }
    }

    pub fn draw(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, floating: bool) {
        let range = if floating { self.base_count..self.instances.len() as u32 } else { 0..self.base_count };
        if range.is_empty() { return; }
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
        pass.draw(0..4, range);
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
        path: Path::new("a.png"),
        crop: None,
        rect: UiRect { x: 0.0, y: 8.0, width: 64.0, height: 64.0 },
        scissor: [0, 8, 64, 16],
        floating: false,
    };
    let data = clipped.instance([800, 500], [3, 4], [0, 0, 40, 10]);
    assert_eq!(data[1], [0.0, 0.0, 1.0, 0.25]);
    assert_eq!(data[2], [3.0, 4.0, 40.0, 10.0]);
}

#[cfg(test)]
#[test]
fn slices_share_scaled_sheet_coordinates() {
    let crop = |r| region([512, 256], [160, 80], Some(r));
    assert_eq!(crop([256, 0, 256, 128]), Some([80, 0, 80, 40]));
    assert_eq!(crop([1, 129, 254, 127]), Some([1, 41, 78, 39]));
    assert_eq!(crop([0, 256, 3, 1]), None);
    assert_eq!(crop([0, 0, 1, 1]), None);
    assert_eq!(crop([2, 0, u32::MAX, 40]), None);
}
