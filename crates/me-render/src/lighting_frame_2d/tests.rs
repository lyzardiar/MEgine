use super::*;
use crate::{Camera3D, CameraClearFlags, CameraProjection, CanvasDraw, CanvasOverlay, ExtractedScene, FrameTarget, FrameDebugCaptureInput, FrameDebugPreviewOptions, FrameDebugTarget, World2dDraw, World2dDrawKind, World2dOrder, Light2D, Light2DKind, LightMode2D, PixelPerfectCamera2D, RenderPlugin, SceneRenderer, ShadowCaster2D, ShadowShape2D, SortingLayerMask2D, SpriteRenderer};
use me_app::{App, CorePlugin};
use me_asset::{CookedTexture, CookedTextureFormat, SpriteKey, cooker::MipSlice};
use me_base::{SpriteDrawMode, Vec2};
use me_ecs::{HierarchyOrder, LocalTransform, ParentEntity, SceneActive, WorldTransform};
use me_gpu::{LIGHTMAP_2D_PASS, LightMap2DEvent, LightMap2DEventKind, LightMap2DObserver, LightMap2DPassInfo};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedPrimitive, OrderedQuadDraw, QuadBlend, QuadFilter, wgpu};

fn layers(names: &[&str]) -> SortingLayerMask2D {
    SortingLayerMask2D::Layers(names.iter().map(|name| (*name).into()).collect())
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app
}

#[test]
fn lighting_2d_extraction_checks_activation_order_and_invalid_authoring() {
    let mut app = app();
    let hidden = app.world.spawn((SceneActive(false), LocalTransform::default())).id();
    let a = app.world.spawn((Light2D { kind: Light2DKind::Global, color: [0.5; 3], target_sorting_layers: layers(&["Gmaeplay"]), ..Default::default() }, HierarchyOrder(5))).id();
    let b = app.world.spawn((Light2D { intensity: 0.0, outer_radius: 0.0, inner_radius: 0.0, ..Default::default() }, HierarchyOrder(2))).id();
    app.world.spawn((Light2D::default(), ParentEntity(hidden), HierarchyOrder(0)));
    app.world.spawn(Light2D { inner_radius: 9.0, ..Default::default() });
    app.world.spawn(Light2D { intensity: f32::NAN, ..Default::default() });
    app.world.spawn((Light2D::default(), LocalTransform::from_translation(Vec3::new(f32::NAN, 0.0, 0.0))));
    app.world.spawn(ShadowCaster2D { shape: ShadowShape2D::TilemapSolidCells, ..Default::default() });
    app.world.spawn(ShadowCaster2D { shape: ShadowShape2D::SpriteBounds, ..Default::default() });
    app.world.spawn(ShadowCaster2D { shape: ShadowShape2D::Polygon { vertices: vec![[0.0, 0.0], [1.0, 1.0], [0.0, 1.0], [1.0, 0.0]] }, ..Default::default() });
    app.tick(0.0);

    let extracted = &app.world.resource::<ExtractedScene>().lighting_2d;
    assert_eq!(extracted.active_lights(), 2);
    assert_eq!(extracted.lights.iter().map(|light| light.entity).collect::<Vec<_>>(), [b, a]);
    assert!(extracted.lights[0].point.is_none());
    assert_eq!(extracted.lights[1].layers, 0);
    assert!((extracted.lights[1].radiance[0] - 0.214_041).abs() < 1e-6);
    assert!(extracted.casters.is_empty());

    app.world.get_mut::<Light2D>(a).unwrap().enabled = false;
    app.world.get_mut::<Light2D>(b).unwrap().enabled = false;
    app.tick(0.0);
    assert_eq!(app.world.resource::<ExtractedScene>().lighting_2d.active_lights(), 0);
}

#[test]
fn lighting_2d_visible_quad_and_resolved_bounds_use_actual_geometry() {
    assert!(quad_visible(Mat4::IDENTITY, Vec3::new(-4.0, -4.0, 0.5), [Vec3::X * 8.0, Vec3::Y * 8.0]));
    assert!(!quad_visible(Mat4::IDENTITY, Vec3::new(4.0, 4.0, 0.5), [Vec3::X, Vec3::Y]));
    assert!(!quad_visible(Mat4::IDENTITY, Vec3::new(0.0, 0.0, -0.5), [Vec3::X, Vec3::Y]));
    assert!(!quad_visible(Mat4::IDENTITY, Vec3::ZERO, [Vec3::X, Vec3::Z]));
    assert!(!quad_visible(Mat4::IDENTITY, Vec3::new(0.0, 2.5, 0.5), [Vec3::new(1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)]));

    let texture = SpriteTexture { texture_size: [128; 2], rect_px: [48, 72, 16, 32], pixels_per_unit: 16.0, pivot: [0.25, 0.75], ..Default::default() };
    assert_eq!(texture.local_bounds(SpriteDrawMode::Simple, Some([4.0; 2])), [Vec2::new(-0.25, -1.5), Vec2::new(0.75, 0.5)]);
    for mode in [SpriteDrawMode::Sliced, SpriteDrawMode::Tiled] {
        assert_eq!(texture.local_bounds(mode, Some([4.0; 2])), [Vec2::new(-1.0, -3.0), Vec2::new(3.0, 1.0)]);
        assert_eq!(texture.local_bounds(mode, Some([f32::NAN; 2])), texture.local_bounds(SpriteDrawMode::Simple, None));
    }
}

#[test]
fn lighting_2d_shadow_bounds_follow_resolved_slice_flip_stretch_and_recovery() {
    use crate::extract_lighting_2d::LightingIssue;
    let mut app = app();
    let guid = AssetGuid::from_hash(b"caster fixture");
    let entity = app.world.spawn((
        SpriteRenderer {
            sprite_guid: Some(guid), sprite_slice_id: 3, draw_mode: SpriteDrawMode::Tiled,
            size: Some([4.0, 8.0]), flip_x: true, flip_y: true, ..Default::default()
        },
        ShadowCaster2D { shape: ShadowShape2D::SpriteBounds, self_shadows: true, ..Default::default() },
        LocalTransform::from_translation(Vec3::new(2.0, 3.0, 0.0)),
    )).id();
    let texture = SpriteTexture { texture_size: [16; 2], rect_px: [0, 0, 16, 16], pivot: [0.25, 0.75], ..Default::default() };
    let mut textures = HashMap::from([((guid, 2), texture)]);
    let bounds = |app: &App, textures: &HashMap<(AssetGuid, u32), SpriteTexture>| {
        let scene = app.world.resource::<ExtractedScene>();
        let caster = &scene.lighting_2d.casters[0];
        assert!(caster.self_shadows);
        let sprites = HashMap::from([(entity, &scene.sprites[0])]);
        match caster.geometry(&sprites, textures, None) {
            Ok(Some(CasterGeometry::Polygon(polygon))) => Ok(polygon.bounds()),
            Err(issue) => Err(issue),
            _ => panic!("expected rectangular shadow geometry"),
        }
    };
    app.tick(0.0);
    assert_eq!(bounds(&app, &textures), Err(LightingIssue::SpriteGeometry));
    textures.insert((guid, 3), texture);
    let expected = Ok([Vec2::new(1.0, -3.0), Vec2::new(5.0, 5.0)]);
    assert_eq!(bounds(&app, &textures), expected);
    app.world.get_mut::<SpriteRenderer>(entity).unwrap().size = Some([0.0, 8.0]);
    app.tick(0.0);
    assert_eq!(bounds(&app, &textures), Err(LightingIssue::SpriteGeometry));
    app.world.get_mut::<SpriteRenderer>(entity).unwrap().size = Some([4.0, 8.0]);
    app.tick(0.0);
    for shape in [
        ShadowShape2D::SpriteBounds,
        ShadowShape2D::Rect { size: [4.0, 8.0], offset: [1.0, -2.0] },
        ShadowShape2D::Polygon { vertices: vec![[-1.0, -6.0], [3.0, -6.0], [3.0, 2.0], [-1.0, 2.0]] },
    ] {
        app.world.get_mut::<ShadowCaster2D>(entity).unwrap().shape = shape;
        app.tick(0.0);
        assert_eq!(bounds(&app, &textures), expected);
    }
}

#[derive(Default)]
struct Observer {
    slices: Vec<(u32, [u32; 2])>,
    draws: Vec<&'static str>,
    stop_on_draw: bool,
}
impl LightMap2DObserver for Observer {
    fn begin_pass(&mut self, pass: &LightMap2DPassInfo<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        assert_eq!(pass.color.texture().format(), wgpu::TextureFormat::Rgba16Float);
        let size = pass.color.texture().size();
        self.slices.push((pass.slice, [size.width, size.height]));
        None
    }
    fn event(&mut self, event: LightMap2DEvent) -> bool {
        if event.kind == LightMap2DEventKind::Clear { return false; }
        self.draws.push(event.kind.label());
        self.stop_on_draw
    }
    fn end_pass(&mut self, _: &GpuDevice, _: &mut wgpu::CommandEncoder, _: &LightMap2DPassInfo<'_>) {}
}

fn capture(renderer: &mut SceneRenderer, gpu: &GpuDevice, scene: &ExtractedScene, [w, h]: [u32; 2], preview: Lighting2DPreview, observer: &mut Observer) -> (Vec<u8>, crate::Frame2dStats) {
    let target = OffscreenCaptureTarget::new(gpu, w, h);
    let hud = [OrderedPrimitive::Quad(OrderedQuad::solid([16.0, 16.0, 48.0, 24.0], [0.0, 1.0, 0.0, 1.0], 0.0, None))];
    let stats = renderer.render_frame_with_draws_lighting(scene, FrameTarget { color: &target.view, depth: None, size: [w, h], format: target.format },
        CanvasDraw { primitives: &hud, glyph_atlas: None }, preview, Some(observer));
    (target.readback_rgba8(gpu).unwrap(), stats)
}

fn pixel(data: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    data[(y * width + x) * 4..][..4].try_into().unwrap()
}

fn quad(app: &mut App, layer: &str, at: [f32; 2], size: [f32; 2], color: [f32; 4]) -> Entity {
    app.world.spawn((SpriteRenderer { sorting_layer: layer.into(), size: Some(size), draw_mode: SpriteDrawMode::Sliced, color, ..Default::default() },
        LocalTransform::from_translation(Vec2::from_array(at).extend(0.0)))).id()
}

#[test]
fn lighting_2d_rendered_lighting_respects_shadows_layers_preview_and_reference_camera() {
    let mut app = app();
    let camera = app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
        orthographic_size: 5.625, clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default() }, LocalTransform::from_translation(Vec3::Z * 10.0), WorldTransform::default())).id();
    let global = app.world.spawn(Light2D { kind: Light2DKind::Global, intensity: 0.25, target_sorting_layers: layers(&["Background", "Gameplay"]), ..Default::default() }).id();
    let torch = app.world.spawn((Light2D { intensity: 0.75, inner_radius: 5.0, outer_radius: 7.0, target_sorting_layers: layers(&["Gameplay"]), ..Default::default() },
        LocalTransform::from_translation(Vec3::new(-4.0, 0.0, 0.0)))).id();
    quad(&mut app, "Background", [0.0, 3.0], [16.0, 2.0], [1.0; 4]);
    quad(&mut app, "Gameplay", [0.0, 0.0], [16.0, 3.0], [1.0; 4]);
    quad(&mut app, "Foreground", [-5.5, 0.5], [1.0; 2], [1.0; 4]);
    let glow = quad(&mut app, "Foreground", [6.0, 3.0], [1.0; 2], [1.0, 0.0, 1.0, 1.0]);
    app.world.get_mut::<SpriteRenderer>(glow).unwrap().light_mode = LightMode2D::Unlit;
    quad(&mut app, "Overlay2D", [20.0, 0.0], [1.0; 2], [1.0; 4]);
    let wall = quad(&mut app, "Gameplay", [-1.5, 0.0], [1.0, 2.0], [1.0, 0.0, 0.0, 1.0]);
    let white = AssetGuid::from_hash(b"lighting test atlas white");
    let cutout = AssetGuid::from_hash(b"lighting test atlas cutout");
    {
        let mut sprite = app.world.get_mut::<SpriteRenderer>(wall).unwrap();
        sprite.order_in_layer = 2;
        sprite.sprite_guid = Some(white);
        sprite.sprite_slice_id = 1;
    }
    let badge = quad(&mut app, "Gameplay", [-4.0, -2.5], [1.0; 2], [1.0; 4]);
    {
        let mut sprite = app.world.get_mut::<SpriteRenderer>(badge).unwrap();
        sprite.draw_mode = SpriteDrawMode::Simple;
        sprite.sprite_guid = Some(cutout);
        sprite.sprite_slice_id = 2;
    }
    app.world.entity_mut(wall).insert(ShadowCaster2D { shape: ShadowShape2D::SpriteBounds, target_sorting_layers: layers(&["Gameplay"]), ..Default::default() });
    app.tick(0.0);

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut page_data = Vec::new();
    for y in 0..16 {
        for x in 0..32 {
            page_data.extend_from_slice(&if x < 16 { [255; 4] } else if (20..28).contains(&x) && (4..12).contains(&y) { [0, 255, 255, 255] } else { [0; 4] });
        }
    }
    let page = renderer.upload_sprite_page(None, &CookedTexture { width: 32, height: 16, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 32, height: 16, offset: 0, byte_len: page_data.len() as u32 }], data: page_data }).unwrap();
    for (guid, slice_id, x) in [(white, 1, 0), (cutout, 2, 16)] {
        renderer.bind_sprite_asset(crate::sprite_assets::LoadedSprite { key: SpriteKey { guid, slice_id },
            texture: SpriteTexture { texture: page.texture, texture_size: page.size, rect_px: [x, 0, 16, 16], pixels_per_unit: 16.0,
                border: [4.0; 4], filter: QuadFilter::Nearest, ..Default::default() } });
    }

    let mut observer = Observer::default();
    let scene = app.world.resource::<ExtractedScene>();
    assert_eq!(scene.active_camera, Some(camera));
    let (main, stats) = capture(&mut renderer, &gpu, scene, [320, 180], Lighting2DPreview::Enabled, &mut observer);
    assert_eq!(stats.lighting.lightmap_slices, 3);
    assert_eq!(observer.slices, [(0, [320, 180]), (1, [320, 180]), (2, [320, 180])]);
    assert_eq!(observer.draws, [LightMap2DEventKind::ShadowStencil.label(), LightMap2DEventKind::Accumulate.label()]);
    for ((x, y), expected) in [((96, 42), [137; 3]), ((96, 90), [255; 3]), ((136, 90), [255, 0, 0]), ((160, 90), [137; 3]),
        ((224, 90), [137; 3]), ((96, 130), [0, 255, 255]), ((90, 124), [0; 3]), ((72, 82), [0; 3]), ((256, 42), [255, 0, 255]), ((40, 28), [0, 255, 0])]
    {
        assert_eq!(pixel(&main, 320, x, y)[..3], expected, "{x}, {y}");
    }

    let debug_input = |target| FrameDebugCaptureInput { target, size: [320, 180], format: wgpu::TextureFormat::Rgba8UnormSrgb,
        scene, canvas: CanvasDraw::default(), overlay: None };
    let mut capture_report = renderer.capture_frame_debug(debug_input(FrameDebugTarget::GameView), None).unwrap();
    let report = capture_report.report();
    let light_pass = report.passes.iter().find(|pass| pass.pass_label == LIGHTMAP_2D_PASS).unwrap();
    let color = light_pass.color_target.as_ref().unwrap();
    assert_eq!((color.format.as_str(), color.size, color.array_layer), ("Rgba16Float", [320, 180], Some(0)));
    let stencil = light_pass.stencil_target.as_ref().unwrap();
    assert_eq!((stencil.format.as_str(), stencil.clear, stencil.stored), ("Depth24PlusStencil8", Some(0), false));
    let stamp = report.events.iter().find(|event| event.stage_tag == LightMap2DEventKind::ShadowStencil.label()).unwrap().event_id;
    assert!(report.events.iter().any(|event| event.stage_tag == LightMap2DEventKind::Accumulate.label()));
    let sprites = report.passes.iter().find(|pass| pass.pass_label == "world_sprites_2d").unwrap();
    assert!(sprites.reads.iter().any(|read| read == "lightmap_2d array"));
    renderer.replay_frame_debug(&mut capture_report, None, stamp, FrameDebugPreviewOptions::default()).unwrap();
    let disabled_report = renderer.capture_frame_debug_with_lighting(debug_input(FrameDebugTarget::SceneView), None, Lighting2DPreview::Scene { enabled: false }).unwrap();
    assert!(disabled_report.report().passes.iter().all(|pass| pass.pass_label != LIGHTMAP_2D_PASS));

    let mut stopped = Observer { stop_on_draw: true, ..Default::default() };
    let (_, replay) = capture(&mut renderer, &gpu, scene, [320, 180], Lighting2DPreview::Enabled, &mut stopped);
    assert_eq!(stopped.draws, [LightMap2DEventKind::ShadowStencil.label()]);
    assert_eq!(replay.world.quads, 0);
    assert_eq!(replay.overlay.quads, 0);

    let mut off_observer = Observer::default();
    let (preview, stats) = capture(&mut renderer, &gpu, scene, [320, 180], Lighting2DPreview::Scene { enabled: false }, &mut off_observer);
    assert_eq!(stats.lighting.active_lights, 2);
    assert_eq!(stats.lighting.lightmap_slices, 0);
    assert!(off_observer.slices.is_empty());
    assert_eq!(pixel(&preview, 320, 160, 90), [255; 4]);
    let (game, _) = capture(&mut renderer, &gpu, scene, [320, 180], Lighting2DPreview::Enabled, &mut Observer::default());
    assert_eq!(game, main);
    let mut unlit = scene.clone();
    for sprite in &mut unlit.sprites { sprite.light_mode = LightMode2D::Unlit; }
    let mut observer = Observer::default();
    let (unlit, stats) = capture(&mut renderer, &gpu, &unlit, [320, 180], Lighting2DPreview::Enabled, &mut observer);
    assert_eq!(unlit, preview);
    assert_eq!(stats.lighting.active_lights, 2);
    assert!(observer.slices.is_empty());

    let mut missing = scene.clone();
    missing.sprites.iter_mut().find(|s| s.entity == wall).unwrap().missing_texture = true;
    let (missing_lit, _) = capture(&mut renderer, &gpu, &missing, [320, 180], Lighting2DPreview::Enabled, &mut Observer::default());
    assert_eq!(pixel(&missing_lit, 320, 160, 90), [255; 4], "stale atlas slot cannot cast a shadow for a missing sprite");
    let hud = [OrderedQuad::solid([16.0, 16.0, 48.0, 24.0], [0.0, 1.0, 0.0, 1.0], 0.0, None)];
    let (legacy, _) = renderer.render_headless_capture_with_canvas(scene, 320, 180, CanvasOverlay { quads: &hud, glyph_atlas: None }).unwrap();
    assert_eq!(legacy, main);

    app.world.get_mut::<ShadowCaster2D>(wall).unwrap().self_shadows = true;
    app.tick(0.0);
    let (self_shadow, _) = capture(&mut renderer, &gpu, app.world.resource::<ExtractedScene>(), [320, 180], Lighting2DPreview::Enabled, &mut Observer::default());
    assert_eq!(pixel(&self_shadow, 320, 136, 90), [137, 0, 0, 255]);
    for shape in [
        ShadowShape2D::Rect { size: [1.0, 2.0], offset: [0.0; 2] },
        ShadowShape2D::Polygon { vertices: vec![[-0.5, -1.0], [0.5, -1.0], [0.5, 1.0], [-0.5, 1.0]] },
    ] {
        *app.world.get_mut::<ShadowCaster2D>(wall).unwrap() = ShadowCaster2D { shape, target_sorting_layers: layers(&["Gameplay"]), ..Default::default() };
        app.tick(0.0);
        let (with_shape, _) = capture(&mut renderer, &gpu, app.world.resource::<ExtractedScene>(), [320, 180], Lighting2DPreview::Enabled, &mut Observer::default());
        assert_eq!(with_shape, main);
    }
    app.world.get_mut::<ShadowCaster2D>(wall).unwrap().shape = ShadowShape2D::SpriteBounds;
    app.world.get_mut::<LocalTransform>(wall).unwrap().translation = [-1.5, 3.0, 0.0];
    app.tick(0.0);
    let (moved, _) = capture(&mut renderer, &gpu, app.world.resource::<ExtractedScene>(), [320, 180], Lighting2DPreview::Enabled, &mut Observer::default());
    assert_eq!(pixel(&moved, 320, 160, 90), [255; 4]);
    app.world.get_mut::<LocalTransform>(wall).unwrap().translation = [-1.5, 0.0, 0.0];

    for (size, scale, offset) in [([1280, 720], 4, [0, 0]), ([1024, 768], 3, [32, 114])] {
        app.world.get_mut::<Camera3D>(camera).unwrap().pixel_perfect_2d = Some(PixelPerfectCamera2D { reference_resolution: [320, 180], assets_pixels_per_unit: 16 });
        app.tick(0.0);
        let mut observer = Observer::default();
        let (scaled, _) = capture(&mut renderer, &gpu, app.world.resource::<ExtractedScene>(), size, Lighting2DPreview::Enabled, &mut observer);
        assert!(observer.slices.iter().all(|(_, size)| *size == [320, 180]));
        let w = size[0] as usize;
        for y in 62..78 {
            for x in 144..160 {
                for dy in 0..scale {
                    for dx in 0..scale {
                        assert_eq!(pixel(&scaled, w, offset[0] + scale * x + dx, offset[1] + scale * y + dy), pixel(&main, 320, x, y));
                    }
                }
            }
        }
        assert_eq!(pixel(&scaled, w, 40, 28), [0, 255, 0, 255]);
        if scale == 3 { assert_eq!(pixel(&scaled, w, 900, 20), [0, 0, 0, 255]); }
    }
    app.world.get_mut::<Camera3D>(camera).unwrap().pixel_perfect_2d = None;

    app.world.get_mut::<Light2D>(global).unwrap().target_sorting_layers = SortingLayerMask2D::All;
    app.world.get_mut::<Light2D>(torch).unwrap().enabled = false;
    app.world.get_mut::<ShadowCaster2D>(wall).unwrap().enabled = false;
    app.tick(0.0);
    let (_, merged) = capture(&mut renderer, &gpu, app.world.resource::<ExtractedScene>(), [320, 180], Lighting2DPreview::Enabled, &mut Observer::default());
    assert_eq!(merged.lighting.lightmap_slices, 1);

    {
        let mut light = app.world.get_mut::<Light2D>(global).unwrap();
        light.target_sorting_layers = layers(&["Gmaeplay"]);
        light.intensity = 0.0;
    }
    app.tick(0.0);
    let (dark, stats) = capture(&mut renderer, &gpu, app.world.resource::<ExtractedScene>(), [320, 180], Lighting2DPreview::Enabled, &mut Observer::default());
    assert_eq!(stats.lighting.active_lights, 1);
    assert_eq!(stats.lighting.lightmap_slices, 1);
    assert!(!stats.lighting.targets_layer("Default"));
    assert_eq!(pixel(&dark, 320, 96, 90), [0, 0, 0, 255]);

    let external_entity = app.world.spawn(LightMode2D::Lit).id();
    let always_unlit = app.world.spawn_empty().id();
    app.tick(0.0);
    let left = [OrderedQuad::world_solid([-7.0, -3.0, 0.0], [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]], [1.0; 4])];
    let right = [OrderedQuad::world_solid([-5.0, -3.0, 0.0], [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]], [1.0; 4])];
    let external = [
        World2dDraw::new(World2dOrder::new((100, 0, 0, 0), external_entity, World2dDrawKind::Particle), OrderedQuadDraw::stream(&left, QuadBlend::Additive)),
        World2dDraw::new(World2dOrder::new((100, 0, 0, 0), always_unlit, World2dDrawKind::Particle), OrderedQuadDraw::stream(&right, QuadBlend::Alpha)),
    ];
    let output = OffscreenCaptureTarget::new(&gpu, 320, 180);
    let composed = renderer.render_frame_with_world_draws_lighting(app.world.resource::<ExtractedScene>(),
        FrameTarget { color: &output.view, depth: None, size: [320, 180], format: output.format }, CanvasDraw::default(),
        &external, Lighting2DPreview::Enabled);
    let pixels = output.readback_rgba8(&gpu).unwrap();
    assert_eq!(composed.lighting.lightmap_slices, 1);
    assert_eq!(pixel(&pixels, 320, 56, 146), [0, 0, 0, 255]);
    assert_eq!(pixel(&pixels, 320, 88, 146), [255; 4]);

    app.world.get_mut::<Light2D>(global).unwrap().enabled = false;
    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>();
    let mut observer = Observer::default();
    let (off, stats) = capture(&mut renderer, &gpu, scene, [320, 180], Lighting2DPreview::Enabled, &mut observer);
    assert!(observer.slices.is_empty());
    assert!(stats.lighting.zero_light_passthrough());
    assert_eq!(off, preview);
    let (legacy, _) = renderer.render_headless_capture_with_canvas(scene, 320, 180, CanvasOverlay { quads: &hud, glyph_atlas: None }).unwrap();
    assert_eq!(legacy, off);
    let zero_report = renderer.capture_frame_debug(FrameDebugCaptureInput { target: FrameDebugTarget::GameView, scene,
        size: [320, 180], format: wgpu::TextureFormat::Rgba8UnormSrgb, canvas: CanvasDraw::default(), overlay: None }, None).unwrap();
    assert!(zero_report.report().passes.iter().all(|pass| pass.pass_label != LIGHTMAP_2D_PASS));
}

#[test]
fn lighting_2d_signatures_merge_only_matching_visible_layers_and_casters() {
    let mut app = app();
    app.world.spawn(Light2D { inner_radius: 0.25, outer_radius: 3.0, ..Default::default() });
    app.world.spawn((ShadowCaster2D { target_sorting_layers: layers(&["Default"]), ..Default::default() },
        LocalTransform::from_translation(Vec3::X)));
    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>();
    let mut diagnostics = LightingDiagnostics2D::default();
    let lighting = &scene.lighting_2d;
    let visible = sorting_layer_bit("Default") | sorting_layer_bit("Gameplay") | sorting_layer_bit("Foreground");
    let plan = LightingPlan2D::build(lighting, &[], &HashMap::new(), None, visible, &mut diagnostics);
    assert_eq!(plan.slices.len(), 2);
    assert_eq!(plan.slice(0), Some(0));
    assert_eq!(plan.slice(100), Some(1));
    assert_eq!(plan.slice(200), Some(1));
    assert_eq!(plan.slice(300), None);
    assert!(matches!(plan.slices[0].points[0].shadow, PointShadow::Triangles(_)));
    assert!(matches!(plan.slices[1].points[0].shadow, PointShadow::None));

    for (index, (name, _)) in SORTING_LAYERS_2D.iter().enumerate() {
        app.world.spawn(Light2D { kind: Light2DKind::Global, intensity: index as f32 + 1.0, target_sorting_layers: layers(&[name]), ..Default::default() });
    }
    app.tick(0.0);
    let lighting = &app.world.resource::<ExtractedScene>().lighting_2d;
    let plan = LightingPlan2D::build(lighting, &[], &HashMap::new(), None, SortingLayerMask2D::All.bits(), &mut diagnostics);
    assert_eq!(plan.slices.len(), 5);
    assert!(SORTING_LAYERS_2D.iter().enumerate().all(|(index, (_, rank))| plan.slice(*rank) == Some(index as u8)));
}

#[test]
fn lighting_2d_extracts_world_xy_and_rejects_degenerate_caster_transforms() {
    let mut app = app();
    app.world.spawn((Light2D::default(), LocalTransform { translation: [2.0, 3.0, 99.0], scale: [2.0, 3.0, 8.0], ..Default::default() }));
    app.world.spawn((ShadowCaster2D::default(), LocalTransform { scale: [0.0, 3.0, 1.0], ..Default::default() }));
    app.tick(0.0);
    let lighting = &app.world.resource::<ExtractedScene>().lighting_2d;
    let point = lighting.lights[0].point.unwrap();
    assert_eq!((point.position, point.inner_radius, point.outer_radius), (Vec2::new(2.0, 3.0), 1.5, 15.0));
    assert!(lighting.casters.is_empty());
}

#[test]
fn lighting_2d_solid_cell_producer_publishes_revisioned_world_contours() {
    use crate::TilemapShadowOutlines2D;
    use me_ecs::tilemap::Tilemap;

    let mut app = app();
    app.world.spawn(Light2D::default());
    let caster = app.world.spawn((Tilemap::default(), ShadowCaster2D { shape: ShadowShape2D::TilemapSolidCells, ..Default::default() })).id();
    let mut outlines = TilemapShadowOutlines2D::default();
    let geometry = || me_base::shadow_2d::ShadowContours2D::new(
        vec![vec![Vec2::new(1.0, -1.0), Vec2::new(2.0, -1.0), Vec2::new(2.0, 1.0), Vec2::new(1.0, 1.0)]], vec![]);
    outlines.update([([0, 0], 1)].into_iter(), geometry);
    outlines.update([([0, 0], 1)].into_iter(), || panic!("matching revision must reuse geometry"));
    app.world.entity_mut(caster).insert(outlines);
    app.tick(0.0);
    let mut diagnostics = LightingDiagnostics2D::default();
    let lighting = &app.world.resource::<ExtractedScene>().lighting_2d;
    let plan = LightingPlan2D::build(lighting, &[], &HashMap::new(), None, rank_bit(0), &mut diagnostics);
    assert!(matches!(plan.slices[0].points[0].shadow, PointShadow::Triangles(_)));

    app.world.get_mut::<TilemapShadowOutlines2D>(caster).unwrap().update(std::iter::empty(), || panic!("no live contours"));
    app.tick(0.0);
    let lighting = &app.world.resource::<ExtractedScene>().lighting_2d;
    let plan = LightingPlan2D::build(lighting, &[], &HashMap::new(), None, rank_bit(0), &mut diagnostics);
    assert!(matches!(plan.slices[0].points[0].shadow, PointShadow::None));
}
