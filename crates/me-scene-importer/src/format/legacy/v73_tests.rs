//! Legacy MSCENE73-MSCENE88 migration and round-trip tests.

use super::*;

#[test]
fn mesh_textures_upgrade_v88_without_guessing_sources() {
    let mesh = SerializedMeshRenderer::from(&MeshRenderer {
        albedo_tex: me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, normal_tex: 42, ..Default::default()
    });
    let old = SceneV88 {
        schema_version: 88,
        entities: vec![
            EntityV88 { stable_id: 1, mesh: Some(mesh.clone()), prefab_audio_tracked: true, ..Default::default() },
            EntityV88 { stable_id: 2, mesh: Some(SerializedMeshRenderer { albedo_tex: 18, ..mesh.clone() }), ..Default::default() },
        ],
        ..Default::default()
    };
    let mut bytes = b"MSCENE88".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let preview = binary::read_binary_scene_preview(&bytes, 2, || false).unwrap();
    assert_eq!(preview[0].mesh.as_ref(), Some(&mesh));
    assert!(preview.iter().all(|node| node.mesh_textures.is_none()));
    let upgraded = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
    assert!(upgraded.entities[0].prefab_audio_tracked);
    assert!(!upgraded.entities[1].prefab_audio_tracked);
    assert_eq!(upgraded.entities[0].mesh.as_ref(), Some(&mesh));
    assert_eq!(upgraded.entities[1].mesh.as_ref().unwrap().albedo_tex, 18);
    assert!(upgraded.entities.iter().all(|row| row.mesh_textures.is_none()));
    let mut old_text = upgraded.clone();
    old_text.schema_version = 88;
    let ron = ron::to_string(&old_text).unwrap();
    assert!(!ron.contains("mesh_textures"));
    assert_eq!(decode_scene_ron(&ron).unwrap(), upgraded);
    assert_eq!(binary::decode_scene_bin(&encode_scene_bin(&upgraded).unwrap()).unwrap(), upgraded);
}

#[test]
fn prefab_audio_mscene87_untracked_legacy_survives_version_88_round_trip() {
    let source = SerializedAudioSource { volume: 0.375, pitch: 1.25, ..Default::default() };
    let listener = SerializedAudioListener { enabled: false };
    let old = SceneV87 { schema_version: 87, entities: vec![EntityV87 {
        stable_id: 1, name: "Legacy audio".into(),
        audio_source: Some(source.clone()), audio_listener: Some(listener),
        prefab_link: Some(crate::SerializedPrefabLink {
            source: crate::PrefabSourceRef { guid: None, path: "assets/Audio.prefab.ron".into() },
            instance_root_id: 1, source_entity_id: 10, overridden_fields: Default::default(),
        }),
        ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE87".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    assert!(!scene.entities[0].prefab_audio_tracked);
    assert_eq!(scene.entities[0].audio_source.as_ref(), Some(&source));
    assert_eq!(scene.entities[0].audio_listener, Some(listener));
    let keys = &scene.entities[0].prefab_link.as_ref().unwrap().overridden_fields;
    assert_eq!(keys.len(), 1);
    assert!(keys.iter().all(|key| crate::prefab_diff::is_override_metadata(key)));
    let mut legacy = scene.clone();
    legacy.schema_version = 87;
    let ron = ron::to_string(&legacy).unwrap();
    assert!(!ron.contains("prefab_audio_tracked"));
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);
    for tracked in [false, true] {
        scene.entities[0].prefab_audio_tracked = tracked;
        let bytes = encode_scene_bin(&scene).unwrap();
        assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
        assert_eq!(binary::decode_scene_bin(&bytes).unwrap(), scene);
        assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
    }
}

#[test]
fn end_edit_mscene86_defaults_preserve_submit_and_round_trip() {
    use crate::InputTextBinding;
    let input = SerializedUiInputField {
        text: "draft".into(),
        on_submit: InputTextBinding::ScriptCallback { fn_name: "submit".into() },
        on_value_changed: InputTextBinding::SyncText { target_name: "Echo".into(), prefix: String::new() },
        ..Default::default()
    };
    let text = UiText { underline: true, strikethrough: true, ..Default::default() };
    let old = SceneV86 { schema_version: 86, entities: vec![EntityV86 {
        stable_id: 1, ui_input_field: Some(input.clone().into()), ..Default::default()
    }, EntityV86 { stable_id: 2, ui_text: Some(text.clone().into()), ..Default::default() }], ..Default::default() };
    let mut bytes = b"MSCENE86".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.entities[0].ui_input_field.as_ref(), Some(&input));
    assert_eq!(scene.entities[1].ui_text.as_ref(), Some(&text));
    let mut legacy = scene.clone();
    legacy.schema_version = 86;
    let ron = ron::to_string(&legacy).unwrap();
    assert!(!ron.contains("on_end_edit"));
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);
    scene.entities[0].ui_input_field.as_mut().unwrap().on_end_edit = InputTextBinding::ScriptCallback { fn_name: "endEdit".into() };
    let bytes = encode_scene_bin(&scene).unwrap();
    assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&bytes).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
}

#[test]
fn text_lines_mscene85_preserves_auto_size_and_input_style_before_round_trip() {
    let text = UiText { text: "<link=a>Text</link>".into(), rich_text: true,
        auto_size: crate::UiTextAutoSize { enabled: true, min: 8.0, max: 40.0 }, ..Default::default() };
    let mut input = SerializedUiInputField::default();
    input.set_edit_style(crate::InputFieldEditStyle { caret_blink_interval_ms: 123, ..Default::default() });
    let old = SceneV85 { schema_version: 85, entities: vec![EntityV85 {
        stable_id: 1, ui_text: Some(text.clone().into()), ..Default::default()
    }, EntityV85 { stable_id: 2, ui_input_field: Some(input.clone().into()), ..Default::default() }], ..Default::default() };
    let mut bytes = b"MSCENE85".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.entities[0].ui_text.as_ref(), Some(&text));
    assert_eq!(scene.entities[1].ui_input_field.as_ref(), Some(&input));
    let mut legacy = scene.clone();
    legacy.schema_version = 85;
    let ron = ron::to_string(&legacy).unwrap();
    assert!(!ron.contains("underline") && !ron.contains("strikethrough"));
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);
    let styled = scene.entities[0].ui_text.as_mut().unwrap();
    styled.underline = true;
    styled.strikethrough = true;
    let bytes = encode_scene_bin(&scene).unwrap();
    assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&bytes).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
}

#[test]
fn v83_text_auto_size_is_opt_in_and_round_trips_both_formats() {
    let text = UiText { text: "<b>Label</b>".into(), rich_text: true, raycast_padding: [1.0, -2.0, 0.0, 3.0], ..Default::default() };
    let image = UiImage { raycast_padding: [1.0; 4], ..Default::default() };
    let old = SceneV83 { schema_version: 83, entities: vec![EntityV83 {
        stable_id: 1, ui_image: Some(image.clone().into()), ui_text: Some(text.clone().into()), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE83".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.entities[0].ui_image.as_ref(), Some(&image));
    assert_eq!(scene.entities[0].ui_text.as_ref(), Some(&text));
    assert!(!ron::to_string(&scene).unwrap().contains("auto_size"));
    scene.entities[0].ui_text.as_mut().unwrap().auto_size = crate::UiTextAutoSize { enabled: true, min: 8.5, max: 31.0 };
    let output = encode_scene_bin(&scene).unwrap();
    assert_eq!(&output[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&output).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
}

#[test]
fn v82_frozen_graphics_migrate_with_zero_raycast_padding_and_keep_static_source() {
    let image = UiImage { sprite_path: "assets/Icon.png".into(), raycast_target: false, alpha_hit_threshold: Some(0.25), ..Default::default() };
    let text = UiText { text: "Click".into(), raycast_target: true, rich_text: true, ..Default::default() };
    let binding = crate::skinning_3d::StaticMesh3D { model_guid: None, model_path: "assets/Example.glb".into() };
    let old = SceneV82 { schema_version: 82, entities: vec![EntityV82 {
        stable_id: 82, ui_image: Some(image.clone().into()), ui_text: Some(text.clone().into()), static_mesh_3d: Some(binding.clone()),
        mesh: Some(SerializedMeshRenderer::from(&MeshRenderer { mesh_id: 0, ..Default::default() })),
        ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE82".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    let mut old_ron = scene.clone();
    old_ron.schema_version = 82;
    let old_ron = ron::to_string(&old_ron).unwrap();
    assert!(!old_ron.contains("raycast_padding"));
    assert_eq!(decode_scene_ron(&old_ron).unwrap(), scene);
    let row = &mut scene.entities[0];
    assert_eq!(row.ui_image.as_ref(), Some(&image));
    assert_eq!(row.ui_text.as_ref(), Some(&text));
    assert_eq!(row.static_mesh_3d.as_ref(), Some(&binding));
    row.ui_image.as_mut().unwrap().raycast_padding = [1.0, 2.0, 3.0, 4.0];
    row.ui_text.as_mut().unwrap().raycast_padding = [-5.0, 0.0, -7.0, 8.0];
    let output = encode_scene_bin(&scene).unwrap();
    assert_eq!(&output[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&output).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
}

#[test]
fn v81_retains_spot_and_collider_material_without_guessing_a_static_source() {
    let old = SceneV81 { schema_version: 81, entities: vec![EntityV81 {
        stable_id: 112, spot_light: Some(Default::default()), collider_material_3d: Some(Default::default()),
        animator_controller: Some(SerializedAnimatorController::from(&me_anim::AnimatorController::default()).try_into().unwrap()),
        timeline_player: Some(SerializedTimelinePlayerV103 { duration: 2.0, looping: true, curve_mode: Default::default(),
            translation_keys: vec![(0.25, [1.0; 3])], rotation_keys: vec![], scale_keys: vec![] }),
        mesh: Some(SerializedMeshRenderer::from(&MeshRenderer { mesh_id: 11, ..Default::default() })), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE81".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = crate::format::binary::decode_scene_bin(&bytes).unwrap();
    let row = &scene.entities[0];
    assert_eq!(row.stable_id, 112);
    assert!(row.spot_light.is_some() && row.collider_material_3d.is_some());
    assert!(row.static_mesh_3d.is_none());
    assert!(row.animator_controller.is_some());
    assert_eq!(row.timeline_player.as_ref().unwrap().translation_keys, [(0.25, [1.0; 3])]);
    assert_eq!(row.mesh.as_ref().unwrap().mesh_id, 11);
    let output = encode_scene_bin(&scene).unwrap();
    assert_eq!(&output[..8], binary::SCENE_BIN_MAGIC);
    assert_eq!(crate::format::binary::decode_scene_bin(&output).unwrap(), scene);
}

#[test]
fn both_v80_layouts_retain_components_and_default_new_fields() {
    let old = SceneV80 { schema_version: 80, entities: vec![EntityV80 {
        stable_id: 31, one_way_platform_2d: Some(Default::default()), ..Default::default()
    }], ..Default::default() };
    let spot = SpotSceneV80 { schema_version: 80, entities: vec![SpotEntityV80 {
        stable_id: 31, one_way_platform_2d: Some(Default::default()), spot_light: Some(Default::default()), ..Default::default()
    }], ..Default::default() };
    for (has_spot, payload) in [(false, rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap()),
                                (true, rkyv::to_bytes::<rkyv::rancor::Error>(&spot).unwrap())] {
        let mut bytes = b"MSCENE80".to_vec();
        bytes.extend_from_slice(&payload);
        let scene = crate::format::binary::decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        let record = &scene.entities[0];
        assert_eq!(record.stable_id, 31);
        assert_eq!(record.spot_light.is_some(), has_spot);
        assert!(record.one_way_platform_2d.is_some());
        assert!(record.timeline_player.is_none() && record.animator_controller.is_none() && record.collider_material_3d.is_none());
        let mut upgraded = scene;
        upgraded.entities[0].collider_material_3d = Some(Default::default());
        let output = encode_scene_bin(&upgraded).unwrap();
        assert_eq!(crate::format::binary::decode_scene_bin(&output).unwrap(), upgraded);
    }
}

#[test]
fn v79_defaults_to_two_way_without_losing_existing_components() {
    let scene = SceneV79 { schema_version: 79, entities: vec![EntityV79 { stable_id: 1, buoyancy_effector_2d: Some(Default::default()), ..Default::default() }], ..Default::default() };
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap();
    let migrated = decode_bin_v79(&bytes).unwrap();
    assert!(migrated.entities[0].one_way_platform_2d.is_none());
    assert!(migrated.entities[0].spot_light.is_none());
    assert!(migrated.entities[0].buoyancy_effector_2d.is_some());
}

#[test]
fn merged_archive_migrates_both_v78_layouts_and_saves_combined_data() {
    let limit = me_vfx::ParticleLimitVelocity2D { enabled: true, speed_limit: 2.0, dampen: 0.5 };
    let trails = me_vfx::ParticleTrails2D::default();
    let particle = SerializedParticleSystem2D { limit_velocity: limit, trails: Some(trails.clone()), ..Default::default() };
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let link = crate::NavMeshLink3D { cost_multiplier: 2.0, ..Default::default() };
    let with_trails = TrailLimitSceneV78 { schema_version: 78, entities: vec![
        TrailLimitEntityV78 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), navmesh_link_3d: Some(link), ..Default::default() },
        TrailLimitEntityV78 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let with_buoyancy = BuoyancySceneV78 { schema_version: 78, entities: vec![
        BuoyancyEntityV78 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), buoyancy_effector_2d: Some(buoyancy),
            navmesh_link_3d: Some(link), ..Default::default() },
        BuoyancyEntityV78 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    for (payload, expected_trails, expected_buoyancy) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&with_trails).unwrap(), Some(trails), None),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&with_buoyancy).unwrap(), None, Some(buoyancy)),
    ] {
        let mut bytes = b"MSCENE78".to_vec();
        bytes.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&bytes).unwrap();
        let row = &scene.entities[0];
        assert_eq!(row.particle_system_2d, Some(SerializedParticleSystem2D { trails: expected_trails, ..particle.clone() }));
        assert_eq!(row.buoyancy_effector_2d, expected_buoyancy);
        assert_eq!(row.navmesh_link_3d, Some(link));
        assert_eq!(scene.entities[1].parent_id, Some(1));

        scene.entities[0].particle_system_2d = Some(particle.clone());
        scene.entities[0].buoyancy_effector_2d = Some(buoyancy);
        let bytes = encode_scene_bin(&scene).unwrap();
        assert!(bytes.starts_with(binary::SCENE_BIN_MAGIC));
        let saved = decode_scene_bin(&bytes).unwrap();
        assert_eq!(saved.entities[0].particle_system_2d.as_ref(), Some(&particle));
        assert_eq!(saved.entities[0].buoyancy_effector_2d, Some(buoyancy));
        assert_eq!(saved.entities[0].navmesh_link_3d, Some(link));
    }
}

#[test]
fn camera_follow_v75_preserves_rectangle_and_navigation_link() {
    use me_render::CameraFollowBoundsShape;

    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), sprite_slice_id: 9,
        draw_mode: me_base::SpriteDrawMode::Tiled, tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.75, ..Default::default() };
    let link = crate::NavMeshLink3D { start: [1.0, 2.0, 3.0], end: [4.0, 2.0, 3.0], bidirectional: false, cost_multiplier: 2.0, ..Default::default() };
    let old = NavSceneV75 { schema_version: 75, entities: vec![NavEntityV75 {
        stable_id: 1, active: true, sprite: Some(sprite.clone().into()), navmesh_link_3d: Some(link),
        camera_follow_2d: Some(super::CameraFollowV72 {
            enabled: true, bounds_enabled: true, bounds_min: [-8.0, -1.0], bounds_max: [12.0, 3.0], ..Default::default()
        }), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE75".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    let row = &scene.entities[0];
    assert_eq!(row.sprite.as_ref(), Some(&sprite));
    assert_eq!(row.navmesh_link_3d, Some(link));
    let follow = row.camera_follow_2d.as_ref().unwrap();
    assert!(follow.bounds_enabled && follow.bounds_vertices.is_empty());
    assert_eq!(follow.bounds_shape, CameraFollowBoundsShape::Rectangle);
    assert_eq!((follow.bounds_min, follow.bounds_max), ([-8.0, -1.0], [12.0, 3.0]));
    let resaved = encode_scene_bin(&scene).unwrap();
    assert!(resaved.starts_with(binary::SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&resaved).unwrap(), scene);
}

#[test]
fn merged_archive_migrates_particle_trails_and_navigation_links() {
    let particle = SerializedParticleSystem2D { prewarm: true, trails: Some(me_vfx::ParticleTrails2D::default()), ..Default::default() };
    let legacy_particle = SerializedParticleSystem2D { trails: None, ..particle.clone() };
    let link = crate::NavMeshLink3D { cost_multiplier: 0.75, ..Default::default() };
    let old_trails = TrailSceneV73 { schema_version: 73, entities: vec![
        TrailEntityV73 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        TrailEntityV73 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let trails = TrailSceneV75 { schema_version: 75, entities: vec![
        TrailEntityV75 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        TrailEntityV75 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let navigation = NavSceneV75 { schema_version: 75, entities: vec![
        NavEntityV75 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        NavEntityV75 { stable_id: 2, parent_id: Some(1), navmesh_link_3d: Some(link), ..Default::default() },
    ], ..Default::default() };
    for (magic, payload, nav_link) in [
        (b"MSCENE73", rkyv::to_bytes::<rkyv::rancor::Error>(&old_trails).unwrap(), None),
        (b"MSCENE75", rkyv::to_bytes::<rkyv::rancor::Error>(&trails).unwrap(), None),
        (b"MSCENE75", rkyv::to_bytes::<rkyv::rancor::Error>(&navigation).unwrap(), Some(link)),
    ] {
        let mut archive = rkyv::util::AlignedVec::<16>::new();
        archive.extend_from_slice(magic);
        archive.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&archive).unwrap();
        let expected = if nav_link.is_some() { &legacy_particle } else { &particle };
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(expected));
        assert_eq!(scene.entities[1].parent_id, Some(1));
        assert_eq!(scene.entities[1].navmesh_link_3d, nav_link);

        scene.entities[0].particle_system_2d = Some(particle.clone());
        scene.entities[1].navmesh_link_3d = Some(link);
        let saved = encode_scene_bin(&scene).unwrap();
        assert!(saved.starts_with(binary::SCENE_BIN_MAGIC));
        assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    }
}

#[test]
fn merged_archive_migrates_both_v76_layouts_and_saves_combined_data() {
    let particle = SerializedParticleSystem2D { trails: Some(me_vfx::ParticleTrails2D::default()), ..Default::default() };
    let camera = SerializedCameraFollow2D { bounds_enabled: true, bounds_shape: me_render::CameraFollowBoundsShape::ConvexPolygon,
        bounds_vertices: vec![[0.0, 0.0], [4.0, 0.0], [0.0, 4.0]], ..Default::default() };
    let link = crate::NavMeshLink3D::default();
    let camera_archive = CameraSceneV76 { schema_version: 76, entities: vec![
        CameraEntityV76 { stable_id: 1, camera_follow_2d: Some(camera.clone().into()), ..Default::default() },
        CameraEntityV76 { stable_id: 2, parent_id: Some(1), navmesh_link_3d: Some(link), ..Default::default() },
    ], ..Default::default() };
    let trail_archive = TrailSceneV76 { schema_version: 76, entities: vec![
        TrailEntityV76 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        TrailEntityV76 { stable_id: 2, parent_id: Some(1), navmesh_link_3d: Some(link), ..Default::default() },
    ], ..Default::default() };
    for (payload, expected_camera, expected_particle) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&camera_archive).unwrap(), Some(&camera), None),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&trail_archive).unwrap(), None, Some(&particle)),
    ] {
        let mut archive = rkyv::util::AlignedVec::<16>::new();
        archive.extend_from_slice(b"MSCENE76");
        archive.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&archive).unwrap();
        assert_eq!(scene.entities[0].camera_follow_2d.as_ref(), expected_camera);
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), expected_particle);
        assert_eq!(scene.entities[1].parent_id, Some(1));
        assert_eq!(scene.entities[1].navmesh_link_3d, Some(link));
        scene.entities[0].camera_follow_2d = Some(camera.clone());
        scene.entities[0].particle_system_2d = Some(particle.clone());
        let saved = encode_scene_bin(&scene).unwrap();
        assert!(saved.starts_with(binary::SCENE_BIN_MAGIC));
        assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    }
}
