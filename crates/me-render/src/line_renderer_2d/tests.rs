use super::*;
use crate::{Camera3D, CameraClearFlags, CameraProjection, CanvasDraw, ExtractedScene, FrameDebugCaptureInput, FrameDebugTarget, FrameTarget, LightMode2D,
    RenderPlugin, SceneRenderer, SortingGroup, SpriteRenderer, World2dStepKind};
use me_app::{App, CorePlugin};
use me_asset::{CookedTexture, CookedTextureFormat, SpriteKey, cooker::MipSlice};
use me_base::{AssetGuid, Vec3};
use me_ecs::{ParentEntity, SceneActive};
use me_ecs::tilemap::{CellCoord, Grid2D, TileRef, Tilemap};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, QuadFilter};
use std::sync::Arc;

const SIZE: [u32; 2] = [256; 2];
const RED: [u8; 4] = [255, 0, 0, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

fn line(points: &[[f32; 2]]) -> LineRenderer2D {
    LineRenderer2D { points: points.to_vec(), width: 0.5, color: [1.0, 0.0, 0.0, 1.0], ..Default::default() }
}

#[test]
fn line_renderer_2d_geometry_lr01_to_lr03() {
    let mut stroke = line(&[[-4.0, 0.0], [0.0, 0.0], [0.0, 4.0]]);
    assert_eq!(stroke.geometry().unwrap().edge_count, 2);
    stroke.closed = true;
    let reference = stroke.geometry().unwrap();
    assert_eq!(reference.edge_count, 3);
    stroke.points = vec![[-4.0, 0.0], [-4.0, 0.0], [-3.999999, 0.0], [0.0, 0.0], [0.0, 4.0], [-4.0, 0.0]];
    let dedup = stroke.geometry().unwrap();
    assert_eq!(dedup.triangles, reference.triangles);
    assert_eq!(dedup.beveled_joins.iter().map(|join| join.author_index).collect::<Vec<_>>(), [0, 4]);
    assert_eq!(stroke.points.len(), 6);
    stroke.points = vec![[0.0, 0.0], [1.0, 0.0], [0.0, 0.0], [1.0, 0.0]];
    assert!(stroke.geometry().unwrap().triangles.is_empty());
    // The first and third retained positions are close, but later points can still form a valid closed path.
    stroke.points.extend([[1.0, 1.0], [0.0, 0.0]]);
    assert_eq!(stroke.geometry().unwrap().edge_count, 5);

    let sharp = line(&[[-4.0, 0.0], [-4.0, 0.0], [0.0, 0.0], [-4.0, 1.0]]).geometry().unwrap();
    assert_eq!(sharp.edge_count, 2);
    assert_eq!(sharp.beveled_joins.len(), 1);
    assert_eq!(sharp.beveled_joins[0].author_index, 2);
    assert!(sharp.beveled_joins[0].vertices.iter().all(|p| p.length() <= 0.50001));
    assert!(sharp.triangles.iter().all(|[a, b, c]| a.is_finite() && b.is_finite() && c.is_finite() && (*b - *a).perp_dot(*c - *a) != 0.0));

    for points in [vec![], vec![[1.0, 0.0]], vec![[0.0, 0.0], [1.0, 0.0]]] {
        let closed = LineRenderer2D { closed: true, ..line(&points) };
        assert!(closed.geometry().unwrap().triangles.is_empty());
        assert_eq!(line(&points).geometry().unwrap().edge_count, points.len().saturating_sub(1));
    }
    for points in [[[-1.0, 0.0], [0.0, 0.0], [1.0, 0.0]], [[-1.0, 0.0], [0.0, 0.0], [-1.0, 0.0]]] {
        let geometry = line(&points).geometry().unwrap();
        assert_eq!((geometry.edge_count, geometry.triangles.len()), (2, 4));
        assert!(geometry.beveled_joins.is_empty());
        for y in [-0.25, 0.25] {
            assert!(geometry.triangles.iter().take(2).flatten().any(|p| *p == Vec2::new(0.0, y)));
            assert!(geometry.triangles.iter().skip(2).flatten().any(|p| *p == Vec2::new(0.0, y)));
        }
    }
    let edge = |tangent| Edge { tangent, length: 0.01 };
    let short = Join::between(DVec2::ZERO, edge(DVec2::X), edge(DVec2::Y), 0.25);
    let inner = short.incoming[0];
    assert!(inner.x.abs() <= 0.005 + 1e-15 && inner.y.abs() <= 0.005 + 1e-15);
}

#[test]
fn line_renderer_2d_extraction_reports_invalid_and_hidden() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let authored = LineRenderer2D { sorting_layer: "Retired".into(), ..Default::default() };
    assert!(authored.validate().is_ok());
    let parent = app.world.spawn(LocalTransform::from_translation(Vec3::new(9.0, 8.0, 2.0))).id();
    let entity = app.world.spawn((authored.clone(), ParentEntity(parent), SceneRecordId(88))).id();
    app.tick(0.0);
    let extracted = &app.world.resource::<ExtractedScene>().lines_2d[0];
    assert_eq!((extracted.entity(), extracted.z, extracted.scene_record_id), (entity, 2.0, Some(88)));
    assert_eq!(extracted.order.key.0, crate::sorting_layer_rank("Default"));
    assert_eq!(extracted.geometry.triangles, authored.geometry().unwrap().triangles);
    assert_eq!(app.world.get::<LineRenderer2D>(entity).unwrap().sorting_layer, "Retired");
    app.world.entity_mut(parent).insert(SceneActive(false));
    app.world.spawn(LineRenderer2D { enabled: false, ..authored.clone() });
    app.world.spawn(LineRenderer2D { width: 0.0, ..authored.clone() });
    app.world.spawn(LineRenderer2D { color: [1.0, 1.0, 1.0, 0.0], ..authored.clone() });
    for _ in 0..40 { app.world.spawn(line(&[[0.0, f32::NAN]])); }
    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>();
    assert!(scene.lines_2d.is_empty());
    assert_eq!(scene.line_diagnostics_2d.len(), 32);
    assert!(scene.line_diagnostics_2d.iter().all(|diagnostic| diagnostic.message.starts_with("points[0].y:")));
    assert!(LineRenderer2D { width: f32::INFINITY, ..authored.clone() }.validate().unwrap_err().starts_with("width:"));
    assert!(LineRenderer2D { color: [1.0, -1.0, 1.0, 1.0], ..authored }.validate().unwrap_err().starts_with("color.g:"));
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let at = (y * SIZE[0] as usize + x) * 4;
    pixels[at..at + 4].try_into().unwrap()
}

#[test]
fn line_renderer_2d_offscreen_lr01_to_lr04() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let camera = app.world.spawn((Camera3D { active: true, projection: CameraProjection::Orthographic, orthographic_size: 8.0,
        clear_flags: CameraClearFlags::SolidColor, clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default() },
        LocalTransform::from_translation(Vec3::Z * 10.0), WorldTransform::IDENTITY)).id();
    let base = line(&[[-4.0, 0.0], [0.0, 0.0], [0.0, 4.0]]);
    let entity = app.world.spawn((base.clone(), SceneRecordId(41))).id();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let draw = |renderer: &mut SceneRenderer, app: &mut App, stroke: LineRenderer2D| {
        app.world.entity_mut(entity).insert(stroke);
        app.tick(0.0);
        let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
        let scene = app.world.resource::<ExtractedScene>();
        assert_eq!(scene.active_camera, Some(camera));
        renderer.render_frame_with_draws(scene, target, CanvasDraw::default());
        output.readback_rgba8(&gpu).unwrap()
    };
    let open = draw(&mut renderer, &mut app, base.clone());
    for (x, y, expected) in [(96, 96, BLACK), (112, 104, BLACK), (64, 127, RED), (63, 127, BLACK), (96, 122, BLACK), (130, 130, RED), (133, 133, BLACK)] {
        assert_eq!(pixel(&open, x, y), expected, "open probe ({x}, {y})");
    }
    let closed = LineRenderer2D { closed: true, ..base.clone() };
    let pixels = draw(&mut renderer, &mut app, closed.clone());
    assert_eq!(pixel(&pixels, 96, 96), RED);
    assert_eq!(pixel(&pixels, 112, 104), BLACK);
    assert!(pixels == draw(&mut renderer, &mut app, LineRenderer2D { points: vec![[-4.0, 0.0], [-4.0, 0.0], [-3.999999, 0.0], [0.0, 0.0], [0.0, 4.0], [-4.0, 0.0]], ..closed }),
        "filtered duplicates changed the closed image");
    let wide = draw(&mut renderer, &mut app, LineRenderer2D { width: 1.0, ..base.clone() });
    assert_eq!(pixel(&wide, 96, 96), BLACK);
    assert_eq!(pixel(&wide, 96, 122), RED);
    let half_red = [1.0, 0.0, 0.0, 0.5];
    let half = draw(&mut renderer, &mut app, LineRenderer2D { color: half_red, ..base.clone() });
    let loop_half = draw(&mut renderer, &mut app, LineRenderer2D { closed: true, color: half_red, points: vec![[-4.0, 0.0], [0.0, 0.0], [0.0, 4.0], [-4.0, 4.0]], ..base });
    for [r, g, b, a] in [pixel(&half, 130, 130), pixel(&loop_half, 61, 130)] {
        assert!((187..=189).contains(&r));
        assert_eq!([g, b, a], [0, 0, 255]);
    }

    let blue = app.world.spawn(SpriteRenderer { color: [0.0, 0.0, 1.0, 1.0], light_mode: LightMode2D::Unlit, ..Default::default() }).id();
    let group = app.world.spawn(SortingGroup { order_in_layer: -10, ..Default::default() }).id();
    let flat = line(&[[-4.0, 0.0], [4.0, 0.0]]);
    for (layer, order, expected) in [("Default", -1, BLUE), ("Default", 1, RED), ("Background", 100, BLUE), ("Gameplay", -100, RED)] {
        let pixels = draw(&mut renderer, &mut app, LineRenderer2D { sorting_layer: layer.into(), order_in_layer: order, ..flat.clone() });
        assert_eq!(pixel(&pixels, 128, 128), expected, "{layer}/{order}");
    }
    app.world.entity_mut(entity).insert(ParentEntity(group));
    assert_eq!(pixel(&draw(&mut renderer, &mut app, LineRenderer2D { order_in_layer: 1, ..flat.clone() }), 128, 128), BLUE);
    let scene = app.world.resource::<ExtractedScene>();
    let capture = renderer.capture_frame_debug(FrameDebugCaptureInput { target: FrameDebugTarget::GameView, size: SIZE, format: output.format,
        scene, canvas: CanvasDraw::default(), overlay: None }, None).unwrap();
    let sources: Vec<_> = capture.report().events.iter().filter(|event| event.stage_tag == "world_sprite_batch").flat_map(|event| &event.quad_sources).collect();
    assert_eq!(sources.iter().map(|span| span.entity_bits).collect::<Vec<_>>(), [entity.to_bits(), blue.to_bits()]);
    let span = sources[0];
    assert_eq!(span.kind, "LineRenderer2D");
    assert_eq!(span.scene_record_id, Some(41));
    assert_eq!(span.sprite_sort_key, Some(scene.lines_2d[0].order.key));
    assert_eq!(span.instances.1 - span.instances.0, 2);
    assert_eq!(span.world_sort_path.iter().map(|step| step.kind).collect::<Vec<_>>(), [World2dStepKind::Group, World2dStepKind::LineRenderer2D]);
    assert_eq!(pixel(&capture.preview().read_rgba8(&gpu).unwrap(), 128, 128), BLUE);

    app.world.entity_mut(entity).remove::<ParentEntity>();
    assert_eq!(pixel(&draw(&mut renderer, &mut app, LineRenderer2D { order_in_layer: 1, ..flat.clone() }), 128, 128), RED);
    app.world.despawn(blue);
    let grid = app.world.spawn((Grid2D::default(), LocalTransform::from_translation(Vec3::new(-0.5, -0.5, 0.0)), WorldTransform::IDENTITY)).id();
    let tile = TileRef { tile_guid: AssetGuid::from_hash(b"line-test-tile"), tile_path: "assets/line-test-green.tile.ron".into() };
    let mut tilemap = Tilemap::default();
    tilemap.set_tile(CellCoord::new(0, 0), Some(tile.clone())).unwrap();
    app.world.spawn((tilemap, ParentEntity(grid), LocalTransform::IDENTITY, HierarchyOrder(2), LightMode2D::Unlit));
    bind_green_tile(&mut renderer, &tile);
    for (z, hierarchy, expected) in [(-1.0, 3, GREEN), (1.0, 1, RED), (0.0, 1, GREEN), (0.0, 3, RED)] {
        app.world.entity_mut(entity).insert((LocalTransform::from_translation(Vec3::Z * z), HierarchyOrder(hierarchy)));
        let pixels = draw(&mut renderer, &mut app, flat.clone());
        assert_eq!(pixel(&pixels, 128, 128), expected, "tile Z={z}, hierarchy={hierarchy}");
    }
}

fn bind_green_tile(renderer: &mut SceneRenderer, tile: &TileRef) {
    use crate::sprite_assets::SpriteSampling;
    use crate::tile_assets::{ReadyTile, TileGpuBinding};
    use crate::SpriteTexture;

    let page = renderer.upload_sprite_page(None, &CookedTexture { width: 1, height: 1, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 1, height: 1, offset: 0, byte_len: 4 }], data: GREEN.to_vec() }).unwrap();
    let binding_page = renderer.frame_2d.textures.as_ref().unwrap().binding_page(page.texture);
    renderer.frame_2d.tilemaps.set_sample(&(tile.tile_guid, tile.tile_path.clone()), Some(Arc::new(ReadyTile {
        source_size_px: [1, 1], tile_path: tile.tile_path.clone(), sampling: SpriteSampling::Source { path: "assets/line-test-green.png".into() },
        texture: SpriteTexture { texture: page.texture, texture_size: [1, 1], rect_px: [0, 0, 1, 1], filter: QuadFilter::Nearest, ..Default::default() },
        tint: [1.0; 4], normal: None, gpu: TileGpuBinding { slot: page.texture, binding_page, generation: 1 },
        sprite: SpriteKey { guid: AssetGuid::from_hash(b"line-test-green-sprite"), slice_id: 1 },
    })));
}
