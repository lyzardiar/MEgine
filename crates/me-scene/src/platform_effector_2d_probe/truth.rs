use super::{Archive, DT, Frame, cases::{Case, SLOPE}};
use me_base::Vec2;
use std::ops::RangeInclusive;

type ExpectedEvent = (&'static str, RangeInclusive<u64>, Option<Vec2>, [u64; 2]);

pub(super) fn check(case: Case, frames: &[Frame]) -> Result<(), String> {
    let pos = |step: u64| Vec2::from_array(frames[step as usize].actors[&2].position);
    let vel = |step: u64| Vec2::from_array(frames[step as usize].actors[&2].velocity);
    let (initial, velocity, gravity) = case.motion();
    near_vec(0, "initial position", pos(0), initial, 1e-5)?;
    near_vec(0, "initial velocity", vel(0), velocity, 1e-5)?;
    let contact = |steps, normal| ("collision_enter", steps, Some(normal), [1, 2]);
    let exit = |steps| ("collision_exit", steps, None, [1, 2]);
    let rest = |start, end, normal: Vec2| {
        for step in start..=end {
            near(step, "support height", pos(step).dot(normal), 0.4, 0.02)?;
            near(step, "normal speed", vel(step).dot(normal), 0.0, 0.05)?;
        }
        Ok::<_, String>(())
    };
    let flight = || {
        for step in 0..=case.steps() {
            near_vec(step, "free-flight position", pos(step), initial + velocity * (step as f32 * DT), 0.01)?;
            near_vec(step, "free-flight velocity", vel(step), velocity, 0.03)?;
        }
        Ok::<_, String>(())
    };
    let rejected = |normal: Vec2| {
        let elapsed = 40.0 * DT;
        let expected_position = initial + velocity * elapsed + 0.5 * gravity * elapsed * elapsed;
        near(40, "rejected position", pos(40).dot(normal), expected_position.dot(normal), 0.10)?;
        near(40, "rejected speed", vel(40).dot(normal), (velocity + gravity * elapsed).dot(normal), 0.03)
    };
    let min_height = |step, minimum| {
        if pos(step).y > minimum { Ok(()) } else { Err(format!("step {step}: height {}, expected > {minimum}", pos(step).y)) }
    };
    match case {
        Case::Front => {
            events(frames, &[contact(6..=16, Vec2::Y)])?;
            rest(35, 60, Vec2::Y)
        }
        Case::Back | Case::Slope { back: true, .. } | Case::ChunkBack(_) => {
            events(frames, &[])?;
            flight()
        }
        Case::Return => {
            events(frames, &[contact(55..=85, Vec2::Y)])?;
            min_height(25, 1.1)?;
            rest(90, 110, Vec2::Y)
        }
        Case::Slope { back: false, .. } => {
            events(frames, &[contact(6..=16, SLOPE)])?;
            near_vec(60, "rotated position", pos(60), SLOPE * 0.4, 0.02)?;
            rest(35, 60, SLOPE)
        }
        Case::Arc(59 | -59) | Case::Pair { opposite: true, .. } | Case::Archive(Archive::Disabled) => {
            events(frames, &[contact(6..=16, Vec2::Y)])?;
            rest(35, 40, Vec2::Y)
        }
        Case::Arc(_) | Case::Mask | Case::Pair { opposite: false, .. } | Case::Archive(Archive::Enabled) => {
            events(frames, &[])?;
            rejected(Vec2::Y)
        }
        Case::Side(true) => {
            events(frames, &[contact(6..=16, Vec2::X)])?;
            rest(35, 40, Vec2::X)
        }
        Case::Side(false) => {
            events(frames, &[])?;
            rejected(Vec2::X)
        }
        Case::Seam => {
            events(frames, &[contact(1..=10, Vec2::Y), exit(61..=70)])?;
            near(60, "seam crossing x", pos(60).x, 1.0, 0.03)?;
            rest(15, 60, Vec2::Y)?;
            min_height(70, 0.65)
        }
        Case::Trigger { platform, .. } => {
            let ids = if platform { [1, 2] } else { [2, 1] };
            events(frames, &[("trigger_enter", 4..=9, None, ids), ("trigger_exit", 13..=18, None, ids)])?;
            flight()
        }
        Case::ToggleBack => {
            events(frames, &[contact(6..=16, Vec2::NEG_Y), exit(31..=31)])?;
            rest(20, 30, Vec2::NEG_Y)?;
            min_height(70, 1.5)
        }
        Case::ToggleFront => {
            events(frames, &[contact(6..=16, Vec2::Y)])?;
            rest(35, 90, Vec2::Y)
        }
        Case::TemporaryDrop => {
            events(frames, &[contact(6..=16, Vec2::Y), exit(61..=61)])?;
            rest(35, 60, Vec2::Y)?;
            near(61, "drop release velocity", vel(61).y, -12.0 * DT, 0.03)?;
            if pos(90).y < -0.42 { Ok(()) } else { Err(format!("step 90: actor did not clear the platform: {}", pos(90).y)) }
        }
        Case::Archive(Archive::LegacyRon | Archive::LegacyBin | Archive::Omitted) => {
            events(frames, &[contact(6..=16, Vec2::NEG_Y)])?;
            rest(20, 30, Vec2::NEG_Y)
        }
    }
}

fn events(frames: &[Frame], expectations: &[ExpectedEvent]) -> Result<(), String> {
    let mut actual = frames.iter().flat_map(|frame| frame.events.iter().map(move |event| (frame.step, event)));
    for (kind, steps, normal, ids) in expectations {
        let (step, event) = actual.next().ok_or_else(|| format!("missing {kind} event at steps {steps:?}"))?;
        if event.kind != *kind || !steps.contains(&step) || [event.a, event.b] != *ids {
            return Err(format!("expected {kind} {ids:?} at {steps:?}, observed {} [{}, {}] at {step}", event.kind, event.a, event.b));
        }
        if let Some(expected) = normal {
            let value = event.normal.map(Vec2::from_array).ok_or_else(|| format!("step {step}: missing collision normal"))?;
            near(step, "normal length", value.length(), 1.0, 0.01)?;
            if value.normalize_or_zero().dot(*expected) < 2.0_f32.to_radians().cos() {
                return Err(format!("step {step}: normal {value:?} differs from {expected:?} by more than 2°"));
            }
        }
    }
    if let Some((step, event)) = actual.next() { return Err(format!("step {step}: unexpected {} [{}, {}]", event.kind, event.a, event.b)); }
    Ok(())
}

fn near(step: u64, label: &str, value: f32, expected: f32, tolerance: f32) -> Result<(), String> {
    if (value - expected).abs() <= tolerance { Ok(()) } else { Err(format!("step {step}: {label} {value}, expected {expected} ± {tolerance}")) }
}

fn near_vec(step: u64, label: &str, value: Vec2, expected: Vec2, tolerance: f32) -> Result<(), String> {
    if (value - expected).abs().max_element() <= tolerance { Ok(()) } else { Err(format!("step {step}: {label} {value:?}, expected {expected:?} ± {tolerance}")) }
}
