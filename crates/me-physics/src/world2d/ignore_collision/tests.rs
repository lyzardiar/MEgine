use super::*;
use crate::{ColliderShape2D, PhysicsEventKind, PhysicsPlugin, PhysicsSettings2D, QueryFilter2D, RigidBody2D, reset_physics_2d, sync_bodies_and_colliders_2d, world2d::step_physics_2d_system};
use me_app::{App, Time};
use me_base::{Vec2, Vec3};
use me_ecs::{LocalTransform, SceneActive};
use PhysicsEventKind::{Enter, Exit};

const DT: f32 = 1.0 / 60.0;
const FALL: f32 = -9.81 * DT;

struct Replay {
    app: App,
    a: Entity,
    b: Entity,
    c: Entity,
}

fn pose(x: f32, y: f32) -> LocalTransform { LocalTransform::from_translation(Vec3::new(x, y, 0.0)) }

impl Replay {
    fn new(sensor: bool, ccd: bool) -> Self {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let gravity = [0.0, if sensor || ccd { 0.0 } else { -9.81 }];
        reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity });
        app.world.resource_mut::<Time>().fixed_dt = DT;
        let size = if ccd { [0.1, 2.0] } else { [4.0, 0.5] };
        let a = app.world.spawn((pose(0.0, if ccd { 0.0 } else { -0.5 }), Collider2D {
            shape: ColliderShape2D::Cuboid { half_extents: size }, is_sensor: sensor, restitution: 0.0, ..Default::default()
        })).id();
        let b = app.world.spawn((if ccd { pose(-1.0, 0.0) } else { pose(-2.0, 0.49) }, RigidBody2D {
            linear_velocity: if ccd { [120.0, 0.0] } else { [0.0, 0.0] }, ccd_enabled: ccd, ..Default::default()
        }, Self::ball(if ccd { 0.1 } else { 0.5 }))).id();
        let c = if ccd { Entity::PLACEHOLDER } else {
            app.world.spawn((pose(2.0, 0.49), RigidBody2D::default(), Self::ball(0.5))).id()
        };
        let mut replay = Self { app, a, b, c };
        assert!(replay.physics().get_collider_ref_2d(&replay.app.world, a).is_none());
        replay.sync();
        replay
    }

    fn ball(radius: f32) -> Collider2D { Collider2D { shape: ColliderShape2D::Ball { radius }, restitution: 0.0, ..Default::default() } }
    fn physics(&self) -> &PhysicsWorld2D { self.app.world.resource() }
    fn reference(&self, entity: Entity) -> ColliderRef2D { self.physics().get_collider_ref_2d(&self.app.world, entity).unwrap() }
    fn refs(&self) -> (ColliderRef2D, ColliderRef2D) { (self.reference(self.a), self.reference(self.b)) }
    fn request(&self, (a, b): (ColliderRef2D, ColliderRef2D), ignore: bool) -> bool { self.physics().ignore_collision_2d(&self.app.world, a, b, ignore) }
    fn sync(&mut self) { sync_bodies_and_colliders_2d(&mut self.app.world); }
    fn step(&mut self) {
        self.app.world.resource_mut::<PhysicsEvents2D>().clear();
        step_physics_2d_system(&mut self.app.world);
    }
    fn move_b(&mut self, y: f32) {
        *self.app.world.get_mut::<LocalTransform>(self.b).unwrap() = pose(-2.0, y);
        self.app.world.resource_mut::<PhysicsWorld2D>().set_body_velocity(self.b, Vec2::ZERO);
    }
    fn active(&self, entity: Entity) -> bool { self.physics().has_active_collision_pair(self.a, entity) }
    fn vy(&self, entity: Entity) -> f32 { self.physics().body_velocity(entity).unwrap().y }
    fn assert_events(&self, solid: &[(Entity, Entity, PhysicsEventKind)], trigger: &[(Entity, Entity, PhysicsEventKind)]) {
        let events = self.app.world.resource::<PhysicsEvents2D>();
        let mut actual: Vec<_> = events.collisions.iter().map(|e| (e.entity_a.min(e.entity_b), e.entity_a.max(e.entity_b), e.kind)).collect();
        let mut expected: Vec<_> = solid.iter().map(|&(a, b, kind)| (a.min(b), a.max(b), kind)).collect();
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected, "collision events");
        let mut actual: Vec<_> = events.triggers.iter().map(|e| (e.sensor, e.other, e.kind)).collect();
        let mut expected = trigger.to_vec();
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected, "trigger events");
    }
    fn quiet(&self) { self.assert_events(&[], &[]); }
}

#[test]
fn ic2_01_target_pair_and_support_response() {
    for reverse in [false, true] {
        let mut r = Replay::new(false, false);
        let (a, b) = r.refs();
        assert!(r.request(if reverse { (b, a) } else { (a, b) }, true));
        r.step();
        r.assert_events(&[(r.a, r.c, Enter)], &[]);
        assert!(!r.active(r.b) && r.active(r.c));
        assert!((r.vy(r.b) - FALL).abs() < 0.0001 && r.vy(r.c) > r.vy(r.b) + 0.1);
    }
}

#[test]
fn ic2_02_existing_collision_exits_once() {
    let mut r = Replay::new(false, false);
    let (a, b) = r.refs();
    r.step();
    r.assert_events(&[(r.a, r.b, Enter), (r.a, r.c, Enter)], &[]);
    r.app.world.resource_mut::<PhysicsEvents2D>().clear();
    assert!(r.request((b, a), true));
    assert!(r.active(r.b));
    r.quiet();
    r.step();
    r.assert_events(&[(r.a, r.b, Exit)], &[]);
    assert!(!r.active(r.b) && r.active(r.c) && r.vy(r.b) < -0.1);
    r.step();
    r.quiet();
}

#[test]
fn ic2_03_restore_recomputes_contact() {
    for separated in [false, true] {
        let mut r = Replay::new(false, false);
        let (a, b) = r.refs();
        assert!(r.request((a, b), true));
        r.step();
        r.assert_events(&[(r.a, r.c, Enter)], &[]);
        r.move_b(if separated { 2.0 } else { 0.49 });
        assert!(r.request((b, a), false));
        r.step();
        if separated {
            r.quiet();
            assert!(!r.active(r.b));
            r.move_b(0.49);
            r.step();
        }
        r.assert_events(&[(r.a, r.b, Enter)], &[]);
        assert!(r.active(r.b) && r.vy(r.b) > FALL + 0.1);
        r.step();
        r.quiet();
        assert!(r.active(r.b));
    }
}

#[test]
fn ic2_04_last_valid_request_wins() {
    let mut r = Replay::new(false, false);
    let (a, b) = r.refs();
    for (first, last, expected) in [(false, false, Some(Enter)), (true, false, None), (true, true, Some(Exit)), (true, true, None), (false, false, Some(Enter))] {
        if expected == Some(Enter) { r.move_b(0.49); }
        assert!(r.request((a, b), first));
        assert!(!r.request((a, a), !last));
        assert!(r.request((b, a), last));
        r.step();
        let mut events: Vec<_> = expected.into_iter().map(|kind| (r.a, r.b, kind)).collect();
        if r.app.world.resource::<PhysicsWorld2D>().fixed_steps == 1 { events.push((r.a, r.c, Enter)); }
        r.assert_events(&events, &[]);
        assert_eq!(r.active(r.b), !last);
    }
}

#[test]
fn ic2_05_publication_lifecycle() {
    for removal in ["entity", "component", "disabled", "inactive"] {
        let mut r = Replay::new(true, false);
        let refs = r.refs();
        r.step();
        r.assert_events(&[], &[(r.a, r.b, Enter), (r.a, r.c, Enter)]);
        assert!(r.request(refs, true));
        r.step();
        r.assert_events(&[], &[(r.a, r.b, Exit)]);
        assert!(r.request(refs, false));
        let old = r.b;
        let recycled = match removal {
            "entity" => Some(r.app.world.despawn_no_free(old).unwrap()),
            "component" => {
                r.app.world.entity_mut(old).remove::<Collider2D>();
                r.app.world.entity_mut(old).insert(Replay::ball(0.5));
                None
            }
            "disabled" => {
                r.app.world.get_mut::<Collider2D>(old).unwrap().enabled = false;
                None
            }
            "inactive" => {
                r.app.world.entity_mut(old).insert(SceneActive(false));
                None
            }
            _ => unreachable!(),
        };
        assert!(!r.request(refs, true) && !r.request(refs, false));
        assert!(r.physics().get_collider_ref_2d(&r.app.world, old).is_none());
        r.step();
        if removal == "component" { r.assert_events(&[], &[(r.a, old, Enter)]); } else { r.quiet(); }
        let state = &r.physics().ignored_collisions;
        assert!(state.active.is_empty() && state.pending.lock().unwrap().is_empty() && state.handles.is_empty());
        match removal {
            "entity" => {
                r.b = recycled.unwrap();
                r.app.world.spawn_at(r.b, (pose(-2.0, 0.49), RigidBody2D::default(), Replay::ball(0.5))).unwrap();
                assert_eq!(old.index(), r.b.index());
                assert_ne!(old, r.b);
            }
            "disabled" => { r.app.world.get_mut::<Collider2D>(old).unwrap().enabled = true; }
            "inactive" => { r.app.world.entity_mut(old).insert(SceneActive(true)); }
            _ => {}
        }
        r.step();
        if removal == "component" { r.quiet(); } else { r.assert_events(&[], &[(r.a, r.b, Enter)]); }
        assert_ne!(refs.1, r.reference(r.b));
        assert!(!r.request(refs, false));
    }
    let mut r = Replay::new(true, false);
    r.step();
    r.app.world.despawn(r.b);
    r.step();
    r.assert_events(&[], &[(r.a, r.b, Exit)]);
    r.step();
    r.quiet();
}

#[test]
fn ic2_06_reset_and_cross_world() {
    let mut r = Replay::new(true, false);
    let refs = r.refs();
    r.step();
    assert!(r.request(refs, true));
    r.step();
    r.assert_events(&[], &[(r.a, r.b, Exit)]);
    assert!(r.request((refs.0, r.reference(r.c)), true));
    let another = Replay::new(true, false);
    assert!(!another.request(refs, false));
    reset_physics_2d(&mut r.app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    r.quiet();
    assert!(r.physics().ignored_collisions.active.is_empty() && r.physics().ignored_collisions.pending.lock().unwrap().is_empty());
    r.sync();
    assert!(!r.request(refs, false));
    r.quiet();
    r.step();
    r.assert_events(&[], &[(r.a, r.b, Enter), (r.a, r.c, Enter)]);
}

#[test]
fn ic2_07_layer_filters_and_point_queries() {
    let mut r = Replay::new(true, false);
    let refs = r.refs();
    r.app.world.get_mut::<Collider2D>(r.b).unwrap().collision_mask = 0;
    let query = |r: &Replay| {
        let filter = QueryFilter2D { layer_mask: 1, ..Default::default() };
        let b = Vec2::new(-2.0, 0.49);
        assert_eq!(r.physics().intersect_point(b, filter), [r.b]);
        assert!(r.physics().intersect_point(b, QueryFilter2D { layer_mask: 0, ..filter }).is_empty());
        assert_eq!(r.physics().intersect_point(Vec2::new(-2.0, -0.5), QueryFilter2D { include_sensors: true, ..filter }), [r.a]);
    };
    query(&r);
    for (mask, request, enter) in [(0, Some(true), Some(r.c)), (0, Some(false), None), (0, Some(true), None), (u32::MAX, None, None), (u32::MAX, Some(false), Some(r.b))] {
        r.app.world.get_mut::<Collider2D>(r.b).unwrap().collision_mask = mask;
        if let Some(ignore) = request { assert!(r.request(refs, ignore)); }
        r.step();
        r.assert_events(&[], &enter.into_iter().map(|entity| (r.a, entity, Enter)).collect::<Vec<_>>());
        query(&r);
    }
}

#[test]
fn ic2_08_query_sync_does_not_consume_and_ignored_overlap_stays_quiet() {
    let mut r = Replay::new(true, false);
    let (a, b) = r.refs();
    r.step();
    r.assert_events(&[], &[(r.a, r.b, Enter), (r.a, r.c, Enter)]);
    r.app.world.resource_mut::<PhysicsEvents2D>().clear();
    assert!(r.request((b, a), true));
    r.app.tick(DT / 4.0);
    assert_eq!(r.app.world.resource::<Time>().fixed_steps_this_frame, 0);
    r.sync();
    r.quiet();
    assert!(r.physics().ignored_collisions.active.is_empty());
    r.step();
    r.assert_events(&[], &[(r.a, r.b, Exit)]);
    for y in [2.0, 0.49] {
        r.move_b(y);
        r.step();
        r.quiet();
    }
    assert!(r.request((a, b), false));
    r.step();
    r.assert_events(&[], &[(r.a, r.b, Enter)]);
}

#[test]
fn ic2_09_replacement_category_and_sleeping_body() {
    let mut r = Replay::new(false, false);
    let refs = r.refs();
    r.step();
    let old_handle = r.physics().collider_handles(r.b).next().unwrap();
    assert!(r.request(refs, true));
    r.app.world.get_mut::<Collider2D>(r.b).unwrap().shape = ColliderShape2D::Cuboid { half_extents: [0.5, 0.5] };
    r.step();
    assert!(!r.physics().collider_handle_is_live(old_handle));
    r.assert_events(&[(r.a, r.b, Exit)], &[]);
    r.app.world.get_mut::<Collider2D>(r.b).unwrap().is_sensor = true;
    crate::set_physics_settings_2d(&mut r.app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    r.move_b(0.49);
    r.step();
    r.quiet();
    assert_eq!(refs, r.refs());
    assert!(r.request(refs, false));
    r.step();
    r.assert_events(&[], &[(r.b, r.a, Enter)]);

    let mut r = Replay::new(true, false);
    let refs = r.refs();
    r.step();
    for (ignore, event) in [(true, Exit), (false, Enter)] {
        let handle = r.physics().body_handle(r.b).unwrap();
        r.app.world.resource_mut::<PhysicsWorld2D>().rigid_body_set[handle].sleep();
        assert_eq!(r.physics().body_is_sleeping(r.b), Some(true));
        assert!(r.request(refs, ignore));
        r.step();
        r.assert_events(&[], &[(r.a, r.b, event)]);
    }
}

#[test]
fn ic2_10_ccd_solid_and_transient_sensor() {
    for (sensor, ignore) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut r = Replay::new(sensor, true);
        if ignore { assert!(r.request(r.refs(), true)); }
        r.step();
        let x = r.app.world.get::<LocalTransform>(r.b).unwrap().translation[0];
        if sensor || ignore { assert!(x > 0.5, "{x}"); } else { assert!(x < 0.0, "{x}"); }
        if ignore { r.quiet(); }
        if sensor && !ignore { r.assert_events(&[], &[(r.a, r.b, Enter), (r.a, r.b, Exit)]); }
    }
}
