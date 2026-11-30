use me_base::Vec2;
use me_gpu::lightmap_2d::{
    LightMap2D, LightMap2DDraw, LightMap2DDrawKind, LightMap2DFrame, LightMap2DObserver, LightMap2DPass,
    LightMap2DPoint, LightMap2DRenderer, LightMap2DShadow, LightMap2DSlice,
    LIGHTMAP_2D_PASS, LIGHT_2D_ACCUMULATE, LIGHT_2D_SHADOW_STENCIL,
};
use me_gpu::{
    BindlessTextureTable, BlitParams, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedQuad, OrderedQuadPass,
    OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats, QuadFilter, ViewportBlitRenderer, wgpu,
};

fn quad(bounds: [f32; 4], slice: u32) -> OrderedQuad {
    OrderedQuad::solid(bounds, [1.0; 4], 0.0, None).with_light_slice(slice)
}

fn point(position: Vec2, inner_radius: f32, outer_radius: f32, intensity: f32) -> LightMap2DPoint<'static> {
    LightMap2DPoint {
        position, inner_radius, outer_radius, radiance: [intensity; 3], falloff_exponent: 1.0,
        shadow_strength: 1.0, shadow: LightMap2DShadow::None,
    }
}

fn shadow_rect(left: f32, right: f32, bottom: f32) -> [[Vec2; 3]; 2] {
    let [a, b, c, d] = [Vec2::new(left, 0.0), Vec2::new(right, 0.0), Vec2::new(left, bottom), Vec2::new(right, bottom)];
    [[a, b, c], [c, b, d]]
}

fn pixel(buf: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    buf[(y * width + x) * 4..][..4].try_into().unwrap()
}

fn srgb(value: f32) -> u8 {
    let srgb = if value < 0.0031308 { value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 };
    (srgb * 255.0).round() as u8
}

fn gray(actual: [u8; 4], linear: f32) {
    let expected = srgb(linear);
    assert_eq!(actual[3], 255);
    assert!(actual[..3].iter().all(|&c| c.abs_diff(expected) <= u8::from(expected != 0 && expected != 255)),
        "expected gray {expected}, got {actual:?}");
}

type ObservedPass = (u32, wgpu::TextureView, wgpu::LoadOp<wgpu::Color>, Vec<LightMap2DDraw>);

#[derive(Default)]
struct Trace {
    passes: Vec<ObservedPass>,
    ended: usize,
    draws: usize,
    stop_after: Option<usize>,
}

impl LightMap2DObserver for Trace {
    fn begin_pass(&mut self, pass: LightMap2DPass<'_>) {
        assert_eq!(pass.label, LIGHTMAP_2D_PASS);
        assert_eq!(pass.color.texture().format(), wgpu::TextureFormat::Rgba16Float);
        assert!(pass.color.texture().usage().contains(wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING));
        self.passes.push((pass.slice, pass.color.clone(), pass.color_load, Vec::new()));
    }

    fn draw(&mut self, draw: LightMap2DDraw) {
        assert_eq!(draw.label, if draw.kind == LightMap2DDrawKind::ShadowStencil { LIGHT_2D_SHADOW_STENCIL } else { LIGHT_2D_ACCUMULATE });
        assert!(!draw.vertices.is_empty());
        assert!(!draw.instances.is_empty());
        self.passes.last_mut().unwrap().3.push(draw);
        self.draws += 1;
    }

    fn end_pass(&mut self, _: &GpuDevice, _: &mut wgpu::CommandEncoder, pass: LightMap2DPass<'_>) {
        assert_eq!(&self.passes.last().unwrap().1, pass.color);
        self.ended += 1;
    }

    fn stopped(&self) -> bool { self.stop_after == Some(self.draws) }
}

fn clear_pass<'a>(target: &'a OffscreenCaptureTarget, quads: &'a [OrderedQuad]) -> OrderedQuadPass<'a> {
    OrderedQuadPass {
        target: &target.view, space: OrderedQuadSpace::Screen([target.width, target.height]), quads,
        clear: Some(wgpu::Color::TRANSPARENT), glyph_atlas: None,
    }
}

fn map_view(lightmap: &LightMap2D) -> Option<&wgpu::TextureView> { Some(lightmap.array_view()) }

#[test]
fn stencil_slices_falloff_alpha_and_passthrough() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let size = [32, 16];
    let target = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
    let off = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
    let baseline = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
    let preview = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
    let mut textures = BindlessTextureTable::new(&gpu, 2);
    // Texels 1 and 2 are the slice, surrounded by opaque red neighbors.
    let sheet = textures.upload_rgba8(&gpu, 4, 1, &[255, 0, 0, 255, 255, 0, 255, 0, 128, 255, 255, 128, 255, 0, 0, 255], true);
    let green = textures.upload_rgba8(&gpu, 1, 1, &[0, 255, 0, 255], true);
    let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    let mut lightmaps = LightMap2DRenderer::default();
    let mut trace = Trace::default();
    let volume = shadow_rect(13.0, 18.0, 16.0);
    let hard = LightMap2DPoint { shadow: LightMap2DShadow::Triangles(&volume), ..point(Vec2::new(8.0, 7.0), 9.0, 11.0, 0.75) };
    let half = LightMap2DPoint { shadow_strength: 0.5, ..hard };
    let falloff = LightMap2DPoint {
        falloff_exponent: 2.0, shadow_strength: 0.0, shadow: LightMap2DShadow::Triangles(&volume),
        ..point(Vec2::new(7.5, 11.5), 1.0, 7.0, 1.0)
    };
    let culled = point(Vec2::new(120.0, 7.0), 9.0, 11.0, 1.0);
    let slices = [
        LightMap2DSlice { ambient: [0.25; 3], points: &[hard, culled] },
        LightMap2DSlice { ambient: [0.25; 3], points: &[half] },
        LightMap2DSlice { ambient: [0.0; 3], points: &[falloff] },
        LightMap2DSlice { ambient: [2.0, 0.25, 1.0], points: &[] },
        LightMap2DSlice { ambient: [0.0; 3], points: &[] },
    ];
    let frame = LightMap2DFrame { size, view_proj: OrderedQuadSpace::Screen(size).view_proj(), slices: &slices };
    let unlit = [
        OrderedQuad::sprite([22.0, 10.0, 8.0, 4.0], [0.0; 4], [1.0; 4], sheet, QuadFilter::Linear, None)
            .with_nearest_texels([0.0, 0.0, 2.0, 1.0], [0.0, 0.0, 1.99, 0.0], [1, 0]),
        OrderedQuad::sprite([28.0, 0.0, 4.0, 4.0], [0.0, 0.0, 1.0, 1.0], [1.0; 4], green, QuadFilter::Nearest, None),
        OrderedQuad::missing_sprite([24.0, 4.0, 8.0, 6.0], None),
        OrderedQuad::sprite([30.0, 10.0, 2.0, 4.0], [0.0; 4], [1.0; 4], sheet, QuadFilter::Linear, None)
            .with_uv_clamp([0.625, 0.5, 0.625, 0.5]),
    ];
    let samples = [
        quad([0.0, 0.0, 24.0, 5.0], 0),
        quad([0.0, 5.0, 24.0, 5.0], 1),
        quad([0.0, 10.0, 20.0, 6.0], 2),
        quad([20.0, 10.0, 2.0, 6.0], 4),
        unlit[0].with_light_slice(3),
        unlit[1],
        unlit[2].with_light_slice(4),
        unlit[3].with_light_slice(3),
    ];
    let original = [
        OrderedQuad::solid([0.0, 0.0, 24.0, 5.0], [1.0; 4], 0.0, None),
        OrderedQuad::solid([0.0, 5.0, 24.0, 5.0], [1.0; 4], 0.0, None),
        OrderedQuad::solid([0.0, 10.0, 20.0, 6.0], [1.0; 4], 0.0, None),
        OrderedQuad::solid([20.0, 10.0, 2.0, 6.0], [1.0; 4], 0.0, None),
        unlit[0], unlit[1], unlit[2], unlit[3],
    ];
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let map = lightmaps.render_observed(&gpu, &mut encoder, frame, &mut trace).unwrap();
    assert_eq!(trace.ended, 5);
    for (index, &(slice, ref view, _, _)) in trace.passes.iter().enumerate() {
        assert_eq!(slice as usize, index);
        assert_eq!(map.slice_view(slice), Some(view));
    }
    assert!(map.slice_view(5).is_none());
    assert_eq!(trace.passes.iter().map(|p| p.3.len()).collect::<Vec<_>>(), [2, 3, 1, 0, 0]);
    assert_eq!(trace.passes[0].3[0].scissor, [0, 0, 19, 16]);
    assert_eq!(trace.passes[1].3[2].kind, LightMap2DDrawKind::Transmitted);
    assert_eq!(trace.passes[2].3[0].stencil_reference, None);
    let stats = renderer.render_with_lightmap(&gpu, &mut encoder, &mut textures, clear_pass(&target, &samples), map_view(map));
    assert_eq!(stats, OrderedQuadStats { batches: 3, quads: samples.len() });
    let blit = ViewportBlitRenderer::new_nearest(&gpu, target.format);
    blit.blit(&gpu, &mut encoder, map.slice_view(1).unwrap(), &preview.view, BlitParams {
        dst_size: size, rect_px: [0.0, 0.0, 32.0, 16.0], corner_radius: 0.0,
    });
    let mut off_trace = Trace::default();
    let fallback = lightmaps.render_observed(&gpu, &mut encoder, LightMap2DFrame { slices: &[], ..frame }, &mut off_trace);
    assert!(fallback.is_none());
    assert!(off_trace.passes.is_empty());
    assert_eq!(stats, renderer.render_with_lightmap(&gpu, &mut encoder, &mut textures, clear_pass(&off, &samples), fallback.and_then(map_view)));
    assert_eq!(stats, renderer.render(&gpu, &mut encoder, &mut textures, clear_pass(&baseline, &original)));
    gpu.queue.submit(Some(encoder.finish()));

    let lit = target.readback_rgba8(&gpu).unwrap();
    let off = off.readback_rgba8(&gpu).unwrap();
    let baseline = baseline.readback_rgba8(&gpu).unwrap();
    let preview = preview.readback_rgba8(&gpu).unwrap();
    gray(pixel(&preview, 32, 14, 6), 0.625);
    assert_eq!(off, baseline, "zero-light path must match the entire original RGBA frame");
    gray(pixel(&lit, 32, 8, 3), 1.0);
    gray(pixel(&lit, 32, 14, 3), 0.25);
    gray(pixel(&lit, 32, 14, 6), 0.625);
    gray(pixel(&lit, 32, 22, 6), 0.25);
    gray(pixel(&lit, 32, 7, 11), 1.0);
    gray(pixel(&lit, 32, 11, 11), 0.25);
    gray(pixel(&lit, 32, 14, 11), 0.0);
    gray(pixel(&lit, 32, 20, 11), 0.0);
    assert_eq!(pixel(&lit, 32, 24, 11), [0; 4], "transparent atlas texel");
    let hdr = pixel(&lit, 32, 27, 11);
    let alpha = 128.0 / 255.0;
    let source_red = ((alpha + 0.055_f32) / 1.055).powf(2.4);
    let expected = [srgb(source_red * 2.0 * alpha), srgb(0.25 * alpha), srgb(alpha), 128];
    assert!(hdr.iter().zip(expected).all(|(&actual, exp)| actual.abs_diff(exp) <= 1), "{hdr:?} vs {expected:?}");
    assert_eq!(hdr, pixel(&lit, 32, 31, 11), "linear clamped and nearest-texel atlas samples agree");
    let original = pixel(&off, 32, 27, 11);
    assert_eq!(hdr[3], original[3]);
    assert!(hdr[0] > original[0], "HDR must brighten the dark red tint");
    assert_eq!(pixel(&lit, 32, 30, 2), [0, 255, 0, 255]);
    assert_eq!(pixel(&lit, 32, 27, 6), pixel(&off, 32, 27, 6));
    println!("{} {:?} software={}: 5 HDR slices, 5 passes/6 draws, D2 preview verified, hard={:?} half={:?} HDR-alpha={hdr:?}, atlas batches={}, fallback RGBA identical",
        gpu.caps.adapter_name, gpu.caps.backend, gpu.caps.is_software,
        pixel(&lit, 32, 14, 3), pixel(&lit, 32, 14, 6), stats.batches);
}

#[test]
fn stencil_rollover_loads_color_and_clears_references() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let size = [8, 4];
    let target = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
    let replay = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
    let mut textures = BindlessTextureTable::new(&gpu, 1);
    let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    let mut lightmaps = LightMap2DRenderer::default();
    let left = shadow_rect(0.0, 4.0, 4.0);
    let right = shadow_rect(4.0, 8.0, 4.0);
    let setup = point(Vec2::new(4.0, 2.0), 5.0, 6.0, 1.0 / 1024.0);
    let stamp_right = LightMap2DPoint { shadow: LightMap2DShadow::Triangles(&right), ..setup };
    let mut points = vec![stamp_right; 255];
    points[0] = LightMap2DPoint { radiance: [0.125; 3], shadow: LightMap2DShadow::Triangles(&left), ..setup };
    points.push(LightMap2DPoint { radiance: [0.25; 3], ..stamp_right });
    let blocked = LightMap2DPoint { radiance: [0.25; 3], shadow: LightMap2DShadow::FullyOccluded, ..setup };
    points.push(blocked);
    points.push(LightMap2DPoint { shadow_strength: 0.5, ..blocked });
    let frame = || LightMap2DFrame { size, view_proj: OrderedQuadSpace::Screen(size).view_proj(), slices: &[] };
    let slices = [LightMap2DSlice { ambient: [0.125; 3], points: &points }];
    let draw = [quad([0.0, 0.0, 8.0, 4.0], 0)];

    let mut trace = Trace::default();
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let map = lightmaps.render_observed(&gpu, &mut encoder, LightMap2DFrame { slices: &slices, ..frame() }, &mut trace).unwrap();
    renderer.render_with_lightmap(&gpu, &mut encoder, &mut textures, clear_pass(&target, &draw), map_view(map));
    assert_eq!(trace.ended, 2);
    assert_eq!(trace.passes[0].1, trace.passes[1].1, "same HDR slice across continuation");
    assert!(matches!(trace.passes[0].2, wgpu::LoadOp::Clear(_)));
    assert!(matches!(trace.passes[1].2, wgpu::LoadOp::Load));
    assert_eq!(trace.passes[0].3.len(), 510);
    assert_eq!(trace.passes[0].3[508].stencil_reference, Some(255));
    assert_eq!(trace.passes[1].3[0].stencil_reference, Some(1));
    assert_eq!(trace.passes[1].3[0].point_index, 255);
    assert_eq!(trace.passes[1].3.len(), 7);

    let mut truncated = Trace { stop_after: Some(511), ..Default::default() };
    let map = lightmaps.render_observed(&gpu, &mut encoder, LightMap2DFrame { slices: &slices, ..frame() }, &mut truncated).unwrap();
    assert_eq!(truncated.ended, 2);
    assert_eq!(truncated.passes[1].3.len(), 1);
    assert_eq!(truncated.passes[1].3[0].kind, LightMap2DDrawKind::ShadowStencil);
    renderer.render_with_lightmap(&gpu, &mut encoder, &mut textures, clear_pass(&replay, &draw), map_view(map));
    gpu.queue.submit(Some(encoder.finish()));
    let rendered = target.readback_rgba8(&gpu).unwrap();
    let replay = replay.readback_rgba8(&gpu).unwrap();
    gray(pixel(&rendered, 8, 1, 2), 0.125 + 254.0 / 1024.0 + 0.25 + 0.125);
    gray(pixel(&rendered, 8, 6, 2), 0.125 + 0.125 + 0.125);
    gray(pixel(&replay, 8, 1, 2), 0.125 + 254.0 / 1024.0);
    gray(pixel(&replay, 8, 6, 2), 0.125 + 0.125);
    println!("{} {:?} software={}: 258 shadowed lights, refs 255 -> 1, Load preserved HDR, 2 passes/{} draws, replay stopped at draw {}",
        gpu.caps.adapter_name, gpu.caps.backend, gpu.caps.is_software, trace.draws, truncated.draws);
}
