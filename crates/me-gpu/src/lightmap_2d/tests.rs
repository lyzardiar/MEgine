use super::*;
use crate::{BindlessTextureTable, GpuDeviceConfig, OffscreenCaptureTarget, OrderedQuad, OrderedQuadBuffer, OrderedQuadDraw, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStreamPass, QuadFilter};

const SIZE: [u32; 2] = [8, 4];
const LEFT: [[[f32; 2]; 3]; 2] = [[[-2.0, -2.0], [0.0, -2.0], [-2.0, 2.0]], [[0.0, -2.0], [0.0, 2.0], [-2.0, 2.0]]];
const RIGHT: [[[f32; 2]; 3]; 2] = [[[0.0, -2.0], [2.0, -2.0], [0.0, 2.0]], [[2.0, -2.0], [2.0, 2.0], [0.0, 2.0]]];

fn gpu() -> std::sync::Arc<GpuDevice> {
    GpuDevice::new_headless(GpuDeviceConfig::default()).expect("a headless GPU adapter")
}

fn encoder(gpu: &GpuDevice) -> wgpu::CommandEncoder {
    gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default())
}

fn frame<'a>(slices: &'a [LightMap2DSlice<'a>]) -> LightMap2DFrame<'a> {
    LightMap2DFrame { size: SIZE, view_proj: Mat4::IDENTITY, slices }
}

fn point(linear_rgb: [f32; 3], shadow_strength: f32, shadow: LightMap2DShadow<'_>) -> LightMap2DPoint<'_> {
    LightMap2DPoint { center: [0.0; 2], inner_radius: 2.0, outer_radius: 2.0, linear_rgb, falloff_exponent: 1.0, shadow_strength, shadow }
}

fn pixel(data: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = (y * SIZE[0] as usize + x) * 4;
    data[i..i + 4].try_into().unwrap()
}

fn full_quad() -> OrderedQuad {
    OrderedQuad::solid([0.0, 0.0, SIZE[0] as f32, SIZE[1] as f32], [1.0; 4], 0.0, None)
}

#[derive(Default)]
struct Trace {
    loads: Vec<(u32, wgpu::LoadOp<wgpu::Color>)>,
    events: Vec<(LightMap2DEventKind, Option<usize>)>,
    ends: usize,
    stop_at: Option<usize>,
}

impl LightMap2DObserver for Trace {
    fn begin_pass(&mut self, info: &LightMap2DPassInfo<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.loads.push((info.slice, info.color_load));
        None
    }

    fn event(&mut self, event: LightMap2DEvent) -> bool {
        self.events.push((event.kind, event.point_index));
        self.stop_at == Some(self.events.len())
    }

    fn end_pass(&mut self, _: &GpuDevice, _: &mut wgpu::CommandEncoder, _: &LightMap2DPassInfo<'_>) {
        self.ends += 1;
    }
}

#[test]
fn lightmap_2d_scissor_projects_world_bounds_and_handles_eye_plane() {
    assert_eq!(point_scissor([40, 20], Mat4::IDENTITY, [0.0; 2], 0.5), Some([10, 5, 20, 10]));
    assert_eq!(point_scissor([40, 20], Mat4::IDENTITY, [1.0, 0.0], 0.5), Some([30, 5, 10, 10]));
    assert_eq!(point_scissor([40, 20], Mat4::IDENTITY, [2.0, 0.0], 0.5), None);
    let perspective = Mat4::from_cols_array_2d(&[
        [1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0; 4],
    ]);
    assert_eq!(point_scissor([40, 20], perspective, [0.0; 2], 0.5), Some([0, 0, 40, 20]));
}

#[test]
fn lightmap_2d_gpu_shadows_slices_rollover_and_frozen_replay() {
    let gpu = gpu();
    println!("offscreen: {} / {:?}", gpu.caps.adapter_name, gpu.caps.backend);
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut lights = LightMap2DRenderer::new(&gpu);
    let mut textures = BindlessTextureTable::new(&gpu, 32);
    let quads = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    let mut enc = encoder(&gpu);
    let mut trace = Trace::default();
    assert!(lights.render(&gpu, &mut enc, frame(&[]), Some(&mut trace)).is_none());
    assert!(lights.targets.is_none() && trace.loads.is_empty() && trace.events.is_empty());

    let closed = point([0.75; 3], 1.0, LightMap2DShadow::Triangles(&LEFT));
    let open = LightMap2DPoint { shadow_strength: 0.0, ..closed };
    let partial = LightMap2DPoint { shadow_strength: 0.5, ..closed };
    let isolated = point([0.25; 3], 1.0, LightMap2DShadow::Triangles(&RIGHT));
    let occluded = point([0.5; 3], 0.5, LightMap2DShadow::FullyOccluded);
    let extinct = LightMap2DPoint { shadow_strength: 1.0, ..occluded };
    let mut rollover = vec![point([1.0 / 512.0; 3], 1.0, LightMap2DShadow::Triangles(&LEFT)); 255];
    rollover.push(isolated);
    let make_slice = |global: f32, points| LightMap2DSlice { global_linear_rgb: [global; 3], points };
    let (full_shadow, no_shadow, part_shadow, isolation) = ([closed], [open], [partial], [closed, isolated, occluded, extinct]);
    let slices = [
        make_slice(0.25, &full_shadow), make_slice(0.25, &no_shadow), make_slice(0.25, &part_shadow),
        make_slice(0.0, &isolation), make_slice(0.0, &rollover),
    ];
    let map = lights.render(&gpu, &mut enc, frame(&slices), Some(&mut trace)).unwrap();
    let frozen = map.snapshot(&gpu, &mut enc);
    assert_eq!(trace.loads.len(), 6);
    assert_eq!(trace.loads.last(), Some(&(4, wgpu::LoadOp::Load)));
    assert_eq!(trace.ends, 6);
    assert!(trace.events.contains(&(LightMap2DEventKind::ShadowStencil, Some(255))));
    // Render another frame at the same size and layer count to overwrite the original array.
    let dark = [make_slice(0.0, &[]); 5];
    lights.render(&gpu, &mut enc, frame(&dark), None).unwrap();
    gpu.queue.submit(Some(enc.finish()));

    let mut samples = Vec::new();
    for (slice, expected) in [[137, 255], [255, 255], [207, 255], [188, 255], [137, 187]].into_iter().enumerate() {
        let mut enc = encoder(&gpu);
        let sprites = [full_quad().with_light_slice(slice as u8)];
        quads.render_lit_with_trace(&gpu, &mut enc, &mut textures, OrderedQuadPass {
            target: &target.view, space: OrderedQuadSpace::Screen(SIZE), quads: &sprites, glyph_atlas: None, clear: Some(wgpu::Color::TRANSPARENT),
        }, Some(&frozen), None);
        gpu.queue.submit(Some(enc.finish()));
        let pixels = target.readback_rgba8(&gpu).unwrap();
        let sample = [pixel(&pixels, 1, 1)[0], pixel(&pixels, 6, 1)[0]];
        for (actual, expected) in sample.into_iter().zip(expected) { assert!(actual.abs_diff(expected) <= 1, "slice {slice}: {sample:?}"); }
        samples.push(sample);
    }

    let mut enc = encoder(&gpu);
    let mut trace = Trace { stop_at: Some(2), ..Default::default() };
    let map = lights.render(&gpu, &mut enc, frame(&slices), Some(&mut trace)).unwrap();
    assert_eq!(trace.events, [(LightMap2DEventKind::Clear, None), (LightMap2DEventKind::ShadowStencil, Some(0))]);
    assert_eq!(trace.ends, 1);
    quads.render_lit_with_trace(&gpu, &mut enc, &mut textures, OrderedQuadPass {
        target: &target.view, space: OrderedQuadSpace::Screen(SIZE), quads: &[full_quad().with_light_slice(0)], glyph_atlas: None, clear: None,
    }, Some(map), None);
    gpu.queue.submit(Some(enc.finish()));
    let pixels = target.readback_rgba8(&gpu).unwrap();
    assert_eq!(pixel(&pixels, 1, 1), [137, 137, 137, 255]);
    assert_eq!(pixel(&pixels, 6, 1), [137, 137, 137, 255]);
    println!("shadow on/off/partial/isolation/rollover (left,right, sRGB8) = {samples:?}; replay at stencil = [137, 137]");
}

#[test]
fn lightmap_2d_gpu_quad_alpha_atlas_page_order_and_passthrough() {
    let gpu = gpu();
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut lights = LightMap2DRenderer::new(&gpu);
    // One texture per page gives deterministic page changes on every adapter.
    let mut textures = BindlessTextureTable::new(&gpu, 1);
    let quads = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    let sheet = textures.upload_rgba8(&gpu, 4, 1, &[255, 0, 0, 255, 128, 128, 128, 128, 255, 255, 255, 0, 0, 255, 0, 255], false);
    let green = textures.upload_rgba8(&gpu, 1, 1, &[0, 255, 0, 255], false);
    let make_sprite = |texture, bounds| OrderedQuad::sprite(bounds, [0.0, 0.0, 1.0, 1.0], [1.0; 4], texture, QuadFilter::Nearest, None);
    let atlas = make_sprite(sheet, [0.0, 0.0, 8.0, 2.0]).with_light_slice(0).with_nearest_texels([0.0, 0.0, 4.0, 1.0], [0.0, 0.0, 1.99, 0.99], [1, 0]);
    let a = [atlas];
    let cache = OrderedQuadBuffer::upload(&gpu, &textures, &a);
    let b = [
        make_sprite(green, [0.0, 2.0, 2.0, 2.0]),
        make_sprite(sheet, [0.0, 2.0, 2.0, 2.0]).with_nearest_texels([0.0; 4], [0.0; 4], [1, 0]).with_light_slice(0),
        OrderedQuad::missing_sprite([2.0, 2.0, 6.0, 2.0], None).with_light_slice(0),
    ];

    let mut samples = Vec::new();
    for lit in [false, true] {
        let mut enc = encoder(&gpu);
        let slices = [LightMap2DSlice { global_linear_rgb: [2.0, 0.5, 0.0], points: &[] }];
        let map = lights.render(&gpu, &mut enc, frame(if lit { &slices } else { &[] }), None);
        let stats = quads.render_stream_lit_with_trace(&gpu, &mut enc, &mut textures, OrderedQuadStreamPass {
            target: &target.view, space: OrderedQuadSpace::Screen(SIZE), draws: &[OrderedQuadDraw::Cached(&cache), OrderedQuadDraw::Stream(&b)],
            glyph_atlas: None, clear: Some(wgpu::Color::TRANSPARENT),
        }, map, None);
        assert_eq!((stats.quads, stats.batches), (4, 3));
        gpu.queue.submit(Some(enc.finish()));
        let pixels = target.readback_rgba8(&gpu).unwrap();
        assert_eq!(pixel(&pixels, 7, 0), [0; 4], "transparent atlas edge");
        let texel = pixel(&pixels, 0, 0);
        assert_eq!(texel[3], 128);
        let expected = if lit { [188, 99, 0] } else { [137; 3] };
        for (actual, expected) in texel.into_iter().zip(expected) { assert!(actual.abs_diff(expected) <= 1, "lit={lit}: {texel:?}"); }
        let combined = pixel(&pixels, 0, 2);
        assert_eq!(combined[3], 255);
        assert_eq!(combined[0], texel[0], "the later translucent quad stays above its backdrop when the page changes");
        assert!(combined[1] > texel[1]);
        samples.push((texel, pixel(&pixels, 4, 2), combined));
    }
    assert_eq!(samples[0].1, samples[1].1, "missing-texture pixels bypass lighting");
    println!("atlas unlit/lit, missing and layered (RGBA8) = {samples:?}; transparent atlas margin = [0, 0, 0, 0]");
}

#[test]
fn lightmap_2d_gpu_radial_falloff_matches_world_view_projection() {
    let gpu = gpu();
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut lights = LightMap2DRenderer::new(&gpu);
    let mut textures = BindlessTextureTable::new(&gpu, 1);
    let quads = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    let mut enc = encoder(&gpu);
    let view_proj = Mat4::from_translation(me_base::Vec3::new(0.25, 0.0, 0.0));
    let radial = LightMap2DPoint { center: [-0.375, 0.25], inner_radius: 0.0, outer_radius: 0.5, falloff_exponent: 2.0,
        ..point([1.0; 3], 0.0, LightMap2DShadow::None) };
    let points = [radial];
    let slices = [LightMap2DSlice { global_linear_rgb: [0.0; 3], points: &points }];
    let map = lights.render(&gpu, &mut enc, LightMap2DFrame { view_proj, ..frame(&slices) }, None).unwrap();
    let quad = OrderedQuad::world_solid([-1.25, 1.0, 0.0], [[2.0, 0.0, 0.0], [0.0, -2.0, 0.0]], [1.0; 4]).with_light_slice(0);
    quads.render_lit_with_trace(&gpu, &mut enc, &mut textures, OrderedQuadPass {
        target: &target.view, space: OrderedQuadSpace::World(view_proj), quads: &[quad], glyph_atlas: None, clear: Some(wgpu::Color::TRANSPARENT),
    }, Some(map), None);
    gpu.queue.submit(Some(enc.finish()));
    let pixels = target.readback_rgba8(&gpu).unwrap();
    let samples = [3, 4, 5].map(|x| pixel(&pixels, x, 1));
    assert_eq!(samples, [[255; 4], [137, 137, 137, 255], [0, 0, 0, 255]]);
    println!("falloff center/midpoint/cutoff (sRGB8) = {:?}", samples.map(|pixel| pixel[0]));
}
