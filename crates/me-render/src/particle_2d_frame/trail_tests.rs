use super::*;
use crate::{CameraClearFlags, CanvasDraw, ExtractedCamera, ExtractedScene, FrameDebugCaptureInput, FrameDebugTarget, FrameTarget, PixelPerfectCamera2D, SpriteRenderer};
use me_app::App;
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_vfx::{ParticleBurst, ParticleColorKey, ParticlePlugin2D, ParticleSeed, ParticleShape, ParticleSimulationSpace, ParticleTrails2D, initialize_particle_simulation_2d};

const SIZE: [u32; 2] = [320, 180];

fn fixture(sort_mode: ParticleSortMode, blend_mode: ParticleBlendMode, trails: Option<f32>) -> (App, Entity) {
    let dt = 1.0 / 60.0;
    let system = ParticleSystem2D {
        sort_mode, blend_mode, duration: 16.0 * dt, looping: false, rate_per_second: 0.0,
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }, ParticleBurst { time_seconds: dt, count: 1 }],
        seed: ParticleSeed::Fixed(7), shape: ParticleShape::Point, simulation_space: ParticleSimulationSpace::World,
        direction_degrees: [0.0; 2], start_speed: [60.0; 2], lifetime: [8.0 * dt; 2], light_mode: ParticleLightMode2D::Lit,
        color_gradient: vec![ParticleColorKey { t: 2.0 / 8.0, value: [0.0, 1.0, 0.0, 1.0] }, ParticleColorKey { t: 3.0 / 8.0, value: [1.0, 0.0, 0.0, 1.0] }],
        trails: trails.map(|width| ParticleTrails2D { width, max_points_per_particle: 4, min_vertex_distance: 0.0,
            color_gradient: vec![ParticleColorKey { t: 0.0, value: [1.0, 1.0, 1.0, 0.5] }] }),
        ..Default::default()
    };
    let mut app = App::new();
    app.add_plugin(crate::RenderPlugin).add_plugin(ParticlePlugin2D);
    let emitter = app.world.spawn((system, LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    app.world.spawn((SpriteRenderer { order_in_layer: 1, color: [0.0, 0.0, 1.0, 1.0], light_mode: LightMode2D::Unlit, ..Default::default() },
        LocalTransform::from_translation(Vec3::new(0.5, 0.0, 0.0)), WorldTransform::IDENTITY));
    app.tick_edit_only();
    initialize_particle_simulation_2d(&mut app.world).unwrap();
    for _ in 0..4 { app.tick_fixed_once(); }
    (app, emitter)
}

fn entrypoints(app: &App, entity: Entity, renderer: &mut SceneRenderer) -> (ParticleDrawFrame2D, ParticleDrawFrame2D) {
    let extracted = app.world.resource::<ExtractedParticles2D>();
    let order = extracted.emitters()[0].order;
    let simulation = app.world.resource::<ParticleRuntime2D>().simulation();
    let system = app.world.get::<ParticleSystem2D>(entity).unwrap();
    let samples = simulation.quads(entity.to_bits());
    let game = ParticleDrawFrame2D::prepare(extracted, renderer, &mut None, Path::new("."), ParticleSpritePolicy::Player, |_| true).unwrap();
    let preview = ParticleDrawFrame2D::prepare_preview_emitters_with_trails([(order, system, &samples[..], simulation.trails(entity.to_bits()))],
        renderer, &mut None, Path::new(".")).unwrap();
    (game, preview)
}

fn frame(app: &App, particles: ParticleDrawFrame2D, sprite: bool, pixel_camera: bool) -> ExtractedScene {
    let mut scene = ExtractedScene { particle_draws_2d: particles, ..Default::default() };
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::new(0.0, 0.0, 10.0), Vec3::NEG_Z, Vec3::Y, 4.5, 320.0 / 180.0);
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    if sprite { scene.sprites = app.world.resource::<ExtractedScene>().sprites.clone(); }
    if pixel_camera {
        scene.active_camera = Some(Entity::PLACEHOLDER);
        scene.camera.pixel_perfect_2d = Some(PixelPerfectCamera2D { reference_resolution: SIZE, assets_pixels_per_unit: 20 });
    }
    scene
}

fn read(renderer: &mut SceneRenderer, target: &OffscreenCaptureTarget, scene: &ExtractedScene) -> Vec<u8> {
    renderer.render_frame_with_draws(scene, FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format }, CanvasDraw::default());
    target.readback_rgba8(&renderer.gpu).unwrap()
}

fn pixel(rgba: &[u8], x: usize, y: usize) -> [u8; 4] { rgba.as_chunks::<4>().0[y * SIZE[0] as usize + x] }

fn assert_probe(rgba: &[u8], expected: [u8; 4]) {
    let actual = pixel(rgba, 169, 90);
    assert!(actual.into_iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= 1), "{actual:?} != {expected:?}");
}

fn draw_shape(frame: &ParticleDrawFrame2D) -> Vec<(bool, usize, Option<LightMode2D>)> {
    frame.draws().map(|draw| match draw.draw {
        OrderedQuadDraw::Projected(geometry) | OrderedQuadDraw::ProjectedAdditive(geometry) => (true, geometry.len(), draw.light_mode),
        OrderedQuadDraw::Stream(quads) | OrderedQuadDraw::Additive(quads) => (false, quads.len(), draw.light_mode),
        _ => panic!("unexpected particle geometry"),
    }).collect()
}

#[test]
fn particle_ribbon_pt2_07_offscreen_world_and_preview() {
    use ParticleBlendMode::{Additive, Alpha};
    use ParticleSortMode::{OldestFirst, YoungestFirst};
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(Arc::clone(&gpu), target.format);
    let adapter = gpu.adapter.get_info();
    println!("PT2-07 adapter={} backend={:?}", adapter.name, adapter.backend);
    for (sort, blend, expected) in [(OldestFirst, Alpha, [137, 188, 0, 191]), (YoungestFirst, Alpha, [188, 137, 0, 191]),
        (OldestFirst, Additive, [188, 188, 0, 0]), (YoungestFirst, Additive, [188, 188, 0, 0])] {
        let (app, entity) = fixture(sort, blend, Some(0.5));
        let (game, preview) = entrypoints(&app, entity, &mut renderer);
        assert_eq!((game.stats()[0].frame, game.stats()[0].seed, game.stats()[0].quads, game.stats()[0].trail_segments), (4, Some(7), 2, 5));
        assert_eq!(preview.trail_segments(), 5);
        let [first, last] = if sort == OldestFirst { [6, 4] } else { [4, 6] };
        let body = (false, 1, Some(LightMode2D::Lit));
        let ribbon = |count| (true, count, Some(LightMode2D::Unlit));
        assert_eq!(draw_shape(&game), [ribbon(first), body, ribbon(last), body]);
        assert_eq!(draw_shape(&game), draw_shape(&preview));
        assert!(game.draws().all(|draw| draw.order == app.world.resource::<ExtractedParticles2D>().emitters()[0].order));

        let world_scene = frame(&app, game.clone(), false, false);
        let world_pixels = read(&mut renderer, &target, &world_scene);
        let preview_pixels = read(&mut renderer, &target, &frame(&app, preview, false, false));
        assert_probe(&world_pixels, expected);
        assert!(world_pixels == preview_pixels, "world and preview targets differ");
        let capture = renderer.capture_frame_debug(FrameDebugCaptureInput { target: FrameDebugTarget::GameView, size: SIZE, format: target.format,
            scene: &world_scene, canvas: CanvasDraw::default(), overlay: None }, None).unwrap();
        let report = capture.report();
        let [first_ordinal, last_ordinal] = if sort == OldestFirst { [0, 1] } else { [1, 0] };
        let actual = report.particle_2d_order.iter().map(|row| {
            let event = report.events.iter().find(|event| event.event_id == row.event_id).unwrap();
            let source = event.quad_sources.iter().find(|source| source.instances == row.instances).unwrap();
            assert_eq!(source.world_sort_path.last().unwrap().kind, crate::World2dStepKind::Particle);
            (row.ordinal, source.kind.as_str())
        }).collect::<Vec<_>>();
        let expected_order = std::iter::repeat_n((first_ordinal, "Trail"), first).chain([(first_ordinal, "Solid")])
            .chain(std::iter::repeat_n((last_ordinal, "Trail"), last)).chain([(last_ordinal, "Solid")]).collect::<Vec<_>>();
        assert_eq!(actual, expected_order);
        println!("PT2-07 F4 seed=7 {sort:?} {blend:?} probe={:?} quads=2 segments=5 preview=equal", pixel(&world_pixels, 169, 90));
        if sort == OldestFirst && blend == Alpha {
            let mut scene = frame(&app, game.clone(), true, false);
            assert_probe(&read(&mut renderer, &target, &scene), [0, 0, 255, 255]);
            scene.sprites[0].sort_key.1 = -1;
            assert_probe(&read(&mut renderer, &target, &scene), [137, 188, 137, 255]);
            assert_probe(&read(&mut renderer, &target, &frame(&app, game, false, true)), expected);

            let extracted = &app.world.resource::<ExtractedParticles2D>().emitters()[0];
            let simulation = app.world.resource::<ParticleRuntime2D>().simulation();
            let system = app.world.get::<ParticleSystem2D>(entity).unwrap();
            let mut samples = extracted.quads.clone();
            samples[0].edge_x = Vec3::ZERO;
            let culled = ParticleDrawFrame2D::prepare_preview_emitters_with_trails([(extracted.order, system, &samples[..], simulation.trails(entity.to_bits()))],
                &mut renderer, &mut None, Path::new(".")).unwrap();
            assert_eq!(draw_shape(&culled), [ribbon(10), body]);
            assert_probe(&read(&mut renderer, &target, &frame(&app, culled, false, false)), expected);
        }
    }

    for width in [None, Some(0.0)] {
        let (app, entity) = fixture(OldestFirst, Alpha, width);
        let (game, preview) = entrypoints(&app, entity, &mut renderer);
        let extracted = &app.world.resource::<ExtractedParticles2D>().emitters()[0];
        let system = app.world.get::<ParticleSystem2D>(entity).unwrap();
        let legacy = ParticleDrawFrame2D::prepare_preview(extracted.order, system, &extracted.quads, &mut renderer, &mut None, Path::new(".")).unwrap();
        assert_eq!((game.stats()[0].quads, game.stats()[0].trail_segments, preview.trail_segments()), (2, 0, 0));
        assert_eq!(draw_shape(&game), [(false, 2, Some(LightMode2D::Lit))]);
        assert_eq!(draw_shape(&game), draw_shape(&legacy));
        let legacy_pixels = read(&mut renderer, &target, &frame(&app, legacy, false, false));
        let scene = frame(&app, preview, false, false);
        let draws = renderer.render_frame_with_draws(&scene, FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format }, CanvasDraw::default());
        assert_eq!((draws.world.quads, draws.world.batches), (2, 1));
        assert!(legacy_pixels == target.readback_rgba8(&gpu).unwrap());
        assert_probe(&legacy_pixels, [0; 4]);
    }
}
