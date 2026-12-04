use super::*;
use crate::{CameraClearFlags, CanvasDraw, ExtractedCamera, ExtractedScene, FrameTarget};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteFilterMode, SpriteMode, bake_sprite_atlases};
use me_base::Mat4;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedQuadStats, QuadFilter};
use me_vfx::{EmitterInput2D, ParticleBurst, ParticleSimulation2D};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

const SOURCE: &str = "assets/Swatches.png";
const ATLAS: &str = "assets/Swatches.spriteatlas.ron";
const PNG: &[u8] = &[137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0, 244, 34, 127, 138, 0, 0, 0, 14, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 66, 255, 1, 15, 249, 3, 253, 133, 17, 153, 118, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130];
const SIDE: u32 = 16;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-6fb71191")
            .join(format!("render-{}-{time}", std::process::id()));
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn transparent_scene() -> ExtractedScene {
    let mut scene = ExtractedScene::default();
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::new(0.0, 0.0, 10.0), Vec3::NEG_Z, Vec3::Y, 2.0, 1.0);
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.clear_color = [0.0, 0.0, 0.0, 0.0];
    scene
}

fn render(renderer: &mut SceneRenderer, target: &OffscreenCaptureTarget, draws: &[World2dDraw<'_>]) -> (Vec<u8>, OrderedQuadStats) {
    let stats = renderer.render_frame_with_world_draws(&transparent_scene(), FrameTarget { color: &target.view, depth: None, size: [SIDE; 2], format: target.format },
        CanvasDraw::default(), draws);
    (target.readback_rgba8(&renderer.gpu).unwrap(), stats)
}

fn pixel(rgba: &[u8], x: u32, y: u32) -> [u8; 4] {
    rgba.as_chunks::<4>().0[(y * SIDE + x) as usize]
}

#[test]
fn particle_sprite_resolves_and_refreshes_without_touching_simulation() {
    let fixture = Fixture::new();
    let project = &fixture.0;
    let source_path = project.join(SOURCE);
    fs::write(&source_path, PNG).unwrap();
    let mut meta = AssetMeta::for_path(SOURCE, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.next_slice_id = 7;
    meta.sprite.filter_mode = SpriteFilterMode::Nearest;
    let slice = meta.sprite.add_slice("Red".into(), [0, 0, 1, 1]).unwrap();
    meta.write(&source_path).unwrap();
    let system = ParticleSystem2D { sprite_guid: Some(meta.guid), sprite_path: SOURCE.into(), sprite_slice_id: slice, ..Default::default() };
    let mut world = me_ecs::World::new();
    let entity = world.spawn_empty().id();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, SIDE, SIDE);
    let mut renderer = SceneRenderer::new(Arc::clone(&gpu), target.format);
    let mut assets = SpriteAssets::open(project).unwrap();
    let resolve = |assets: &mut SpriteAssets, renderer: &mut SceneRenderer, policy| resolve_particle_sprite(assets, renderer, entity, &system, policy);
    assert_eq!(resolve_particle_sprite(&mut assets, &mut renderer, entity, &ParticleSystem2D::default(), ParticleSpritePolicy::Player), Ok(ParticleSpriteState::Solid));
    let capture = |renderer: &mut SceneRenderer, sprite: &ParticleSpriteState| {
        let mut quads = Vec::new();
        let batch = append_particle_quads(&mut quads, &[geometry([0.5, 1.0, 1.0, 1.0])], ParticleBlendMode::Alpha, sprite).unwrap();
        let (rgba, stats) = render(renderer, &target, &[batch.world_draw(&quads, entity, (0, 0, 0, 0))]);
        assert_eq!(stats.quads, 1);
        rgba
    };

    let key = SpriteKey { guid: meta.guid, slice_id: slice };
    let source = resolve(&mut assets, &mut renderer, ParticleSpritePolicy::Player).unwrap();
    assert!(matches!(&source, ParticleSpriteState::Sampled { key: found, texture, sampling: SpriteSampling::Source { path } }
        if *found == key && texture.rect_px == [0, 0, 1, 1] && texture.filter == QuadFilter::Nearest && path == SOURCE));
    let path_only = ParticleSystem2D { sprite_guid: None, ..system.clone() };
    assert_eq!(resolve_particle_sprite(&mut assets, &mut renderer, entity, &path_only, ParticleSpritePolicy::Player), Ok(source.clone()));
    let expected = capture(&mut renderer, &source);
    assert_pixel(pixel(&expected, 8, 8), [188, 0, 0, 255]);

    let atlas_path = project.join(ATLAS);
    SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: key.guid, path: SOURCE.into(), slice_id: key.slice_id }], ..Default::default() }.write(&atlas_path).unwrap();
    let atlas_meta = AssetMeta::for_path(ATLAS, ImporterKind::SpriteAtlas);
    atlas_meta.write(&atlas_path).unwrap();
    bake_sprite_atlases(project, false).unwrap();
    assets.refresh().unwrap();
    let atlas = resolve(&mut assets, &mut renderer, ParticleSpritePolicy::Player).unwrap();
    let ParticleSpriteState::Sampled { sampling: SpriteSampling::Atlas(page), .. } = &atlas else { panic!("{atlas:?}"); };
    assert_eq!(page.guid, atlas_meta.guid);
    assert!(atlas.texture_slot().is_some() && atlas.texture_slot() != source.texture_slot());
    assert_eq!(atlas.sprite_key(), Some(key));
    assert_pixels(&capture(&mut renderer, &atlas), &expected);

    let catalog = SpriteAtlasCatalog::open(project, &SpriteAssetIndex::scan(project).unwrap()).unwrap();
    let page_path = catalog.page_path(catalog.manifest(page.guid).unwrap(), page.page).unwrap();
    let page_bytes = fs::read(&page_path).unwrap();
    for damage in [None, Some(b"invalid page".as_slice())] {
        if let Some(damage) = damage { fs::write(&page_path, damage).unwrap(); } else { fs::remove_file(&page_path).unwrap(); }
        assert!(assets.atlas_pages_changed());
        assets.refresh().unwrap();
        let fallback = resolve(&mut assets, &mut renderer, ParticleSpritePolicy::Player).unwrap();
        assert!(matches!(&fallback, ParticleSpriteState::Sampled { sampling: SpriteSampling::SourceFallback { atlas, path, reason }, .. }
            if atlas == page && path == SOURCE && !reason.is_empty()));
        assert_eq!(fallback.texture_slot(), source.texture_slot());
        assert_pixels(&capture(&mut renderer, &fallback), &expected);
        fs::write(&page_path, &page_bytes).unwrap();
        assets.refresh().unwrap();
        assert_eq!(resolve(&mut assets, &mut renderer, ParticleSpritePolicy::Editor), Ok(atlas.clone()));
    }
    let mut stale = meta.clone();
    stale.sprite.pixels_per_unit = 16.0;
    stale.write(&source_path).unwrap();
    assets.refresh().unwrap();
    let fallback = resolve(&mut assets, &mut renderer, ParticleSpritePolicy::Editor).unwrap();
    assert!(matches!(&fallback, ParticleSpriteState::Sampled { sampling: SpriteSampling::SourceFallback { atlas, reason, .. }, .. }
        if atlas == page && reason.contains("stale")));
    assert_pixels(&capture(&mut renderer, &fallback), &expected);

    let check_missing = |assets: &mut SpriteAssets, renderer: &mut SceneRenderer, expected_reason: &str| {
        assets.refresh().unwrap();
        let strict = resolve(assets, renderer, ParticleSpritePolicy::Player).unwrap_err();
        assert_eq!(strict.entity, entity);
        assert_eq!(strict.reference, particle_sprite_reference(&system));
        assert!(strict.reason.contains(expected_reason), "{strict}");
        let editor = resolve(assets, renderer, ParticleSpritePolicy::Editor).unwrap();
        assert_eq!(editor, ParticleSpriteState::Missing(strict));
        let [r, g, b, _] = pixel(&capture(renderer, &editor), 8, 8);
        assert!(r > 0 && g == 0 && r == b, "missing sample at center: {r}, {g}, {b}");
    };
    let mut without_slice = meta.clone();
    without_slice.sprite.slices.clear();
    without_slice.write(&source_path).unwrap();
    check_missing(&mut assets, &mut renderer, "slice");
    meta.write(&source_path).unwrap();
    fs::remove_file(&source_path).unwrap();
    check_missing(&mut assets, &mut renderer, "GUID");
    fs::write(&source_path, PNG).unwrap();
    fs::remove_file(AssetMeta::sidecar_path(&source_path)).unwrap();
    check_missing(&mut assets, &mut renderer, "sidecar");
    meta.write(&source_path).unwrap();
    assets.refresh().unwrap();
    let restored = resolve(&mut assets, &mut renderer, ParticleSpritePolicy::Editor).unwrap();
    assert_eq!(restored.sprite_key(), Some(key));
    assert_pixels(&capture(&mut renderer, &restored), &expected);
}

fn geometry(color: [f32; 4]) -> ParticleQuad2D {
    ParticleQuad2D { ordinal: 0, center: Vec3::ZERO, edge_x: Vec3::Y * 2.0, edge_y: Vec3::NEG_X, color, frame_index: None }
}

fn assert_pixels(actual: &[u8], expected: &[u8]) {
    assert_eq!(actual.len(), expected.len());
    let differences = actual.as_chunks::<4>().0.iter().zip(expected.as_chunks::<4>().0).filter(|(actual, expected)| actual != expected).count();
    assert_eq!(differences, 0, "differing pixels");
}

fn assert_pixel(actual: [u8; 4], expected: [u8; 4]) {
    assert!(actual.into_iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1), "actual {actual:?}, expected {expected:?}");
}

#[test]
fn particle_quads_preserve_geometry_order_and_linear_blends() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, SIDE, SIDE);
    let mut renderer = SceneRenderer::new(Arc::clone(&gpu), target.format);
    let mut world = me_ecs::World::new();
    let entity = world.spawn_empty().id();
    let solid = ParticleSpriteState::Solid;
    let red = geometry([0.5, 0.0, 0.0, 0.5]);
    let green = geometry([0.0, 0.5, 0.0, 0.5]);
    let blue = geometry([0.0, 0.0, 0.5, 0.5]);
    let samples = [red, blue, geometry([1.0, 1.0, 1.0, 0.0]), ParticleQuad2D { edge_y: Vec3::ZERO, ..red }];
    let order = [1, 2, 3, 0];
    let mut quads = Vec::new();
    assert!(append_particle_quads(&mut quads, &samples[2..], ParticleBlendMode::Alpha, &solid).is_none());
    let alpha = append_particle_quads(&mut quads, order.map(|index| &samples[index]), ParticleBlendMode::Alpha, &solid).unwrap();
    let additive = append_particle_quads(&mut quads, &[green], ParticleBlendMode::Additive, &solid).unwrap();
    assert_eq!((alpha.quad_range.clone(), additive.quad_range.clone()), (0..2, 2..3));
    assert_eq!((alpha.blend, additive.blend), (QuadBlend::Alpha, QuadBlend::Additive));
    assert_eq!(samples.len(), 4);
    let (rgba, stats) = render(&mut renderer, &target, &[
        alpha.world_draw(&quads, entity, (0, 0, 0, 0)),
        additive.world_draw(&quads, entity, (0, 0, 0, 0)),
    ]);
    assert_eq!(stats, OrderedQuadStats { quads: 3, batches: 2 });
    assert_pixel(pixel(&rgba, 8, 5), [137, 137, 99, 191]);
    assert_eq!(pixel(&rgba, 5, 8), [0; 4]);
}

#[test]
fn particle_draw_omission_keeps_simulation_capacity_counts() {
    for (size, alpha) in [(0.0, 1.0), (1.0, 0.0)] {
        let system = ParticleSystem2D { start_size: [size; 2], start_color: [1.0, 1.0, 1.0, alpha], rate_per_second: 0.0,
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }], max_particles: 1, ..Default::default() };
        let mut simulation = ParticleSimulation2D::new(1.0 / 60.0).unwrap();
        simulation.sync_inputs([EmitterInput2D { key: 1, hierarchy_order: 0, hierarchy_active: true, config: &system, world_transform: Mat4::IDENTITY }]);
        simulation.step();
        let stats = simulation.stats(1).unwrap();
        assert_eq!((stats.alive, stats.dropped_capacity), (1, 1));
        assert_eq!(simulation.alive_ordinals(1), Some([0, 0]));
        let mut quads = Vec::new();
        assert!(append_particle_quads(&mut quads, &simulation.quads(1), system.blend_mode, &ParticleSpriteState::Solid).is_none());
        assert!(quads.is_empty());
        assert_eq!(simulation.stats(1), Some(stats));
    }
}

#[test]
fn particle_world_segments_keep_paint_order_and_blend_on_manual_srgb_targets() {
    use me_gpu::{BindlessTextureTable, OrderedQuadBuffer, wgpu};
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let srgb = OffscreenCaptureTarget::new(&gpu, SIDE, SIDE);
    let mut manual = OffscreenCaptureTarget::new(&gpu, SIDE, SIDE);
    manual.format = wgpu::TextureFormat::Rgba8Unorm;
    manual.texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("particle manual sRGB test"), size: wgpu::Extent3d { width: SIDE, height: SIDE, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: manual.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
    });
    manual.view = manual.texture.create_view(&Default::default());
    let mut renderer = SceneRenderer::new(Arc::clone(&gpu), srgb.format);
    let textures = renderer.frame_2d.textures.get_or_insert_with(|| BindlessTextureTable::new(&gpu, 128));
    let mut world = me_ecs::World::new();
    let entity = world.spawn_empty().id();
    let key = (0, i32::MAX, 1, 0);
    let tile = ordered_quad(&geometry([0.0, 0.0, 1.0, 0.5]), &ParticleSpriteState::Solid).unwrap();
    let tile = OrderedQuadBuffer::upload(&gpu, textures, &[tile]);
    let sprite = [ordered_quad(&geometry([1.0, 0.0, 0.0, 0.5]), &ParticleSpriteState::Solid).unwrap()];
    let green = [ordered_quad(&geometry([0.0, 1.0, 0.0, 0.5]), &ParticleSpriteState::Solid).unwrap()];
    let white = [ordered_quad(&geometry([1.0, 1.0, 1.0, 0.5]), &ParticleSpriteState::Solid).unwrap()];
    let draws = [
        World2dDraw::new(World2dOrder::new(key, entity, World2dDrawKind::Particle), OrderedQuadDraw::Additive(&green)),
        World2dDraw::new(World2dOrder::new(key, entity, World2dDrawKind::Sprite), OrderedQuadDraw::Stream(&sprite)),
        World2dDraw::new(World2dOrder::new(key, entity, World2dDrawKind::Tilemap), OrderedQuadDraw::Cached(&tile)),
        World2dDraw::new(World2dOrder::new(key, entity, World2dDrawKind::Particle), OrderedQuadDraw::Stream(&white)),
    ];
    let (expected, srgb_stats) = render(&mut renderer, &srgb, &draws);
    let (actual, manual_stats) = render(&mut renderer, &manual, &draws);
    assert_eq!(srgb_stats, OrderedQuadStats { quads: 4, batches: 4 });
    assert_eq!(manual_stats, srgb_stats);
    assert_pixels(&actual, &expected);
    assert_pixel(pixel(&actual, 8, 5), [225, 225, 207, 223]);
    assert_eq!(pixel(&actual, 5, 8), [0; 4]);

    let empty = World2dDraw::new(draws[0].order, OrderedQuadDraw::Additive(&[]));
    assert!(crate::frame_2d::requires_srgb_world(manual.format, &draws));
    assert!(!crate::frame_2d::requires_srgb_world(srgb.format, &draws));
    assert!(!crate::frame_2d::requires_srgb_world(manual.format, &[empty, draws[1], draws[2]]));
    let (empty_pixels, empty_stats) = render(&mut renderer, &manual, &[empty]);
    assert_eq!(empty_stats, OrderedQuadStats::default());
    assert!(empty_pixels.iter().all(|&channel| channel == 0));

    let mut scene = transparent_scene();
    scene.active_camera = Some(entity);
    scene.camera.pixel_perfect_2d = Some(crate::PixelPerfectCamera2D { reference_resolution: [SIDE / 2; 2], assets_pixels_per_unit: 2 });
    scene.particle_draws_2d = crate::particle_2d_frame::ParticleDrawFrame2D::from_preview(white.to_vec(), draws[3].order, QuadBlend::Alpha);
    let canvas = [me_gpu::OrderedPrimitive::Quad(OrderedQuad::solid([0.0, 0.0, 2.0, 2.0], [1.0, 0.0, 0.0, 1.0], 0.0, None))];
    let canvas = || CanvasDraw { primitives: &canvas, glyph_atlas: None };
    let frame = renderer.render_frame_with_draws(&scene, FrameTarget { color: &manual.view, depth: None, size: [SIDE; 2], format: manual.format }, canvas());
    assert_eq!((frame.world.quads, frame.overlay.quads), (1, 1));
    let live = manual.readback_rgba8(&gpu).unwrap();
    assert_eq!(pixel(&live, 0, 0), [255, 0, 0, 255]);
    assert_pixel(pixel(&live, 8, 5), [188, 188, 188, 128]);
    let frozen = renderer.capture_frame_debug(crate::FrameDebugCaptureInput { target: crate::FrameDebugTarget::GameView,
        size: [SIDE; 2], format: manual.format, scene: &scene, canvas: canvas(), overlay: None }, None).unwrap();
    assert_eq!(frozen.report().passes.iter().map(|pass| pass.pass_label.as_str()).collect::<Vec<_>>(),
        ["clear_pixel_perfect_ref", "world_sprites_2d", "pixel_perfect_upscale", "world_srgb_resolve", "canvas_overlay_2d"]);
    assert_pixels(&live, &frozen.preview().read_rgba8(&gpu).unwrap());
}

#[test]
fn particle_flipbook_keeps_binding_runs_and_reports_each_used_slot() {
    use crate::frame_debugger::{FrameCaptureInput, FrameDebugTarget, FrameEventKind, FrozenFrameSession};
    use crate::particle_2d_frame::ParticleDrawFrame2D;
    use me_gpu::BindlessTextureTable;
    use me_vfx::{ParticleFlipbook2D, ParticleFlipbookFrame2D};

    let fixture = Fixture::new();
    let project = &fixture.0;
    let write_sprite = |path: &str| {
        let file = project.join(path);
        fs::write(&file, PNG).unwrap();
        let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
        meta.sprite.mode = SpriteMode::Multiple;
        meta.sprite.filter_mode = SpriteFilterMode::Nearest;
        let slice = meta.sprite.add_slice("Red".into(), [0, 0, 1, 1]).unwrap();
        meta.write(&file).unwrap();
        (meta.guid, slice)
    };
    let (a, a_slice) = write_sprite(SOURCE);
    let other = "assets/Second.png";
    let (b, b_slice) = write_sprite(other);
    let valid_a = ParticleFlipbookFrame2D { sprite_guid: None, sprite_path: SOURCE.into(), sprite_slice_id: a_slice };
    let valid_b = ParticleFlipbookFrame2D { sprite_guid: Some(b), sprite_path: other.into(), sprite_slice_id: b_slice };
    let empty = ParticleFlipbookFrame2D { sprite_slice_id: 99, ..Default::default() };
    let missing = ParticleFlipbookFrame2D { sprite_guid: Some(a), sprite_path: other.into(), sprite_slice_id: a_slice };
    let system = ParticleSystem2D {
        sprite_path: "assets/Unused.png".into(),
        flipbook: ParticleFlipbook2D { enabled: true, frames: vec![valid_a, valid_b, empty, missing.clone(), missing], ..Default::default() },
        ..Default::default()
    };
    let mut world = me_ecs::World::new();
    let entity = world.spawn_empty().id();
    let key = (0, -3, 0, 7);
    let order = World2dOrder::new(key, entity, World2dDrawKind::Particle);
    let indices = [0, 2, 0, 3, 1, 4, 0];
    let ordinals = [6, 5, 4, 3, 2, 1, 0];
    let samples = std::array::from_fn::<_, 7, _>(|i| ParticleQuad2D {
        ordinal: ordinals[i], frame_index: Some(indices[i]), ..geometry([0.2, 0.8, 0.3, 0.5])
    });
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, SIDE, SIDE);
    let mut renderer = SceneRenderer::new(Arc::clone(&gpu), target.format);
    let table = BindlessTextureTable::new(&gpu, 1);
    assert_eq!(table.slots_per_page(), 1);
    renderer.frame_2d.textures = Some(table);
    let mut assets = None;
    let frame = ParticleDrawFrame2D::prepare_preview(order, &system, &samples, &mut renderer, &mut assets, project).unwrap();
    assert_eq!(frame.draws().count(), 1);
    assert_eq!(frame.frame_indices(entity), Some(indices.as_slice()));
    let mut scene = transparent_scene();
    let capture = |renderer: &mut SceneRenderer, scene: &ExtractedScene| FrozenFrameSession::capture(FrameCaptureInput {
        gpu: &gpu, renderer, overlay_renderer: None, overlay: None, scene, canvas: CanvasDraw::default(),
        target: FrameDebugTarget::GameView, size: [SIDE; 2], format: target.format,
    }).unwrap();
    assert!(capture(&mut renderer, &scene).report().particle_2d_order.is_empty());
    scene.particle_draws_2d = frame;
    let session = capture(&mut renderer, &scene);
    let report = session.report();
    let events: Vec<_> = report.events.iter().filter(|event| !event.quad_sources.is_empty()).collect();
    assert_eq!(events.len(), 3);
    let expected_draws = [(events[0].event_id, 0), (events[0].event_id, 1), (events[0].event_id, 2), (events[0].event_id, 3),
        (events[1].event_id, 4), (events[1].event_id, 5), (events[2].event_id, 6)];
    for (i, particle) in report.particle_2d_order.iter().enumerate() {
        let (event_id, start) = expected_draws[i];
        assert_eq!((particle.event_id, particle.instances), (event_id, (start, start + 1)));
        assert_eq!((particle.emitter_entity_bits, particle.sort_key), (entity.to_bits(), Some(key)));
        assert_eq!((particle.ordinal, particle.frame_index), (ordinals[i], Some(indices[i])));
    }
    assert_eq!(report.particle_2d_order.len(), samples.len());
    for (event, expected) in events.into_iter().zip([
        vec![("Sprite", Some(a), a_slice), ("Solid", None, 0), ("Sprite", Some(a), a_slice), ("Missing", Some(a), a_slice)],
        vec![("Sprite", Some(b), b_slice), ("Missing", Some(a), a_slice)],
        vec![("Sprite", Some(a), a_slice)],
    ]) {
        assert_eq!(event.quad_sources.iter().map(|s| (s.kind.as_str(), s.sprite_guid, s.sprite_slice_id)).collect::<Vec<_>>(), expected);
        assert!(event.quad_sources.iter().all(|s| s.entity_bits == entity.to_bits() && s.sprite_sort_key == Some(key)));
    }
    let single = ParticleSystem2D { sprite_guid: Some(a), sprite_path: SOURCE.into(), sprite_slice_id: a_slice, ..Default::default() };
    let single_samples = [geometry([1.0; 4]), ParticleQuad2D { ordinal: 1, ..geometry([0.0; 4]) },
        ParticleQuad2D { ordinal: 2, ..geometry([1.0; 4]) }];
    scene.particle_draws_2d = ParticleDrawFrame2D::prepare_preview(order, &single, &single_samples, &mut renderer, &mut assets, project).unwrap();
    let session = capture(&mut renderer, &scene);
    let report = session.report();
    assert_eq!(report.particle_2d_order.iter().map(|p| (p.ordinal, p.frame_index, p.instances)).collect::<Vec<_>>(),
        [(0, None, (0, 1)), (2, None, (1, 2))]);
    let event_id = report.particle_2d_order[0].event_id;
    assert_eq!(report.particle_2d_order[1].event_id, event_id);
    assert_eq!(report.events[event_id as usize].kind, FrameEventKind::Draw { vertices: (0, 4), instances: (0, 2) });
    let warnings = renderer.take_particle_sprite_warnings();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("frames[3]") && warnings[0].contains("identity conflict"));
    let error = crate::particle_2d_frame::preflight_particle_sprites(&mut renderer, &mut assets, project, [(entity, &system)]).unwrap_err();
    assert_eq!(error.frame_index, Some(3));

    let result = ParticleDrawFrame2D::prepare_preview(order, &system, &samples, &mut renderer, &mut assets, project).unwrap();
    assert_eq!(result.frame_indices(entity), Some(indices.as_slice()));
    assert!(renderer.take_particle_sprite_warnings().is_empty());
    let old = project.join(other);
    let new = project.join("assets/Renamed.png");
    fs::rename(&old, &new).unwrap();
    fs::rename(AssetMeta::sidecar_path(&old), AssetMeta::sidecar_path(&new)).unwrap();
    let index = assets.as_mut().unwrap().as_mut().unwrap();
    assert!(index.flipbook_sources_changed());
    index.refresh().unwrap();
    assert!(!index.flipbook_sources_changed());
    crate::particle_2d_frame::preflight_particle_sprites(&mut renderer, &mut assets, project, [(entity, &system)]).unwrap();
    let recovered = ParticleDrawFrame2D::prepare_preview(order, &system, &samples, &mut renderer, &mut assets, project).unwrap();
    assert_eq!(recovered.frame_indices(entity), Some(indices.as_slice()));
    assert!(renderer.take_particle_sprite_warnings().is_empty());

    let sidecar = AssetMeta::sidecar_path(&new);
    let saved_sidecar = fs::read(&sidecar).unwrap();
    fs::remove_file(&sidecar).unwrap();
    let index = assets.as_mut().unwrap().as_mut().unwrap();
    assert!(index.flipbook_sources_changed());
    index.refresh().unwrap();
    let error = crate::particle_2d_frame::preflight_particle_sprites(&mut renderer, &mut assets, project, [(entity, &system)]).unwrap_err();
    assert_eq!(error.frame_index, Some(1));
    fs::write(&sidecar, saved_sidecar).unwrap();
    let index = assets.as_mut().unwrap().as_mut().unwrap();
    assert!(index.flipbook_sources_changed());
    index.refresh().unwrap();
    crate::particle_2d_frame::preflight_particle_sprites(&mut renderer, &mut assets, project, [(entity, &system)]).unwrap();

    let default_quads = [geometry([1.0; 4])];
    let mut empty_table = ParticleSystem2D::default();
    empty_table.flipbook.enabled = true;
    let mut no_assets = None;
    for _ in 0..2 {
        let result = ParticleDrawFrame2D::prepare_preview(order, &empty_table, &default_quads, &mut renderer, &mut no_assets, project).unwrap();
        assert_eq!(result.frame_indices(entity), None);
        assert_eq!(result.draws().count(), 1);
    }
    assert!(no_assets.is_none());
    let warnings = renderer.take_particle_sprite_warnings();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("EmptyFlipbookTable"));
}
