use super::*;
use crate::frame_debugger::{AttachmentLoad, EventSourceSummary, InspectAttachmentKind};
use crate::particle_2d_frame::ParticleDrawFrame2D;
use crate::sprite_assets::{LoadedSprite, SpriteSampling};
use crate::tile_assets::{ReadyTile, TileGpuBinding};
use crate::{Camera3D, CameraClearFlags, CameraProjection, CanvasDraw, ExtractedScene, Frame2dStats, FrameDebugCaptureInput,
    FrameDebugPreviewOptions, FrameDebugTarget, FrameTarget, Light2D, Light2DKind, LightMode2D, Lighting2DPreview, RenderPlugin,
    SceneRenderer, ShadowCaster2D, ShadowShape2D, SortingLayerMask2D, SpriteRenderer, World2dDrawKind, World2dOrder};
use me_app::{App, CorePlugin};
use me_asset::{CookedTexture, CookedTextureFormat, MipSlice, SpriteKey};
use me_base::{AssetGuid, Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
use me_ecs::tilemap::{CellCoord, Grid2D, TileRef, Tilemap};
use me_gpu::{GpuDevice, GpuDeviceConfig, LIGHTMAP_2D_PASS, LightMap2DEventKind, OffscreenCaptureTarget, OrderedPrimitive, OrderedQuadSource, QuadBlend};
use std::sync::Arc;

const SIZE: [u32; 2] = [64, 64];
const PROBE: [usize; 2] = [29, 29];
const CAMERA_HALF_HEIGHT: f32 = 2.0;
const SLOPE: [u8; 4] = [51, 189, 209, 255];
const GLOBAL: f32 = 0.12;
const POINT: f32 = 0.65;
const HEIGHT: f32 = 0.4;
const LIGHT: [f32; 2] = [1.2, -0.2];

fn texture(renderer: &mut SceneRenderer, size: [u32; 2], rect: [u32; 4], fill: [u8; 4], border: [u8; 4], srgb: bool, filter: QuadFilter) -> SpriteTexture {
    let [width, height] = size;
    let [left, top, w, h] = rect;
    let mut data = Vec::new();
    for y in 0..height {
        for x in 0..width {
            data.extend(if (left..left + w).contains(&x) && (top..top + h).contains(&y) { fill } else { border });
        }
    }
    let slot = renderer.upload_sprite_page(None, &CookedTexture { width, height,
        format: if srgb { CookedTextureFormat::Rgba8Srgb } else { CookedTextureFormat::Rgba8Unorm },
        mips: vec![MipSlice { width, height, offset: 0, byte_len: data.len() as u32 }], data }).unwrap().texture;
    SpriteTexture { texture: slot, texture_size: size, rect_px: rect, pixels_per_unit: 2.0, filter, ..Default::default() }
}

fn pixel(rgba: &[u8], [x, y]: [usize; 2]) -> [u8; 4] {
    rgba[(y * SIZE[0] as usize + x) * 4..][..4].try_into().unwrap()
}

fn radiance(world_normal: Vec3, height: f32) -> f32 {
    let [x, y] = PROBE.map(|v| ((v as f32 + 0.5) / SIZE[1] as f32 * 2.0 - 1.0) * CAMERA_HALF_HEIGHT);
    let direction = Vec3::new(LIGHT[0] - x, LIGHT[1] + y, height).normalize();
    GLOBAL + POINT * world_normal.normalize().dot(direction).max(0.0)
}

#[track_caller]
fn assert_rgb(actual: [u8; 4], expected_linear: [f32; 3]) {
    let expected = expected_linear.map(|v| ((1.055 * v.powf(1.0 / 2.4) - 0.055).max(0.0) * 255.0).round() as u8);
    assert!(actual[..3].iter().zip(expected).all(|(&a, e)| a.abs_diff(e) <= 2) && actual[3] == 255, "pixel {actual:?} expected {expected:?}");
}

#[test]
fn directional_normals_follow_the_shared_world_frame() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    renderer.frame_2d.textures = Some(BindlessTextureTable::new(&gpu, 1));
    let albedo = texture(&mut renderer, [4, 5], [1, 2, 2, 2], [255; 4], [255, 0, 255, 255], true, QuadFilter::Linear);
    let normal = texture(&mut renderer, [6, 4], [3, 1, 2, 2], SLOPE, [128, 128, 255, 255], false, QuadFilter::Nearest);
    let invalid = texture(&mut renderer, [6, 4], [3, 1, 2, 2], SLOPE, [128, 128, 255, 255], true, QuadFilter::Nearest);
    let key = SpriteKey { guid: AssetGuid::from_hash(b"world normal atlas"), slice_id: 7 };
    renderer.bind_sprite_asset(LoadedSprite { key, texture: albedo });
    renderer.bind_sprite_normal(key, Some(normal));

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, orthographic_size: CAMERA_HALF_HEIGHT,
        clear_flags: CameraClearFlags::SolidColor, clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default() }, LocalTransform::from_translation(Vec3::Z * 10.0), WorldTransform::IDENTITY));
    app.world.spawn((Light2D { kind: Light2DKind::Global, intensity: GLOBAL, ..Default::default() }, LocalTransform::IDENTITY, WorldTransform::IDENTITY));
    let torch = app.world.spawn((Light2D { intensity: POINT, height: HEIGHT, inner_radius: 3.0, outer_radius: 4.0,
        target_sorting_layers: SortingLayerMask2D::Layers(vec!["Default".into()]), ..Default::default() },
        LocalTransform::from_translation(Vec3::new(LIGHT[0], LIGHT[1], 0.0)), WorldTransform::IDENTITY)).id();
    app.world.spawn((SpriteRenderer { sorting_layer: "Background".into(), ..Default::default() }, LocalTransform::from_translation(Vec3::X * -1.5), WorldTransform::IDENTITY));
    let parent = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let authored = SpriteRenderer { sprite_guid: Some(key.guid), sprite_slice_id: key.slice_id, order_in_layer: -10, ..Default::default() };
    let sprite = app.world.spawn((authored.clone(), LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(parent))).id();

    let hud = [OrderedPrimitive::Quad(OrderedQuad::solid([0.0, 0.0, 5.0, 5.0], [0.0, 1.0, 0.0, 1.0], 0.0, None))];
    let canvas = || CanvasDraw { primitives: &hud, glyph_atlas: None };
    let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene, preview| -> ([u8; 4], Frame2dStats) {
        let stats = renderer.render_frame_with_world_draws_lighting(scene, FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format },
            canvas(), &[], preview);
        let rgba = output.readback_rgba8(&gpu).unwrap();
        assert_eq!(pixel(&rgba, [2, 2]), [0, 255, 0, 255], "Canvas Overlay must bypass the lightmap");
        (pixel(&rgba, PROBE), stats)
    };
    let ts = Vec3::from_array([SLOPE[0], SLOPE[1], SLOPE[2]].map(|b| 2.0 * f32::from(b) / 255.0 - 1.0));
    let enabled = Lighting2DPreview::Enabled;
    let rot = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    for (flip, rotation, scale) in [
        ([false, false], Quat::IDENTITY, Vec3::ONE), ([true, false], Quat::IDENTITY, Vec3::ONE),
        ([false, true], Quat::IDENTITY, Vec3::ONE), ([true, true], Quat::IDENTITY, Vec3::ONE),
        ([true, false], Quat::IDENTITY, Vec3::new(-1.0, 1.0, 1.0)), ([false, false], rot, Vec3::ONE), ([true, false], rot, Vec3::ONE),
    ] {
        let [flip_x, flip_y] = flip;
        app.world.entity_mut(sprite).insert(SpriteRenderer { flip_x, flip_y, ..authored.clone() });
        app.world.entity_mut(parent).insert(LocalTransform::from_trs(Vec3::ZERO, rotation, scale));
        app.tick(0.0);
        let expected = rotation * (ts * scale * Vec3::new(if flip_x { -1.0 } else { 1.0 }, if flip_y { -1.0 } else { 1.0 }, 1.0));
        let (pixel, stats) = render(&mut renderer, app.world.resource::<ExtractedScene>(), enabled);
        assert_rgb(pixel, [radiance(expected, HEIGHT); 3]);
        assert_eq!((stats.lighting.lightmap_slices, stats.lighting.lightmap_stride), (2, 4));
    }
    app.world.entity_mut(parent).insert(LocalTransform::IDENTITY);
    app.world.entity_mut(sprite).insert(authored.clone());
    app.tick(0.0);

    let scene = app.world.resource::<ExtractedScene>();
    let (scene_color, stats) = render(&mut renderer, scene, Lighting2DPreview::Scene { enabled: false });
    assert_eq!((scene_color, stats.lighting.lightmap_stride), ([255; 4], 0));
    let (scene_color, stats) = render(&mut renderer, scene, Lighting2DPreview::Scene { enabled: true });
    assert_rgb(scene_color, [radiance(ts, HEIGHT); 3]);
    assert_eq!(stats.lighting.lightmap_stride, 4);
    for fallback in [None, Some(invalid)] {
        renderer.bind_sprite_normal(key, fallback);
        let (pixel, stats) = render(&mut renderer, scene, enabled);
        assert_rgb(pixel, [GLOBAL + POINT; 3]);
        assert_eq!(stats.lighting.lightmap_stride, 1);
    }
    let flat_capture = renderer.capture_frame_debug(FrameDebugCaptureInput {
        target: FrameDebugTarget::GameView, size: SIZE, format: output.format, scene, canvas: canvas(), overlay: None,
    }, None).unwrap();
    let flat_passes: Vec<_> = flat_capture.report().passes.iter().filter(|pass| pass.pass_label == LIGHTMAP_2D_PASS).collect();
    assert_eq!(flat_passes.len(), 2);
    for (layer, pass) in flat_passes.iter().enumerate() {
        assert!(pass.directional_targets.is_none());
        assert_eq!(pass.color_target.as_ref().unwrap().array_layer, Some(layer as u32));
        assert_eq!(pass.writes, [format!("lightmap_2d [{layer}]")]);
    }
    renderer.bind_sprite_normal(key, Some(SpriteTexture { filter: QuadFilter::Linear, ..normal }));
    assert_rgb(render(&mut renderer, scene, enabled).0, [radiance(ts, HEIGHT); 3]);
    let mut offscreen = scene.clone();
    offscreen.sprites.iter_mut().find(|s| s.entity == sprite).unwrap().model = Mat4::from_translation(Vec3::X * 8.0);
    assert_eq!(render(&mut renderer, &offscreen, enabled).1.lighting.lightmap_stride, 1);
    let mut inactive = scene.clone();
    for (mode, scale) in [(LightMode2D::Lit, 0.0), (LightMode2D::Unlit, 1.0)] {
        let sprite = inactive.sprites.iter_mut().find(|s| s.entity == sprite).unwrap();
        sprite.light_mode = mode;
        sprite.normal_scale = scale;
        assert_eq!(render(&mut renderer, &inactive, enabled).1.lighting.lightmap_stride, 1);
    }
    app.world.get_mut::<Light2D>(torch).unwrap().height = 2.0;
    app.tick(0.0);
    assert_rgb(render(&mut renderer, app.world.resource::<ExtractedScene>(), enabled).0, [radiance(ts, 2.0); 3]);
    app.world.get_mut::<Light2D>(torch).unwrap().height = HEIGHT;
    let wall = app.world.spawn((ShadowCaster2D { shape: ShadowShape2D::Rect { size: [0.16, 1.0], offset: [0.0; 2] }, ..Default::default() },
        LocalTransform::from_translation(Vec3::new(0.62, -0.06, 0.0)), WorldTransform::IDENTITY)).id();
    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>();
    assert_rgb(render(&mut renderer, scene, enabled).0, [GLOBAL; 3]);

    let mut capture = renderer.capture_frame_debug(FrameDebugCaptureInput {
        target: FrameDebugTarget::GameView, size: SIZE, format: output.format, scene, canvas: canvas(), overlay: None,
    }, None).unwrap();
    let report = capture.report();
    let frozen_graph = report.render_graph.clone();
    let frozen_passes = report.passes.clone();
    let passes: Vec<_> = report.passes.iter().filter(|pass| pass.pass_label == LIGHTMAP_2D_PASS).collect();
    assert_eq!(passes.len(), 2);
    assert!(report.events.iter().any(|event| event.stage_tag == LightMap2DEventKind::ShadowStencil.label()));
    for (i, pass) in passes.iter().enumerate() {
        let flat = pass.color_target.as_ref().unwrap();
        assert_eq!(flat.array_layer, Some(i as u32 * 4));
        assert_eq!(flat.format, "Rgba16Float");
        assert_eq!(pass.writes.len(), 4);
        assert!(report.unmapped_pass_indices.contains(&pass.pass_index));
        for (basis, attachment) in pass.directional_targets.as_ref().unwrap().iter().enumerate() {
            assert_eq!(attachment.array_layer, Some(i as u32 * 4 + 1 + basis as u32));
            assert_eq!(attachment.load, AttachmentLoad::ClearColor([0.0, 0.0, 0.0, 1.0]));
            assert!(attachment.inspectable);
        }
    }
    let step = passes[1].event_range.1 - 1;
    for attachment in [InspectAttachmentKind::Color0, InspectAttachmentKind::Color1, InspectAttachmentKind::Color2, InspectAttachmentKind::Color3] {
        let replay = renderer.replay_frame_debug(&mut capture, None, step, FrameDebugPreviewOptions { attachment, ..Default::default() }).unwrap();
        assert_eq!(replay.attachment(), Some(attachment));
        let sample = pixel(&replay.read_rgba8(&gpu).unwrap(), PROBE);
        assert_rgb(sample, [if attachment == InspectAttachmentKind::Color0 { GLOBAL } else { 0.0 }; 3]);
    }
    assert_eq!(capture.report().passes, frozen_passes);
    assert_eq!(capture.report().render_graph, frozen_graph);

    app.world.despawn(wall);
    app.world.get_mut::<SpriteRenderer>(sprite).unwrap().color = [1.0, 0.0, 0.0, 1.0];
    let front = app.world.spawn((SpriteRenderer { order_in_layer: 10, normal_scale: 0.0, color: [1.0, 1.0, 1.0, 0.5], ..authored }, LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let grid = app.world.spawn((Grid2D::default(), LocalTransform::from_translation(Vec3::new(-0.5, -0.5, 0.0)), WorldTransform::IDENTITY)).id();
    let layer = app.world.spawn((Tilemap::default(), ParentEntity(grid), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let tile = TileRef { tile_guid: AssetGuid::from_hash(b"directional normal tile"), tile_path: "assets/directional.tile.ron".into() };
    app.world.get_mut::<Tilemap>(layer).unwrap().set_tile(CellCoord::new(0, 0), Some(tile.clone())).unwrap();
    let table = renderer.frame_2d.textures.as_ref().unwrap();
    let sample = Arc::new(ReadyTile { source_size_px: [1, 1], tile_path: tile.tile_path.clone(), sprite: key, texture: albedo, normal: Some((normal, 1.0)),
        sampling: SpriteSampling::Source { path: "assets/tile.png".into() }, tint: [0.0, 0.0, 1.0, 0.5],
        gpu: TileGpuBinding { slot: albedo.texture, binding_page: table.binding_page(albedo.texture), generation: 1 } });
    renderer.frame_2d.tilemaps.set_sample(&(tile.tile_guid, tile.tile_path), Some(sample));
    let particle = app.world.spawn_empty().id();
    let order = World2dOrder::new((0, 5, 0, 0), particle, World2dDrawKind::Particle);
    let quad = OrderedQuad::world_solid([-0.5, 0.5, 0.0], [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]], [0.0, 1.0, 0.0, 0.5])
        .with_debug_source(OrderedQuadSource { entity_bits: particle.to_bits(), sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: Some(order.key) });
    app.tick(0.0);
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    scene.particle_draws_2d = ParticleDrawFrame2D::from_preview(vec![quad], order, QuadBlend::Alpha);
    let (pixel, stats) = render(&mut renderer, &scene, enabled);
    let flat_half = (GLOBAL + POINT) * 0.5;
    let directional_eighth = radiance(ts, HEIGHT) * 0.125;
    assert_rgb(pixel, [flat_half + directional_eighth, flat_half + 0.25, flat_half + directional_eighth]);
    assert_eq!((stats.world.quads, stats.tilemap.quads, stats.lighting.lightmap_stride), (5, 1, 4));
    let capture = renderer.capture_frame_debug(FrameDebugCaptureInput {
        target: FrameDebugTarget::GameView, size: SIZE, format: output.format, scene: &scene, canvas: canvas(), overlay: None,
    }, None).unwrap();
    let report = capture.report();
    let mut world = report.passes.iter().filter(|pass| pass.pass_label == "world_sprites_2d");
    let pass = world.next().unwrap();
    assert!(world.next().is_none());
    assert_eq!(pass.reads, ["lightmap_2d array"]);
    let events = &report.events[pass.event_range.0 as usize..pass.event_range.1 as usize];
    let entity_order: Vec<_> = events.iter().flat_map(|event| &event.quad_sources)
        .map(|span| span.entity_bits).filter(|bits| [sprite, layer, particle, front].iter().any(|e| e.to_bits() == *bits)).collect();
    assert_eq!(entity_order, [sprite, layer, particle, front].map(|e| e.to_bits()));
    assert!(events.iter().any(|event| matches!(event.source, EventSourceSummary::QuadBatch { normal_texture_page: Some(_), .. })));
    assert!(report.passes.iter().find(|pass| pass.pass_label == "canvas_overlay_2d").unwrap().reads.is_empty());
    scene.sprites.retain(|s| s.entity != sprite);
    assert_eq!(render(&mut renderer, &scene, enabled).1.lighting.lightmap_stride, 4, "visible tiles alone activate directional lighting");
    println!("shared world frame on {} / {:?}: flat, directional MRT, stencil, replay and mixed painter order", gpu.caps.adapter_name, gpu.caps.backend);
}
