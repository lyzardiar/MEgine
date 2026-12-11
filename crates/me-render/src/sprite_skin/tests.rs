use super::*;
use crate::{Camera3D, CameraClearFlags, CameraProjection, CanvasDraw, FrameTarget, Light2D, Light2DKind, LightMode2D, RenderPlugin};
use me_app::{App, CorePlugin};
use me_gpu::{BindlessTextureTable, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, QuadFilter, wgpu};

const SIZE: [u32; 2] = [320, 180];

fn arm_asset() -> SpriteRig2DAsset {
    let mut rig = SpriteRig2DAsset::default();
    rig.mesh.source_sprite_guid = AssetGuid::from_hash(b"TwoJointArm");
    rig.mesh.source_sprite_slice_id = 5;
    rig
}

fn texture() -> SpriteTexture {
    SpriteTexture { texture_size: [16, 8], rect_px: [0, 0, 16, 8], pixels_per_unit: 8.0, pivot: [0.0, 0.5], filter: QuadFilter::Nearest, ..Default::default() }
}

fn bend(rotation_deg: f32) -> SpriteSkinPose2D {
    SpriteSkinPose2D { overrides: BTreeMap::from([(2, JointPose2D { translation: [1.0, 0.0], rotation_deg, ..Default::default() })]) }
}

#[test]
fn two_joint_arm_evaluates_all_six_vertices_in_bind_mid_and_bent_pose() {
    let mut world = World::new();
    let rig = Arc::new(ResolvedSpriteRig2D::new(arm_asset()).unwrap());
    let mut sprite = ExtractedSprite { entity: world.spawn_empty().id(), sort_key: (0, 0, 0, 0), sprite_guid: Some(rig.asset().mesh.source_sprite_guid),
        sprite_path: String::new(), sprite_slice_id: 5, draw_mode: SpriteDrawMode::Simple, tile_mode: Default::default(), adaptive_threshold: 0.5, size: None, missing_texture: false, light_mode: LightMode2D::Lit, normal_scale: 1.0,
        model: Mat4::IDENTITY, color: [1.0; 4], flip_x: false, flip_y: false, skin: Some(ExtractedSpriteSkin2D { rig, pose: SpriteSkinPose2D::default(), shared: None }) };
    let expected = [
        [[0.0, 0.5], [1.0, 0.5], [2.0, 0.5], [0.0, -0.5], [1.0, -0.5], [2.0, -0.5]],
        [[0.0, 0.5], [0.8232, 0.4268], [1.3536, 1.0607], [0.0, -0.5], [1.1768, -0.4268], [2.0607, 0.3536]],
        [[0.0, 0.5], [0.75, 0.25], [0.5, 1.0], [0.0, -0.5], [1.25, -0.25], [1.5, 1.0]],
    ];
    for (angle, expected) in [0.0, 45.0, 90.0].into_iter().zip(expected) {
        if angle != 0.0 { sprite.skin.as_mut().unwrap().pose = bend(angle); }
        let skin = sprite.evaluate_skin(texture()).unwrap();
        assert_eq!(skin.indices().len(), 12);
        assert_eq!(skin.vertices.len(), 6);
        assert_eq!(skin.joints[0].pose, JointPose2D::default());
        assert_eq!((skin.joints[1].id, skin.joints[1].parent_id, skin.joints[1].pose.rotation_deg), (2, Some(1), angle));
        for (vertex, position) in skin.vertices.iter().zip(expected) {
            assert!(vertex.world_position.abs_diff_eq(Vec2::from_array(position).extend(0.0), 1e-3), "{angle}° {position:?}: {:?}", vertex.world_position);
        }
    }
    sprite.flip_x = true;
    sprite.model = Mat4::from_translation(Vec3::new(3.0, 4.0, 1.0));
    let flipped = sprite.evaluate_skin(texture()).unwrap();
    assert!(flipped.vertices[5].local_position.abs_diff_eq(Vec3::new(-1.5, 1.0, 0.0), 1e-6));
    assert!(flipped.vertices[5].world_position.abs_diff_eq(Vec3::new(1.5, 5.0, 1.0), 1e-6));
    assert!(flipped.joints[1].world_from_joint.transform_point3(Vec3::ZERO).abs_diff_eq(Vec3::new(2.0, 4.0, 1.0), 1e-6));
    assert_eq!(flipped.vertices[5].uv_norm, [1.0, 1.0]);
}

#[test]
fn skinned_world_stream_keeps_interleaved_quads_lighting_and_nearest_region() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let camera = app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
        orthographic_size: 4.5, clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default() }, LocalTransform::from_translation(Vec3::Z * 10.0), WorldTransform::IDENTITY)).id();
    let rig = Arc::new(ResolvedSpriteRig2D::new(arm_asset()).unwrap());
    let sprite_guid = rig.asset().mesh.source_sprite_guid;
    let rig_guid = AssetGuid::from_hash(b"TwoJointArm-rig");
    let mut rigs = SpriteRigAssets2D::default();
    rigs.rigs.insert(rig_guid, Ok(rig));
    app.world.insert_resource(rigs);
    let solid = |x, y, size, order_in_layer, color| (SpriteRenderer { order_in_layer, color, light_mode: LightMode2D::Unlit, ..Default::default() },
        LocalTransform::from_trs(Vec3::new(x, y, 0.0), Quat::IDENTITY, Vec3::new(size, size, 1.0)));
    app.world.spawn(solid(0.25, 0.0, 0.8, -1, [0.0, 1.0, 0.0, 1.0]));
    let arm = app.world.spawn((SpriteRenderer { sprite_guid: Some(sprite_guid), sprite_slice_id: 5, draw_mode: SpriteDrawMode::Tiled,
        size: Some([0.0, 0.0]), ..Default::default() }, SpriteSkin2D { rig_guid: Some(rig_guid), ..Default::default() }, bend(90.0))).id();
    app.world.spawn(solid(0.2, 0.3, 0.2, 1, [0.0, 0.0, 1.0, 1.0]));
    app.world.spawn(Light2D { kind: Light2DKind::Global, intensity: 0.25, ..Default::default() });
    app.world.resource_mut::<ExtractedScene>().aspect = SIZE[0] as f32 / SIZE[1] as f32;
    app.tick(0.0);

    let scene = app.world.resource::<ExtractedScene>();
    assert_eq!(scene.active_camera, Some(camera));
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut table = BindlessTextureTable::new(&gpu, 8);
    let arm_color = |x| if x < 8 { [255, 0, 0, 255] } else { [0, 255, 255, 255] };
    let source: Vec<_> = (0..128).flat_map(|i| arm_color(i % 16)).collect();
    let page: Vec<_> = (0..24 * 16).flat_map(|i| {
        let (x, y) = (i % 24, i / 24);
        if (5..21).contains(&x) && (3..11).contains(&y) { arm_color(x - 5) } else { [255, 0, 255, 255] }
    }).collect();
    let source_slot = table.upload_rgba8(&gpu, 16, 8, &source, true);
    let page_slot = table.upload_rgba8(&gpu, 24, 16, &page, true);
    renderer.frame_2d.textures = Some(table);

    let mut render = |texture| {
        renderer.frame_2d.sprites.insert((sprite_guid, 5), texture);
        let skin = renderer.evaluate_sprite_skin(scene, arm).unwrap();
        assert_eq!(skin.vertices.len(), 6);
        assert_eq!(skin.texture, texture);
        let stats = renderer.render_frame_with_draws(scene, FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format }, CanvasDraw::default());
        assert_eq!((stats.world.quads, stats.world.batches, stats.lighting.lightmap_slices), (6, 3, 1));
        target.readback_rgba8(&gpu).unwrap()
    };
    let source = render(SpriteTexture { texture: source_slot, ..texture() });
    let page = render(SpriteTexture { texture: page_slot, texture_size: [24, 16], rect_px: [5, 3, 16, 8], ..texture() });
    assert!(source == page, "Nearest output differs between source and relocated atlas region");
    let pixel = |x: usize, y: usize| -> [u8; 4] { source[(y * SIZE[0] as usize + x) * 4..][..4].try_into().unwrap() };
    assert_eq!(pixel(158, 90), [0, 255, 0, 255]);
    let lit = pixel(168, 90);
    assert!((136..=138).contains(&lit[0]) && lit[1..] == [0, 0, 255], "{lit:?}");
    assert_eq!(pixel(164, 84), [0, 0, 255, 255]);
    let tip = pixel(180, 76);
    assert!(tip[0] == 0 && (136..=138).contains(&tip[1]) && tip[1] == tip[2] && tip[3] == 255, "{tip:?}");

    let linear_source = render(SpriteTexture { texture: source_slot, filter: QuadFilter::Linear, ..texture() });
    let linear_page = render(SpriteTexture { texture: page_slot, texture_size: [24, 16], rect_px: [5, 3, 16, 8], filter: QuadFilter::Linear, ..texture() });
    let max_diff = linear_source.iter().zip(&linear_page).map(|(source, page)| source.abs_diff(*page)).max().unwrap();
    assert!(max_diff <= 1, "Linear atlas edge difference: {max_diff}");

    app.world.get_mut::<SpriteRenderer>(arm).unwrap().draw_mode = SpriteDrawMode::Simple;
    app.world.resource_mut::<SpriteRigAssets2D>().rigs.insert(rig_guid, Err(SpriteRigError::InvalidWeights { vertex_index: 1, joint_id: None, reason: "total 1.6".into() }));
    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>();
    assert!(renderer.evaluate_sprite_skin(scene, arm).is_none());
    let diagnostics = app.world.resource::<SpriteRigAssets2D>().diagnostics();
    assert_eq!((diagnostics.len(), diagnostics[0].code, diagnostics[0].vertex_index), (1, SpriteSkinFaultCode::InvalidWeights, Some(1)));
    let (fallback, _) = renderer.render_headless_capture_with_draws(scene, SIZE[0], SIZE[1], CanvasDraw::default()).unwrap();
    let pixel = |x: usize, y: usize| -> [u8; 4] { fallback[(y * SIZE[0] as usize + x) * 4..][..4].try_into().unwrap() };
    assert_eq!(pixel(180, 76), [0, 0, 0, 255]);
    let resting_tip = pixel(192, 95);
    assert!(resting_tip[0] == 0 && (136..=138).contains(&resting_tip[1]) && resting_tip[1] == resting_tip[2] && resting_tip[3] == 255, "{resting_tip:?}");
}
