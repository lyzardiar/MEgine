use super::*;
use me_base::FollowTransitionMode;
use me_render::{CameraFollow2D, CameraFollowBoundsShape, CameraProjection, RuntimeEntityBinding as Runtime, SceneEntityBinding as Binding};

fn artifact(name: &str) -> std::path::PathBuf {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts").join(format!("camera-follow-scene-tests-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory.join(name)
}

fn author_scene() -> SceneAsset {
    let rows = [
        (10, "Live", "Some((target: Entity(50), offset: (NaN, inf), dead_zone: (-3.0, 0.0), damping: (-0.25, 0.15), on_target_changed: Snap, bounds_enabled: true, bounds_min: (8.0, -3.0), bounds_max: (2.0, 3.0)))"),
        (20, "Explicit missing", "Some((target: Missing(50)))"),
        (30, "Unassigned", "Some(())"),
        (40, "Unresolved", "Some((target: Entity(999)))"),
        (50, "Target", "None"),
    ];
    let entities = rows.map(|(id, name, follow)| format!(
        r#"(stable_id: {id}, name: "{name}", tag: "", parent_id: None, sibling_index: {id}, translation: (0.0, 0.0, 10.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), camera_follow_2d: {follow})"#
    ));
    let mut scene: SceneAsset = ron::from_str(&format!(
        r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "Follow", entities: [{}])"#, entities.join(",")
    )).unwrap();
    for row in &mut scene.entities[..4] { row.camera = Some(Camera3D { projection: CameraProjection::Orthographic, ..Default::default() }); }
    scene
}

#[test]
fn camera_follow_ron_and_bin_keep_authored_values_and_binding_states() {
    let scene = author_scene();
    let ron = artifact("follow.mscene.ron");
    let bin = artifact("follow.mscene.bin");
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    let text = std::fs::read_to_string(&ron).unwrap();
    assert_eq!(text.matches("camera_follow_2d:").count(), 4);
    assert!(text.contains("target: Missing(50)"));
    assert_eq!(&std::fs::read(&bin).unwrap()[..8], format!("MSCENE{SCENE_SCHEMA_VERSION:02}").as_bytes());
    let decoded = [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()];
    std::fs::remove_file(ron).unwrap();
    std::fs::remove_file(bin).unwrap();

    for scene in decoded {
        let mut world = World::new();
        let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
        let bound = world.get::<CameraFollow2D>(ids[&10]).unwrap();
        assert_eq!(bound.target, Runtime::Entity { entity: ids[&50], stable_id: 50 });
        assert!(bound.offset[0].is_nan());
        assert_eq!(bound.offset[1], f32::INFINITY);
        assert_eq!(bound.dead_zone, [-3.0, 0.0]);
        assert_eq!(bound.damping, [-0.25, 0.15]);
        assert_eq!(bound.on_target_changed, FollowTransitionMode::Snap);
        assert_eq!((bound.bounds_min, bound.bounds_max), ([8.0, -3.0], [2.0, 3.0]));
        assert_eq!(bound.bounds_shape, CameraFollowBoundsShape::Rectangle);
        assert!(bound.bounds_vertices.is_empty());
        for (id, target) in [(20, Runtime::Missing(50)), (30, Runtime::Unassigned), (40, Runtime::Missing(999))] {
            assert_eq!(world.get::<CameraFollow2D>(ids[&id]).unwrap().target, target);
        }
        let document = capture_scene_document(&mut world, "Follow");
        let follows: Vec<_> = document.entities.iter().filter_map(|record| record.camera_follow_2d.as_ref()).collect();
        assert_eq!(follows.iter().map(|follow| follow.target).collect::<Vec<_>>(),
            [Binding::Entity(50), Binding::Missing(50), Binding::Unassigned, Binding::Missing(999)]);
        assert_eq!(follows[0].damping, [-0.25, 0.15]);
        assert!(follows[0].offset[0].is_nan());
    }
}

#[test]
fn camera_follow_polygon_reopens_ron_and_bin_with_author_order_and_rectangle() {
    let vertices = vec![[0.0, 6.0], [6.0, 0.0], [0.0, -6.0], [-6.0, 0.0]];
    let mut scene = author_scene();
    let follow = scene.entities[0].camera_follow_2d.as_mut().unwrap();
    follow.bounds_shape = CameraFollowBoundsShape::ConvexPolygon;
    follow.bounds_vertices = vertices.clone();
    let invalid = scene.entities[1].camera_follow_2d.as_mut().unwrap();
    invalid.bounds_enabled = true;
    invalid.bounds_shape = CameraFollowBoundsShape::ConvexPolygon;
    invalid.bounds_vertices = vec![[1.0, 2.0], [f32::NAN, 3.0]];

    let ron = artifact("polygon.mscene.ron");
    let bin = artifact("polygon.mscene.bin");
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    let reopened = [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()];
    std::fs::remove_file(ron).unwrap();
    std::fs::remove_file(bin).unwrap();

    for scene in reopened {
        let mut world = World::new();
        let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
        let camera = world.get::<CameraFollow2D>(ids[&10]).unwrap();
        assert!(camera.bounds_enabled);
        assert_eq!(camera.bounds_vertices, vertices);
        assert_eq!(camera.bounds_shape, CameraFollowBoundsShape::ConvexPolygon);
        assert_eq!((camera.bounds_min, camera.bounds_max), ([8.0, -3.0], [2.0, 3.0]));
        let captured = capture_scene_document(&mut world, "Reopened polygon");
        let polygon = captured.entities[0].camera_follow_2d.as_ref().unwrap();
        assert_eq!(polygon.bounds_vertices, vertices);
        let invalid = captured.entities[1].camera_follow_2d.as_ref().unwrap();
        assert_eq!(invalid.bounds_vertices[0], [1.0, 2.0]);
        assert!(invalid.bounds_vertices[1][0].is_nan());
        assert_eq!(invalid.bounds_vertices[1][1], 3.0);
    }
}

#[test]
fn camera_follow_old_ron_and_frozen_v18_keep_camera_properties() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/joints_v18");
    let binary = load_scene_bin(&fixture.with_extension("bin")).unwrap();
    let author = load_scene_ron(&fixture.with_extension("ron")).unwrap();
    assert_eq!(binary, author);
    assert!(binary.entities.iter().all(|record| record.camera_follow_2d.is_none()));
    let camera = binary.entities.iter().find(|record| record.camera.is_some()).unwrap();
    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &binary).unwrap();
    assert_eq!(world.get::<Camera3D>(ids[&camera.stable_id]), camera.camera.as_ref());
    assert_eq!(world.get::<LocalTransform>(ids[&camera.stable_id]).unwrap().translation, camera.translation);
    assert!(world.get::<CameraFollow2D>(ids[&camera.stable_id]).is_none());
    assert!(!ron::to_string(&binary).unwrap().contains("camera_follow_2d"));
}


#[test]
fn camera_follow_frozen_v22_keeps_cameras_image_fill_and_skinning_after_resave() {
    use me_base::{ImageFillConfig, ImageFillMethod, SpriteDrawMode};
    use me_render::{PixelPerfectCamera2D, SkinnedMesh3D};

    // The adjacent archive was produced by the MSCENE22 writer at e18e325.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/camera_follow_v22");
    let old = fixture.with_extension("bin");
    assert!(std::fs::read(&old).unwrap().starts_with(b"MSCENE22"));
    let scene = load_scene_bin(&old).unwrap();
    assert_eq!(scene, load_scene_ron(&fixture.with_extension("ron")).unwrap());
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().all(|record| record.camera_follow_2d.is_none()));

    let path = artifact("migrated-v22.mscene.bin");
    save_scene_bin(&path, &scene).unwrap();
    let reopened = load_scene_bin(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(reopened, scene);

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &reopened).unwrap();
    let perspective = world.get::<Camera3D>(ids[&11]).unwrap();
    let orthographic = world.get::<Camera3D>(ids[&23]).unwrap();
    assert_eq!(*perspective, Camera3D::default());
    assert_eq!((orthographic.projection, orthographic.orthographic_size, orthographic.pixel_perfect_2d),
        (CameraProjection::Orthographic, 7.25, Some(PixelPerfectCamera2D::default())));
    for id in [11, 23] {
        assert!(world.get::<CameraFollow2D>(ids[&id]).is_none());
    }
    let image = world.get::<UiImage>(ids[&23]).unwrap();
    assert_eq!(image.draw_mode, SpriteDrawMode::Filled);
    assert_eq!(image.fill, ImageFillConfig { method: ImageFillMethod::Radial180, origin: 2, amount: 0.375, clockwise: false });
    let sprite_skin = world.get::<SpriteSkin2D>(ids[&29]).unwrap();
    let skin = world.get::<SkinnedMesh3D>(ids[&31]).unwrap();
    assert_eq!(sprite_skin.rig_path, "assets/Arm.rig.ron");
    assert_eq!((skin.model_path.as_str(), skin.skin_index, skin.initial_time), ("assets/Robot.glb", 2, 0.75));
}

#[test]
fn camera_follow_frozen_v23_keeps_particle_flipbook() {
    use me_vfx::{FlipbookStartPhase2D, FlipbookWrap2D, ParticleFlipbookMode2D, ParticleSeed};

    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/camera_follow_v23");
    let legacy = fixture.with_extension("bin");
    assert!(std::fs::read(&legacy).unwrap().starts_with(b"MSCENE23"));
    let migrated = load_scene_bin(&legacy).unwrap();
    assert_eq!(migrated, load_scene_ron(&fixture.with_extension("ron")).unwrap());
    assert!(migrated.entities[0].camera_follow_2d.is_none());
    let particles = migrated.entities[0].particle_system_2d.as_ref().unwrap();
    assert!(particles.collision.is_default() && !particles.collision.enabled);
    assert_eq!(particles.seed, ParticleSeed::Fixed(23));
    assert!(particles.flipbook.is_active());
    assert_eq!(particles.flipbook.frames.len(), 2);
    assert_eq!(particles.flipbook.mode, ParticleFlipbookMode2D::FixedFps { fps: 24.0 });
    assert_eq!(particles.flipbook.start_phase, FlipbookStartPhase2D::FixedFrame(1));
    assert_eq!(particles.flipbook.wrap, FlipbookWrap2D::Clamp);
    let output = artifact("migrated-v23.mscene.bin");
    save_scene_bin(&output, &migrated).unwrap();
    assert!(std::fs::read(&output).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_bin(&output).unwrap(), migrated);
    std::fs::remove_file(output).unwrap();
}

#[test]
fn camera_follow_frozen_v24_keeps_camera_and_flipbook_before_particle_collision() {
    use me_vfx::{FlipbookStartPhase2D, FlipbookWrap2D, ParticleFlipbookMode2D, ParticleSeed};

    // Written by the unmodified MSCENE24 writer at 746624d using the adjacent RON.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/particle_collision_v24.ron");
    let binary = fixture.with_extension("bin");
    let bytes = std::fs::read(&binary).unwrap();
    assert!(bytes.starts_with(b"MSCENE24"));
    let migrated = load_scene_bin(&binary).unwrap();
    assert_eq!(migrated, load_scene_ron(&fixture).unwrap());
    assert_eq!(migrated.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(migrated.physics_2d.gravity, [0.0, -7.5]);

    let camera = migrated.entities[0].camera.as_ref().unwrap();
    assert_eq!((camera.projection, camera.orthographic_size, camera.near, camera.far), (CameraProjection::Orthographic, 6.25, 0.25, 128.0));
    let pixel = camera.pixel_perfect_2d.unwrap();
    assert_eq!((pixel.reference_resolution, pixel.assets_pixels_per_unit), ([320, 180], 32));
    let follow = migrated.entities[0].camera_follow_2d.as_ref().unwrap();
    assert_eq!(follow.target, Binding::Entity(41));
    assert!(!follow.enabled && !follow.snap_on_start && follow.bounds_enabled);
    assert_eq!((follow.offset, follow.dead_zone, follow.damping), ([1.25, -3.5], [2.0, 0.5], [0.25, 0.75]));
    assert_eq!((follow.on_target_changed, follow.teleport_distance), (FollowTransitionMode::Snap, 8.0));
    assert_eq!((follow.bounds_min, follow.bounds_max), ([-16.0, -8.0], [16.0, 8.0]));
    assert_eq!(follow.bounds_shape, CameraFollowBoundsShape::Rectangle);
    assert!(follow.bounds_vertices.is_empty());
    assert_eq!(migrated.entities[1].camera_follow_2d.as_ref().unwrap().target, Binding::Missing(99));

    let particle = migrated.entities[2].particle_system_2d.as_ref().unwrap();
    assert_eq!(particle.seed, ParticleSeed::Fixed(41));
    assert!(particle.collision.is_default() && !particle.collision.enabled);
    assert!(particle.flipbook.is_active());
    assert_eq!(particle.flipbook.frames.len(), 2);
    assert_eq!(particle.flipbook.mode, ParticleFlipbookMode2D::FixedFps { fps: 20.0 });
    assert_eq!(particle.flipbook.start_phase, FlipbookStartPhase2D::RandomFrame);
    assert_eq!(particle.flipbook.wrap, FlipbookWrap2D::Clamp);

    let encoded = encode_scene_bin(&migrated).unwrap();
    assert!(encoded.starts_with(format!("MSCENE{SCENE_SCHEMA_VERSION:02}").as_bytes()));
    let output = artifact("migrated-v24.mscene.bin");
    std::fs::write(&output, encoded).unwrap();
    assert_eq!(load_scene_bin(&output).unwrap(), migrated);
    std::fs::remove_file(output).unwrap();
    assert_eq!(std::fs::read(&binary).unwrap(), bytes);
}
