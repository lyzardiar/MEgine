use super::*;
use me_ecs::{LocalTransform, SceneActive};
use me_physics::{BodyKind, ColliderShape2D, PhysicsEventKind, PhysicsWorld2D, RigidBody2D, TriggerEvent2D, edge2d::{EdgeError, validate_edge}, world2d::EdgeColliderIssue2D};

fn support(vertices: &[[f32; 2]]) -> String { at(1, ZERO, &edge(vertices, "friction:0.,restitution:0.")) }
fn dynamic(position: [f32; 2], radius: f32) -> String {
    at(2, position, &format!("collider_2d:Some((shape:Ball(radius:{radius:?}),friction:0.,restitution:0.)),rigid_body_2d:Some((lock_rotation:true,can_sleep:false)),"))
}

fn normals(sample: &PhysicsStepSample2D, edge: Entity, probe: Entity) -> impl Iterator<Item = Vec2> + '_ {
    sample.contacts.iter().filter_map(move |contact| {
        match (contact.entity_a, contact.entity_b) {
            (a, b) if (a, b) == (edge, probe) => Some(contact.normal_a_to_b),
            (a, b) if (a, b) == (probe, edge) => Some(-contact.normal_a_to_b),
            _ => None,
        }
    })
}

fn collision_events(sample: &PhysicsStepSample2D, edge: Entity, probe: Entity, events: &mut Vec<(u64, PhysicsEventKind)>) -> Result {
    ensure(sample.events.triggers.is_empty(), || format!("F{} unexpected trigger events: {:?}", sample.fixed_step, sample.events.triggers))?;
    for event in &sample.events.collisions {
        ensure((event.entity_a, event.entity_b) == (edge, probe) || (event.entity_b, event.entity_a) == (edge, probe),
            || format!("F{} unrelated collision event {event:?}", sample.fixed_step))?;
        events.push((sample.fixed_step, event.kind));
    }
    Ok(())
}

pub(super) fn sides(run: &mut Replay<'_>) -> Result {
    for (label, [x, y], up, supported) in [
        ("above", [1., 1.], 1., true), ("below", [1., -1.], -1., true),
        ("before-free-end", [-0.3, 1.], 1., false), ("after-free-end", [4.3, 1.], 1., false),
    ] {
        run.fixture(&format!("ec01-{label}"), [0., -9.81 * up], &[support(&H), dynamic([x, y], 0.2)])?;
        let (edge, probe) = (run.entity(1)?, run.entity(2)?);
        let mut events = Vec::new();
        for step in 0..=120 {
            if step != 0 { run.step(); }
            let sample = run.sample(label, step, &[], &[], &[probe])?;
            collision_events(&sample, edge, probe, &mut events)?;
            let body = sample.bodies[0].ok_or("missing EC-01 circle")?;
            if supported {
                let mut contacts = normals(&sample, edge, probe).peekable();
                ensure((step < 90 || contacts.peek().is_some() && (0.18..=0.22).contains(&(body.position.y * up))) && contacts.all(|normal| normal.y * up >= 0.99),
                    || format!("{label} F{step}: invalid support height or normal {body:?} {:?}", sample.contacts))?;
            } else if step == 120 {
                ensure(body.position.y < -5., || format!("{label}: circle did not fall past endpoint {body:?}"))?;
            }
        }
        ensure(if supported { matches!(events.as_slice(), [(_, PhysicsEventKind::Enter)]) } else { events.is_empty() },
            || format!("{label}: unexpected collision steps {events:?}"))?;
    }
    Ok(())
}

pub(super) fn seam(run: &mut Replay<'_>) -> Result {
    let mut reference: Vec<Vec2> = Vec::new();
    let straight = [[0., 0.], [4., 0.]];
    for (label, vertices) in [("single", straight.as_slice()), ("chain", H.as_slice())] {
        run.fixture(&format!("ec02-{label}"), [0., -9.81], &[support(vertices), dynamic([0.25, 0.5], 0.15)])?;
        let (edge, probe) = (run.entity(1)?, run.entity(2)?);
        let mut events = Vec::new();
        let mut last = 0.;
        for step in 0..=270 {
            if step == 61 {
                ensure(run.world().resource_mut::<PhysicsWorld2D>().set_probe_body_motion(probe, Vec2::X, 0., false), || "set circle velocity".into())?;
            }
            if step != 0 { run.step(); }
            let sample = run.sample(label, step, &[], &[], &[probe])?;
            collision_events(&sample, edge, probe, &mut events)?;
            let body = sample.bodies[0].ok_or("missing EC-02 circle")?;
            let mut contacts = normals(&sample, edge, probe).peekable();
            if step > 60 {
                ensure((0.12..=0.18).contains(&body.position.y) && (0.95..=1.05).contains(&body.linear_velocity.x) && contacts.peek().is_some(),
                    || format!("{label} F{step}: seam support or velocity changed {body:?}"))?;
                if label == "single" { reference.push(body.position); }
                else {
                    let offset = (body.position - reference[step as usize - 61]).abs();
                    ensure(offset.max_element() <= 0.01, || format!("F{step}: chain differs from single segment by {offset:?}"))?;
                }
            }
            ensure(contacts.all(|normal| normal.y >= 0.99), || format!("{label} F{step}: invalid seam normals {:?}", sample.contacts))?;
            last = body.position.x;
        }
        ensure((3.65..=3.85).contains(&last) && matches!(events.as_slice(), [(_, PhysicsEventKind::Enter)]),
            || format!("{label}: final x={last}, events={events:?}"))?;
    }

    run.fixture("ec02-valley", [0., -9.81], &[support(&[[0., 1.], [2., 0.], [4., 1.]]), dynamic([2., 0.8], 0.2)])?;
    let (edge, probe) = (run.entity(1)?, run.entity(2)?);
    let mut events = Vec::new();
    for step in 0..=120 {
        if step != 0 { run.step(); }
        let sample = run.sample("valley", step, &[], &[], &[probe])?;
        collision_events(&sample, edge, probe, &mut events)?;
        if step > 90 {
            let p = sample.bodies[0].ok_or("missing EC-02 valley circle")?.position;
            let n: Vec<_> = normals(&sample, edge, probe).collect();
            ensure((1.97..=2.03).contains(&p.x) && (0.20..=0.25).contains(&p.y) && n.iter().any(|n| n.y > 0.8),
                || format!("valley F{step}: invalid position or absent support {p:?}, {n:?}"))?;
        }
    }
    ensure(matches!(events.as_slice(), [(_, PhysicsEventKind::Enter)]), || format!("valley collision events {events:?}"))
}

pub(super) fn queries(run: &mut Replay<'_>) -> Result {
    let [down, up, right] = [Vec2::NEG_Y, Vec2::Y, Vec2::X];
    run.fixture("ec03-open-u", ZERO, &[support(&U)])?;
    let owner = run.entity(1)?;
    let rays = [
        ray(Vec2::new(2., 3.), down, 2.9), ray(Vec2::new(2., 3.), down, 3.),
        ray(Vec2::new(2., -1.), up, 1.), ray(Vec2::new(-1., 2.), right, 6.), ray(Vec2::new(-1., 0.), right, 6.),
    ];
    let points = [[2., 1.], [2., 2.], [4.00002, 1.], [0., 2.], [4., 2.], [2., 0.], [4.000005, 1.]].map(Vec2::from_array);
    for step in 0..=1 {
        if step != 0 { run.step(); }
        let sample = run.sample("open-u", step, &rays, &points, &[])?;
        ensure(sample.rays[0].is_empty(), || format!("F{step}: query crossed a closing edge"))?;
        hit(&sample, 1, owner, 3., Vec2::new(2., 0.), up)?;
        hit(&sample, 2, owner, 1., Vec2::new(2., 0.), down)?;
        hit(&sample, 3, owner, 1., Vec2::new(0., 2.), Vec2::NEG_X)?;
        hit(&sample, 4, owner, 1., Vec2::ZERO, Vec2::NEG_X)?;
        ensure(sample.points.iter().enumerate().all(|(i, hits)| if i < 3 { hits.is_empty() } else { hits == &[owner] }),
            || format!("F{step}: point tolerance mismatch {:?}", sample.points))?;
    }
    run.fixture("ec03-on-edge", ZERO, &[support(&H)])?;
    let owner = run.entity(1)?;
    let start = ray(Vec2::X, right, 4.);
    let rays = [start, PhysicsRayProbe2D { solid: false, ..start }];
    for step in 0..=1 {
        if step != 0 { run.step(); }
        let sample = run.sample("on-edge", step, &rays, &[], &[])?;
        hit(&sample, 0, owner, 0., Vec2::X, up)?;
        hit(&sample, 1, owner, 0., Vec2::X, up)?;
    }
    run.fixture("ec03-vertex-tie", ZERO, &[support(&[[0., 2.], [2., 0.], [4., 2.]])])?;
    let owner = run.entity(1)?;
    for step in 0..=1 {
        if step != 0 { run.step(); }
        let sample = run.sample("vertex-tie", step, &[ray(Vec2::new(2., 3.), down, 3.)], &[], &[])?;
        hit(&sample, 0, owner, 3., Vec2::new(2., 0.), Vec2::ONE.normalize())?;
    }
    Ok(())
}

pub(super) fn mounts(run: &mut Replay<'_>) -> Result {
    for (label, kind, inherited) in [("kinematic-local", "KinematicPosition", false), ("kinematic-parent", "KinematicPosition", true),
        ("fixed-local", "Fixed", false), ("fixed-parent", "Fixed", true)] {
        let collider = edge(&U, "offset:(1.,0.5)");
        let fields = format!("{collider}rigid_body_2d:Some((kind:{kind})),");
        let mut entities = vec![];
        if inherited {
            entities.push(at(1, ZERO, &format!("parent_id:Some(10),{fields}")));
            entities.push(entity(10, [10., 0.], [-2., 1.5], ""));
        } else { entities.push(entity(1, [10., 0.], [-2., 1.5], &fields)); }
        run.fixture(&format!("ec04-{label}"), ZERO, &entities)?;
        let owner = run.entity(1)?;
        let scaled = if inherited { run.entity(10)? } else { owner };
        let rays = [ray(Vec2::new(4., 6.), Vec2::NEG_Y, 6.)];
        let points = [Vec2::new(8., 3.75), Vec2::new(4., 3.75)];
        let sample = run.sample(label, 0, &rays, &points, &[])?;
        hit(&sample, 0, owner, 5.25, Vec2::new(4., 0.75), Vec2::Y)?;
        ensure(sample.points == [vec![owner], vec![]], || format!("{label}: offset and mirror point queries {:?}", sample.points))?;
        let old_kind = run.world().get::<RigidBody2D>(owner).ok_or("missing Edge mount")?.kind;
        run.world().get_mut::<RigidBody2D>(owner).ok_or("missing Edge mount")?.kind = BodyKind::Dynamic;
        run.sync();
        let sample = run.sample("dynamic-rejected", 0, &rays, &points, &[])?;
        ensure(sample.rays[0].is_empty() && sample.points[0].is_empty(), || format!("{label}: dynamic Edge is queryable"))?;
        run.world().get_mut::<RigidBody2D>(owner).ok_or("missing Edge mount")?.kind = old_kind;
        run.world().get_mut::<LocalTransform>(scaled).ok_or("missing Edge transform")?.scale[0] = 0.;
        run.sync();
        let sample = run.sample("collapsed-rejected", 0, &rays, &points, &[])?;
        ensure(sample.rays[0].is_empty() && sample.points[0].is_empty(), || format!("{label}: collapsed Edge is queryable"))?;
        run.world().get_mut::<LocalTransform>(scaled).ok_or("missing Edge transform")?.scale[0] = -2.;
        run.sync();
        let sample = run.sample("mount-restored", 0, &rays, &points, &[])?;
        hit(&sample, 0, owner, 5.25, Vec2::new(4., 0.75), Vec2::Y)?;
    }
    Ok(())
}

pub(super) fn events(run: &mut Replay<'_>) -> Result {
    use PhysicsEventKind::{Enter, Exit};
    let straight = [[0., 0.], [4., 0.]];
    for (label, edge_mask, circle_mask) in [("allowed", 16, 8), ("edge-mask-denied", 0, 8), ("circle-mask-denied", 16, 0),
        ("edge-disabled", 16, 8), ("edge-invalid", 16, 8), ("endpoint-tangent", 16, 8), ("chain-refreshed", 16, 8)] {
        let endpoint = label == "endpoint-tangent";
        let radius = if endpoint { 0.25 } else { 0.20 };
        let sensor = format!("layer:3,{}", edge(if endpoint { &straight } else { &H }, &format!("is_sensor:true,collision_mask:{edge_mask}")));
        let circle = format!("layer:4,collider_2d:Some((shape:Ball(radius:{radius:?}),collision_mask:{circle_mask})),rigid_body_2d:Some((kind:KinematicPosition)),");
        run.fixture(&format!("ec05-{label}"), ZERO, &[at(1, ZERO, &sensor), at(2, [-1., 0.], &circle)])?;
        let (sensor, other) = (run.entity(1)?, run.entity(2)?);
        let probe = ray(Vec2::ONE, Vec2::NEG_Y, 3.);
        let allowed = PhysicsRayProbe2D { filter: QueryFilter2D { include_sensors: true, layer_mask: 1 << 3, ..probe.filter }, ..probe };
        let wrong_layer = PhysicsRayProbe2D { filter: QueryFilter2D { layer_mask: 1 << 4, include_solids: false, ..allowed.filter }, ..allowed };
        let excluded = PhysicsRayProbe2D { filter: QueryFilter2D { exclude_entity: Some(sensor), ..allowed.filter }, ..allowed };
        let initial = run.sample(label, 0, &[probe, allowed, wrong_layer, excluded], &[], &[other])?;
        hit(&initial, 1, sensor, 1., Vec2::X, Vec2::Y)?;
        ensure([0, 2, 3].into_iter().all(|index| initial.rays[index].is_empty()) && initial.rays[1][0].is_sensor,
            || format!("{label}: sensor filter mismatch"))?;
        let positions: Vec<f32> = if endpoint { vec![-0.3, -0.25, -0.3] } else {
            [-1.].into_iter().chain((1..=39).map(|i| i as f32 * 0.1)).chain([5.]).collect()
        };
        for (index, x) in positions.into_iter().enumerate() {
            let step = index as u64 + 1;
            run.world().get_mut::<LocalTransform>(other).ok_or("missing kinematic probe transform")?.translation[0] = x;
            if step == 22 {
                match label {
                    "edge-disabled" => run.collider(sensor)?.enabled = false,
                    "edge-invalid" => run.collider(sensor)?.shape = ColliderShape2D::Edge { vertices: vec![[0., 0.]] },
                    "chain-refreshed" => run.collider(sensor)?.shape = ColliderShape2D::Edge { vertices: vec![[0., 0.], [1., 0.], [4., 0.]] },
                    _ => (),
                }
            }
            run.step();
            let sample = run.sample(label, step, &[], &[], &[other])?;
            let exit = if endpoint { 3 } else if label == "edge-disabled" || label == "edge-invalid" { 22 } else { 41 };
            let expected = match (edge_mask != 0 && circle_mask != 0, step) {
                (true, 2) => Some(Enter),
                (true, step) if step == exit => Some(Exit),
                _ => None,
            };
            let triggers = expected.map(|kind| TriggerEvent2D { kind, sensor, other });
            ensure(sample.events.triggers == triggers.as_slice() && sample.events.collisions.is_empty()
                && sample.bodies[0].is_some_and(|body| body.position.distance(Vec2::new(x, 0.)) <= EPS),
                || format!("{label} F{step} toward x={x}: expected trigger {expected:?}, observed {:?} at {:?}", sample.events, sample.bodies))?;
        }
    }
    for label in ["solid-disabled", "solid-removed", "solid-inactive"] {
        run.fixture(&format!("ec05-{label}"), [0., -9.81], &[support(&H), dynamic([1., 1.], 0.2)])?;
        let (edge, probe) = (run.entity(1)?, run.entity(2)?);
        let mut events = Vec::new();
        for step in 1..=124 {
            if step == 121 {
                match label {
                    "solid-disabled" => run.collider(edge)?.enabled = false,
                    "solid-removed" => { run.world().entity_mut(edge).remove::<Collider2D>(); }
                    _ => { run.world().entity_mut(edge).insert(SceneActive(false)); }
                }
            }
            run.step();
            let sample = run.sample(label, step, &[], &[], &[probe])?;
            collision_events(&sample, edge, probe, &mut events)?;
        }
        ensure(matches!(events.as_slice(), [(_, Enter), (121, Exit)]), || format!("{label}: expected one exit on F121, got {events:?}"))?;
    }
    Ok(())
}

pub(super) fn validation(run: &mut Replay<'_>) -> Result {
    let crossing = [[0., 0.], [2., 2.], [0., 2.], [2., 0.]];
    let invalid = [
        ("one", vec![[0., 0.]], EdgeError::PointCount(1)),
        ("65", (0..65).map(|i| [i as f32, 0.]).collect(), EdgeError::PointCount(65)),
        ("nonfinite", vec![[0., 0.], [f32::INFINITY, 0.]], EdgeError::NonFinite(1)),
        ("short", vec![[0., 0.], [0.00005, 0.]], EdgeError::ShortSegment(0)),
        ("repeat", vec![[0., 0.], [1., 0.], [0., 0.]], EdgeError::DuplicatePoint(0, 2)),
        ("fold", vec![[0., 0.], [2., 0.], [1., 0.]], EdgeError::AdjacentOverlap(0, 1)),
        ("cross", crossing.to_vec(), EdgeError::NonAdjacentIntersection(0, 2)),
        ("touch", vec![[0., 0.], [4., 0.], [2., 2.], [2., 0.]], EdgeError::NonAdjacentIntersection(0, 2)),
    ];
    for (label, vertices, expected) in invalid {
        let actual = validate_edge(&vertices);
        run.steps.push(json!({"label":label,"fixed_step":0,"validation":format!("{actual:?}")}));
        ensure(actual == Err(expected), || format!("{label}: expected {expected:?}, got {actual:?}"))?;
    }
    for (label, vertices) in [("two", vec![H[0], H[2]]), ("64", (0..64).map(|i| [i as f32, 0.]).collect()),
        ("straight", H.to_vec()), ("reversed", H.into_iter().rev().collect())] {
        let actual = validate_edge(&vertices);
        run.steps.push(json!({"label":label,"fixed_step":0,"validation":format!("{actual:?}")}));
        ensure(actual.is_ok(), || format!("{label}: valid chain rejected {actual:?}"))?;
    }
    run.fixture("ec06-invalid-ron", ZERO, &[support(&crossing)])?;
    let owner = run.entity(1)?;
    ensure(run.collider(owner)?.shape == (ColliderShape2D::Edge { vertices: crossing.to_vec() }), || "invalid authored RON points were discarded".into())?;
    let rays = [ray(Vec2::new(1., 3.), Vec2::NEG_Y, 4.)];
    for (label, vertices, count) in [("first-sync", None, Some(1)), ("resync", None, Some(1)),
        ("recovered", Some(H.as_slice()), None), ("reintroduced", Some(crossing.as_slice()), Some(2))] {
        if let Some(vertices) = vertices { run.collider(owner)?.shape = ColliderShape2D::Edge { vertices: vertices.to_vec() }; }
        run.sync();
        let sample = run.sample(label, 0, &rays, &[Vec2::splat(0.5)], &[])?;
        let actual = run.world().resource::<PhysicsWorld2D>().edge_collider_diagnostic(owner);
        run.steps.last_mut().unwrap()["diagnostic"] = json!(actual.map(|diagnostic| json!({"kind":"InvalidColliderShape2D",
            "issue": format!("{:?}", diagnostic.issue), "occurrences": diagnostic.occurrences})));
        if let Some(count) = count {
            ensure(actual.is_some_and(|d| d.occurrences == count && d.issue == EdgeColliderIssue2D::InvalidShape(EdgeError::NonAdjacentIntersection(0, 2)))
                && sample.rays[0].is_empty() && sample.points[0].is_empty(), || format!("{label}: invalid registration or diagnosis {actual:?}"))?;
        } else {
            hit(&sample, 0, owner, 3., Vec2::X, Vec2::Y)?;
            ensure(actual.is_none(), || format!("{label}: diagnostic did not clear {actual:?}"))?;
        }
    }
    Ok(())
}

pub(super) fn box_cast(run: &mut Replay<'_>) -> Result {
    for sensor in [false, true] {
        let label = if sensor { "sensor" } else { "solid" };
        run.fixture(&format!("ec09-{label}"), ZERO, &[at(1, ZERO, &format!("layer:3,{}", edge(&U, &format!("is_sensor:{sensor}"))))])?;
        let owner = run.entity(1)?;
        let default = QueryFilter2D::default();
        let allowed = QueryFilter2D { include_sensors: true, layer_mask: 1 << 3, ..default };
        let sweep = [
            ("short", Vec2::new(2., 3.), Vec2::NEG_Y, 2.7, allowed, None),
            ("down", Vec2::new(2., 3.), Vec2::NEG_Y, 3., allowed, Some((2.75, Vec2::new(2., 0.25), Vec2::Y))),
            ("overlap", Vec2::new(2., 0.1), Vec2::Y, 3., allowed, Some((0., Vec2::new(2., 0.1), Vec2::NEG_Y))),
            ("default-filter", Vec2::new(2., 3.), Vec2::NEG_Y, 3., default, (!sensor).then_some((2.75, Vec2::new(2., 0.25), Vec2::Y))),
        ];
        for step in 0..=1 {
            if step != 0 { run.step(); }
            run.sample(label, step, &[], &[], &[])?;
            for (query, origin, direction, limit, filter, expected) in sweep {
                let world = run.world();
                let h = world.resource::<PhysicsWorld2D>().box_cast(origin, Vec2::splat(0.5), 0., direction, limit, filter);
                let stable_id = h.and_then(|hit| crate::scene_record_id(world, hit.entity));
                run.steps.push(json!({"label":label,"query":query,"fixed_step":step,"origin":origin.to_array(),"direction":direction.to_array(),
                    "limit":limit,"include_sensors":filter.include_sensors,"layer_mask":filter.layer_mask,"hit":h.map(|hit| json!({
                        "stable_id":stable_id,"distance":hit.distance,"center":hit.center.to_array(),"normal":hit.normal.to_array(),"sensor":hit.is_sensor}))}));
                let matched = match (h, expected) {
                    (None, None) => true,
                    (Some(h), Some((distance, center, normal))) => h.entity == owner && h.is_sensor == sensor && close(h.distance, distance)
                        && h.center.distance(center) <= EPS && h.normal.distance(normal) <= EPS,
                    _ => false,
                };
                ensure(matched, || format!("{label} F{step} {query}: expected {expected:?}, got {h:?}"))?;
            }
        }
    }
    Ok(())
}
