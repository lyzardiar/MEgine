use super::*;
use crate::{controls_ctx::{hover_name, region_at}, state::{FocusedInput, OpenMenu}, workspace::find_rect};
use me_render::LodLevel;
use me_scene::{SceneOp, TransactionBatch, recalculate_lod_bounds};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

pub(super) struct Draft {
    pub(super) id: String,
    pub(super) text: String,
    replace: bool,
    original: String,
    before: Vec<(Entity, LodGroup)>,
    in_2d: bool,
}

pub(crate) fn same_group(before: &LodGroup, current: &LodGroup) -> bool {
    // A level is addressed by index. Reject drafts from a reordered group, even
    // if the new occupant has the same threshold. Allow repair of stored NaNs.
    before.local_diameter.to_bits() == current.local_diameter.to_bits()
        && before.local_center.map(f32::to_bits) == current.local_center.map(f32::to_bits)
        && before.fade_mode == current.fade_mode
        && before.levels.len() == current.levels.len()
        && before.levels.iter().zip(&current.levels).all(|(left, right)| {
            left.min_screen_height.to_bits() == right.min_screen_height.to_bits()
                && left.fade_transition_width.to_bits() == right.fade_transition_width.to_bits()
                && left.members == right.members
        })
}

pub(crate) fn attach_component(state: &mut EditorState, app: &mut App) {
    let target = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    state.close_menus();
    let Some(owner) = target.filter(|&owner| crate::inspector_actions::components::blocked(state, app, owner).is_empty()) else { return; };
    if app.world.get::<LodGroup>(owner).is_none() {
        let mut batch = TransactionBatch::set_lod_group(owner, LodGroup::default());
        batch.label = "Add LOD Group".into();
        state.commit_tx(app, batch);
    }
}

fn select_owner(state: &mut EditorState, owner: Entity) {
    if state.lod_inspector.owner != Some(owner) {
        state.lod_inspector.chooser_before = None;
        state.lod_inspector.owner = Some(owner);
        state.lod_inspector.draft = None;
        state.lod_inspector.chooser = None;
        state.lod_inspector.error = None;
        state.lod_inspector.focus = None;
    }
}

fn focus(state: &mut EditorState, id: &str, reveal: bool) {
    state.focus_panel = FocusPanel::Inspector;
    state.focused_input = FocusedInput::None;
    state.lod_inspector.focus = Some(id.to_owned());
    state.lod_inspector.reveal.set(reveal);
}

fn commit(state: &mut EditorState, app: &mut App, owner: Entity, next: LodGroup, id: &str) {
    if app.world.get::<LodGroup>(owner) == Some(&next) { return; }
    if state.commit_tx(app, TransactionBatch::set_lod_group(owner, next)).is_none() {
        error(state, id, "LOD Group edit rejected");
    } else {
        refresh_layout(state, app);
    }
}

fn refresh_layout(state: &EditorState, app: &App) {
    // A field blur may immediately activate another control in the same layout.
    for (owner, group) in state.lod_inspector.layout_groups.borrow_mut().iter_mut() {
        if let Some(current) = app.world.get::<LodGroup>(*owner) { *group = current.clone(); }
    }
}

fn error(state: &mut EditorState, id: &str, reason: &str) { state.lod_inspector.error = Some((id.to_owned(), reason.to_owned())); }

fn number(group: &LodGroup, id: &str) -> Option<String> {
    if let Some(index) = id.strip_prefix("LodGroup_Threshold_").and_then(|x| x.parse::<usize>().ok()) {
        return Some(percent_text(group.levels.get(index)?.min_screen_height));
    }
    if let Some(index) = id.strip_prefix("LodGroup_FadeWidth_").and_then(|x| x.parse::<usize>().ok()) {
        return Some(percent_text(group.levels.get(index)?.fade_transition_width));
    }
    if let Some(index) = id.strip_prefix("LodGroup_Center_").and_then(|x| x.parse::<usize>().ok()) {
        return group.local_center.get(index).map(ToString::to_string);
    }
    (id == "LodGroup_Diameter").then(|| group.local_diameter.to_string())
}

pub(super) fn common_number(groups: &[(Entity, LodGroup)], id: &str) -> Option<String> {
    let mut groups = groups.iter();
    let value = number(&groups.next()?.1, id)?;
    for (_, group) in groups {
        if number(group, id)? != value { return Some("—".into()); }
    }
    Some(value)
}

fn same_selection(state: &EditorState, groups: &[(Entity, LodGroup)]) -> bool {
    state.active_inspected_entity().is_some()
        && groups.iter().map(|(owner, _)| *owner).eq(state.inspected_entities().iter().copied())
}

fn same_groups(app: &App, groups: &[(Entity, LodGroup)]) -> bool {
    groups.iter().all(|(owner, before)| app.world.get::<LodGroup>(*owner).is_some_and(|current| same_group(before, current)))
}

fn layout_editable(state: &EditorState, owner: Entity) -> bool {
    state.active_inspected_entity() == Some(owner) && same_selection(state, &state.lod_inspector.layout_groups.borrow())
        && read_only(state, state.inspected_entities()).is_none()
}

fn set_number(group: &mut LodGroup, id: &str, value: f64) -> Result<(), &'static str> {
    if let Some(index) = id.strip_prefix("LodGroup_Threshold_").and_then(|x| x.parse::<usize>().ok()) {
        let level = group.levels.get_mut(index).ok_or("LOD level changed. Edit this value again.")?;
        level.min_screen_height = (value / 100.0) as f32;
        if !value.is_finite() || value <= 0.0 || value > 100.0 || !valid_lod_thresholds(group) {
            return Err("Enter a finite percent in (0, 100] strictly between adjacent thresholds.");
        }
    } else if let Some(index) = id.strip_prefix("LodGroup_FadeWidth_").and_then(|x| x.parse::<usize>().ok()) {
        let level = group.levels.get_mut(index).ok_or("LOD level changed. Edit this value again.")?;
        let ratio = (value / 100.0) as f32;
        if !value.is_finite() || !(0.0..=100.0).contains(&value) || !ratio.is_finite() || !(0.0..=1.0).contains(&ratio) {
            return Err("Enter a finite fade width percent in [0, 100].");
        }
        level.fade_transition_width = if ratio == 0.0 { 0.0 } else { ratio };
    } else {
        let value = value as f32;
        if id == "LodGroup_Diameter" {
            if !value.is_finite() || value <= 0.0 { return Err("Enter a finite positive diameter."); }
            group.local_diameter = value;
        } else if let Some(axis) = id.strip_prefix("LodGroup_Center_").and_then(|x| x.parse::<usize>().ok()).filter(|axis| *axis < 3) {
            if !value.is_finite() { return Err("Enter a finite center coordinate."); }
            group.local_center[axis] = value;
        }
    }
    Ok(())
}

fn confirm(state: &mut EditorState, app: &mut App) {
    let Some(draft) = state.lod_inspector.draft.take() else { return; };
    if draft.text == draft.original || state.focus_panel != FocusPanel::Inspector || state.focused_input != FocusedInput::None
        || state.active_modal != crate::state::ActiveModal::None { return; }
    let id = draft.id.as_str();
    state.lod_inspector.error = None;
    if draft.in_2d != state.scene_is_2d || state.lod_inspector.layout_owner.get() != state.lod_inspector.owner
        || !same_selection(state, &draft.before) || !same_groups(app, &draft.before) {
        error(state, id, "LOD Group changed. Edit this value again.");
        return;
    }
    if let Some(reason) = read_only(state, state.inspected_entities()) {
        error(state, id, reason);
        return;
    }
    let value = draft.text.trim().parse::<f64>().unwrap_or(f64::NAN);
    let mut batch = TransactionBatch { label: "Edit LOD Group".into(), ops: Vec::new() };
    for (owner, before) in draft.before {
        let mut next = before.clone();
        if let Err(reason) = set_number(&mut next, id, value) {
            error(state, id, reason);
            return;
        }
        if !same_group(&before, &next) { batch.ops.push(SceneOp::SetLodGroup { entity_bits: owner.to_bits(), group: next }); }
    }
    if batch.ops.is_empty() { return; }
    if state.commit_tx(app, batch).is_none() { error(state, id, "LOD Group edit rejected"); }
    else { refresh_layout(state, app); }
}

fn activate(state: &mut EditorState, app: &mut App, owner: Entity, id: &str) {
    let group = app.world.get::<LodGroup>(owner);
    let layout = state.lod_inspector.layout_groups.borrow();
    let stale_layout = state.lod_inspector.layout_2d.get() != state.scene_is_2d || !same_groups(app, &layout);
    let stale_choice = state.lod_inspector.chooser.is_some() && state.lod_inspector.chooser_before.as_ref()
        .is_none_or(|(old, mode)| *mode != state.scene_is_2d || group.is_none_or(|group| !same_group(old, group)));
    if stale_layout || stale_choice {
        drop(layout);
        if state.inspected_entities().len() > 1 { error(state, id, "LOD Group changed. Choose the control again."); }
        else {
            state.lod_inspector.cancel();
            state.log("WARN", "LOD Group changed. Choose the control again.");
        }
        return;
    }
    if let Some(original) = common_number(&layout, id) {
        if state.lod_inspector.draft.as_ref().is_none_or(|draft| draft.id != id) {
            state.lod_inspector.draft = Some(Draft { id: id.to_owned(), text: original.clone(), original, replace: true, in_2d: state.scene_is_2d, before: layout.clone() });
        }
        state.lod_inspector.chooser = None;
        return;
    }
    if id == FADE_MODE {
        let next_mode = next_fade_mode(&layout);
        let before = layout.clone();
        drop(layout);
        state.lod_inspector.draft = None;
        state.lod_inspector.chooser = None;
        state.lod_inspector.chooser_before = None;
        state.lod_inspector.error = None;
        let mut batch = TransactionBatch { label: "Edit LOD Fade Mode".into(), ops: Vec::new() };
        for (target, group) in before {
            if group.fade_mode != next_mode {
                let mut next = group;
                next.fade_mode = next_mode;
                batch.ops.push(SceneOp::SetLodGroup { entity_bits: target.to_bits(), group: next });
            }
        }
        if batch.ops.is_empty() { return; }
        if state.commit_tx(app, batch).is_none() { error(state, id, "LOD Group edit rejected"); }
        else { refresh_layout(state, app); }
        return;
    }
    if layout.len() != 1 { return; }
    drop(layout);
    let Some(mut group) = group.cloned() else { return; };
    state.lod_inspector.draft = None;
    let chooser = state.lod_inspector.chooser.take();
    state.lod_inspector.chooser_before = None;
    let choice = |prefix: &str| id.strip_prefix(prefix).and_then(|x| x.parse::<usize>().ok());
    match id {
        ADD_LEVEL => match next_threshold(&group) {
            Ok(min_screen_height) => group.levels.push(LodLevel { min_screen_height, fade_transition_width: 0.0, members: Vec::new() }),
            Err(reason) => { error(state, id, reason); return; }
        },
        RECALCULATE => {
            let Some((center, diameter)) = recalculate_lod_bounds(&app.world, owner, &group, |mesh| mesh_bounds(state, mesh)) else {
                error(state, id, "No valid mesh bounds");
                return;
            };
            group.local_center = center;
            group.local_diameter = diameter;
        }
        PREVIEW => {
            if chooser != Some(Chooser::Preview) && !state.scene_is_2d {
                state.lod_inspector.chooser = Some(Chooser::Preview);
                state.lod_inspector.chooser_before = Some((group, state.scene_is_2d));
            }
            return;
        }
        "LodGroup_PreviewAuto" if chooser == Some(Chooser::Preview) => {
            state.set_lod_scene_preview(app, owner, LodScenePreviewMode::Auto);
            focus(state, PREVIEW, true);
            return;
        }
        "LodGroup_PreviewCull" if chooser == Some(Chooser::Preview) => {
            state.set_lod_scene_preview(app, owner, LodScenePreviewMode::Cull);
            focus(state, PREVIEW, true);
            return;
        }
        _ => {
            if let Some(level) = choice("LodGroup_PreviewLevel_").filter(|level| *level < group.levels.len()) && chooser == Some(Chooser::Preview) {
                state.set_lod_scene_preview(app, owner, LodScenePreviewMode::Level(level));
                focus(state, PREVIEW, true);
                return;
            }
            if let Some(level) = choice("LodGroup_PickMember_").filter(|level| *level < group.levels.len()) {
                if chooser != Some(Chooser::Member(level)) {
                    state.lod_inspector.chooser = Some(Chooser::Member(level));
                    state.lod_inspector.chooser_before = Some((group, state.scene_is_2d));
                }
                return;
            }
            if let Some(level) = choice("LodGroup_RemoveLevel_").filter(|level| group.levels.len() > 1 && *level < group.levels.len()) {
                group.levels.remove(level);
                let focus_id = format!("LodGroup_Threshold_{}", level.min(group.levels.len() - 1));
                focus(state, &focus_id, true);
            } else if let Some((level, entity)) = pair(id, "LodGroup_ChooseMember_").and_then(|(level, bits)| Some((level, Entity::try_from_bits(bits)?)))
                && chooser == Some(Chooser::Member(level)) && level < group.levels.len()
            {
                let Ok(member) = lod_member_binding(&app.world, owner, entity) else { error(state, "LodGroup_Edit", "Member is no longer eligible"); return; };
                if group.levels.iter().flat_map(|level| &level.members).any(|bound| bound.stable_id() == member.stable_id()) { return; }
                group.levels[level].members.push(member);
                focus(state, &format!("LodGroup_PickMember_{level}"), true);
            } else if let Some((level, slot)) = pair(id, "LodGroup_RemoveMember_").and_then(|(level, slot)| Some((level, usize::try_from(slot).ok()?)))
                && let Some(row) = group.levels.get_mut(level) && slot < row.members.len()
            {
                row.members.remove(slot);
                focus(state, &format!("LodGroup_PickMember_{level}"), true);
            } else {
                if let Some(Chooser::Member(level)) = chooser { focus(state, &format!("LodGroup_PickMember_{level}"), true); }
                return;
            }
        }
    }
    commit(state, app, owner, group, "LodGroup_Edit");
}

fn pair(id: &str, prefix: &str) -> Option<(usize, u64)> {
    let (level, tail) = id.strip_prefix(prefix)?.split_once('_')?;
    Some((level.parse().ok()?, tail.parse().ok()?))
}

fn choice_is_open(id: &str, chooser: Option<Chooser>) -> bool {
    if id == "LodGroup_CancelChoice" { return matches!(chooser, Some(Chooser::Member(_))); }
    if let Some((level, _)) = pair(id, "LodGroup_ChooseMember_") { return chooser == Some(Chooser::Member(level)); }
    if id.starts_with("LodGroup_Preview") && id != PREVIEW { return chooser == Some(Chooser::Preview); }
    true
}

pub(crate) fn blur_number(state: &mut EditorState, app: &mut App) {
    if state.lod_inspector.draft.is_none() { return; }
    confirm(state, app);
    state.lod_inspector.focus = None;
    state.lod_inspector.reveal.set(false);
}

// Other component handlers can consume a press before the LOD pointer handler runs.
pub(crate) fn before_press(tree: &UiTree, [x, y]: [f32; 2], state: &mut EditorState, app: &mut App) {
    if state.lod_inspector.draft.is_none() { return; }
    if region_at(tree, x, y, &["InspectorBody"]).is_some() && !hover_name(tree, x, y).starts_with(PREFIX) {
        blur_number(state, app);
    }
}

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    if button != MouseButton::Left || event != ElementState::Pressed { return false; }
    let id = hover_name(tree, point[0], point[1]);
    let inside = region_at(tree, point[0], point[1], &["InspectorBody"]).is_some();
    let hit = inside && id.starts_with(PREFIX) && state.lod_inspector.order.borrow().contains(&id);
    if !hit {
        if inside { blur_number(state, app); }
        state.lod_inspector.draft = None;
        state.lod_inspector.chooser = None;
        state.lod_inspector.focus = None;
        return false;
    }
    let Some(owner) = state.lod_inspector.layout_owner.get().filter(|&owner| layout_editable(state, owner)) else {
        blur_number(state, app);
        return true;
    };
    if state.focused_input != FocusedInput::None {
        crate::keyboard::finish_text_focus(state, app);
        if state.focused_input != FocusedInput::None || !layout_editable(state, owner) { return true; }
    }
    select_owner(state, owner);
    if state.lod_inspector.draft.as_ref().is_some_and(|draft| draft.id == id) {
        focus(state, &id, false);
        return true;
    }
    state.lod_inspector.error = None;
    // Finish first, then read the new control's baseline from the updated world.
    confirm(state, app);
    if state.lod_inspector.error.is_some() && app.world.get::<LodGroup>(owner).and_then(|group| number(group, &id)).is_none() {
        // Do not also execute a structural operation on a rejected field exit.
        return true;
    }
    focus(state, &id, false);
    activate(state, app, owner, &id);
    true
}

pub(crate) fn text(state: &mut EditorState, input: &str) -> bool {
    if state.focus_panel != FocusPanel::Inspector || state.focused_input != FocusedInput::None
        || state.lod_inspector.draft.as_ref().is_some_and(|draft| draft.in_2d != state.scene_is_2d)
        || state.lod_inspector.owner.is_none_or(|owner| !layout_editable(state, owner) || state.lod_inspector.layout_owner.get() != Some(owner)) { return false; }
    let Some(draft) = &mut state.lod_inspector.draft else { return false; };
    if std::mem::take(&mut draft.replace) { draft.text.clear(); }
    draft.text.extend(input.chars().filter(|ch| !ch.is_control()).take(64_usize.saturating_sub(draft.text.len())));
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, input: Option<&str>, ctrl: bool, shift: bool, alt: bool) -> bool {
    if state.focus_panel != FocusPanel::Inspector || state.focused_input != FocusedInput::None || !matches!(state.open_menu, OpenMenu::None)
        || state.active_modal != crate::state::ActiveModal::None { return false; }
    let Some(owner) = state.lod_inspector.layout_owner.get()
        .filter(|&owner| layout_editable(state, owner)) else {
        if state.lod_inspector.draft.is_some() && matches!(code, Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Tab)) && !ctrl && !alt {
            blur_number(state, app);
            return true;
        }
        if state.lod_inspector.draft.take().is_some() && code == Some(KeyCode::Escape) { return true; }
        state.lod_inspector.focus = None;
        state.lod_inspector.chooser = None;
        return false;
    };
    if state.lod_inspector.has_focus() && state.lod_inspector.owner != Some(owner) {
        select_owner(state, owner);
        return false;
    }
    let was_focused = state.lod_inspector.focus.is_some();
    if !was_focused && code != Some(KeyCode::Tab) { return false; }
    select_owner(state, owner);
    let chooser = state.lod_inspector.chooser;
    let order: Vec<_> = state.lod_inspector.order.borrow().iter().filter(|id| choice_is_open(id, chooser)).cloned().collect();
    if order.is_empty() { return false; }
    let active = state.lod_inspector.focus.as_ref().and_then(|id| order.iter().position(|candidate| candidate == id));
    match code {
        Some(KeyCode::Tab) if !ctrl && !alt => {
            let editing = state.lod_inspector.draft.is_some();
            confirm(state, app);
            let index = match (active, shift) {
                (Some(index), true) => (index + order.len() - 1) % order.len(),
                (Some(index), false) => (index + 1) % order.len(),
                (None, true) => order.len() - 1,
                (None, false) => 0,
            };
            let target = &order[index];
            focus(state, target, true);
            if editing && app.world.get::<LodGroup>(owner).and_then(|group| number(group, target)).is_some() {
                activate(state, app, owner, target);
            }
            true
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) if !ctrl && !alt && active.is_some() => {
            state.lod_inspector.error = None;
            if state.lod_inspector.draft.is_some() { confirm(state, app); }
            else { activate(state, app, owner, &order[active.unwrap()]); }
            true
        }
        Some(KeyCode::Space) if !ctrl && !alt && state.lod_inspector.draft.is_none() && active.is_some() => {
            state.lod_inspector.error = None;
            activate(state, app, owner, &order[active.unwrap()]);
            true
        }
        Some(KeyCode::Escape) => {
            if state.lod_inspector.draft.take().is_some() { return true; }
            if let Some(chooser) = state.lod_inspector.chooser.take() {
                let id = match chooser { Chooser::Member(level) => format!("LodGroup_PickMember_{level}"), Chooser::Preview => PREVIEW.into() };
                focus(state, &id, true);
                return true;
            }
            false
        }
        Some(KeyCode::KeyZ | KeyCode::KeyY) if ctrl && !alt => {
            // An untouched field opened by a click or Tab must not eat scene Undo.
            state.lod_inspector.draft.take().is_some_and(|draft| draft.text != draft.original)
        }
        _ if state.lod_inspector.draft.is_some() => {
            if code == Some(KeyCode::KeyA) && ctrl { state.lod_inspector.draft.as_mut().unwrap().replace = true; }
            else if matches!(code, Some(KeyCode::Backspace | KeyCode::Delete)) {
                let draft = state.lod_inspector.draft.as_mut().unwrap();
                if std::mem::take(&mut draft.replace) { draft.text.clear(); } else { draft.text.pop(); }
            } else if !ctrl && !alt && let Some(input) = input { text(state, input); }
            true
        }
        _ => false,
    }
}

pub(crate) fn reveal(tree: &mut UiTree, state: &EditorState) -> bool {
    if !state.lod_inspector.reveal.replace(false) { return false; }
    let Some(body) = find_rect(tree, "InspectorBody") else { return false; };
    let Some(field) = state.lod_inspector.focus.as_ref().and_then(|id| find_rect(tree, id)) else { return false; };
    let delta = if field.y < body.y { field.y - body.y } else { (field.y + field.height - body.y - body.height).max(0.0) };
    crate::inspector_camera_stack_2d::shift_inspector_scroll(tree, state, delta, body)
}
