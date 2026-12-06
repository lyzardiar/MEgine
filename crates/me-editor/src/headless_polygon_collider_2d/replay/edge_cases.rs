use super::*;
use me_physics::edge2d::EdgeError;

const H: [[f32; 2]; 3] = [[0., 0.], [2., 0.], [4., 0.]];
const MOVED: [[f32; 2]; 3] = [[-1., 0.], [2., 0.], [4., 0.]];
const CTRL: ModifiersState = ModifiersState::CONTROL;
const NO_MODS: ModifiersState = ModifiersState::empty();

pub(crate) fn run_edge_author_cases(output: &Path, filter: Option<&str>, capture: bool) -> Vec<Value> {
    let mut rows = Vec::new();
    for (id, layout, size) in [("EC-07", "wide", super::super::MAIN), ("EC-07", "200px", super::super::NARROW),
        ("EC-08.play-stop", "wide", super::super::MAIN)] {
        if !filter.is_none_or(|filter| id == filter || id.starts_with(&format!("{filter}."))) { continue; }
        let folder = output.join(format!("{id}-{layout}"));
        let project = folder.join("project");
        let mut steps = Vec::new();
        let mut fixtures = json!({});
        let result = (|| -> Result {
            let assets = project.join("assets");
            std::fs::create_dir_all(&assets).map_err(super::super::io)?;
            let max: Vec<_> = (0..64).map(|i| [i as f32 / 16., 0.]).collect();
            for (name, points, scale) in [("edge", H.as_slice(), 1.), ("other", H.as_slice(), 1.),
                ("minimum", &H[..2], 1.), ("maximum", max.as_slice(), 1.), ("flat", H.as_slice(), 0.)] {
                let fixture = super::super::fixture_ron_for_shape(name, points, scale, "Edge");
                std::fs::write(assets.join(format!("{name}.mscene.ron")), &fixture).map_err(super::super::io)?;
                fixtures[name] = json!(blake3::hash(fixture.as_bytes()).to_hex().as_str());
            }
            let mut editor = Editor::new(&project, &folder, size, capture)?;
            if layout == "200px" { editor.inspector_width = Some(200.); }
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if id == "EC-07" { author(&mut editor).and_then(|()| cancel(&mut editor)) } else { play_stop(&mut editor) }
            }));
            steps = editor.steps;
            result.unwrap_or_else(|panic| Err(panic.downcast_ref::<String>().cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).into())).unwrap_or_else(|| "Edge author replay panicked".into())))
        })();
        rows.push(json!({"case": id, "host": "editor", "layout": layout, "size": size, "capture": capture,
            "artifact_path": folder, "fixture_blake3": fixtures, "ok": result.is_ok(), "error": result.err(), "steps": steps}));
    }
    rows
}

pub(super) fn error_record(error: EdgeError) -> Value {
    let (code, indices) = match error {
        EdgeError::PointCount(count) => ("point_count", json!({"count": count})),
        EdgeError::NonFinite(index) => ("non_finite", json!({"vertex": index})),
        EdgeError::ShortSegment(index) => ("short_segment", json!({"segment": index})),
        EdgeError::DuplicatePoint(a, b) => ("duplicate_point", json!({"vertices": [a, b]})),
        EdgeError::AdjacentOverlap(a, b) => ("adjacent_overlap", json!({"segments": [a, b]})),
        EdgeError::NonAdjacentIntersection(a, b) => ("non_adjacent_intersection", json!({"segments": [a, b]})),
    };
    json!({"code": code, "indices": indices})
}

fn start(editor: &mut Editor, index: usize, local: [f32; 2]) -> Result {
    if !editor.view().active { editor.click(EDIT_VERTICES)?; }
    editor.hover_handle(Handle::Vertex(index), local)?;
    editor.edge(ElementState::Pressed);
    let view = editor.view();
    require(view.captured && view.selected == Some(index), || format!("vertex {index} did not capture the Scene pointer"))
}

fn uncaptured(observation: &Observation) -> Result {
    require(!observation.view.captured && observation.view.draft.is_none(), || "Scene still holds an author draft".into())
}

fn author(editor: &mut Editor) -> Result {
    editor.fresh("edge")?;
    editor.click(EDIT_VERTICES)?;
    let base = editor.record("normal", true)?;
    base.author.expect(&H, false, 0, 0)?;
    let handles: Vec<_> = base.view.projected.iter().map(|(id, _)| *id).collect();
    require(handles == [Handle::Vertex(0), Handle::Vertex(1), Handle::Vertex(2), Handle::Midpoint(0), Handle::Midpoint(1)],
        || format!("expected only open-chain handles, got {handles:?}"))?;
    let tree = editor.tree();
    let inspector = workspace::find_rect(&tree, "InspectorBody").ok_or("missing Inspector body")?;
    editor.steps.last_mut().unwrap()["inspector_width"] = json!(inspector.width);
    if let Some(limit) = editor.inspector_width {
        require(inspector.width <= limit + 1., || format!("expected narrow Inspector at {limit} px, got {}", inspector.width))?;
    }
    let outline = tree.iter().filter(|(_, node)| node.name == "scene_view::polygon_outline").count();
    require(outline == 2, || format!("expected exactly two visible chain segments, got {outline}"))?;
    let endpoints: Vec<_> = tree.iter().filter(|(_, node)| node.name == "scene_view::polygon_edge_endpoint").collect();
    require(!endpoints.is_empty() && endpoints.iter().all(|(_, node)| node.style.hit_test_transparent),
        || "endpoint decorations intercept Scene input".into())?;
    for index in [0, 2] {
        let handle = Handle::Vertex(index);
        editor.hover_handle(handle, H[index])?;
        let observation = editor.record(&format!("endpoint-{index}-hover"), true)?;
        require(observation.view.hovered == Some(handle) && observation.view.hit == Some(handle), || format!("endpoint {index} did not hover via Scene"))?;
    }
    start(editor, 0, H[0])?;
    for (label, x) in [("move-first", -0.5), ("move-last", -1.)] {
        editor.move_local([x, 0.])?;
        let step = editor.record(label, x == -1.)?;
        require(step.author == base.author && step.view.captured, || "Scene motion changed the saved component, dirty state, or history".into())?;
        same_points(step.view.draft.as_deref().ok_or("missing drag draft")?, &[[x, 0.], H[1], H[2]])?;
    }
    editor.edge(ElementState::Released);
    editor.record("release", true)?.author.expect(&MOVED, true, 1, 0)?;
    editor.key(KeyCode::KeyZ, CTRL);
    editor.record("undo", false)?.author.expect(&H, true, 0, 1)?;
    editor.key(KeyCode::KeyY, CTRL);
    editor.record("redo", false)?.author.expect(&MOVED, true, 1, 0)?;
    editor.save();
    let baseline = editor.record("saved-before-invalid", false)?;
    baseline.author.expect(&MOVED, false, 1, 0)?;
    start(editor, 0, MOVED[0])?;
    editor.move_local(H[1])?;
    editor.record("invalid-draft", true)?;
    editor.edge(ElementState::Released);
    let rejected = editor.record("invalid-release", true)?;
    uncaptured(&rejected)?;
    require(rejected.author == baseline.author && rejected.view.error == Some(VertexError::Edge(EdgeError::ShortSegment(0)))
        && rejected.view.rejected_outline.is_some(), || "invalid release failed to restore the author state or report segment 0".into())?;
    require(rejected.view.inspector_text.join(" ").contains("Segment 0 is too short"),
        || "Inspector omitted the rejected segment diagnosis".into())?;
    let rejected_tree = editor.tree();
    require(rejected_tree.iter().filter(|(_, node)| node.name.starts_with("P2PolygonStatus::")).all(|(_, node)| {
        let bounds = node.computed_rect;
        bounds.x + bounds.width <= inspector.x + inspector.width + 1.
    }), || "vertex diagnostic extends outside the Inspector".into())?;

    editor.hover_handle(Handle::Midpoint(1), [3., 0.])?;
    editor.edge(ElementState::Pressed);
    editor.edge(ElementState::Released);
    let inserted = [MOVED[0], H[1], [3., 0.], H[2]];
    editor.record("insert-last-segment", true)?.author.expect(&inserted, true, 2, 0)?;
    editor.key(KeyCode::KeyZ, CTRL);
    editor.record("insert-undo", false)?.author.expect(&MOVED, true, 1, 1)?;
    editor.key(KeyCode::KeyY, CTRL);
    editor.record("insert-redo", false)?.author.expect(&inserted, true, 2, 0)?;
    start(editor, 3, H[2])?;
    editor.edge(ElementState::Released);
    editor.key(KeyCode::Delete, NO_MODS);
    editor.record("delete-endpoint", true)?.author.expect(&inserted[..3], true, 3, 0)?;
    editor.key(KeyCode::KeyZ, CTRL);
    editor.record("delete-undo", false)?.author.expect(&inserted, true, 2, 1)?;
    editor.key(KeyCode::KeyY, CTRL);
    editor.record("delete-redo", false)?.author.expect(&inserted[..3], true, 3, 0)?;

    editor.fresh("minimum")?;
    start(editor, 1, H[1])?;
    editor.edge(ElementState::Released);
    editor.key(KeyCode::Delete, NO_MODS);
    editor.record("two-point-minimum", true)?.author.expect(&H[..2], false, 0, 0)?;
    require(editor.state.status_message == "Minimum 2 vertices", || "two-point deletion omitted minimum feedback".into())?;
    editor.fresh("maximum")?;
    editor.click(EDIT_VERTICES)?;
    let maximum = editor.record("64-point-maximum", false)?;
    require(maximum.author.points().len() == 64 && maximum.view.projected.iter().all(|(handle, _)| matches!(handle, Handle::Vertex(_))),
        || "64 points still allow insertion".into())?;
    editor.fresh("flat")?;
    editor.click(EDIT_VERTICES)?;
    let flat = editor.record("degenerate", true)?;
    require(flat.view.degenerate && flat.view.projected.is_empty(), || "degenerate mapping exposes edit handles".into())
}

fn cancel(editor: &mut Editor) -> Result {
    for transition in ["escape", "focus-lost", "selection", "scene", "external", "undo", "redo", "play"] {
        editor.fresh("other")?;
        if matches!(transition, "undo" | "redo") {
            start(editor, 0, H[0])?;
            editor.move_local(MOVED[0])?;
            editor.edge(ElementState::Released);
            require(editor.author()?.undo == 1, || "history cancellation setup did not edit the edge".into())?;
            if transition == "redo" { editor.key(KeyCode::KeyZ, CTRL); }
        }
        let before = editor.author()?;
        start(editor, 2, H[2])?;
        editor.move_local([5., 0.])?;
        require(editor.record(&format!("{transition}-held"), false)?.view.captured, || format!("{transition}: missing held draft"))?;
        match transition {
            "escape" => editor.key(KeyCode::Escape, NO_MODS),
            "focus-lost" => editor.blur(),
            "selection" => {
                let entity = editor.entity(OTHER_ID)?;
                crate::state::audio::actions::select(&mut editor.state, &mut editor.app, Some(entity), crate::state::FocusPanel::Hierarchy);
                editor.event = json!({"kind": "selection", "stable_id": OTHER_ID});
            }
            "scene" => editor.open("minimum")?,
            "external" => {
                let entity = editor.entity(POLYGON_ID)?;
                let external = Collider2D { friction: 0.625, ..before.collider.clone() };
                crate::canvas_ops::edit_components(&mut editor.state, &mut editor.app, entity, "External friction edit",
                    [me_scene::transaction::CanvasComponentEdit::Collider2D(Some(external))]);
                editor.event = json!({"kind": "external_component_transaction", "friction": 0.625});
            }
            "undo" => editor.key(KeyCode::KeyZ, CTRL),
            "redo" => editor.key(KeyCode::KeyY, CTRL),
            "play" => editor.key(KeyCode::KeyP, CTRL),
            _ => unreachable!(),
        }
        let canceled = editor.record(&format!("{transition}-cancelled"), false)?;
        uncaptured(&canceled)?;
        match transition {
            "scene" => canceled.author.expect(&H[..2], false, 0, 0)?,
            "external" => {
                canceled.author.expect(&H, true, 1, 0)?;
                require(canceled.author.collider.friction == 0.625, || "external component change was lost".into())?;
            }
            "undo" => canceled.author.expect(&H, true, 0, 1)?,
            "redo" => canceled.author.expect(&MOVED, true, 1, 0)?,
            _ => require(canceled.author == before, || format!("{transition}: cancellation changed the component or history"))?,
        }
        editor.edge(ElementState::Released);
        let late = editor.record(&format!("{transition}-late-release"), false)?;
        require(late.author == canceled.author, || format!("{transition}: late release committed a canceled draft"))?;
        if editor.state.is_playing { editor.key(KeyCode::KeyP, CTRL); }
    }
    Ok(())
}

fn ray(editor: &mut Editor, expected: bool) -> Result {
    let entity = editor.entity(POLYGON_ID)?;
    let sample = editor.physics([-0.5, 1.], [-0.5, 0.], 2.)?;
    require(sample.fixed_step == 0 && if expected {
        sample.rays[0].len() == 1 && sample.rays[0][0].entity == entity && (sample.rays[0][0].toi - 1.).abs() <= EPS
    } else { sample.rays[0].is_empty() }, || format!("unexpected F0 edge ray: {:?}", sample.rays[0]))
}

fn play_stop(editor: &mut Editor) -> Result {
    editor.fresh("edge")?;
    start(editor, 0, H[0])?;
    editor.move_local(MOVED[0])?;
    editor.edge(ElementState::Released);
    editor.key(KeyCode::KeyZ, CTRL);
    editor.key(KeyCode::KeyY, CTRL);
    editor.save();
    let before_play = editor.record("restored-edit", false)?;
    before_play.author.expect(&MOVED, false, 1, 0)?;
    let path = editor.scene_path("edge");
    let bytes = std::fs::read(&path).map_err(super::super::io)?;
    editor.steps.last_mut().unwrap()["saved_scene"] = json!({"path": path, "blake3": blake3::hash(&bytes).to_hex().as_str()});
    ray(editor, true)?;
    start(editor, 0, MOVED[0])?;
    editor.move_local([-1.5, 0.])?;
    editor.key(KeyCode::KeyP, CTRL);
    editor.state.open_dock_panel("scene_view", "Scene", &["game_view"]);
    editor.select(POLYGON_ID)?;
    let play = editor.record("play-locked", true)?;
    uncaptured(&play)?;
    require(editor.state.is_playing && play.view.projected.is_empty() && play.view.inspector_text.iter().any(|text| text == "Locked · Play"),
        || "Play left author handles enabled or omitted the Inspector lock".into())?;
    play.author.expect(&MOVED, before_play.author.dirty, 0, 0)?;
    ray(editor, true)?;
    editor.edge(ElementState::Released);
    editor.click("PauseButton")?;
    let paused = editor.record("paused-locked", true)?;
    require(editor.state.is_paused && paused.view.projected.is_empty() && paused.view.inspector_text.iter().any(|text| text == "Locked · Paused"),
        || "Pause left author handles enabled or omitted the Inspector lock".into())?;
    let entity = editor.entity(POLYGON_ID)?;
    let mut collider = editor.app.world.get_mut::<Collider2D>(entity).ok_or("runtime edge missing")?;
    collider.shape = ColliderShape2D::Edge { vertices: H.to_vec() };
    editor.event = json!({"kind": "runtime_probe_only", "vertex": 0, "local": H[0]});
    editor.record("runtime-mutation", false)?.author.expect(&H, before_play.author.dirty, 0, 0)?;
    ray(editor, false)?;
    editor.key(KeyCode::KeyP, CTRL);
    let stopped = editor.record("stop-restored", true)?;
    require(!editor.state.is_playing && stopped.author == before_play.author, || "Stop did not restore author points and history".into())?;
    editor.key(KeyCode::KeyP, CTRL);
    editor.record("second-play", false)?;
    ray(editor, true)?;
    editor.key(KeyCode::KeyP, CTRL);
    let stopped = editor.record("second-stop", false)?;
    require(stopped.author == before_play.author && std::fs::read(path).map_err(super::super::io)? == bytes,
        || "second Stop changed the author state or saved scene".into())
}
