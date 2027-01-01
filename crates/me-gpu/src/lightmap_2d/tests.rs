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
    LightMap2DPoint {
        center: [0.0; 2], inner_radius: 2.0, outer_radius: 2.0, linear_rgb, falloff_exponent: 1.0,
        shadow_strength, shadow_softness: 0.0, shadow, spot_dir_cos: [1.0, 0.0, -2.0, -2.0],
    }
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

#[test]
fn lightmap_2d_gpu_mrt_signed_layers_keep_alpha_and_share_stencil() {
    use me_base::Vec3;

    let gpu = gpu();
    let mut lights = LightMap2DRenderer::new(&gpu);
    let mut enc = encoder(&gpu);
    let partial = LightMap2DDirectionalPoint {
        light: LightMap2DPoint { center: [0.75, 0.0], ..point([0.5, 0.25, 0.125], 0.5, LightMap2DShadow::Triangles(&LEFT)) },
        height: 0.25,
    };
    let points = [partial];
    let globals = [0.125, 0.25, 0.375];
    let slices = [
        LightMap2DDirectionalSlice { global_linear_rgb: globals, points: &points },
        LightMap2DDirectionalSlice { global_linear_rgb: [0.25; 3], points: &[] },
    ];
    let mut trace = Trace::default();
    let directional = LightMap2DDirectionalFrame { size: SIZE, view_proj: Mat4::IDENTITY, slices: &slices };
    let map = lights.render_directional(&gpu, &mut enc, directional, Some(&mut trace)).unwrap().snapshot(&gpu, &mut enc);
    assert_eq!((map.layer_stride(), map.texture.depth_or_array_layers()), (4, 8));
    assert_eq!(map.globals()[0], [0.125, 0.25, 0.375, 0.0]);
    assert_eq!(trace.loads.len(), 2);
    assert_eq!(trace.events, [
        (LightMap2DEventKind::Clear, None), (LightMap2DEventKind::ShadowStencil, Some(0)),
        (LightMap2DEventKind::Accumulate, Some(0)), (LightMap2DEventKind::Accumulate, Some(0)),
        (LightMap2DEventKind::Clear, None),
    ]);
    let flat_slices = [LightMap2DSlice { global_linear_rgb: [0.0; 3], points: &[] }];
    let flat = lights.render(&gpu, &mut enc, frame(&flat_slices), None).unwrap();
    assert_eq!((flat.layer_stride(), flat.texture.depth_or_array_layers()), (1, 1));

    let pitch = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("directional coefficients test readback"),
        size: u64::from(pitch * SIZE[1] * map.texture.depth_or_array_layers()),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    enc.copy_texture_to_buffer(map.texture.as_image_copy(), wgpu::TexelCopyBufferInfo {
        buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: Some(SIZE[1]) },
    }, map.texture.size());
    gpu.queue.submit(Some(enc.finish()));
    let slice = buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| tx.send(result).unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    rx.recv().unwrap().unwrap();
    let raw = slice.get_mapped_range().unwrap();
    let texel = |layer: u32, x: u32, y: u32| {
        let at = ((layer * SIZE[1] + y) * pitch + x * 8) as usize;
        std::array::from_fn::<_, 4, _>(|channel| {
            let start = at + channel * 2;
            u16::from_le_bytes(raw[start..start + 2].try_into().unwrap())
        })
    };
    let unpack = |value: u16| {
        let sign = if value & 0x8000 == 0 { 1.0 } else { -1.0 };
        let exponent = i32::from((value >> 10) & 0x1f);
        let mantissa = f32::from(value & 0x3ff) / 1024.0;
        sign * if exponent == 0 { mantissa * 2.0_f32.powi(-14) } else { (1.0 + mantissa) * 2.0_f32.powi(exponent - 15) }
    };
    let basis = [
        Vec3::new((2.0_f32 / 3.0).sqrt(), 0.0, (1.0_f32 / 3.0).sqrt()),
        Vec3::new(-(1.0_f32 / 6.0).sqrt(), 0.5_f32.sqrt(), (1.0_f32 / 3.0).sqrt()),
        Vec3::new(-(1.0_f32 / 6.0).sqrt(), -0.5_f32.sqrt(), (1.0_f32 / 3.0).sqrt()),
    ];
    for (x, strength) in [(0, 0.5), (6, 1.0)] {
        let px = (x as f32 + 0.5) * 2.0 / SIZE[0] as f32 - 1.0;
        let incoming = Vec3::new(0.75 - px, -0.25, 0.25).normalize();
        let direct = Vec3::from_array(partial.light.linear_rgb) * strength;
        let expected = [Vec3::from_array(globals) + direct, direct * incoming.dot(basis[0]), direct * incoming.dot(basis[1]), direct * incoming.dot(basis[2])];
        for (layer, rgb) in expected.into_iter().enumerate() {
            let stored = texel(layer as u32, x, 1);
            assert_eq!(stored[3], 0x3c00, "directional layer {layer} alpha");
            for (actual, expected) in stored[..3].iter().copied().map(unpack).zip(rgb.to_array()) {
                assert!((actual - expected).abs() <= 0.0006, "layer {layer} at {x}: {actual} vs {expected}");
            }
        }
        assert_eq!(texel(4, x, 1), [0x3400, 0x3400, 0x3400, 0x3c00]);
        for layer in 5..8 { assert_eq!(texel(layer, x, 1), [0, 0, 0, 0x3c00]); }
    }
    assert!(unpack(texel(2, 0, 1)[0]) < 0.0, "directional coefficients must retain their sign");
    println!("MRT on {} / {:?}: 8 layers, signed coefficients and all sampled alpha values verified", gpu.caps.adapter_name, gpu.caps.backend);
}

#[test]
fn lightmap_2d_spot_freeform_soft_shadow_and_directional_global() {
    let gpu = gpu();
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut lights = LightMap2DRenderer::new(&gpu);
    let mut textures = BindlessTextureTable::new(&gpu, 1);
    let quads = OrderedQuadRenderer::new(&gpu, target.format, &textures);

    // Spot pointing +X with 70° outer / 40° inner cone (pixel (7,1) is at ~15.95° inside inner cone,
    // pixel (5,1) is at ~33.7° inside the smoothstep falloff zone, pixel (1,1) is behind the cone).
    let cos_outer = 35.0_f32.to_radians().cos();
    let cos_inner = 20.0_f32.to_radians().cos();
    let spot = LightMap2DPoint {
        center: [0.0, 0.0], inner_radius: 2.0, outer_radius: 2.0, linear_rgb: [1.0; 3],
        falloff_exponent: 1.0, shadow_strength: 0.0, shadow_softness: 0.0, shadow: LightMap2DShadow::None,
        spot_dir_cos: [1.0, 0.0, cos_outer, cos_inner],
    };
    let mut enc = encoder(&gpu);
    let pts = [spot];
    let slices = [LightMap2DSlice { global_linear_rgb: [0.0; 3], points: &pts }];
    let map = lights.render(&gpu, &mut enc, frame(&slices), None).unwrap();
    quads.render_lit_with_trace(&gpu, &mut enc, &mut textures, OrderedQuadPass {
        target: &target.view, space: OrderedQuadSpace::Screen(SIZE), quads: &[full_quad().with_light_slice(0)],
        glyph_atlas: None, clear: Some(wgpu::Color::TRANSPARENT),
    }, Some(map), None);
    gpu.queue.submit(Some(enc.finish()));
    let px = target.readback_rgba8(&gpu).unwrap();
    assert_eq!(pixel(&px, 7, 1)[0], 255, "in front of spot cone");
    assert!((1..255).contains(&pixel(&px, 5, 1)[0]), "spot cone smoothstep falloff");
    assert_eq!(pixel(&px, 1, 1)[0], 0, "behind spot cone");

    // Soft shadow mask: left half umbra (1,1), transition strip in center.
    let soft_tris = [
        [LightMap2DSoftVertex { position: [-2.0, -2.0], uv: [1.0, 1.0] },
         LightMap2DSoftVertex { position: [0.0, -2.0], uv: [1.0, 1.0] },
         LightMap2DSoftVertex { position: [-2.0, 2.0], uv: [1.0, 1.0] }],
        [LightMap2DSoftVertex { position: [0.0, -2.0], uv: [1.0, 1.0] },
         LightMap2DSoftVertex { position: [0.0, 2.0], uv: [1.0, 1.0] },
         LightMap2DSoftVertex { position: [-2.0, 2.0], uv: [1.0, 1.0] }],
    ];
    let soft_pt = LightMap2DPoint {
        shadow_strength: 1.0, shadow_softness: 0.25, shadow: LightMap2DShadow::Soft(&soft_tris),
        ..point([1.0; 3], 1.0, LightMap2DShadow::None)
    };
    let ff_verts = [
        LightMap2DFreeformVertex { position: [-1.0, -1.0], falloff: 1.0, dir_hint: [-1.0, -1.0] },
        LightMap2DFreeformVertex { position: [0.0, -1.0], falloff: 1.0, dir_hint: [0.0, -1.0] },
        LightMap2DFreeformVertex { position: [0.0, 1.0], falloff: 1.0, dir_hint: [0.0, 1.0] },
    ];
    let ff = LightMap2DFreeform {
        vertices: &ff_verts, bounds: [[-1.0, -1.0], [0.0, 1.0]], linear_rgb: [0.5; 3],
        falloff_exponent: 1.0, height: 1.0, shadow_strength: 0.0, shadow_softness: 0.0, shadow: LightMap2DShadow::None,
    };
    let spts = [soft_pt];
    let ffs = [ff];
    let b0 = 0.5 * (2.0_f32 / 3.0).sqrt();
    let b1 = -0.5 * (1.0_f32 / 6.0).sqrt();
    let ext = [LightMap2DSliceExt {
        global_linear_rgb: [0.0; 3],
        directional_global_flat_rgb: [0.5; 3],
        global_basis_rgb: [[b0; 3], [b1; 3], [b1; 3]],
        points: &spts, point_heights: &[1.0], freeforms: &ffs,
    }];
    let mut trace = Trace::default();
    let mut enc = encoder(&gpu);
    let map = lights.render_ext(&gpu, &mut enc, LightMap2DFrameExt {
        size: SIZE, view_proj: Mat4::IDENTITY, directional: true, slices: &ext,
    }, Some(&mut trace)).unwrap();
    assert_eq!(map.layer_stride(), 4);
    assert_eq!(map.globals()[0], [0.0; 4]);
    assert!(trace.events.contains(&(LightMap2DEventKind::ShadowStencil, Some(0))));
    assert!(trace.events.iter().filter(|e| e.0 == LightMap2DEventKind::Accumulate).count() == 2);
    assert_eq!(trace.ends, 2);
    gpu.queue.submit(Some(enc.finish()));
}
