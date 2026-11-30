use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_4, FRAC_PI_6};

use me_base::{Mat4, Vec3, Vec4};
use me_gpu::{wgpu, BindlessTextureTable, GlyphAtlas, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedPrimitive, OrderedPrimitivePass, OrderedQuad, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats, OrientedClip, ProjectedQuad, QuadFilter};

const BLACK: [u8; 4] = [0, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const RED: [u8; 4] = [255, 0, 0, 255];

fn pixel(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    rgba[(y * width + x) * 4..][..4].try_into().unwrap()
}

fn screen_rotation(x: f32, y: f32, angle: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(x, y, 0.0)) * Mat4::from_rotation_z(angle)
}

#[test]
fn rotated_clip_chain_preserves_paint_order_across_texture_pages() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let target = OffscreenCaptureTarget::new(&gpu, 64, 64);
    let mut textures = BindlessTextureTable::new(&gpu, 2);
    let red_atlas = textures.upload_rgba8(&gpu, 2, 1, &[RED, BLUE].concat(), true);
    let green_texture = textures.upload_rgba8(&gpu, 1, 1, &GREEN, true);
    let mut atlas = GlyphAtlas::new(&gpu, 32);
    let glyph_row = [[255; 4]; 4].into_iter().chain([[255, 255, 255, 0]; 4]).flatten().collect::<Vec<_>>();
    let glyph = atlas.allocate_and_upload(&gpu, 8, 4, &glyph_row.repeat(4)).unwrap();
    let glyph_uv = [glyph.uv_min[0], glyph.uv_min[1], glyph.uv_max[0], glyph.uv_max[1]];
    let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    let space = OrderedQuadSpace::Screen([64, 64]);
    let projection = space.view_proj();
    let rotation = screen_rotation(32.0, 32.0, FRAC_PI_4);
    let clips = [
        OrientedClip::new([-16.0, -16.0, 32.0, 32.0], rotation.inverse()),
        OrientedClip::new([-8.0, -14.0, 20.0, 28.0], screen_rotation(32.0, 32.0, -FRAC_PI_6).inverse()),
    ];
    let project = |quad, transform, clips: &[OrientedClip]| OrderedPrimitive::Projected(ProjectedQuad::new(quad, transform, projection, clips, None).unwrap());
    let solid = |bounds, color| OrderedQuad::solid(bounds, color, 0.0, None);
    let bounds = [-22.0, -22.0, 44.0, 44.0];
    let half_alpha = [1.0, 1.0, 1.0, 0.5];
    let uv = [0.0, 0.0, 1.0, 1.0];
    let clamped = OrderedQuad::sprite(bounds, [0.0, 0.0, 0.5, 1.0], half_alpha, red_atlas, QuadFilter::Linear, None)
        .with_uv_clamp([0.25, 0.5, 0.25, 0.5]);
    let texels = OrderedQuad::sprite([1.0, 1.0, 5.0, 5.0], uv, [1.0; 4], red_atlas, QuadFilter::Nearest, None)
        .with_nearest_texels([0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.99, 0.99], [0, 0]);
    let quads = [
        OrderedPrimitive::Quad(solid([0.0, 0.0, 64.0, 64.0], [0.0, 0.0, 1.0, 1.0])),
        project(clamped, rotation, &clips),
        project(OrderedQuad::sprite(bounds, uv, half_alpha, green_texture, QuadFilter::Nearest, None), rotation, &clips),
        project(texels, Mat4::IDENTITY, &[]),
        project(OrderedQuad::solid([0.0, 0.0, 12.0, 12.0], [1.0; 4], 5.0, None), screen_rotation(51.0, 11.0, FRAC_PI_4), &[]),
        project(OrderedQuad::glyph([0.0, 0.0, 16.0, 8.0], glyph_uv, [1.0; 4], Some([2.0, 0.0, 14.0, 8.0])), screen_rotation(51.0, 60.0, -FRAC_PI_2), &[]),
        OrderedPrimitive::Quad(solid([28.0, 28.0, 4.0, 4.0], [1.0, 1.0, 0.0, 1.0])),
    ];
    assert!(ProjectedQuad::new(solid(bounds, [1.0; 4]), rotation, projection, &[OrientedClip::new([0.0; 4], Mat4::IDENTITY)], None).is_none());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let stats = renderer.render_primitives(&gpu, &mut encoder, &mut textures, OrderedPrimitivePass {
        target: &target.view, space, primitives: &quads, glyph_atlas: Some(&atlas), clear: None,
    });
    gpu.queue.submit(Some(encoder.finish()));
    let rgba = target.readback_rgba8(&gpu).unwrap();
    let at = |x, y| pixel(&rgba, 64, x, y);
    assert_eq!(stats, OrderedQuadStats { batches: 5, quads: 7 });
    let [r, g, b, a] = at(32, 32);
    assert!((135..=139).contains(&r) && (186..=190).contains(&g) && (135..=139).contains(&b) && a == 255, "{:?}", [r, g, b, a]);
    assert_eq!(at(15, 16), BLUE, "outside the outer diamond despite overlapping its AABB");
    assert_eq!(at(42, 25), BLUE, "inside the outer diamond, outside the rotated inner clip");
    assert_eq!(at(29, 29), [255, 255, 0, 255], "last legacy quad overlays both projected sprites");
    assert_eq!(at(5, 5), RED, "return to the original page and nearest source-local texel");
    assert_eq!(at(51, 12), BLUE, "rounding follows the original local corner");
    assert_eq!(at(51, 19), [255; 4]);
    assert_eq!(at(55, 59), BLUE, "glyph is clipped in its own local space");
    assert_eq!(at(55, 55), [255; 4], "opaque glyph texels follow the rotated quad");
    assert_eq!(at(55, 48), BLUE, "transparent glyph texels follow the rotated quad");
    eprintln!("{} {:?}: rotated nested clips, regions and blending; {} batches / {} quads", gpu.caps.adapter_name, gpu.caps.backend, stats.batches, stats.quads);
}

#[test]
fn perspective_clip_keeps_local_uv_for_near_crossing_and_reversed_winding() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let target = OffscreenCaptureTarget::new(&gpu, 128, 96);
    let unmirrored = OffscreenCaptureTarget::new(&gpu, 128, 96);
    let mut textures = BindlessTextureTable::new(&gpu, 1);
    let texture = textures.upload_rgba8(&gpu, 4, 1, &[RED, RED, GREEN, BLUE].concat(), true);
    let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    // Right-handed WGPU projection: 90° vertical FOV, 4:3 aspect, near 1, far 10.
    let projection = Mat4::from_cols(0.75 * Vec4::X, Vec4::Y, Vec4::new(0.0, 0.0, -10.0 / 9.0, -1.0), Vec4::new(0.0, 0.0, -10.0 / 9.0, 0.0));
    let transform = Mat4::from_translation(-Vec3::Z) * Mat4::from_rotation_y(FRAC_PI_3);
    let quad = OrderedQuad::sprite([-2.0, -0.6, 4.0, 1.2], [0.0, 0.0, 1.0, 1.0], [1.0; 4], texture, QuadFilter::Nearest, None);
    let clips = [OrientedClip::new([-2.0, -0.25, 4.0, 0.5], Mat4::IDENTITY)];
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let quads = [transform, mirror * transform].map(|world| {
        OrderedPrimitive::Projected(ProjectedQuad::new(quad, Mat4::IDENTITY, projection * world, &clips, None).unwrap())
    });
    let too_far = Mat4::from_translation(-13.0 * Vec3::Z);
    assert!(ProjectedQuad::new(quad, Mat4::IDENTITY, projection * too_far, &clips, None).is_none());
    let behind_eye = Mat4::from_translation(2.0 * Vec3::Z);
    assert!(ProjectedQuad::new(quad, Mat4::IDENTITY, projection * behind_eye, &clips, None).is_none());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let stats = renderer.render_primitives(&gpu, &mut encoder, &mut textures, OrderedPrimitivePass {
        target: &target.view, space: OrderedQuadSpace::Screen([128, 96]), primitives: &quads,
        glyph_atlas: None, clear: Some(wgpu::Color::BLACK),
    });
    renderer.render_primitives(&gpu, &mut encoder, &mut textures, OrderedPrimitivePass {
        target: &unmirrored.view, space: OrderedQuadSpace::Screen([128, 96]), primitives: &quads[..1],
        glyph_atlas: None, clear: Some(wgpu::Color::BLACK),
    });
    gpu.queue.submit(Some(encoder.finish()));
    let rgba = target.readback_rgba8(&gpu).unwrap();
    let at = |x, y| pixel(&rgba, 128, x, y);
    assert_eq!(stats, OrderedQuadStats { batches: 1, quads: 2 });
    assert_eq!(at(76, 48), GREEN, "UV is perspective-correct after the near cut");
    assert_eq!(at(79, 48), BLUE);
    assert_eq!(at(51, 48), GREEN, "reversed winding follows the same UVs");
    assert_eq!(at(48, 48), BLUE);
    assert_eq!(at(76, 39), BLACK, "oriented clip is applied before projection");
    let unmirrored = unmirrored.readback_rgba8(&gpu).unwrap();
    assert_eq!(pixel(&unmirrored, 128, 61, 48), BLACK, "the part past the near plane does not cover this pixel");
    eprintln!("{} {:?}: perspective UV, near/far planes, mirror/backface; {} batch / {} quads", gpu.caps.adapter_name, gpu.caps.backend, stats.batches, stats.quads);
}
