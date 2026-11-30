use me_gpu::{wgpu, BindlessTextureTable, GlyphAtlas, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedQuad, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats, QuadBatchRenderer, QuadFilter, QuadInstance};

fn pixel(rgba: &[u8], x: usize, y: usize) -> [u8; 4] {
    rgba[(y * 32 + x) * 4..][..4].try_into().unwrap()
}

#[test]
fn ordered_stream_sampling_clipping_and_submit_lifetime() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    // One slot exercises single-texture runs even on a bindless adapter. Two slots force page changes.
    for capacity in [1, 2] {
        let first = OffscreenCaptureTarget::new(&gpu, 32, 16);
        let second = OffscreenCaptureTarget::new(&gpu, 32, 16);
        let mut textures = BindlessTextureTable::new(&gpu, capacity);
        let red = textures.upload_rgba8(&gpu, 1, 1, &[255, 0, 0, 255], true);
        let strip = textures.upload_rgba8(&gpu, 2, 1, &[0, 0, 0, 255, 255, 255, 255, 255], true);
        let mut atlas = GlyphAtlas::new(&gpu, 512);
        let glyph = atlas.allocate_and_upload(&gpu, 3, 3, &[255; 36]).unwrap();
        let glyph_uv = [glyph.uv_min[0], glyph.uv_min[1], glyph.uv_max[0], glyph.uv_max[1]];
        let renderer = OrderedQuadRenderer::new(&gpu, first.format, &textures);
        let quads = [
            OrderedQuad::sprite([0.0, 0.0, 16.0, 16.0], [0.0, 0.0, 1.0, 1.0], [1.0; 4], red, QuadFilter::Nearest, None),
            OrderedQuad::glyph([2.0, 2.0, 12.0, 12.0], glyph_uv, [0.0, 1.0, 0.0, 1.0], None),
            OrderedQuad::solid([4.0, 4.0, 8.0, 8.0], [0.0, 0.0, 1.0, 1.0], 2.0, Some([8.0, 4.0, 4.0, 8.0])),
            OrderedQuad::sprite([16.0, 0.0, 16.0, 8.0], [0.0, 0.0, 1.0, 1.0], [1.0; 4], strip, QuadFilter::Nearest, None),
            OrderedQuad::sprite([16.0, 8.0, 16.0, 8.0], [0.0, 0.0, 1.0, 1.0], [1.0; 4], strip, QuadFilter::Linear, None),
            OrderedQuad::sprite([28.0, 12.0, 4.0, 4.0], [0.0, 0.0, 1.0, 1.0], [1.0; 4], red, QuadFilter::Nearest, None),
            OrderedQuad::sprite([8.0, 0.0, 8.0, 2.0], [0.0, 0.0, 0.5, 1.0], [1.0; 4], strip, QuadFilter::Linear, None)
                .with_uv_clamp([0.25, 0.5, 0.25, 0.5]),
        ];
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let first_stats = renderer.render(&gpu, &mut encoder, &mut textures, OrderedQuadPass {
            target: &first.view, space: OrderedQuadSpace::Screen([32, 16]), quads: &quads,
            glyph_atlas: Some(&atlas), clear: Some(wgpu::Color::BLACK),
        });
        let second_stats = renderer.render(&gpu, &mut encoder, &mut textures, OrderedQuadPass {
            target: &second.view, space: OrderedQuadSpace::Screen([16, 8]),
            quads: &[OrderedQuad::solid([0.0, 0.0, 8.0, 8.0], [1.0, 1.0, 0.0, 1.0], 0.0, None)],
            glyph_atlas: None, clear: Some(wgpu::Color::BLACK),
        });
        let empty_stats = renderer.render(&gpu, &mut encoder, &mut textures, OrderedQuadPass {
            target: &second.view, space: OrderedQuadSpace::Screen([16, 8]), quads: &[], glyph_atlas: None, clear: None,
        });
        // The final UV-clamped strip starts a fourth run after the red sprite.
        assert_eq!(first_stats, OrderedQuadStats { batches: 4, quads: 7 });
        assert_eq!(second_stats, OrderedQuadStats { batches: 1, quads: 1 });
        assert_eq!(empty_stats, OrderedQuadStats::default());
        gpu.queue.submit(Some(encoder.finish()));
        let rgba = first.readback_rgba8(&gpu).unwrap();
        assert_eq!(pixel(&rgba, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 15, 1), [0, 0, 0, 255], "linear sampling stays inside the atlas sub-rectangle");
        assert_eq!(pixel(&rgba, 6, 8), [0, 255, 0, 255]);
        assert_eq!(pixel(&rgba, 9, 8), [0, 0, 255, 255]);
        assert_eq!(pixel(&rgba, 23, 2), [0, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 24, 2), [255; 4]);
        assert!((155..200).contains(&pixel(&rgba, 23, 10)[0]));
        assert_eq!(pixel(&rgba, 31, 15), [255, 0, 0, 255]);
        let rgba = second.readback_rgba8(&gpu).unwrap();
        assert_eq!(pixel(&rgba, 15, 12), [255, 255, 0, 255]);
        assert_eq!(pixel(&rgba, 16, 12), [0, 0, 0, 255]);
    }
}

#[test]
fn legacy_quad_keeps_each_encode_data() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let target = OffscreenCaptureTarget::new(&gpu, 32, 16);
    let renderer = QuadBatchRenderer::new(&gpu, target.format, 1);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let mut quad = QuadInstance { pos: [0.0; 2], anchor: [0.0; 2], scale: [16.0, 16.0], radians: 0.0,
        color_plus: 1.0, color: [255, 0, 0, 255], uv_rect: [0; 4], tex_index: 0, flags: 0 };
    renderer.render(&gpu, &mut encoder, &target.view, [32, 16], &[quad], Some(wgpu::Color::BLACK));
    quad.pos[0] = 16.0;
    quad.color = [0, 0, 255, 255];
    renderer.render(&gpu, &mut encoder, &target.view, [32, 16], &[quad], None);
    gpu.queue.submit(Some(encoder.finish()));
    let rgba = target.readback_rgba8(&gpu).unwrap();
    assert_eq!(pixel(&rgba, 5, 5), [255, 0, 0, 255]);
    assert_eq!(pixel(&rgba, 20, 5), [0, 0, 255, 255]);
}
