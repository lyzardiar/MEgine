//! CO-04 through CO-06 against the shared scene loader and fixed-step clock.

use super::{Fixture, Replay, Result, ZERO, entity, group as group_row, hit, move_to, ray, sensor as sensor_row};
use me_base::Vec2;
use me_ecs::Entity;
use me_physics::{Collider2D, CompositeBuildError2D, CompositeCollider2D, CompositeIssue2D, CompositeMember2D, CompositeMemberStatus2D,
    CompositeRing2D, PhysicsEventKind::{Enter, Exit}, PhysicsStepSample2D, RuntimeBodyBinding, TriggerEvent2D};
use serde_json::json;
use std::collections::BTreeSet;

const TOL: f32 = 1e-4;
const GROUP: u64 = 100;
const A: u64 = 101;
const B: u64 = 102;
const CURVE: u64 = 103;
const SENSOR: u64 = 200;
const OTHER: u64 = 300;

pub(super) fn co_04(run: &mut Replay<'_>) -> Result<()> {
    let center = Vec2::splat(2.);
    run.open(hole_fixture())?;
    let union = run.entity(GROUP)?;
    let sensor = run.entity(SENSOR)?;
    let rays = [ray(center, Vec2::X, 4., true), ray(Vec2::new(0.5, 2.), Vec2::X, 4., false)];
    for (step, label) in ["hole-f0", "hole-center", "hole-wall-enter", "hole-wall-hold"].into_iter().enumerate() {
        let sample = run.sample(label, step as u64, &rays, &[center, Vec2::new(1., 2.)], &[sensor], &[union])?;
        topology(run, union, Some(12.), 1, 1)?;
        points(&sample, &[&[], &[union]])?;
        hit(&sample, 0, union, 1., Vec2::new(3., 2.), Vec2::NEG_X)?;
        hit(&sample, 1, union, 0.5, Vec2::new(1., 2.), Vec2::X)?;
        let enter = [TriggerEvent2D { kind: Enter, sensor, other: union }];
        triggers(&sample, if step == 2 { &enter } else { &[] })?;
        if step == 1 { move_to(run, sensor, Vec2::new(3.25, 2.))?; }
        if step < 3 { run.step(); }
    }
    Ok(())
}

pub(crate) fn hole_fixture() -> Fixture {
    Fixture::new("co04-hole", vec![group(GROUP), rect(A, GROUP, [0., 0.], [4., 1.]), rect(B, GROUP, [0., 3.], [4., 4.]),
        rect(103, GROUP, [0., 1.], [1., 3.]), rect(104, GROUP, [3., 1.], [4., 3.]), sensor(Vec2::splat(2.))])
}

pub(crate) fn islands_fixture() -> Fixture {
    Fixture::new("co05-islands", vec![group(GROUP), rect(A, GROUP, [0., 0.], [1., 1.]), rect(B, GROUP, [3., 0.], [4., 1.])])
}

pub(super) fn co_05(run: &mut Replay<'_>) -> Result<()> {
    run.open(islands_fixture())?;
    let union = run.entity(GROUP)?;
    let b = run.entity(B)?;
    let rays = [ray(Vec2::new(-1., 0.5), Vec2::X, 6., true), ray(Vec2::splat(2.), Vec2::NEG_Y, 4., true)];
    let sample = run.sample("separated-f0", 0, &rays, &[Vec2::splat(0.5), Vec2::new(3.5, 0.5)], &[], &[union])?;
    topology(run, union, Some(2.), 2, 0)?;
    points(&sample, &[&[union], &[union]])?;
    hit(&sample, 0, union, 1., Vec2::new(0., 0.5), Vec2::NEG_X)?;
    check(sample.rays[1].is_empty(), "ray through the gap hit an island")?;
    triggers(&sample, &[])?;

    move_to(run, b, Vec2::splat(1.5))?;
    run.step();
    let sample = run.sample("point-touch", 1, &[], &[Vec2::ONE, Vec2::new(0.5, 1.5), Vec2::new(1.5, 0.5)], &[], &[union])?;
    let rings = topology(run, union, Some(2.), 2, 0)?;
    let touch_count = rings.iter().filter(|ring| ring.vertices.iter().any(|&point| Vec2::from_array(point).distance(Vec2::ONE) <= TOL)).count();
    run.observe("rings-at-touch", json!({"fixed_step": 1, "ring_count": touch_count}));
    check(touch_count == 2, "both island outlines must retain the shared vertex")?;
    points(&sample, &[&[union], &[], &[]])?;
    triggers(&sample, &[])?;
    curves(run)
}

const CURVES: [(u64, Vec2, Vec2, f32, &str); 3] = [(A, Vec2::ZERO, Vec2::X, 0., "Ball(radius:0.5)"),
    (B, Vec2::new(4., 0.), Vec2::X, 0.75, "CapsuleX(half_height:0.75,radius:0.5)"),
    (CURVE, Vec2::new(8., 0.), Vec2::Y, 0.75, "CapsuleY(half_height:0.75,radius:0.5)")];

pub(crate) fn curves_fixture() -> Fixture {
    let mut rows = vec![group(GROUP)];
    rows.extend(CURVES.iter().map(|&(id, center, _, _, kind)| shape(id, GROUP, center, kind, true)));
    Fixture::new("co05-curves", rows)
}

pub(crate) fn curve_poles() -> impl Iterator<Item = (Vec2, Vec2)> {
    CURVES.into_iter().flat_map(|(_, center, axis, half_height, _)| {
        [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].map(|normal| (center + normal * (0.5 + half_height * axis.dot(normal).abs()), normal))
    })
}

fn curves(run: &mut Replay<'_>) -> Result<()> {
    run.open(curves_fixture())?;
    let union = run.entity(GROUP)?;
    let poles: Vec<_> = curve_poles().collect();
    let rays: Vec<_> = poles.iter().map(|&(pole, normal)| ray(pole + normal, -normal, 1.1, true)).collect();
    let sample = run.sample("curves-f0", 0, &rays, &[], &[], &[union])?;
    let rings = topology(run, union, None, 3, 0)?;
    let mut measures = Vec::new();
    let mut failures = Vec::new();
    for (id, center, axis, half_height, _) in CURVES {
        let ring = rings.iter().find(|ring| ring.vertices.iter().all(|point| (point[0] - center.x).abs() < 2.))
            .ok_or_else(|| format!("no curve outline for source #{id}"))?;
        check(ring.vertices.len() >= 16, format!("curve #{id} vertex count: {}", ring.vertices.len()))?;
        let spine = axis * half_height;
        let mut vertex_error = 0.0_f32;
        let mut min_inset = f32::INFINITY;
        let mut max_inset = f32::NEG_INFINITY;
        let vertices = ring.vertices.iter().map(|&point| Vec2::from_array(point) - center);
        for (a, b) in vertices.clone().zip(vertices.cycle().skip(1)) {
            vertex_error = vertex_error.max((point_segment_distance(a, -spine, spine) - 0.5).abs());
            let inset = 0.5 - segment_distance(a, b, -spine, spine);
            min_inset = min_inset.min(inset);
            max_inset = max_inset.max(inset);
        }
        measures.push(json!({"source_id": id, "island": ring.island, "vertices": ring.vertices.len(), "max_vertex_error": vertex_error,
            "min_inset": min_inset, "max_inset": max_inset}));
        if vertex_error > TOL || min_inset < -1e-5 || max_inset > 0.00101 { failures.push(id); }
    }
    run.observe("curve-errors", json!({"fixed_step": 0, "curves": measures}));
    check(failures.is_empty(), format!("curve approximation outside budget for sources {failures:?}"))?;
    for (index, (pole, normal)) in poles.into_iter().enumerate() { hit(&sample, index, union, 1., pole, normal)?; }
    triggers(&sample, &[])
}

fn point_segment_distance(point: Vec2, start: Vec2, end: Vec2) -> f32 {
    let axis = end - start;
    let fraction = if axis == Vec2::ZERO { 0. } else { ((point - start).dot(axis) / axis.length_squared()).clamp(0., 1.) };
    point.distance(start + fraction * axis)
}

fn segment_distance(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> f32 {
    let (ab, cd) = (b - a, d - c);
    let cross = ab.perp_dot(cd);
    if cross != 0. {
        let t = (c - a).perp_dot(cd) / cross;
        let u = (c - a).perp_dot(ab) / cross;
        if (0. ..=1.).contains(&t) && (0. ..=1.).contains(&u) { return 0.; }
    }
    point_segment_distance(a, c, d).min(point_segment_distance(b, c, d)).min(point_segment_distance(c, a, b)).min(point_segment_distance(d, a, b))
}

pub(super) fn co_06(run: &mut Replay<'_>) -> Result<()> {
    replaced_generation(run)?;
    retained_overlap(run)?;
    fallback_and_recovery(run)
}

fn replaced_generation(run: &mut Replay<'_>) -> Result<()> {
    let old_point = Vec2::splat(0.5);
    let probes = [old_point, Vec2::new(10.5, 0.5), Vec2::new(2.5, 0.5)];
    let mut rows = overlap(old_point);
    rows.extend([group(OTHER), rect(OTHER + 1, OTHER, [20., 0.], [21., 1.])]);
    run.fixture("co06-move", ZERO, &rows)?;
    let (union, a, b, sensor, other) = (run.entity(GROUP)?, run.entity(A)?, run.entity(B)?, run.entity(SENSOR)?, run.entity(OTHER)?);
    let groups = [union, other];
    let sample = run.sample("move-f0", 0, &[], &probes, &[sensor], &groups)?;
    points(&sample, &[&[union], &[], &[union]])?;
    triggers(&sample, &[])?;
    topology(run, union, Some(5.), 1, 0)?;
    topology(run, other, Some(1.), 1, 0)?;
    run.step();
    let enter = TriggerEvent2D { kind: Enter, sensor, other: union };
    let sample = run.sample("move-enter", 1, &[], &probes, &[sensor], &groups)?;
    triggers(&sample, &[enter])?;
    let retired = save_handles(run, GROUP, union)?;
    let retained = save_handles(run, OTHER, other)?;
    let old_generation = generation(run, union)?;
    let other_generation = generation(run, other)?;

    move_to(run, a, Vec2::new(11.5, 0.5))?;
    run.step();
    let sample = run.sample("move-exit", 2, &[], &probes, &[sensor], &groups)?;
    retired(run, &sample, HandleChange::Retired)?;
    retained(run, &sample, HandleChange::Retained)?;
    check(generation(run, union)? > old_generation && generation(run, other)? == other_generation, "move did not replace exactly the changed group generation")?;
    handle_counts(run, &sample, &[(A, a, 0), (B, b, 0)])?;
    points(&sample, &[&[], &[union], &[union]])?;
    topology(run, union, Some(6.), 2, 0)?;
    triggers(&sample, &[TriggerEvent2D { kind: Exit, ..enter }])?;
    run.step();
    triggers(&run.sample("move-hold", 3, &[], &probes, &[sensor], &groups)?, &[])
}

fn retained_overlap(run: &mut Replay<'_>) -> Result<()> {
    let covered = [Vec2::new(2.5, 0.5)];
    run.fixture("co06-overlap", ZERO, &overlap(covered[0]))?;
    let (union, a, b, sensor) = (run.entity(GROUP)?, run.entity(A)?, run.entity(B)?, run.entity(SENSOR)?);
    let enter = TriggerEvent2D { kind: Enter, sensor, other: union };
    let sample = run.sample("overlap-f0", 0, &[], &covered, &[sensor], &[union])?;
    points(&sample, &[&[union]])?;
    triggers(&sample, &[])?;
    topology(run, union, Some(5.), 1, 0)?;
    run.step();
    triggers(&run.sample("overlap-enter", 1, &[], &covered, &[sensor], &[union])?, &[enter])?;

    let retired = save_handles(run, GROUP, union)?;
    check(run.world().despawn(a), "failed to remove overlapped source A")?;
    run.step();
    let sample = run.sample("overlap-remove-a", 2, &[], &covered, &[sensor], &[union])?;
    retired(run, &sample, HandleChange::Retired)?;
    handle_counts(run, &sample, &[(B, b, 0)])?;
    topology(run, union, Some(3.), 1, 0)?;
    points(&sample, &[&[union]])?;
    triggers(&sample, &[])?;

    let retired = save_handles(run, GROUP, union)?;
    run.world().entity_mut(b).remove::<CompositeMember2D>();
    run.step();
    let sample = run.sample("overlap-unbind-b", 3, &[], &covered, &[sensor], &[union])?;
    retired(run, &sample, HandleChange::Retired)?;
    handle_counts(run, &sample, &[(GROUP, union, 0), (B, b, 1)])?;
    check(run.physics().composite_group_issue(union) == Some(CompositeIssue2D::Empty) && run.physics().composite_member_status(b).is_none(),
        "unbind did not clear B membership and empty the group")?;
    points(&sample, &[&[b]])?;
    triggers(&sample, &[TriggerEvent2D { kind: Enter, sensor, other: b }, TriggerEvent2D { kind: Exit, ..enter }])?;
    run.step();
    triggers(&run.sample("overlap-hold", 4, &[], &covered, &[sensor], &[union])?, &[])
}

fn fallback_and_recovery(run: &mut Replay<'_>) -> Result<()> {
    let probes = [Vec2::new(2.5, 0.5), Vec2::new(100., 0.)];
    run.open(fallback_fixture())?;
    let (union, b, curve, sensor) = (run.entity(GROUP)?, run.entity(B)?, run.entity(CURVE)?, run.entity(SENSOR)?);
    let enter_group = TriggerEvent2D { kind: Enter, sensor, other: union };
    let enter_b = TriggerEvent2D { kind: Enter, sensor, other: b };
    let fallback = [enter_b, TriggerEvent2D { kind: Exit, ..enter_group }];
    let recover = [enter_group, TriggerEvent2D { kind: Exit, ..enter_b }];
    let sample = run.sample("fallback-f0", 0, &[], &probes, &[sensor], &[union])?;
    topology(run, union, Some(3.), 1, 0)?;
    points(&sample, &[&[union], &[]])?;
    triggers(&sample, &[])?;
    run.step();
    triggers(&run.sample("fallback-enter", 1, &[], &probes, &[sensor], &[union])?, &[enter_group])?;

    let retired = save_handles(run, GROUP, union)?;
    run.world().get_mut::<CompositeCollider2D>(union).ok_or("missing group component")?.enabled = false;
    run.step();
    let sample = run.sample("fallback-disabled", 2, &[], &probes, &[sensor], &[union])?;
    retired(run, &sample, HandleChange::Retired)?;
    handle_counts(run, &sample, &[(GROUP, union, 0), (B, b, 1)])?;
    check(run.physics().composite_group_issue(union) == Some(CompositeIssue2D::DisabledGroup), "disabled group missing its diagnostic")?;
    points(&sample, &[&[b], &[]])?;
    triggers(&sample, &fallback)?;

    let retired = save_handles(run, B, b)?;
    run.world().get_mut::<CompositeCollider2D>(union).ok_or("missing group component")?.enabled = true;
    run.step();
    let sample = run.sample("fallback-reenabled", 3, &[], &probes, &[sensor], &[union])?;
    retired(run, &sample, HandleChange::Retired)?;
    handle_counts(run, &sample, &[(B, b, 0)])?;
    check(run.physics().composite_member_status(b) == Some(CompositeMemberStatus2D::Consumed { group: union }), "re-enabled group did not consume B")?;
    points(&sample, &[&[union], &[]])?;
    triggers(&sample, &recover)?;

    let retired = save_handles(run, GROUP, union)?;
    run.world().get_mut::<Collider2D>(curve).ok_or("missing oversized collider")?.enabled = true;
    run.step();
    let sample = run.sample("fallback-curve-limit", 4, &[], &probes, &[sensor], &[union])?;
    retired(run, &sample, HandleChange::Retired)?;
    handle_counts(run, &sample, &[(GROUP, union, 0), (B, b, 1), (CURVE, curve, 1)])?;
    let issue = run.physics().composite_group_issue(union).ok_or("missing curve build error")?;
    check(matches!(issue, CompositeIssue2D::BuildFailed(CompositeBuildError2D::CurveLimit { .. })), format!("expected curve limit, got {issue:?}"))?;
    check(run.physics().composite_member_status(b) == Some(CompositeMemberStatus2D::Fallback { group: Some(union), issue }), "build failure did not fall back to B")?;
    points(&sample, &[&[b], &[curve]])?;
    triggers(&sample, &fallback)?;
    let retained = save_handles(run, B, b)?;
    let retired_curve = save_handles(run, CURVE, curve)?;

    run.step();
    let sample = run.sample("fallback-failed-hold", 5, &[], &probes, &[sensor], &[union])?;
    retained(run, &sample, HandleChange::Retained)?;
    check(run.physics().composite_group_issue(union) == Some(issue), "failed build diagnostic changed during hold")?;
    triggers(&sample, &[])?;

    check(run.world().despawn(curve), "failed to remove oversized source")?;
    run.step();
    let sample = run.sample("fallback-rebuilt", 6, &[], &probes, &[sensor], &[union])?;
    retained(run, &sample, HandleChange::Retired)?;
    retired_curve(run, &sample, HandleChange::Retired)?;
    topology(run, union, Some(3.), 1, 0)?;
    handle_counts(run, &sample, &[(B, b, 0)])?;
    points(&sample, &[&[union], &[]])?;
    triggers(&sample, &recover)?;

    let retired = save_handles(run, GROUP, union)?;
    check(run.world().despawn(union), "failed to delete group")?;
    run.step();
    let sample = run.sample("fallback-deleted", 7, &[], &probes, &[sensor], &[union])?;
    retired(run, &sample, HandleChange::Retired)?;
    handle_counts(run, &sample, &[(GROUP, union, 0), (B, b, 1)])?;
    check(run.physics().composite_member_status(b) == Some(CompositeMemberStatus2D::Fallback { group: None, issue: CompositeIssue2D::MissingGroup(GROUP) })
        && run.world().get::<CompositeMember2D>(b).is_some_and(|member| member.group == RuntimeBodyBinding::Missing(GROUP)), "deleted group did not retain a missing stable binding")?;
    points(&sample, &[&[b], &[]])?;
    triggers(&sample, &fallback)?;
    run.step();
    triggers(&run.sample("fallback-delete-hold", 8, &[], &probes, &[sensor], &[union])?, &[])
}

pub(crate) fn fallback_fixture() -> Fixture {
    Fixture::new("co06-fallback", vec![group(GROUP), rect(B, GROUP, [2., 0.], [5., 1.]), shape(CURVE, GROUP, Vec2::new(100., 0.), "Ball(radius:20.0)", false), sensor(Vec2::new(2.5, 0.5))])
}

fn group(id: u64) -> String { group_row(id, 3, u32::MAX) }

fn shape(id: u64, group: u64, center: Vec2, kind: &str, enabled: bool) -> String {
    entity(id, center.to_array(), [1.; 2], &format!("layer:7,collider_2d:Some((shape:{kind},enabled:{enabled})),composite_member_2d:Some((group:Entity({group}))),"))
}

fn rect(id: u64, group: u64, min: [f32; 2], max: [f32; 2]) -> String {
    let (min, max) = (Vec2::from_array(min), Vec2::from_array(max));
    let [hx, hy] = ((max - min) * 0.5).to_array();
    shape(id, group, (min + max) * 0.5, &format!("Cuboid(half_extents:({hx:?},{hy:?}))"), true)
}

fn sensor(center: Vec2) -> String { sensor_row(SENSOR, center.to_array(), 4, u32::MAX) }

fn overlap(center: Vec2) -> Vec<String> {
    vec![group(GROUP), rect(A, GROUP, [0., 0.], [3., 1.]), rect(B, GROUP, [2., 0.], [5., 1.]), sensor(center)]
}

fn points(sample: &PhysicsStepSample2D, expected: &[&[Entity]]) -> Result<()> {
    check(sample.points.iter().map(Vec::as_slice).eq(expected.iter().copied()),
        format!("F{} point owners: expected {expected:?}, got {:?}", sample.fixed_step, sample.points))
}

fn triggers(sample: &PhysicsStepSample2D, expected: &[TriggerEvent2D]) -> Result<()> {
    check(sample.events.collisions.is_empty() && sample.events.triggers == expected,
        format!("F{} events: expected triggers {expected:?} and zero collisions; got {:?}", sample.fixed_step, sample.events))
}

fn generation(run: &mut Replay<'_>, union: Entity) -> Result<u64> {
    run.physics().composite_snapshot(union).map(|snapshot| snapshot.generation).ok_or_else(|| "expected a published composite generation".into())
}

fn topology(run: &mut Replay<'_>, union: Entity, area: Option<f64>, islands: usize, holes: usize) -> Result<Vec<CompositeRing2D>> {
    let snapshot = run.physics().composite_snapshot(union).ok_or("missing composite snapshot")?;
    let outer_count = snapshot.rings.iter().filter(|ring| !ring.is_hole).count();
    let island_ids: BTreeSet<_> = snapshot.rings.iter().filter(|ring| !ring.is_hole).map(|ring| ring.island).collect();
    check(area.is_none_or(|area| (snapshot.area - area).abs() <= f64::from(TOL)) && outer_count == islands && island_ids.len() == islands
        && snapshot.rings.len() - outer_count == holes && snapshot.rings.iter().all(|ring| island_ids.contains(&ring.island)),
        format!("expected area {area:?}, {islands} islands and {holes} holes; got area {}, {outer_count} outlines, {} holes", snapshot.area, snapshot.rings.len() - outer_count))?;
    Ok(snapshot.rings.clone())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HandleChange { Retired, Retained }

fn save_handles(run: &mut Replay<'_>, id: u64, owner: Entity) -> Result<impl Fn(&mut Replay<'_>, &PhysicsStepSample2D, HandleChange) -> Result<()> + use<>> {
    let world = run.physics();
    let old: Vec<_> = world.collider_handles(owner).collect();
    check(!old.is_empty() && old.iter().all(|&handle| world.collider_handle_is_live(handle) && world.collider_entity(handle) == Some(owner)),
        format!("#{id} missing its initial live collider handles"))?;
    Ok(move |run: &mut Replay<'_>, sample: &PhysicsStepSample2D, expected: HandleChange| {
        let world = run.physics();
        let current: Vec<_> = world.collider_handles(owner).collect();
        let live = old.iter().filter(|&&handle| world.collider_handle_is_live(handle)).count();
        let reverse = old.iter().filter(|&&handle| world.collider_entity(handle).is_some()).count();
        let owned = old.iter().filter(|&&handle| world.collider_entity(handle) == Some(owner)).count();
        let preserved = current.len() == old.len() && old.iter().all(|handle| current.contains(handle));
        run.observe(&format!("handle-transition-f{}-{id}", sample.fixed_step), json!({"fixed_step": sample.fixed_step, "owner_id": id,
            "expected": format!("{expected:?}"), "previous_count": old.len(), "current_count": current.len(),
            "previous_live_in_rapier": live, "previous_reverse_resolves": reverse, "previous_same_owner": owned, "same_handles": preserved}));
        let valid = match expected { HandleChange::Retired => live == 0 && reverse == 0 && old.iter().all(|handle| !current.contains(handle)),
            HandleChange::Retained => preserved && live == old.len() && owned == old.len() };
        check(valid, format!("#{id} expected {expected:?} handles, {} live in Rapier, {reverse} reverse mappings, unchanged={preserved}", live))
    })
}

fn handle_counts(run: &mut Replay<'_>, sample: &PhysicsStepSample2D, expected: &[(u64, Entity, usize)]) -> Result<()> {
    let mut rows = Vec::new();
    let world = run.physics();
    for &(id, owner, count) in expected {
        let handles: Vec<_> = world.collider_handles(owner).collect();
        let valid = handles.len() == count && handles.iter().all(|&handle| world.collider_handle_is_live(handle) && world.collider_entity(handle) == Some(owner));
        rows.push((valid, json!({"owner_id": id, "actual": handles.len(), "expected": count, "valid": valid})));
    }
    run.observe(&format!("handle-counts-f{}", sample.fixed_step), json!({"fixed_step": sample.fixed_step, "owners": rows.iter().map(|(_, row)| row).collect::<Vec<_>>() }));
    check(rows.iter().all(|(valid, _)| *valid), "unexpected handle count or ownership")
}

fn check(condition: bool, message: impl Into<String>) -> Result<()> {
    if condition { Ok(()) } else { Err(message.into()) }
}
