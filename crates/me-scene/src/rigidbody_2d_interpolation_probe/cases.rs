use super::*;
use capture::{Kind, Ray};
use me_base::{Mat4, Vec3};

const EPS: f32 = 1e-4;
const ANGLE_EPS: f32 = 0.01;
const F0: [f32; 3] = [0.0, 0.0, 170.0];
const DESTINATION: [f32; 3] = [40.0, 20.0, 90.0];
const HZ128: &[(f32, u64, u32, f64)] = &[(0.5, 0, 0, 0.5), (0.5, 1, 1, 0.0), (0.5, 1, 0, 0.5),
    (0.5, 2, 1, 0.0), (0.5, 2, 0, 0.5), (0.5, 3, 1, 0.0)];
const HZ64: &[(f32, u64, u32, f64)] = &[(1.0, 1, 1, 0.0), (1.0, 2, 1, 0.0), (1.0, 3, 1, 0.0), (1.0, 4, 1, 0.0)];
const HZ32: &[(f32, u64, u32, f64)] = &[(2.0, 2, 2, 0.0), (2.0, 4, 2, 0.0)];

fn analytic(t: f32) -> [f32; 3] { [2.0 * t, t, wrap(170.0 + 20.0 * t)] }
fn wrap(degrees: f32) -> f32 { (degrees + 180.0).rem_euclid(360.0) - 180.0 }

pub(super) fn same_values<const N: usize>(actual: [f32; N], expected: [f32; N]) -> bool {
    actual.into_iter().zip(expected).all(|(a, b)| (a - b).abs() <= EPS)
}

pub(super) fn same_pose([ax, ay, aa]: [f32; 3], [bx, by, ba]: [f32; 3]) -> bool {
    same_values([ax, ay], [bx, by]) && wrap(aa - ba).abs() <= ANGLE_EPS
}

fn expect_pose(label: &str, actual: [f32; 3], expected: [f32; 3]) -> Result<(), String> {
    same_pose(actual, expected).then_some(()).ok_or_else(|| format!("{label}: expected {expected:?}, got {actual:?}"))
}

fn expect_values<const N: usize>(label: &str, actual: [f32; N], expected: [f32; N]) -> Result<(), String> {
    same_values(actual, expected).then_some(()).ok_or_else(|| format!("{label}: expected {expected:?}, got {actual:?}"))
}

fn actor_ray(ray: Option<&Ray>, [x, y, _]: [f32; 3]) -> Result<(), String> {
    let hit = ray.ok_or_else(|| format!("No Actor ray hit from ({x},{})", y + 2.0))?;
    if hit.entity != ACTOR { return Err(format!("Ray hit stable ID {} instead of Actor", hit.entity)); }
    expect_values("Ray TOI, point and normal", [hit.toi, hit.point[0], hit.point[1], hit.normal[0], hit.normal[1]], [1.75, x, y + 0.25, 0.0, 1.0])
}

fn expect_frame<'s>(session: &'s mut Session<'_, impl ProbeHost>, mode: Mode, input: (f32, u64, u32, f64),
    authority: [f32; 3], interpolate: [f32; 3],
) -> Result<&'s Frame, String> {
    let (dt, fixed_step, substeps, alpha) = input;
    let display_frame = session.trace.frames.len() as u64;
    let elapsed = session.trace.frames.last().map_or(0.0, |frame| frame.elapsed_in_steps) + f64::from(dt);
    let frame = session.frame(dt)?;
    let alpha_valid = (frame.alpha - alpha).abs() <= 1e-6 && (frame.time_alpha - alpha).abs() <= 1e-6;
    if (frame.display_frame, frame.fixed_step, frame.substeps) != (display_frame, fixed_step, substeps) || !alpha_valid || frame.elapsed_in_steps != elapsed
    {
        return Err(format!("Frame clock: expected F{display_frame}, t/H={elapsed}, S{fixed_step}, {substeps} steps, alpha {alpha}; got F{}, t/H={}, S{}, {} steps, alpha {}",
            frame.display_frame, frame.elapsed_in_steps, frame.fixed_step, frame.substeps, frame.alpha));
    }
    if !frame.steps.iter().map(|step| step.number).eq(fixed_step - u64::from(substeps) + 1..=fixed_step) {
        return Err("Skipped, duplicated or reordered fixed records".into());
    }
    let is_contact = |event: &&capture::Event| matches!(event.kind, Kind::ContactEnter | Kind::ContactExit);
    let events = || frame.steps.iter().flat_map(|step| &step.events);
    if !events().filter(is_contact).chain(events().filter(|event| !is_contact(event))).map(capture::Event::key)
        .eq(frame.published_events.iter().map(capture::Event::key))
    {
        return Err("Published frame events differ from the fixed-step records".into());
    }
    expect_pose("Rapier Actor", frame.authority.pose, authority)?;
    expect_pose("Actual displayed Actor", frame.actor_display, if mode == Mode::None { authority } else { interpolate })?;
    expect_pose("Committed current", frame.authority.current, authority)?;
    actor_ray(frame.authority_ray.as_ref(), authority)?;
    Ok(frame)
}

fn natural<'s>(session: &'s mut Session<'_, impl ProbeHost>, mode: Mode, input: (f32, u64, u32, f64)) -> Result<&'s Frame, String> {
    let (_, n, _, alpha) = input;
    let shown = if n == 0 { F0 } else { analytic((n - 1) as f32 + alpha as f32) };
    let frame = expect_frame(session, mode, input, analytic(n as f32), shown)?;
    expect_pose("WorldTransform Actor", frame.actor_world, frame.authority.pose)?;
    for step in &frame.steps {
        let authority = analytic(step.number as f32);
        expect_pose("Fixed Rapier Actor", step.actor.pose, authority)?;
        expect_pose("Fixed sample current", step.actor.current, authority)?;
        expect_pose("Fixed sample previous", step.actor.previous, analytic((step.number - 1) as f32))?;
        actor_ray(step.ray.as_ref(), authority)?;
    }
    Ok(frame)
}

fn check_camera(frame: &Frame, world: [f32; 2], display: [f32; 2]) -> Result<(), String> {
    expect_values("Camera continuous authority", frame.camera_authority.map(|axis| axis as f32), world)?;
    expect_values("Camera WorldTransform", frame.camera_world, world)?;
    expect_values("Extracted camera center", frame.camera_display, display)
}

fn hierarchy(frame: &Frame, mode: Mode) -> Result<(), String> {
    let angle = -170.0_f32.to_radians();
    let marker_auth = [2.0 + angle.cos(), 1.0 + angle.sin(), 3.0];
    let shown = if mode == Mode::None { marker_auth } else { [0.0, 0.5, 3.0] };
    expect_values("Marker authority", frame.marker_world, marker_auth)?;
    expect_values("Inherited display marker", frame.marker_display, shown)?;
    expect_pose("Independent kinematic authority", frame.child_body.pose, [4.0, 5.0, 0.0])?;
    expect_pose("Independent kinematic display boundary", frame.child_display, [if mode == Mode::None { 4.0 } else { 2.0 }, 5.0, 0.0])?;
    let actor_world = Mat4::from_cols_array(&frame.actor_world_matrix);
    let local_chain = Mat4::from_cols_array(&frame.affine_local_chain);
    let [x, y, degrees] = frame.actor_display;
    let mut actor_display = Mat4::from_rotation_z((degrees - frame.actor_world[2]).to_radians()) * actor_world;
    actor_display.w_axis = Vec3::new(x, y, actor_world.w_axis.z).extend(1.0);
    expect_values("Mirrored affine authority", frame.affine_world, (actor_world * local_chain).to_cols_array())?;
    expect_values("Mirrored affine display including Z and shear", frame.affine_display, (actor_display * local_chain).to_cols_array())?;
    check_camera(frame, [5.0, -1.0], if mode == Mode::None { [5.0, -1.0] } else { [4.0, -1.5] })
}

fn gate_events(trace: &CaseTrace, expected: &[(u64, Kind)]) -> Result<(), String> {
    let events: Vec<_> = trace.frames.iter().flat_map(|frame| &frame.steps)
        .flat_map(|step| step.events.iter().filter(|e| matches!(e.kind, Kind::TriggerEnter | Kind::TriggerExit)).map(|e| (step.number, e.kind, e.from, e.to))).collect();
    let expected: Vec<_> = expected.iter().map(|&(n, kind)| (n, kind, GATE, ACTOR)).collect();
    if events != expected { return Err(format!("Gate events: expected {expected:?}, got {events:?}")); }
    Ok(())
}

fn recorded_contact(trace: &CaseTrace) -> Result<(), String> {
    let mut enter = false;
    let mut exit = false;
    for step in trace.frames.iter().flat_map(|frame| &frame.steps) {
        for event in &step.events {
            if !matches!((event.from, event.to), (BALL, WALL) | (WALL, BALL)) { continue; }
            enter |= event.kind == Kind::ContactEnter && (1..=4).contains(&step.number);
            exit |= event.kind == Kind::ContactExit && (5..=6).contains(&step.number);
        }
    }
    if enter && exit { Ok(()) } else { Err(format!("RI-03 isolated CCD contact needs Enter S1–S4 and Exit S5–S6, observed enter={enter}, exit={exit}")) }
}

fn teleport(session: &mut Session<'_, impl ProbeHost>, mode: Mode, case: Case) -> Result<(), String> {
    natural(session, mode, (2.0, 2, 2, 0.0))?;
    let dynamic = case == Case::Teleport;
    if dynamic { session.motion(ACTOR, Vec2::ZERO, 0.0, false)?; }
    if case == Case::KinematicReset { session.reset_pose([40.0, 20.0], 90.0)?; }
    else { session.author_pose(ACTOR, [40.0, 20.0], 90.0)?; }
    let pending = expect_frame(session, mode, (0.5, 2, 0, 0.5), analytic(2.0), analytic(1.5))?;
    actor_ray(pending.old_ray.as_ref(), analytic(2.0))?;
    if pending.destination_ray.is_some() { return Err("Pending pose became queryable before S3".into()); }
    check_camera(pending, [7.0, 0.0], if mode == Mode::None { [7.0, 0.0] } else { [6.0, -0.5] })?;
    let target_is_continuous = case == Case::KinematicTarget;
    let initial = if target_is_continuous { analytic(2.0) } else { DESTINATION };
    let committed = expect_frame(session, mode, (0.5, 3, 1, 0.0), DESTINATION, initial)?;
    expect_pose("S3 pair previous", committed.authority.previous, initial)?;
    actor_ray(committed.destination_ray.as_ref(), DESTINATION)?;
    if committed.old_ray.is_some() { return Err("Old pose remains queryable after S3".into()); }
    check_camera(committed, [43.0, 18.0], [43.0, 18.0])?;
    if dynamic {
        gate_events(session.trace, &[(2, Kind::TriggerEnter), (3, Kind::TriggerExit)])?;
        session.motion(ACTOR, ACTOR_SPEED, ANGULAR_SPEED, false)?;
        expect_frame(session, mode, (1.0, 4, 1, 0.0), [42.0, 21.0, 110.0], DESTINATION)?;
        expect_frame(session, mode, (0.5, 4, 0, 0.5), [42.0, 21.0, 110.0], [41.0, 20.5, 100.0])?;
    } else {
        let mixed = if target_is_continuous { [22.0, 11.0, 150.0] } else { DESTINATION };
        expect_frame(session, mode, (0.5, 3, 0, 0.5), DESTINATION, mixed)?;
    }
    Ok(())
}

fn sleep(session: &mut Session<'_, impl ProbeHost>, mode: Mode) -> Result<(), String> {
    natural(session, mode, (3.0, 3, 3, 0.0))?;
    session.motion(ACTOR, Vec2::ZERO, 0.0, true)?;
    let asleep = analytic(3.0);
    for input in [(1.0, 4, 1, 0.0), (0.5, 4, 0, 0.5)] {
        let frame = expect_frame(session, mode, input, asleep, asleep)?;
        expect_pose("Sleeping pair previous", frame.authority.previous, asleep)?;
        if frame.authority.sleeping != Some(true) { return Err("Rapier Actor did not remain asleep".into()); }
    }
    session.motion(ACTOR, ACTOR_SPEED, ANGULAR_SPEED, false)?;
    expect_frame(session, mode, (0.5, 5, 1, 0.0), analytic(4.0), asleep)?;
    let waking = expect_frame(session, mode, (0.5, 5, 0, 0.5), analytic(4.0), analytic(3.5))?;
    if waking.authority.sleeping != Some(false) { return Err("Rapier Actor did not wake".into()); }
    gate_events(session.trace, &[(2, Kind::TriggerEnter), (3, Kind::TriggerExit)])
}

fn camera_case(session: &mut Session<'_, impl ProbeHost>, mode: Mode, case: Case) -> Result<(), String> {
    for (index, &input) in HZ128.iter().take(5).enumerate() {
        let frame = natural(session, mode, input)?;
        if index != 2 && index != 4 { continue; }
        let (authority, interpolate) = if case == Case::DampedCamera {
            if index == 2 { ([4.0, -1.5], [3.5, -1.75]) } else { ([5.5, -0.75], [4.75, -1.125]) }
        } else if index == 2 { ([5.0, -1.0], [4.0, -1.5]) }
        else { ([5.54, 0.0], [5.27, -0.5]) };
        let display = if mode == Mode::None { authority } else { interpolate };
        check_camera(frame, authority, display)?;
        if case == Case::PixelBounds {
            let snapped = if index == 2 { display } else if mode == Mode::None { [5.53125, 0.0] } else { [5.28125, -0.5] };
            expect_values("Bounded pixel projection center", frame.pixel_center.ok_or("Expected a pixel-perfect world viewport")?, snapped)?;
        }
    }
    Ok(())
}

pub(super) fn half_turn() -> f32 {
    let first = me_physics::BodyDisplayPose2D { position: Vec2::ZERO, angle: 0.0 };
    let last = me_physics::BodyDisplayPose2D { position: Vec2::ZERO, angle: std::f32::consts::PI };
    first.interpolate(last, 0.5).angle.to_degrees()
}

pub(super) fn check_half_turn(actual: f32) -> Result<(), String> { expect_values("RI-01 exact half turn", [actual], [-90.0]) }

pub(super) fn run_case(case: Case, mode: Mode, session: &mut Session<'_, impl ProbeHost>) -> Result<(), String> {
    let start = natural(session, mode, (0.0, 0, 0, 0.0))?;
    check_camera(start, [3.0, -2.0], [3.0, -2.0])?;
    let inputs = match case {
        Case::Hz128 => HZ128,
        Case::Hz64 | Case::SolidContact => HZ64,
        Case::Hz32 => HZ32,
        Case::Jitter => &[(2.5, 2, 2, 0.5)],
        Case::Capped => &[(10.5, 8, 8, 0.0)],
        Case::BufferedEvents => &[(3.5, 3, 3, 0.5)],
        Case::Teleport | Case::KinematicTarget | Case::KinematicReset => return teleport(session, mode, case),
        Case::Sleep => return sleep(session, mode),
        Case::DampedCamera | Case::PixelBounds => return camera_case(session, mode, case),
    };
    for &input in inputs {
        let frame = natural(session, mode, input)?;
        if case == Case::Hz128 && (frame.elapsed_in_steps == 1.5 || frame.elapsed_in_steps == 2.5) {
            if mode == Mode::Interpolate && frame.display_ray.is_some() { return Err("Raycast incorrectly followed the displayed column".into()); }
            if mode == Mode::None { actor_ray(frame.display_ray.as_ref(), frame.actor_display)?; }
            if frame.elapsed_in_steps == 1.5 { hierarchy(frame, mode)?; }
            else { check_camera(frame, [7.0, 0.0], if mode == Mode::None { [7.0, 0.0] } else { [6.0, -0.5] })?; }
        }
    }
    if case == Case::SolidContact {
        session.motion(BALL, Vec2::ZERO, 0.0, false)?;
        session.author_pose(BALL, [-8.0, 10.0], 0.0)?;
        natural(session, mode, (1.0, 5, 1, 0.0))?;
        natural(session, mode, (1.0, 6, 1, 0.0))?;
        recorded_contact(session.trace)?;
    }
    if case == Case::Jitter { gate_events(session.trace, &[(2, Kind::TriggerEnter)]) }
    else { gate_events(session.trace, &[(2, Kind::TriggerEnter), (3, Kind::TriggerExit)]) }
}
