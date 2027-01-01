//! Legacy MSCENE73-MSCENE77 sprite, buoyancy, and input-field tests.

use super::*;

#[test]
fn sprite_adaptive_archive_migrates_v73_and_v74_with_sprite_shape() {
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), sprite_slice_id: 9,
        draw_mode: me_base::SpriteDrawMode::Tiled, size: Some([31.0, 21.0]), flip_y: true, normal_scale: 1.25, ..Default::default() };
    let adaptive = SpriteRenderer { tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.25, ..sprite.clone() };
    let shape = SerializedSpriteShape2D { edge_sprite_path: "Sprites/Edge.png".into(), edge_sprite_slice_id: 15, ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let old = SceneV73 { schema_version: 73, entities: vec![
        EntityV73 { stable_id: 1, sprite: Some(sprite.clone().into()), sprite_shape_2d: Some(shape.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        EntityV73 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let current = SceneV74 { schema_version: 74, entities: vec![
        EntityV74 { stable_id: 1, sprite: Some(adaptive.clone().into()), sprite_shape_2d: Some(shape.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        EntityV74 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let old_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
    let current_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&current).unwrap();
    for (magic, payload, expected) in [
        (b"MSCENE73", old_bytes.as_slice(), sprite),
        (b"MSCENE74", current_bytes.as_slice(), adaptive),
    ] {
        let mut archive = rkyv::util::AlignedVec::<16>::new();
        archive.extend_from_slice(magic);
        archive.extend_from_slice(&payload);
        let scene = decode_scene_bin(&archive).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(scene.entities[0].sprite.as_ref(), Some(&expected));
        assert_eq!(scene.entities[0].sprite_shape_2d.as_ref(), Some(&shape));
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&particle));
        assert_eq!(scene.entities[1].parent_id, Some(1));
        assert!(scene.entities.iter().all(|entity| entity.navmesh_link_3d.is_none()));
    }
}

#[test]
fn scene_v76_preserves_polygon_camera_and_defaults_particle_limit() {
    let follow = SerializedCameraFollow2D {
        bounds_enabled: true, bounds_shape: me_render::CameraFollowBoundsShape::ConvexPolygon,
        bounds_vertices: vec![[-2.0, -2.0], [2.0, -2.0], [0.0, 2.0]], ..Default::default()
    };
    let link = crate::NavMeshLink3D { start: [1.0, 2.0, 3.0], end: [4.0, 2.0, 3.0], ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let old = CameraSceneV76 { schema_version: 76, entities: vec![CameraEntityV76 {
        stable_id: 1, active: true, camera_follow_2d: Some(follow.clone().into()), navmesh_link_3d: Some(link),
        particle_system_2d: Some(particle.clone().into()), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE76".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    let row = &scene.entities[0];
    assert_eq!(row.camera_follow_2d.as_ref(), Some(&follow));
    assert_eq!(row.navmesh_link_3d, Some(link));
    assert_eq!(row.particle_system_2d.as_ref(), Some(&particle));
}

#[test]
fn scene_v74_reads_both_parent_layouts() {
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), draw_mode: me_base::SpriteDrawMode::Tiled,
        tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.75, ..Default::default() };
    let mut particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    particle.limit_velocity.enabled = true;
    particle.limit_velocity.speed_limit = 4.0;

    let v74 = LimitSceneV74 { schema_version: 74, entities: vec![LimitEntityV74 {
        stable_id: 1, sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default()
    }], ..Default::default() };
    let v75 = LimitSceneV75 { schema_version: 75, entities: vec![LimitEntityV75 {
        stable_id: 1, sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default()
    }], ..Default::default() };
    for (magic, payload, tile_mode) in [
        (b"MSCENE74", rkyv::to_bytes::<rkyv::rancor::Error>(&v74).unwrap(), me_base::SpriteTileMode::Continuous),
        (b"MSCENE75", rkyv::to_bytes::<rkyv::rancor::Error>(&v75).unwrap(), me_base::SpriteTileMode::Adaptive),
    ] {
        let mut bytes = magic.to_vec();
        bytes.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.entities[0].sprite.as_ref().unwrap().tile_mode, tile_mode);
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&particle));
        scene.entities[0].sprite = Some(sprite.clone());
        let reopened = decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap();
        assert_eq!(reopened.entities[0].sprite.as_ref(), Some(&sprite));
        assert_eq!(reopened.entities[0].particle_system_2d.as_ref(), Some(&particle));
    }
}

#[test]
fn merged_archive_migrates_both_v77_layouts() {
    let particle = SerializedParticleSystem2D {
        prewarm: true,
        trails: Some(me_vfx::ParticleTrails2D::default()),
        limit_velocity: me_vfx::ParticleLimitVelocity2D { enabled: true, speed_limit: 4.0, dampen: 0.5 },
        ..Default::default()
    };
    let trails = TrailSceneV77 { schema_version: 77, entities: vec![
        TrailEntityV77 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        TrailEntityV77 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let limit = LimitSceneV77 { schema_version: 77, entities: vec![
        LimitEntityV77 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        LimitEntityV77 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    for (payload, expected) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&trails).unwrap(), SerializedParticleSystem2D {
            limit_velocity: Default::default(), ..particle.clone()
        }),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&limit).unwrap(), SerializedParticleSystem2D {
            trails: None, ..particle.clone()
        }),
    ] {
        let mut archive = rkyv::util::AlignedVec::<16>::new();
        archive.extend_from_slice(b"MSCENE77");
        archive.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&archive).unwrap();
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&expected));
        assert_eq!(scene.entities[1].parent_id, Some(1));
        scene.entities[0].particle_system_2d = Some(particle.clone());
        let saved = encode_scene_bin(&scene).unwrap();
        assert!(saved.starts_with(binary::SCENE_BIN_MAGIC));
        assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    }
}

#[test]
fn buoyancy_effector_archive_tests_migrate_v73_buoyancy_fields() {
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let old = BuoyancySceneV73 { schema_version: 73, entities: vec![BuoyancyEntityV73 {
        stable_id: 1, buoyancy_effector_2d: Some(buoyancy), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE73".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].stable_id, 1);
    assert_eq!(scene.entities[0].buoyancy_effector_2d, Some(buoyancy));
    assert!(scene.entities[0].sprite_shape_2d.is_none());
}

#[test]
fn buoyancy_effector_archive_tests_migrate_both_v74_layouts() {
    let shape = SerializedSpriteShape2D { edge_sprite_path: "Sprites/Edge.png".into(), ..Default::default() };
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), draw_mode: me_base::SpriteDrawMode::Tiled,
        tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.25, ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let old = BuoyancySceneV74 { schema_version: 74, entities: vec![BuoyancyEntityV74 {
        stable_id: 1, sprite_shape_2d: Some(shape.clone().into()), buoyancy_effector_2d: Some(buoyancy), ..Default::default()
    }], ..Default::default() };
    let adaptive = SceneV74 { schema_version: 74, entities: vec![EntityV74 {
        stable_id: 2, sprite_shape_2d: Some(shape.clone().into()), sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default()
    }], ..Default::default() };
    let decode = |payload: &[u8]| {
        let mut bytes = b"MSCENE74".to_vec();
        bytes.extend_from_slice(payload);
        let scene = decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        scene.entities.into_iter().next().unwrap()
    };
    let row = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    assert_eq!(row.stable_id, 1);
    assert_eq!(row.sprite_shape_2d.as_ref(), Some(&shape));
    assert_eq!(row.buoyancy_effector_2d, Some(buoyancy));
    let row = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&adaptive).unwrap());
    assert_eq!(row.stable_id, 2);
    assert_eq!(row.sprite_shape_2d, Some(shape));
    assert_eq!(row.sprite, Some(sprite));
    assert!(row.buoyancy_effector_2d.is_none());
    assert_eq!(row.particle_system_2d, Some(particle));
}

#[test]
fn buoyancy_effector_archive_tests_migrate_both_v75_layouts() {
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let link = crate::NavMeshLink3D { cost_multiplier: 2.0, ..Default::default() };
    let float = BuoyancySceneV75 { schema_version: 75, entities: vec![BuoyancyEntityV75 {
        stable_id: 1, buoyancy_effector_2d: Some(buoyancy), ..Default::default()
    }], ..Default::default() };
    let navigation = NavSceneV75 { schema_version: 75, entities: vec![NavEntityV75 {
        stable_id: 2, navmesh_link_3d: Some(link), ..Default::default()
    }], ..Default::default() };
    for (payload, stable_id, buoyancy, link) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&float).unwrap(), 1, Some(buoyancy), None),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&navigation).unwrap(), 2, None, Some(link)),
    ] {
        let mut bytes = b"MSCENE75".to_vec();
        bytes.extend_from_slice(&payload);
        let scene = decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(scene.entities[0].stable_id, stable_id);
        assert_eq!(scene.entities[0].buoyancy_effector_2d, buoyancy);
        assert_eq!(scene.entities[0].navmesh_link_3d, link);
    }
}

#[test]
fn buoyancy_effector_archive_tests_migrate_both_v76_layouts() {
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let link = crate::NavMeshLink3D { cost_multiplier: 2.0, ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let vertices = vec![[0.0, 0.0], [0.0, 4.0], [4.0, 0.0]];
    let old = BuoyancySceneV76 { schema_version: 76, entities: vec![BuoyancyEntityV76 {
        stable_id: 1, buoyancy_effector_2d: Some(buoyancy), navmesh_link_3d: Some(link),
        camera_follow_2d: Some(super::CameraFollowV72 { bounds_enabled: true, bounds_min: [-8.0, -1.0], bounds_max: [12.0, 3.0], ..Default::default() }),
        ..Default::default()
    }], ..Default::default() };
    let camera = CameraSceneV76 { schema_version: 76, entities: vec![CameraEntityV76 {
        stable_id: 2, navmesh_link_3d: Some(link), camera_follow_2d: Some(CameraFollowV76 { bounds_enabled: true,
            bounds_shape: CameraFollowBoundsShape::ConvexPolygon, bounds_vertices: vertices.clone(), ..Default::default() }),
        particle_system_2d: Some(particle.clone().into()),
        ..Default::default()
    }], ..Default::default() };
    for (payload, stable_id, buoyancy, shape, vertices) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap(), 1, Some(buoyancy), CameraFollowBoundsShape::Rectangle, Vec::new()),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&camera).unwrap(), 2, None, CameraFollowBoundsShape::ConvexPolygon, vertices),
    ] {
        let mut bytes = b"MSCENE76".to_vec();
        bytes.extend_from_slice(&payload);
        let scene = decode_scene_bin(&bytes).unwrap();
        let row = &scene.entities[0];
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(row.stable_id, stable_id);
        assert_eq!(row.buoyancy_effector_2d, buoyancy);
        assert_eq!(row.navmesh_link_3d, Some(link));
        assert_eq!(row.particle_system_2d.as_ref(), (stable_id == 2).then_some(&particle));
        let follow = row.camera_follow_2d.as_ref().unwrap();
        assert!(follow.bounds_enabled);
        assert_eq!(follow.bounds_shape, shape);
        assert_eq!(follow.bounds_vertices, vertices);
    }
}

#[test]
fn buoyancy_effector_archive_tests_preserve_polygon_camera_and_default_particle_limit() {
    let archived_follow = CameraFollowV76 {
        bounds_enabled: true, bounds_shape: me_render::CameraFollowBoundsShape::ConvexPolygon,
        bounds_vertices: vec![[-2.0, -2.0], [2.0, -2.0], [0.0, 2.0]], ..Default::default()
    };
    let expected_vertices = archived_follow.bounds_vertices.clone();
    let link = crate::NavMeshLink3D { start: [1.0, 2.0, 3.0], end: [4.0, 2.0, 3.0], ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let old = BuoyancySceneV77 { schema_version: 77, entities: vec![BuoyancyEntityV77 {
        stable_id: 1, active: true, camera_follow_2d: Some(archived_follow), navmesh_link_3d: Some(link),
        particle_system_2d: Some(particle.clone().into()), buoyancy_effector_2d: Some(buoyancy), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE77".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    let row = &scene.entities[0];
    let follow = row.camera_follow_2d.as_ref().unwrap();
    assert_eq!(follow.bounds_shape, CameraFollowBoundsShape::ConvexPolygon);
    assert_eq!(follow.bounds_vertices, expected_vertices);
    assert_eq!(row.navmesh_link_3d, Some(link));
    assert_eq!(row.particle_system_2d.as_ref(), Some(&particle));
    assert_eq!(row.buoyancy_effector_2d, Some(buoyancy));
}

#[test]
fn input_field_edit_style_reads_mscene84_and_round_trips_both_formats() {
    let original = SerializedUiInputField {
        text: "草稿".into(),
        text_entity: crate::CanvasEntityBinding::Missing(2),
        read_only: true,
        ..Default::default()
    };
    let old = SceneV84 { schema_version: 84, entities: vec![EntityV84 {
        stable_id: 1, ui_input_field: Some(original.clone().into()), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE84".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    let loaded = scene.entities[0].ui_input_field.as_ref().unwrap();
    assert_eq!(loaded, &original);
    assert_eq!(loaded.effective_edit_style(), crate::InputFieldEditStyle::default());
    assert!(!ron::to_string(&scene).unwrap().contains("edit_style"));
    let style = crate::InputFieldEditStyle {
        caret_color: [0.8, 0.1, 0.2, 1.0],
        selection_color: [0.1, 0.8, 0.2, 0.35],
        caret_blink_interval_ms: 0,
        caret_width: 4,
    };
    scene.entities[0].ui_input_field.as_mut().unwrap().set_edit_style(style);
    let bytes = encode_scene_bin(&scene).unwrap();
    assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&bytes).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
}
