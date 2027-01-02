use super::{EffectiveMask, SpriteMaskInteraction, SpriteMaskSampleInfo, SpriteMaskSortPair};
use crate::frame_2d::{color_pass, ordered_pass, stopped};
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPass, DebugPipeline, FrameDebug3d, begin_pass, close_pass, encode_draw};
use crate::World2dSortKey;
use me_gpu::{BindlessTextureTable, GpuDevice, LightMap2D, OrderedDrawInfo, OrderedDrawObserver, OrderedPassTrace, OrderedQuadDraw,
    OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats, OrderedQuadStreamPass, QuadFilter, wgpu};
use std::collections::HashMap;

pub(super) const COVERAGE: &str = "world_sprite_mask_coverage";

#[derive(Clone, Copy)]
pub(crate) struct MaskDraw { pair: SpriteMaskSortPair, mode: SpriteMaskInteraction }

impl MaskDraw {
    pub(crate) fn new(key: World2dSortKey, mode: SpriteMaskInteraction) -> Self { Self { pair: (key.0, key.1), mode } }
}

struct MaskUniformSlot {
    uniform: wgpu::Buffer,
    cached_bg: Option<(wgpu::TextureView, wgpu::BindGroup)>,
}

type ResolveBgEntry = (wgpu::TextureFormat, Resolve, wgpu::TextureView, Option<wgpu::TextureView>, wgpu::BindGroup);

#[derive(Default)]
pub(crate) struct WorldMaskRenderer {
    targets: Option<Targets>,
    coverage: Option<CoveragePipeline>,
    resolve: HashMap<(wgpu::TextureFormat, Resolve), DebugPipeline>,
    samples: HashMap<(u16, u64), wgpu::TextureView>,
    mask_slots: Vec<MaskUniformSlot>,
    mask_slot_cursor: usize,
    resolve_bgs: Vec<ResolveBgEntry>,
}

struct Targets {
    size: wgpu::Extent3d,
    format: wgpu::TextureFormat,
    color: wgpu::TextureView,
    masked: wgpu::TextureView,
    coverage: wgpu::TextureView,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Resolve { Inside, Outside, Copy }

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct MaskUniform {
    view_proj: [[f32; 4]; 4],
    origin: [f32; 4],
    x: [f32; 4],
    y: [f32; 4],
    rect: [f32; 4],
    options: [f32; 4],
}

struct CoveragePipeline { raw: wgpu::RenderPipeline, layout: wgpu::BindGroupLayout, linear: wgpu::Sampler }

pub(crate) struct WorldMaskPass<'a, 'draw> {
    pub pipeline: &'a OrderedQuadRenderer,
    pub info: &'a DebugPass<'a>,
    pub target: &'a wgpu::TextureView,
    pub space: OrderedQuadSpace,
    pub draws: &'a [OrderedQuadDraw<'draw>],
    pub modes: &'a [Option<MaskDraw>],
    pub lightmap: Option<&'a LightMap2D>,
}

impl WorldMaskRenderer {
    pub(crate) fn world_target(&mut self, gpu: &GpuDevice, size: [u32; 2], format: wgpu::TextureFormat) -> wgpu::TextureView {
        let size = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
        if self.targets.as_ref().is_none_or(|targets| targets.size != size || targets.format != format) {
            let color = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            self.targets = Some(Targets { size, format,
                color: texture(gpu, "world_sprite_mask_color", size, format, color | wgpu::TextureUsages::COPY_SRC),
                masked: texture(gpu, "world_sprite_mask_draw", size, format, color | wgpu::TextureUsages::COPY_DST),
                coverage: texture(gpu, COVERAGE, size, wgpu::TextureFormat::R8Unorm, color),
            });
            self.resolve_bgs.clear();
        }
        self.targets.as_ref().unwrap().color.clone()
    }

    pub(crate) fn render(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable,
        frame: WorldMaskPass<'_, '_>, masks: &[EffectiveMask<'_>], debug: &mut Option<&mut dyn FrameDebug3d>,
    ) -> OrderedQuadStats {
        let mut result = OrderedQuadStats::default();
        self.samples.retain(|&(slot, generation), _| masks.iter().any(|mask| mask.sample.texture.texture == slot && mask.sample.page_generation == generation));
        self.mask_slot_cursor = 0;
        let plan = |pair| masks.iter().enumerate().filter_map(move |(index, mask)| mask.contains(pair).then_some(index));
        let mut previous = None;
        let mut start = 0;
        while start < frame.draws.len() && !stopped(debug) {
            let mode = frame.modes[start].filter(|mode| !mode.mode.is_none());
            let mut end = start + 1;
            if let Some(mode) = mode {
                let selected = plan(mode.pair).collect::<Vec<_>>();
                while end < frame.draws.len() && frame.modes[end].is_some_and(|next| next.mode == mode.mode
                    && (next.pair == mode.pair || plan(next.pair).eq(selected.iter().copied()))) {
                    end += 1;
                }
                if previous.as_ref() != Some(&selected) {
                    self.build_coverage(gpu, encoder, frame.space, masks, &selected, mode.pair, debug);
                    previous = Some(selected);
                }
                if stopped(debug) { break; }
                let stats = self.render_receiver(gpu, encoder, textures, &frame, &frame.draws[start..end], mode, debug);
                result.batches += stats.batches;
                result.quads += stats.quads;
            } else {
                while end < frame.draws.len() && frame.modes[end].is_none() { end += 1; }
                let mut run = |encoder: &mut wgpu::CommandEncoder, trace: Option<OrderedPassTrace<'_>>| frame.pipeline.render_stream_lit_with_trace(gpu,
                    encoder, textures, OrderedQuadStreamPass { target: frame.target, space: frame.space, draws: &frame.draws[start..end], glyph_atlas: None, clear: None }, frame.lightmap, trace);
                let stats = ordered_pass(gpu, encoder, debug, frame.info, "world_sprite_batch", &mut run);
                result.batches += stats.batches;
                result.quads += stats.quads;
            }
            start = end;
        }
        result
    }

    fn build_coverage(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, space: OrderedQuadSpace,
        masks: &[EffectiveMask<'_>], selected: &[usize], pair: SpriteMaskSortPair, debug: &mut Option<&mut dyn FrameDebug3d>,
    ) {
        let targets = self.targets.as_ref().unwrap();
        let pipeline = self.coverage.get_or_insert_with(|| CoveragePipeline::new(gpu));
        let mut bindings = Vec::with_capacity(selected.len());
        for &index in selected {
            let mask = &masks[index];
            let descriptor = mask.sample.texture;
            let view = self.samples.entry((descriptor.texture, mask.sample.page_generation)).or_insert_with(|| {
                let [width, height] = descriptor.texture_size;
                let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
                let view = texture(gpu, "world Sprite Mask Alpha", size, wgpu::TextureFormat::R8Unorm,
                    wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING);
                gpu.queue.write_texture(view.texture().as_image_copy(), &mask.sample.alpha,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width), rows_per_image: Some(height) }, size);
                view
            });
            let params = MaskUniform { view_proj: space.view_proj().to_cols_array_2d(), origin: mask.origin.extend(1.0).to_array(),
                x: mask.axes[0].extend(0.0).to_array(), y: mask.axes[1].extend(0.0).to_array(), rect: descriptor.rect_px.map(|value| value as f32),
                options: [mask.info.alpha_cutoff, u8::from(mask.flip[0]).into(), u8::from(mask.flip[1]).into(), u8::from(descriptor.filter == QuadFilter::Nearest).into()],
            };
            let slot_idx = self.mask_slot_cursor;
            self.mask_slot_cursor += 1;
            if slot_idx >= self.mask_slots.len() {
                let uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("world Sprite Mask geometry"),
                    size: std::mem::size_of::<MaskUniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.mask_slots.push(MaskUniformSlot { uniform, cached_bg: None });
            }
            let slot = &mut self.mask_slots[slot_idx];
            gpu.queue.write_buffer(&slot.uniform, 0, bytemuck::bytes_of(&params));
            let bg = if let Some((cached_view, bg)) = &slot.cached_bg && cached_view == view {
                bg.clone()
            } else {
                let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("world Sprite Mask sample"),
                    layout: &pipeline.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: slot.uniform.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&pipeline.linear) },
                    ],
                });
                slot.cached_bg = Some((view.clone(), bg.clone()));
                bg
            };
            bindings.push(bg);
        }
        let mut info = color_pass("world_sprite_mask_establish", COVERAGE, &targets.coverage, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
        info.color_camera_local = true;
        let mut pass = begin_pass(encoder, debug, pass_desc(&info, &[color_attachment(&info)]), Some(&info));
        pass.set_pipeline(&pipeline.raw);
        for binding in &bindings { pass.set_bind_group(0, binding, &[]); pass.draw(0..4, 0..1); }
        close_pass(pass, Some(&info));
        if let Some(debug) = debug {
            let samples = selected.iter().map(|&index| masks[index].info.clone()).collect::<Vec<SpriteMaskSampleInfo>>();
            debug.world_mask_established(pair, &samples);
            debug.end_pass(gpu, encoder, &info);
        }
    }

    fn render_receiver(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable,
        frame: &WorldMaskPass<'_, '_>, draws: &[OrderedQuadDraw<'_>], mode: MaskDraw, debug: &mut Option<&mut dyn FrameDebug3d>,
    ) -> OrderedQuadStats {
        let targets = self.targets.as_ref().unwrap();
        let scratch = targets.masked.clone();
        let coverage = targets.coverage.clone();
        encoder.copy_texture_to_texture(frame.target.texture().as_image_copy(), scratch.texture().as_image_copy(), targets.size);
        let query = debug.as_deref_mut().and_then(|debug| debug.begin_pass(frame.info))
            .map(|writes| (writes.query_set.clone(), writes.beginning_of_pass_write_index, writes.end_of_pass_write_index));
        let writes = query.as_ref().map(|(query_set, begin, end)| wgpu::RenderPassTimestampWrites {
            query_set, beginning_of_pass_write_index: *begin, end_of_pass_write_index: *end,
        });
        let mut trace = debug.as_deref_mut().map(|debug| ReceiverTrace { debug, mode });
        let trace = trace.as_mut().map(|draws| OrderedPassTrace { label: "world_sprite_mask_receiver", writes, draws });
        let stats = frame.pipeline.render_stream_lit_with_trace(gpu, encoder, textures, OrderedQuadStreamPass {
            target: &scratch, space: frame.space, draws, glyph_atlas: None, clear: None,
        }, frame.lightmap, trace);
        // Reapply the original destination where the mask rejects a pixel. The scratch
        // draw starts with the same destination and uses the original color pipeline.
        let resolve = if mode.mode == SpriteMaskInteraction::VisibleInside { Resolve::Inside } else { Resolve::Outside };
        self.blit(gpu, encoder, &scratch, &coverage, frame.target, resolve, &mut None);
        if let Some(debug) = debug { debug.end_pass(gpu, encoder, frame.info); }
        stats
    }

    pub(crate) fn present(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, source: &wgpu::TextureView,
        target: &wgpu::TextureView, debug: &mut Option<&mut dyn FrameDebug3d>,
    ) {
        let coverage = self.targets.as_ref().unwrap().coverage.clone();
        self.blit(gpu, encoder, source, &coverage, target, Resolve::Copy, debug);
    }

    fn blit(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, source: &wgpu::TextureView, coverage: &wgpu::TextureView,
        target: &wgpu::TextureView, mode: Resolve, debug: &mut Option<&mut dyn FrameDebug3d>,
    ) {
        let format = self.targets.as_ref().unwrap().format;
        let pipeline = self.resolve.entry((format, mode)).or_insert_with(|| resolve_pipeline(gpu, format, mode));
        let cov_key = (mode != Resolve::Copy).then_some(coverage);
        let group = if let Some(pos) = self.resolve_bgs.iter().position(|(f, m, s, c, _)| *f == format && *m == mode && s == source && c.as_ref() == cov_key) {
            if pos + 1 != self.resolve_bgs.len() {
                let entry = self.resolve_bgs.remove(pos);
                self.resolve_bgs.push(entry);
            }
            self.resolve_bgs.last().unwrap().4.clone()
        } else {
            let layout = pipeline.raw.get_bind_group_layout(0);
            let sample = |binding, view| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) };
            let entries = [sample(0, source), sample(1, coverage)];
            let entries = &entries[..if mode == Resolve::Copy { 1 } else { 2 }];
            let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("world Sprite Mask resolve"), layout: &layout, entries });
            if self.resolve_bgs.len() >= 12 {
                self.resolve_bgs.remove(0);
            }
            self.resolve_bgs.push((format, mode, source.clone(), cov_key.cloned(), bg.clone()));
            bg
        };
        let mut info = color_pass("world_sprite_mask_resolve", "target_color", target, wgpu::LoadOp::Load);
        info.color_full_write = mode == Resolve::Copy && source.texture().size() == target.texture().size();
        let mut pass = begin_pass(encoder, debug, pass_desc(&info, &[color_attachment(&info)]), Some(&info));
        pass.set_pipeline(&pipeline.raw);
        pass.set_bind_group(0, &group, &[]);
        encode_draw(debug, &mut pass, DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) },
            "world_sprite_mask_present", "World Sprite color", Some(pipeline), &["World Sprite color"], None);
        close_pass(pass, Some(&info));
        if let Some(debug) = debug { debug.end_pass(gpu, encoder, &info); }
    }
}

struct ReceiverTrace<'a> { debug: &'a mut dyn FrameDebug3d, mode: MaskDraw }

impl OrderedDrawObserver for ReceiverTrace<'_> {
    fn captures_draw_events(&self) -> bool { self.debug.captures_draw_events() }
    fn draw(&mut self, draw: OrderedDrawInfo) -> bool {
        self.debug.world_mask_receiver_draw(self.mode.pair, self.mode.mode, draw);
        self.debug.stopped()
    }
}

fn texture(gpu: &GpuDevice, label: &str, size: wgpu::Extent3d, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::TextureView {
    gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size, mip_level_count: 1, sample_count: 1,
        dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] }).create_view(&Default::default())
}

fn color_attachment<'a>(info: &'a DebugPass<'a>) -> Option<wgpu::RenderPassColorAttachment<'a>> {
    let color = info.color.as_ref()?;
    Some(wgpu::RenderPassColorAttachment { view: color.view, depth_slice: None, resolve_target: None, ops: color.ops })
}

fn pass_desc<'a>(info: &DebugPass<'a>, colors: &'a [Option<wgpu::RenderPassColorAttachment<'a>>]) -> wgpu::RenderPassDescriptor<'a> {
    wgpu::RenderPassDescriptor { label: Some(info.label), color_attachments: colors, depth_stencil_attachment: None,
        timestamp_writes: None, occlusion_query_set: None, multiview_mask: None }
}

fn pipeline_desc<'a>(shader: &'a wgpu::ShaderModule, vs: &'static str, fs: &'static str, targets: &'a [Option<wgpu::ColorTargetState>]) -> wgpu::RenderPipelineDescriptor<'a> {
    wgpu::RenderPipelineDescriptor { label: None, layout: None, vertex: wgpu::VertexState { module: shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: shader, entry_point: Some(fs), compilation_options: Default::default(), targets }),
        primitive: wgpu::PrimitiveState::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None }
}

impl CoveragePipeline {
    fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(COVERAGE),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/world_sprite_mask.wgsl").into()) });
        let colors = [Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::R8Unorm, blend: None, write_mask: wgpu::ColorWrites::RED })];
        let mut desc = pipeline_desc(&shader, "vs_mask", "fs_mask", &colors);
        desc.primitive.topology = wgpu::PrimitiveTopology::TriangleStrip;
        let raw = gpu.device.create_render_pipeline(&desc);
        let layout = raw.get_bind_group_layout(0);
        let linear = gpu.device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        Self { raw, layout, linear }
    }
}

fn resolve_pipeline(gpu: &GpuDevice, format: wgpu::TextureFormat, mode: Resolve) -> DebugPipeline {
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("World Sprite Mask resolve"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/world_sprite_mask_resolve.wgsl").into()) });
    let fs = match mode { Resolve::Inside => "fs_inside", Resolve::Outside => "fs_outside", Resolve::Copy => "fs_copy" };
    let colors = [Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })];
    DebugPipeline::new(gpu, "World Sprite Mask resolve", pipeline_desc(&shader, "vs_full", fs, &colors))
}
