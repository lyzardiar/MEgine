use super::{Editor, Result, authoring::{labels, panel}, replay::bake_banner, require};
use me_base::Vec3;
use me_ecs::LocalTransform;
use me_scene::{NavAgent3D, NavAgentRuntime3D, NavMeshAssetStatus3D, NavPathStatus3D as Status, navigation::evidence::sample};
use std::time::{Duration, Instant};

pub(super) fn preview(editor: &Editor, case: &str, expected: Status) -> Result {
    let tree = panel(editor);
    let card = labels(&tree, "NavPreviewResultCard");
    let path = crate::nav_actions::overlays(&editor.app, &editor.state).1.and_then(|gizmo| gizmo.path)
        .ok_or_else(|| format!("{case} has no Scene path overlay"))?;
    require(path.result.status == expected && card.contains(&format!("{expected:?}")), format!("{case} missing {expected:?} feedback: {card}"))?;
    if expected == Status::Unreachable {
        let target = editor.registry().find_path(path.goal, path.goal, editor.state.nav.options);
        let mesh = editor.registry().loaded_mesh.as_ref().ok_or("preview mesh missing")?;
        let island = |poly: Option<u32>| poly.and_then(|p| mesh.polygons().get(p as usize)).map(|p| p.island_id);
        let start = island(path.result.start_poly).ok_or("strict start projection missing")?;
        let goal = island(target.end_poly).ok_or("target self-query did not project")?;
        require(start != goal && path.result.waypoints.is_empty() && path.result.end_poly.is_none()
            && card.contains(&format!("Start (Island #{start})")) && card.contains(&format!("Target (Island #{goal})")),
            format!("{case} strict path or island readout differs: {card}"))?;
        println!("NVU-07 {case} · start island #{start} · target island #{goal} · 0 waypoints");
    }
    let lift = Vec3::Y * 0.035;
    let green = [0.34, 0.89, 0.54, 0.95];
    let amber = [0.96, 0.65, 0.14, 0.95];
    let red = [0.94, 0.30, 0.35, 0.90];
    let lines: Vec<_> = path.line_segments().collect();
    if matches!(expected, Status::Complete | Status::Partial) {
        let color = if expected == Status::Complete { green } else { amber };
        require(path.result.waypoints.len() >= 2 && path.result.waypoints.windows(2).zip(&lines).all(|(pair, &(line, rgba))| {
            line == [pair[0] + lift, pair[1] + lift] && rgba == color
        }) && lines.len() >= path.result.waypoints.len() - 1, format!("{case} did not draw the route as continuous {color:?} segments"))?;
    }
    if expected == Status::Partial {
        let end = *path.result.waypoints.last().ok_or("Partial path missing its endpoint")?;
        let base = end + lift;
        require(end.distance(Vec3::X * 9.4) <= 1e-4 && [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z].into_iter().all(|radial| {
            let foot = base + radial * 0.18;
            lines.iter().any(|&(line, rgba)| rgba == amber && line[0] == foot && line[1].distance(foot + Vec3::Y * 0.65) < 1e-5)
        }), format!("{case} missing the amber stop column at the eroded edge"))?;
        require(card.contains("Reached closest point (9.4000, 0.0000, 0.0000)") && card.contains("6.60 m from target")
            && card.contains(if case == "n4-b2" { "Arc length 15.961 m" } else { "Arc length 5.400 m" }), format!("{case} partial card differs: {card}"))?;
    }
    if matches!(expected, Status::Partial | Status::Unreachable) {
        let from = path.result.waypoints.last().copied().unwrap_or(path.start) + lift;
        let to = path.goal + lift;
        let count = (from.distance(to) / 0.42).ceil().clamp(1., 512.) as usize;
        let dashed = lines.iter().filter(|(line, rgba)| *rgba == red && (line[0] - from).cross(to - from).length() < 1e-4
            && (line[1] - from).cross(to - from).length() < 1e-4).collect::<Vec<_>>();
        require(dashed.len() == count && dashed.into_iter().enumerate().all(|(i, (line, _))| {
            line[0].distance(from.lerp(to, i as f32 / count as f32)) < 1e-5
                && line[1].distance(from.lerp(to, (i as f32 + 0.55) / count as f32)) < 1e-5
        }), format!("{case} red blocked segment is missing its dash gaps"))?;
    }
    if expected == Status::InvalidTarget {
        let padded_extents = path.extents + Vec3::splat(0.012); // Shared Scene boxes pad the wireframe outward.
        let box_edges = lines.iter().filter(|(line, rgba)| *rgba == red && line.iter().all(|point| {
            ((point - path.goal).abs() - padded_extents).abs().max_element() < 1e-4
        })).count();
        require(box_edges == 12, format!("{case} missing the 12 red target extents edges: {box_edges}"))?;
    }
    if expected == Status::Complete {
        if let Some(length) = match case { "n1" => Some("11.235"), "n2-a" => Some("17.662"), _ => None } {
            require(card.contains(&format!("Arc length {length} m")), format!("{case} arc readout differs: {card}"))?;
        }
    }
    println!("NVU-06–08 {case} · {} overlay segments · {card}", lines.len());
    Ok(())
}

pub(super) fn telemetry(editor: &mut Editor, stable_id: u64, frame: u64) -> Result<String> {
    let entity = editor.entity(stable_id)?;
    let agent = editor.app.world.get::<NavAgentRuntime3D>(entity).ok_or("missing runtime for Inspector telemetry")?;
    let mut tree = me_ui::UiTree::new();
    let root = crate::nav_panel::build(&mut tree, &editor.app, &editor.state, 440.0, 640.0);
    crate::inspector_nav::build(&mut tree, &editor.app, &editor.state, root, entity);
    let card = labels(&tree, "NavAgentTelemetry");
    let status = agent.last_path_status.map_or_else(|| "—".into(), |status| format!("{status:?}"));
    let destination = agent.destination.map_or_else(|| "—".into(), |position| {
        let [x, y, z] = position.to_array();
        format!("({x:.2}, {y:.2}, {z:.2}) m")
    });
    let poly = agent.current_poly.map_or_else(|| "—".into(), |id| format!("#{id}"));
    let segment_count = agent.waypoints.len().saturating_sub(1);
    let segment = (agent.current_segment + 1).min(segment_count);
    let expected = format!(
        "State · {state:?} Path · {status} Destination · {destination} Speed · {speed:.2} m/s \
         Remaining · {distance:.2} m Segment · {segment}/{segment_count} · Poly {poly}",
        state = agent.state, speed = agent.current_speed, distance = agent.remaining_distance,
    );
    require(card == expected, format!("F{frame} Inspector telemetry differs for agent #{stable_id}\nExpected {expected}\nObserved {card}"))?;
    println!("NVU-11 F{frame} · {card}");
    Ok(card)
}

pub(super) fn paused_clock(editor: &mut Editor, stable_id: u64) -> Result {
    require(editor.state.is_playing && editor.state.is_paused, "Pause button did not pause Play")?;
    let frame = editor.state.play_step_count;
    let telemetry_before = telemetry(editor, stable_id, frame)?;
    let before = ron::to_string(&sample(&mut editor.app.world, frame)?)?;
    let time = |editor: &Editor| {
        let time = editor.app.world.resource::<me_app::Time>();
        (time.frame_count, time.elapsed_seconds, time.fixed_accumulator, time.fixed_steps_this_frame)
    };
    let clock_before = time(editor);
    let now = Instant::now();
    editor.state.play_clock = Some(now);
    for millis in [250, 500] {
        crate::script_debug_ui::advance_clock_frame(&mut editor.state, &mut editor.app, now + Duration::from_millis(millis), |_, app, dt| app.tick(dt));
    }
    require(editor.state.play_clock.is_none() && editor.state.play_step_count == frame && time(editor) == clock_before
        && ron::to_string(&sample(&mut editor.app.world, frame)?)? == before
        && telemetry(editor, stable_id, frame)? == telemetry_before, "500 ms of paused frame clock advanced navigation or changed Inspector telemetry")?;
    println!("NVU-11 · 500 ms desktop frame clock while paused · F{frame} unchanged");
    Ok(())
}

pub(super) fn authored(editor: &mut Editor, id: u64) -> Result<(LocalTransform, NavAgent3D, bool)> {
    let entity = editor.entity(id)?;
    let transform = *editor.app.world.get::<LocalTransform>(entity).ok_or("missing authored transform")?;
    let agent = *editor.app.world.get::<NavAgent3D>(entity).ok_or("missing authored NavAgent3D")?;
    Ok((transform, agent, editor.state.scene_dirty))
}

pub(super) fn restored(editor: &mut Editor, case: &str, id: u64, initial: (LocalTransform, NavAgent3D, bool)) -> Result {
    let entity = editor.entity(id)?;
    require(!editor.state.is_playing && authored(editor, id)? == initial
        && editor.app.world.get::<NavAgentRuntime3D>(entity).is_none()
        && editor.registry().status == NavMeshAssetStatus3D::Ready, format!("{case} Stop did not restore authored pose, parameters, dirty flag and Ready"))?;
    bake_banner(editor, "Ready")?;
    println!("NVU-09/11 {case} · Stop restored authored pose, parameters, dirty flag and Ready");
    Ok(())
}
