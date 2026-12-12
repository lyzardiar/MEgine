use super::*;
use me_physics::edge2d::EdgeError;

const H: [[f32; 2]; 3] = [[0., 0.], [2., 0.], [4., 0.]];
const MOVED: [[f32; 2]; 3] = [[-1., 0.], [2., 0.], [4., 0.]];
const U: [[f32; 2]; 4] = [[0., 2.], [0., 0.], [4., 0.], [4., 2.]];
const CTRL: ModifiersState = ModifiersState::CONTROL;
const NO_MODS: ModifiersState = ModifiersState::empty();

pub(crate) fn run_edge_author_cases(output: &Path, filter: Option<&str>, capture: bool) -> Vec<Value> {
    let mut rows = Vec::new();
    for (id, layout, width, size) in [("EC-07", "wide", 320., super::super::MAIN), ("EC-07", "200px", 200., super::super::NARROW),
        ("EC-08.play-stop", "wide", 320., super::super::MAIN), ("EC-08.play-stop", "200px", 200., super::super::NARROW)] {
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
                ("minimum", &H[..2], 1.), ("maximum", max.as_slice(), 1.), ("flat", H.as_slice(), 0.), ("u-open", U.as_slice(), 1.)] {
                let fixture = super::super::fixture_ron_for_shape(name, points, scale, "Edge");
                std::fs::write(assets.join(format!("{name}.mscene.ron")), &fixture).map_err(super::super::io)?;
                fixtures[name] = json!(blake3::hash(fixture.as_bytes()).to_hex().as_str());
            }
            let mut editor = Editor::new(&project, &folder, size, capture)?;
            editor.inspector_width = Some(width);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if id == "EC-07" { author(&mut editor).and_then(|()| cancel(&mut editor)) } else { play_stop(&mut editor) }
            }));
            steps = editor.steps;
            result.unwrap_or_else(|panic| Err(panic.downcast_ref::<String>().cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).into())).unwrap_or_else(|| "Edge author replay panicked".into())))
        })();
        rows.push(json!({"case": id, "host": "editor", "layout": layout, "size": size, "capture": capture,
            "requested_inspector_width": width, "artifact_path": folder, "fixture_blake3": fixtures, "ok": result.is_ok(), "error": result.err(), "steps": steps}));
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

fn exact_inspector(editor: &mut Editor, tree: &UiTree) -> Result<UiRect> {
    let inspector = workspace::find_rect(tree, "InspectorBody").ok_or("missing Inspector body")?;
    let expected = editor.inspector_width.expect("Edge replay requires an exact width");
    editor.steps.last_mut().unwrap()["inspector_width"] = json!(inspector.width);
    require(inspector.width == expected, || format!("expected {expected} px Inspector, got {}", inspector.width))?;
    Ok(inspector)
}

fn check_markers(tree: &UiTree, read_only: bool) -> Result {
    let markers = |suffix| tree.iter().filter(move |(_, node)| node.name.strip_prefix("scene_view::polygon_edge_") == Some(suffix)).map(|(_, node)| node);
    let triangle: Vec<_> = markers("first_triangle").collect();
    require(triangle.len() >= 3 && triangle.iter().all(|node| node.style.hit_test_transparent), || "first triangle missing or intercepts Scene input".into())?;
    for (name, radius, expected) in [("last_square", 0., 1), ("middle_circle", 5., usize::from(!read_only))] {
        let nodes: Vec<_> = markers(name).collect();
        require(nodes.len() == expected && nodes.iter().all(|node| node.style.hit_test_transparent && node.style.corner_radius == radius
            && node.style.border_width > 0. && node.style.fill_color[3] == 0.),
            || format!("{name} has an unexpected count, shape, fill, or input policy"))?;
    }
    require(markers("insert_plus").count() == if read_only { 0 } else { 4 }
        && (markers("insert_diamond").count() > 0) != read_only, || "insertion diamonds or plus strokes do not match edit state".into())
}

fn open_u(editor: &mut Editor) -> Result {
    editor.fresh("u-open")?;
    editor.click(EDIT_VERTICES)?;
    let open = editor.record("u-open", true)?;
    open.author.expect(&U, false, 0, 0)?;
    let edges = editor.tree().iter().filter(|(_, node)| node.name == "scene_view::polygon_outline").count();
    let inserts = open.view.projected.iter().filter_map(|(handle, _)| match handle { Handle::Midpoint(i) => Some(*i), _ => None }).collect::<Vec<_>>();
    require(edges == 3 && inserts == [0, 1, 2], || format!("U outline has {edges} segments and insertion indices {inserts:?}"))?;
    editor.hover_handle(Handle::Midpoint(2), [4., 1.])?;
    require(editor.view().hit == Some(Handle::Midpoint(2)), || "U last segment has no insertion hit".into())?;
    editor.move_local([2., 2.])?;
    let gap = editor.record("u-gap-hover", true)?;
    require(gap.view.hit.is_none() && gap.view.hovered.is_none(), || "U opening has an insertion hit".into())?;
    editor.edge(ElementState::Pressed);
    require(!editor.view().captured, || "U opening captured a gesture".into())?;
    editor.edge(ElementState::Released);
    editor.record("u-gap-click", true)?.author.expect(&U, false, 0, 0)
}

fn author(editor: &mut Editor) -> Result {
    editor.fresh("edge")?;
    let idle = editor.record("idle", true)?;
    let tree = editor.tree();
    let inspector = exact_inspector(editor, &tree)?;
    let button = workspace::find_rect(&tree, EDIT_VERTICES).ok_or("missing idle Edit Vertices")?;
    let count = workspace::find_rect(&tree, "P2PolygonCount").ok_or("missing idle vertex count")?;
    let narrow = inspector.width == 200.;
    require(!idle.view.active && button.height >= 24. && (count.y >= button.y + button.height) == narrow
        && (!narrow || button.x == inspector.x + 12. && count.x == button.x),
        || "idle tool or vertex count layout does not match the configured width".into())?;
    editor.click(EDIT_VERTICES)?;
    let base = editor.record("normal", true)?;
    base.author.expect(&H, false, 0, 0)?;
    let handles: Vec<_> = base.view.projected.iter().map(|(id, _)| *id).collect();
    require(handles == [Handle::Vertex(0), Handle::Vertex(1), Handle::Vertex(2), Handle::Midpoint(0), Handle::Midpoint(1)],
        || format!("expected only open-chain handles, got {handles:?}"))?;
    let tree = editor.tree();
    exact_inspector(editor, &tree)?;
    let outline = tree.iter().filter(|(_, node)| node.name == "scene_view::polygon_outline").count();
    require(outline == 2, || format!("expected exactly two visible chain segments, got {outline}"))?;
    check_markers(&tree, false)?;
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
    editor.record("undo", false)?.author.expect(&H, false, 0, 1)?;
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
    let text = rejected.view.inspector_text.join(" ");
    require(text.contains("Segment #0 is too short") && text.contains("Move #0 or #1 apart") && text.contains("Move reverted"),
        || "Inspector omitted the rejected segment, repair instruction, or rollback".into())?;
    let rejected_tree = editor.tree();
    require(rejected_tree.iter().filter(|(_, node)| node.name.starts_with("P2PolygonStatus::")).all(|(_, node)| {
        let bounds = node.computed_rect;
        bounds.x + bounds.width <= inspector.x + inspector.width + 1.
    }), || "vertex diagnostic extends outside the Inspector".into())?;
    let restored_x = rejected.view.screen_outline[0].ok_or("missing restored vertex")?[0];
    let collapsed_x = rejected.view.screen_outline[1].ok_or("missing segment end")?[0];
    let error_x = rejected_tree.iter().filter(|(_, node)| node.name == "scene_view::polygon_error_edge")
        .map(|(_, node)| node.computed_rect.x).min_by(f32::total_cmp).ok_or("missing restored error stroke")?;
    require((error_x - restored_x).abs() < 1.0 && collapsed_x - error_x > 8.0,
        || "Scene error stroke is displaced from restored segment #0".into())?;
    editor.steps.last_mut().unwrap()["restored_error_stroke_x"] = json!(error_x);

    editor.hover_handle(Handle::Midpoint(1), [3., 0.])?;
    let insertion = editor.record("insert-hover", true)?;
    require(insertion.view.hit == Some(Handle::Midpoint(1)) && insertion.view.hovered == insertion.view.hit,
        || "last segment's insertion handle did not win Scene hit".into())?;
    editor.edge(ElementState::Pressed);
    editor.edge(ElementState::Released);
    let inserted = [MOVED[0], H[1], [3., 0.], H[2]];
    editor.record("insert-last-segment", true)?.author.expect(&inserted, true, 2, 0)?;
    editor.key(KeyCode::KeyZ, CTRL);
    editor.record("insert-undo", false)?.author.expect(&MOVED, false, 1, 1)?;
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
    require(flat.view.degenerate && flat.view.projected.is_empty(), || "degenerate mapping exposes edit handles".into())?;
    open_u(editor)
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
            "undo" => canceled.author.expect(&H, false, 0, 1)?,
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
    require(editor.state.is_playing, || "Play did not start".into())?;
    read_only(editor, &play, "Play · Read only")?;
    play.author.expect(&MOVED, before_play.author.dirty, 0, 0)?;
    ray(editor, true)?;
    editor.click("PauseButton")?;
    if editor.state.selected.is_none() { editor.select(POLYGON_ID)?; }
    let paused = editor.record("paused-locked", true)?;
    require(editor.state.is_paused, || "Play did not pause".into())?;
    read_only(editor, &paused, "Paused · Read only")?;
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

fn read_only(editor: &mut Editor, observation: &Observation, label: &str) -> Result {
    let tree = editor.tree();
    exact_inspector(editor, &tree)?;
    let strokes: Vec<_> = tree.iter().filter(|(_, node)| node.name == "scene_view::polygon_edge_read_only").collect();
    require(observation.view.projected.is_empty() && observation.view.hovered.is_none() && observation.view.selected.is_none()
        && observation.view.screen_outline.iter().flatten().count() == 3
        && observation.view.inspector_text.iter().any(|text| text == label)
        && workspace::find_rect(&tree, EDIT_VERTICES).is_none() && workspace::find_rect(&tree, "P2EditVertices::readonly").is_some()
        && strokes.len() == 2 && strokes.iter().all(|(_, node)| node.style.fill_color == crate::theme_ext::pk::MUTED
            && node.style.height == Some(1.) && node.style.hit_test_transparent)
        && !tree.iter().any(|(_, node)| matches!(node.name.as_str(), "scene_view::polygon_edge_hover" | "scene_view::polygon_edge_selection")),
        || format!("{label} did not preserve a neutral outline with disabled author controls"))?;
    check_markers(&tree, true)?;
    // Deliver the outstanding release from entering Play before testing a new click.
    editor.edge(ElementState::Released);
    editor.move_local([3., 0.])?;
    require(editor.view().hit.is_none(), || format!("{label} exposes an insertion hit"))?;
    editor.edge(ElementState::Pressed);
    editor.edge(ElementState::Released);
    let clicked = editor.record(if editor.state.is_paused { "paused-insert-blocked" } else { "play-insert-blocked" }, false)?;
    uncaptured(&clicked)?;
    require(clicked.author == observation.author, || format!("{label} allowed a midpoint click to change the edge"))
}
