use me_app::App;
use me_base::{AssetGuid, PhysicsMaterial2DData, PhysicsMaterialCombine2D, Quat, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_physics::{
    BodyKind, Collider2D, ColliderShape2D, ComputedTileColliderChunks2D, PhysicsEventKind,
    PhysicsEvents2D, PhysicsMaterial2DRegistry, PhysicsPlugin, PhysicsSettings2D, PhysicsWorld2D,
    RigidBody2D, TileChunkCollisionShape2D, TileColliderChunk2D, TilemapCollider2D,
    set_physics_settings_2d,
};
use std::collections::BTreeMap;

const GRAVITY: f32 = 10.0;
const ICE: AssetGuid = AssetGuid([1; 16]);
const GRIP: AssetGuid = AssetGuid([2; 16]);
const CLAY: AssetGuid = AssetGuid([3; 16]);
const BOUNCE: AssetGuid = AssetGuid([4; 16]);
const MISSING: AssetGuid = AssetGuid([5; 16]);
const DEFAULT_MATERIAL: AssetGuid = AssetGuid([6; 16]);
const DOWNHILL: Vec2 = Vec2::new(0.8, -0.6);
const RAMP_NORMAL: Vec2 = Vec2::new(0.6, 0.8);

fn lab() -> App {
    use PhysicsMaterialCombine2D::{Average, Maximum, Minimum, Multiply};

    let mut registry = PhysicsMaterial2DRegistry::default();
    for (guid, friction, friction_combine, restitution, restitution_combine) in [
        (ICE, 0.0, Minimum, 0.0, Average),
        (GRIP, 1.0, Maximum, 0.0, Average),
        (CLAY, 0.6, Average, 0.0, Multiply),
        (BOUNCE, 0.4, Average, 1.0, Maximum),
    ] {
        registry.insert(
            guid,
            PhysicsMaterial2DData {
                friction,
                restitution,
                friction_combine,
                restitution_combine,
            },
        );
    }
    registry.insert(DEFAULT_MATERIAL, PhysicsMaterial2DData::default());
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.insert_resource(registry);
    set_physics_settings_2d(
        &mut app.world,
        PhysicsSettings2D {
            gravity: [0.0, -GRAVITY],
        },
    );
    app
}

fn physics(app: &App) -> &PhysicsWorld2D {
    app.world.resource()
}

fn position(app: &App, entity: Entity) -> Vec2 {
    app.world
        .get::<LocalTransform>(entity)
        .unwrap()
        .translation_vec()
        .truncate()
}

fn slope(
    floor_material: Option<AssetGuid>,
    slider_material: Option<AssetGuid>,
) -> (App, Entity, Entity) {
    let mut app = lab();
    let rotation = Quat::from_rotation_z(-0.6_f32.atan2(0.8));
    let floor = app
        .world
        .spawn((
            LocalTransform::from_trs(Vec3::ZERO, rotation, Vec3::ONE),
            RigidBody2D {
                kind: BodyKind::Fixed,
                ..Default::default()
            },
            Collider2D {
                shape: ColliderShape2D::Cuboid {
                    half_extents: [4.5, 0.2],
                },
                material: floor_material,
                ..Default::default()
            },
        ))
        .id();
    // The slider begins flush with the ramp, one meter in from its upper end.
    let center = -3.5 * DOWNHILL + (0.2 + 0.25) * RAMP_NORMAL;
    let slider = app
        .world
        .spawn((
            LocalTransform::from_trs(center.extend(0.0), rotation, Vec3::ONE),
            RigidBody2D {
                lock_rotation: true,
                ..Default::default()
            },
            Collider2D {
                shape: ColliderShape2D::Cuboid {
                    half_extents: [0.25; 2],
                },
                material: slider_material,
                ..Default::default()
            },
        ))
        .id();
    (app, floor, slider)
}

fn check_slope_motion(app: &App, slider: Entity, start: Vec2, frames: u32, acceleration: f32) {
    let time = frames as f32 / 60.0;
    let delta = position(app, slider) - start;
    let velocity = physics(app).body_velocity(slider).unwrap();
    assert!(
        delta.dot(RAMP_NORMAL).abs() < 0.02,
        "slider left the ramp: {delta:?}"
    );
    let distance = delta.dot(DOWNHILL);
    let expected_distance = 0.5 * acceleration * time * time;
    assert!(
        (distance - expected_distance).abs() < 0.013 + 0.02 * expected_distance,
        "after {frames} frames, downhill distance {distance}, expected {expected_distance}",
    );
    let speed = velocity.dot(DOWNHILL);
    let expected_speed = acceleration * time;
    assert!(
        (speed - expected_speed).abs() < 0.075,
        "after {frames} frames, downhill speed {speed}, expected {expected_speed}",
    );
}

#[test]
fn physics_material_2d_slope_distinguishes_ice_inline_default_material_and_grip() {
    for (floor_material, slider_material, acceleration) in [
        (Some(ICE), None, 6.0),
        (None, None, 2.0),
        (Some(DEFAULT_MATERIAL), None, 2.4),
        (Some(ICE), Some(GRIP), 0.0),
    ] {
        let (mut app, floor, slider) = slope(floor_material, slider_material);
        let start = position(&app, slider);
        for frame in 1..=60 {
            app.tick_fixed_once();
            if matches!(frame, 15 | 30 | 60) {
                check_slope_motion(&app, slider, start, frame, acceleration);
                assert!(physics(&app).has_active_collision_pair(floor, slider));
            }
        }
    }
}

#[test]
fn physics_material_2d_hot_update_wakes_the_contact_partner_without_replacing_colliders() {
    // Put Grip on the fixed end so the edited collider cannot wake its own dynamic parent.
    let (mut app, floor, slider) = slope(Some(GRIP), Some(ICE));
    let mut collision_events = Vec::new();
    for _ in 0..90 {
        app.tick_fixed_once();
        collision_events.extend(
            app.world
                .resource::<PhysicsEvents2D>()
                .collisions
                .iter()
                .map(|e| e.kind),
        );
    }
    assert_eq!(collision_events, [PhysicsEventKind::Enter]);
    let before = physics(&app);
    assert_eq!(before.body_is_sleeping(slider), Some(true));
    let floor_handle = before.collider_handles(floor).next().unwrap();
    let slider_handle = before.collider_handles(slider).next().unwrap();
    let start = position(&app, slider);

    {
        let mut registry = app.world.resource_mut::<PhysicsMaterial2DRegistry>();
        let grip = registry.get(GRIP).unwrap();
        registry.insert(
            GRIP,
            PhysicsMaterial2DData {
                friction: 0.0,
                ..grip
            },
        );
    }

    for frame in 1..=60 {
        app.tick_fixed_once();
        let current = physics(&app);
        assert_eq!(
            current.body_is_sleeping(slider),
            Some(false),
            "frame {frame}"
        );
        assert_eq!(current.collider_handles(floor).next(), Some(floor_handle));
        assert_eq!(current.collider_handles(slider).next(), Some(slider_handle));
        assert!(
            current.has_active_collision_pair(floor, slider),
            "frame {frame}"
        );
        let events = app.world.resource::<PhysicsEvents2D>();
        assert!(
            events.collisions.is_empty() && events.triggers.is_empty(),
            "frame {frame}: {events:?}"
        );
        if frame == 1 {
            let speed = current.body_velocity(slider).unwrap().dot(DOWNHILL);
            assert!(
                (0.05..0.15).contains(&speed),
                "first downhill speed: {speed}"
            );
        }
    }
    check_slope_motion(&app, slider, start, 60, 6.0);
    let authored = app.world.get::<Collider2D>(floor).unwrap();
    assert_eq!(
        (authored.material, authored.friction, authored.restitution),
        (Some(GRIP), 0.5, 0.1)
    );
}

const REST_CENTER_Y: f32 = -1.5;
const DROP_HEIGHT: f32 = 2.0;

struct BallSample {
    y: f32,
    vy: f32,
}

struct DropTrace {
    samples: Vec<BallSample>,
    events: Vec<PhysicsEventKind>,
}

impl DropTrace {
    fn check_rebound(&self, restitution: f32) {
        // A floor impulse reverses the descent or brings it to rest. Locate it from
        // solver output so a one-step change in contact prediction does not spoil the test.
        let impact_frame = self
            .samples
            .windows(2)
            .position(|pair| pair[0].vy < -5.0 && pair[1].vy - pair[0].vy > 1.0)
            .expect("the ball should hit the floor after falling two meters")
            + 1;
        let rebound = &self.samples[impact_frame..];
        let first_speed = rebound[0].vy;
        let expected_speed = restitution * (2.0 * GRAVITY * DROP_HEIGHT).sqrt();
        assert!(
            (first_speed - expected_speed).abs() < 0.19,
            "restitution {restitution} produced speed {first_speed}, expected {expected_speed}",
        );
        let apex = rebound
            .iter()
            .map(|sample| sample.y)
            .fold(f32::NEG_INFINITY, f32::max);
        let height = apex - REST_CENTER_Y;
        let expected_height = restitution * restitution * DROP_HEIGHT;
        let tolerance = if restitution == 0.0 { 0.02 } else { 0.07 };
        assert!(
            (height - expected_height).abs() < tolerance,
            "restitution {restitution} produced rebound height {height}, expected {expected_height}",
        );
    }
}

fn drop_ball(
    ball_restitution: f32,
    ball_material: Option<AssetGuid>,
    floor_restitution: f32,
    floor_material: Option<AssetGuid>,
    tilemap: bool,
) -> DropTrace {
    let mut app = lab();
    let floor_position = LocalTransform::from_translation(Vec3::new(0.0, -2.5, 0.0));
    let fixed = RigidBody2D {
        kind: BodyKind::Fixed,
        ..Default::default()
    };
    if tilemap {
        app.world.spawn((
            floor_position,
            fixed,
            TilemapCollider2D {
                restitution: floor_restitution,
                material: floor_material,
                ..Default::default()
            },
            ComputedTileColliderChunks2D {
                chunks: BTreeMap::from([(
                    [0, 0],
                    TileColliderChunk2D {
                        revision: 1,
                        shape: TileChunkCollisionShape2D::Rectangles(vec![([0.0; 2], [1.0, 0.5])]),
                    },
                )]),
            },
        ));
    } else {
        app.world.spawn((
            floor_position,
            fixed,
            Collider2D {
                shape: ColliderShape2D::Cuboid {
                    half_extents: [1.0, 0.5],
                },
                restitution: floor_restitution,
                material: floor_material,
                ..Default::default()
            },
        ));
    }
    let ball = app
        .world
        .spawn((
            LocalTransform::from_translation(Vec3::new(0.0, REST_CENTER_Y + DROP_HEIGHT, 0.0)),
            RigidBody2D::default(),
            Collider2D {
                shape: ColliderShape2D::Ball { radius: 0.5 },
                restitution: ball_restitution,
                material: ball_material,
                ..Default::default()
            },
        ))
        .id();

    let mut samples = vec![BallSample {
        y: position(&app, ball).y,
        vy: 0.0,
    }];
    let mut events = Vec::new();
    for _ in 0..120 {
        app.tick_fixed_once();
        let sample = BallSample {
            y: position(&app, ball).y,
            vy: physics(&app).body_velocity(ball).unwrap().y,
        };
        assert!(sample.y.is_finite() && sample.vy.is_finite());
        samples.push(sample);
        events.extend(
            app.world
                .resource::<PhysicsEvents2D>()
                .collisions
                .iter()
                .map(|e| e.kind),
        );
    }
    let authored = app.world.get::<Collider2D>(ball).unwrap();
    assert_eq!(
        (authored.material, authored.restitution),
        (ball_material, ball_restitution)
    );
    DropTrace { samples, events }
}

#[test]
fn physics_material_2d_drop_checks_combine_precedence_and_tilemap_parity() {
    let dead_clay = drop_ball(0.8, None, 0.1, Some(CLAY), false);
    dead_clay.check_rebound(0.0);
    assert_eq!(dead_clay.events, [PhysicsEventKind::Enter]);

    let inline_average = drop_ball(Collider2D::default().restitution, None, 0.9, None, false);
    inline_average.check_rebound(0.5);
    assert!(
        inline_average
            .events
            .starts_with(&[PhysicsEventKind::Enter, PhysicsEventKind::Exit])
    );

    let cuboid = drop_ball(0.1, Some(CLAY), 0.1, Some(BOUNCE), false);
    let tilemap = drop_ball(0.1, Some(CLAY), 0.0, Some(BOUNCE), true);
    cuboid.check_rebound(1.0);
    tilemap.check_rebound(1.0);
    for (frame, (cuboid, tilemap)) in cuboid.samples.iter().zip(&tilemap.samples).enumerate() {
        assert!(
            (cuboid.y - tilemap.y).abs() <= 1e-4,
            "frame {frame}: cuboid y {}, tilemap y {}",
            cuboid.y,
            tilemap.y
        );
    }
}

#[test]
fn physics_material_2d_missing_guid_preserves_the_inline_trace() {
    let inline = drop_ball(0.8, None, 0.8, None, false);
    let missing = drop_ball(0.8, Some(MISSING), 0.8, None, false);
    inline.check_rebound(0.8);
    assert_eq!(missing.events, inline.events);
    for (frame, (inline, missing)) in inline.samples.iter().zip(&missing.samples).enumerate() {
        assert_eq!(
            missing.y.to_bits(),
            inline.y.to_bits(),
            "position at frame {frame}"
        );
        assert_eq!(
            missing.vy.to_bits(),
            inline.vy.to_bits(),
            "velocity at frame {frame}"
        );
    }
}
