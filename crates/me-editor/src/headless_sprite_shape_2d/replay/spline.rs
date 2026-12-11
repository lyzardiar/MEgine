use super::*;
use me_base::{Vec2, spline_shape_2d::{SplineControlPoint2D, SplineSegment2D, SplineTangentMode, spline_segment_2d}};

pub(super) fn drag(editor: &mut Editor) -> Result<Value> {
    for cancel in ["Escape", "right click", "focus loss"] {
        edit(editor, 0, ISLAND)?;
        let before = shape(editor, ISLAND)?;
        let history = editor.history();
        let dirty = editor.state.scene_dirty;
        let game = capture::game(editor)?;
        let at = project(editor, ISLAND, before.control_points[3].position)?;
        press(editor, at);
        for step in 1..=10 { move_to(editor, [at[0] + step as f32 * 2.0, at[1] + step as f32]); }
        require(!dirty && shape(editor, ISLAND)? != before && editor.history() == history && !editor.state.scene_dirty
            && capture::game(editor)? != game, format!("{cancel}: drag preview did not update only live state"))?;
        match cancel {
            "Escape" => editor.key(KeyCode::Escape, ModifiersState::empty()),
            "right click" => right_click(editor, [at[0] + 20.0, at[1] + 10.0]),
            _ => editor.controls.handle_window_focus_lost(&mut editor.state, &mut editor.app),
        }
        release(editor);
        require(shape(editor, ISLAND)? == before && editor.history() == history && !editor.state.scene_dirty && capture::game(editor)? == game,
            format!("{cancel}: drag cancel did not restore data, Game pixels, history and dirty flag"))?;
    }
    edit(editor, 0, ISLAND)?;
    let before = shape(editor, ISLAND)?;
    let at = project(editor, ISLAND, before.control_points[3].position)?;
    press(editor, at);
    for step in 1..=10 { move_to(editor, [at[0] + step as f32 * 2.0, at[1] + step as f32]); }
    release(editor);
    let after = shape(editor, ISLAND)?;
    require(editor.history() == (1, 0) && after != before && editor.state.scene_dirty, "release did not commit exactly one shape edit")?;
    shortcut(editor, KeyCode::KeyZ);
    require(shape(editor, ISLAND)? == before && editor.history() == (0, 1), "shape drag Undo failed")?;
    shortcut(editor, KeyCode::KeyY);
    require(shape(editor, ISLAND)? == after && editor.history() == (1, 0), "shape drag Redo failed")?;
    editor.state.focus_panel = crate::state::FocusPanel::Hierarchy;
    editor.key(KeyCode::Delete, ModifiersState::empty());
    require(editor.entity(ISLAND).is_err() && editor.history() == (2, 0), "Hierarchy delete did not remove the edited entity")?;
    shortcut(editor, KeyCode::KeyZ);
    require(shape(editor, ISLAND)? == after, "Undo Entity Delete lost the edited shape")?;
    shortcut(editor, KeyCode::KeyZ);
    require(shape(editor, ISLAND)? == before && editor.history() == (0, 2), "shape Undo did not rebind after Entity Delete")?;
    slider_drag(editor)?;
    Ok(json!({"drag_samples": 10, "cancel_inputs": ["Escape", "right click", "focus loss"], "commit_count": 1, "delete_undo_rebound": true, "slider_commit_count": 1}))
}

fn slider_drag(editor: &mut Editor) -> Result {
    edit(editor, 0, ISLAND)?;
    let before = shape(editor, ISLAND)?;
    let initial = capture::game(editor)?;
    let id = "Slider_ShapeDetailTol";
    let start = hit(editor, id)?;
    let bounds = rect(&editor.tree(), id)?;
    let end = [bounds.x + bounds.width * 0.75, start[1]];
    press(editor, start);
    move_to(editor, end);
    require(shape(editor, ISLAND)?.spline_detail_tolerance != before.spline_detail_tolerance
        && editor.history() == (0, 0) && !editor.state.scene_dirty, "slider preview did not update the shape outside the history stack")?;
    editor.key(KeyCode::Escape, ModifiersState::empty());
    release(editor);
    require(shape(editor, ISLAND)? == before && editor.history() == (0, 0) && !editor.state.scene_dirty
        && capture::game(editor)? == initial, "Escape did not restore the slider preview")?;
    press(editor, start);
    move_to(editor, end);
    release(editor);
    require(shape(editor, ISLAND)?.spline_detail_tolerance != before.spline_detail_tolerance
        && editor.history() == (1, 0) && editor.state.scene_dirty, "slider release did not commit one transaction")?;
    shortcut(editor, KeyCode::KeyZ);
    require(shape(editor, ISLAND)? == before && editor.history() == (0, 1), "Undo slider did not restore the original shape")
}

pub(super) fn tangents(editor: &mut Editor) -> Result<Value> {
    edit(editor, 0, ISLAND)?;
    // Put the outgoing handle less than both pick radii from the anchor.
    update(editor, ISLAND, |shape| {
        let point = &mut shape.control_points[6];
        point.mode = SplineTangentMode::Continuous;
        point.left_tangent = [-0.5, 0.0];
        point.right_tangent = [0.035, 0.0];
    })?;
    let start = shape(editor, ISLAND)?.control_points[6];
    let origin = Vec2::from_array(start.position);
    let anchor = project(editor, ISLAND, start.position)?;
    let handle = project(editor, ISLAND, (origin + Vec2::from_array(start.right_tangent)).to_array())?;
    let distance = Vec2::from_array(handle).distance(Vec2::from_array(anchor));
    require(distance > 0.0 && distance < 6.0, format!("tangent overlap fixture separates handles by {distance} px"))?;
    editor.click_at(anchor);
    let to = project(editor, ISLAND, (origin + Vec2::new(0.6, 0.8)).to_array())?;
    press(editor, handle);
    move_to(editor, to);
    let point = shape(editor, ISLAND)?.control_points[6];
    require(point.position == start.position && close(point.right_tangent, [0.6, 0.8]) && close(point.left_tangent, [-0.3, -0.4]),
        format!("Continuous tangent did not win the anchor hit or keep opposite magnitude: {point:?}"))?;
    release(editor);
    editor.click("Seg_ShapeMode_Broken")?;
    let next = project(editor, ISLAND, (origin + Vec2::new(0.8, 0.5)).to_array())?;
    press(editor, to);
    move_to(editor, next);
    release(editor);
    let broken = shape(editor, ISLAND)?.control_points[6];
    require(broken.mode == SplineTangentMode::Broken && broken.left_tangent == point.left_tangent && close(broken.right_tangent, [0.8, 0.5]), "Broken tangent changed the opposite handle")?;
    editor.click("Seg_ShapeMode_Linear")?;
    let linear = shape(editor, ISLAND)?.control_points[6];
    require(linear.mode == SplineTangentMode::Linear && linear.left_tangent == broken.left_tangent && linear.right_tangent == broken.right_tangent, "Linear mode erased the stored tangents")?;
    editor.click("Seg_ShapeMode_Broken")?;
    require(shape(editor, ISLAND)?.control_points[6] == broken, "Linear→Broken did not restore the stored tangents")?;
    Ok(json!({"overlap_px": distance, "continuous_left": point.left_tangent, "continuous_right": point.right_tangent, "broken_left_preserved": true}))
}

pub(super) fn insert(editor: &mut Editor) -> Result<Value> {
    edit(editor, 0, ISLAND)?;
    let before = shape(editor, ISLAND)?;
    let cubic = spline_segment_2d(&before.control_points[6], &before.control_points[7]);
    let point = sample(cubic, 0.5);
    let at = project(editor, ISLAND, [point[0] as f32, point[1] as f32])?;
    editor.click_at(at);
    let after = shape(editor, ISLAND)?;
    require(after.control_points.len() == 10 && editor.history() == (1, 0), "clicking Scene midpoint did not insert exactly one point and one transaction")?;
    let halves = [spline_segment_2d(&after.control_points[6], &after.control_points[7]), spline_segment_2d(&after.control_points[7], &after.control_points[8])];
    let mut error = 0.0_f64;
    for (half, segment) in halves.into_iter().enumerate() {
        for step in 0..=64 {
            let t = f64::from(step) / 64.0;
            let a = sample(cubic, (half as f64 + t) * 0.5);
            let b = sample(segment, t);
            error = error.max((a[0] - b[0]).hypot(a[1] - b[1]));
        }
    }
    require(error < 1.0e-6 && close(after.control_points[7].position, [-4.2, 3.0]), format!("midpoint deformed cubic by {error}"))?;
    shortcut(editor, KeyCode::KeyZ);
    require(shape(editor, ISLAND)? == before && editor.history() == (0, 1), "Undo midpoint did not restore the exact shape")?;
    Ok(json!({"points_before": 9, "points_after": 10, "max_curve_error": error, "commit_count": 1}))
}

pub(super) fn min_three(editor: &mut Editor) -> Result<Value> {
    let name = "AcuteMiterBevelSpire";
    edit(editor, 0, name)?;
    let before = shape(editor, name)?;
    let at = project(editor, name, before.control_points[0].position)?;
    editor.click_at(at);
    editor.click("Btn_ShapeDeletePoint")?;
    require(shape(editor, name)? == before && editor.history() == (0, 0), "Inspector Delete changed a 3-point shape")?;
    editor.click_at(at);
    editor.key(KeyCode::Delete, ModifiersState::empty());
    require(before.control_points.len() == 3 && shape(editor, name)? == before && editor.history() == (0, 0) && !editor.state.scene_dirty,
        "Delete at 3 points did not preserve the entity and history")?;
    Ok(json!({"points": 3, "entity_preserved": true, "undo_delta": 0}))
}

pub(super) fn max_points(editor: &mut Editor) -> Result<Value> {
    edit(editor, 0, ISLAND)?;
    update(editor, ISLAND, |shape| {
        shape.control_points = (0..64).map(|index| {
            let angle = std::f32::consts::TAU * index as f32 / 64.0;
            SplineControlPoint2D { position: [angle.cos() * 5.0, angle.sin() * 5.0], ..Default::default() }
        }).collect();
    })?;
    let before = shape(editor, ISLAND)?;
    let history = editor.history();
    let middle = (Vec2::from_array(before.control_points[0].position) + Vec2::from_array(before.control_points[1].position)) * 0.5;
    let at = project(editor, ISLAND, middle.to_array())?;
    require(!editor.tree().iter().any(|(_, node)| node.name.starts_with("scene_view::sprite_shape_midpoint")), "Scene still shows insertion markers at 64 points")?;
    editor.click("Btn_ShapeInsertMidpoint")?;
    editor.click_at(at);
    require(shape(editor, ISLAND)? == before && editor.history() == history, "Scene midpoint inserted above 64 points")?;
    Ok(json!({"points": 64, "undo_delta": 0}))
}

fn close(a: [f32; 2], b: [f32; 2]) -> bool { Vec2::from_array(a).distance(Vec2::from_array(b)) <= 1.0e-4 }

fn sample(segment: SplineSegment2D, t: f64) -> [f64; 2] {
    let [a, b, c, d] = segment.control_points;
    let ab = a.lerp(b, t);
    let bc = b.lerp(c, t);
    let cd = c.lerp(d, t);
    ab.lerp(bc, t).lerp(bc.lerp(cd, t), t).to_array()
}
