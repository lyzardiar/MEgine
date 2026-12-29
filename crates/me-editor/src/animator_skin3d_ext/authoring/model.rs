use super::*;

pub(super) fn edit(node: &mut AnimatorStateNode, controller: &AnimatorController, clips: &[String], edit: Edit) -> Result<(&'static str, Option<usize>), String> {
    match edit {
        Edit::Mode(mode) => {
            if mode == Mode::of(node) { return Ok(("Set Animator 3D Motion Type", None)); }
            node.blend_tree_3d = create_tree(node, controller, clips, mode)?.map(Box::new);
            if mode != Mode::Single && (!node.duration.is_finite() || node.duration <= 0.0) { node.duration = 1.0; }
            Ok(("Set Animator 3D Motion Type", None))
        }
        Edit::Period(period) => {
            if !period.is_finite() || period <= 0.0 { return Err("Enter a cycle length greater than zero.".into()); }
            node.duration = period;
            Ok(("Set Animator 3D Cycle Length", None))
        }
        Edit::AddEvent | Edit::RemoveEvent(_) | Edit::EventType(..) | Edit::EventTick(..) | Edit::EventFunction(..) | Edit::EventValue(..) => edit_events(node, edit),
        _ => {
            let clip = default_clip(node, clips);
            let tree = node.blend_tree_3d.as_deref_mut().ok_or("Select a blend tree.")?;
            edit_tree(tree, clips, clip, edit)?;
            tree.canonicalize(&controller.parameters)?;
            Ok(("Edit Animator 3D Blend Tree", None))
        }
    }
}

fn default_clip<'a>(node: &AnimatorStateNode, clips: &'a [String]) -> Option<&'a str> {
    clips.iter().find(|clip| !clip.trim().is_empty() && **clip == node.motion)
        .or_else(|| clips.iter().find(|clip| !clip.trim().is_empty())).map(String::as_str)
}

fn create_tree(node: &AnimatorStateNode, controller: &AnimatorController, clips: &[String], mode: Mode) -> Result<Option<BlendTree3D>, String> {
    if mode == Mode::Single { return Ok(None); }
    let mut floats = float_names(controller);
    let parameter = floats.next().ok_or("Add a Float parameter in the Animator sidebar.")?;
    let first = default_clip(node, clips).ok_or("The bound model must contain a glTF clip.")?;
    let second = clips.iter().find(|clip| !clip.trim().is_empty() && clip.as_str() != first).map_or(first, String::as_str);
    let mut tree = match mode {
        Mode::Single => return Ok(None),
        Mode::Linear => BlendTree3D::Linear(BlendTree1D {
            parameter: parameter.into(),
            children: vec![BlendTreeChild1D { threshold: 0.0, clip: first.into() }, BlendTreeChild1D { threshold: 1.0, clip: second.into() }],
        }),
        Mode::Directional => BlendTree3D::Directional(BlendTree2DDirectional {
            parameter_x: parameter.into(),
            parameter_y: floats.next().ok_or("Add a second Float parameter for the Y axis.")?.into(),
            directions: vec![BlendTreeDirection2D { x: 1.0, y: 0.0, clip: first.into() }, BlendTreeDirection2D { x: 0.0, y: 1.0, clip: second.into() }],
            center: None,
        }),
    };
    tree.canonicalize(&controller.parameters)?;
    Ok(Some(tree))
}

fn edit_tree(tree: &mut BlendTree3D, clips: &[String], default: Option<&str>, edit: Edit) -> Result<(), String> {
    let default = || default.map(String::from).ok_or("The bound model must contain a glTF clip.");
    let bound_clip = |clip: String| if !clip.trim().is_empty() && clips.contains(&clip) { Ok(clip) } else { Err("That glTF clip is unavailable.") };
    let unavailable = "The blend tree row is unavailable.";
    match (tree, edit) {
        (BlendTree3D::Linear(tree), Edit::Parameter { y: false, name }) => tree.parameter = name,
        (BlendTree3D::Linear(tree), Edit::Threshold(row, threshold)) => tree.children.get_mut(row).ok_or(unavailable)?.threshold = threshold,
        (BlendTree3D::Linear(tree), Edit::Clip(ClipRow::Child(row), clip)) => tree.children.get_mut(row).ok_or(unavailable)?.clip = bound_clip(clip)?,
        (BlendTree3D::Linear(tree), Edit::AddChild) => {
            let threshold = (0..=tree.children.len()).map(|row| row as f32).find(|value| tree.children.iter().all(|child| child.threshold != *value)).ok_or("No free threshold.")?;
            tree.children.push(BlendTreeChild1D { threshold, clip: default()? });
        }
        (BlendTree3D::Linear(tree), Edit::RemoveChild(row)) if row < tree.children.len() => { tree.children.remove(row); }
        (BlendTree3D::Directional(tree), Edit::Parameter { y, name }) => {
            if y { tree.parameter_y = name; } else { tree.parameter_x = name; }
        }
        (BlendTree3D::Directional(tree), Edit::Direction(row, x, y)) => {
            let direction = tree.directions.get_mut(row).ok_or(unavailable)?;
            [direction.x, direction.y] = [x, y];
        }
        (BlendTree3D::Directional(tree), Edit::Clip(ClipRow::Child(row), clip)) => tree.directions.get_mut(row).ok_or(unavailable)?.clip = bound_clip(clip)?,
        (BlendTree3D::Directional(tree), Edit::Clip(ClipRow::Center, clip)) => tree.center = Some(bound_clip(clip)?),
        (BlendTree3D::Directional(tree), Edit::ClearCenter) => tree.center = None,
        (BlendTree3D::Directional(tree), Edit::AddChild) => {
            let y = (0..=tree.directions.len()).map(|row| row as f32).find(|value| tree.directions.iter().all(|child| {
                child.x <= 0.0 || f64::from(child.y) != f64::from(child.x) * f64::from(*value)
            })).ok_or("No free direction.")?;
            tree.directions.push(BlendTreeDirection2D { x: 1.0, y, clip: default()? });
        }
        (BlendTree3D::Directional(tree), Edit::RemoveChild(row)) if row < tree.directions.len() => { tree.directions.remove(row); }
        _ => return Err(unavailable.into()),
    }
    Ok(())
}

fn edit_events(node: &mut AnimatorStateNode, edit: Edit) -> Result<(&'static str, Option<usize>), String> {
    let events = &mut node.events_3d;
    let unavailable = "The event is unavailable.";
    let mut row = match edit {
        Edit::AddEvent => {
            if events.len() >= MAX_CLIP_EVENTS_2D { return Err(format!("Maximum {MAX_CLIP_EVENTS_2D} events per state.")); }
            let row = events.partition_point(|marker| marker.tick == 0);
            events.insert(row, AnimationEvent3D { tick: 0, slot: 0, function: "onAnimEvent".into(), param: Param::None });
            return Ok(("Add Animator 3D Event", Some(row)));
        }
        Edit::RemoveEvent(row) if row < events.len() => {
            events.remove(row);
            return Ok(("Remove Animator 3D Event", Some(row.min(events.len().saturating_sub(1)))));
        }
        Edit::EventType(row, param) => {
            let event = events.get_mut(row).ok_or(unavailable)?;
            if tl::events::param_kind(&event.param) == tl::events::param_kind(&param) { return Ok(("Edit Animator 3D Event", None)); }
            event.param = param;
            row
        }
        Edit::EventTick(row, tick) => {
            events.get_mut(row).ok_or(unavailable)?.tick = tick;
            row
        }
        Edit::EventFunction(row, function) => {
            events.get_mut(row).ok_or(unavailable)?.function = function;
            row
        }
        Edit::EventValue(row, param) => {
            events.get_mut(row).ok_or(unavailable)?.param = param;
            row
        }
        _ => return Err(unavailable.into()),
    };
    let marker = &mut events[row];
    marker.slot = 0;
    marker.validate(ANIMATION_TICKS_3D).map_err(|error| tl::events::marker_error(error, ANIMATION_TICKS_3D))?;
    let tick = marker.tick;
    let selected = events.iter().enumerate().filter(|(i, event)| event.tick < tick || event.tick == tick && *i < row).count();
    if selected != row {
        let marker = events.remove(row);
        events.insert(selected, marker);
        row = selected;
    }
    Ok(("Edit Animator 3D Event", Some(row)))
}
