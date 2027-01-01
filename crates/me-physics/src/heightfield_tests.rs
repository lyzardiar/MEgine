use crate::ColliderGeometry3D;

fn flat_grid(nrows: u32, ncols: u32, scale: [f32; 3]) -> ColliderGeometry3D {
    ColliderGeometry3D::HeightField {
        nrows,
        ncols,
        heights: vec![0.0; (nrows * ncols) as usize],
        scale,
    }
}

#[test]
fn heightfield_authoring_validation_rules() {
    assert!(flat_grid(2, 2, [1.0, 1.0, 1.0]).is_valid_authoring());
    assert!(flat_grid(513, 513, [100.0, 10.0, 100.0]).is_valid_authoring());

    // Sample counts out of bounds.
    assert!(!flat_grid(0, 2, [1.0, 1.0, 1.0]).is_valid_authoring());
    assert!(!flat_grid(1, 2, [1.0, 1.0, 1.0]).is_valid_authoring());
    assert!(!flat_grid(2, 1, [1.0, 1.0, 1.0]).is_valid_authoring());
    assert!(!flat_grid(514, 2, [1.0, 1.0, 1.0]).is_valid_authoring());
    assert!(!flat_grid(2, 514, [1.0, 1.0, 1.0]).is_valid_authoring());

    // Mismatched height buffer length.
    let mismatched = ColliderGeometry3D::HeightField {
        nrows: 3,
        ncols: 4,
        heights: vec![0.0; 11],
        scale: [4.0, 1.0, 3.0],
    };
    assert!(!mismatched.is_valid_authoring());

    // Non-finite heights.
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let geom = ColliderGeometry3D::HeightField {
            nrows: 2,
            ncols: 2,
            heights: vec![0.0, bad, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        };
        assert!(!geom.is_valid_authoring());
    }

    // Non-positive or non-finite scale.
    for bad_scale in [
        [0.0, 1.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 0.0],
        [-2.0, 1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, -3.0],
        [f32::NAN, 1.0, 1.0],
        [1.0, f32::INFINITY, 1.0],
        [1.0, 1.0, f32::NEG_INFINITY],
    ] {
        assert!(!flat_grid(2, 2, bad_scale).is_valid_authoring());
    }

    // Overflowing AABB.
    let huge = ColliderGeometry3D::HeightField {
        nrows: 2,
        ncols: 2,
        heights: vec![f32::MAX; 4],
        scale: [1.0, 2.0, 1.0],
    };
    #[cfg(feature = "physics-3d")]
    assert!(!huge.is_valid_authoring());
    #[cfg(not(feature = "physics-3d"))]
    assert!(huge.is_valid_authoring());
}

#[test]
fn heightfield_rkyv_roundtrip() {
    let original = ColliderGeometry3D::HeightField {
        nrows: 3,
        ncols: 2,
        heights: vec![0.0, 1.0, 2.0, 3.0, -1.5, 4.25],
        scale: [10.0, 2.5, 20.0],
    };
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&original).unwrap();
    let decoded = rkyv::from_bytes::<ColliderGeometry3D, rkyv::rancor::Error>(&bytes).unwrap();
    assert_eq!(decoded, original);
}

#[cfg(feature = "physics-3d")]
mod runtime_tests {
    use super::*;
    use crate::{
        BodyKind, Collider3D, ColliderShape3D, EffectiveColliderGeometryError3D, PhysicsPlugin,
        PhysicsWorld3D, RigidBody3D, effective_collider_geometry_3d_result,
        sync_bodies_and_colliders_3d,
    };
    use me_app::App;
    use me_base::{Quat, Vec3};
    use me_ecs::{LocalTransform, WorldTransform};

    const SLOPE_X: f32 = 0.25;
    const SLOPE_Z: f32 = 0.5;
    const BASE_Y: f32 = 2.0;

    fn slope_height(x: f32, z: f32) -> f32 {
        SLOPE_X * x + SLOPE_Z * z + BASE_Y
    }

    fn build_heightfield(
        nrows: u32,
        ncols: u32,
        size_x: f32,
        height_scale: f32,
        size_z: f32,
        height_fn: impl Fn(f32, f32) -> f32,
    ) -> ColliderGeometry3D {
        let mut heights = Vec::with_capacity((nrows * ncols) as usize);
        for iz in 0..nrows {
            let z = -size_z * 0.5 + size_z * (iz as f32 / (nrows - 1) as f32);
            for ix in 0..ncols {
                let x = -size_x * 0.5 + size_x * (ix as f32 / (ncols - 1) as f32);
                heights.push(height_fn(x, z) / height_scale);
            }
        }
        ColliderGeometry3D::HeightField {
            nrows,
            ncols,
            heights,
            scale: [size_x, height_scale, size_z],
        }
    }

    #[test]
    fn dynamic_body_rejects_heightfield() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let entity = app
            .world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                RigidBody3D {
                    kind: BodyKind::Dynamic,
                    ..Default::default()
                },
                Collider3D::default(),
                flat_grid(4, 4, [10.0, 1.0, 10.0]),
            ))
            .id();

        let err = effective_collider_geometry_3d_result(&app.world, entity).unwrap_err();
        assert_eq!(err, EffectiveColliderGeometryError3D::DynamicTriMesh);

        sync_bodies_and_colliders_3d(&mut app.world);
        assert!(
            app.world
                .resource::<PhysicsWorld3D>()
                .raycast(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, 10.0)
                .is_none()
        );

        app.world.get_mut::<RigidBody3D>(entity).unwrap().enabled = false;
        assert!(effective_collider_geometry_3d_result(&app.world, entity).is_ok());
    }

    #[test]
    fn cook_validates_runtime_scale() {
        let geom = flat_grid(4, 4, [10.0, 2.0, 8.0]);
        assert!(geom.cook(Vec3::new(-2.0, 1.0, -1.5)).is_some());
        assert!(geom.cook(Vec3::new(1.0, 0.0, 1.0)).is_none());
        assert!(geom.cook(Vec3::new(0.0, 1.0, 1.0)).is_none());
        assert!(geom.cook(Vec3::new(1.0, 1.0, 0.0)).is_none());
        assert!(geom.cook(Vec3::new(f32::NAN, 1.0, 1.0)).is_none());
        assert!(geom.cook(Vec3::new(1.0, f32::INFINITY, 1.0)).is_none());

        let shape = geom.cook(Vec3::new(-2.0, 3.0, -1.5)).unwrap();
        let aabb = shape.compute_local_aabb();
        assert!((aabb.mins.x + 10.0).abs() < 1e-4);
        assert!((aabb.maxs.x - 10.0).abs() < 1e-4);
        assert!((aabb.mins.z + 6.0).abs() < 1e-4);
        assert!((aabb.maxs.z - 6.0).abs() < 1e-4);

        // Negative X, Y, Z scales mirror sample indices and negate heights.
        let asym = ColliderGeometry3D::HeightField {
            nrows: 2,
            ncols: 2,
            // (iz=0,ix=0)=1, (iz=0,ix=1)=2, (iz=1,ix=0)=3, (iz=1,ix=1)=4
            heights: vec![1.0, 2.0, 3.0, 4.0],
            scale: [2.0, 1.0, 2.0],
        };
        let neg_xyz = asym.cook(Vec3::new(-1.0, -2.0, -1.0)).unwrap();
        let neg_aabb = neg_xyz.compute_local_aabb();
        assert!((neg_aabb.mins.y + 8.0).abs() < 1e-4);
        assert!((neg_aabb.maxs.y + 2.0).abs() < 1e-4);
        let hf = neg_xyz.as_heightfield().expect("heightfield shape");
        let h = hf.heights();
        assert!((hf.scale().y - 2.0).abs() < 1e-4);
        assert!((h[(0, 0)] - (-4.0)).abs() < 1e-4); // mirrored (1,1)=4 negated
        assert!((h[(0, 1)] - (-3.0)).abs() < 1e-4); // mirrored (1,0)=3 negated
        assert!((h[(1, 0)] - (-2.0)).abs() < 1e-4); // mirrored (0,1)=2 negated
        assert!((h[(1, 1)] - (-1.0)).abs() < 1e-4); // mirrored (0,0)=1 negated
    }

    #[test]
    fn sloped_heightfield_raycast_matches_formula_and_normal() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let hf = build_heightfield(17, 13, 12.0, 2.0, 16.0, slope_height);
        assert!(hf.is_valid_authoring());
        let entity = app
            .world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                RigidBody3D {
                    kind: BodyKind::Fixed,
                    ..Default::default()
                },
                Collider3D::default(),
                hf,
            ))
            .id();
        sync_bodies_and_colliders_3d(&mut app.world);

        let expected_normal = Vec3::new(-SLOPE_X, 1.0, -SLOPE_Z).normalize();
        let effective = effective_collider_geometry_3d_result(&app.world, entity).unwrap();
        let physics = app.world.resource::<PhysicsWorld3D>();

        for (x, z) in [(0.0, 0.0), (4.5, -5.5), (-4.0, 6.0), (2.25, 3.75)] {
            let origin = Vec3::new(x, 20.0, z);
            let hit = physics
                .raycast(origin, Vec3::NEG_Y, 40.0)
                .unwrap_or_else(|| panic!("raycast should hit slope at ({x}, {z})"));
            assert_eq!(hit.entity, Some(entity));
            let expected_y = slope_height(x, z);
            assert!(
                (hit.point.y - expected_y).abs() < 1e-3,
                "at ({x}, {z}) expected y={expected_y}, got {}",
                hit.point.y
            );
            assert!(
                hit.normal.dot(expected_normal) > 0.999,
                "at ({x}, {z}) expected normal {expected_normal:?}, got {:?}",
                hit.normal
            );
            let view_toi = effective.ray_toi(origin, Vec3::NEG_Y, 40.0).unwrap();
            assert!((view_toi - hit.toi).abs() < 1e-3);
        }

        // Outside centered X/Z bounds should miss.
        assert!(
            physics
                .raycast(Vec3::new(6.5, 20.0, 0.0), Vec3::NEG_Y, 40.0)
                .is_none()
        );
        assert!(
            physics
                .raycast(Vec3::new(0.0, 20.0, -8.5), Vec3::NEG_Y, 40.0)
                .is_none()
        );
    }

    #[test]
    fn sloped_heightfield_ball_contact_matches_exact_plane() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let hf = build_heightfield(17, 13, 12.0, 2.0, 16.0, slope_height);
        app.world.spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            RigidBody3D {
                kind: BodyKind::Fixed,
                ..Default::default()
            },
            Collider3D {
                friction: 1.0,
                restitution: 0.0,
                ..Default::default()
            },
            hf,
        ));

        let radius = 0.5;
        let normal_len = (1.0 + SLOPE_X * SLOPE_X + SLOPE_Z * SLOPE_Z).sqrt();
        let drops = [(0.0, 0.0), (3.5, -4.0), (-3.0, 4.5)];
        let balls: Vec<_> = drops
            .iter()
            .map(|&(x, z)| {
                let start_y = slope_height(x, z) + radius * normal_len + 0.35;
                app.world
                    .spawn((
                        LocalTransform::from_trs(Vec3::new(x, start_y, z), Quat::IDENTITY, Vec3::ONE),
                        WorldTransform::IDENTITY,
                        RigidBody3D {
                            lock_rotation: [true; 3],
                            linear_damping: 2.0,
                            ..Default::default()
                        },
                        Collider3D {
                            shape: ColliderShape3D::Ball { radius },
                            friction: 1.0,
                            restitution: 0.0,
                            ..Default::default()
                        },
                    ))
                    .id()
            })
            .collect();

        for _ in 0..90 {
            app.tick(1.0 / 60.0);
        }

        for (ball, &(x0, z0)) in balls.iter().zip(&drops) {
            let pos = app.world.get::<LocalTransform>(*ball).unwrap().translation;
            let expected_y = slope_height(pos[0], pos[2]) + radius * normal_len;
            assert!(
                (pos[0] - x0).abs() < 1.5 && (pos[2] - z0).abs() < 1.5,
                "ball drifted unexpectedly from ({x0}, {z0}) to ({}, {})",
                pos[0],
                pos[2]
            );
            assert!(
                (pos[1] - expected_y).abs() < 0.08,
                "at ({}, {}) expected ball y={expected_y}, got {}",
                pos[0],
                pos[2],
                pos[1]
            );
        }
    }

    #[test]
    fn curved_bowl_heightfield_settles_ball_at_minimum() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let bowl = |x: f32, z: f32| 0.1 * (x * x + z * z) + 1.0;
        let hf = build_heightfield(21, 21, 10.0, 1.0, 10.0, bowl);
        app.world.spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            RigidBody3D {
                kind: BodyKind::Fixed,
                ..Default::default()
            },
            Collider3D {
                friction: 0.0,
                restitution: 0.0,
                ..Default::default()
            },
            hf,
        ));

        let radius = 0.4;
        let ball = app
            .world
            .spawn((
                LocalTransform::from_translation(Vec3::new(2.0, 3.0, -1.5)),
                WorldTransform::IDENTITY,
                RigidBody3D {
                    linear_damping: 2.0,
                    angular_damping: 1.0,
                    ..Default::default()
                },
                Collider3D {
                    shape: ColliderShape3D::Ball { radius },
                    friction: 0.0,
                    restitution: 0.0,
                    ..Default::default()
                },
            ))
            .id();

        for _ in 0..360 {
            app.tick(1.0 / 60.0);
        }

        let pos = app.world.get::<LocalTransform>(ball).unwrap().translation;
        let (x, z) = (pos[0], pos[2]);
        let normal_len = (1.0 + 0.04 * (x * x + z * z)).sqrt();
        let expected_y = bowl(x, z) + radius * normal_len;
        assert!(
            x.abs() < 0.3 && z.abs() < 0.3,
            "ball should settle near bowl center, got ({x}, {z})"
        );
        assert!(
            (pos[1] - expected_y).abs() < 0.08,
            "expected y≈{expected_y}, got {}",
            pos[1]
        );
    }

    #[test]
    fn wireframe_decimates_heightfield_within_budget_and_covers_bounds() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let hf = build_heightfield(65, 65, 20.0, 1.0, 10.0, |x, z| 0.05 * (x - z));
        let entity = app
            .world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                Collider3D::default(),
                hf,
            ))
            .id();
        let effective = effective_collider_geometry_3d_result(&app.world, entity).unwrap();

        let lines = effective.wire_segments(512);
        assert!(!lines.is_empty() && lines.len() <= 512);
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_z, mut max_z) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in lines.iter().flatten() {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_z = min_z.min(p.z);
            max_z = max_z.max(p.z);
        }
        assert!((min_x + 10.0).abs() < 1e-4 && (max_x - 10.0).abs() < 1e-4);
        assert!((min_z + 5.0).abs() < 1e-4 && (max_z - 5.0).abs() < 1e-4);
        assert_eq!(effective.wire_segments(3).len(), 3);
        assert!(effective.wire_segments(0).is_empty());
    }
}
