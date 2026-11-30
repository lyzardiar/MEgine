use me_asset::{CookedTexture, CookedTextureFormat, MipSlice};
use me_gpu::{wgpu, BindlessTextureTable, GlyphAtlas, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedQuad, OrderedQuadBuffer, OrderedQuadDraw, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats, OrderedQuadStreamPass, QuadBatchRenderer, QuadFilter, QuadInstance};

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

#[test]
fn cached_quads_keep_gpu_page_order_and_reuse_in_flight_uploads() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let live_buffers = || gpu.device.get_internal_counters().hal.buffers.read();
    for capacity in [1, 3] {
        let first = OffscreenCaptureTarget::new(&gpu, 32, 16);
        let second = OffscreenCaptureTarget::new(&gpu, 32, 16);
        let mixed = OffscreenCaptureTarget::new(&gpu, 32, 16);
        let mut textures = BindlessTextureTable::new(&gpu, capacity);
        let red = textures.upload_rgba8(&gpu, 1, 1, &[255, 0, 0, 255], true);
        let yellow_rgba = [255, 255, 0, 255];
        let yellow = textures.upload_rgba8(&gpu, 1, 1, &yellow_rgba, true);
        let blue = textures.upload_rgba8(&gpu, 1, 1, &[0, 0, 255, 255], true);
        let green = [0, 255, 0, 255];
        let black = [0, 0, 0, 255];
        let pages = [textures.binding_page(red), textures.binding_page(blue), textures.binding_page(red)];
        assert_ne!(pages[0], pages[1]);
        let renderer = OrderedQuadRenderer::new(&gpu, first.format, &textures);
        let sprite = |bounds, texture| OrderedQuad::sprite(bounds, [0.0, 0.0, 1.0, 1.0], [1.0; 4], texture, QuadFilter::Nearest, None);
        let quads = [sprite([0.0, 0.0, 12.0, 8.0], red), sprite([4.0, 0.0, 20.0, 8.0], blue), sprite([16.0, 0.0, 12.0, 8.0], red)];
        let before_upload = live_buffers();
        let block = OrderedQuadBuffer::upload(&gpu, &textures, &quads);
        // wgpu initializes each vertex/uniform buffer through one staging buffer.
        let buffers_per_upload = 2;
        assert_eq!(live_buffers() - before_upload, buffers_per_upload);
        let initial_uploads = (live_buffers() - before_upload) / buffers_per_upload;
        assert_eq!(block.len(), 3);
        let empty = OrderedQuadBuffer::upload(&gpu, &textures, &[]);
        assert!(empty.is_empty());
        assert_eq!(live_buffers() - before_upload, buffers_per_upload);
        assert!(!block.is_compatible(&BindlessTextureTable::new(&gpu, capacity)));

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let before_first = live_buffers();
        let first_stats = renderer.render_stream(&gpu, &mut encoder, &mut textures, OrderedQuadStreamPass {
            target: &first.view, space: OrderedQuadSpace::Screen([32, 16]), draws: &[OrderedQuadDraw::Cached(&block)],
            glyph_atlas: None, clear: Some(wgpu::Color::BLACK),
        });
        assert_eq!(live_buffers() - before_first, buffers_per_upload, "only the view uniform is new");

        // Refresh the binding after encoding the first view. That view keeps the old texture.
        assert!(textures.replace_cooked(&gpu, red, &CookedTexture {
            width: 1, height: 1, format: CookedTextureFormat::Rgba8Srgb,
            mips: vec![MipSlice { width: 1, height: 1, offset: 0, byte_len: 4 }], data: green.to_vec(),
        }));
        assert!(block.is_compatible(&textures));
        gpu.queue.submit(Some(encoder.finish()));

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let before_second = live_buffers();
        let second_stats = renderer.render_stream(&gpu, &mut encoder, &mut textures, OrderedQuadStreamPass {
            target: &second.view, space: OrderedQuadSpace::World(OrderedQuadSpace::Screen([64, 32]).view_proj()), draws: &[OrderedQuadDraw::Cached(&block)],
            glyph_atlas: None, clear: Some(wgpu::Color::BLACK),
        });
        let second_buffers = live_buffers() - before_second;
        assert_eq!(second_buffers, buffers_per_upload, "only the second view uniform is new");
        let second_block_uploads = second_buffers / buffers_per_upload - 1;
        assert_eq!(first_stats, OrderedQuadStats { batches: 3, quads: 3 });
        assert_eq!(second_stats, first_stats);

        let before_mixed = live_buffers();
        let (same_page_texture, same_page_color) = if textures.binding_page(yellow) == pages[0] { (yellow, yellow_rgba) } else { (red, green) };
        let under = [sprite([0.0, 0.0, 32.0, 16.0], red)];
        let preceding = [sprite([24.0, 0.0, 8.0, 16.0], same_page_texture)];
        let above = [sprite([18.0, 0.0, 4.0, 4.0], blue)];
        let mixed_stats = renderer.render_stream(&gpu, &mut encoder, &mut textures, OrderedQuadStreamPass {
            target: &mixed.view, space: OrderedQuadSpace::Screen([32, 16]),
            draws: &[OrderedQuadDraw::Stream(&under), OrderedQuadDraw::Cached(&empty), OrderedQuadDraw::Stream(&preceding),
                OrderedQuadDraw::Cached(&block), OrderedQuadDraw::Stream(&above)],
            glyph_atlas: None, clear: Some(wgpu::Color::BLACK),
        });
        assert_eq!(mixed_stats, OrderedQuadStats { batches: 5, quads: 6 });
        assert_eq!(live_buffers() - before_mixed, 3 * buffers_per_upload, "two streamed uploads and one uniform");

        let packed = OrderedQuadBuffer::gather(&gpu, &mut encoder, &textures, [(&block, 0..1), (&block, 0..3), (&block, 2..3)]);
        let packed_stats = renderer.render_stream(&gpu, &mut encoder, &mut textures, OrderedQuadStreamPass {
            target: &second.view, space: OrderedQuadSpace::World(OrderedQuadSpace::Screen([64, 32]).view_proj()), draws: &[OrderedQuadDraw::Cached(&packed)],
            glyph_atlas: None, clear: Some(wgpu::Color::BLACK),
        });
        assert_eq!(packed_stats, OrderedQuadStats { batches: 3, quads: 5 });

        // The encoded commands keep the geometry and binding groups alive after cache eviction.
        drop(packed);
        drop(block);
        drop(textures);
        gpu.queue.submit(Some(encoder.finish()));
        let rgba = first.readback_rgba8(&gpu).unwrap();
        assert_eq!([2, 8, 20, 30].map(|x| pixel(&rgba, x, 2)), [[255, 0, 0, 255], [0, 0, 255, 255], [255, 0, 0, 255], black]);
        let rgba = second.readback_rgba8(&gpu).unwrap();
        assert_eq!([1, 4, 10, 15].map(|x| pixel(&rgba, x, 1)), [green, [0, 0, 255, 255], green, black]);
        let rgba = mixed.readback_rgba8(&gpu).unwrap();
        assert_eq!([2, 8, 20, 30].map(|x| pixel(&rgba, x, 2)), [green, [0, 0, 255, 255], [0, 0, 255, 255], same_page_color]);
        assert_eq!(pixel(&rgba, 20, 5), green);
        println!("{} {:?}: GPU pages {pages:?}, cached draws={}, initial block uploads={initial_uploads}, second block uploads={second_block_uploads}, mixed draws={}, distinct textures merged={}, 13 pixel checks passed",
            gpu.caps.adapter_name, gpu.caps.backend, first_stats.batches, mixed_stats.batches, same_page_texture != red);
    }
}
