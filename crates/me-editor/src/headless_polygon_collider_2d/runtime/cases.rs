use super::*;
use me_base::Quat;
use me_ecs::LocalTransform;
use me_physics::{PhysicsEventKind, PhysicsWorld2D, TriggerEvent2D};

const ZERO: [f32; 2] = [0., 0.];
const IDENTITY: [f32; 4] = [0., 0., 0., 1.];

fn u_queries(run: &mut Replay<'_>, label: &str, reflected: bool, mass: Option<f32>) -> Result {
    let owner = run.entity(1)?;
    let point = |x, y| Vec2::new(if reflected { 10. - x } else { x }, y);
    let right = if reflected { Vec2::NEG_X } else { Vec2::X };
    let rays = [ray(point(2., 5.), Vec2::NEG_Y, 3.9, true), ray(point(2., 5.), Vec2::NEG_Y, 6., true),
        ray(point(0.5, 5.), Vec2::NEG_Y, 6., true), ray(point(0.5, 2.), right, 6., true),
        ray(point(0.5, 2.), right, 6., false)];
    let points = [point(2., 2.), point(0.5, 2.), point(1., 2.)];
    let bodies: Vec<_> = mass.iter().map(|_| owner).collect();
    for step in 0..=1 {
        let sample = run.sample(label, step, &rays, &points, &bodies)?;
        ensure(sample.rays[0].is_empty() && sample.points == [vec![], vec![owner], vec![owner]], || format!("{label} F{step}: unexpected notch or boundary hit"))?;
        for (i, (toi, point, normal)) in [(4., point(2., 1.), Vec2::Y), (1., point(0.5, 4.), Vec2::Y),
            (0., point(0.5, 2.), -right), (0.5, point(1., 2.), right)].into_iter().enumerate() {
            hit(&sample, i + 1, owner, toi, point, normal)?;
        }
        if let Some(mass) = mass {
            ensure(sample.bodies[0].is_some_and(|body| close(body.mass, mass)), || format!("{label} F{step}: expected mass {mass}, got {:?}", sample.bodies))?;
        }
        if step == 0 { run.step(); }
    }
    Ok(())
}

pub(super) fn queries(run: &mut Replay<'_>) -> Result {
    let collider = polygon(&U, "density:1.0");
    run.fixture("pc01-static", ZERO, &[simple_entity(1, &collider)])?;
    u_queries(run, "static", false, None)?;
    run.fixture("pc01-dynamic", ZERO, &[simple_entity(1, &format!("{collider}rigid_body_2d:Some((kind:Dynamic)),"))])?;
    u_queries(run, "dynamic", false, Some(10.))
}

pub(super) fn mirrors(run: &mut Replay<'_>) -> Result {
    for (name, reverse, parent) in [("entity-ccw", false, false), ("entity-cw", true, false), ("parent-ccw", false, true), ("parent-cw", true, true)] {
        let mut vertices = U;
        if reverse { vertices.reverse(); }
        let collider = polygon(&vertices, "");
        let rows = if parent {
            vec![entity(2, [10., 0.], IDENTITY, [-1., 1.], ""), simple_entity(1, &format!("parent_id:Some(2),{collider}"))]
        } else { vec![entity(1, [10., 0.], IDENTITY, [-1., 1.], &collider)] };
        run.fixture(&format!("pc02-{name}"), ZERO, &rows)?;
        u_queries(run, name, true, None)?;
        let owner = run.entity(1)?;
        let authored = run.world().get::<Collider2D>(owner).ok_or("missing mirrored author collider")?.clone();
        let captured = me_scene::capture_scene_document(run.world(), name);
        let path = run.root.join("assets").join(format!("pc02-{name}-roundtrip.mscene.ron"));
        me_scene::save_scene_ron(&path, &captured).map_err(message)?;
        let roundtrip = me_scene::load_scene_ron(&path).map_err(message)?;
        let saved = roundtrip.entities.iter().find(|row| row.stable_id == 1).and_then(|row| row.collider_2d.as_ref());
        run.steps.push(json!({"id": name, "author": authored, "saved": saved, "roundtrip": path, "parent_reflection": parent, "reversed": reverse}));
        ensure(authored.shape == (ColliderShape2D::Polygon { vertices: vertices.to_vec() }) && saved == Some(&authored),
            || format!("{name}: author winding changed"))?;
    }
    run.fixture("pc02-offset", ZERO, &[entity(1, [10., 0.], IDENTITY, [-2., 1.5], &polygon(&U, "offset:(1.0,0.5)"))])?;
    let owner = run.entity(1)?;
    let sample = run.sample("offset-scale", 0, &[ray(Vec2::new(5., 8.), Vec2::NEG_Y, 8., true)], &[], &[])?;
    hit(&sample, 0, owner, 5.75, Vec2::new(5., 2.25), Vec2::Y)
}

pub(super) fn validation(run: &mut Replay<'_>) -> Result {
    let crossing = [[0., 0.], [2., 2.], [0., 2.], [2., 0.]];
    run.fixture("pc03-handwritten-invalid", ZERO, &[simple_entity(1, &polygon(&crossing, ""))])?;
    let owner = run.entity(1)?;
    let loaded = run.world().get::<Collider2D>(owner).ok_or("handwritten polygon missing")?;
    ensure(loaded.shape == (ColliderShape2D::Polygon { vertices: crossing.to_vec() }), || "load discarded the invalid authored coordinates".into())?;
    let invalid = [
        ("crossing", crossing.to_vec(), "intersecting_edges"),
        ("two-vertices", vec![[0., 0.], [1., 0.]], "vertex_count"),
        ("65-vertices", vec![[0.; 2]; 65], "vertex_count"),
        ("nan", vec![[0., 0.], [1., 0.], [0., f32::NAN]], "non_finite_vertex"),
        ("closed-duplicate", vec![[0., 0.], [1., 0.], [0., 1.], [0., 0.]], "short_edge"),
        ("self-touch", vec![[0., 0.], [4., 0.], [4., 4.], [2., 0.], [0., 4.]], "intersecting_edges"),
        ("backtrack", vec![[0., 0.], [2., 0.], [1., 0.], [1., 2.], [0., 2.]], "intersecting_edges"),
        ("tiny-area", vec![[0., 0.], [1., 0.], [0.5, 1e-9]], "area_too_small"),
    ];
    let rays = [ray(Vec2::new(0.25, 3.), Vec2::NEG_Y, 4., true)];
    let points = [Vec2::splat(0.25)];
    for (index, (label, vertices, code)) in invalid.into_iter().enumerate() {
        if index != 0 { run.outline(owner, &vertices)?; }
        for phase in ["sync", "resync"] {
            run.sync();
            let sample = run.sample(&format!("{label}-{phase}"), 0, &rays, &points, &[])?;
            ensure(sample.rays[0].is_empty() && sample.points[0].is_empty(), || format!("{label}: invalid geometry is queryable"))?;
            let [(entity, diagnosis)] = sample.polygon_diagnostics.as_slice() else { return Err(format!("{label}: missing unique polygon diagnostic")); };
            let PolygonColliderIssue2D::InvalidShape(error) = diagnosis.issue else { return Err(format!("{label}: unexpected {diagnosis:?}")); };
            ensure(*entity == owner && diagnosis.occurrences == index as u64 + 1 && error.code() == code &&
                (index != 0 || error == (PolygonError::IntersectingEdges { edges: [0, 2] })),
                || format!("{label}: unexpected or repeated diagnostic {diagnosis:?}"))?;
        }
    }
    let circle = (0..64).map(|i| Vec2::from_angle(i as f32 * std::f32::consts::TAU / 64.).to_array()).collect();
    for (label, vertices) in [("triangle", vec![[0., 0.], [1., 0.], [0., 1.]]), ("64-vertices", circle),
        ("rectangle", vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]]),
        ("rectangle-reversed", vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]]),
        ("collinear-midpoint", vec![[0., 0.], [0.5, 0.], [1., 0.], [1., 1.], [0., 1.]])] {
        run.outline(owner, &vertices)?;
        let sample = run.sample(label, 0, &rays, &points, &[])?;
        ensure(matches!(sample.rays[0].as_slice(), [hit] if hit.entity == owner) && sample.points[0] == [owner] && sample.polygon_diagnostics.is_empty(),
            || format!("{label}: legal polygon was not queryable immediately after sync"))?;
    }
    Ok(())
}

pub(super) fn seam(run: &mut Replay<'_>) -> Result {
    let vertices = [[0., 0.], [2., 0.], [4., 0.], [4., 2.], [3., 2.], [3., 1.], [1., 1.], [1., 2.], [0., 2.]];
    run.fixture("pc04-seam", [0., -9.81], &[
        entity(1, [4., 2.], Quat::from_rotation_z(std::f32::consts::PI).to_array(), [1., 1.], &polygon(&vertices, "")),
        entity(2, [0.25, 2.15], IDENTITY, [1., 1.], "collider_2d:Some((shape:Ball(radius:0.15),friction:0.0,restitution:0.0)),rigid_body_2d:Some((lock_rotation:true,linear_velocity:(1.0,0.0))),"),
    ])?;
    let (support, actor) = (run.entity(1)?, run.entity(2)?);
    let seam = Vec2::new(2., 2.);
    let edges = run.world().resource::<PhysicsWorld2D>().polygon_internal_edges(support);
    let shared = edges.iter().filter(|edge| edge.iter().any(|&endpoint| Vec2::from_array(endpoint).distance(seam) <= EPS)).count();
    let zero = run.sample("seam", 0, &[ray(Vec2::new(2., 1.5), Vec2::Y, 2., false)], &[], &[actor])?;
    run.steps.last_mut().unwrap()["internal_edges"] = json!(edges);
    run.steps.last_mut().unwrap()["edges_at_seam"] = json!(shared);
    let origin_x = zero.bodies[0].ok_or("missing initial circle body")?.position.x;
    ensure(shared >= 2 && origin_x < seam.x, || "no registered internal shared edge or initial circle before seam".into())?;
    hit(&zero, 0, support, 0.5, seam, Vec2::Y)?;
    let mut final_x = origin_x;
    for step in 1..=210 {
        run.step();
        let sample = run.sample("seam", step, &[], &[], &[actor])?;
        let body = sample.bodies[0].ok_or("missing seam runner")?;
        final_x = body.position.x;
        ensure((2.12..=2.18).contains(&body.position.y) && (0.95..=1.05).contains(&body.linear_velocity.x),
            || format!("F{step}: unstable seam position or velocity {body:?}"))?;
        ensure(!sample.contacts.is_empty() && sample.contacts.iter().all(|c| (c.entity_a, c.entity_b) == (support, actor) && c.normal_a_to_b.y >= 0.99),
            || format!("F{step}: missing support with upward normal: {:?}", sample.contacts))?;
        let events = &sample.events;
        ensure(events.triggers.is_empty() && if step == 1 {
            matches!(events.collisions.as_slice(), [event] if (event.entity_a, event.entity_b, event.kind) == (support, actor, PhysicsEventKind::Enter))
        } else { events.collisions.is_empty() }, || format!("F{step}: unexpected seam events {events:?}"))?;
    }
    ensure((3.65..=3.85).contains(&final_x) && final_x > seam.x, || format!("unexpected final x across seam: {final_x}"))
}

pub(super) fn triggers(run: &mut Replay<'_>) -> Result {
    for (label, sensor_mask, mover_mask, disable) in [("allowed", 16, 8, false), ("sensor-denies", 0, 8, false),
        ("mover-denies", 16, 0, false), ("disable-at-f11", 16, 8, true)] {
        let sensor_fields = polygon(&U, &format!("is_sensor:true,collision_mask:{sensor_mask}"));
        run.fixture(&format!("pc05-{label}"), ZERO, &[simple_entity(1, &format!("layer:3,{sensor_fields}")),
            entity(2, [-1., 0.5], IDENTITY, [1., 1.], &format!("layer:4,collider_2d:Some((shape:Ball(radius:0.2),collision_mask:{mover_mask})),rigid_body_2d:Some((kind:KinematicPosition)),"))])?;
        let (sensor, mover) = (run.entity(1)?, run.entity(2)?);
        let ray = ray(Vec2::new(2., 5.), Vec2::NEG_Y, 6., true);
        let allowed = PhysicsRayProbe2D { filter: QueryFilter2D { layer_mask: 1 << 3, include_sensors: true, ..ray.filter }, ..ray };
        let denied = PhysicsRayProbe2D { filter: QueryFilter2D { layer_mask: 1 << 4, ..allowed.filter }, ..allowed };
        let sample = run.sample(label, 0, &[ray, allowed, denied], &[], &[])?;
        ensure(sample.rays[0].is_empty() && sample.rays[2].is_empty() && sample.rays[1].first().is_some_and(|hit| hit.is_sensor),
            || format!("{label}: sensor query filter mismatch"))?;
        hit(&sample, 1, sensor, 4., Vec2::new(2., 1.), Vec2::Y)?;
        let positions = [-1.].into_iter().chain((0..=35).map(|i| 0.25 + i as f32 * 0.1)).chain([5.]);
        for (index, x) in positions.enumerate() {
            let step = index as u64 + 1;
            run.world().get_mut::<LocalTransform>(mover).ok_or("missing sensor mover transform")?.translation[0] = x;
            if disable && step == 11 { run.world().get_mut::<Collider2D>(sensor).ok_or("missing sensor collider")?.enabled = false; }
            run.step();
            let sample = run.sample(label, step, &[], &[], &[mover])?;
            let expected = if sensor_mask == 0 || mover_mask == 0 { None } else if step == 2 { Some(PhysicsEventKind::Enter) }
                else if step == if disable { 11 } else { 38 } { Some(PhysicsEventKind::Exit) } else { None };
            let triggers = expected.map(|kind| TriggerEvent2D { kind, sensor, other: mover });
            ensure(sample.bodies[0].is_some_and(|body| close(body.position.x, x) && close(body.position.y, 0.5)) &&
                sample.events.collisions.is_empty() && sample.events.triggers == triggers.as_slice(),
                || format!("{label} F{step}: unexpected body or events {:?}", sample.events))?;
        }
    }
    Ok(())
}
