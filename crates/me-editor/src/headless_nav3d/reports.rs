use super::{Editor, PACK, Result, SCENE, feedback, replay::bake_banner, require};
use me_base::Vec3;
use me_scene::{AgentState, NavMeshAssetStatus3D as Asset, NavPathStatus3D as Status, NavQueryOptions3D};
use me_scene::navigation::evidence::{Query, Report, SAMPLE_STEPS, sample};
use std::{fs, path::Path};

const AGENT: u64 = 11;
const WEST: [f32; 3] = [-4., 0., 0.];
const ISLAND: [f32; 3] = [16., 0., 0.];
const NARROW: [f32; 3] = [-15., 0., -4.];
const BEYOND: [f32; 3] = [-21., 0., -4.];

pub(super) fn course() -> impl Iterator<Item = (&'static str, Query, Status)> {
    let plain = NavQueryOptions3D::default();
    let partial = NavQueryOptions3D { allow_partial: true, ..plain };
    let beam = NavQueryOptions3D { query_extents: [0.4, 0.5, 0.4], ..plain };
    [
        ("n1", WEST, [4., 0., 0.], plain, Status::Complete),
        ("n2-a", NARROW, BEYOND, plain, Status::Complete),
        ("n2-b", NARROW, BEYOND, plain, Status::Unreachable),
        ("n3-a1", [-45.8, 0., 4.], [-45.8, 2., -3.], plain, Status::Complete),
        ("n3-a2", [-34.2, 0., 4.], [-34.2, 2., -3.], plain, Status::Complete),
        ("n3-b1", [-40., 0., 4.], [-40., 0., -3.], beam, Status::InvalidTarget),
        ("n3-b2", [-40., 0., 4.], [-40., 0., -7.5], plain, Status::Unreachable),
        ("n4-a", WEST, ISLAND, plain, Status::Unreachable),
        ("n4-b1", [4., 0., 0.], ISLAND, partial, Status::Partial),
        ("n4-b2", WEST, ISLAND, partial, Status::Partial),
    ].into_iter().map(|(case, start, goal, options, status)| (case, Query { id: case.to_ascii_uppercase(), start, goal, options }, status))
}

pub(super) fn begin(editor: &mut Editor, output: &Path, case: &str) -> Result<Report> {
    require(editor.state.is_playing, format!("{case} failed to enter Play"))?;
    let queries: Vec<_> = course().filter_map(|(id, query, _)| ((case == "n1" && id != "n2-b") || id == case).then_some(query)).collect();
    me_project::atomic_ron(&std::path::absolute(output.join(format!("{case}-queries.ron")))?, &queries, true)?;
    let dt = editor.app.world.resource::<me_app::Time>().fixed_dt;
    let report = Report::begin(&mut editor.app.world, SCENE.into(), dt, queries)?;
    require(report.frames[0].asset_status == Asset::Ready && report.frames[0].agents.iter().map(|agent| agent.stable_id).eq([AGENT]),
        format!("{case} Play must keep Ready and contain only agent #{AGENT}"))?;
    Ok(report)
}

pub(super) fn step(editor: &mut Editor, report: &mut Report, frame: u64, last: u64) -> Result {
    require(crate::control_actions::handle_unity_command("StepButton", &mut editor.state, &mut editor.app, None)
        && editor.state.is_paused, "Step button did not leave Play paused")?;
    require(editor.state.play_step_count == frame && editor.app.world.resource::<me_app::Time>().fixed_steps_this_frame == 1,
        format!("Editor did not advance exactly one fixed step to F{frame}"))?;
    if frame == last || SAMPLE_STEPS.contains(&frame) {
        let observation = sample(&mut editor.app.world, frame)?;
        require(observation.asset_status == Asset::Ready && observation.agents.iter().map(|agent| agent.stable_id).eq([AGENT]),
            format!("F{frame} Play must keep Ready and contain only agent #{AGENT}"))?;
        report.frames.push(observation);
    }
    if frame == 1 || frame == last || SAMPLE_STEPS.contains(&frame) { feedback::telemetry(editor, AGENT, frame)?; }
    Ok(())
}

pub(super) fn write(output: &Path, case: &str, report: &Report) -> Result {
    me_project::atomic_ron(&std::path::absolute(output.join(format!("editor-{case}.ron")))?, report, true)?;
    Ok(())
}

pub(super) fn variants(editor: &Editor, output: &Path) -> Result {
    let mut failures = Vec::new();
    for (case, query, expected) in course().filter(|(case, _, _)| *case != "n1") {
        if let Err(error) = variant(editor, output, case, query, expected) {
            failures.push(format!("{case}: {error}"));
        }
    }
    require(failures.is_empty(), failures.join(" | "))
}

fn variant(editor: &Editor, output: &Path, case: &str, query: Query, expected: Status) -> Result {
    let Query { start, goal, options, .. } = query;
    let sealed = case == "n2-b";
    let final_frame = if case == "n4-b2" { 300 } else { 190 };
    let source = &editor.state.project_root;
    let project = output.join(format!("project-{case}"));
    require(source.join(PACK).canonicalize()? != project.join(PACK).canonicalize().unwrap_or_default(), "variant must use an isolated project")?;
    crate::headless_canvas::copy_fixture(&source.join(PACK), &project.join(PACK))?;
    fs::copy(source.join(me_project::PROJECT_FILE), project.join(me_project::PROJECT_FILE))?;
    let scene_path = project.join(SCENE);
    let mut scene = me_scene::load_scene_ron(&scene_path)?;
    let door = scene.entities.iter_mut().find(|row| row.stable_id == 24).ok_or("missing door #24")?;
    door.active = sealed;
    let agent = scene.entities.iter_mut().find(|row| row.stable_id == AGENT).ok_or("missing patrol agent")?;
    agent.translation = start;
    let script = agent.scripts.first_mut().ok_or("missing NavGoalDriver script")?;
    script.fields = vec![
        me_script::ScriptFieldEntry { name: "targetPos".into(), value: me_script::ScriptFieldValue::Vec3(goal) },
        me_script::ScriptFieldEntry { name: "allowPartial".into(), value: me_script::ScriptFieldValue::Bool(options.allow_partial) },
    ];
    if options.query_extents != NavQueryOptions3D::default().query_extents {
        let driver = project.join(PACK).join("scripts/NavGoalDriver.js");
        let source = fs::read_to_string(&driver)?;
        let (before, after) = source.split_once("allowPartial: this.allowPartial").ok_or("NavGoalDriver options changed")?;
        fs::write(driver, format!("{before}allowPartial: this.allowPartial, queryExtents: {:?}{after}", options.query_extents))?;
    }
    me_scene::save_scene_ron(&scene_path, &scene)?;
    let mut editor = Editor::open(&project)?;
    editor.command("Win_Navigation")?;
    let side = project.join(super::SIDE);
    if sealed {
        let metadata = fs::read(&side)?;
        require(editor.registry().status == Asset::StaleGeometry, "enabling door #24 must mark the asset stale")?;
        bake_banner(&mut editor, "Baked NavMesh is out of date")?;
        editor.command("NavSceneQuickRebakeBtn")?;
        require(editor.registry().loaded_mesh.as_ref().is_some_and(|mesh| mesh.baked().island_count == 4)
            && fs::read(&side)? == metadata, "sealed bake must produce four islands and preserve sidecar bytes")?;
        bake_banner(&mut editor, "4 islands")?;
        editor.command("SaveSceneBtn")?;
        require(!editor.state.scene_dirty, "failed to persist the variant's baked binding for Player comparison")?;
    }
    editor.command("NavTab_PathPreview")?;
    editor.state.nav.enabled = true;
    editor.state.show_gizmos = true;
    editor.state.scene_is_2d = false;
    editor.state.nav.start = start.into();
    editor.state.nav.goal = goal.into();
    editor.state.nav.options = options;
    if sealed || expected == Status::Partial { feedback::preview(&editor, case, expected)?; }
    let authored = feedback::authored(&mut editor, AGENT)?;
    editor.command("PlayButton")?;
    editor.command("PauseButton")?;
    let owner = editor.entity(AGENT)?;
    let runtime = editor.app.world.get::<me_scene::NavAgentRuntime3D>(owner).ok_or("fixture's active agent has no runtime")?;
    require(runtime.destination == Some(goal.into()) && runtime.last_query_options.allow_partial == options.allow_partial
        && runtime.last_query_options.query_extents == options.query_extents,
        format!("{case} agent #{AGENT} did not receive the authored destination and query options"))?;
    let mut report = begin(&mut editor, output, case)?;
    feedback::paused_clock(&mut editor, AGENT)?;
    for frame in 1..=final_frame { step(&mut editor, &mut report, frame, final_frame)?; }
    write(output, case, &report)?;
    let first = &report.frames[0].agents[0];
    let last = &report.frames.last().ok_or("no sampled frames")?.agents[0];
    let query = &report.queries[0];
    println!("{case} agent #{} F{final_frame} {:?} {:?} velocity {:?}", last.stable_id, last.state, last.position, last.velocity);
    require(first.position == start && first.path_status == Some(expected) && first.waypoints == query.waypoints && query.status == expected,
        format!("{case} Script onAwake route does not match its authored query"))?;
    if matches!(expected, Status::Unreachable | Status::InvalidTarget) {
        require(query.waypoints.is_empty() && report.frames.iter().all(|f| {
            matches!(f.agents.as_slice(), [agent] if agent.stable_id == AGENT && agent.state == AgentState::Stopped
                && agent.path_status == Some(expected) && agent.velocity == [0.; 3] && agent.position == start)
        }), format!("{case} blocked agent must remain Stopped at its start with zero velocity"))?;
        if sealed { require(query.end_poly.is_none(), "N2-B sealed query returned an end polygon")?; }
    } else if case == "n4-b2" {
        let route: Vec<Vec3> = first.waypoints.iter().copied().map(Vec3::from_array).collect();
        let length: f32 = route.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
        let expected = [WEST, [-1.2, 0., -3.2], [-0.8, 0., -3.6], [0.8, 0., -3.6], [7.2, 0., 0.], [9.4, 0., 0.]];
        require(route.len() == expected.len() && route.iter().zip(expected).all(|(actual, point)| actual.distance(Vec3::from_array(point)) <= 1e-5),
            format!("N4-B2 north route or eroded boundary differs: {route:?}"))?;
        require(report.frames.iter().any(|f| f.agents[0].position[2] < -3.5) && last.state == AgentState::Arrived
            && last.velocity == [0.; 3] && Vec3::from_array(last.position).distance(Vec3::X * 9.3) <= 1e-5,
            format!("N4-B2 agent did not follow the north route and halt at the stop margin: {:?}", last.position))?;
        editor.state.step_play_frame(&mut editor.app);
        let locked = sample(&mut editor.app.world, final_frame + 1)?;
        require(matches!(locked.agents.as_slice(), [agent] if agent.stable_id == AGENT && agent.state == AgentState::Arrived
            && agent.position == last.position && agent.velocity == [0.; 3]), "N4-B2 drifted after arrival")?;
        require((length - 15.960768).abs() <= 0.0001, format!("N4-B2 arc {length:.6} m differs from 15.960768 m ± 0.0001 m"))?;
    } else if case == "n4-b1" {
        require(last.state == AgentState::Arrived && last.velocity == [0.; 3]
            && Vec3::from_array(last.position).distance(Vec3::X * 9.3) <= 1e-5, "N4-B1 did not stop at x=9.3 m")?;
    } else {
        require(report.frames.iter().any(|frame| frame.agents[0].velocity != [0.; 3]), format!("{case} complete agent never followed its route"))?;
    }
    editor.command("StopButton")?;
    feedback::restored(&mut editor, case, AGENT, authored)
}

pub(super) fn compare(editor_path: &Path, player_path: &Path) -> Result {
    let load = |path: &Path| -> Result<Report> { Ok(ron::from_str(&fs::read_to_string(path)?)?) };
    let (editor, player) = (load(editor_path)?, load(player_path)?);
    require(editor.schema_version == 1 && player.schema_version == 1 && editor.fixed_dt == player.fixed_dt
        && editor.queries.len() == player.queries.len() && !editor.queries.is_empty()
        && editor.frames.len() == player.frames.len(), "navigation report headers differ")?;
    let point_error = |a, b| Vec3::from_array(a).distance(Vec3::from_array(b));
    let points_equal = |a: &[[f32; 3]], b: &[[f32; 3]]| a.len() == b.len() && a.iter().zip(b).all(|(&a, &b)| point_error(a, b) <= 1e-5);
    for (a, b) in editor.queries.iter().zip(&player.queries) {
        require(a.id == b.id && a.status == b.status && a.start_poly == b.start_poly && a.end_poly == b.end_poly
            && points_equal(&a.waypoints, &b.waypoints), format!("query {} differs", a.id))?;
    }
    require(editor.frames.iter().map(|f| f.fixed_step).take(7).eq(SAMPLE_STEPS), "Editor is missing the seven required frames")?;
    let (mut max_pos, mut max_rot, mut max_remaining) = (0.0_f32, 0.0_f64, 0.0_f32);
    for (a, b) in editor.frames.iter().zip(&player.frames) {
        require(a.fixed_step == b.fixed_step && a.asset_status == b.asset_status && a.asset_guid == b.asset_guid && a.asset_path == b.asset_path
            && a.agents.len() == b.agents.len() && !a.agents.is_empty(), format!("F{} frame context differs", a.fixed_step))?;
        for (left, right) in a.agents.iter().zip(&b.agents) {
            let position = point_error(left.position, right.position);
            let velocity = point_error(left.velocity, right.velocity);
            let remaining = (left.remaining_distance - right.remaining_distance).abs();
            let l = left.rotation.map(f64::from);
            let r = right.rotation.map(f64::from);
            let dot = |a: [f64; 4], b: [f64; 4]| a.into_iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
            let cosine = dot(l, r).abs() / (dot(l, l) * dot(r, r)).sqrt();
            let angle = 2.0 * cosine.clamp(0.0, 1.0).acos();
            require(left.stable_id == right.stable_id && left.state == right.state && left.path_status == right.path_status
                && left.start_poly == right.start_poly && left.end_poly == right.end_poly && points_equal(&left.waypoints, &right.waypoints)
                && position <= 1e-5 && angle <= 1e-4 && velocity <= 1e-5 && remaining <= 1e-5
                && (left.velocity != [0.; 3] || right.velocity == [0.; 3]),
                format!("F{} agent #{} differs (position {position:.8} m, rotation {angle:.8} rad, velocity {velocity:.8} m/s, remaining {remaining:.8} m)", a.fixed_step, left.stable_id))?;
            max_pos = max_pos.max(position);
            max_rot = max_rot.max(angle);
            max_remaining = max_remaining.max(remaining);
        }
    }
    println!("{} queries, {} frames, max position {max_pos:.8} m, max rotation {max_rot:.8} rad, max remaining {max_remaining:.8} m", editor.queries.len(), editor.frames.len());
    Ok(())
}
