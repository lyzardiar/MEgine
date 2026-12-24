use super::*;

pub(crate) fn members(world: &World, group: Entity) -> Vec<Entity> {
    let mut entries: Vec<_> = world.archetypes().iter().flat_map(|a| a.entities()).map(|entry| entry.id())
        .filter(|&e| Slot::ToggleGroup.resolve(world, e) == Ok(group)).collect();
    entries.sort_by_cached_key(|&member| preorder_key(world, member));
    entries
}

fn preorder_key(world: &World, mut e: Entity) -> Vec<(u32, usize, u32)> {
    let mut path = Vec::new();
    for _ in 0..world.entities().len() {
        path.push(order_key(world, e));
        let Some(parent) = world.get::<ParentEntity>(e) else { break; };
        e = parent.0;
    }
    path.reverse();
    path
}

fn effective_group(app: &App, group: Entity) -> Option<UiToggleGroup> {
    app.world.get::<UiToggleGroup>(group).copied().filter(|config| config.enabled && EditorState::is_entity_active(app, group))
}

pub(crate) fn switch_reason(app: &App, targets: &[Entity], on: bool) -> Option<&'static str> {
    let mut groups = std::collections::HashSet::new();
    for &owner in targets {
        let Ok(group) = Slot::ToggleGroup.resolve(&app.world, owner) else { continue; };
        let Some(config) = effective_group(app, group) else { continue; };
        if !EditorState::is_entity_active(app, owner) { continue; }
        if on {
            if !groups.insert(group) { return Some("Only one Toggle per group can be on."); }
        } else if !config.allow_switch_off { groups.insert(group); }
    }
    if on || groups.is_empty() { return None; }
    for entry in app.world.archetypes().iter().flat_map(|a| a.entities()) {
        let e = entry.id();
        if app.world.get::<UiToggle>(e).is_some_and(|v| v.is_on) && !targets.contains(&e) && EditorState::is_entity_active(app, e)
            && let Ok(group) = Slot::ToggleGroup.resolve(&app.world, e) { groups.remove(&group); }
        if groups.is_empty() { return None; }
    }
    Some("Allow Switch Off is disabled. Keep one Toggle on per group.")
}

// Compute one winner per affected group against the complete post-edit selection.
pub(super) fn edit_ops(app: &App, mut changes: Vec<(Entity, Option<UiToggle>)>) -> Vec<SceneOp> {
    let world = &app.world;
    let mut affected = Vec::new();
    let mut ops = Vec::new();
    let indices: std::collections::HashMap<_, _> = changes.iter().enumerate().map(|(i, (e, _))| (*e, i)).collect();
    for (e, value) in &changes {
        if value.as_ref().map(|v| v.is_on) == world.get::<UiToggle>(*e).map(|v| v.is_on) { continue; }
        if let Ok(group) = Slot::ToggleGroup.resolve(world, *e) && EditorState::is_entity_active(app, *e)
            && !affected.contains(&group) { affected.push(group); }
    }
    for group in affected {
        let Some(config) = effective_group(app, group) else { continue; };
        let active: Vec<_> = members(world, group).into_iter().filter(|&e| EditorState::is_entity_active(app, e)
            && indices.get(&e).is_none_or(|&i| changes[i].1.is_some())).collect();
        let checked = |e: Entity| world.get::<UiToggle>(e).is_some_and(|v| v.is_on);
        let winner = active.iter().copied().find(|e| indices.get(e).is_some_and(|&i| changes[i].1.as_ref().unwrap().is_on))
            .or_else(|| active.iter().copied().find(|e| !indices.contains_key(e) && checked(*e)))
            .or_else(|| if config.allow_switch_off { None } else { active.first().copied() });
        for e in active {
            let on = winner == Some(e);
            if let Some(&i) = indices.get(&e) { changes[i].1.as_mut().unwrap().is_on = on; }
            else if checked(e) != on {
                let mut other = world.get::<UiToggle>(e).unwrap().clone();
                other.is_on = on;
                ops.push(edit_op(e, Edit::Toggle(Some(other))));
            }
        }
    }
    ops.extend(changes.into_iter().filter(|(e, v)| world.get::<UiToggle>(*e) != v.as_ref()).map(|(e, v)| edit_op(e, Edit::Toggle(v))));
    ops
}

pub(super) fn switch(state: &mut EditorState, app: &mut App, owner: Entity) {
    let world = &app.world;
    let Some(mut value) = world.get::<UiToggle>(owner).cloned() else { return; };
    let mut ops = Vec::new();
    if let Ok(group) = Slot::ToggleGroup.resolve(world, owner)
        && let Some(config) = effective_group(app, group) && EditorState::is_entity_active(app, owner) {
        let checked = members(world, group).into_iter().filter(|&member| member != owner
            && EditorState::is_entity_active(app, member) && world.get::<UiToggle>(member).is_some_and(|toggle| toggle.is_on));
        if value.is_on && !config.allow_switch_off && checked.clone().next().is_none() {
            state.status_message = "Active member cannot be switched off while Allow Switch Off is false".into();
            return;
        }
        for member in checked.skip(usize::from(value.is_on)) {
            let mut other = world.get::<UiToggle>(member).unwrap().clone();
            other.is_on = false;
            ops.push(edit_op(member, Edit::Toggle(Some(other))));
        }
    }
    value.is_on = !value.is_on;
    ops.insert(0, edit_op(owner, Edit::Toggle(Some(value))));
    commit(state, app, "Change Toggle State", ops);
}

pub(super) fn group_ops(app: &App, group: Entity, config: UiToggleGroup) -> Vec<SceneOp> {
    let mut ops = vec![edit_op(group, Edit::ToggleGroup(Some(config)))];
    ops.extend(reconcile(app, group, config, None).1);
    ops
}

pub(super) fn bind_ops(app: &App, owner: Entity, mut toggle: UiToggle, group: Option<Entity>, add_group: bool) -> Vec<SceneOp> {
    let world = &app.world;
    let previous = Slot::ToggleGroup.resolve(world, owner).ok();
    toggle.group = group.map_or(Binding::Unassigned, |target| Binding::bind_in_world(world, target));
    let mut ops = Vec::new();
    if let Some(group) = group {
        let config = if add_group {
            let config = UiToggleGroup::default();
            ops.push(edit_op(group, Edit::ToggleGroup(Some(config))));
            Some(config)
        } else { effective_group(app, group) };
        if let Some(config) = config {
            let (winner, linked) = reconcile(app, group, config, Some((owner, Some(toggle.is_on))));
            ops.extend(linked);
            if winner == Some(owner) { toggle.is_on = true; }
        }
    }
    if let Some(previous) = previous.filter(|&old| Some(old) != group) && let Some(config) = effective_group(app, previous) {
        ops.extend(reconcile(app, previous, config, Some((owner, None))).1);
    }
    ops.push(edit_op(owner, Edit::Toggle(Some(toggle))));
    ops
}

fn reconcile(app: &App, group: Entity, config: UiToggleGroup, joining: Option<(Entity, Option<bool>)>) -> (Option<Entity>, Vec<SceneOp>) {
    if !config.enabled || !EditorState::is_entity_active(app, group) { return (None, Vec::new()); }
    let world = &app.world;
    let mut members: Vec<_> = members(world, group).into_iter().filter(|&entity| joining.is_none_or(|(e, _)| entity != e)
        && EditorState::is_entity_active(app, entity)).map(|e| (e, world.get::<UiToggle>(e).unwrap().is_on)).collect();
    let new_member = joining.and_then(|(e, on)| on.filter(|_| EditorState::is_entity_active(app, e)).map(|on| (e, on)));
    if let Some(member) = new_member { members.push(member); members.sort_by_cached_key(|&(e, _)| preorder_key(world, e)); }
    let winner = new_member.filter(|&(_, on)| on).or_else(|| members.iter().find(|(_, on)| *on).copied())
        .or_else(|| (!config.allow_switch_off).then(|| members.first().copied()).flatten()).map(|(e, _)| e);
    let ops = members.into_iter().filter(|&(e, on)| joining.is_none_or(|(owner, _)| owner != e) && (Some(e) == winner) != on).map(|(e, _)| {
        let mut value = world.get::<UiToggle>(e).unwrap().clone();
        value.is_on = Some(e) == winner;
        edit_op(e, Edit::Toggle(Some(value)))
    }).collect();
    (winner, ops)
}
