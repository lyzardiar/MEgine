use super::*;
use crate::{BindlessTextureTable, GpuDevice, GpuDeviceConfig, LightMap2DFrame, LightMap2DRenderer, LightMap2DSlice, OffscreenCaptureTarget,
    OrderedDrawInfo, OrderedDrawObserver, OrderedPassTrace, OrderedPrimitive, OrderedQuadDraw, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStreamPass, QuadFilter, wgpu};

const SIZE: [u32; 2] = [8, 4];
const ORIGIN: [f32; 3] = [-1.0, 1.0, 0.0];
const AXES: [[f32; 3]; 2] = [[2.0, 0.0, 0.0], [0.0, -2.0, 0.0]];
const CLIP: [Vec4; 3] = [Vec4::new(-1.0, 1.0, 0.0, 1.0), Vec4::new(-1.0, -1.0, 0.0, 1.0), Vec4::new(1.0, 1.0, 0.0, 1.0)];
const UV: [[f32; 2]; 3] = [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0]];

#[derive(Default)]
struct Trace(Vec<OrderedDrawInfo>);

impl OrderedDrawObserver for Trace {
    fn draw(&mut self, draw: OrderedDrawInfo) -> bool {
        self.0.push(draw);
        false
    }
}

fn tagged(quad: OrderedQuad, entity_bits: u64) -> OrderedQuad {
    quad.with_debug_source(OrderedQuadSource { entity_bits, sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: None })
}

fn srgb8(value: f32) -> u8 {
    (255.0 * (1.055 * value.powf(1.0 / 2.4) - 0.055)).round() as u8
}

#[test]
fn world_projected_triangles_interleave_and_split_across_bindless_pages() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut textures = BindlessTextureTable::new(&gpu, 3);
    // A two-texel subrect starts at x=1 and is flanked by magenta guard texels.
    let atlas = textures.upload_rgba8(&gpu, 4, 1, &[255, 0, 255, 255, 255, 0, 0, 255, 0, 255, 0, 255, 255, 0, 255, 255], true);
    let atlas_page = textures.binding_page(atlas);
    let blue = loop {
        let handle = textures.upload_rgba8(&gpu, 1, 1, &[0, 0, 255, 255], true);
        if textures.binding_page(handle) != atlas_page { break handle; }
    };
    let solid = |entity, color| tagged(OrderedQuad::world_solid(ORIGIN, AXES, color), entity);
    let sprite = |entity, texture| tagged(OrderedQuad::world_sprite(ORIGIN, AXES, [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, 0.5], texture, QuadFilter::Linear), entity);
    let subrect = |entity| sprite(entity, atlas).with_nearest_texels([0.0, 0.0, 2.0, 1.0], [0.5, 0.5, 1.5, 0.5], [1, 0]);
    let first = [solid(1, [0.0, 0.0, 0.0, 1.0])];
    let middle = [solid(3, [1.0, 0.0, 0.0, 0.5])];
    let fill = [WorldProjectedTriangle::new(solid(2, [0.0, 1.0, 0.0, 1.0]), CLIP, UV).unwrap()];
    let overlay = [
        WorldProjectedTriangle::new(subrect(4), CLIP, UV).unwrap(),
        WorldProjectedTriangle::new(sprite(5, blue), CLIP, UV).unwrap(),
        WorldProjectedTriangle::new(subrect(6).with_light_slice(1), [CLIP[0], CLIP[2], CLIP[1]], [UV[0], UV[2], UV[1]]).unwrap(),
    ];
    let primitives = overlay.map(OrderedPrimitive::WorldProjected);
    let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    let mut lights = LightMap2DRenderer::new(&gpu);
    let slices = [LightMap2DSlice { global_linear_rgb: [1.0; 3], points: &[] }, LightMap2DSlice { global_linear_rgb: [0.25; 3], points: &[] }];
    for use_primitives in [false, true] {
        let tail = if use_primitives { [OrderedQuadDraw::Primitives { primitives: &primitives, light_slice: None }, OrderedQuadDraw::Projected(&[])] }
            else { [OrderedQuadDraw::Projected(&overlay[..2]), OrderedQuadDraw::Projected(&overlay[2..])] };
        let draws = [OrderedQuadDraw::Stream(&first), OrderedQuadDraw::Projected(&fill), OrderedQuadDraw::Stream(&middle), tail[0], tail[1]];
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let lightmap = lights.render(&gpu, &mut encoder, LightMap2DFrame { size: SIZE, view_proj: Mat4::IDENTITY, slices: &slices }, None).unwrap();
        let mut trace = Trace::default();
        let stats = renderer.render_stream_lit_with_trace(&gpu, &mut encoder, &mut textures, OrderedQuadStreamPass {
            target: &target.view, space: OrderedQuadSpace::World(Mat4::IDENTITY), draws: &draws, glyph_atlas: None, clear: Some(wgpu::Color::TRANSPARENT),
        }, Some(lightmap), Some(OrderedPassTrace { label: "world projected triangles", writes: None, draws: &mut trace }));
        assert_eq!((stats.quads, stats.batches), (6, 6));
        let order: Vec<_> = trace.0.iter().map(|draw| (draw.vertices.end, draw.texture_page, draw.sources[0].source.entity_bits, draw.sources[0].lightmap_slice)).collect();
        assert_eq!(order, [(4, 0, 1, None), (3, 0, 2, None), (4, 0, 3, None), (3, atlas_page, 4, None),
            (3, textures.binding_page(blue), 5, None), (3, atlas_page, 6, Some(1))]);
        assert_eq!(trace.0[5].instances, 2..3);
        gpu.queue.submit(Some(encoder.finish()));
        let pixels = target.readback_rgba8(&gpu).unwrap();
        for (x, expected) in [(1, [0.3125, 0.0625, 0.25]), (6, [0.0625, 0.3125, 0.25])] {
            let actual = &pixels[x * 4..x * 4 + 4];
            let [r, g, b] = expected.map(srgb8);
            let expected = [r, g, b, 255];
            assert!(actual.iter().zip(expected).all(|(&a, b)| a.abs_diff(b) <= 2), "pixel x={x}: {actual:?} vs {expected:?}");
        }
    }
}

#[test]
fn world_projected_triangle_rejects_invalid_clip_and_uv() {
    let quad = OrderedQuad::world_solid(ORIGIN, AXES, [1.0; 4]);
    assert_eq!(std::mem::size_of::<ProjectedTriangleInstance>(), 208);
    assert!(WorldProjectedTriangle::new(quad, CLIP, UV).is_some());
    assert!(WorldProjectedTriangle::new(quad, CLIP.map(|p| p + Vec4::X * 4.0), UV).is_none());
    assert!(WorldProjectedTriangle::new(quad, [Vec4::ZERO, CLIP[1], CLIP[2]], UV).is_none());
    assert!(WorldProjectedTriangle::new(quad, [Vec4::splat(f32::INFINITY), CLIP[1], CLIP[2]], UV).is_none());
    assert!(WorldProjectedTriangle::new(quad, CLIP, [[f32::NAN, 0.0], UV[1], UV[2]]).is_none());
}
