use super::*;
use crate::{CanvasDraw, FrameDebugCaptureInput, FrameDebugTarget};

#[test]
fn isometric_bands_sort_across_chunks_cull_by_overhang_and_reuse_on_camera_move() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.resource_mut::<ExtractedScene>().aspect = 1.0;
    let camera = app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 3.0,
        clear_flags: CameraClearFlags::SolidColor, clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default() },
        LocalTransform::from_translation(Vec3::new(15.5, 10.5, 10.0)), WorldTransform::IDENTITY)).id();
    let grid = app.world.spawn((Grid2D { layout: GridLayout2D::Isometric, cell_size: [2.0, 1.0] }, LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let layer = app.world.spawn((Tilemap::default(), ParentEntity(grid), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let other_layer = app.world.spawn((Tilemap::default(), ParentEntity(grid), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let tiles = [tile_ref("iso-red"), tile_ref("iso-blue"), tile_ref("iso-green")];
    for (cell, index) in [([15, 0], 0), ([16, 0], 1), ([15, 1], 2), ([-32, 0], 0)] {
        set(&mut app.world, layer, cell, Some(&tiles[index]));
    }
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut renderer = SceneRenderer::new(gpu, format);
    let source = renderer.upload_sprite_page(None, &CookedTexture { width: 3, height: 1, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 3, height: 1, offset: 0, byte_len: 12 }], data: [RED, BLUE, GREEN].concat() }).unwrap();
    let binding_page = renderer.frame_2d.textures.as_ref().unwrap().binding_page(source.texture);
    for (index, tile) in tiles.iter().enumerate() {
        renderer.frame_2d.tilemaps.set_sample(&(tile.tile_guid, tile.tile_path.clone()), Some(Arc::new(ReadyTile {
            tile_path: tile.tile_path.clone(), source_size_px: [1, 2], sampling: SpriteSampling::Source { path: "assets/swatches.png".into() },
            texture: crate::SpriteTexture { texture: source.texture, texture_size: [3, 1], rect_px: [index as u32, 0, 1, 1],
                filter: QuadFilter::Nearest, ..Default::default() },
            tint: [1.0; 4], normal: None, gpu: TileGpuBinding { slot: source.texture, binding_page, generation: 1 },
            sprite: SpriteKey { guid: tile.tile_guid, slice_id: index as u32 },
        })));
    }

    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>();
    let (rgba, stats) = renderer.render_headless_capture(scene, 64, 64).unwrap();
    let mut surfaces = Vec::new();
    renderer.visit_tile_surfaces(scene, |surface| surfaces.push([surface.cell.x, surface.cell.y]));
    assert_eq!(surfaces, [[15, 1], [16, 0], [15, 0], [-32, 0]]);
    assert_eq!(pixel(&rgba, 64, 32, 32), RED);
    assert_eq!((stats.frame_2d.tilemap.visible_chunks, stats.frame_2d.tilemap.culled_chunks, stats.frame_2d.tilemap.quads), (2, 1, 3));
    assert_eq!((stats.frame_2d.tilemap.batches, stats.frame_2d.world.batches), (3, 3));
    assert_eq!(stats.frame_2d.tilemap.uploaded_chunks, 2);
    let debug = renderer.capture_frame_debug(FrameDebugCaptureInput { target: FrameDebugTarget::GameView, size: [64; 2],
        format, scene, canvas: CanvasDraw::default(), overlay: None }, None).unwrap();
    let slices: Vec<_> = debug.report().events.iter().flat_map(|event| &event.quad_sources)
        .filter(|source| source.entity_bits == layer.to_bits()).map(|source| source.sprite_slice_id).collect();
    assert_eq!(slices, [2, 1, 0]);

    let isolated_position = [-32.0, -14.0, 10.0];
    let isolated_size = 0.25;
    app.world.get_mut::<LocalTransform>(camera).unwrap().translation = isolated_position;
    app.world.get_mut::<Camera3D>(camera).unwrap().orthographic_size = isolated_size;
    app.tick(0.0);
    let (rgba, moved) = renderer.render_headless_capture(app.world.resource::<ExtractedScene>(), 64, 64).unwrap();
    assert_eq!(pixel(&rgba, 64, 32, 32), RED);
    assert_eq!((moved.frame_2d.tilemap.visible_chunks, moved.frame_2d.tilemap.culled_chunks, moved.frame_2d.tilemap.uploaded_chunks), (1, 2, 1));
    assert!(renderer.tilemap_chunk_stats().iter().all(|chunk| chunk.geometry_builds == 0 && (chunk.coord == [-2, 0] || chunk.uploaded_bytes == 0)));
    app.world.get_mut::<LocalTransform>(camera).unwrap().translation = [15.5, 10.5, 10.0];
    app.world.get_mut::<Camera3D>(camera).unwrap().orthographic_size = 3.0;
    app.tick(0.0);
    let (rgba, returned) = renderer.render_headless_capture(app.world.resource::<ExtractedScene>(), 64, 64).unwrap();
    assert_eq!(pixel(&rgba, 64, 32, 32), RED);
    assert_eq!((returned.frame_2d.tilemap.visible_chunks, returned.frame_2d.tilemap.culled_chunks, returned.frame_2d.tilemap.quads, returned.frame_2d.tilemap.uploaded_chunks), (2, 1, 3, 0));

    app.world.get_mut::<LocalTransform>(camera).unwrap().translation = isolated_position;
    app.world.get_mut::<Camera3D>(camera).unwrap().orthographic_size = isolated_size;
    set(&mut app.world, other_layer, [15, 0], Some(&tiles[0]));
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size = [0.0, 1.0];
    app.tick(0.0);
    let (_, invalid) = renderer.render_headless_capture(app.world.resource::<ExtractedScene>(), 64, 64).unwrap();
    assert_eq!(invalid.frame_2d.tilemap.quads, 0);
    let warnings = renderer.take_tilemap_warnings();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("InvalidGridCellSize"));
    renderer.render_headless_capture(app.world.resource::<ExtractedScene>(), 64, 64).unwrap();
    assert!(renderer.take_tilemap_warnings().is_empty());
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size = [2.0, 1.0];
    app.tick(0.0);
    let (rgba, repaired) = renderer.render_headless_capture(app.world.resource::<ExtractedScene>(), 64, 64).unwrap();
    assert_eq!(pixel(&rgba, 64, 32, 32), RED);
    assert_eq!((repaired.frame_2d.tilemap.visible_chunks, repaired.frame_2d.tilemap.culled_chunks, repaired.frame_2d.tilemap.quads), (1, 3, 1));
}

#[test]
fn hex_bands_merge_at_negative_seams_reuse_chunks_and_invalidate_on_change() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.resource_mut::<ExtractedScene>().aspect = 1.0;
    app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 5.0, ..Default::default() },
        LocalTransform::from_translation(Vec3::Z * 10.0), WorldTransform::IDENTITY));
    let grid = app.world.spawn((Grid2D::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let layer = app.world.spawn((Tilemap::default(), ParentEntity(grid), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let tile = tile_ref("hex");
    for layout in [GridLayout2D::HexagonalPointyTop, GridLayout2D::HexagonalFlatTop] {
        *app.world.get_mut::<Grid2D>(grid).unwrap() = Grid2D::preset(layout);
        let mut expected = [CellCoord::new(-1, 0), CellCoord::new(0, 0), CellCoord::new(0, -1), CellCoord::new(-1, -1)];
        for cell in expected { set(&mut app.world, layer, [cell.x, cell.y], Some(&tile)); }
        app.tick(0.0);
        let scene = app.world.resource::<ExtractedScene>();
        let mut surfaces = Vec::new();
        renderer.visit_tile_surfaces(scene, |surface| surfaces.push(surface.cell));
        expected.sort_by_key(|&cell| layout.painter_key(cell));
        assert_eq!(surfaces, expected);
        let (pixels, first) = renderer.render_headless_capture(scene, 64, 64).unwrap();
        assert_eq!(first.frame_2d.tilemap.quads, 4);
        assert_eq!(first.frame_2d.tilemap.uploaded_chunks, 4);
        let (steady, reuse) = renderer.render_headless_capture(scene, 64, 64).unwrap();
        assert_eq!(reuse.frame_2d.tilemap.uploaded_chunks, 0);
        assert_eq!(steady, pixels);
        set(&mut app.world, layer, [-1, 0], None);
        app.tick(0.0);
        let (_, changed) = renderer.render_headless_capture(app.world.resource::<ExtractedScene>(), 64, 64).unwrap();
        assert_eq!(changed.frame_2d.tilemap.quads, 3);
    }
}
