//! Round-trip, snapshot, transaction, terrain physics collider, lightmap bake/sidecar,
//! and script host tests for Wave 11 (v112 · `MSCEN112`).

use crate::format::{
    SCENE_BIN_MAGIC, SCENE_SCHEMA_VERSION, capture_scene_document, decode_scene_bin,
    encode_scene_bin, restore_scene_snapshot,
};
use crate::lightmap_bake::{
    BakedLightmapRuntimeMesh3D, bake_world_lightmaps, build_bake_scene_input,
    builtin_mesh_vertices, clear_baked_lightmap_components, clear_lightmap_sidecar,
    lightmap_sidecar_path, load_lightmap_sidecar, save_lightmap_sidecar,
};
use crate::prefab_diff::{
    PrefabFieldId, copy_prefab_field, diff_prefab_instance, track_prefab_edits,
};
use crate::terrain_runtime::TerrainColliderSync3D;
#[cfg(feature = "physics-3d")]
use crate::terrain_runtime::sync_terrain_colliders;
use crate::{
    PlayWorldSnapshot, SceneActive, SceneOp, SceneScriptHost, SceneStatic, TransactionBatch,
    TransactionLog,
};
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity, World, WorldTransform};
use me_render::{
    BakedLightmap3D, DirectionalLight, LightmapBakeMode, LightmapBakeSettings, MeshRenderer,
    PointLight, SceneEnvironment, SpotLight, Terrain3D, TerrainFoliageInstance3D,
    TerrainFoliagePrototype3D,
};
use me_script::ScriptHostAdapter;
use std::collections::HashMap;

fn sample_terrain() -> Terrain3D {
    let mut terrain = Terrain3D {
        size_x: 32.0,
        size_z: 32.0,
        max_height: 12.0,
        resolution: 17,
        ..Default::default()
    };
    terrain.generate_rolling_hills(8.0, 42);
    terrain.foliage_prototypes.push(TerrainFoliagePrototype3D {
        name: "Pine".into(),
        builtin_mesh_id: 4,
        ..Default::default()
    });
    terrain.foliage_instances.push(TerrainFoliageInstance3D {
        prototype_index: 0,
        local_xz: [1.5, -2.0],
        yaw_rad: 0.75,
        scale: 1.1,
        wind_phase: 0.25,
    });
    terrain
}

fn sample_baked_lightmap() -> BakedLightmap3D {
    BakedLightmap3D {
        enabled: true,
        slice: 1,
        uv_scale: [0.5, 0.25],
        uv_offset: [0.1, 0.2],
        intensity: 1.25,
        mode: 1,
    }
}

#[test]
fn v112_binary_and_ron_round_trip_terrain_and_baked_lightmap() {
    let mut world = World::new();
    let terrain = sample_terrain();
    let lightmap = sample_baked_lightmap();

    let terrain_entity = world
        .spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, terrain.clone()))
        .id();
    let mesh_entity = world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            MeshRenderer {
                mesh_id: 999,
                ..Default::default()
            },
            BakedLightmapRuntimeMesh3D {
                original_mesh_id: 0,
                lightmapped_mesh_id: 999,
            },
            lightmap,
        ))
        .id();
    let _ = (terrain_entity, mesh_entity);

    let doc = capture_scene_document(&mut world, "v112-roundtrip");
    assert_eq!(doc.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(doc.schema_version, 112);

    let terrain_rec = doc
        .entities
        .iter()
        .find(|r| r.terrain_3d.is_some())
        .expect("terrain record");
    assert_eq!(terrain_rec.terrain_3d.as_ref(), Some(&terrain));

    let mesh_rec = doc
        .entities
        .iter()
        .find(|r| r.baked_lightmap_3d.is_some())
        .expect("lightmapped mesh record");
    assert_eq!(mesh_rec.baked_lightmap_3d, Some(lightmap));
    // Must serialize original_mesh_id (0), never ephemeral runtime lightmapped_mesh_id (999).
    assert_eq!(mesh_rec.mesh.as_ref().unwrap().mesh_id, 0);

    let bin = encode_scene_bin(&doc).expect("encode v112 bin");
    assert!(bin.starts_with(SCENE_BIN_MAGIC));
    assert!(bin.starts_with(b"MSCEN112"));
    let decoded_bin = decode_scene_bin(&bin).expect("decode v112 bin");
    assert_eq!(
        decoded_bin
            .entities
            .iter()
            .find(|r| r.terrain_3d.is_some())
            .and_then(|r| r.terrain_3d.as_ref()),
        Some(&terrain)
    );
    assert_eq!(
        decoded_bin
            .entities
            .iter()
            .find(|r| r.baked_lightmap_3d.is_some())
            .and_then(|r| r.baked_lightmap_3d),
        Some(lightmap)
    );

    #[cfg(feature = "ron-format")]
    {
        let ron_text =
            ron::ser::to_string_pretty(&doc, ron::ser::PrettyConfig::default()).expect("encode ron");
        assert!(ron_text.contains("terrain_3d"));
        assert!(ron_text.contains("baked_lightmap_3d"));
        let decoded_ron = crate::format::decode_scene_ron(&ron_text).expect("decode ron");
        assert_eq!(
            decoded_ron
                .entities
                .iter()
                .find(|r| r.terrain_3d.is_some())
                .and_then(|r| r.terrain_3d.as_ref()),
            Some(&terrain)
        );
        assert_eq!(
            decoded_ron
                .entities
                .iter()
                .find(|r| r.baked_lightmap_3d.is_some())
                .and_then(|r| r.baked_lightmap_3d),
            Some(lightmap)
        );
    }

    let mut restored = World::new();
    restore_scene_snapshot(&mut restored, &decoded_bin);
    assert_eq!(restored.query::<&Terrain3D>().iter(&restored).next(), Some(&terrain));
    assert_eq!(
        restored.query::<&BakedLightmap3D>().iter(&restored).next(),
        Some(&lightmap)
    );
}

#[test]
fn v112_play_snapshot_preserves_terrain_lightmap_and_runtime_mesh() {
    let mut world = World::new();
    let terrain = sample_terrain();
    let lightmap = sample_baked_lightmap();
    let rt = BakedLightmapRuntimeMesh3D {
        original_mesh_id: 2,
        lightmapped_mesh_id: 42,
    };

    let e_terrain = world
        .spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, terrain.clone()))
        .id();
    let e_mesh = world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            MeshRenderer {
                mesh_id: 42,
                ..Default::default()
            },
            lightmap,
            rt,
        ))
        .id();

    let snap = PlayWorldSnapshot::capture(&mut world, "play-v112");
    world.entity_mut(e_terrain).remove::<Terrain3D>();
    world
        .entity_mut(e_mesh)
        .remove::<(BakedLightmap3D, BakedLightmapRuntimeMesh3D)>();

    snap.restore(&mut world);
    assert_eq!(world.query::<&Terrain3D>().iter(&world).next(), Some(&terrain));
    assert_eq!(
        world.query::<&BakedLightmap3D>().iter(&world).next(),
        Some(&lightmap)
    );
    let restored_rt = world
        .query::<&BakedLightmapRuntimeMesh3D>()
        .iter(&world)
        .next()
        .copied()
        .expect("runtime mesh restored");
    assert_eq!(restored_rt, rt);
    let restored_mr = world.query::<&MeshRenderer>().iter(&world).next().unwrap();
    assert_eq!(restored_mr.mesh_id, 42);
}

#[test]
fn v112_transactions_apply_undo_redo_and_invalidate_terrain_sync() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let e = world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            TerrainColliderSync3D { synced_revision: 1 },
        ))
        .id();
    let terrain = sample_terrain();
    let lightmap = sample_baked_lightmap();

    log.apply(
        &mut world,
        TransactionBatch {
            label: "Set Wave 11 components".into(),
            ops: vec![
                SceneOp::SetTerrain3D {
                    entity_bits: e.to_bits(),
                    value: Some(Box::new(terrain.clone())),
                },
                SceneOp::SetBakedLightmap3D {
                    entity_bits: e.to_bits(),
                    value: Some(lightmap),
                },
            ],
        },
    )
    .expect("apply valid");

    assert_eq!(world.get::<Terrain3D>(e), Some(&terrain));
    assert_eq!(world.get::<BakedLightmap3D>(e), Some(&lightmap));
    assert!(
        world.get::<TerrainColliderSync3D>(e).is_none(),
        "SetTerrain3D must invalidate TerrainColliderSync3D"
    );

    log.undo(&mut world).expect("undo");
    assert!(world.get::<Terrain3D>(e).is_none());
    assert!(world.get::<BakedLightmap3D>(e).is_none());

    log.redo(&mut world).expect("redo");
    assert_eq!(world.get::<Terrain3D>(e), Some(&terrain));
    assert_eq!(world.get::<BakedLightmap3D>(e), Some(&lightmap));

    // Reject invalid values without mutating live state.
    let mut bad_terrain = terrain.clone();
    bad_terrain.size_x = -5.0;
    assert!(
        log.apply(
            &mut world,
            TransactionBatch {
                label: "Bad terrain".into(),
                ops: vec![SceneOp::SetTerrain3D {
                    entity_bits: e.to_bits(),
                    value: Some(Box::new(bad_terrain)),
                }],
            },
        )
        .is_err()
    );
    let mut bad_lm = lightmap;
    bad_lm.intensity = f32::NAN;
    assert!(
        log.apply(
            &mut world,
            TransactionBatch {
                label: "Bad lightmap".into(),
                ops: vec![SceneOp::SetBakedLightmap3D {
                    entity_bits: e.to_bits(),
                    value: Some(bad_lm),
                }],
            },
        )
        .is_err()
    );
    assert_eq!(world.get::<Terrain3D>(e), Some(&terrain));
    assert_eq!(world.get::<BakedLightmap3D>(e), Some(&lightmap));
}

#[test]
fn v112_prefab_diff_override_and_revert_for_lightmap() {
    let mut world = World::new();
    let lm = sample_baked_lightmap();
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, lm));
    let source = capture_scene_document(&mut world, "src").entities.pop().unwrap();
    let mut before = source.clone();
    before.prefab_link = Some(crate::SerializedPrefabLink {
        source: crate::PrefabSourceRef {
            guid: None,
            path: "assets/p.mprefab.ron".into(),
        },
        instance_root_id: before.stable_id,
        source_entity_id: source.stable_id,
        overridden_fields: Default::default(),
    });
    let mut instance = before.clone();
    let map = HashMap::from([(source.stable_id, instance.stable_id)]);
    let mut modified = lm;
    modified.intensity = 2.0;
    instance.baked_lightmap_3d = Some(modified);

    let tracked = track_prefab_edits(&before, &instance, Some(&source), &map).expect("track");
    assert!(tracked.has_effective_change);
    assert!(tracked.overridden_fields.contains("baked_lightmap_3d.intensity"));

    let field: PrefabFieldId = "baked_lightmap_3d.intensity".parse().expect("parse field");
    copy_prefab_field(&mut instance, &source, &map, &field).expect("revert");
    assert_eq!(instance.baked_lightmap_3d, Some(lm));
    assert!(diff_prefab_instance(&instance, Some(&source), &map).expect("clean").is_empty());
}

#[cfg(feature = "physics-3d")]
#[test]
fn sync_terrain_colliders_hits_sculpted_terrain_with_physics_raycast() {
    let mut world = World::new();
    world.insert_resource(me_physics::PhysicsWorld3D::default());
    world.insert_resource(me_physics::PhysicsSettings3D::default());
    let terrain = sample_terrain();
    let expected_y = terrain.sample_height_local(0.0, 0.0);

    let entity = world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            terrain,
        ))
        .id();

    let updated = sync_terrain_colliders(&mut world);
    assert_eq!(updated, 1);
    assert!(matches!(
        world.get::<me_physics::ColliderGeometry3D>(entity),
        Some(me_physics::ColliderGeometry3D::HeightField { .. })
    ));
    // Re-running with unchanged revision is a no-op.
    assert_eq!(sync_terrain_colliders(&mut world), 0);

    me_physics::sync_bodies_and_colliders_3d(&mut world);
    let physics = world.resource::<me_physics::PhysicsWorld3D>();
    let hit = physics
        .raycast(Vec3::new(0.0, 30.0, 0.0), Vec3::NEG_Y, 60.0)
        .expect("raycast must hit sculpted terrain heightfield");
    assert_eq!(hit.entity, Some(entity));
    assert!(
        (hit.point.y - expected_y).abs() < 0.05,
        "expected terrain hit y={expected_y}, got {}",
        hit.point.y
    );

    // Disabling collision removes HeightField and sync marker cleanly.
    world.get_mut::<Terrain3D>(entity).unwrap().collision_enabled = false;
    assert_eq!(sync_terrain_colliders(&mut world), 1);
    assert!(world.get::<TerrainColliderSync3D>(entity).is_none());
    assert!(world.get::<me_physics::ColliderGeometry3D>(entity).is_none());
}

#[test]
fn bake_world_lightmaps_and_sidecar_roundtrip() {
    assert!(builtin_mesh_vertices(0).is_some());
    assert!(builtin_mesh_vertices(6).is_none());

    let mut world = World::new();
    world.spawn((
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        SceneStatic(true),
        MeshRenderer {
            mesh_id: 2, // Plane
            base_color: [0.8, 0.8, 0.8, 1.0],
            ..Default::default()
        },
    ));
    world.spawn((
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        DirectionalLight::default(),
    ));
    world.spawn((
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        sample_terrain(),
    ));

    let settings = LightmapBakeSettings {
        resolution: 32,
        max_slices: 1,
        texels_per_unit: 0.5,
        chart_padding: 1,
        bounces: 1,
        hemisphere_samples: 8,
        denoise: false,
        mode: LightmapBakeMode::IndirectOnly,
        ..Default::default()
    };

    let atlas = bake_world_lightmaps(&mut world, &SceneEnvironment::default(), &settings, None, &|_| None)
        .expect("bake world lightmaps");
    assert_eq!(atlas.resolution, 32);
    assert_eq!(atlas.entities.len(), 1);
    assert!(!atlas.slices_rgba16f.is_empty());

    let unique_dir = std::env::temp_dir().join(format!("mengine-v112-lm-{}", std::process::id()));
    let scene_path = unique_dir.join("Main.mscene.ron");
    let expected_sidecar = unique_dir.join("Main.lightmaps.melm");
    assert_eq!(lightmap_sidecar_path(&scene_path), expected_sidecar);

    let saved = save_lightmap_sidecar(&scene_path, &atlas).expect("save sidecar");
    assert_eq!(saved, expected_sidecar);
    let loaded = load_lightmap_sidecar(&scene_path)
        .expect("load sidecar")
        .expect("sidecar should exist");
    assert_eq!(loaded, atlas);

    clear_lightmap_sidecar(&scene_path).expect("clear sidecar");
    assert!(load_lightmap_sidecar(&scene_path).expect("load absent").is_none());
    let _ = std::fs::remove_dir_all(&unique_dir);
}

#[test]
fn script_host_queries_terrain_and_reports_wave11_components() {
    let mut world = World::new();
    let terrain = sample_terrain();
    let expected_h = terrain.sample_height_local(1.0, -1.0);
    let expected_n = terrain.sample_normal_local(1.0, -1.0);
    let e = world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            terrain,
            sample_baked_lightmap(),
        ))
        .id();
    let plain = world
        .spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY))
        .id();

    let host = SceneScriptHost;
    let h = host
        .sample_terrain_height(&world, e, 1.0, -1.0)
        .expect("terrain height");
    assert!((h - expected_h).abs() < 1e-4);
    let n = host
        .sample_terrain_normal(&world, e, 1.0, -1.0)
        .expect("terrain normal");
    assert!(Vec3::from_array(n).dot(expected_n) > 0.999);
    assert!(host.sample_terrain_height(&world, e, 999.0, 0.0).is_none());
    assert!(host.sample_terrain_height(&world, plain, 0.0, 0.0).is_none());

    assert!(host.has_runtime_component(&world, e, me_script::ScriptRuntimeComponent::Terrain3D));
    assert!(host.has_runtime_component(&world, e, me_script::ScriptRuntimeComponent::BakedLightmap3D));
    assert!(!host.has_runtime_component(&world, plain, me_script::ScriptRuntimeComponent::Terrain3D));
    assert!(!host.has_runtime_component(&world, plain, me_script::ScriptRuntimeComponent::BakedLightmap3D));
}

#[test]
fn lightmap_bake_excludes_inactive_ancestors_and_clears_stale_components() {
    let mut world = World::new();
    let inactive_parent = world
        .spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneActive(false)))
        .id();
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(inactive_parent), SceneStatic(true), MeshRenderer { mesh_id: 2, ..Default::default() }));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(inactive_parent), sample_terrain()));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(inactive_parent), DirectionalLight::default()));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(inactive_parent), PointLight::default()));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(inactive_parent), SpotLight::default()));

    let active_parent = world
        .spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneActive(true)))
        .id();
    let active_mesh = world
        .spawn((
            LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(active_parent), SceneStatic(true),
            MeshRenderer { mesh_id: 77, ..Default::default() },
            BakedLightmapRuntimeMesh3D { original_mesh_id: 2, lightmapped_mesh_id: 77 },
            sample_baked_lightmap(),
        ))
        .id();
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(active_parent), DirectionalLight::default()));

    let input = build_bake_scene_input(&mut world, &SceneEnvironment::default(), &|_| None);
    assert_eq!(input.meshes.len(), 1, "only active static mesh should be included");
    assert_eq!(input.lights.len(), 1, "only active directional light should be included");

    clear_baked_lightmap_components(&mut world);
    assert_eq!(world.get::<MeshRenderer>(active_mesh).unwrap().mesh_id, 2);
    assert!(world.get::<BakedLightmapRuntimeMesh3D>(active_mesh).is_none());
    assert!(world.get::<BakedLightmap3D>(active_mesh).is_none());
}

#[test]
fn save_lightmap_sidecar_leaves_no_temp_files_on_success_or_failure() {
    let mut world = World::new();
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneStatic(true), MeshRenderer { mesh_id: 2, ..Default::default() }));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, DirectionalLight::default()));
    let settings = LightmapBakeSettings {
        resolution: 16, max_slices: 1, texels_per_unit: 0.5, chart_padding: 1,
        bounces: 1, hemisphere_samples: 4, denoise: false, mode: LightmapBakeMode::IndirectOnly, ..Default::default()
    };
    let atlas = bake_world_lightmaps(&mut world, &SceneEnvironment::default(), &settings, None, &|_| None).expect("bake atlas");

    let dir = std::env::temp_dir().join(format!("mengine-v112-tmpclean-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let scene_path = dir.join("Main.mscene.ron");
    save_lightmap_sidecar(&scene_path, &atlas).expect("first save");
    save_lightmap_sidecar(&scene_path, &atlas).expect("second save");

    // Make the destination sidecar path a directory so rename fails deterministically.
    let bad_dir = dir.join("bad");
    let bad_scene = bad_dir.join("Blocked.mscene.ron");
    std::fs::create_dir_all(lightmap_sidecar_path(&bad_scene)).expect("create blocking dir");
    assert!(save_lightmap_sidecar(&bad_scene, &atlas).is_err());

    for check_dir in [&dir, &bad_dir] {
        for entry in std::fs::read_dir(check_dir).expect("read dir").flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            assert!(!name.contains(".tmp-"), "leftover temp file: {name}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
