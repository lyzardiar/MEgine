use super::*;
use me_physics::{CompositeMemberStatus2D, PhysicsEventKind::{Enter, Exit}, TriggerEvent2D};

const GROUP: u64 = 100;
const A: u64 = 101;
const B: u64 = 102;
const C: u64 = 103;
const ACTOR: u64 = 200;
const GROUP_LAYER: u8 = 3;
const ACTOR_LAYER: u8 = 4;
const SOURCE_LAYER: u8 = 2;

pub(super) fn co_01(run: &mut Replay<'_>) -> Result {
    run.fixture("co01-seam", [0.0, -9.81], &[
        group(GROUP, GROUP_LAYER, u32::MAX),
        rect(A, GROUP, [0.0, -1.0], [2.0, 0.0], ""),
        rect(B, GROUP, [2.0, -1.0], [4.0, 0.0], ""),
        entity(ACTOR, [0.25, 0.15], [1.0; 2], "collider_2d:Some((shape:Ball(radius:0.15),friction:0.0,restitution:0.0)),rigid_body_2d:Some((kind:Dynamic,lock_rotation:true,linear_velocity:(1.0,0.0))),"),
    ])?;
    let (group, a, b, ball) = (run.entity(GROUP)?, run.entity(A)?, run.entity(B)?, run.entity(ACTOR)?);
    let f0 = run.sample("initial publication", 0, &[], &[], &[ball], &[group])?;
    ensure(empty_events(&f0), || "CO-01 F0 emitted events".into())?;
    let initial = f0.bodies[0].ok_or("CO-01 missing F0 ball")?;
    ensure(initial.position.distance(Vec2::new(0.25, 0.15)) <= EPS && initial.linear_velocity.distance(Vec2::X) <= EPS, || format!("CO-01 F0 ball {initial:?}"))?;
    let generation = published(run, group, 4.0, 1, 0, &[a, b])?;
    let physics = run.physics();
    let snapshot = physics.composite_snapshot(group).unwrap();
    let handles = snapshot.handles.clone();
    let shared_edge = snapshot.rings.iter().any(|ring| ring.vertices.iter().zip(ring.vertices.iter().cycle().skip(1))
        .any(|(a, b)| close(a[0], 2.0) && close(b[0], 2.0) && (a[1] - b[1]).abs() > EPS));
    run.observe("source seam", json!({"x": 2.0, "boundary_contains_shared_edge": shared_edge}));
    ensure(!shared_edge, || "CO-01 shared source edge x=2 was published".into())?;

    let (mut enters, mut seam_support, mut x) = (0, 0, initial.position.x);
    for step in 1..=210 {
        run.step();
        let sample = run.sample("slide", step, &[], &[], &[ball], &[group])?;
        let body = sample.bodies[0].ok_or_else(|| format!("CO-01 F{step} missing ball"))?;
        x = body.position.x;
        ensure((0.12..=0.18).contains(&body.position.y) && (0.95..=1.05).contains(&body.linear_velocity.x),
            || format!("CO-01 F{step} ball outside slide envelope: {body:?}"))?;
        ensure(sample.events.triggers.is_empty(), || format!("CO-01 F{step} unexpected trigger"))?;
        let supports_ball = |a, b, normal: Vec2| {
            let pair = (a, b);
            (pair == (group, ball) && normal.y >= 0.99) || (pair == (ball, group) && -normal.y >= 0.99)
        };
        for event in sample.events.collisions {
            ensure(event.kind == Enter && supports_ball(event.entity_a, event.entity_b, event.normal_a_to_b),
                || format!("CO-01 F{step} unexpected collision {event:?}"))?;
            enters += 1;
        }
        for contact in sample.contacts {
            ensure(supports_ball(contact.entity_a, contact.entity_b, contact.normal_a_to_b),
                || format!("CO-01 F{step} invalid support at x={x}: {contact:?}"))?;
            if (x - 2.0).abs() <= 0.15 { seam_support += 1; }
        }
    }
    run.observe("slide summary", json!({"final_x": x, "collision_enters": enters, "seam_support_contacts": seam_support}));
    ensure((3.65..=3.85).contains(&x) && enters == 1 && seam_support > 0, || format!("CO-01 F210 x={x}, Enter={enters}, seam support contacts={seam_support}"))?;
    let snapshot = run.physics().composite_snapshot(group).ok_or("CO-01 missing final group")?;
    ensure(snapshot.generation == generation && snapshot.handles == handles, || "CO-01 steady slide changed published group identity".into())
}

pub(super) fn co_02(run: &mut Replay<'_>) -> Result {
    for (variant, group_mask, actor_mask) in [
        ("both", 1 << ACTOR_LAYER, 1 << GROUP_LAYER), ("group-denies", 0, 1 << GROUP_LAYER), ("sensor-denies", 1 << ACTOR_LAYER, 0),
    ] {
        run.fixture(&format!("co02-{variant}"), ZERO, &[
            group(GROUP, GROUP_LAYER, group_mask),
            rect(A, GROUP, [0.0, 0.0], [3.0, 1.0], &format!("layer:{SOURCE_LAYER},")),
            rect(B, GROUP, [2.0, 0.0], [5.0, 1.0], &format!("layer:{SOURCE_LAYER},")),
            sensor(ACTOR, [-1.0, 0.5], ACTOR_LAYER, actor_mask),
        ])?;
        let (group, a, b, sensor) = (run.entity(GROUP)?, run.entity(A)?, run.entity(B)?, run.entity(ACTOR)?);
        let filter = QueryFilter2D { include_sensors: false, ..Default::default() };
        let queries = [
            filter, QueryFilter2D { layer_mask: 1 << GROUP_LAYER, ..filter },
            QueryFilter2D { exclude_entity: Some(a), ..filter }, QueryFilter2D { exclude_entity: Some(b), ..filter },
            QueryFilter2D { layer_mask: 1 << SOURCE_LAYER, ..filter }, QueryFilter2D { exclude_entity: Some(group), ..filter },
        ];
        let origin = Vec2::new(-1.0, 0.5);
        let inside = Vec2::new(1.0, 0.5);
        let point = Vec2::new(2.5, 0.5);
        let rays = queries.map(|filter| PhysicsRayProbe2D { filter, ..ray(origin, Vec2::X, 8.0, true) });
        let rays = [rays.as_slice(), &[PhysicsRayProbe2D { filter, ..ray(inside, Vec2::X, 8.0, false) },
            PhysicsRayProbe2D { filter, ..ray(inside, Vec2::X, 8.0, true) }]].concat();
        let f0 = run.sample_filtered("filter and ownership", 0, &rays, &queries.map(|filter| (point, filter)), &[sensor], &[group])?;
        published(run, group, 5.0, 1, 0, &[a, b])?;
        ensure(empty_events(&f0), || format!("CO-02 {variant} F0 emitted events"))?;
        for index in 0..4 {
            hit(&f0, index, group, 1.0, Vec2::new(0.0, 0.5), Vec2::NEG_X)?;
            ensure(f0.points[index] == [group], || format!("CO-02 {variant} F0 point {index} owners: {:?}", f0.points[index]))?;
        }
        for index in 4..6 {
            ensure(f0.rays[index].is_empty() && f0.points[index].is_empty(), || format!("CO-02 {variant} F0 excluded query {index} hit"))?;
        }
        hit(&f0, 6, group, 4.0, Vec2::new(5.0, 0.5), Vec2::X)?;
        hit(&f0, 7, group, 0.0, inside, Vec2::NEG_X)?;

        let path = [-1.0].into_iter().chain((1..=19).map(|index| index as f32 * 0.25)).chain([6.0, 6.0]);
        for (index, x) in path.enumerate() {
            let position = Vec2::new(x, 0.5);
            move_to(run, sensor, position)?;
            run.step();
            let step = index as u64 + 1;
            let sample = run.sample("sensor transit", step, &[], &[], &[sensor], &[group])?;
            let kind = match (variant, index) { ("both", 1) => Some(Enter), ("both", 20) => Some(Exit), _ => None };
            let expected: Vec<_> = kind.into_iter().map(|kind| TriggerEvent2D { kind, sensor, other: group }).collect();
            ensure(sample.bodies[0].is_some_and(|body| body.position.distance(position) <= EPS), || format!("CO-02 {variant} F{step} sensor did not reach {position:?}"))?;
            ensure(sample.events.collisions.is_empty() && sample.events.triggers == expected,
                || format!("CO-02 {variant} F{step} expected {expected:?}; collisions {:?}, triggers {:?}", sample.events.collisions, sample.events.triggers))?;
        }
    }
    Ok(())
}

pub(super) fn co_03(run: &mut Replay<'_>) -> Result {
    run.open(concave_boxes())?;
    concave(run, false, &[A, B, C])?;
    for reverse in [false, true] {
        for mirror in [false, true] {
            run.open(concave_polygon(reverse, mirror))?;
            concave(run, mirror, &[A])?;
        }
    }
    Ok(())
}

pub(crate) fn concave_boxes() -> Fixture {
    Fixture::new("co03-boxes", vec![
        group(GROUP, GROUP_LAYER, u32::MAX),
        rect(A, GROUP, [0.0, 0.0], [4.0, 1.0], ""),
        rect(B, GROUP, [0.0, 1.0], [1.0, 4.0], ""),
        rect(C, GROUP, [3.0, 1.0], [4.0, 4.0], ""),
    ])
}

pub(crate) fn concave_polygon(reverse: bool, mirror: bool) -> Fixture {
    let mut vertices = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [3.0, 4.0], [3.0, 1.0], [1.0, 1.0], [1.0, 4.0], [0.0, 4.0]];
    if reverse { vertices.reverse(); }
    let points = vertices.iter().map(|[x, y]| format!("({x:?},{y:?})")).collect::<Vec<_>>().join(",");
    let parent = if mirror { "parent_id:Some(300)," } else { "" };
    let mut rows = vec![group(GROUP, GROUP_LAYER, u32::MAX), member(A, GROUP, ZERO, &format!("Polygon(vertices:[{points}])"), parent)];
    if mirror { rows.push(entity(300, [10.0, 0.0], [-1.0, 1.0], "")); }
    let winding = if reverse { "cw" } else { "ccw" };
    let suffix = if mirror { "-mirror" } else { "" };
    Fixture::new(format!("co03-polygon-{winding}{suffix}"), rows)
}

fn concave(run: &mut Replay<'_>, mirrored: bool, members: &[u64]) -> Result {
    let group = run.entity(GROUP)?;
    let sources = members.iter().map(|&id| run.entity(id)).collect::<Result<Vec<_>>>()?;
    let point = |x, y| Vec2::new(if mirrored { 10.0 - x } else { x }, y);
    let rays = [ray(point(2.0, 5.0), Vec2::NEG_Y, 3.9, true), ray(point(2.0, 5.0), Vec2::NEG_Y, 6.0, true),
        ray(point(0.5, 5.0), Vec2::NEG_Y, 6.0, true)];
    let points = [point(2.0, 2.0), point(0.5, 2.0)];
    for step in 0..=1 {
        if step != 0 { run.step(); }
        let sample = run.sample("concave queries", step, &rays, &points, &[], &[group])?;
        published(run, group, 10.0, 1, 0, &sources)?;
        ensure(sample.rays[0].is_empty() && sample.points[0].is_empty() && sample.points[1] == [group] && empty_events(&sample),
            || format!("CO-03 {} F{step} short ray, notch, wall owner or event mismatch", run.variant))?;
        hit(&sample, 1, group, 4.0, point(2.0, 1.0), Vec2::Y)?;
        hit(&sample, 2, group, 1.0, point(0.5, 4.0), Vec2::Y)?;
    }
    Ok(())
}

fn empty_events(sample: &PhysicsStepSample2D) -> bool {
    sample.events.collisions.is_empty() && sample.events.triggers.is_empty()
}

fn published(run: &mut Replay<'_>, group: Entity, area: f64, outer: usize, holes: usize, sources: &[Entity]) -> Result<u64> {
    let physics = run.physics();
    let snapshot = physics.composite_snapshot(group).ok_or_else(|| format!("no published group: {:?}", physics.composite_group_issue(group)))?;
    let actual_holes = snapshot.rings.iter().filter(|ring| ring.is_hole).count();
    ensure((snapshot.area - area).abs() <= f64::from(EPS) && actual_holes == holes && snapshot.rings.len() == outer + holes,
        || format!("expected area {area}, {outer} outer, {holes} holes; got area {}, {} outer, {actual_holes} holes", snapshot.area, snapshot.rings.len() - actual_holes))?;
    ensure(!snapshot.handles.is_empty() && snapshot.handles.iter().all(|&handle| physics.collider_entity(handle) == Some(group)),
        || "published collider handles did not resolve to the group".into())?;
    ensure(sources.iter().all(|&source| physics.composite_member_status(source) == Some(CompositeMemberStatus2D::Consumed { group })
        && physics.independent_collider_2d(source).is_none()), || "expected all sources consumed without an independent slot".into())?;
    Ok(snapshot.generation)
}
