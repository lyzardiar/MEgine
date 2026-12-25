use super::*;
use winit::event::ElementState;

fn begin(ed: &mut Verification, p: [f32; 2], delta: [f32; 2], modifiers: ModifiersState) -> [f32; 2] {
    ed.controls.modifiers = modifiers;
    ed.pointer(p, ElementState::Pressed);
    ed.move_cursor([p[0] + delta[0] * 0.5, p[1] + delta[1] * 0.5]);
    let end = [p[0] + delta[0], p[1] + delta[1]];
    ed.move_cursor(end);
    end
}

fn release(ed: &mut Verification, p: [f32; 2]) {
    ed.pointer(p, ElementState::Released);
    ed.controls.modifiers = PLAIN;
}

fn center_target(ed: &mut Verification) -> Result<[f32; 2], Box<dyn std::error::Error>> {
    let tree = ed.tree();
    let r = rect(&tree, TARGET)?;
    ensure(near(r.width, 14.0) && near(r.height, 14.0), format!("unexpected target rect {r:?}"))?;
    let p = center(r);
    ensure(hover_name(&tree, p[0], p[1]) == TARGET, "target center did not beat other hit regions")?;
    Ok(p)
}

fn scene_config(ed: &mut Verification) -> Result<(UiRect, me_base::Vec3, f32), Box<dyn std::error::Error>> {
    Ok((rect(&ed.tree(), "scene_view")?, ed.state.cam_target, ed.state.cam_distance))
}

pub(super) fn rotate(ed: &mut Verification, evidence: &Evidence) -> VerifyResult {
    let host = open(ed, "K1_ThreeJointFree")?;
    angles(ed, host, &[0.0, 90.0, 0.0])?;
    pixels(ed, &[([180, 56], [255, 255, 0]), ([194, 70], [0, 0, 0])])?;
    ensure(find_named_rect(&ed.tree(), ROTATE).is_none(), "unconstrained tip exposes rotation ring")?;
    let config = scene_config(ed)?;
    evidence.state(ed, host, "free-f0-state")?;
    evidence.frame(ed, "free-f0", "scene_view")?;
    let host = open(ed, "K1_ThreeJointConstrained")?;
    angles(ed, host, &[0.0, 90.0, -90.0])?;
    pixels(ed, &[([180, 56], [0, 0, 0]), ([194, 70], [255, 255, 0])])?;
    let target = target(ed, host);
    let before = transform(ed, target);
    let undo = history(ed);
    let dirty = ed.state.scene_dirty;
    let c = center_target(ed)?;
    rect(&ed.tree(), ROTATE)?;
    ensure(scene_config(ed)? == config, "free and constrained Scene captures use different configurations")?;
    evidence.state(ed, host, "constrained-f0-state")?;
    evidence.frame(ed, "constrained-f0", "scene_view")?;
    let start = [c[0] + 22.0, c[1]];
    let phi = 38_f32.to_radians();
    let end = begin(ed, start, [22.0 * (phi.cos() - 1.0), -22.0 * phi.sin()], SHIFT);
    let after = transform(ed, target);
    let a = me_base::Quat::from_array(before.rotation);
    let b = me_base::Quat::from_array(after.rotation);
    ensure(near(a.angle_between(b).to_degrees().abs(), 45.0), "38-degree ring motion did not snap to 45 degrees")?;
    ensure(after.translation.map(f32::to_bits) == before.translation.map(f32::to_bits) && history(ed) == undo, "ring move translated target or wrote undo before release")?;
    let tip = geometry(ed, host)?.joints[2].direction;
    let x = b * me_base::Vec3::X;
    ensure(near(tip[0], x.x) && near(tip[1], x.y), "constrained tip did not follow target rotation in preview")?;
    ensure(scene_config(ed)? == config && label_under(&ed.tree(), "scene_view", "Tip +X"), "rotation preview changed Scene configuration or lost the rotation readout")?;
    evidence.write("rotation-motion", serde_json::json!({"start": start, "end": end, "motion_degrees": 38, "snapped_degrees": a.angle_between(b).to_degrees().abs()}))?;
    evidence.state(ed, host, "rotation-drag-state")?;
    evidence.frame(ed, "rotation-drag", "scene_view")?;
    key(ed, KeyCode::Escape, PLAIN);
    release(ed, end);
    ensure(same_transform(transform(ed, target), before) && history(ed) == undo && ed.state.scene_dirty == dirty && ed.state.selected == Some(host),
        "rotation Escape did not restore the exact author state")?;
    angles(ed, host, &[0.0, 90.0, -90.0])?;
    evidence.state(ed, host, "rotation-escape-state")
}

pub(super) fn translate(ed: &mut Verification, evidence: &Evidence) -> VerifyResult {
    let host = open(ed, "K2_OverReach")?;
    preview(ed, 0)?;
    assert_overreach(ed, host, [0.0, 2.0])?;
    ensure(label_under(&ed.tree(), "scene_view", "+1.00 u"), "Scene did not show the F0 overreach distance")?;
    pixels(ed, &[([156, 76], [255, 0, 0]), ([160, 58], [0, 255, 255]), ([160, 36], [0, 0, 0])])?;
    let config = scene_config(ed)?;
    evidence.state(ed, host, "overreach-f0-state")?;
    evidence.frame(ed, "overreach-f0", "scene_view")?;
    seek(ed, 15)?;
    assert_overreach(ed, host, [2.0, 0.0])?;
    ensure(label_under(&ed.tree(), "scene_view", "+1.00 u"), "Scene did not show the F15 overreach distance")?;
    pixels(ed, &[([168, 94], [255, 0, 0]), ([192, 95], [0, 255, 255]), ([175, 90], [255, 0, 0])])?;
    ensure(scene_config(ed)? == config, "F0 and F15 Scene captures use different configurations")?;
    evidence.state(ed, host, "overreach-f15-state")?;
    evidence.frame(ed, "overreach-f15", "scene_view")?;
    let entity = target(ed, host);
    let original = transform(ed, entity);
    let before = history(ed);
    let p = center_target(ed)?;
    let end = begin(ed, p, [27.0, -9.0], PLAIN);
    ensure(ed.state.ik2d_drag.is_none() && same_transform(transform(ed, entity), original), "drag preview overwrote a Timeline-driven target")?;
    release(ed, end);
    ensure(history(ed) == before && same_transform(transform(ed, entity), original), "drag committed a Timeline-driven target")?;
    click(ed, "Btn_Tl2dTogglePreview")?;
    let p = center_target(ed)?;
    let end = begin(ed, p, [27.0, -9.0], SHIFT);
    let moved = transform(ed, entity).translation;
    ensure(!near(moved[0], original.translation[0]) && moved[1..].iter().zip(&original.translation[1..]).all(|(&a, &b)| a.to_bits() == b.to_bits()),
        "Shift did not lock the dominant X axis and preserve Y/Z")?;
    key(ed, KeyCode::Escape, PLAIN);
    release(ed, end);
    ensure(same_transform(transform(ed, entity), original), "axis lock rollback changed target")?;

    let end = begin(ed, p, [27.0, -9.0], PLAIN);
    let unsnapped = transform(ed, entity).translation;
    key(ed, KeyCode::Escape, PLAIN);
    release(ed, end);
    let end = begin(ed, p, [27.0, -9.0], CTRL);
    let snapped = transform(ed, entity).translation;
    let grid = ed.state.snap_increment;
    ensure(snapped[..2].iter().zip(unsnapped).all(|(&a, b)| near(a, (b / grid).round() * grid))
        && snapped[2].to_bits() == original.translation[2].to_bits() && snapped != unsnapped, "Ctrl drag did not snap world XY to the configured grid")?;
    key(ed, KeyCode::Escape, PLAIN);
    release(ed, end);
    ensure(same_transform(transform(ed, entity), original), "grid snap rollback changed target")
}

fn assert_overreach(ed: &mut Verification, host: Entity, expected: [f32; 2]) -> VerifyResult {
    let g = geometry(ed, host)?;
    let [root, elbow] = [g.joints[0].position, g.joints[1].position];
    let tip = g.effectors[0].position;
    let distance = |a, b| me_base::Vec3::from_array(a).distance(me_base::Vec3::from_array(b));
    ensure(near(tip[0], expected[0]) && near(tip[1], expected[1]) && near(distance(root, elbow), 1.0) && near(distance(elbow, tip), 1.0),
        format!("overreach stretched a bone or stopped at the wrong point: {tip:?}"))
}

pub(super) fn priority(ed: &mut Verification, evidence: &Evidence) -> VerifyResult {
    let host = open(ed, "K2_InnerFold")?;
    let g = geometry(ed, host)?;
    ensure(near(g.effectors[0].position[0], 0.6) && near(g.effectors[0].position[1], 0.0), "unequal limbs did not stop at the inner radius")?;
    ensure(label_under(&ed.tree(), "scene_view", "Dead-Zone"), "Scene did not mark the inner dead zone")?;
    pixels(ed, &[([168, 94], [255, 0, 0]), ([175, 90], [0, 255, 255])])?;
    let entity = target(ed, host);
    let original = transform(ed, entity);
    let p = center_target(ed)?;
    let tree = ed.tree();
    let r = rect(&tree, TARGET)?;
    let mut grid = Vec::new();
    let pixel = |edge: f32| (edge - 0.5).ceil() as i32;
    for y in pixel(r.y)..pixel(r.y + r.height) {
        for x in pixel(r.x)..pixel(r.x + r.width) {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            grid.push((p, hover_name(&tree, p[0], p[1])));
        }
    }
    evidence.write("target_grid", serde_json::json!({"target": evidence::named_node(&tree, TARGET)?, "samples": grid}))?;
    ensure(!grid.is_empty() && grid.iter().all(|(_, hit)| hit == TARGET), "a target-grid sample was routed elsewhere")?;
    evidence.frame(ed, "inner-fold", "scene_view")?;
    let history_before = history(ed);
    evidence.state(ed, host, "before_drag")?;
    evidence.write("drag", serde_json::json!({"press": p, "delta": [18.0, -12.0]}))?;
    let end = begin(ed, p, [18.0, -12.0], PLAIN);
    ensure(ed.state.selected == Some(host) && !same_transform(original, transform(ed, entity)),
        "overlapping skin mesh took the target pointer or changed selection")?;
    ensure(history(ed) == history_before, "inner-fold drag committed on move")?;
    evidence.state(ed, host, "during_drag")?;
    key(ed, KeyCode::Escape, PLAIN);
    release(ed, end);
    ensure(same_transform(original, transform(ed, entity)) && history(ed) == history_before, "target drag rollback changed author state")?;
    evidence.state(ed, host, "after_escape")?;
    let host = open(ed, "K2_OverReach")?;
    preview(ed, 30)?;
    ensure(!label_under(&ed.tree(), "scene_view", "Dead-Zone"), "equal-length limbs incorrectly displayed an inner dead zone")?;
    evidence.frame(ed, "sharp-fold", "scene_view")?;
    angles(ed, host, &[-84.2608, 168.5217])
}

#[derive(Clone, Copy, Debug)]
enum Interrupt { Escape, Blur, Play, Undo, Redo, Save, View }

fn interrupt(ed: &mut Verification, mode: Interrupt, end: [f32; 2]) -> VerifyResult {
    match mode {
        Interrupt::Escape => key(ed, KeyCode::Escape, PLAIN),
        Interrupt::Blur => ed.controls.handle_window_focus_lost(&mut ed.state, &mut ed.app),
        Interrupt::Play => key(ed, KeyCode::KeyP, CTRL),
        Interrupt::Undo => key(ed, KeyCode::KeyZ, CTRL),
        Interrupt::Redo => key(ed, KeyCode::KeyY, CTRL),
        Interrupt::Save => key(ed, KeyCode::KeyS, CTRL),
        Interrupt::View => click(ed, "Scene2DBtn")?,
    }
    release(ed, end);
    if matches!(mode, Interrupt::Play) {
        ensure(ed.state.is_playing, "Play interruption did not start Play")?;
        click(ed, "PlayButton")?;
    }
    if matches!(mode, Interrupt::View) {
        ensure(!ed.state.scene_is_2d, "2D exit interruption did not switch view")?;
        enter_2d(ed)?;
    }
    Ok(())
}

pub(super) fn cancel(ed: &mut Verification) -> VerifyResult { transactions(ed, false) }
pub(super) fn weight(ed: &mut Verification) -> VerifyResult { transactions(ed, true) }

fn transactions(ed: &mut Verification, weight: bool) -> VerifyResult {
    let case = if weight { "K3_Weight05" } else { "K5_TargetLifecycle" };
    let mut host = open(ed, case)?;
    let mut entity = target(ed, host);
    let initial = transform(ed, entity);
    let settings = ik(ed, host).weight.to_bits();
    let start_history = history(ed);
    let start_dirty = ed.state.scene_dirty;
    let gesture = |ed: &mut Verification| -> Result<_, Box<dyn std::error::Error>> {
        if !weight { return Ok((center_target(ed)?, [27.0, -19.0])); }
        expand_ik(ed)?;
        reveal(ed, "Slider_IkGlobalWeight")?;
        let r = rect(&ed.tree(), "Slider_IkGlobalWeight")?;
        Ok((center(r), [-r.width * 0.31, 0.0]))
    };
    let changed = |ed: &Verification, host, entity| {
        if weight { ik(ed, host).weight.to_bits() != settings } else { !same_transform(transform(ed, entity), initial) }
    };
    let (p, delta) = gesture(ed)?;
    let end = begin(ed, p, delta, PLAIN);
    ensure(changed(ed, host, entity) && history(ed) == start_history && ed.state.scene_dirty == start_dirty,
        "drag should preview without creating undo or setting scene dirty")?;
    release(ed, end);
    ensure(changed(ed, host, entity) && history(ed) == (start_history.0 + 1, 0) && ed.state.scene_dirty, "pointer release did not commit exactly once")?;
    key(ed, KeyCode::KeyZ, CTRL);
    ensure(!changed(ed, host, entity) && history(ed) == (start_history.0, 1), "single Undo did not restore the drag")?;
    key(ed, KeyCode::KeyY, CTRL);
    ensure(changed(ed, host, entity), "single Redo did not replay the drag")?;

    let before = transform(ed, entity);
    let saved = super::super::capture_binding(ed, host).ok_or("missing committed IK binding")?;
    let expected_history = history(ed);
    let dirty = ed.state.scene_dirty;
    let baseline = geometry(ed, host)?.vertices;
    for mode in [Interrupt::Escape, Interrupt::Blur, Interrupt::Play, Interrupt::Undo, Interrupt::Redo, Interrupt::Save, Interrupt::View] {
        let (p, mut delta) = gesture(ed)?;
        delta[0] *= -0.65;
        let end = begin(ed, p, delta, PLAIN);
        ensure(history(ed) == expected_history && ed.state.scene_dirty == dirty && (if weight {
            ik(ed, host).weight.to_bits() != saved.weight.to_bits()
        } else { !same_transform(transform(ed, entity), before) }), "interruption did not start from a live, uncommitted preview")?;
        ensure(geometry(ed, host)?.vertices != baseline, "pointer motion did not change the evaluated mesh")?;
        interrupt(ed, mode, end).map_err(|error| format!("{mode:?}: {error}"))?;
        host = find_host(ed).ok_or("lost host after interruption")?;
        entity = target(ed, host);
        ensure(same_transform(transform(ed, entity), before) && ik(ed, host).weight.to_bits() == saved.weight.to_bits()
            && super::super::capture_binding(ed, host).as_ref() == Some(&saved) && ed.state.selected == Some(host)
            && history(ed) == expected_history && ed.state.scene_dirty == dirty,
            format!("{mode:?} did not preserve bits, selection, dirty flag and history"))?;
        let restored = geometry(ed, host)?.vertices;
        ensure(restored.len() == baseline.len() && restored.iter().zip(&baseline).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits)),
            format!("{mode:?} did not restore the evaluated mesh bit for bit"))?;
    }
    Ok(())
}
