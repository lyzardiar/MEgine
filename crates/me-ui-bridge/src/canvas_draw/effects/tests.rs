use crate::{CanvasRuntime, CanvasSprite, CanvasViewport};
use me_base::{AssetGuid, ImageFillConfig, SpriteDrawMode};
use me_ecs::{Entity, ParentEntity, SiblingIndex, World};
use me_gpu::{BindlessTextureTable, CanvasEffectStats, GlyphAtlas, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget,
    OrderedPrimitive, OrderedPrimitivePass, OrderedQuadRenderer, OrderedQuadSpace, wgpu};
use me_scene::{CanvasGroup, CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, UiCanvas, UiImage, UiOutline, UiShadow, UiText};
use me_ui::TextEngine;
use std::sync::Arc;

const SIZE: [u32; 2] = [320, 180];
const CLEAR: [u8; 4] = [0; 4];
const WHITE: [u8; 4] = [255; 4];
const RED: [u8; 4] = [255, 0, 0, 255];
const CYAN: [u8; 4] = [0, 255, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

fn rect(x: f32, y: f32, width: f32, height: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0],
        size_delta: [width, height], anchored_position: [x, -y], ..Default::default() }
}

fn shadow() -> UiShadow {
    UiShadow { enabled: true, color: [1.0, 0.0, 0.0, 1.0], offset: [8.0; 2] }
}

fn outline() -> UiOutline {
    UiOutline { enabled: true, color: [0.0, 1.0, 1.0, 1.0], width: 2.0 }
}

fn pixel(bytes: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * SIZE[0] + x) * 4) as usize;
    bytes[i..i + 4].try_into().unwrap()
}

struct Probe {
    gpu: Arc<GpuDevice>,
    textures: BindlessTextureTable,
    glyphs: GlyphAtlas,
    text: TextEngine,
    target: OffscreenCaptureTarget,
    renderer: OrderedQuadRenderer,
    runtime: CanvasRuntime,
    world: World,
    root: Entity,
}

impl Probe {
    fn new() -> Self {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
        let textures = BindlessTextureTable::new(&gpu, 8);
        let glyphs = GlyphAtlas::new(&gpu, 256);
        let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
        let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
        let mut world = World::new();
        let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        Self { gpu, textures, glyphs, text: TextEngine::new(), target, renderer, runtime: CanvasRuntime::default(), world, root }
    }

    fn stream(&mut self, sprite: Option<CanvasSprite>) -> Vec<OrderedPrimitive> {
        self.runtime.layout_frame(&mut self.world, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0));
        let mut stream = Vec::new();
        self.runtime.append_primitives(&self.world, &self.gpu, &mut self.glyphs, &mut self.text,
            |_, path, _| (path == "half").then_some(sprite).flatten(), &mut stream);
        stream
    }

    fn render(&mut self, stream: &[OrderedPrimitive]) -> (Vec<u8>, CanvasEffectStats) {
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        let (_, stats) = self.renderer.render_canvas_primitives(&self.gpu, &mut encoder, &mut self.textures, OrderedPrimitivePass {
            target: &self.target.view, space: OrderedQuadSpace::Screen(SIZE), primitives: stream,
            glyph_atlas: Some(&self.glyphs), clear: Some(wgpu::Color::TRANSPARENT),
        }, None, None);
        self.gpu.queue.submit([encoder.finish()]);
        (self.target.readback_rgba8(&self.gpu).unwrap(), stats)
    }

    fn capture(&mut self, sprite: Option<CanvasSprite>) -> (Vec<u8>, CanvasEffectStats) {
        let stream = self.stream(sprite);
        self.render(&stream)
    }
}

#[test]
fn canvas_graphic_effects_local_coverage_and_order_offscreen() {
    let mut probe = Probe::new();
    let root = probe.root;
    let host = probe.world.spawn((ParentEntity(root), SiblingIndex(0), rect(40.0, 40.0, 40.0, 24.0),
        UiImage::default(), shadow(), outline())).id();
    let (frame, stats) = probe.capture(None);
    assert_eq!([pixel(&frame, 60, 55), pixel(&frame, 80, 60), pixel(&frame, 86, 69), pixel(&frame, 37, 50)], [WHITE, CYAN, RED, CLEAR]);
    assert_eq!((stats.coverage_hosts, stats.color_layers, stats.passes), (1, 2, 3));
    assert!(stats.coverage_samples <= me_gpu::MAX_CANVAS_EFFECT_SAMPLES);
    assert!(stats.temporary_bytes <= me_gpu::MAX_CANVAS_EFFECT_BYTES);
    assert!(probe.runtime.frame().hit_test_detail([86.0, 69.0]).is_none());

    let sibling = probe.world.spawn((ParentEntity(root), SiblingIndex(1), rect(85.0, 68.0, 4.0, 4.0),
        UiImage { color: [0.0, 1.0, 0.0, 1.0], ..Default::default() })).id();
    assert_eq!(pixel(&probe.capture(None).0, 86, 69), GREEN);
    probe.world.despawn(sibling);
    probe.world.get_mut::<UiOutline>(host).unwrap().enabled = false;
    assert_eq!(pixel(&probe.capture(None).0, 80, 60), RED);
    probe.world.get_mut::<UiShadow>(host).unwrap().enabled = false;
    let (off, stats) = probe.capture(None);
    assert_eq!(stats, CanvasEffectStats::default());
    assert_eq!(pixel(&off, 60, 55), WHITE);
    assert_eq!(pixel(&off, 80, 60), CLEAR);
    probe.world.entity_mut(host).insert((shadow(), outline()));
    let mut over = probe.stream(None);
    for primitive in &mut over {
        if let OrderedPrimitive::CanvasEffect(effect) = primitive { Arc::make_mut(effect).size = [4096, 4096]; }
    }
    let (bypassed, stats) = probe.render(&over);
    assert_eq!(bypassed, off);
    assert_eq!(stats, CanvasEffectStats { budget_bypassed_hosts: 1, ..Default::default() });
    let mut packed = probe.stream(None);
    let mut at_byte_limit = packed[0].clone();
    let OrderedPrimitive::CanvasEffect(effect) = &mut at_byte_limit else { panic!("effect precedes original") };
    // This meets the sample count but leaves no bytes for the filter instance.
    Arc::make_mut(effect).size = [2048; 2];
    packed.insert(0, at_byte_limit);
    let (admitted, stats) = probe.render(&packed);
    assert_eq!(admitted, frame);
    assert_eq!((stats.coverage_hosts, stats.budget_bypassed_hosts), (1, 1));

    let clip = probe.world.spawn((ParentEntity(root), rect(84.0, 40.0, 16.0, 40.0), RectMask2D::default())).id();
    probe.world.entity_mut(host).insert((ParentEntity(clip), rect(-44.0, 0.0, 40.0, 24.0)));
    let (frame, stats) = probe.capture(None);
    assert_eq!([pixel(&frame, 60, 55), pixel(&frame, 83, 60), pixel(&frame, 86, 69)], [CLEAR, CLEAR, RED]);
    assert_eq!((stats.coverage_hosts, stats.color_layers), (1, 1));
    probe.world.despawn(host);

    let texture = probe.textures.upload_rgba8(&probe.gpu, 2, 1, &[255, 255, 255, 128, 0, 0, 0, 255], true);
    let sprite = CanvasSprite { texture, texture_size: [2, 1], ..Default::default() };
    let group = probe.world.spawn((ParentEntity(root), rect(0.0, 0.0, SIZE[0] as f32, SIZE[1] as f32),
        CanvasGroup { alpha: 0.5, ..Default::default() })).id();
    let translucent = probe.world.spawn((ParentEntity(group), rect(140.0, 40.0, 4.0, 4.0),
        UiImage { sprite_path: "half".into(), color: [1.0, 1.0, 1.0, 0.5], ..Default::default() },
        UiShadow { color: [1.0, 0.0, 0.0, 0.5], offset: [8.0, 0.0], ..shadow() })).id();
    let (frame, stats) = probe.capture(Some(sprite));
    let alpha = pixel(&frame, 151, 41)[3];
    assert!(alpha.abs_diff(16) <= 1, "isolated Shadow alpha={alpha}/255, original={:?}, center shadow={:?}, {:?}, node={:?}",
        pixel(&frame, 142, 41), pixel(&frame, 149, 41), stats,
        probe.runtime.frame().node(translucent).map(|node| (node.target_rect, node.effective_group.effective_alpha)));
    assert_eq!((stats.coverage_hosts, stats.color_layers, stats.passes), (1, 1, 1));
    probe.world.get_mut::<CanvasGroup>(group).unwrap().alpha = 0.0;
    assert_eq!(probe.capture(Some(sprite)).1, CanvasEffectStats::default());
    probe.world.despawn(translucent);

    let fraction = probe.world.spawn((ParentEntity(root), rect(40.0, 40.0, 4.0, 4.0), UiImage::default(),
        UiShadow { offset: [8.5, 0.0], ..shadow() }, UiOutline { width: 1.5, ..outline() })).id();
    let (frame, _) = probe.capture(None);
    assert!(pixel(&frame, 48, 41)[3].abs_diff(128) <= 1);
    assert!(pixel(&frame, 38, 41)[3].abs_diff(128) <= 1);
    probe.world.despawn(fraction);
    let rotated = probe.world.spawn((ParentEntity(root), RectTransform { rotation_degrees: 90.0, ..rect(100.0, 80.0, 10.0, 6.0) },
        UiImage::default(), UiShadow { offset: [8.0, 0.0], ..shadow() })).id();
    let (frame, stats) = probe.capture(None);
    let [x, y] = probe.runtime.frame().project_local(rotated, [14.5, -2.5]).unwrap();
    assert_eq!(pixel(&frame, x.floor() as u32, y.floor() as u32), RED);
    assert_eq!((stats.coverage_hosts, stats.color_layers), (1, 1));
    probe.world.despawn(rotated);

    let missing = probe.world.spawn((ParentEntity(root), rect(40.0, 40.0, 40.0, 24.0),
        UiImage { sprite_guid: Some(AssetGuid::from_hash(b"missing graphic effect probe")), ..Default::default() }, shadow())).id();
    let filled = probe.world.spawn((ParentEntity(root), rect(120.0, 40.0, 40.0, 24.0),
        UiImage { draw_mode: SpriteDrawMode::Filled, fill: ImageFillConfig { amount: 0.0, ..ImageFillConfig::DEFAULT }, ..Default::default() }, shadow())).id();
    let text = probe.world.spawn((ParentEntity(root), rect(200.0, 40.0, 56.0, 44.0), UiText { text: "   ".into(), ..Default::default() }, outline())).id();
    let (frame, stats) = probe.capture(None);
    assert_ne!(pixel(&frame, 44, 44), CLEAR);
    assert_eq!([pixel(&frame, 86, 69), pixel(&frame, 122, 42)], [CLEAR; 2]);
    assert_eq!(stats, CanvasEffectStats { empty_hosts: 3, ..Default::default() });
    probe.world.despawn(missing);
    probe.world.despawn(filled);
    probe.world.get_mut::<UiText>(text).unwrap().text = "O".into();
    let (_, stats) = probe.capture(None);
    assert_eq!((stats.coverage_hosts, stats.color_layers, stats.passes), (1, 1, 3));
    eprintln!("Canvas effects offscreen {:?} on {}, isolated Shadow alpha={alpha}/255", probe.gpu.caps.backend, probe.gpu.caps.adapter_name);
}
