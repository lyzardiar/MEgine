//! Round-trip, transaction, snapshot, collider-sync, and environment tests for Wave 8 (v109).

use crate::format::{
    SCENE_SCHEMA_VERSION, capture_scene_document, decode_scene_bin, encode_scene_bin,
    restore_scene_snapshot,
};
use crate::{PlayWorldSnapshot, SceneOp, TransactionBatch, TransactionLog, project_scene_environment};
use me_base::spline_shape_2d::{SplineControlPoint2D, SplineEndCapMode2D, SplineTangentMode};
use me_ecs::{LocalTransform, World, WorldTransform};
use me_physics::{Collider2D, ColliderShape2D};
use me_project::environment_settings::{FoliageWindConfig, ProceduralSkyConfig, ProjectEnvironmentSettings};
use me_project::quality_settings::ProjectTransparencyMode;
use me_render::{
    FoliageInstance3D, FoliageSway3D, InstancedFoliage3D, SpriteShape2D, SpriteShapeColliderSync,
    TransparencyMode, WaterSurface3D,
};
use me_vfx::{ParticleSimulationBackend2D, ParticleSystem2D};

fn linear_pt(position: [f32; 2]) -> SplineControlPoint2D {
    SplineControlPoint2D {
        position,
        mode: SplineTangentMode::Linear,
        left_tangent: [0.0, 0.0],
        right_tangent: [0.0, 0.0],
        edge_scale: 1.0,
    }
}

fn sample_water() -> WaterSurface3D {
    WaterSurface3D {
        enabled: true,
        shallow_color: [0.1, 0.5, 0.55],
        deep_color: [0.01, 0.08, 0.18],
        depth_fade_distance: 8.5,
        wave_speed: 1.4,
        wave_scale: 1.8,
        wave_amplitude: 0.12,
        normal_strength: 0.8,
        refraction_strength: 0.04,
        fresnel_power: 5.0,
        specular_roughness: 0.05,
        foam_depth: 0.6,
        foam_color: [0.95, 0.98, 1.0],
        plane_size: [32.0, 24.0],
        subdivisions: 48,
    }
}

fn sample_sway() -> FoliageSway3D {
    FoliageSway3D {
        enabled: true,
        bend_amplitude: 0.25,
        flutter_amplitude: 0.06,
        height_pivot_y: 0.3,
        phase_offset: 1.75,
    }
}

fn sample_foliage() -> InstancedFoliage3D {
    InstancedFoliage3D {
        enabled: true,
        instances: vec![
            FoliageInstance3D {
                position: [1.0, 0.0, 2.0],
                rotation_y: 0.5,
                scale: [1.1, 1.2, 1.1],
                phase_offset: 0.25,
            },
            FoliageInstance3D {
                position: [-3.0, 0.5, 4.0],
                rotation_y: 2.1,
                scale: [0.8, 0.9, 0.8],
                phase_offset: 1.5,
            },
        ],
    }
}

#[test]
fn v109_binary_and_ron_round_trip_wave8_components() {
    let mut world = World::new();
    let water = sample_water();
    let sway = sample_sway();
    let foliage = sample_foliage();
    let multi_poly = Collider2D {
        shape: ColliderShape2D::MultiPolygon {
            paths: vec![
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                vec![[3.0, 0.0], [4.0, 0.0], [3.5, 1.0]],
            ],
        },
        ..Default::default()
    };
    let particles_auto = ParticleSystem2D {
        simulation_backend: ParticleSimulationBackend2D::Auto,
        ..Default::default()
    };
    let particles_gpu = ParticleSystem2D {
        simulation_backend: ParticleSimulationBackend2D::Gpu,
        ..Default::default()
    };
    let open_square = SpriteShape2D {
        is_closed: false,
        control_points: vec![linear_pt([0.0, 0.0]), linear_pt([2.0, 0.5]), linear_pt([4.0, 0.0])],
        end_cap_mode: SplineEndCapMode2D::Square,
        end_cap_length: 0.35,
        collider_sync: SpriteShapeColliderSync::Edge,
        collider_simplify_tolerance: 0.08,
        ..Default::default()
    };
    let open_bevel = SpriteShape2D {
        is_closed: false,
        control_points: vec![linear_pt([-1.0, 0.0]), linear_pt([1.0, 0.0])],
        end_cap_mode: SplineEndCapMode2D::Bevel,
        end_cap_length: 0.2,
        collider_sync: SpriteShapeColliderSync::None,
        ..Default::default()
    };

    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, water, sway, foliage.clone()));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, multi_poly.clone()));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, particles_auto.clone()));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, particles_gpu.clone()));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, open_square.clone()));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, open_bevel.clone()));

    let doc = capture_scene_document(&mut world, "v109-roundtrip");
    assert_eq!(doc.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(doc.entities[0].water_surface_3d, Some(water));
    assert_eq!(doc.entities[0].foliage_sway_3d, Some(sway));
    assert_eq!(doc.entities[0].instanced_foliage_3d.as_ref(), Some(&foliage));

    let bin = encode_scene_bin(&doc).expect("encode v109 bin");
    assert!(bin.starts_with(crate::format::SCENE_BIN_MAGIC));
    let decoded_bin = decode_scene_bin(&bin).expect("decode v109 bin");
    assert_eq!(decoded_bin.entities[0].water_surface_3d, Some(water));
    assert_eq!(decoded_bin.entities[0].foliage_sway_3d, Some(sway));
    assert_eq!(decoded_bin.entities[0].instanced_foliage_3d.as_ref(), Some(&foliage));
    assert_eq!(decoded_bin.entities[1].collider_2d.as_ref(), Some(&multi_poly));
    assert_eq!(decoded_bin.entities[2].particle_system_2d.as_ref(), Some(&particles_auto));
    assert_eq!(decoded_bin.entities[3].particle_system_2d.as_ref(), Some(&particles_gpu));
    assert_eq!(decoded_bin.entities[4].sprite_shape_2d.as_ref(), Some(&open_square));
    assert_eq!(decoded_bin.entities[5].sprite_shape_2d.as_ref(), Some(&open_bevel));

    #[cfg(feature = "ron-format")]
    {
        let ron_text = ron::ser::to_string_pretty(&doc, ron::ser::PrettyConfig::default()).expect("encode ron");
        let decoded_ron = crate::format::decode_scene_ron(&ron_text).expect("decode ron");
        assert_eq!(decoded_ron.entities[0].water_surface_3d, Some(water));
        assert_eq!(decoded_ron.entities[0].foliage_sway_3d, Some(sway));
        assert_eq!(decoded_ron.entities[0].instanced_foliage_3d.as_ref(), Some(&foliage));
        assert_eq!(decoded_ron.entities[1].collider_2d.as_ref(), Some(&multi_poly));
        assert_eq!(decoded_ron.entities[2].particle_system_2d.as_ref(), Some(&particles_auto));
        assert_eq!(decoded_ron.entities[3].particle_system_2d.as_ref(), Some(&particles_gpu));
        assert_eq!(decoded_ron.entities[4].sprite_shape_2d.as_ref(), Some(&open_square));
        assert_eq!(decoded_ron.entities[5].sprite_shape_2d.as_ref(), Some(&open_bevel));
    }

    let mut restored = World::new();
    restore_scene_snapshot(&mut restored, &decoded_bin);
    assert_eq!(restored.query::<&WaterSurface3D>().iter(&restored).next().copied(), Some(water));
    assert_eq!(restored.query::<&FoliageSway3D>().iter(&restored).next().copied(), Some(sway));
    assert_eq!(restored.query::<&InstancedFoliage3D>().iter(&restored).next(), Some(&foliage));
}

#[test]
fn v109_transactions_and_play_snapshot_restore_wave8_components() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let e = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let water = sample_water();
    let sway = sample_sway();
    let foliage = sample_foliage();

    log.apply(
        &mut world,
        TransactionBatch {
            label: "Add Wave 8 Components".into(),
            ops: vec![
                SceneOp::SetWaterSurface3D { entity_bits: e.to_bits(), water: Some(Box::new(water)) },
                SceneOp::SetFoliageSway3D { entity_bits: e.to_bits(), sway: Some(Box::new(sway)) },
                SceneOp::SetInstancedFoliage3D { entity_bits: e.to_bits(), foliage: Some(Box::new(foliage.clone())) },
            ],
        },
    )
    .expect("apply");
    assert_eq!(world.get::<WaterSurface3D>(e), Some(&water));
    assert_eq!(world.get::<FoliageSway3D>(e), Some(&sway));
    assert_eq!(world.get::<InstancedFoliage3D>(e), Some(&foliage));

    let snapshot = PlayWorldSnapshot::capture(&mut world, "play-v109");
    world.entity_mut(e).remove::<(WaterSurface3D, FoliageSway3D, InstancedFoliage3D)>();
    assert!(world.get::<WaterSurface3D>(e).is_none());
    snapshot.restore(&mut world);
    assert_eq!(world.query::<&WaterSurface3D>().iter(&world).next().copied(), Some(water));
    assert_eq!(world.query::<&FoliageSway3D>().iter(&world).next().copied(), Some(sway));
    assert_eq!(world.query::<&InstancedFoliage3D>().iter(&world).next(), Some(&foliage));

    // Re-apply on a fresh world to exercise undo/redo cleanly.
    let mut undo_world = World::new();
    let mut undo_log = TransactionLog::default();
    let u = undo_world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    undo_log
        .apply(
            &mut undo_world,
            TransactionBatch {
                label: "Attach Wave 8".into(),
                ops: vec![
                    SceneOp::SetWaterSurface3D { entity_bits: u.to_bits(), water: Some(Box::new(water)) },
                    SceneOp::SetFoliageSway3D { entity_bits: u.to_bits(), sway: Some(Box::new(sway)) },
                    SceneOp::SetInstancedFoliage3D { entity_bits: u.to_bits(), foliage: Some(Box::new(foliage.clone())) },
                ],
            },
        )
        .expect("apply");
    undo_log.undo(&mut undo_world).expect("undo");
    assert!(undo_world.get::<WaterSurface3D>(u).is_none());
    assert!(undo_world.get::<FoliageSway3D>(u).is_none());
    assert!(undo_world.get::<InstancedFoliage3D>(u).is_none());
    undo_log.redo(&mut undo_world).expect("redo");
    assert_eq!(undo_world.get::<WaterSurface3D>(u), Some(&water));
    assert_eq!(undo_world.get::<FoliageSway3D>(u), Some(&sway));
    assert_eq!(undo_world.get::<InstancedFoliage3D>(u), Some(&foliage));
}

#[test]
fn project_environment_maps_sky_wind_and_transparency_mode() {
    let cfg = ProjectEnvironmentSettings {
        procedural_sky: ProceduralSkyConfig {
            enabled: true,
            zenith_color: [0.2, 0.4, 0.9],
            horizon_color: [0.8, 0.7, 0.6],
            ground_color: [0.1, 0.1, 0.08],
            rayleigh_strength: 1.5,
            mie_strength: 0.6,
            mie_anisotropy: 0.72,
            sun_disc_size_deg: 0.8,
            sun_disc_intensity: 15.0,
            exposure: 1.25,
        },
        foliage_wind: FoliageWindConfig {
            direction_xz: [-0.6, 0.8],
            speed: 2.5,
            gust_strength: 0.7,
            turbulence: 0.9,
        },
        transparency_mode: ProjectTransparencyMode::WeightedBlendedOit,
        ..Default::default()
    };
    let env = project_scene_environment(&cfg);
    assert!(env.procedural_sky.enabled);
    assert_eq!(env.procedural_sky.zenith_color, [0.2, 0.4, 0.9]);
    assert_eq!(env.procedural_sky.exposure, 1.25);
    assert_eq!(env.foliage_wind.direction_xz, [-0.6, 0.8]);
    assert_eq!(env.foliage_wind.speed, 2.5);
    assert_eq!(env.foliage_wind.gust_strength, 0.7);
    assert_eq!(env.foliage_wind.turbulence, 0.9);
    assert_eq!(env.transparency_mode, TransparencyMode::WeightedBlendedOit);
}
