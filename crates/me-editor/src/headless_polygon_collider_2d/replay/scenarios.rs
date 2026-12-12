use super::*;
use me_physics::world2d::PolygonColliderIssue2D;

const CTRL: ModifiersState = ModifiersState::CONTROL;
const NO_MODS: ModifiersState = ModifiersState::empty();
const V5: Handle = Handle::Vertex(5);
const REPAIR_ERROR: PolygonError = PolygonError::IntersectingEdges { edges: [0, 2] };
const DRAG_ERROR: PolygonError = PolygonError::IntersectingEdges { edges: [1, 4] };
const FIXED_V5: [f32; 2] = [1., 1.5];

fn moved_u() -> [[f32; 2]; 8] {
    let mut points = U;
    points[5] = FIXED_V5;
    points
}

fn unchanged(before: &Author, after: &Observation) -> Result {
    require(*before == after.author, || format!("zero-write checkpoint changed author state: {before:?} -> {:?}", after.author))
}

fn first_error(observed: &Observation, expected: Option<PolygonError>) -> Result {
    require(observed.view.error == expected.map(VertexError::Polygon), || format!("expected first error {expected:?}, got {:?}", observed.view.error))
}

fn captured(observed: &Observation, expected: usize) -> Result {
    require(observed.view.active && observed.view.captured && observed.view.selected == Some(expected),
        || format!("vertex {expected} did not capture the Scene press: {:?}", observed.view))
}

fn closed(observed: &Observation) -> Result {
    require(!observed.view.captured && observed.view.draft.is_none(), || format!("draft survived its terminal event: {:?}", observed.view))
}

fn start(editor: &mut Editor, vertex: usize, point: [f32; 2]) -> Result {
    editor.hover_handle(Handle::Vertex(vertex), point)?;
    editor.edge(ElementState::Pressed);
    Ok(())
}

pub(super) fn repair(editor: &mut Editor) -> Result {
    editor.fresh("crossing")?;
    require(crate::overlay_cfg(&editor.app, &editor.state).gizmo_origin.is_some(), || "fixture has no transform Gizmo before vertex editing".into())?;
    editor.click(EDIT_VERTICES)?;
    require(crate::overlay_cfg(&editor.app, &editor.state).gizmo_origin.is_none(), || "transform Gizmo renders during vertex editing".into())?;
    let loaded = editor.record("pc03-loaded", true)?;
    loaded.author.expect(&CROSSING, false, 0, 0)?;
    first_error(&loaded, Some(REPAIR_ERROR))?;
    require(loaded.view.active, || "invalid readback cannot enter vertex repair mode".into())?;
    require(loaded.view.inspector_text.iter().any(|text| text.contains("Edges 0 and 2 intersect")), || "Inspector omitted the loaded outline's edge indices".into())?;
    let entity = editor.entity(POLYGON_ID)?;
    for _ in 0..2 {
        let sample = editor.physics([0.25, 3.], [0.25, 0.25], 4.)?;
        crate::physics_2d::report_diagnostics(&mut editor.state, &mut editor.app);
        let [(owner, diagnostic)] = sample.polygon_diagnostics.as_slice() else { return Err("expected one invalid collider diagnostic".into()); };
        require(*owner == entity && diagnostic.issue == PolygonColliderIssue2D::InvalidShape(REPAIR_ERROR) && diagnostic.occurrences == 1
            && sample.rays[0].is_empty() && sample.points[0].is_empty(), || format!("invalid readback registered or repeated its diagnostic: {sample:?}"))?;
    }
    let editor_warnings = editor.state.console_logs.iter().filter(|entry| entry.message == "Polygon probe · InvalidColliderShape2D").count();
    editor.steps.last_mut().unwrap()["invalid_shape_console_count"] = json!(editor_warnings);
    require(editor_warnings == 1, || format!("expected one Editor warning for the authored crossing, got {editor_warnings}"))?;
    start(editor, 1, CROSSING[1])?;
    let pressed = editor.record("pc03-v1-press", false)?;
    captured(&pressed, 1)?;
    require(pressed.view.hit == Some(Handle::Vertex(1)), || "repair vertex lost the pointer hit".into())?;
    unchanged(&loaded.author, &pressed)?;
    editor.move_local([-1., 1.])?;
    let draft = editor.record("pc03-repair-draft", false)?;
    unchanged(&loaded.author, &draft)?;
    first_error(&draft, None)?;
    editor.edge(ElementState::Released);
    let fixed = editor.record("pc03-repaired", true)?;
    fixed.author.expect(&[[0., 0.], [-1., 1.], [0., 2.], [2., 0.]], true, 1, 0)?;
    first_error(&fixed, None)?;
    closed(&fixed)?;
    let sample = editor.physics([0.25, 3.], [0.25, 0.25], 4.)?;
    require(sample.rays[0].len() == 1 && sample.rays[0][0].entity == entity && sample.points[0] == [entity] && sample.polygon_diagnostics.is_empty(),
        || format!("repair did not register on the next sync: {sample:?}"))?;
    editor.key(KeyCode::KeyZ, CTRL);
    let undone = editor.record("pc03-undo", false)?;
    undone.author.expect(&CROSSING, false, 0, 1)?;
    first_error(&undone, Some(REPAIR_ERROR))?;
    let sample = editor.physics([0.25, 3.], [0.25, 0.25], 4.)?;
    require(sample.rays[0].is_empty() && sample.points[0].is_empty(), || "undo left the repaired collider in physics queries".into())?;
    editor.key(KeyCode::KeyY, CTRL);
    unchanged(&fixed.author, &editor.record("pc03-redo", false)?)?;

    let midpoint = Handle::Midpoint(3);
    editor.hover_handle(midpoint, [1., 0.])?;
    let hover = editor.record("pc03-e3-midpoint-hover", false)?;
    require(hover.view.hit == Some(midpoint) && hover.view.hovered == Some(midpoint), || "closing midpoint lost the pointer hit".into())?;
    editor.edge(ElementState::Pressed);
    editor.edge(ElementState::Released);
    let inserted = editor.record("pc03-e3-midpoint-insert", false)?;
    inserted.author.expect(&[[0., 0.], [-1., 1.], [0., 2.], [2., 0.], [1., 0.]], true, 2, 0)?;
    require(inserted.view.selected == Some(4) && editor.input.active_drag.is_none(), || "closing midpoint did not select the inserted vertex".into())?;
    editor.key(KeyCode::KeyZ, CTRL);
    editor.record("pc03-midpoint-undo", false)?.author.expect(fixed.author.points(), true, 1, 1)?;

    // This part of the X axis is outside the vertex and midpoint hit radii.
    editor.move_local([0.5, 0.])?;
    let hidden = editor.record("pc03-hidden-gizmo-hover", false)?;
    require(hidden.view.active && hidden.view.hit.is_none(), || "hidden Gizmo probe overlaps a polygon handle or lost vertex mode".into())?;
    let viewport = editor.scene_rect()?;
    require(editor.state.hovered_gizmo_axis.is_none()
        && crate::gizmo_drag::try_begin_gizmo_drag(editor.cursor, viewport, &mut editor.state, &editor.app).is_none(),
        || "hidden transform Gizmo still accepts input".into())?;
    editor.click(EDIT_VERTICES)?;
    let exited = editor.record("pc03-exit-vertex-tool", false)?;
    require(!exited.view.active && exited.view.projected.is_empty() && crate::overlay_cfg(&editor.app, &editor.state).gizmo_origin.is_some(),
        || "exiting vertex mode did not restore the transform Gizmo".into())?;
    editor.move_local([0.5, 0.])?;
    require(editor.state.hovered_gizmo_axis == Some(me_render::GizmoAxis::X), || "restored X axis did not receive Scene hover".into())?;
    editor.edge(ElementState::Pressed);
    require(matches!(editor.input.active_drag, Some(crate::controls::ActiveDrag::Gizmo(ref drag)) if drag.axis == me_render::GizmoAxis::X),
        || "restored X axis did not capture the Scene press".into())?;
    editor.move_local([0.8, 0.])?;
    editor.edge(ElementState::Released);
    let moved = editor.record("pc03-transform-after-exit", false)?;
    moved.author.expect(fixed.author.points(), true, 2, 0)?;
    let translation = editor.app.world.get::<me_ecs::LocalTransform>(entity).ok_or("missing transform after drag")?.translation;
    editor.steps.last_mut().unwrap()["translation"] = json!(translation);
    require(Vec3::from_array(translation).distance(Vec3::new(0.3, 0., 0.)) <= EPS,
        || format!("restored X axis drag produced translation {translation:?}"))
}

pub(super) fn transactions(editor: &mut Editor) -> Result {
    editor.fresh("u")?;
    editor.click(EDIT_VERTICES)?;
    let base = editor.record("pc06-normal", true)?;
    base.author.expect(&U, false, 0, 0)?;
    require(base.view.active && base.view.projected.len() == 16, || "U requires eight vertices and eight midpoint handles".into())?;
    let viewport = editor.scene_rect()?;
    require(base.view.projected.iter().all(|(_, [x, y])| {
        *x >= viewport.x + 24. && *x <= viewport.x + viewport.width - 24. && *y >= viewport.y + 24. && *y <= viewport.y + viewport.height - 24.
    }), || "regular fixture places a handle within 24 px of a Scene boundary".into())?;
    for (index, &point) in U.iter().enumerate() {
        editor.hover_handle(Handle::Vertex(index), point)?;
        let next = U[(index + 1) % U.len()];
        editor.hover_handle(Handle::Midpoint(index), [(point[0] + next[0]) / 2., (point[1] + next[1]) / 2.])?;
    }
    editor.hover_handle(V5, U[5])?;
    let hover = editor.record("pc06-v5-hover", true)?;
    require(hover.view.hovered == Some(V5) && hover.view.hit == Some(V5), || format!("expected hover and hit V5, got {:?}/{:?}", hover.view.hovered, hover.view.hit))?;
    unchanged(&base.author, &hover)?;
    editor.edge(ElementState::Pressed);
    let press = editor.record("pc06-v5-press", true)?;
    captured(&press, 5)?;
    unchanged(&base.author, &press)?;
    let entity = editor.entity(POLYGON_ID)?;
    require(editor.state.selected == Some(entity) && !matches!(editor.input.active_drag, Some(crate::controls::ActiveDrag::Gizmo(_))),
        || "Scene selection or the Gizmo took the vertex press".into())?;
    for (id, y, frame) in [("pc06-v5-move-1", 1.2, false), ("pc06-v5-move-2", 1.5, true)] {
        editor.move_local([1., y])?;
        let move_step = editor.record(id, frame)?;
        unchanged(&base.author, &move_step)?;
        let mut expected = U;
        expected[5] = [1., y];
        same_points(move_step.view.draft.as_deref().ok_or("pointer move produced no draft")?, &expected)?;
        first_error(&move_step, None)?;
    }
    editor.edge(ElementState::Released);
    let released = editor.record("pc06-valid-release", true)?;
    released.author.expect(&moved_u(), true, 1, 0)?;
    closed(&released)?;
    editor.key(KeyCode::KeyZ, CTRL);
    editor.record("pc06-undo", false)?.author.expect(&U, false, 0, 1)?;
    editor.key(KeyCode::KeyY, CTRL);
    let before_rejection = editor.record("pc06-redo", false)?;
    before_rejection.author.expect(&moved_u(), true, 1, 0)?;

    if !before_rejection.view.active { editor.click(EDIT_VERTICES)?; }
    start(editor, 5, FIXED_V5)?;
    editor.move_local([5., 2.])?;
    let bad_draft = editor.record("pc06-invalid-draft", true)?;
    first_error(&bad_draft, Some(DRAG_ERROR))?;
    unchanged(&before_rejection.author, &bad_draft)?;
    editor.edge(ElementState::Released);
    let rejected = editor.record("pc06-invalid-release", true)?;
    first_error(&rejected, Some(DRAG_ERROR))?;
    closed(&rejected)?;
    require(rejected.view.rejected_outline.as_ref().and_then(|points| points.get(5)).is_some_and(|&point| Vec2::from_array(point).distance(Vec2::new(5., 2.)) <= EPS)
        && rejected.view.text.iter().any(|text| text.contains("outline restored")), || "rejected release lost its draft outline or restoration text".into())?;
    unchanged(&before_rejection.author, &rejected)
}

pub(super) fn cancel(editor: &mut Editor) -> Result {
    for (transition, start_id, cancel_id, late_id) in [
        ("escape", "pc06-escape-held", "pc06-escape-cancel", "pc06-escape-late-release"),
        ("blur", "pc06-blur-held", "pc06-blur-cancel", "pc06-blur-late-release"),
        ("selection", "pc06-selection-held", "pc06-selection-cancel", "pc06-selection-late-release"),
        ("scene", "pc06-scene-held", "pc06-scene-cancel", "pc06-scene-late-release"),
        ("view", "pc06-view-held", "pc06-view-cancel", "pc06-view-late-release"),
    ] {
        editor.fresh("u")?;
        editor.click(EDIT_VERTICES)?;
        let before = editor.author()?;
        start(editor, 5, U[5])?;
        editor.move_local(FIXED_V5)?;
        let held = editor.record(start_id, false)?;
        captured(&held, 5)?;
        unchanged(&before, &held)?;
        match transition {
            "escape" => editor.key(KeyCode::Escape, NO_MODS),
            "blur" => editor.blur(),
            // The Hierarchy press cannot occur while Scene owns the primary button. Use the
            // same logical selection command invoked by production Hierarchy and asset actions.
            "selection" => {
                let entity = editor.entity(OTHER_ID)?;
                crate::state::audio::actions::select(&mut editor.state, &mut editor.app, Some(entity), crate::state::FocusPanel::Hierarchy);
                editor.event = json!({"kind": "selection", "stable_id": OTHER_ID});
            }
            "scene" => editor.open("restore")?,
            "view" => {
                require(crate::control_actions::handle_unity_command("Scene2DBtn", &mut editor.state, &mut editor.app, None), || "Scene2DBtn command was not routed".into())?;
                editor.event = json!({"kind": "command", "control": "Scene2DBtn"});
            }
            _ => unreachable!(),
        }
        let cancelled = editor.record(cancel_id, false)?;
        closed(&cancelled)?;
        unchanged(&before, &cancelled)?;
        editor.move_to([editor.cursor[0] + 3., editor.cursor[1] + 3.]);
        editor.edge(ElementState::Released);
        unchanged(&before, &editor.record(late_id, false)?)?;
    }
    editor.fresh("u")?;
    editor.click(EDIT_VERTICES)?;
    let before = editor.author()?;
    start(editor, 5, U[5])?;
    editor.move_local(FIXED_V5)?;
    captured(&editor.record("pc06-external-held", false)?, 5)?;
    let entity = editor.entity(POLYGON_ID)?;
    let external = Collider2D { friction: 0.625, ..before.collider };
    crate::canvas_ops::edit_components(&mut editor.state, &mut editor.app, entity, "Probe external friction",
        [me_scene::transaction::CanvasComponentEdit::Collider2D(Some(external.clone()))]);
    editor.event = json!({"kind": "external_component_transaction", "friction": external.friction});
    let applied = editor.record("pc06-external-change", false)?;
    closed(&applied)?;
    require(applied.author == Author { collider: external, dirty: true, undo: 1, redo: 0 }, || "external edit did not publish exactly one friction transaction".into())?;
    editor.move_to([editor.cursor[0] + 3., editor.cursor[1] + 3.]);
    editor.edge(ElementState::Released);
    unchanged(&applied.author, &editor.record("pc06-external-late-release", false)?)
}

pub(super) fn handles(editor: &mut Editor) -> Result {
    editor.fresh("u")?;
    editor.click(EDIT_VERTICES)?;
    let baseline = editor.author()?;
    start(editor, 0, U[0])?;
    let origin = editor.record("pc06-gizmo-origin-press", false)?;
    captured(&origin, 0)?;
    require(editor.input.active_drag.is_none(), || "transform Gizmo also captured the V0 press".into())?;
    editor.edge(ElementState::Released);
    unchanged(&baseline, &editor.record("pc06-unchanged-release", false)?)?;
    editor.hover_handle(Handle::Midpoint(7), [0., 2.])?;
    let hover = editor.record("pc06-midpoint-hover", false)?;
    require(hover.view.hovered == Some(Handle::Midpoint(7)), || "closing edge midpoint did not win the hit".into())?;
    editor.edge(ElementState::Pressed);
    editor.edge(ElementState::Released);
    let inserted = editor.record("pc06-midpoint-insert", true)?;
    let points: Vec<_> = U.into_iter().chain([[0., 2.]]).collect();
    inserted.author.expect(&points, true, 1, 0)?;
    require(inserted.view.selected == Some(8), || "insertion did not select the appended vertex".into())?;
    editor.key(KeyCode::Delete, NO_MODS);
    editor.record("pc06-delete", true)?.author.expect(&U, true, 2, 0)?;

    editor.fresh("triangle")?;
    editor.click(EDIT_VERTICES)?;
    start(editor, 0, [0., 0.])?;
    editor.edge(ElementState::Released);
    let triangle = editor.author()?;
    editor.key(KeyCode::Delete, NO_MODS);
    unchanged(&triangle, &editor.record("pc06-minimum", true)?)?;
    let polygon = editor.entity(POLYGON_ID)?;
    require(editor.state.selected == Some(polygon), || "minimum Delete removed the entity selection".into())?;

    editor.fresh("max")?;
    editor.click(EDIT_VERTICES)?;
    let max = editor.record("pc06-maximum", true)?;
    require(max.author.points().len() == 64 && max.view.projected.len() == 64 && max.view.projected.iter().all(|(id, _)| matches!(id, Handle::Vertex(_))),
        || "64-point mode must expose only vertex handles".into())?;
    let points = max.author.points();
    let midpoint = [(points[0][0] + points[1][0]) * 0.5, (points[0][1] + points[1][1]) * 0.5];
    editor.move_local(midpoint)?;
    editor.edge(ElementState::Pressed);
    editor.edge(ElementState::Released);
    unchanged(&max.author, &editor.record("pc06-maximum-click", false)?)?;

    editor.fresh("flat")?;
    editor.click(EDIT_VERTICES)?;
    let flat = editor.record("pc06-degenerate", true)?;
    flat.author.expect(&U, false, 0, 0)?;
    require(flat.view.degenerate && flat.view.projected.is_empty() && flat.view.inspector_text.iter().any(|text| text.contains("Degenerate transform")),
        || format!("degenerate mapping has an incorrect authoring state: {:?}", flat.view))?;
    editor.state.edit_selected_transform(&mut editor.app, |transform| transform.scale[0] = 1., "Probe restore unit transform");
    if !editor.view().active { editor.click(EDIT_VERTICES)?; }
    editor.hover_handle(V5, U[5])?;
    let restored = editor.record("pc06-reversible", true)?;
    restored.author.expect(&U, true, 1, 0)?;
    require(!restored.view.degenerate && restored.view.hovered == Some(V5), || "unit transform did not restore V5 hit".into())
}

pub(super) fn overlap(editor: &mut Editor) -> Result {
    editor.fresh("u")?;
    editor.click(EDIT_VERTICES)?;
    editor.state.cam_distance = editor.scene_rect()?.height / 3.6;
    let view = editor.view();
    let screen = |id| view.projected.iter().find_map(|&(other, point)| (id == other).then_some(Vec2::from_array(point))).ok_or_else(|| format!("missing {id:?}"));
    let vertex = screen(Handle::Vertex(0))?;
    let midpoint = screen(Handle::Midpoint(0))?;
    let v5 = screen(V5)?;
    let baseline = editor.author()?;
    for (id, cursor, first, second, winner, tie) in [
        ("pc06-overlap-distance", vertex.lerp(midpoint, 0.625), Handle::Vertex(0), Handle::Midpoint(0), Handle::Midpoint(0), false),
        ("pc06-overlap-kind", vertex.midpoint(midpoint), Handle::Vertex(0), Handle::Midpoint(0), Handle::Vertex(0), true),
        ("pc06-overlap-index", vertex.midpoint(v5), Handle::Vertex(0), V5, Handle::Vertex(0), true),
    ] {
        editor.move_to(cursor.to_array());
        let observed = editor.record(id, true)?;
        unchanged(&baseline, &observed)?;
        let distance = |id| screen(id).map(|point| cursor.distance_squared(point));
        let (first_distance, second_distance) = (distance(first)?, distance(second)?);
        let valid_pair = first_distance <= 64. && second_distance <= 64. && if tie { first_distance == second_distance } else { first_distance > second_distance };
        editor.steps.last_mut().unwrap()["overlap_competitors"] = json!([
            {"id": first, "screen": screen(first)?.to_array(), "distance_squared": first_distance},
            {"id": second, "screen": screen(second)?.to_array(), "distance_squared": second_distance},
        ]);
        require(valid_pair && observed.view.hit == Some(winner) && observed.view.hovered == Some(winner),
            || format!("{id}: expected {winner:?} at {cursor:?}, distances {first_distance}/{second_distance}, view {:?}", observed.view))?;
    }
    Ok(())
}

fn ray_at(editor: &mut Editor, toi: f32) -> Result {
    let entity = editor.entity(POLYGON_ID)?;
    let sample = editor.physics([2., 5.], [0.5, 2.], 6.)?;
    require(sample.fixed_step == 0 && (!editor.state.is_playing || editor.state.play_step_count == 0)
        && sample.rays[0].len() == 1 && sample.rays[0][0].entity == entity
        && (sample.rays[0][0].toi - toi).abs() <= EPS, || format!("expected F0 TOI {toi}, got {sample:?}"))
}

fn locked(editor: &mut Editor, observation: &Observation, paused: bool) -> Result {
    require(editor.state.is_playing && editor.state.is_paused == paused && observation.view.projected.is_empty() && observation.view.hovered.is_none(),
        || format!("Play/Pause leaked editable handles: {:?}", observation.view))?;
    closed(observation)
}

pub(super) fn restore(editor: &mut Editor) -> Result {
    editor.fresh("restore")?;
    editor.click(EDIT_VERTICES)?;
    start(editor, 5, U[5])?;
    editor.move_local(FIXED_V5)?;
    editor.edge(ElementState::Released);
    let edited = editor.record("pc07-edited", false)?;
    edited.author.expect(&moved_u(), true, 1, 0)?;
    editor.save();
    let saved = editor.record("pc07-saved", false)?;
    saved.author.expect(&moved_u(), false, 1, 0)?;
    let path = editor.scene_path("restore");
    let archive = std::fs::read(&path).map_err(super::super::io)?;
    editor.steps.last_mut().unwrap()["saved_scene"] = json!({"path": path, "blake3": blake3::hash(&archive).to_hex().as_str()});
    editor.fresh("restore")?;
    let reopened = editor.record("pc07-reopened", false)?;
    reopened.author.expect(&moved_u(), false, 0, 0)?;
    require(reopened.author.collider == edited.author.collider && !reopened.view.active, || "reopen lost collider fields or retained an old edit session".into())?;
    ray_at(editor, 3.75)?;

    editor.click(EDIT_VERTICES)?;
    start(editor, 5, FIXED_V5)?;
    editor.move_local([1., 1.7])?;
    editor.edge(ElementState::Released);
    editor.key(KeyCode::KeyZ, CTRL);
    if !editor.view().active { editor.click(EDIT_VERTICES)?; }
    let before_play = editor.record("pc07-before-play", false)?;
    before_play.author.expect(&moved_u(), false, 0, 1)?;
    start(editor, 5, FIXED_V5)?;
    let handle = editor.cursor;
    editor.move_local([1., 1.8])?;
    let held = editor.record("pc07-held-at-play", false)?;
    captured(&held, 5)?;
    unchanged(&before_play.author, &held)?;
    editor.key(KeyCode::KeyP, CTRL);
    editor.state.open_dock_panel("scene_view", "Scene", &["game_view"]);
    let play = editor.record("pc07-play", true)?;
    locked(editor, &play, false)?;
    require(play.view.inspector_text.iter().any(|text| text == "Locked · Play"), || "Inspector omitted Play lock text".into())?;
    play.author.expect(&moved_u(), before_play.author.dirty, 0, 0)?;
    ray_at(editor, 3.75)?;
    editor.move_to(handle);
    editor.edge(ElementState::Released);
    editor.edge(ElementState::Pressed);
    editor.edge(ElementState::Released);
    let play_pointer = editor.record("pc07-play-pointer", false)?;
    locked(editor, &play_pointer, false)?;
    unchanged(&play.author, &play_pointer)?;

    editor.select(POLYGON_ID)?;
    editor.click("PauseButton")?;
    let paused = editor.record("pc07-pause", true)?;
    locked(editor, &paused, true)?;
    require(paused.view.inspector_text.iter().any(|text| text == "Locked · Paused"), || "Inspector omitted Pause lock text".into())?;
    unchanged(&play.author, &paused)?;
    editor.move_to(handle);
    editor.edge(ElementState::Pressed);
    editor.edge(ElementState::Released);
    editor.key(KeyCode::Delete, NO_MODS);
    let pause_pointer = editor.record("pc07-pause-pointer", false)?;
    locked(editor, &pause_pointer, true)?;
    unchanged(&play.author, &pause_pointer)?;

    // The PC-07 runtime-only mutation explicitly exercises Stop's author snapshot restore.
    require(editor.state.is_playing, || "runtime mutation requires an active Play snapshot".into())?;
    let entity = editor.entity(POLYGON_ID)?;
    {
        let mut collider = editor.app.world.get_mut::<Collider2D>(entity).ok_or("runtime polygon missing")?;
        let ColliderShape2D::Polygon { vertices } = &mut collider.shape else { return Err("runtime shape is not a Polygon".into()); };
        vertices[5] = U[5];
    }
    editor.event = json!({"kind": "runtime_probe_only", "vertex": 5, "local": U[5]});
    editor.record("pc07-runtime-mutation", false)?.author.expect(&U, before_play.author.dirty, 0, 0)?;
    ray_at(editor, 4.)?;
    editor.key(KeyCode::KeyP, CTRL);
    let stopped = editor.record("pc07-stop", true)?;
    require(!editor.state.is_playing && !editor.state.is_paused, || "Stop did not return to Edit".into())?;
    unchanged(&before_play.author, &stopped)?;
    closed(&stopped)?;
    editor.key(KeyCode::KeyP, CTRL);
    editor.state.open_dock_panel("scene_view", "Scene", &["game_view"]);
    let replayed = editor.record("pc07-repeated-play", false)?;
    locked(editor, &replayed, false)?;
    ray_at(editor, 3.75)?;
    editor.key(KeyCode::KeyP, CTRL);
    unchanged(&before_play.author, &editor.record("pc07-repeated-stop", false)?)?;
    require(std::fs::read(path).map_err(super::super::io)? == archive, || "runtime mutation was written to the saved scene".into())
}
