use super::{Editor, GUID, MESH, Result, SIDE, replay::bake_banner, require};
use me_scene::{AgentState, NavMeshAssetStatus3D as Asset, NavMeshSurface3D, NavPathStatus3D as Status};
use me_scene::navigation::evidence::{Frame, sample};
use std::{fs, path::Path};

pub(super) fn verify(editor: &mut Editor, output: &Path) -> Result {
    editor.command("Win_Navigation")?;
    let binary = editor.state.project_root.join(MESH);
    let side = editor.state.project_root.join(SIDE);
    let original = fs::read(&binary)?;
    let sidecar = fs::read(&side)?;
    let mut frames = Vec::new();
    for (label, at_step, status) in [
        ("startup-missing", 0, Asset::MissingAsset),
        ("hot-delete", 90, Asset::MissingAsset),
        ("bad-checksum", 0, Asset::CorruptNavMesh),
        ("bad-magic", 0, Asset::UnsupportedVersion),
    ] {
        println!("N5 BEGIN {label}");
        if at_step != 0 {
            editor.command("PlayButton")?;
            for _ in 0..at_step { editor.state.step_play_frame(&mut editor.app); }
        }
        let before = if at_step == 0 { None } else {
            let frame = sample(&mut editor.app.world, at_step)?;
            let [agent] = frame.agents.as_slice() else { return Err("N5 expected a single agent at F90".into()); };
            require(agent.stable_id == 11 && agent.state == AgentState::Moving && agent.velocity != [0.; 3]
                && me_base::Vec3::from_array(agent.position).distance(me_base::Vec3::new(-0.2511, 0., -3.6)) <= 1e-4,
                format!("N5 F90 was not the expected moving sample: {:?}", agent.position))?;
            let position = agent.position;
            frames.push(frame);
            Some(position)
        };
        match status {
            Asset::MissingAsset => fs::remove_file(&binary)?,
            Asset::CorruptNavMesh => { let mut changed = original.clone(); changed[48] ^= 1; fs::write(&binary, changed)?; }
            Asset::UnsupportedVersion => { let mut changed = original.clone(); changed[..8].copy_from_slice(b"MENAVM02"); fs::write(&binary, changed)?; }
            _ => unreachable!(),
        }
        if at_step == 0 { editor.command("PlayButton")?; }
        editor.state.step_play_frame(&mut editor.app);
        let stopped = sample(&mut editor.app.world, at_step + 1)?;
        let [agent] = stopped.agents.as_slice() else { return Err("N5 expected a single stopped agent".into()); };
        require(stopped.asset_status == status && stopped.asset_guid == Some(GUID) && stopped.asset_path == MESH
            && agent.stable_id == 11 && agent.path_status == Some(Status::NavMeshUnavailable) && agent.state == AgentState::Stopped
            && agent.velocity == [0.; 3] && agent.position == before.unwrap_or([-4., 0., 0.]),
            format!("{label} did not stop in place at F{}", at_step + 1))?;
        let stopped_position = agent.position;
        super::feedback::telemetry(editor, 11, at_step + 1)?;
        frames.push(stopped);
        editor.state.step_play_frame(&mut editor.app);
        let surface = editor.entity(3)?;
        let binding = editor.app.world.get::<NavMeshSurface3D>(surface).ok_or("missing bound surface")?.clone();
        require(binding.asset_guid == Some(GUID) && binding.asset_path == MESH && editor.registry().warned_keys.len() == 1,
            format!("{label} lost its binding or failed WARN deduplication"))?;
        require(editor.query([-4., 0., 0.], [4., 0., 0.], Default::default()).status == Status::NavMeshUnavailable, "faulted mesh remained queryable")?;
        editor.command("Win_Navigation")?;
        editor.command("NavTab_PathPreview")?;
        editor.state.nav.enabled = true;
        let mut tree = me_ui::UiTree::new();
        crate::nav_panel::build(&mut tree, &editor.app, &editor.state, 200.0, 640.0);
        require(tree.iter().any(|(_, n)| n.name == "NavPreviewResultCard" && matches!(&n.kind, me_ui::WidgetKind::Label { text, .. } if text.contains("NavMeshUnavailable"))),
            "Path Preview card missing NavMeshUnavailable")?;
        editor.command("NavTab_Bake")?;
        bake_banner(editor, &format!("{status:?}"))?;
        let mut tree = me_ui::UiTree::new();
        crate::nav_panel::build(&mut tree, &editor.app, &editor.state, 200.0, 640.0);
        require(tree.iter().any(|(_, n)| n.name == "NavBakeBtn" && matches!(n.kind, me_ui::WidgetKind::Button { .. }))
            && !tree.iter().any(|(_, n)| n.name == "NavClearBtn" && matches!(n.kind, me_ui::WidgetKind::Button { .. })),
            "Play fault must expose Bake while Clear stays disabled")?;
        let dirty = editor.state.scene_dirty;
        editor.command("NavBakeBtn")?;
        require(editor.state.is_playing && editor.state.play_step_count == at_step + 2 && editor.state.scene_dirty == dirty
            && editor.registry().status == Asset::Ready && fs::read(&side)? == sidecar
            && editor.app.world.get::<NavMeshSurface3D>(surface).is_some_and(|s| s.asset_guid == binding.asset_guid && s.asset_path == binding.asset_path),
            format!("{label} Bake did not restore Ready in the same Play session: {:?}", editor.state.nav.error))?;
        bake_banner(editor, "Ready")?;
        editor.state.step_play_frame(&mut editor.app);
        // On a new navigation revision the first fixed step installs the new
        // path at rest. Only the following step may integrate movement.
        let planned = sample(&mut editor.app.world, at_step + 3)?;
        let [agent] = planned.agents.as_slice() else { return Err("N5 expected a single replanned agent".into()); };
        require(planned.asset_status == Asset::Ready && planned.asset_guid == Some(GUID) && planned.asset_path == MESH
            && agent.stable_id == 11 && agent.state == AgentState::Moving && agent.path_status == Some(Status::Complete)
            && !agent.waypoints.is_empty() && agent.velocity == [0.; 3] && agent.position == stopped_position,
            format!("{label} expected a complete replan at rest, got {:?} {:?} at {:?}, velocity {:?}",
                agent.state, agent.path_status, agent.position, agent.velocity))?;
        editor.state.step_play_frame(&mut editor.app);
        let resumed = sample(&mut editor.app.world, at_step + 4)?;
        let [agent] = resumed.agents.as_slice() else { return Err("N5 expected a single recovered agent".into()); };
        require(agent.stable_id == 11 && agent.state == AgentState::Moving && agent.path_status == Some(Status::Complete)
            && agent.velocity != [0.; 3] && agent.position != stopped_position,
            format!("{label} agent failed to resume one step after replanning"))?;
        println!("N5 END {label}: F{} stopped {:?}, F{} replanned at rest, F{} moving {:?}",
            at_step + 1, stopped_position, at_step + 3, at_step + 4, agent.position);
        super::feedback::telemetry(editor, 11, at_step + 4)?;
        frames.push(resumed);
        editor.command("StopButton")?;
    }
    let named = ["startup-missing", "startup-recovered", "hot-f90", "hot-f91", "hot-recovered", "checksum", "checksum-recovered", "version", "version-recovered"];
    let records: Vec<(&str, Frame)> = named.into_iter().zip(frames).collect();
    me_project::atomic_ron(&std::path::absolute(output.join("editor-n5.ron"))?, &records, true)?;
    Ok(())
}
