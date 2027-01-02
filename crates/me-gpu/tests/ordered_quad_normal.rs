use me_base::{Mat4, Vec3};
use me_base::{CookedTexture, CookedTextureFormat, MipSlice};
use me_gpu::{wgpu, BindlessTextureTable, GpuDevice, GpuDeviceConfig, LightMap2DDirectionalFrame, LightMap2DDirectionalPoint, LightMap2DDirectionalSlice, LightMap2DPoint, LightMap2DRenderer, LightMap2DShadow, OffscreenCaptureTarget, OrderedDrawInfo, OrderedDrawObserver, OrderedPassTrace, OrderedQuad, OrderedQuadBuffer, OrderedQuadDraw, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStreamPass, QuadFilter, QuadNormal};

const SIZE: [u32; 2] = [8, 4];
const ORIGIN: [f32; 3] = [-1.0, 1.0, 0.0];
const AXES: [[f32; 3]; 2] = [[2.0, 0.0, 0.0], [0.0, -2.0, 0.0]];
const PROBE: usize = (SIZE[0] as usize + 3) * 4;

fn encoder(gpu: &GpuDevice) -> wgpu::CommandEncoder {
    gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default())
}

fn srgb8(value: f32) -> u8 {
    let display = if value <= 0.0031308 { 12.92 * value } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 };
    (255.0 * display.clamp(0.0, 1.0)).round() as u8
}

fn assert_probe(pixels: &[u8], expected: [u8; 4]) {
    let actual = &pixels[PROBE..PROBE + 4];
    assert!(actual.iter().zip(expected).all(|(&a, b)| a.abs_diff(b) <= 1), "probe {actual:?} expected {expected:?}");
}

fn normal(texture: u16) -> QuadNormal {
    QuadNormal {
        texture, uv_rect: [0.0, 0.0, 1.0, 1.0], uv_clamp: [0.0, 0.0, 1.0, 1.0],
        filter: QuadFilter::Linear, texel_origin: None, scale: 1.0, flip: [false; 2],
    }
}

#[test]
fn ordered_quad_directional_normal_tangent_basis_and_neutral_bytes() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut textures = BindlessTextureTable::new(&gpu, 4);
    let mut sheet = [128, 128, 255, 255].repeat(8);
    let slope = [51, 189, 209, 255];
    sheet[24..28].copy_from_slice(&slope);
    let normal_sheet = textures.upload_rgba8(&gpu, 4, 2, &sheet, false);
    let zero = textures.upload_rgba8(&gpu, 1, 1, &[0, 0, 0, 255], false);
    let bad_srgb = textures.upload_rgba8(&gpu, 1, 1, &slope, true);
    let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    let mut lights = LightMap2DRenderer::new(&gpu);
    let point = LightMap2DDirectionalPoint {
        light: LightMap2DPoint { center: [0.75, -0.1], inner_radius: 2.0, outer_radius: 2.0, linear_rgb: [0.75; 3],
            falloff_exponent: 1.0, shadow_strength: 0.0, shadow_softness: 0.0, shadow: LightMap2DShadow::None,
            spot_dir_cos: [1.0, 0.0, -2.0, -2.0] },
        height: 0.35,
    };
    let slices = [LightMap2DDirectionalSlice { global_linear_rgb: [0.1; 3], points: &[point] }];
    let mut enc = encoder(&gpu);
    let map = lights.render_directional(&gpu, &mut enc, LightMap2DDirectionalFrame { size: SIZE, view_proj: Mat4::IDENTITY, slices: &slices }, None).unwrap();
    gpu.queue.submit(Some(enc.finish()));
    let light = Vec3::new(0.875, -0.35, 0.35).normalize();
    let ts = Vec3::from_array([slope[0], slope[1], slope[2]].map(|byte| 2.0 * f32::from(byte) / 255.0 - 1.0));
    let sample = QuadNormal { uv_rect: [0.0; 4], uv_clamp: [0.0; 4], texel_origin: Some([2, 1]), ..normal(normal_sheet) };
    let rgb = |world: Vec3, scale: f32| srgb8(0.85 + (0.1 + 0.75 * world.normalize().dot(light).max(0.0) - 0.85) * scale.clamp(0.0, 1.0));
    let mut draw = |origin, axes, normal| {
        let mut enc = encoder(&gpu);
        let quad = OrderedQuad::world_sprite(origin, axes, [0.0, 0.0, 1.0, 1.0], [1.0; 4], 0, QuadFilter::Nearest)
            .with_light_slice(0).with_sprite_normal(normal);
        assert_eq!(quad.has_active_normal(), normal.scale > 0.0);
        renderer.render_lit_with_trace(&gpu, &mut enc, &mut textures, me_gpu::OrderedQuadPass {
            target: &target.view, space: OrderedQuadSpace::World(Mat4::IDENTITY), quads: &[quad], glyph_atlas: None,
            clear: Some(wgpu::Color::TRANSPARENT),
        }, Some(map), None);
        gpu.queue.submit(Some(enc.finish()));
        target.readback_rgba8(&gpu).unwrap()
    };
    let rgba = |gray| [gray, gray, gray, 255];
    for flip in [[false, false], [true, false], [false, true], [true, true]] {
        let dirs = flip.map(|flip| if flip { -1.0 } else { 1.0 });
        let expected = rgb(Vec3::new(ts.x * dirs[0], ts.y * dirs[1], ts.z), 1.0);
        assert_probe(&draw(ORIGIN, AXES, QuadNormal { flip, ..sample }), rgba(expected));
    }
    let mirrored = draw([1.0, 1.0, 0.0], [[-2.0, 0.0, 0.0], AXES[1]], QuadNormal { flip: [true, false], ..sample });
    assert_probe(&mirrored, rgba(rgb(ts, 1.0)));
    for angle in [90.0_f32, 37.0] {
        let rotation = Mat4::from_rotation_z(angle.to_radians());
        let rotate = |xyz| rotation.transform_vector3(Vec3::from_array(xyz)).to_array();
        let expected = rgb(rotation.transform_vector3(ts), 1.0);
        assert_probe(&draw(rotate(ORIGIN), AXES.map(rotate), sample), rgba(expected));
    }
    let linear_sample = QuadNormal { uv_rect: [0.625, 0.75, 0.625, 0.75], scale: 0.5, ..normal(normal_sheet) };
    assert_probe(&draw(ORIGIN, AXES, linear_sample), rgba(rgb(Vec3::new(ts.x * 0.5, ts.y * 0.5, ts.z), 0.5)));
    let neutral = QuadNormal { texel_origin: Some([0, 0]), ..sample };
    let neutral_image = draw(ORIGIN, AXES, neutral);
    assert_probe(&neutral_image, rgba(rgb(Vec3::Z, 1.0)));
    assert_eq!(neutral_image, draw(ORIGIN, AXES, QuadNormal { flip: [true, true], ..neutral }));
    assert_eq!(neutral_image, draw(ORIGIN, AXES, normal(zero)));
    for invalid in [QuadNormal { scale: 0.0, ..sample }, normal(bad_srgb)] {
        assert_probe(&draw(ORIGIN, AXES, invalid), rgba(srgb8(0.85)));
    }
}

#[derive(Default)]
struct Trace(Vec<OrderedDrawInfo>);

impl OrderedDrawObserver for Trace {
    fn draw(&mut self, draw: OrderedDrawInfo) -> bool { self.0.push(draw); false }
}

fn check_page_order(gpu: &GpuDevice, capacity: u32) {
    let target = OffscreenCaptureTarget::new(gpu, SIZE[0], SIZE[1]);
    let mut textures = BindlessTextureTable::new(gpu, capacity);
    let a = textures.upload_rgba8(gpu, 1, 1, &[255; 4], true);
    let n0 = textures.upload_rgba8(gpu, 1, 1, &[255, 128, 200, 255], false);
    let b = textures.upload_rgba8(gpu, 1, 1, &[255; 4], true);
    textures.upload_rgba8(gpu, 1, 1, &[255; 4], true);
    let n1 = textures.upload_rgba8(gpu, 1, 1, &[16, 128, 200, 255], false);
    let [a_page, b_page, n0_page, n1_page] = [a, b, n0, n1].map(|handle| textures.binding_page(handle));
    assert_ne!(a_page, b_page);
    assert_ne!(n0_page, n1_page);
    let tint = [[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 0.5], [0.0, 0.0, 1.0, 0.5],
        [1.0, 1.0, 0.0, 0.5], [0.0, 1.0, 1.0, 0.5], [0.0, 0.0, 1.0, 0.5], [1.0, 0.0, 1.0, 0.5], [0.0, 1.0, 0.0, 0.5]];
    let sprite = |i: usize, color, sample: Option<u16>, lit| {
        let mut quad = OrderedQuad::world_sprite(ORIGIN, AXES, [0.0, 0.0, 1.0, 1.0], tint[i], color, QuadFilter::Nearest);
        if let Some(handle) = sample { quad = quad.with_sprite_normal(normal(handle)); }
        if lit { quad = quad.with_light_slice(0); }
        quad
    };
    let mut quads = [
        OrderedQuad::world_solid(ORIGIN, AXES, tint[0]), sprite(1, a, None, true), sprite(2, a, Some(n0), true),
        sprite(3, a, Some(n1), false), sprite(4, a, Some(n1), true), sprite(5, b, None, true),
        sprite(6, b, Some(n1), true), sprite(7, a, Some(n0), true),
    ];
    for (index, quad) in quads.iter_mut().enumerate() {
        *quad = quad.with_debug_source(me_gpu::OrderedQuadSource {
            entity_bits: index as u64 + 1, sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: None,
        });
    }
    let cache = OrderedQuadBuffer::upload(gpu, &textures, &quads);
    let renderer = OrderedQuadRenderer::new(gpu, target.format, &textures);
    let mut lights = LightMap2DRenderer::new(gpu);
    let slices = [LightMap2DDirectionalSlice { global_linear_rgb: [0.25; 3], points: &[] }];
    let mut enc = encoder(gpu);
    let map = lights.render_directional(gpu, &mut enc, LightMap2DDirectionalFrame { size: SIZE, view_proj: Mat4::IDENTITY, slices: &slices }, None).unwrap();
    gpu.queue.submit(Some(enc.finish()));
    let expected = [
        (0..4, a_page, Some(n0_page)), (4..5, a_page, Some(n1_page)), (5..7, b_page, Some(n1_page)), (7..8, a_page, Some(n0_page)),
    ];
    let tinted = |directional: bool| {
        let mut rgb = [0.0; 3];
        for (i, tint) in tint.into_iter().enumerate() {
            let energy = if directional && i != 0 && i != 3 { 0.25 } else { 1.0 };
            for c in 0..3 { rgb[c] = tint[c] * energy * tint[3] + rgb[c] * (1.0 - tint[3]); }
        }
        [srgb8(rgb[0]), srgb8(rgb[1]), srgb8(rgb[2]), 255]
    };
    let stream = [OrderedQuadDraw::Stream(&quads[..3]), OrderedQuadDraw::Stream(&quads[3..])];
    let cached = [OrderedQuadDraw::Cached(&cache)];
    for draws in [&stream[..], &cached[..]] {
        for directional in [true, false] {
            let mut enc = encoder(gpu);
            let mut trace = Trace::default();
            let stats = renderer.render_stream_lit_with_trace(gpu, &mut enc, &mut textures, OrderedQuadStreamPass {
                target: &target.view, space: OrderedQuadSpace::World(Mat4::IDENTITY), draws, glyph_atlas: None, clear: Some(wgpu::Color::TRANSPARENT),
            }, directional.then_some(map), Some(OrderedPassTrace { label: "test normal Page runs", draws: &mut trace, writes: None }));
            assert_eq!((stats.quads, stats.batches), (quads.len(), if directional { 4 } else { 3 }));
            let order: Vec<_> = trace.0.iter().flat_map(|draw| draw.sources.iter().map(|source| source.source.entity_bits)).collect();
            assert_eq!(order, (1..=8).collect::<Vec<_>>());
            if directional {
                let runs: Vec<_> = trace.0.iter().map(|draw| (draw.instances.clone(), draw.texture_page, draw.normal_texture_page)).collect();
                assert_eq!(runs, expected);
            } else {
                assert!(trace.0.iter().all(|draw| draw.normal_texture_page.is_none()));
            }
            gpu.queue.submit(Some(enc.finish()));
            assert_probe(&target.readback_rgba8(gpu).unwrap(), tinted(directional));
        }
    }
    let plane_cache = OrderedQuadBuffer::upload(gpu, &textures, &quads[..2]);
    let srgb = CookedTexture {
        width: 1, height: 1, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 1, height: 1, offset: 0, byte_len: 4 }], data: vec![128, 128, 255, 255],
    };
    assert!(textures.replace_cooked(gpu, n0, &srgb));
    assert!(!cache.is_compatible(&textures), "replacing a linear normal with sRGB invalidates the cached binding");
    assert!(plane_cache.is_compatible(&textures));
    println!("ordered normal pages on {} / {:?}: {} slots per page, 4 directional runs and 3 overlay runs", gpu.caps.adapter_name, gpu.caps.backend, textures.slots_per_page());
}

#[test]
fn ordered_quad_dual_pages_inherit_wildcards_and_preserve_stream_and_cached_order() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    check_page_order(&gpu, 1);
    check_page_order(&gpu, 3);
}

#[cfg(windows)]
#[test]
fn ordered_quad_dual_pages_on_software_adapter_when_available() {
    match GpuDevice::new_headless(GpuDeviceConfig { force_software_warp: true, ..Default::default() }) {
        Ok(gpu) => {
            assert!(gpu.caps.is_software);
            check_page_order(&gpu, 128);
        }
        Err(me_gpu::GpuError::NoAdapter) => println!("No software adapter available for the native fallback probe"),
        Err(error) => panic!("software adapter initialization: {error}"),
    }
}
