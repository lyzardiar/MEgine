use super::*;
use me_anim::controller::{BlendTree2DDirectional, BlendTreeDirection2D};

#[derive(Default)]
pub(super) struct Editor {
    pub draft: Option<BlendTree2DDirectional>,
    pub xy: Option<(usize, [String; 2])>,
}

pub(super) fn tree<'a>(state: &'a EditorState, node: &'a AnimatorStateNode) -> Option<&'a BlendTree2DDirectional> {
    if state.animator2d.blend.draft.is_some() { return None; }
    state.animator2d.blend.directional.draft.as_ref().or(node.blend_tree_2d_directional.as_ref())
}

fn current<'a>(state: &'a EditorState, app: &'a App) -> Option<&'a BlendTree2DDirectional> {
    tree(state, controller(state, app)?.states.get(selected(state)?)?)
}

pub(in crate::inspector_anim2d) fn references_parameter(node: &AnimatorStateNode, name: &str) -> bool {
    node.blend_tree_1d.as_ref().is_some_and(|tree| tree.parameter == name)
        || node.blend_tree_2d_directional.as_ref().is_some_and(|tree| tree.parameter_x == name || tree.parameter_y == name)
}

pub(super) fn author_issue(state: &EditorState, ctrl: &AnimatorController, tree: &BlendTree2DDirectional) -> Option<String> {
    tree.validate(&ctrl.parameters).err().or_else(|| missing_clip(state, tree))
}

fn missing_clip(state: &EditorState, tree: &BlendTree2DDirectional) -> Option<String> {
    tree.references().find_map(|(field, clip)| (!events::stored_clip_available(state, clip)).then(|| format!("{field}: select an available 2D Clip")))
}

fn commit(state: &mut EditorState, app: &mut App, mut candidate: BlendTree2DDirectional, target: &str) {
    let Some((index, ctrl)) = selected(state).zip(controller(state, app)) else { return };
    if ctrl.states.get(index).is_none() { return; }
    if let Some(message) = missing_clip(state, &candidate) { error(state, target, message); return; }
    let order = match candidate.canonicalize(&ctrl.parameters) {
        Ok(order) => order,
        Err(message) => { error(state, target, message); return; }
    };
    let focus = indexed(target, "Input_AnimBt").or_else(|| indexed(target, "AnimBt")).and_then(|(_, row)| {
        let (prefix, _) = target.rsplit_once('_')?;
        Some(format!("{prefix}_{}", order.iter().position(|&old| row == old)?))
    });
    if edit_controller(state, app, |_, ctrl| {
        let node = &mut ctrl.states[index];
        node.blend_tree_2d_directional = Some(candidate);
        node.blend_tree_1d = None;
    }).is_some() {
        state.animator2d.blend.directional = Editor::default();
        state.animator2d.blend.error = None;
        set_focus(state, focus.as_deref().unwrap_or(target));
    }
}

fn change(state: &mut EditorState, app: &mut App, target: &str, edit: impl FnOnce(&mut BlendTree2DDirectional) -> Option<()>) {
    let Some(mut candidate) = current(state, app).cloned() else { return };
    if edit(&mut candidate).is_none() { return; }
    if state.animator2d.blend.directional.draft.is_some() {
        state.animator2d.blend.directional.draft = Some(candidate);
        state.animator2d.blend.error = None;
        set_focus(state, target);
    } else { commit(state, app, candidate, target); }
}

fn start(state: &mut EditorState, app: &App, add: bool) {
    if state.animator2d.blend.draft.is_some() { return; }
    let Some((index, ctrl)) = selected(state).zip(controller(state, app)) else { return };
    let Some(node) = ctrl.states.get(index) else { return };
    let mut draft = if let Some(existing) = current(state, app) { existing.clone() } else {
        let mut names = ctrl.parameters.iter().filter(|param| valid_float(&ctrl.parameters, &param.name)).map(|param| param.name.clone());
        let blank = || node.motion_2d.clone().unwrap_or(ClipRef { guid: AssetGuid::ZERO, path: String::new() });
        BlendTree2DDirectional {
            parameter_x: names.next().unwrap_or_default(), parameter_y: names.next().unwrap_or_default(), center: None,
            directions: vec![BlendTreeDirection2D { x: 1.0, y: 0.0, clip: blank() }, BlendTreeDirection2D { x: 0.0, y: 1.0, clip: blank() }],
        }
    };
    if add { draft.directions.push(BlendTreeDirection2D { x: 0.0, y: 0.0, clip: ClipRef { guid: AssetGuid::ZERO, path: String::new() } }); }
    let focus = if add { format!("Input_AnimBtDirX_{}", draft.directions.len() - 1) } else { "AnimBtDirAxis_0".into() };
    state.animator2d.blend.draft = None;
    state.animator2d.blend.adding = false;
    state.animator2d.blend.directional = Editor { draft: Some(draft), xy: None };
    state.animator2d.blend.error = None;
    set_focus(state, &focus);
}

pub(super) fn coordinate(id: &str) -> Option<(usize, usize)> {
    let (axis, row) = indexed(id, "Input_AnimBtDir")?;
    match axis { "X" => Some((row, 0)), "Y" => Some((row, 1)), _ => None }
}

pub(super) fn coordinates(state: &EditorState, row: usize, direction: &BlendTreeDirection2D) -> [String; 2] {
    state.animator2d.blend.directional.xy.as_ref().filter(|(index, _)| *index == row).map(|(_, values)| values.clone())
        .unwrap_or_else(|| [direction.x.to_string(), direction.y.to_string()])
}

pub(super) fn stage(state: &mut EditorState, app: &App, field: &str) {
    let Some((row, axis)) = coordinate(field) else { return };
    let Some(child) = current(state, app).and_then(|tree| tree.directions.get(row)) else { return };
    let mut values = coordinates(state, row, child);
    values[axis] = state.numeric_draft.clone();
    state.animator2d.blend.directional.xy = Some((row, values));
}

pub(super) fn finish(state: &mut EditorState, app: &mut App, target: &str) {
    let Some((row, values)) = state.animator2d.blend.directional.xy.take() else { return };
    let parsed = values.each_ref().map(|value| value.trim().parse::<f32>().ok().filter(|value| value.is_finite()));
    if let [Some(x), Some(y)] = parsed {
        change(state, app, target, |tree| { let child = tree.directions.get_mut(row)?; child.x = x; child.y = y; Some(()) });
    } else { error(state, target, "Enter finite X and Y coordinates"); }
    if state.animator2d.blend.error.is_some() { state.animator2d.blend.directional.xy = Some((row, values)); }
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some((row, axis)) = coordinate(id) {
        if let Some(child) = current(state, app).and_then(|tree| tree.directions.get(row)) {
            let value = coordinates(state, row, child)[axis].clone();
            state.animator2d.blend.error = None;
            tl::focus_field(state, id, value);
        }
        return true;
    }
    match id {
        "AnimBtDirEnable" | "AnimBtDirAdd" => start(state, app, id == "AnimBtDirAdd"),
        "AnimBtDirApply" => if let Some(draft) = state.animator2d.blend.directional.draft.clone() { commit(state, app, draft, "AnimBtDirApply"); },
        "AnimBtDirClear" => change(state, app, "AnimBtDirCenter", |tree| { tree.center = None; Some(()) }),
        "AnimBtDirCenter" => if current(state, app).is_some() { open_picker(state, id); },
        _ => {
            let Some((action, index)) = indexed(id, "AnimBtDir") else { return false };
            match action {
                "Axis" if index < 2 && current(state, app).is_some() => open_picker(state, id),
                "Clip" if current(state, app).is_some_and(|tree| index < tree.directions.len()) => open_picker(state, id),
                "Remove" => {
                    let Some(len) = current(state, app).map(|tree| tree.directions.len()) else { return true };
                    if len <= 2 { error(state, id, "Keep at least two directions"); }
                    else { change(state, app, &format!("Input_AnimBtDirX_{}", index.min(len - 2)), |tree| {
                        if index >= tree.directions.len() { return None; }
                        tree.directions.remove(index);
                        Some(())
                    }); }
                }
                "SetCenter" => if let Some(clip) = clip_at(state, index) {
                    change(state, app, "AnimBtDirCenter", |tree| { tree.center = Some(clip); Some(()) });
                },
                _ => if let Some((kind, row)) = indexed(action, "Set") {
                    if kind == "Axis" && row < 2 && let Some(name) = float_parameter(state, app, index) {
                        change(state, app, &format!("AnimBtDirAxis_{row}"), |tree| {
                            if (row == 0 && tree.parameter_y == name) || (row == 1 && tree.parameter_x == name) {
                                std::mem::swap(&mut tree.parameter_x, &mut tree.parameter_y);
                            } else if row == 0 { tree.parameter_x = name; }
                            else { tree.parameter_y = name; }
                            Some(())
                        });
                    } else if kind == "Clip" && let Some(clip) = clip_at(state, index) {
                        change(state, app, &format!("AnimBtDirClip_{row}"), |tree| { tree.directions.get_mut(row)?.clip = clip; Some(()) });
                    }
                },
            }
        }
    }
    true
}

pub(super) fn clip_at(state: &EditorState, index: usize) -> Option<ClipRef> {
    state.asset_index.get(index).filter(|asset| !asset.is_dir && tl::is_clip(&asset.path) && asset.path.is_file())
        .and_then(|asset| tl::clip_reference(state, &asset.path))
}

pub(super) fn picker(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    use crate::menu_engine::{item, item_ex};
    let tree = current(state, app)?;
    let mut entries: Vec<_> = if let Some(("Axis", axis)) = indexed(anchor, "AnimBtDir") {
        if axis >= 2 { return None; }
        let ctrl = controller(state, app)?;
        let active = if axis == 0 { &tree.parameter_x } else { &tree.parameter_y };
        ctrl.parameters.iter().enumerate().filter(|(_, param)| valid_float(&ctrl.parameters, &param.name))
            .map(|(index, param)| item_ex(format!("AnimBtDirSetAxis_{axis}_{index}"), None, &param.name, "", true, active == &param.name)).collect()
    } else {
        let prefix = if anchor == "AnimBtDirCenter" { "AnimBtDirSetCenter".into() }
            else if let Some(("Clip", row)) = indexed(anchor, "AnimBtDir") && row < tree.directions.len() { format!("AnimBtDirSetClip_{row}") }
            else { return None };
        let stamp = super::clip_stamp(state)?;
        state.asset_index.iter().enumerate().filter(|(_, asset)| !asset.is_dir && tl::is_clip(&asset.path))
            .map(|(index, asset)| item(format!("{prefix}_{index}@{stamp}"), None, &asset.name, "")).collect()
    };
    if entries.is_empty() { entries.push(item_ex("AnimBtDirNone", None, "No matching assets or parameters", "", false, false)); }
    Some(tl::paginate_by(state, entries, state.animator2d.blend.picker_page_size.get().max(1)))
}
