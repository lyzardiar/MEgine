use super::{ColliderDistance2D, ColliderDistanceRef2D, Entity, PhysicsWorld2D};
use crate::{Collider2D, ColliderShape2D, CompositeCollider2D, CompositeMember2D, ComputedTileColliderChunks2D, PhysicsEvents2D,
    PhysicsSettings2D, RuntimeBodyBinding, SceneLayer, TileChunkCollisionShape2D, TileColliderChunk2D,
    TileColliderGeometryMode, TilemapCollider2D, reset_physics_2d, sync_bodies_and_colliders_2d};
use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::{Bundle, LocalTransform, ParentEntity, SceneActive, SceneRecordId};
use serde::Serialize;
use std::collections::BTreeMap;

const SETTINGS: PhysicsSettings2D = PhysicsSettings2D { gravity: [0.0; 2] };
pub const PAIR_COUNT: usize = 47;
type Witnesses = ([f32; 2], [f32; 2], [f32; 2], f32);

const TOUCH: Witnesses = ([1.0, 0.0], [1.0, 0.0], [-1.0, 0.0], 0.0);
const PENETRATION: Witnesses = ([1.0, 0.0], [-0.5, 0.0], [-1.0, 0.0], -1.5);
const GAP_TWO: Witnesses = ([1.0, 0.0], [3.0, 0.0], [-1.0, 0.0], 2.0);
const GAP_THREE: Witnesses = ([1.0, 0.0], [4.0, 0.0], [-1.0, 0.0], 3.0);

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Phase { FrameZero, BeforeSync, AfterSync, AfterReset, Restored, FixedStep, ZeroStep }
use Phase::*;

#[derive(Serialize)]
struct Sample {
    case: String,
    variant: String,
    phase: Phase,
    fixed_step: u64,
    is_valid: bool,
    is_overlapped: bool,
    point_a: [f32; 2],
    point_b: [f32; 2],
    normal: [f32; 2],
    distance: f32,
    query_state_unchanged: bool,
    repeat_equal: bool,
}

#[derive(Serialize)]
struct Registration {
    variant: String,
    phase: Phase,
    published: bool,
    issued: bool,
    query_state_unchanged: bool,
}

#[derive(Default, Serialize)]
pub struct Report {
    pub errors: Vec<String>,
    samples: Vec<Sample>,
    registrations: Vec<Registration>,
}

fn snapshot(app: &App) -> impl PartialEq + use<> {
    let physics = app.world.resource::<PhysicsWorld2D>();
    let events = app.world.resource::<PhysicsEvents2D>();
    let colliders: Vec<_> = physics.collider_set.iter().map(|(handle, collider)| (handle, *collider.position())).collect();
    let bodies: Vec<_> = physics.rigid_body_set.iter().map(|(handle, body)| (handle, *body.position(), body.is_sleeping())).collect();
    (physics.fixed_steps, colliders, bodies, events.collisions.clone(), events.triggers.clone())
}

/// Run the independent CD2 truth matrix in the active runtime. CD2-07 uses the
/// already published scene pair, and the remaining cases use isolated publications.
pub fn run(app: &mut App, fixed_pair: [Entity; 2], step_once: impl FnOnce(&mut App)) -> Report {
    let mut replay = Replay { app, report: Report::default(), entities: fixed_pair.to_vec() };
    replay.cd2_07_fixed_step_and_zero_step_publication(fixed_pair, step_once);
    replay.cd2_01_separated();
    replay.cd2_02_tangent_and_both_sides();
    replay.cd2_03_penetration();
    replay.cd2_04_rotation_and_offset();
    replay.cd2_05_swap_all_signs();
    replay.cd2_06_destroy_and_recreate();
    replay.cd2_08_capsules_and_convex_polygon();
    replay.cd2_09_containment();
    replay.cd2_10_ties_and_reverse_order();
    replay.cd2_11_identity_and_re_registration();
    replay.cd2_11_unsupported_publications();
    replay.cd2_12_filter_independence();
    replay.clear();

    let report = &mut replay.report;
    report.samples.sort_by(|a, b| a.case.cmp(&b.case));
    let total = report.samples.len();
    let valid = report.samples.iter().filter(|sample| sample.is_valid).count();
    let overlapped = report.samples.iter().filter(|sample| sample.is_overlapped).count();
    let registrations = report.registrations.len();
    if (total, valid, overlapped, registrations) != (PAIR_COUNT, 35, 7, 10) {
        report.errors.push(format!("unexpected CD2 totals: {total} pairs, {valid} valid, {overlapped} overlapping, {registrations} registration checks"));
    }
    replay.report
}

struct Replay<'a> {
    app: &'a mut App,
    report: Report,
    entities: Vec<Entity>,
}

impl Replay<'_> {
    fn clear(&mut self) {
        for entity in self.entities.drain(..) { self.app.world.despawn(entity); }
        reset_physics_2d(&mut self.app.world, SETTINGS);
    }

    fn spawn(&mut self, bundle: impl Bundle) -> Entity {
        let entity = self.app.world.spawn(bundle).id();
        self.entities.push(entity);
        entity
    }

    fn sync(&mut self) { sync_bodies_and_colliders_2d(&mut self.app.world); }
    fn physics(&self) -> &PhysicsWorld2D { self.app.world.resource() }
    fn reference(&self, entity: Entity) -> Option<ColliderDistanceRef2D> { self.physics().collider_distance_ref(entity) }

    fn shape(&mut self, x: f32, y: f32, shape: ColliderShape2D) -> Entity {
        self.spawn((LocalTransform::from_translation(Vec3::new(x, y, 0.0)), Collider2D { shape, ..Default::default() }))
    }

    fn ball(&mut self, x: f32, y: f32, radius: f32) -> Entity { self.shape(x, y, ColliderShape2D::Ball { radius }) }
    fn cuboid(&mut self, x: f32, y: f32, half_extents: [f32; 2]) -> Entity { self.shape(x, y, ColliderShape2D::Cuboid { half_extents }) }

    fn balls(&mut self, x: f32, y: f32, radius_b: f32) -> (Entity, Entity) {
        self.clear();
        let a = self.ball(0.0, 0.0, 1.0);
        let b = self.ball(x, y, radius_b);
        self.sync();
        (a, b)
    }

    fn pair(&mut self, label: &str, a: Entity, b: Entity, expected: Witnesses) {
        self.check(label, FrameZero, self.reference(a), self.reference(b), Some(expected));
    }

    fn check(&mut self, label: &str, phase: Phase, a: Option<ColliderDistanceRef2D>, b: Option<ColliderDistanceRef2D>, expected: Option<Witnesses>) {
        let (Some(a), Some(b)) = (a, b) else {
            self.report.errors.push(format!("{label}: missing required collider reference"));
            return;
        };
        let before = snapshot(self.app);
        let result = self.physics().collider_distance(a, b);
        let first_unchanged = snapshot(self.app) == before;
        let repeat_equal = self.physics().collider_distance(a, b) == result;
        let query_state_unchanged = first_unchanged && snapshot(self.app) == before;
        let fixed_step = self.physics().fixed_steps;
        let (case, variant) = label.split_once(' ').unwrap_or((label, "pair"));
        self.report.samples.push(Sample { case: case.into(), variant: variant.into(), phase, fixed_step,
            is_valid: result.is_valid, is_overlapped: result.is_overlapped,
            point_a: result.point_a.to_array(), point_b: result.point_b.to_array(), normal: result.normal.to_array(), distance: result.distance,
            query_state_unchanged, repeat_equal });
        if fixed_step != u64::from(matches!(phase, FixedStep | ZeroStep)) {
            self.report.errors.push(format!("{label}: unexpected fixed step {fixed_step}"));
        }
        if !query_state_unchanged || !repeat_equal {
            self.report.errors.push(format!("{label}: query mutated the publication or changed on repeat"));
        }
        if !matches_witnesses(result, expected) {
            self.report.errors.push(format!("{label}: expected {expected:?}, got {result:?}"));
        }
    }

    fn check_registration(&mut self, entity: Entity, label: &str, expected_published: bool) {
        let before = snapshot(self.app);
        let published = self.physics().collider_to_entity.values().any(|owner| owner.entity == entity);
        let issued = self.reference(entity).is_some();
        let query_state_unchanged = snapshot(self.app) == before;
        self.report.registrations.push(Registration { variant: label.into(), phase: AfterSync, published, issued, query_state_unchanged });
        if published != expected_published || issued || !query_state_unchanged {
            self.report.errors.push(format!("CD2-11 {label}: published={published}, issued={issued}, state unchanged={query_state_unchanged}"));
        }
    }

    fn cd2_01_separated(&mut self) {
        let (a, b) = self.balls(3.0, 4.0, 2.0);
        self.pair("CD2-01", a, b, ([0.6, 0.8], [1.8, 2.4], [-0.6, -0.8], 2.0));
    }

    fn cd2_02_tangent_and_both_sides(&mut self) {
        let (a, b) = self.balls(2.0, 0.0, 1.0);
        let (a, b_ref) = (self.reference(a), self.reference(b));
        self.check("CD2-02 tangent", FrameZero, a, b_ref, Some(TOUCH));
        for (label, gap) in [("CD2-02 near-separated", 1.0 / 4096.0), ("CD2-02 near-penetrating", -1.0 / 4096.0)] {
            self.app.world.get_mut::<LocalTransform>(b).unwrap().translation[0] = 2.0 + gap;
            self.sync();
            self.check(label, AfterSync, a, b_ref, Some(([1.0, 0.0], [1.0 + gap, 0.0], [-1.0, 0.0], gap)));
        }
    }

    fn cd2_03_penetration(&mut self) {
        let (a, b) = self.balls(1.0, 0.0, 1.5);
        self.pair("CD2-03", a, b, PENETRATION);
    }

    fn cd2_04_rotation_and_offset(&mut self) {
        self.clear();
        let a = self.cuboid(1.0, 2.0, [2.0, 0.5]);
        self.app.world.entity_mut(a).insert(LocalTransform::from_trs(Vec3::new(1.0, 2.0, 0.0), Quat::from_rotation_z(4.0_f32.atan2(3.0)), Vec3::ONE));
        self.app.world.get_mut::<Collider2D>(a).unwrap().offset = [1.0, 0.0];
        let b = self.ball(0.0, 4.0, 0.5);
        self.sync();
        self.pair("CD2-04", a, b, ([1.2, 3.1], [0.4, 3.7], [0.8, -0.6], 1.0));
    }

    fn swapped(&mut self, label: &str, a: Entity, b: Entity, expected: Witnesses) {
        let first = self.report.samples.len();
        self.pair(&format!("{label} forward"), a, b, expected);
        let (point_a, point_b, normal, distance) = expected;
        self.pair(&format!("{label} reverse"), b, a, (point_b, point_a, normal.map(|v| -v), distance));
        if let [forward, reverse] = &self.report.samples[first..] {
            if forward.point_a != reverse.point_b || forward.point_b != reverse.point_a
                || forward.normal != reverse.normal.map(|v| -v) || forward.distance != reverse.distance
                || forward.is_valid != reverse.is_valid || forward.is_overlapped != reverse.is_overlapped {
                self.report.errors.push(format!("{label}: reverse query did not swap witnesses and negate normal exactly"));
            }
        }
    }

    fn cd2_05_swap_all_signs(&mut self) {
        let (a, b) = self.balls(0.0, 3.0, 1.0);
        self.swapped("CD2-05 separated", a, b, ([0.0, 1.0], [0.0, 2.0], [0.0, -1.0], 1.0));
        let (a, b) = self.balls(2.0, 0.0, 1.0);
        self.swapped("CD2-05 tangent", a, b, TOUCH);
        let (a, b) = self.balls(1.0, 0.0, 1.5);
        self.swapped("CD2-05 penetrating", a, b, PENETRATION);
    }

    fn cd2_06_destroy_and_recreate(&mut self) {
        let (a, b) = self.balls(4.0, 0.0, 1.0);
        let (a, old) = (self.reference(a), self.reference(b));
        self.check("CD2-06 initial", FrameZero, a, old, Some(GAP_TWO));
        let new = self.app.world.despawn_no_free(b).unwrap();
        self.entities.retain(|&entity| entity != b);
        self.check("CD2-06 destroyed before sync", BeforeSync, a, old, Some(GAP_TWO));
        self.sync();
        self.check("CD2-06 destroyed after sync", AfterSync, a, old, None);
        self.app.world.spawn_at(new, (LocalTransform::from_translation(Vec3::new(5.0, 0.0, 0.0)),
            Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 }, ..Default::default() })).unwrap();
        if new.index() != b.index() || new == b {
            self.report.errors.push("CD2-06: replacement must reuse the index with a new generation".into());
        }
        self.entities.push(new);
        self.sync();
        self.check("CD2-06 recreated old reference", Restored, a, old, None);
        self.check("CD2-06 recreated new reference", Restored, a, self.reference(new), Some(GAP_THREE));
    }

    fn cd2_07_fixed_step_and_zero_step_publication(&mut self, [a, b]: [Entity; 2], step_once: impl FnOnce(&mut App)) {
        self.app.world.resource_mut::<Time>().fixed_dt = 1.0 / 64.0;
        let (a_ref, b_ref) = (self.reference(a), self.reference(b));
        self.check("CD2-07 initial", FrameZero, a_ref, b_ref, Some(GAP_TWO));
        step_once(self.app);
        self.check("CD2-07 fixed step", FixedStep, a_ref, b_ref, Some(GAP_THREE));
        self.app.world.get_mut::<LocalTransform>(b).unwrap().translation[0] = 9.0;
        self.app.tick(0.0);
        self.check("CD2-07 zero-step frame", ZeroStep, a_ref, b_ref, Some(GAP_THREE));
    }

    fn cd2_08_capsules_and_convex_polygon(&mut self) {
        self.clear();
        let a = self.shape(0.0, 0.0, ColliderShape2D::CapsuleX { half_height: 1.5, radius: 0.5 });
        let b = self.ball(3.5, 0.0, 0.5);
        self.sync();
        self.pair("CD2-08 horizontal", a, b, ([2.0, 0.0], [3.0, 0.0], [-1.0, 0.0], 1.0));
        self.clear();
        let a = self.shape(0.0, 0.0, ColliderShape2D::CapsuleY { half_height: 1.5, radius: 0.5 });
        let b = self.ball(0.0, 3.5, 0.5);
        self.sync();
        self.pair("CD2-08 vertical", a, b, ([0.0, 2.0], [0.0, 3.0], [0.0, -1.0], 1.0));
        self.clear();
        let a = self.shape(0.0, 0.0, ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [4.0, 0.0], [0.0, 3.0]] });
        let b = self.ball(1.0, -2.0, 0.5);
        self.sync();
        self.pair("CD2-08 triangle", a, b, ([1.0, 0.0], [1.0, -1.5], [0.0, 1.0], 1.5));
    }

    fn cd2_09_containment(&mut self) {
        self.clear();
        let a = self.ball(0.0, 1.0, 0.5);
        let b = self.cuboid(0.0, 0.0, [3.0, 2.0]);
        self.sync();
        self.pair("CD2-09", a, b, ([0.0, 0.5], [0.0, 2.0], [0.0, 1.0], -1.5));
    }

    fn cd2_10_ties_and_reverse_order(&mut self) {
        let (a, b) = self.balls(0.0, 0.0, 1.0);
        let (a, b) = if a.to_bits() < b.to_bits() { (a, b) } else { (b, a) };
        self.swapped("CD2-10 concentric", a, b, ([-1.0, 0.0], [1.0, 0.0], [1.0, 0.0], -2.0));
        self.clear();
        let a = self.cuboid(0.0, 0.0, [1.0; 2]);
        let b = self.cuboid(0.0, 0.0, [1.0; 2]);
        let (a, b) = if a.to_bits() < b.to_bits() { (a, b) } else { (b, a) };
        self.app.world.get_mut::<LocalTransform>(b).unwrap().translation[0] = 4.0;
        self.sync();
        self.swapped("CD2-10 parallel", a, b, ([1.0, -1.0], [3.0, -1.0], [-1.0, 0.0], 2.0));
    }

    fn cd2_11_identity_and_re_registration(&mut self) {
        let (a, b) = self.balls(4.0, 0.0, 1.0);
        let (a_ref, b_ref) = (self.reference(a), self.reference(b));
        // Publish the same entities to a second physics world to isolate the session check.
        let mut foreign = PhysicsWorld2D::default();
        let frames = foreign.synchronize(&mut self.app.world, &mut PhysicsEvents2D::default(), false);
        foreign.push_transforms(frames, None);
        foreign.publish_collider_distances();
        let foreign_ref = foreign.collider_distance_ref(b);
        if !b_ref.zip(foreign_ref).is_some_and(|(local, other)| local.entity == other.entity && local.handle == other.handle && local.session != other.session) {
            self.report.errors.push("CD2-11: foreign reference must differ only by physics session".into());
        }
        self.check("CD2-11 self", FrameZero, a_ref, a_ref, None);
        self.check("CD2-11 foreign world", FrameZero, a_ref, foreign_ref, None);
        reset_physics_2d(&mut self.app.world, SETTINGS);
        self.sync();
        self.check("CD2-11 prior session", AfterReset, self.reference(a), b_ref, None);
        let (a_ref, b_ref) = (self.reference(a), self.reference(b));
        self.app.world.get_mut::<Collider2D>(b).unwrap().friction = 0.25;
        self.sync();
        self.check("CD2-11 surface update", AfterSync, a_ref, b_ref, Some(GAP_TWO));
        self.app.world.get_mut::<Collider2D>(b).unwrap().shape = ColliderShape2D::Ball { radius: 2.0 };
        self.sync();
        self.check("CD2-11 replaced shape old", AfterSync, a_ref, b_ref, None);
        self.check("CD2-11 replaced shape new", AfterSync, a_ref, self.reference(b), Some(([1.0, 0.0], [2.0, 0.0], [-1.0, 0.0], 1.0)));
        for mode in ["disabled", "removed", "inactive ancestor"] {
            let (a, b) = self.balls(4.0, 0.0, 1.0);
            let ancestor = self.spawn((LocalTransform::IDENTITY, SceneActive(true)));
            let parent = self.spawn((LocalTransform::IDENTITY, ParentEntity(ancestor)));
            self.app.world.entity_mut(b).insert(ParentEntity(parent));
            self.sync();
            let (a, old) = (self.reference(a), self.reference(b));
            let collider = self.app.world.get::<Collider2D>(b).unwrap().clone();
            match mode {
                "disabled" => self.app.world.get_mut::<Collider2D>(b).unwrap().enabled = false,
                "removed" => { self.app.world.entity_mut(b).remove::<Collider2D>(); }
                _ => self.app.world.get_mut::<SceneActive>(ancestor).unwrap().0 = false,
            }
            self.check(&format!("CD2-11 {mode} before sync"), BeforeSync, a, old, Some(GAP_TWO));
            self.sync();
            self.check(&format!("CD2-11 {mode} after sync"), AfterSync, a, old, None);
            self.check_registration(b, mode, false);
            match mode {
                "disabled" | "removed" => { self.app.world.entity_mut(b).insert(collider); }
                _ => self.app.world.get_mut::<SceneActive>(ancestor).unwrap().0 = true,
            }
            self.sync();
            self.check(&format!("CD2-11 {mode} restored old"), Restored, a, old, None);
            self.check(&format!("CD2-11 {mode} restored new"), Restored, a, self.reference(b), Some(GAP_TWO));
        }
    }

    fn cd2_11_unsupported_publications(&mut self) {
        self.clear();
        let missing = self.spawn(());
        let invalid = self.ball(0.0, 0.0, 0.0);
        let edge = self.shape(0.0, 0.0, ColliderShape2D::Edge { vertices: vec![[0.0, 0.0], [2.0, 0.0]] });
        let concave = self.shape(0.0, 0.0, ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [4.0, 0.0], [2.0, 1.0], [4.0, 4.0], [0.0, 4.0]] });
        let group = self.spawn((LocalTransform::IDENTITY, SceneRecordId(100), CompositeCollider2D::default()));
        let bars = [(0.0, -2.0, [3.0, 1.0]), (0.0, 2.0, [3.0, 1.0]), (-2.0, 0.0, [1.0; 2]), (2.0, 0.0, [1.0; 2]), (12.0, 0.0, [1.0; 2])];
        let [first_source, ..] = bars.map(|(x, y, half_extents)| {
            let source = self.cuboid(x, y, half_extents);
            self.app.world.entity_mut(source).insert(CompositeMember2D { group: RuntimeBodyBinding::Entity { entity: group, stable_id: 100 } });
            source
        });
        let tilemap = self.spawn((LocalTransform::IDENTITY, TilemapCollider2D { geometry_mode: TileColliderGeometryMode::MergedRects, ..Default::default() },
            ComputedTileColliderChunks2D { chunks: BTreeMap::from([([0, 0], TileColliderChunk2D { revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([4.0, 0.5], [0.5, 0.5])]) })]) }));
        self.sync();
        for (label, entity, published) in [("missing", missing, false), ("invalid shape", invalid, false), ("edge", edge, true), ("concave", concave, true),
            ("composite with hole and multiple islands", group, true), ("tilemap chunk", tilemap, true), ("composite source", first_source, false)] {
            self.check_registration(entity, label, published);
        }
    }

    fn cd2_12_filter_independence(&mut self) {
        let (a, b) = self.balls(3.0, 0.0, 1.0);
        for (entity, layer, sensor) in [(a, 1, false), (b, 2, true)] {
            self.app.world.entity_mut(entity).insert(SceneLayer(layer));
            let mut collider = self.app.world.get_mut::<Collider2D>(entity).unwrap();
            collider.collision_mask = 0;
            collider.is_sensor = sensor;
        }
        self.sync();
        self.check("CD2-12", AfterSync, self.reference(a), self.reference(b), Some(([1.0, 0.0], [2.0, 0.0], [-1.0, 0.0], 1.0)));
    }
}

fn matches_witnesses(result: ColliderDistance2D, expected: Option<Witnesses>) -> bool {
    let Some((point_a, point_b, normal, distance)) = expected else {
        return result == ColliderDistance2D::default() && result.distance.to_bits() == 0;
    };
    result.is_valid
        && result.is_overlapped == (distance < 0.0)
        && (result.distance > 0.0) == (distance > 0.0)
        && (result.distance < 0.0) == (distance < 0.0)
        && (distance != 0.0 || result.distance.to_bits() == 0)
        && [(result.point_a, point_a), (result.point_b, point_b), (result.normal, normal)]
            .into_iter().all(|(actual, expected)| actual.distance(expected.into()) <= 1e-5)
        && (result.distance - distance).abs() <= 1e-5
        && (result.normal.length() - 1.0).abs() <= 1e-5
        && (result.point_a - result.point_b - result.normal * result.distance).length() <= 3e-5
}

#[cfg(test)]
fn test_app() -> App {
    let mut app = App::new();
    app.add_plugin(crate::PhysicsPlugin);
    reset_physics_2d(&mut app.world, SETTINGS);
    app
}

#[cfg(test)]
fn assert_report(report: Report) {
    for row in &report.samples {
        println!("{} {}: valid={} overlapped={} A={:?} B={:?} n={:?} d={:.9}", row.case, row.variant,
            row.is_valid, row.is_overlapped, row.point_a, row.point_b, row.normal, row.distance);
    }
    for row in &report.registrations { println!("CD2-11 {}: published={} issued={}", row.variant, row.published, row.issued); }
    assert!(report.errors.is_empty(), "{:?}", report.errors);
}

#[cfg(test)]
macro_rules! cd2_tests {
    ($($name:ident),+ $(,)?) => {$(
        #[test]
        fn $name() {
            let mut app = test_app();
            let mut replay = Replay { app: &mut app, report: Report::default(), entities: Vec::new() };
            replay.$name();
            assert_report(replay.report);
        }
    )+};
}

#[cfg(test)]
cd2_tests!(cd2_01_separated, cd2_02_tangent_and_both_sides, cd2_03_penetration, cd2_04_rotation_and_offset,
    cd2_05_swap_all_signs, cd2_06_destroy_and_recreate, cd2_08_capsules_and_convex_polygon, cd2_09_containment,
    cd2_10_ties_and_reverse_order, cd2_11_identity_and_re_registration, cd2_11_unsupported_publications, cd2_12_filter_independence);

#[cfg(test)]
#[test]
fn cd2_07_fixed_step_and_zero_step_publication() {
    use crate::{BodyKind, RigidBody2D};
    let mut app = test_app();
    let collider = Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 }, ..Default::default() };
    let a = app.world.spawn((LocalTransform::IDENTITY, collider.clone())).id();
    let b = app.world.spawn((LocalTransform::from_translation(Vec3::new(4.0, 0.0, 0.0)), collider,
        RigidBody2D { kind: BodyKind::KinematicPosition, linear_velocity: [64.0, 0.0], ..Default::default() })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let mut replay = Replay { app: &mut app, report: Report::default(), entities: Vec::new() };
    replay.cd2_07_fixed_step_and_zero_step_publication([a, b], App::tick_fixed_once);
    assert_report(replay.report);
}
