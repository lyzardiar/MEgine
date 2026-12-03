use super::*;
use crate::{ExtractedSpriteMask2D, SpriteMask2D, SpriteMaskBoundary2D, SpriteMaskInteraction, SpriteMaskIssue, World2dDrawKind, World2dOrder, world_sort_key};
use crate::sprite_assets::{LoadedSprite, LoadedSpriteAlpha, SpriteReference, SpriteSampling};
use me_asset::{CookedTexture, CookedTextureFormat, SpriteKey, cooker::MipSlice};
use me_base::Vec2;
use me_ecs::{Entity, HierarchyOrder};

fn source(renderer: &mut SceneRenderer, reference: &SpriteReference, previous: Option<u16>, alpha: [u8; 4]) -> (u16, u64) {
    source_rows(renderer, reference, previous, [alpha, alpha])
}

fn source_rows(renderer: &mut SceneRenderer, reference: &SpriteReference, previous: Option<u16>, rows: [[u8; 4]; 2]) -> (u16, u64) {
    // Two atlas padding columns are opaque, so sampling beyond the authored slice is visible.
    let alpha = rows.into_iter().flat_map(|[a, b, c, d]| [255, a, b, c, d, 255]).collect::<Vec<_>>();
    let cooked = CookedTexture { width: 6, height: 2, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 6, height: 2, offset: 0, byte_len: 48 }],
        data: alpha.iter().flat_map(|&a| [255, 255, 255, a]).collect() };
    let slot = renderer.upload_sprite_page(previous, &cooked).unwrap().texture;
    let sprite = LoadedSprite { key: SpriteKey { guid: reference.guid.unwrap(), slice_id: reference.slice_id },
        texture: SpriteTexture { texture: slot, texture_size: [6, 2], rect_px: [1, 0, 4, 2], pixels_per_unit: 2.0, filter: QuadFilter::Nearest, ..Default::default() } };
    let generation = renderer.bind_sprite_mask_sample(reference, Some(LoadedSpriteAlpha { sprite, alpha: alpha.into(),
        sampling: SpriteSampling::Source { path: reference.path.clone() } })).unwrap();
    (slot, generation)
}

fn mask(entity: Entity, name: &str, x: f32, ordinal: u32) -> ExtractedSpriteMask2D {
    let authored = SpriteMask2D { sprite_guid: Some(AssetGuid::from_hash(name.as_bytes())), sprite_path: name.into(), sprite_slice_id: 7,
        alpha_cutoff: 128.0 / 255.0, range_enabled: true, lower: bound("Default", -2), upper: bound("Default", 2), ..Default::default() };
    ExtractedSpriteMask2D { entity, model: Mat4::from_translation(Vec3::X * x), authored,
        order: World2dOrder::new(world_sort_key("Default", 0, 0.0, entity, Some(&HierarchyOrder(ordinal))), entity, World2dDrawKind::Sprite) }
}

fn bound(layer: &str, order: i32) -> SpriteMaskBoundary2D { SpriteMaskBoundary2D { sorting_layer: layer.into(), order_in_layer: order } }

fn probes(bytes: &[u8], xs: &[usize]) -> Vec<[u8; 4]> { xs.iter().map(|&x| pixel(bytes, x, 20)).collect() }

#[test]
fn sprite_mask_range_and_authored_defaults() {
    let mut mask = SpriteMask2D { range_enabled: true, lower: bound("Background", 2), upper: bound("Gameplay", -2), ..Default::default() };
    let pair = |layer, order| (crate::sorting_layer_rank(layer), order);
    let range = mask.effective_range().unwrap().unwrap();
    for (layer, order, inside) in [("Background", 1, false), ("Background", 2, true), ("Default", 3, true), ("Gameplay", -2, true), ("Gameplay", -1, false)] {
        assert_eq!(range.contains(pair(layer, order)), inside);
    }
    mask.lower = bound("Unknown", 0);
    assert_eq!(mask.effective_range(), Err(SpriteMaskIssue::SpriteMaskInvalidRange));
    mask.lower = bound("Foreground", 1);
    assert_eq!(mask.effective_range(), Err(SpriteMaskIssue::SpriteMaskInvalidRange));
    mask.alpha_cutoff = f32::NAN;
    assert_eq!(mask.effective_cutoff(), (0.05, Some(SpriteMaskIssue::SpriteMaskInvalidCutoff)));
    assert!(mask.alpha_cutoff.is_nan());
    mask.alpha_cutoff = -2.0;
    assert_eq!(mask.effective_cutoff().0, 0.0);
    assert!(!ron::to_string(&crate::SpriteRenderer::default()).unwrap().contains("mask_interaction"));

    let mut app = me_app::App::new();
    app.add_plugin(me_app::CorePlugin).add_plugin(crate::RenderPlugin);
    let parent = app.world.spawn(me_ecs::SceneActive(false)).id();
    let entity = app.world.spawn((SpriteMask2D::default(), crate::SpriteRenderer { mask_interaction: SpriteMaskInteraction::VisibleInside,
        ..Default::default() }, me_ecs::ParentEntity(parent), HierarchyOrder(5))).id();
    app.tick(0.0);
    assert!(app.world.resource::<ExtractedScene>().sprite_masks.is_empty());
    assert!(app.world.resource::<ExtractedScene>().sprite_mask_receivers.is_empty());
    app.world.entity_mut(parent).insert(me_ecs::SceneActive(true));
    app.tick(0.0);
    let extracted = app.world.resource::<ExtractedScene>();
    assert_eq!(extracted.sprite_masks[0].entity, entity);
    assert_eq!(extracted.sprite_masks[0].order.key.3, 5);
    assert_eq!(extracted.sprite_mask_receivers.get(&entity), Some(&SpriteMaskInteraction::VisibleInside));
}

#[test]
fn sprite_mask_gpu_union_order_mirror_and_frozen_generation() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() }).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let mut world = me_ecs::World::new();
    let mut scene = ortho_scene(&mut world);
    scene.camera.clear_color = [0.0, 0.0, 0.0, 1.0];
    let first = mask(world.spawn_empty().id(), "first", -0.5, 0);
    let second = mask(world.spawn_empty().id(), "second", 0.25, 1);
    let ref_a = first.authored.reference();
    let ref_b = second.authored.reference();
    let (slot_a, generation_a) = source(&mut renderer, &ref_a, None, [255, 0, 128, 127]);
    let (_, generation_b) = source(&mut renderer, &ref_b, None, [255, 0, 255, 255]);
    scene.sprite_masks.extend([first, second]);
    let mut green = sprite(&mut world, Vec3::ZERO, None, 0, 0);
    green.sort_key.0 = crate::sorting_layer_rank("Default");
    green.model = Mat4::from_scale(Vec3::new(4.0, 3.0, 1.0));
    green.color = [0.0, 1.0, 0.0, 1.0];
    let mut red = sprite(&mut world, Vec3::ZERO, None, 0, 0);
    red.sort_key.0 = green.sort_key.0;
    red.model = green.model;
    red.sort_key.3 = 1;
    red.color = [1.0, 0.0, 0.0, 1.0];
    scene.sprites.push(green.clone());
    scene.sprite_mask_receivers.insert(green.entity, SpriteMaskInteraction::VisibleInside);
    let empty = CanvasDraw::default;
    let live = |renderer: &mut SceneRenderer, scene: &ExtractedScene| renderer.render_headless_capture_with_draws(scene, SIZE[0], SIZE[1], empty()).unwrap().0;
    const K: [u8; 4] = [0, 0, 0, 255]; const G: [u8; 4] = [0, 255, 0, 255]; const R: [u8; 4] = [255, 0, 0, 255];
    let positions = [12, 18, 22, 26, 30, 36, 44, 60];
    assert_eq!(probes(&live(&mut renderer, &scene), &positions), [G, K, G, G, G, G, G, K]);
    scene.sprite_mask_receivers.insert(green.entity, SpriteMaskInteraction::VisibleOutside);
    assert_eq!(probes(&live(&mut renderer, &scene), &positions), [K, G, K, K, K, K, K, G]);
    scene.sprite_mask_receivers.insert(green.entity, SpriteMaskInteraction::VisibleInside);
    scene.sprite_masks[1].authored.enabled = false;
    assert_eq!(probes(&live(&mut renderer, &scene), &positions), [G, K, K, G, G, K, K, K]);
    scene.sprite_masks[0].authored.flip_x = true;
    assert_eq!(probes(&live(&mut renderer, &scene), &[12, 36]), [K, G]);
    scene.sprite_masks[0].model *= Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    assert_eq!(probes(&live(&mut renderer, &scene), &[12, 36]), [G, K]);
    let mut rotated = scene.clone();
    rotated.sprite_masks = vec![mask(world.spawn_empty().id(), "asymmetric mask", -0.5, 0)];
    source_rows(&mut renderer, &rotated.sprite_masks[0].authored.reference(), None, [[255, 0, 0, 0], [0; 4]]);
    let image = live(&mut renderer, &rotated);
    assert_eq!([pixel(&image, 12, 20), pixel(&image, 12, 28)], [G, K]);
    rotated.sprite_masks[0].authored.flip_y = true;
    let image = live(&mut renderer, &rotated);
    assert_eq!([pixel(&image, 12, 20), pixel(&image, 12, 28)], [K, G]);
    rotated.sprite_masks[0].authored.flip_y = false;
    rotated.sprite_masks[0].model *= Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let image = live(&mut renderer, &rotated);
    assert_eq!([pixel(&image, 20, 36), pixel(&image, 12, 20)], [G, K]);
    scene.sprite_masks[0].model *= Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    scene.sprite_masks[0].authored.flip_x = false;
    scene.sprite_masks[1].authored.enabled = true;
    let mut invalid = scene.clone();
    invalid.sprite_masks = vec![mask(world.spawn_empty().id(), "unbound mask", -0.5, 0)];
    for _ in 0..2 { assert_eq!(pixel(&live(&mut renderer, &invalid), 12, 20), K); }
    assert_eq!(renderer.take_sprite_mask_diagnostics().iter().map(|message| message.issue).collect::<Vec<_>>(), [SpriteMaskIssue::SpriteMaskMissingSlice]);
    invalid.sprite_masks[0].authored.lower.sorting_layer = "Unknown".into();
    assert_eq!(pixel(&live(&mut renderer, &invalid), 12, 20), K);
    assert_eq!(renderer.take_sprite_mask_diagnostics().iter().map(|message| message.issue).collect::<Vec<_>>(), [SpriteMaskIssue::SpriteMaskInvalidRange]);
    for (order, expected) in [(-3, K), (-2, G), (0, G), (2, G), (3, K)] {
        scene.sprites[0].sort_key.1 = order;
        assert_eq!(pixel(&live(&mut renderer, &scene), 12, 20), expected);
    }
    scene.sprites[0].sort_key.1 = 0;
    let pair = (crate::sorting_layer_rank("Default"), 0);
    let overlap = Vec2::new(-0.35, 0.2);
    assert_eq!(renderer.sprite_mask_winner_at_world(&scene, pair, overlap).unwrap().generation, generation_b);
    for (index, mask) in scene.sprite_masks.iter_mut().enumerate() {
        let mut key = mask.order.key;
        key.3 = 1 - index as u32;
        mask.order = World2dOrder::new(key, mask.entity, World2dDrawKind::Sprite);
    }
    assert_eq!(renderer.sprite_mask_winner_at_world(&scene, pair, overlap).unwrap().generation, generation_a);
    scene.sprites.push(red.clone());
    scene.sprite_mask_receivers.insert(red.entity, SpriteMaskInteraction::VisibleInside);
    assert_eq!(probes(&live(&mut renderer, &scene), &[12, 18]), [R, K]);
    scene.sprites.swap(0, 1);
    scene.sprites[0].sort_key.3 = 0;
    scene.sprites[1].sort_key.3 = 1;
    assert_eq!(probes(&live(&mut renderer, &scene), &[12, 18]), [G, K]);

    let (_, captured_stats) = renderer.render_headless_capture_with_draws(&scene, SIZE[0], SIZE[1], empty()).unwrap();
    assert_eq!(captured_stats.frame_2d.world.quads, 2);
    let mut frozen = renderer.capture_frame_debug(capture_input(&scene, empty()), None).unwrap();
    let normal = live(&mut renderer, &scene);
    assert_eq!(max_diff(&normal, &frozen.preview().read_rgba8(&gpu).unwrap()), 0);
    let established = frozen.report().events.iter().find(|e| e.stage_tag == "world_sprite_mask_establish").unwrap();
    let establish_step = established.event_id;
    let state = established.state.world_sprite_mask.as_ref().unwrap();
    assert_eq!(state.attachment, "world_sprite_mask_coverage");
    assert!(state.samples.iter().any(|s| s.generation == generation_a));
    let received = frozen.report().events.iter().find(|e| e.state.world_sprite_mask.as_ref().is_some_and(|m| m.interaction.is_some())).unwrap();
    let receive_step = received.event_id;
    assert!(received.quad_sources.iter().any(|source| source.entity_bits == red.entity.to_bits()));
    let (rebound_slot, _) = source(&mut renderer, &ref_a, Some(slot_a), [0; 4]);
    assert_ne!(slot_a, rebound_slot);
    assert_eq!(pixel(&live(&mut renderer, &scene), 12, 20), K);
    assert!(frozen.resources_valid(&renderer));
    let coverage = renderer.replay_frame_debug(&mut frozen, None, establish_step, FrameDebugPreviewOptions::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_eq!(pixel(&coverage, 12, 20)[0], 255);
    assert_eq!(pixel(&coverage, 18, 20)[0], 0);
    let clipped = renderer.replay_frame_debug(&mut frozen, None, receive_step, FrameDebugPreviewOptions::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_eq!(probes(&clipped, &[12, 18]), [G, K]);
    let last = frozen.last_step();
    let replay = renderer.replay_frame_debug(&mut frozen, None, last, FrameDebugPreviewOptions::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_eq!(max_diff(&replay, &normal), 0);
    scene.sprite_mask_receivers.clear();
    let plain = renderer.capture_frame_debug(capture_input(&scene, empty()), None).unwrap();
    assert!(plain.report().events.iter().all(|event| event.state.world_sprite_mask.is_none()));
    assert!(plain.report().passes.iter().all(|pass| !pass.pass_label.contains("world_sprite_mask")));
}

#[test]
fn sprite_mask_keeps_lightmap_tile_particle_and_canvas_streams_separate() {
    use crate::{Light2D, Light2DKind, LightMode2D, RenderPlugin, ShadowCaster2D, ShadowShape2D};
    use crate::particle_2d_frame::ParticleDrawFrame2D;
    use crate::tile_assets::{ReadyTile, TileGpuBinding};
    use me_app::{App, CorePlugin};
    use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
    use me_ecs::tilemap::{CellCoord, Grid2D, TileRef, Tilemap};
    use me_gpu::{CanvasMask, QuadBlend};

    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() }).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let mut scene = ortho_scene(&mut app.world);
    scene.camera.clear_color = [0.0, 0.0, 0.0, 1.0];
    let grid = app.world.spawn((Grid2D::default(), LocalTransform::from_translation(Vec3::new(-2.0, -1.0, 0.0)), WorldTransform::IDENTITY)).id();
    let mut tilemap = Tilemap::default();
    tilemap.order_in_layer = 4;
    let tile = TileRef { tile_guid: AssetGuid::from_hash(b"blue tile"), tile_path: "blue.tile.ron".into() };
    tilemap.set_tile(CellCoord::new(0, 0), Some(tile.clone())).unwrap();
    let layer = app.world.spawn((tilemap, ParentEntity(grid), LightMode2D::Unlit, LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let light_layer = crate::SortingLayerMask2D::Layers(vec!["Default".into()]);
    app.world.spawn(Light2D { kind: Light2DKind::Global, intensity: 0.3, target_sorting_layers: light_layer.clone(), ..Default::default() });
    app.world.spawn((Light2D { intensity: 0.2, inner_radius: 1.0, outer_radius: 4.0, shadows_enabled: true, target_sorting_layers: light_layer.clone(), ..Default::default() },
        LocalTransform::from_translation(Vec3::new(0.8, -0.6, 0.0))));
    app.world.spawn((ShadowCaster2D { shape: ShadowShape2D::Polygon { vertices: vec![[0.0, -0.4], [0.4, -0.4], [0.4, -0.15], [0.0, -0.15]] },
        target_sorting_layers: light_layer, ..Default::default() }, LocalTransform::IDENTITY));
    app.tick(0.0);
    let extracted = app.world.resource::<ExtractedScene>();
    scene.tilemaps = extracted.tilemaps.clone();
    scene.lighting_2d = extracted.lighting_2d.clone();
    let mut green = sprite(&mut app.world, Vec3::ZERO, None, 0, 0);
    green.sort_key.0 = crate::sorting_layer_rank("Default");
    green.model = Mat4::from_scale(Vec3::new(4.0, 3.0, 1.0));
    green.color = [0.0, 1.0, 0.0, 1.0];
    scene.sprites.push(green.clone());
    let source_mask = mask(app.world.spawn_empty().id(), "lit mask", -0.5, 0);
    source(&mut renderer, &source_mask.authored.reference(), None, [255, 0, 0, 0]);
    scene.sprite_masks.push(source_mask);
    let page = renderer.upload_sprite_page(None, &CookedTexture { width: 1, height: 1, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 1, height: 1, offset: 0, byte_len: 4 }], data: vec![0, 0, 255, 255] }).unwrap();
    let sprite = SpriteKey { guid: tile.tile_guid, slice_id: 0 };
    renderer.frame_2d.tilemaps.set_sample(&(tile.tile_guid, tile.tile_path.clone()), Some(Arc::new(ReadyTile {
        source_size_px: [1, 1], tile_path: tile.tile_path.clone(), sampling: SpriteSampling::Source { path: "blue.png".into() },
        texture: SpriteTexture { texture: page.texture, ..Default::default() }, sprite, tint: [1.0; 4], normal: None,
        gpu: TileGpuBinding { slot: page.texture, binding_page: renderer.frame_2d.textures.as_ref().unwrap().binding_page(page.texture), generation: 1 },
    })));
    let particle = app.world.spawn_empty().id();
    let particle_quad = OrderedQuad::world_solid([0.5, 0.5, 0.0], [[0.5, 0.0, 0.0], [0.0, -0.5, 0.0]], [1.0, 0.0, 0.0, 1.0]);
    let particle_order = World2dOrder::new(world_sort_key("Default", 3, 0.0, particle, None), particle, World2dDrawKind::Particle);
    scene.particle_draws_2d = ParticleDrawFrame2D::from_preview_with_light_mode(vec![particle_quad], particle_order, QuadBlend::Alpha, me_vfx::ParticleLightMode2D::Unlit);
    let project = |quad| ProjectedQuad::new(quad, Mat4::IDENTITY, OrderedQuadSpace::Screen(SIZE).view_proj(), &[], None).unwrap();
    let canvas_mask = CanvasMask::new(vec![project(OrderedQuad::sprite([0.0, 0.0, 4.0, 4.0], [0.0, 0.0, 1.0, 1.0], [1.0; 4], 0, QuadFilter::Nearest, None))], 0.0).unwrap();
    let (push, pop) = canvas_mask.pair(0, false).unwrap();
    let primitives = [push, OrderedPrimitive::Quad(OrderedQuad::solid([0.0, 0.0, 8.0, 8.0], [1.0; 4], 0.0, None)).with_stencil_depth(1), pop];
    let canvas = || CanvasDraw { primitives: &primitives, glyph_atlas: None };
    let live = |renderer: &mut SceneRenderer, scene: &ExtractedScene| renderer.render_headless_capture_with_draws(scene, SIZE[0], SIZE[1], canvas()).unwrap();
    let (control, control_stats) = live(&mut renderer, &scene);
    scene.sprite_mask_receivers.insert(green.entity, SpriteMaskInteraction::VisibleInside);
    let (masked, stats) = live(&mut renderer, &scene);
    assert_eq!(stats.frame_2d.lighting, control_stats.frame_2d.lighting);
    assert!(stats.frame_2d.lighting.lightmap_slices >= 1);
    assert_eq!(pixel(&masked, 4, 26), [0, 0, 255, 255]);
    assert_eq!(pixel(&masked, 42, 20), [255, 0, 0, 255]);
    let lit_inside = pixel(&masked, 12, 18);
    assert_eq!(lit_inside, pixel(&control, 12, 18));
    assert!(lit_inside[1] > 0);
    assert_eq!(pixel(&masked, 20, 20), [0, 0, 0, 255]);
    assert_eq!(pixel(&masked, 2, 2), [255; 4]);
    let frozen = renderer.capture_frame_debug(capture_input(&scene, canvas()), None).unwrap();
    assert!(frozen.report().canvas_mask_stencil().is_some());
    assert!(frozen.report().events.iter().any(|event| event.quad_sources.iter().any(|source| source.entity_bits == layer.to_bits())));
    assert_eq!(max_diff(&masked, &frozen.preview().read_rgba8(&gpu).unwrap()), 0);
}
