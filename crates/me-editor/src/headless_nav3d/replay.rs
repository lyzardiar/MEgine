use super::{Editor, MESH, Result, SIDE, require, views::Capture};
use me_ecs::WorldTransform;
use me_scene::{NavAgentRuntime3D, NavMeshAssetStatus3D as Asset, NavMeshSurface3D, NavPathStatus3D as PathStatus, NavQueryOptions3D, SceneActive, transaction::TransactionLog};
use std::{fs, path::Path};
use winit::keyboard::KeyCode;

pub(super) fn verify(editor: &mut Editor, output: &Path, mut capture: Option<Capture>) -> Result {
    require(editor.registry().status == Asset::Ready, "fixture's committed navigation asset is not Ready")?;
    let original_binary = fs::read(editor.state.project_root.join(MESH))?;
    let original_meta = fs::read(editor.state.project_root.join(SIDE))?;
    let root = editor.state.project_root.clone();
    let mut failures = Vec::new();
    let mut section = |name: &str, editor: &mut Editor, result: Result| -> Result {
        if let Err(error) = result {
            eprintln!("{name}: {error}");
            failures.push(format!("{name}: {error}"));
            fs::write(root.join(MESH), &original_binary)?;
            *editor = Editor::open(&root)?;
        }
        Ok(())
    };
    let result = authoring(editor);
    section("Authoring", editor, result)?;
    let result = paths(editor);
    section("Paths", editor, result)?;
    if let Some(capture) = &mut capture {
        let result = capture.verify(editor, output);
        section("Viewport isolation", editor, result)?;
    }
    let result = play(editor, output, capture.as_mut());
    section("Play", editor, result)?;
    let result = partial_play(editor);
    section("Partial path Play", editor, result)?;
    let result = faults(editor);
    section("Asset faults", editor, result)?;
    fs::write(root.join(MESH), original_binary)?;
    require(fs::read(root.join(SIDE))? == original_meta, "rebake changed the fixture's original sidecar bytes")?;
    require(failures.is_empty(), failures.join(" | "))
}

fn authoring(editor: &mut Editor) -> Result {
    editor.command("Win_Navigation")?;
    require(editor.state.dock.is_tab_active("ai_navigation"), "Navigation dock did not activate")?;
    bake_banner(editor, "Ready")?;
    let surface = editor.entity(3)?;
    let initial = editor.app.world.get::<NavMeshSurface3D>(surface).unwrap().clone();
    let depth = |editor: &Editor| editor.app.world.resource::<TransactionLog>().undo_len();
    let before = depth(editor);
    editor.command("NavField_MaxSlope")?;
    for key in [KeyCode::KeyQ, KeyCode::KeyW, KeyCode::KeyE, KeyCode::KeyR, KeyCode::KeyT, KeyCode::KeyF, KeyCode::Delete] {
        require(crate::nav_actions::key(&mut editor.state, &mut editor.app, key, false), format!("{key:?} reached Scene while editing"))?;
    }
    editor.state.numeric_draft = "86".into();
    crate::nav_actions::finish_field(&mut editor.state, &mut editor.app, true);
    require(editor.state.nav.error_field.as_deref() == Some("NavField_MaxSlope") && depth(editor) == before, "invalid slope created a transaction or lost field feedback")?;
    edit(editor, "NavField_StepHeight", "2.0")?;
    require(editor.state.nav.error_field.as_deref() == Some("NavField_StepHeight") && depth(editor) == before, "invalid step height created a transaction or lost field feedback")?;
    edit(editor, "NavField_MaxSlope", "40")?;
    require(depth(editor) == before + 1, "editing a field must make exactly one transaction")?;
    bake_banner(editor, "Baked NavMesh")?;
    editor.state.undo(&mut editor.app);
    require(editor.app.world.get::<NavMeshSurface3D>(surface).unwrap().settings == initial.settings, "Undo did not restore the edited settings")?;
    editor.state.redo(&mut editor.app);
    require(editor.app.world.get::<NavMeshSurface3D>(surface).unwrap().settings.max_slope_deg == 40.0, "Redo did not restore the edited slope")?;
    editor.state.undo(&mut editor.app);
    editor.command("NavClearBtn")?;
    require(depth(editor) == before + 1 && editor.app.world.get::<NavMeshSurface3D>(surface).unwrap().asset_guid.is_none(), "Clear did not make a single binding transaction")?;
    bake_banner(editor, "No NavMesh baked")?;
    editor.state.undo(&mut editor.app);
    require(editor.app.world.get::<NavMeshSurface3D>(surface).unwrap().asset_guid == initial.asset_guid, "Undo Clear lost the GUID")?;
    editor.state.redo(&mut editor.app);
    require(editor.app.world.get::<NavMeshSurface3D>(surface).unwrap().asset_guid.is_none(), "Redo Clear did not clear the binding")?;
    editor.state.undo(&mut editor.app);
    editor.command("NavBoundsOverrideToggle")?;
    edit(editor, "NavField_BoundsMin_X", "-409.6")?;
    require(crate::nav_actions::estimate(&editor.app, &editor.state, surface).is_some_and(|grid| grid.exceeds_limit()), "oversize bounds did not trip the voxel limit")?;
    editor.command("NavBakeBtn")?;
    require(editor.state.nav.error.as_deref().is_some_and(|error| error.contains("2048")), "oversize bake did not report its limit")?;
    editor.state.undo(&mut editor.app);
    editor.state.undo(&mut editor.app);
    editor.refresh();
    require(editor.registry().status == Asset::Ready, "authoring Undo did not return the registry to Ready")?;
    editor.state.nav.enabled = true;
    for tab in [crate::nav_panel::Tab::Bake, crate::nav_panel::Tab::Object, crate::nav_panel::Tab::PathPreview] {
        editor.state.nav.tab = tab;
        let mut tree = me_ui::UiTree::new();
        let panel = crate::nav_panel::build(&mut tree, &editor.app, &editor.state, 200.0, 640.0);
        tree.set_root(panel);
        tree.compute_layout(200.0, 640.0);
        let buttons: Vec<_> = tree.iter().filter(|(_, n)| matches!(n.kind, me_ui::WidgetKind::Button { .. })).collect();
        require(!buttons.is_empty(), format!("{tab:?} did not build any controls"))?;
        for (index, (_, node)) in buttons.iter().enumerate() {
            let rect = node.computed_rect;
            require(rect.width >= 20.0 && rect.x >= -0.1 && rect.x + rect.width <= 200.1, format!("200 px {tab:?}: {} out of bounds ({rect:?})", node.name))?;
            for (_, other) in &buttons[..index] {
                let b = other.computed_rect;
                require(rect.x + rect.width <= b.x + 0.1 || b.x + b.width <= rect.x + 0.1 || rect.y + rect.height <= b.y + 0.1 || b.y + b.height <= rect.y + 0.1,
                    format!("200 px {tab:?}: {} overlaps {}", node.name, other.name))?;
            }
        }
    }
    println!("NVU-02/03/12 · Navigation commands, single Undo/Redo, field and grid errors, focus and 200 px geometry");
    let door = editor.entity(24)?;
    editor.state.selected = Some(door);
    editor.command("NavTab_Object")?;
    let mut tree = me_ui::UiTree::new();
    crate::nav_panel::build(&mut tree, &editor.app, &editor.state, 200.0, 640.0);
    require(tree.iter().any(|(_, n)| n.name.starts_with("NavObjHierarchy") && matches!(&n.kind, me_ui::WidgetKind::Label { text, .. } if text.contains("inactive"))), "Object failed to diagnose an inactive source")?;
    editor.state.selected = None;
    Ok(())
}

fn edit(editor: &mut Editor, id: &str, value: &str) -> Result {
    editor.command(id)?;
    editor.state.numeric_draft = value.into();
    require(crate::nav_actions::finish_field(&mut editor.state, &mut editor.app, true), format!("field {id} failed to commit"))?;
    editor.refresh();
    Ok(())
}

fn paths(editor: &mut Editor) -> Result {
    let default = NavQueryOptions3D::default();
    let arc = |path: &me_scene::NavPathResult3D| path.waypoints.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
    let n1 = editor.query([-4., 0., 0.], [4., 0., 0.], default);
    let n2 = editor.query([-15., 0., -4.], [-21., 0., -4.], default);
    let expected_n2 = [
        [-15., 0., -4.], [-17., 0., 3.4], [-17.4, 0., 3.8],
        [-18.6, 0., 3.8], [-19., 0., 3.4], [-21., 0., -4.],
    ];
    let south_route = n2.waypoints.len() == expected_n2.len() && n2.waypoints.iter().zip(expected_n2)
        .all(|(actual, expected)| actual.abs_diff_eq(me_base::Vec3::from_array(expected), 1e-4));
    let north_gap = editor.query([-18., 0., -4.], [-21., 0., -4.], NavQueryOptions3D { query_extents: [0.03, 0.05, 0.03], ..default });
    let ramp = editor.query([-45.8, 0., 4.], [-45.8, 2., -3.], default);
    let steep = editor.query([-34.2, 0., 4.], [-34.2, 2., -3.], default);
    let beam = editor.query([-40., 0., 4.], [-40., 0., -3.], NavQueryOptions3D { query_extents: [0.4, 0.5, 0.4], ..default });
    let yard = editor.query([-40., 0., 4.], [-40., 0., -7.5], default);
    let island = editor.query([-4., 0., 0.], [16., 0., 0.], default);
    let partial = editor.query([-4., 0., 0.], [16., 0., 0.], NavQueryOptions3D { allow_partial: true, ..default });
    println!("N1 {:.6} m · N2-A {:.6} m · N3 {:?}/{:?}/{:?}/{:?} · N4 {:?}/{:?}", arc(&n1), arc(&n2), ramp.status, steep.status, beam.status, yard.status, island.status, partial.status);
    println!("N2-A northern gap {:?} · southern crossing and corners: {:.4?}", north_gap.status, n2.waypoints);
    println!("N3-A1 {:.6} m · slope profile {:.4?} · N3-A2 bypass {:.6} m", arc(&ramp), ramp.waypoints, arc(&steep));
    let slope_at_one = ramp.waypoints.windows(2).find_map(|pair| {
        let (a, b) = (pair[0], pair[1]);
        (a.z >= 1.0 && b.z <= 1.0 && a.z > b.z).then(|| a.y + (b.y - a.y) * ((a.z - 1.0) / (a.z - b.z)))
    });
    let slope_foot = ramp.waypoints.iter().any(|p| (2.5999..=2.8001).contains(&p.z) && (-1e-4..=0.10).contains(&p.y));
    let slope_crest = ramp.waypoints.iter().any(|p| (-1.0001..=-0.7999).contains(&p.z) && (p.y - 2.0).abs() <= 1e-4);
    let assertions = [
        (n1.status == PathStatus::Complete && (arc(&n1) - 11.235488).abs() < 0.001, "N1 north route differs"),
        (n2.status == PathStatus::Complete && south_route && north_gap.status == PathStatus::InvalidStart
            && (arc(&n2) - 17.662385).abs() < 0.001, "N2-A south route or north gap differs"),
        (ramp.status == PathStatus::Complete && ramp.waypoints.iter().all(|p| (p.x + 45.8).abs() <= 1e-4)
            && slope_foot && slope_crest && slope_at_one.is_some_and(|y| (y - 1.0).abs() <= 0.15)
            && ramp.waypoints.windows(2).all(|p| p[0].y <= p[1].y) && ramp.waypoints.last().is_some_and(|p| (p.y - 2.0).abs() <= 1e-4), "N3-A1 slope path differs"),
        (steep.status == PathStatus::Complete && arc(&steep) >= 24.50 && steep.waypoints.iter().any(|p| p.x <= -44.2), "N3-A2 bypass differs"),
        (beam.status == PathStatus::InvalidTarget && yard.status == PathStatus::Unreachable, "N3-B invalid target or unreachable check failed"),
        (island.status == PathStatus::Unreachable && partial.status == PathStatus::Partial && partial.waypoints.last().is_some_and(|p| (p.x - 9.4).abs() <= 1e-4), "N4 island or partial path differs"),
    ];
    let mut failures: Vec<_> = assertions.into_iter().filter_map(|(ok, message)| (!ok).then_some(message.to_owned())).collect();
    if let Err(error) = preview(editor) { failures.push(error.to_string()); }
    let door = editor.entity(24)?;
    editor.app.world.entity_mut(door).insert(SceneActive(true));
    let sealed = (|| {
        editor.refresh();
        require(editor.registry().status == Asset::StaleGeometry, "N2-B door activation must mark the asset stale")?;
        editor.command("NavSceneQuickRebakeBtn")?;
        let sealed_islands = editor.registry().loaded_mesh.as_ref().map(|mesh| mesh.baked().island_count);
        let sealed_path = editor.query([-15., 0., -4.], [-21., 0., -4.], default);
        println!("N2-B sealed islands {sealed_islands:?} · {:?} · {} waypoints", sealed_path.status, sealed_path.waypoints.len());
        require(sealed_islands == Some(4), "N2-B closed door did not produce four islands")?;
        require(sealed_path.status == PathStatus::Unreachable && sealed_path.waypoints.is_empty(), "N2-B closed door was traversable")
    })();
    editor.app.world.entity_mut(door).insert(SceneActive(false));
    editor.bake()?;
    if let Err(error) = sealed { failures.push(error.to_string()); }
    require(failures.is_empty(), failures.join(" | "))
}

fn preview(editor: &mut Editor) -> Result {
    use me_base::Vec3;
    editor.command("Win_Navigation")?;
    editor.command("NavTab_PathPreview")?;
    editor.state.nav.enabled = true;
    editor.state.show_gizmos = true;
    editor.state.scene_is_2d = false;
    let rect = me_ui::UiRect { x: 0., y: 0., width: 880., height: 640. };
    let ground = Vec3::new(-3., 0., 3.2);
    editor.state.cam_target = ground;
    editor.state.cam_pitch = -0.55;
    require(crate::nav_actions::pick(&mut editor.state, &mut editor.app, [440., 320.], rect, true, false, None)
        && editor.state.nav.start.distance(ground) < 0.01, "Shift+click did not pick the static ground")?;
    require(crate::nav_actions::pick(&mut editor.state, &mut editor.app, [440., 320.], rect, false, true, None)
        && editor.state.nav.goal.distance(ground) < 0.01, "Ctrl+click did not pick the target")?;
    for (start, goal, allow_partial, expected) in [
        ([-4., 0., 0.], [4., 0., 0.], false, PathStatus::Complete),
        ([-4., 0., 0.], [16., 0., 0.], false, PathStatus::Unreachable),
        ([-4., 0., 0.], [16., 0., 0.], true, PathStatus::Partial),
        ([-4., 50., 0.], [4., 0., 0.], false, PathStatus::InvalidStart),
        ([-4., 0., 0.], [4., 50., 0.], false, PathStatus::InvalidTarget),
    ] {
        editor.state.nav.start = start.into();
        editor.state.nav.goal = goal.into();
        editor.state.nav.options.allow_partial = allow_partial;
        let path = crate::nav_actions::overlays(&editor.app, &editor.state).1.and_then(|gizmo| gizmo.path);
        require(path.is_some_and(|path| path.result.status == expected), format!("Scene preview descriptor missing {expected:?}"))?;
        let mut tree = me_ui::UiTree::new();
        crate::nav_panel::build(&mut tree, &editor.app, &editor.state, 200.0, 640.0);
        require(tree.iter().any(|(_, n)| n.name == "NavPreviewResultCard" && matches!(&n.kind, me_ui::WidgetKind::Label { text, .. } if text.contains(&format!("{expected:?}")))), format!("Path Preview card missing {expected:?}"))?;
    }
    editor.state.nav.start = -Vec3::X * 4.0;
    editor.state.nav.goal = Vec3::X * 4.0;
    editor.state.nav.options.allow_partial = false;
    Ok(())
}

fn partial_play(editor: &mut Editor) -> Result {
    let agent = editor.entity(11)?;
    let original = editor.app.world.get::<me_ecs::LocalTransform>(agent).unwrap().translation;
    editor.app.world.get_mut::<me_ecs::LocalTransform>(agent).unwrap().translation = [4.0, 0.0, 0.0];
    editor.refresh();
    require(editor.registry().status == Asset::Ready, "moving the non-static agent marked navigation stale")?;
    editor.command("PlayButton")?;
    let agent = editor.entity(11)?;
    me_scene::set_agent_destination_3d(&mut editor.app.world, agent, me_base::Vec3::X * 16.0, NavQueryOptions3D { allow_partial: true, ..Default::default() });
    for _ in 0..100 { editor.state.step_play_frame(&mut editor.app); }
    let runtime = editor.app.world.get::<NavAgentRuntime3D>(agent).ok_or("N4 agent runtime missing")?;
    let position = editor.app.world.get::<WorldTransform>(agent).unwrap().translation();
    println!("N4-B1 · {position:.6?} · {:?} · {:.6} m/s", runtime.state, runtime.current_speed);
    require(runtime.last_path_status == Some(PathStatus::Partial) && runtime.current_speed == 0.0
        && position.distance(me_base::Vec3::X * 9.3) <= 1e-4, "N4 partial agent did not halt at X=9.3 m")?;
    editor.command("StopButton")?;
    let agent = editor.entity(11)?;
    editor.app.world.get_mut::<me_ecs::LocalTransform>(agent).unwrap().translation = original;
    editor.refresh();
    Ok(())
}

fn play(editor: &mut Editor, output: &Path, mut capture: Option<&mut Capture>) -> Result {
    let agent = editor.entity(11)?;
    let start = editor.app.world.get::<WorldTransform>(agent).unwrap().translation();
    let dirty = editor.state.scene_dirty;
    editor.command("PlayButton")?;
    require(editor.state.is_playing, "Play failed to enter runtime")?;
    editor.command("PauseButton")?;
    let mut report = String::new();
    let mut probe_failures = Vec::new();
    for frame in 0..=190 {
        if frame != 0 { editor.state.step_play_frame(&mut editor.app); }
        if matches!(frame, 0 | 30 | 60 | 90 | 150 | 183 | 190) {
            let agent = editor.entity(11)?;
            let position = editor.app.world.get::<WorldTransform>(agent).unwrap().translation();
            let runtime = editor.app.world.get::<NavAgentRuntime3D>(agent).ok_or("agent runtime missing in Play")?;
            let line = format!("N1 F{frame} · {position:.6?} · {:?} · {:.6} m/s · {:.6} m remaining", runtime.state, runtime.current_speed, runtime.remaining_distance);
            println!("{line}");
            report.push_str(&line);
            report.push('\n');
            if let Some(capture) = &mut capture && let Err(error) = capture.game_sample(editor, output, frame) { probe_failures.push(error.to_string()); }
        }
    }
    fs::write(output.join("editor-nav-state.txt"), report)?;
    let agent = editor.entity(11)?;
    let runtime = editor.app.world.get::<NavAgentRuntime3D>(agent).ok_or("agent runtime missing at F190")?;
    require(runtime.state == me_nav::AgentState::Arrived, "N1 agent did not arrive by F190")?;
    editor.command("StopButton")?;
    let agent = editor.entity(11)?;
    require(!editor.state.is_playing && editor.state.scene_dirty == dirty && editor.app.world.get::<WorldTransform>(agent).unwrap().translation() == start
        && editor.registry().status == Asset::Ready, "Stop did not restore the transform, dirty flag and Ready status")?;
    require(probe_failures.is_empty(), probe_failures.join(" | "))
}

fn faults(editor: &mut Editor) -> Result {
    editor.command("Win_Navigation")?;
    editor.command("NavTab_PathPreview")?;
    if !editor.state.nav.enabled { editor.command("NavPreviewEnableToggle")?; }
    let binary = editor.state.project_root.join(MESH);
    let bytes = fs::read(&binary)?;
    editor.command("PlayButton")?;
    for _ in 0..90 { editor.state.step_play_frame(&mut editor.app); }
    let agent = editor.entity(11)?;
    let before = editor.app.world.get::<WorldTransform>(agent).unwrap().translation();
    fs::remove_file(&binary)?;
    editor.state.step_play_frame(&mut editor.app);
    let runtime = editor.app.world.get::<NavAgentRuntime3D>(agent).ok_or("agent runtime missing at F91")?;
    require(runtime.last_path_status == Some(PathStatus::NavMeshUnavailable) && runtime.current_speed == 0.0
        && editor.app.world.get::<WorldTransform>(agent).unwrap().translation() == before, "N5 F91 hot deletion did not stop the agent in place")?;
    editor.command("StopButton")?;
    fs::write(&binary, &bytes)?;
    for fault in [Asset::MissingAsset, Asset::CorruptNavMesh, Asset::UnsupportedVersion] {
        match fault {
            Asset::MissingAsset => fs::remove_file(&binary)?,
            Asset::CorruptNavMesh => { let mut changed = bytes.clone(); changed[48] ^= 1; fs::write(&binary, changed)?; }
            Asset::UnsupportedVersion => { let mut changed = bytes.clone(); changed[..8].copy_from_slice(b"MENAVM02"); fs::write(&binary, changed)?; }
            _ => unreachable!(),
        }
        editor.refresh();
        require(editor.registry().status == fault, format!("N5 expected {fault:?}, got {:?}", editor.registry().status))?;
        bake_banner(editor, &format!("{fault:?}"))?;
        require(editor.query([-4., 0., 0.], [4., 0., 0.], Default::default()).status == PathStatus::NavMeshUnavailable, "N5 invalid asset remained queryable")?;
        let mut tree = me_ui::UiTree::new();
        crate::nav_panel::build(&mut tree, &editor.app, &editor.state, 200.0, 640.0);
        require(tree.iter().any(|(_, n)| n.name == "NavPreviewResultCard" && matches!(&n.kind, me_ui::WidgetKind::Label { text, .. } if text.contains("NavMeshUnavailable"))), "N5 Path Preview card missing NavMeshUnavailable")?;
        editor.command("NavBakeBtn")?;
        require(editor.registry().status == Asset::Ready, format!("N5 Bake did not repair {fault:?}"))?;
        bake_banner(editor, "Ready")?;
    }
    Ok(())
}

fn bake_banner(editor: &mut Editor, expected: &str) -> Result {
    let tab = std::mem::replace(&mut editor.state.nav.tab, crate::nav_panel::Tab::Bake);
    let mut tree = me_ui::UiTree::new();
    crate::nav_panel::build(&mut tree, &editor.app, &editor.state, 200.0, 640.0);
    editor.state.nav.tab = tab;
    require(tree.iter().any(|(_, node)| node.name.starts_with("NavStatusBanner")
        && matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text.contains(expected))), format!("Bake banner missing {expected}"))
}
