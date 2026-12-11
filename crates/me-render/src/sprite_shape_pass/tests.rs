use super::*;
use glam::Vec3;
use me_base::spline_shape_2d::CornerJoinMode2D;

fn shape_with_points(points: &[[f32; 2]]) -> SpriteShape2D {
    SpriteShape2D { control_points: points.iter().map(|&position| SplineControlPoint2D { position, ..Default::default() }).collect(), ..Default::default() }
}

fn extracted(entity: Entity, shape: SpriteShape2D, model: Mat4) -> ExtractedSpriteShape2D {
    ExtractedSpriteShape2D { entity, shape, model, order: World2dOrder::new((0, 0, 0, 0), entity, World2dDrawKind::SpriteShape) }
}

#[test]
fn sprite_shape_fill_concavity_phase_and_budget() {
    let shape = shape_with_points(&[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [1.0, 1.0], [0.0, 2.0]]);
    let geometry = prepare_spline_shape_2d(&shape.control_points, shape.spline_params()).unwrap();
    let (mesh, limited) = fill_mesh(&geometry, Some(DVec2::new(1.0, 0.5)), DVec2::new(0.25, 0.5));
    assert!(!limited);
    let mut area = 0.0;
    for triangle in &mesh {
        let [a, b, c] = triangle.map(|vertex| vertex.position);
        let center = (a + b + c) / 3.0;
        assert!(center.y <= 1.0 + (center.x - 1.0).abs() + 1.0e-12, "triangle fills the concave notch");
        area += (b - a).perp_dot(c - a) * 0.5;
        for vertex in triangle {
            assert!(vertex.corner.iter().all(|value| (0.0..=1.0).contains(value)));
        }
    }
    assert!((area - 3.0).abs() < 1.0e-12);
    let (fallback, limited) = fill_mesh(&geometry, Some(DVec2::splat(0.00001)), DVec2::ZERO);
    assert!(limited);
    assert_eq!(fallback.len(), geometry.fill_triangles.len());
    assert!(mesh.iter().flatten().any(|v| v.position.y == 0.25 && v.corner[1] == 0.0));
}

#[test]
fn sprite_shape_edge_uv_seam_bevel_and_mirror() {
    let square = SpriteShape2D::default();
    let geometry = prepare_spline_shape_2d(&square.control_points, square.spline_params()).unwrap();
    let seam = geometry.corner_joins[0].outgoing.outer;
    let (stretch, limited) = edge_mesh(&geometry, 3.0, EdgeUvMode::SeamlessStretch);
    assert!(!limited);
    let seam_us = |triangles: &[Triangle]| triangles.iter().flatten().filter(|v| v.position == seam).map(|v| v.corner[0]).collect::<Vec<_>>();
    let us = seam_us(&stretch);
    assert!(us.contains(&0.0) && us.contains(&1.0));
    let (arc, limited) = edge_mesh(&geometry, 3.0, EdgeUvMode::ContinuousArcLength);
    assert!(!limited);
    let us = seam_us(&arc);
    assert!(us.contains(&0.0) && us.iter().any(|u| (*u - 2.0 / 3.0).abs() < 1.0e-6));
    let join = geometry.corner_joins[1].outgoing.outer;
    let continuous: Vec<_> = arc.iter().flatten().filter(|v| v.position == join).map(|v| v.corner[0]).collect();
    assert!(continuous.len() >= 2 && continuous.iter().all(|&u| (u - 2.0 / 3.0).abs() < 1.0e-6));

    for mirror in [Vec3::new(-1.0, 1.0, 1.0), Vec3::new(1.0, -1.0, 1.0)] {
        let model = Mat4::from_scale(mirror);
        assert_eq!(validate_sprite_shape_transform(model, Some(geometry.area)), Ok(()));
        let top = geometry.stroke_edges[2].start;
        let world_y = |point: DVec2| model.transform_point3(point.as_vec2().extend(0.0)).y;
        assert!((world_y(top.outer) - world_y(top.inner)) * mirror.y > 0.0);
        assert!(stretch.iter().flatten().any(|v| v.position == top.outer && v.corner[1] == 0.0));
        assert!(stretch.iter().flatten().any(|v| v.position == top.inner && v.corner[1] == 1.0));
    }

    let sharp = shape_with_points(&[[0.0, 0.0], [4.0, 0.0], [0.5, 0.8]]);
    let geometry = prepare_spline_shape_2d(&sharp.control_points, sharp.spline_params()).unwrap();
    let (mesh, _) = edge_mesh(&geometry, 3.0, EdgeUvMode::SeamlessStretch);
    for side in [0, 1] {
        let join = geometry.corner_joins[side];
        assert_eq!(join.mode, CornerJoinMode2D::Bevel);
        for patch in join.patches.unwrap() {
            assert!(mesh.iter().any(|triangle| triangle.map(|v| v.position) == patch.positions && triangle.map(|v| v.corner[1]) == patch.v));
        }
    }
    let (mesh, limited) = edge_mesh(&geometry, 0.000001, EdgeUvMode::ContinuousArcLength);
    assert!(limited);
    assert!(mesh.len() <= crate::sprite_shape_2d::MAX_EDGE_SUB_TRIANGLES);
}

#[test]
fn sprite_shape_painter_order_channel_isolation_and_same_frame_recovery() {
    let mut world = World::new();
    let invalid = world.spawn_empty().id();
    let valid = world.spawn_empty().id();
    let key = (0, 0, 0, 0);
    let kinds = [World2dDrawKind::Tilemap, World2dDrawKind::Sprite, World2dDrawKind::SpriteShape, World2dDrawKind::Particle, World2dDrawKind::Trail];
    let groups = crate::SortingGroups2D::default();
    assert!(kinds.windows(2).all(|k| groups.compare(World2dOrder::new(key, valid, k[0]), World2dOrder::new(key, valid, k[1])).is_lt()));
    let mut shape = SpriteShape2D { edge_sprite_path: "missing.png".into(), ..Default::default() };
    assert_eq!(shape.sprite_references().map(|(channel, _)| channel).collect::<Vec<_>>(), ["edge"]);
    shape.fill_sprite_slice_id = 5;
    assert_eq!(shape.sprite_references().map(|(channel, _)| channel).collect::<Vec<_>>(), ["fill", "edge"]);
    shape.fill_sprite_slice_id = 0;
    let model = Mat4::from_scale(Vec3::new(-0.5, 0.5, 1.0));
    let bowtie = shape_with_points(&[[-1.0, -1.0], [1.0, 1.0], [-1.0, 1.0], [1.0, -1.0]]);
    let mut shapes = [extracted(invalid, bowtie, model), extracted(valid, shape, model)];
    let mut cache = ShapeCache::default();
    for _ in 0..2 {
        let draws = cache.project(&shapes, Mat4::IDENTITY, &HashMap::new(), false);
        assert_eq!(draws.iter().map(|draw| draw.light_mode).collect::<Vec<_>>(), [LightMode2D::Lit, LightMode2D::Unlit]);
        assert!(draws.iter().all(|draw| draw.order.entity_bits() == valid.to_bits()));
        assert_eq!(cache.geometry_warnings, 1);
    }
    shapes[0].shape = SpriteShape2D::default();
    let draws = cache.project(&shapes, Mat4::IDENTITY, &HashMap::new(), false);
    assert_eq!(draws.len(), 3);
    assert_eq!(cache.entries[&invalid].geometry_error, None);
    assert!(draws[0].primitives.iter().all(|primitive| matches!(primitive, OrderedPrimitive::WorldProjected(_))));
}

#[test]
fn fill_clipping_and_edge_seamless_stretch_preserve_first_level_cache_on_rebake() {
    use image::{Rgba, RgbaImage};
    use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteFilterMode, bake_sprite_atlases};
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    struct Project(PathBuf);
    impl Drop for Project {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let project = Project(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/sprite-shape-{}-{nonce}", std::process::id())));
    let root = &project.0;
    fs::create_dir_all(root.join("assets")).unwrap();
    let source_path = "assets/terrain.png";
    let image = root.join(source_path);
    RgbaImage::from_fn(16, 8, |x, y| Rgba([32 + x as u8, if y < 4 { 220 } else { 40 }, 18, 255])).save(&image).unwrap();
    let mut meta = AssetMeta::for_path(source_path, ImporterKind::Sprite);
    meta.sprite.filter_mode = SpriteFilterMode::Nearest;
    meta.write(&image).unwrap();
    let atlas_path = "assets/terrain.spriteatlas.ron";
    let atlas_file = root.join(atlas_path);
    let atlas_meta = AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas);
    atlas_meta.write(&atlas_file).unwrap();
    let pack = |padding_px| {
        SpriteAtlas { padding_px, entries: vec![SpriteAtlasEntry::Sprite { guid: meta.guid, path: source_path.into(), slice_id: 0 }], ..Default::default() }.write(&atlas_file).unwrap();
        bake_sprite_atlases(root, false).unwrap();
    };
    pack(2);
    let shape = SpriteShape2D { fill_sprite_guid: Some(meta.guid), fill_sprite_path: source_path.into(),
        edge_sprite_guid: Some(meta.guid), edge_sprite_path: source_path.into(), ..Default::default() };
    let reference = shape.sprite_references().next().unwrap().1;
    let mut world = World::new();
    let entity = world.spawn(shape.clone()).id();
    let mut scene = crate::ExtractedScene::default();
    scene.camera = crate::ExtractedCamera::from_pose_ortho(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z, Vec3::Y, 2.0, 1.0);
    scene.camera.clear_flags = crate::CameraClearFlags::SolidColor;
    scene.sprite_shapes_2d.push(extracted(entity, shape, Mat4::IDENTITY));
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 32, 32);
    let mut renderer = SceneRenderer::new(gpu, target.format);
    let mut assets = None;
    let sync_capture = |renderer: &mut SceneRenderer, world: &mut World, assets: &mut Option<Result<SpriteAssets, String>>| {
        renderer.sync_sprite_shape_assets(world, assets, root);
        let binding = renderer.sprite_shape_asset_binding(&reference).unwrap().0.texture;
        let (pixels, stats) = renderer.render_headless_capture_with_draws(&scene, 32, 32, Default::default()).unwrap();
        assert!(stats.frame_2d.world.quads > 2);
        (pixels, binding)
    };
    let (packed, first_binding) = sync_capture(&mut renderer, &mut world, &mut assets);
    let rebuilds = renderer.sprite_shape_local_mesh_rebuild_count();
    assert_eq!(rebuilds, 1);

    pack(8);
    assets.as_mut().unwrap().as_mut().unwrap().refresh().unwrap();
    let (rebaked, second_binding) = sync_capture(&mut renderer, &mut world, &mut assets);
    assert_ne!(first_binding.rect_px[..2], second_binding.rect_px[..2]);
    assert_eq!(renderer.sprite_shape_local_mesh_rebuild_count(), rebuilds);
    assert!(packed == rebaked, "nearest pixels changed after re-baking atlas padding");

    let catalog = SpriteAtlasCatalog::open(root, &SpriteAssetIndex::scan(root).unwrap()).unwrap();
    let manifest = catalog.manifest(atlas_meta.guid).unwrap();
    fs::remove_file(catalog.page_path(manifest, 0).unwrap()).unwrap();
    assets.as_mut().unwrap().as_mut().unwrap().refresh().unwrap();
    let (fallback, fallback_binding) = sync_capture(&mut renderer, &mut world, &mut assets);
    assert_eq!(fallback_binding.rect_px, [0, 0, 16, 8]);
    assert_eq!(renderer.sprite_shape_local_mesh_rebuild_count(), rebuilds);
    assert!(packed == fallback, "nearest pixels changed after fallback to source");
}
