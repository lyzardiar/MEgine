use super::{Expected, GROUP, Point, Ray, Result, SceneProbe, Vec2, require};
use crate::headless_composite_collider_2d::runtime::{cases as runtime, remaining as fixtures};
use crate::physics_2d::composite::{AUTHOR_OUTLINE, ENABLED, GROUP_REASON, SOURCE_REASON};
use me_ecs::LocalTransform;
use me_physics::Collider2D;

type Case = (&'static str, fn(&mut SceneProbe<'_>) -> Result);
pub(super) const MAIN_CASES: &[Case] = &[("CO-03", concave), ("CO-04", hole), ("CO-05", islands_and_curves), ("CO-06.authored", authored)];
pub(super) const NARROW_CASES: &[Case] = &[("CO-06.fallback", fallback)];

const SOURCE: u64 = 102;
const CURVE: u64 = 103;
const LOCAL: Vec2 = Vec2::new(3.5, 0.5);
const DISTANT: Vec2 = Vec2::new(100., 0.);
const DISTANCE: f32 = 8.;
const OUTER: &[&str] = &["Outer"];
const FALLBACK: &[&str] = &["Fallback"];

fn concave(scene: &mut SceneProbe<'_>) -> Result {
    let variants = [(runtime::concave_boxes(), false), (runtime::concave_polygon(false, false), false),
        (runtime::concave_polygon(false, true), true), (runtime::concave_polygon(true, false), false),
        (runtime::concave_polygon(true, true), true)];
    for (fixture, mirrored) in variants {
        let point = |x, y| Vec2::new(if mirrored { 10. - x } else { x }, y);
        let name = fixture.name.clone();
        scene.open(fixture, point(2., 2.), DISTANCE)?;
        let rays = [Ray::new(point(2., 5.), Vec2::NEG_Y, 3.9, None),
            Ray::new(point(2., 5.), Vec2::NEG_Y, 6., Some((GROUP, 4., Vec2::Y))),
            Ray::new(point(0.5, 5.), Vec2::NEG_Y, 6., Some((GROUP, 1., Vec2::Y)))];
        scene.frame(&name, &Expected { rings: [1, 0], strokes: OUTER, labels: &["Outer boundary"],
            points: &[(point(2., 2.), &[]), (point(0.5, 2.), &[GROUP])], rays: &rays, ..Default::default() })?;
    }
    Ok(())
}

fn hole(scene: &mut SceneProbe<'_>) -> Result {
    let center = Vec2::splat(2.);
    scene.open(fixtures::hole_fixture(), center, DISTANCE)?;
    let mut exit = Ray::new(Vec2::new(0.5, 2.), Vec2::X, 4., Some((GROUP, 0.5, Vec2::X)));
    exit.solid = false;
    let rays = [Ray::new(center, Vec2::X, 4., Some((GROUP, 1., Vec2::NEG_X))), exit];
    let mut expected = Expected { rings: [1, 1], strokes: &["Outer", "Hole"], labels: &["Outer boundary"], boundary_labels: &["Hole"],
        points: &[(center, &[]), (Vec2::new(1., 2.), &[GROUP])], rays: &rays, ..Default::default() };
    scene.frame("co04-hole", &expected)?;
    scene.zoom_out()?;
    expected.grayscale = true;
    scene.frame("co04-hole-zoom-gray", &expected)
}

fn islands_and_curves(scene: &mut SceneProbe<'_>) -> Result {
    scene.open(fixtures::islands_fixture(), Vec2::new(2., 0.8), DISTANCE)?;
    let first = || Ray::new(Vec2::new(-1., 0.5), Vec2::X, 6., Some((GROUP, 1., Vec2::NEG_X)));
    let rays = [first(), Ray::new(Vec2::splat(2.), Vec2::NEG_Y, 4., None)];
    let islands = ["Island 1", "Island 2"];
    scene.frame("co05-separated", &Expected { rings: [2, 0], strokes: OUTER, boundary_labels: &islands,
        points: &[(Vec2::splat(0.5), &[GROUP]), (LOCAL, &[GROUP]), (Vec2::new(2., 0.5), &[])], rays: &rays, ..Default::default() })?;

    let b = scene.probe.entity(SOURCE)?;
    scene.retire(GROUP)?;
    scene.probe.editor.app.world.get_mut::<LocalTransform>(b).ok_or("island B has no transform")?.translation = [1.5, 1.5, 0.];
    let rays = [first(), Ray::new(Vec2::new(2.25, 2.), Vec2::NEG_Y, 4., None)];
    let mut expected = Expected { rings: [2, 0], strokes: OUTER, boundary_labels: &islands, shared_ring_vertex: Some(Vec2::ONE),
        points: &[(Vec2::ONE, &[GROUP]), (Vec2::new(0.5, 1.5), &[]), (Vec2::new(1.5, 0.5), &[])], rays: &rays, ..Default::default() };
    scene.frame("co05-point-touch", &expected)?;
    scene.zoom_out()?;
    expected.grayscale = true;
    scene.frame("co05-point-touch-zoom-gray", &expected)?;

    scene.open(fixtures::curves_fixture(), Vec2::new(4., 0.), 12.)?;
    let rays: Vec<_> = fixtures::curve_poles().map(|(pole, normal)| Ray::new(pole + normal, -normal, 1.1, Some((GROUP, 1., normal)))).collect();
    scene.frame("co05-curves", &Expected { rings: [3, 0], strokes: OUTER, boundary_labels: &["Island 1", "Island 2", "Island 3"],
        points: &[(Vec2::ZERO, &[GROUP]), (Vec2::new(4., 0.), &[GROUP]), (Vec2::new(8., 0.), &[GROUP]), (Vec2::new(2., 0.), &[])],
        rays: &rays, ..Default::default() })
}

fn authored(scene: &mut SceneProbe<'_>) -> Result {
    scene.open(fixtures::fallback_fixture(), LOCAL, DISTANCE)?;
    let points = [(LOCAL, &[GROUP][..]), (DISTANT, &[][..])];
    let rays = fallback_rays(GROUP, false);
    let mut expected = Expected { rings: [1, 0], strokes: OUTER, labels: &["Outer boundary"], points: &points, rays: &rays, ..Default::default() };
    scene.frame("co06-before-member-selection", &expected)?;
    scene.probe.select(SOURCE)?;
    scene.frame("co06-member-default", &expected)?;
    scene.probe.reveal(AUTHOR_OUTLINE)?;
    scene.probe.click(AUTHOR_OUTLINE)?;
    expected.strokes = &["Outer", "Authored"];
    expected.labels = &["Outer boundary", "Authored source", "Probe 102 · Authored source"];
    scene.frame("co06-member-authored", &expected)
}

fn fallback(scene: &mut SceneProbe<'_>) -> Result {
    scene.open(fixtures::fallback_fixture(), LOCAL, DISTANCE)?;
    scene.probe.select(CURVE)?;
    scene.probe.reveal(&format!("{SOURCE_REASON}::display"))?;
    scene.probe.text_contains(SOURCE_REASON, "Collider 2D disabled")?;
    let points: [Point<'_>; 2] = [(LOCAL, &[GROUP]), (DISTANT, &[])];
    let active_rays = fallback_rays(GROUP, false);
    let active = Expected { rings: [1, 0], strokes: OUTER, labels: &["Outer boundary"], points: &points, rays: &active_rays, ..Default::default() };
    scene.frame("co06-ineligible-bound", &active)?;
    expect_member(scene, CURVE, "DisabledCollider", false)?;

    scene.retire(GROUP)?;
    toggle_group_from_source(scene)?;
    let fallback_points: [Point<'_>; 2] = [(LOCAL, &[SOURCE]), (DISTANT, &[])];
    let fallback_rays_no_curve = fallback_rays(SOURCE, false);
    let mut independent = Expected { strokes: FALLBACK, labels: &["Independent fallback", "Probe 102 · Independent fallback", "Group disabled"],
        points: &fallback_points, rays: &fallback_rays_no_curve, ..Default::default() };
    scene.frame("co06-disabled", &independent)?;
    expect_member(scene, SOURCE, "DisabledGroup", true)?;

    scene.retire(SOURCE)?;
    toggle_group_from_source(scene)?;
    scene.frame("co06-reenabled", &active)?;
    let before_failure = scene.frames.last().unwrap()["generation"].as_u64().ok_or("missing generation before build failure")?;
    scene.retire(GROUP)?;
    let curve = scene.probe.entity(CURVE)?;
    scene.probe.editor.app.world.get_mut::<Collider2D>(curve).ok_or("missing oversized curve")?.enabled = true;
    let failed_points: [Point<'_>; 2] = [(LOCAL, &[SOURCE]), (DISTANT, &[CURVE])];
    let failed_rays = fallback_rays(SOURCE, true);
    independent.points = &failed_points;
    independent.rays = &failed_rays;
    independent.labels = &["Independent fallback", "Probe 102 · Independent fallback", "Build failed · curve limit"];
    scene.probe.reveal(&format!("{SOURCE_REASON}::display"))?;
    independent.reason = Some(SOURCE_REASON);
    scene.frame("co06-build-failed-source", &independent)?;
    expect_member(scene, SOURCE, "BuildFailed", true)?;
    expect_member(scene, CURVE, "BuildFailed", true)?;

    scene.probe.select(GROUP)?;
    scene.probe.reveal(&format!("{GROUP_REASON}::display"))?;
    independent.reason = Some(GROUP_REASON);
    scene.frame("co06-build-failed-group", &independent)?;
    scene.camera(DISTANT, 53.);
    independent.labels = &["Independent fallback", "Probe 103 · Independent fallback", "Build failed · curve limit"];
    scene.frame("co06-build-failed-curve", &independent)?;

    scene.probe.select(SOURCE)?;
    scene.camera(LOCAL, DISTANCE);
    scene.retire(SOURCE)?;
    scene.retire(CURVE)?;
    require(scene.probe.editor.app.world.despawn(curve), || "could not remove oversized curve".into())?;
    scene.frame("co06-recovered", &active)?;
    let recovered = scene.frames.last().unwrap();
    let publication = recovered["publication"].as_u64().unwrap();
    let first = recovered["retired_handles"].as_array().unwrap().iter()
        .all(|row| row["previous_publication"].as_u64() == publication.checked_sub(1));
    require(first && recovered["generation"].as_u64().is_some_and(|current| current > before_failure),
        || "recovery did not restore the group in the next publication with a new generation".into())?;

    scene.retire(GROUP)?;
    let group = scene.probe.entity(GROUP)?;
    require(scene.probe.editor.app.world.despawn(group), || "could not remove group".into())?;
    independent.labels = &["Independent fallback", "Probe 102 · Independent fallback", "Group missing"];
    independent.points = &fallback_points;
    independent.rays = &fallback_rays_no_curve;
    independent.reason = None;
    scene.frame("co06-deleted", &independent)?;
    expect_member(scene, SOURCE, "MissingGroup", true)
}

fn toggle_group_from_source(scene: &mut SceneProbe<'_>) -> Result {
    scene.probe.select(GROUP)?;
    scene.probe.click(ENABLED)?;
    scene.probe.select(SOURCE)
}

fn fallback_rays(owner: u64, curve_enabled: bool) -> [Ray; 2] {
    [Ray::new(LOCAL + Vec2::Y * 2., Vec2::NEG_Y, 4., Some((owner, 1.5, Vec2::Y))),
        Ray::new(DISTANT + Vec2::Y * 25., Vec2::NEG_Y, 6., curve_enabled.then_some((CURVE, 5., Vec2::Y)))]
}

fn expect_member(scene: &SceneProbe<'_>, id: u64, issue: &str, registered: bool) -> Result {
    let frame = scene.frames.last().ok_or("no Scene evidence for member check")?;
    let member = frame["members"].as_array().and_then(|rows| rows.iter().find(|row| row["stable_id"] == id));
    require(member.is_some_and(|row| row["binding"]["stable_id"] == GROUP && row["status"] == "Fallback"
        && row["issue"]["kind"] == issue && row["independent_registered"] == registered),
        || format!("expected bound source #{id} with {issue} and registered={registered}, got {member:?}"))
}
