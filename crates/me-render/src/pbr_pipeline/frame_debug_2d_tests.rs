use super::tests::sample_attachment;
use super::*;
use crate::{CameraClearFlags, CanvasDraw, ExtractedCamera, ExtractedScene, ExtractedSprite, FrameTarget, PixelPerfectCamera2D, SceneRenderer, SpriteTexture};
use me_base::{AssetGuid, Mat4, SpriteDrawMode, Vec3};
use me_gpu::{BindlessTextureTable, GlyphAtlas, GpuDeviceConfig, OffscreenCaptureTarget, OrderedPrimitive, OrderedQuad, OrderedQuadSpace, ProjectedQuad, QuadFilter};

const SIZE: [u32; 2] = [96, 64];
const REF_SIZE: [u32; 2] = [48, 32];
const BLACK: [u8; 4] = [0, 0, 0, 255];

struct PassRecord {
    label: String,
    color: Option<([u32; 2], wgpu::Operations<wgpu::Color>)>,
    depth: Option<wgpu::Operations<f32>>,
}

#[derive(Default)]
struct Trace<'a> {
    limit: Option<usize>,
    submits: Vec<&'static str>,
    passes: Vec<PassRecord>,
    submit_ends: usize,
    pass_ends: usize,
    events: Vec<DebugEvent>,
    batches: Vec<DebugQuadBatch>,
    preview: Option<&'a OffscreenCaptureTarget>,
    timestamps: Option<&'a TimestampProbe>,
}

impl FrameDebug3d for Trace<'_> {
    fn stopped(&self) -> bool { self.limit.is_some_and(|limit| self.events.len() > limit) }
    fn graph_compiled(&mut self, _: usize) {}
    fn begin_submit(&mut self, label: &'static str) { self.submits.push(label); }

    fn begin_pass(&mut self, pass: &DebugPass<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        assert!(!self.stopped());
        assert_eq!(self.pass_ends, self.passes.len());
        let slot = self.passes.len() as u32 * 2;
        self.passes.push(PassRecord { label: pass.label.into(),
            color: pass.color.as_ref().map(|color| (color.size(), color.ops)), depth: pass.depth.as_ref().map(|depth| depth.ops) });
        self.timestamps.map(|probe| wgpu::RenderPassTimestampWrites {
            query_set: &probe.queries, beginning_of_pass_write_index: Some(slot), end_of_pass_write_index: Some(slot + 1),
        })
    }

    fn event(&mut self, event: DebugEvent) {
        assert!(!self.stopped());
        assert!(event.cpu_encode_us.is_finite());
        self.events.push(event);
    }

    fn quad_event(&mut self, event: DebugEvent, batch: DebugQuadBatch) {
        assert!(matches!(event.kind, DebugEventKind::Draw { vertices, instances } if vertices == batch.vertices && instances == batch.instances));
        let pipeline = event.pipeline.unwrap();
        assert_eq!(pipeline.label, batch.pipeline_label);
        assert_eq!(pipeline.blend, Some(wgpu::BlendState::ALPHA_BLENDING));
        self.batches.push(batch);
        self.event(event);
    }

    fn end_pass(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, pass: &DebugPass<'_>) {
        self.pass_ends += 1;
        assert_eq!(pass.label, self.passes.last().unwrap().label);
        if let Some(preview) = self.preview.filter(|_| self.stopped()) {
            let color = pass.color.as_ref().unwrap();
            assert!(color.can_sample());
            sample_attachment(gpu, encoder, color.view, &preview.view, false);
        }
    }

    fn end_submit(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.submit_ends += 1;
        assert_eq!(self.pass_ends, self.passes.len());
        if let Some(probe) = self.timestamps {
            let queries = self.passes.len() as u32 * 2;
            encoder.resolve_query_set(&probe.queries, 0..queries, &probe.resolve, 0);
        }
    }
}

struct TimestampProbe {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
}

impl TimestampProbe {
    fn new(gpu: &GpuDevice) -> Option<Self> {
        if !gpu.caps.supports_timestamp_query { return None; }
        let queries = gpu.device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 8 });
        let buffer = |usage| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 64, usage, mapped_at_creation: false });
        Some(Self { queries, resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            readback: buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST) })
    }

    fn assert_pass_writes(&self, gpu: &GpuDevice) {
        // Isolate the descriptor writes from same-encoder query readback.
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.resolve, 0, &self.readback, 0, Some(64));
        gpu.queue.submit(Some(enc.finish()));
        let slice = self.readback.slice(..);
        let (send, receive) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| send.send(result).unwrap());
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        receive.recv().unwrap().unwrap();
        let mapped = slice.get_mapped_range().unwrap();
        for (pass, pair) in mapped.chunks_exact(16).enumerate() {
            let start = u64::from_ne_bytes(pair[0..8].try_into().unwrap());
            let end = u64::from_ne_bytes(pair[8..16].try_into().unwrap());
            assert!(start != 0 || end != 0, "no timestamp data for pass {pass} on {} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
        }
    }
}

fn frame_target<'a>(target: &'a OffscreenCaptureTarget, depth: Option<&'a wgpu::TextureView>) -> FrameTarget<'a> {
    FrameTarget { color: &target.view, depth, size: SIZE, format: target.format }
}

#[test]
fn frame_debug_3d_composed_2d_batches_and_replays_real_gpu_work() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let preview = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let depth = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None, size: output.texture.size(), mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
    }).create_view(&Default::default());
    let mut world = me_ecs::World::new();
    let camera = world.spawn_empty().id();
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.draws.clear();
    scene.active_camera = Some(camera);
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::Z, Vec3::NEG_Z, Vec3::Y, 1.0, 1.5);
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.clear_color = [0.0, 0.0, 0.0, 1.0];

    let mut atlas = GlyphAtlas::new(&gpu, 512);
    let glyph = atlas.allocate_and_upload(&gpu, 1, 1, &[255; 4]).unwrap();
    let glyph = OrderedQuad::glyph([15.0, 2.0, 8.0, 8.0], [glyph.uv_min[0], glyph.uv_min[1], glyph.uv_max[0], glyph.uv_max[1]], [1.0; 4], Some([17.0, 2.0, 6.0, 8.0]));
    let project = |quad| OrderedPrimitive::Projected(ProjectedQuad::new(quad, Mat4::IDENTITY, OrderedQuadSpace::Screen(SIZE).view_proj(), &[], None).unwrap());
    let solid = |bounds, color| OrderedQuad::solid(bounds, color, 1.0, None);
    let sprite = |slot| OrderedQuad::sprite([30.0, 3.0, 13.0, 10.0], [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, 0.6], slot, QuadFilter::Nearest, Some([31.0, 4.0, 10.0, 9.0]));
    let can_bind_three = gpu.caps.supports_bindless_textures && gpu.caps.supports_non_uniform_indexing && gpu.caps.max_binding_array_elements >= 4;
    for bindless in [false, true].into_iter().filter(|mode| !mode || can_bind_three) {
        let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
        let mut textures = BindlessTextureTable::new(&gpu, if bindless { 3 } else { 1 });
        let slots = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]].map(|rgba| textures.upload_rgba8(&gpu, 1, 1, &rgba, true));
        renderer.frame_2d.textures = Some(textures);
        for (index, texture) in slots.into_iter().enumerate() {
            let guid = AssetGuid([(index + 1) as u8; 16]);
            renderer.frame_2d.sprites.insert((guid, 0), SpriteTexture { texture, pixels_per_unit: 1.0, ..Default::default() });
        }
        scene.sprites = [4, 1, 1, 2, 3, 1].into_iter().enumerate().map(|(index, id)| ExtractedSprite {
            entity: camera, sort_key: (0, 0, 0, index as u32), sprite_guid: Some(AssetGuid([id; 16])), sprite_path: String::new(), sprite_slice_id: 0,
            draw_mode: SpriteDrawMode::Simple, size: None, missing_texture: false,
            model: Mat4::from_translation(Vec3::new((index as f32 - 2.0) * 0.3, 0.0, 0.0)), color: [1.0; 4], flip_x: false, flip_y: false,
        }).collect();
        let [a, b, c] = slots;
        let primitives = [
            project(solid([2.0, 2.0, 10.0, 10.0], [1.0, 0.0, 0.0, 0.5])),
            project(glyph),
            OrderedPrimitive::Quad(solid([50.0, 3.0, 9.0, 7.0], [1.0; 4])),
            OrderedPrimitive::Quad(sprite(a)), OrderedPrimitive::Quad(glyph), OrderedPrimitive::Quad(sprite(b)),
            OrderedPrimitive::Quad(OrderedQuad::missing_sprite([50.0, 3.0, 9.0, 7.0], None)),
            OrderedPrimitive::Quad(sprite(c)), OrderedPrimitive::Quad(sprite(a)),
            project(solid([0.0, 0.0, 12.0, 12.0], [0.0, 0.0, 1.0, 1.0])),
        ];
        let canvas = || CanvasDraw { primitives: &primitives, glyph_atlas: Some(&atlas) };
        let world_runs = if bindless { vec![(0, (0, 4)), (1, (4, 5)), (0, (5, 6))] }
            else { vec![(1, (0, 3)), (2, (3, 4)), (3, (4, 5)), (1, (5, 6))] };
        let canvas_runs = if bindless { vec![(0, (0, 5)), (1, (5, 6)), (0, (6, 7))] }
            else { vec![(1, (0, 3)), (2, (3, 5)), (3, (5, 6)), (1, (6, 7))] };
        for pixel_camera in [false, true] {
            scene.camera.pixel_perfect_2d = pixel_camera.then_some(PixelPerfectCamera2D { reference_resolution: REF_SIZE, assets_pixels_per_unit: 16 });
            let target = || frame_target(&output, Some(&depth));
            let expected_stats = renderer.render_frame_with_draws(&scene, target(), canvas());
            let live = output.readback_rgba8(&gpu).unwrap();
            let timestamps = pixel_camera.then(|| TimestampProbe::new(&gpu)).flatten();
            let mut full = Trace { timestamps: timestamps.as_ref(), ..Default::default() };
            assert_eq!(renderer.render_frame_with_draws_debug(&scene, target(), canvas(), Some(&mut full)), expected_stats);
            assert!(output.readback_rgba8(&gpu).unwrap() == live);
            if let Some(timestamps) = &timestamps { timestamps.assert_pass_writes(&gpu); }
            assert_eq!(full.submits, ["me-render-2d-frame"]);
            assert_eq!(full.submit_ends, 1);
            let clear_label = if pixel_camera { "clear_pixel_perfect_ref" } else { "clear_2d_target" };
            let mut pass_labels = vec![clear_label, "world_sprites_2d"];
            if pixel_camera { pass_labels.push("pixel_perfect_upscale"); }
            pass_labels.push("canvas_overlay_2d");
            assert_eq!(full.passes.iter().map(|pass| pass.label.as_str()).collect::<Vec<_>>(), pass_labels);
            assert_eq!(full.passes[0].depth.map(|ops| (ops.load, ops.store)),
                (!pixel_camera).then_some((wgpu::LoadOp::Clear(1.0), wgpu::StoreOp::Store)));
            for (i, pass) in full.passes.iter().enumerate() {
                let (size, ops) = pass.color.unwrap();
                assert_eq!(size, if pixel_camera && i < 2 { REF_SIZE } else { SIZE });
                assert_eq!(ops.load, if i == 0 || pass.label == "pixel_perfect_upscale" { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load });
                assert_eq!(ops.store, wgpu::StoreOp::Store);
            }
            assert!(matches!(full.events[0].kind, DebugEventKind::ClearPass));
            let (world_batches, canvas_batches) = full.batches.split_at(world_runs.len());
            let ranges = |batches: &[DebugQuadBatch]| batches.iter().map(|batch| (batch.texture_page, batch.instances)).collect::<Vec<_>>();
            assert_eq!(ranges(world_batches), world_runs);
            assert!(world_batches.iter().all(|batch| matches!(batch.space, OrderedQuadSpace::World(_)) && batch.vertices == (0, 4)));
            assert_eq!((world_batches[0].sprite_quads, world_batches[0].missing_quads), (if bindless { 3 } else { 2 }, 1));
            assert_eq!(ranges(&canvas_batches[1..canvas_batches.len() - 1]), canvas_runs);
            assert!(canvas_batches.iter().all(|batch| matches!(batch.space, OrderedQuadSpace::Screen(SIZE))));
            assert_eq!(canvas_batches[0].vertices, (0, 3));
            assert_eq!(canvas_batches[0].instance_count(), 4);
            assert_eq!((canvas_batches[0].solid_quads, canvas_batches[0].glyph_quads), (1, 1));
            let canvas_start = 1 + world_runs.len() + usize::from(pixel_camera);
            if pixel_camera {
                assert_eq!(full.events[canvas_start - 1].stage, "pixel_perfect_blit");
                assert!(matches!(full.events[canvas_start - 1].kind, DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) }));
            }
            let final_step = full.events.len() - 1;
            let mut steps = vec![(0, clear_label), (1, "world_sprites_2d"), (canvas_start, "canvas_overlay_2d"), (canvas_start + 1, "canvas_overlay_2d"), (final_step, "canvas_overlay_2d")];
            if pixel_camera { steps.push((canvas_start - 1, "pixel_perfect_upscale")); }
            for (step, label) in steps {
                let mut replay = Trace { limit: Some(step), preview: Some(&preview), ..Default::default() };
                let stats = renderer.render_frame_with_draws_debug(&scene, target(), canvas(), Some(&mut replay));
                assert_eq!(replay.events.len(), step + 1);
                assert_eq!(replay.passes.last().unwrap().label, label);
                assert_eq!(replay.submit_ends, 1);
                let pixels = preview.readback_rgba8(&gpu).unwrap();
                match step {
                    0 => {
                        assert_eq!(stats, Default::default());
                        assert!(pixels.chunks_exact(4).all(|p| p == BLACK));
                    }
                    1 => {
                        assert_eq!(stats.world.batches, 1);
                        assert_eq!(stats.world.quads, (world_runs[0].1).1 as usize);
                        assert_eq!(stats.overlay, Default::default());
                        assert!(pixels.chunks_exact(4).any(|p| p != BLACK));
                        assert!(pixels[..4] == BLACK && pixels != live);
                    }
                    step if step < canvas_start => {
                        assert_eq!(stats.world, expected_stats.world);
                        assert_eq!(stats.overlay, Default::default());
                        assert!(pixels[..4] == BLACK && pixels != live);
                    }
                    step if step == final_step => assert!(pixels == live),
                    _ => {
                        assert_eq!(stats.overlay.batches, step - canvas_start + 1);
                        assert!(pixels[..4] == BLACK && pixels != live);
                    }
                }
            }
            eprintln!("2D replay: bindless={bindless} pixel_camera={pixel_camera} passes={} events={} timestamp_writes={} final_max_channel_delta=0",
                full.passes.len(), full.events.len(), timestamps.is_some());
        }
    }
}

#[test]
fn frame_debug_3d_mixed_submit_uses_continuous_cursor() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.sprites.push(ExtractedSprite { entity: scene.draws[0].entity, sort_key: (0, 0, 0, 0), sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0,
        draw_mode: SpriteDrawMode::Simple, size: None, missing_texture: false, model: Mat4::IDENTITY, color: [0.0, 1.0, 0.0, 0.5], flip_x: false, flip_y: false });
    let primitives = [OrderedPrimitive::Quad(OrderedQuad::solid([2.0, 2.0, 12.0, 12.0], [1.0; 4], 0.0, None))];
    let target = || frame_target(&output, None);
    let canvas = || CanvasDraw { primitives: &primitives, glyph_atlas: None };
    renderer.render_frame_with_draws(&scene, target(), canvas());
    let live = output.readback_rgba8(&gpu).unwrap();
    let mut full = Trace::default();
    renderer.render_frame_with_draws_debug(&scene, target(), canvas(), Some(&mut full));
    assert_eq!(full.submits, ["me-render-frame-encoder", "me-render-2d-frame"]);
    assert_eq!(full.submit_ends, 2);
    assert!(output.readback_rgba8(&gpu).unwrap() == live);
    let world_step = full.events.len() - 2;
    assert_eq!(full.events[world_step - 1].source_label, "resolve_cas_fxaa_pass");
    assert_eq!(full.events[world_step].stage, "world_sprite_batch");
    assert_eq!(full.events[world_step + 1].stage, "canvas_quad_batch");
    for (step, submits, last_pass) in [(world_step - 1, 1, "resolve_cas_fxaa_pass"), (world_step, 2, "world_sprites_2d")] {
        let mut replay = Trace { limit: Some(step), ..Default::default() };
        renderer.render_frame_with_draws_debug(&scene, target(), canvas(), Some(&mut replay));
        assert_eq!(replay.events.len(), step + 1);
        assert_eq!(replay.submits.len(), submits);
        assert_eq!(replay.submit_ends, submits);
        assert_eq!(replay.passes.last().unwrap().label, last_pass);
        assert!(output.readback_rgba8(&gpu).unwrap() != live);
    }
    eprintln!("Mixed replay: submits={} passes={} events={} final_max_channel_delta=0", full.submits.len(), full.passes.len(), full.events.len());
}
