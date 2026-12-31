use super::*;
use me_anim::controller::{BlendTree2DDirectional, BlendTree2DFreeformCartesian, BlendTreeDirection2D};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Directional,
    Cartesian,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self { Self::Directional => "2D Directional", Self::Cartesian => "2D Freeform Cartesian" }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Draft {
    Directional(BlendTree2DDirectional),
    Cartesian(BlendTree2DFreeformCartesian),
}

#[derive(Clone, Copy)]
pub(super) struct Tree<'a> {
    pub mode: Mode,
    pub axes: [&'a str; 2],
    pub points: &'a [BlendTreeDirection2D],
    pub center: Option<&'a ClipRef>,
}

impl<'a> From<&'a BlendTree2DDirectional> for Tree<'a> {
    fn from(tree: &'a BlendTree2DDirectional) -> Self {
        Self { mode: Mode::Directional, axes: [&tree.parameter_x, &tree.parameter_y], points: &tree.directions, center: tree.center.as_ref() }
    }
}

impl<'a> From<&'a BlendTree2DFreeformCartesian> for Tree<'a> {
    fn from(tree: &'a BlendTree2DFreeformCartesian) -> Self {
        Self { mode: Mode::Cartesian, axes: [&tree.parameter_x, &tree.parameter_y], points: &tree.points, center: None }
    }
}

impl Draft {
    fn view(&self) -> Tree<'_> {
        match self { Self::Directional(tree) => tree.into(), Self::Cartesian(tree) => tree.into() }
    }

    fn points(&mut self) -> &mut Vec<BlendTreeDirection2D> {
        match self { Self::Directional(tree) => &mut tree.directions, Self::Cartesian(tree) => &mut tree.points }
    }

    fn set_axis(&mut self, axis: usize, name: String) {
        let [x, y] = match self {
            Self::Directional(tree) => [&mut tree.parameter_x, &mut tree.parameter_y],
            Self::Cartesian(tree) => [&mut tree.parameter_x, &mut tree.parameter_y],
        };
        if axis == 0 && *y == name || axis == 1 && *x == name { std::mem::swap(x, y); }
        else if axis == 0 { *x = name; } else { *y = name; }
    }
}

#[derive(Default)]
pub(super) struct Editor {
    pub draft: Option<Draft>,
    pub xy: Option<(usize, [String; 2])>,
}

fn authored(node: &AnimatorStateNode) -> Option<Tree<'_>> {
    node.blend_tree_2d_cartesian.as_ref().map(Tree::from).or_else(|| node.blend_tree_2d_directional.as_ref().map(Tree::from))
}

pub(super) fn tree<'a>(state: &'a EditorState, node: &'a AnimatorStateNode) -> Option<Tree<'a>> {
    if state.animator2d.blend.draft.is_some() { return None; }
    state.animator2d.blend.directional.draft.as_ref().map(Draft::view).or_else(|| authored(node))
}

fn current<'a>(state: &'a EditorState, app: &'a App) -> Option<Tree<'a>> {
    tree(state, controller(state, app)?.states.get(selected(state)?)?)
}

fn candidate(state: &EditorState, app: &App) -> Option<Draft> {
    let node = controller(state, app)?.states.get(selected(state)?)?;
    state.animator2d.blend.directional.draft.clone().or_else(|| {
        node.blend_tree_2d_cartesian.clone().map(Draft::Cartesian).or_else(|| node.blend_tree_2d_directional.clone().map(Draft::Directional))
    })
}

pub(in crate::inspector_anim2d) fn references_parameter(node: &AnimatorStateNode, name: &str) -> bool {
    node.blend_tree_1d.as_ref().is_some_and(|tree| tree.parameter == name)
        || node.blend_tree_2d_directional.as_ref().is_some_and(|tree| tree.parameter_x == name || tree.parameter_y == name)
        || node.blend_tree_2d_cartesian.as_ref().is_some_and(|tree| tree.parameter_x == name || tree.parameter_y == name)
}

pub(super) fn author_issue(state: &EditorState, ctrl: &AnimatorController, node: &AnimatorStateNode) -> Option<String> {
    let count = [node.blend_tree_1d.is_some(), node.blend_tree_2d_directional.is_some(), node.blend_tree_2d_cartesian.is_some()].into_iter().filter(|&set| set).count();
    if count > 1 { return Some("Multiple Motion trees are configured".into()); }
    if let Some(tree) = &node.blend_tree_2d_cartesian {
        tree.validate(&ctrl.parameters).err().or_else(|| missing_clip(state, tree.references()))
    } else if let Some(tree) = &node.blend_tree_2d_directional {
        tree.validate(&ctrl.parameters).err().or_else(|| missing_clip(state, tree.references()))
    } else { None }
}

fn missing_clip<'a>(state: &EditorState, mut refs: impl Iterator<Item = (String, &'a ClipRef)>) -> Option<String> {
    refs.find_map(|(field, clip)| (!events::stored_clip_available(state, clip)).then(|| format!("{field}: select an available 2D Clip")))
}

fn commit(state: &mut EditorState, app: &mut App, mut candidate: Draft, target: &str) {
    let Some((index, ctrl)) = selected(state).zip(controller(state, app)) else { return };
    if ctrl.states.get(index).is_none() { return; }
    let result = match &mut candidate {
        Draft::Directional(tree) => match missing_clip(state, tree.references()) {
            Some(message) => Err(message),
            None => tree.canonicalize(&ctrl.parameters).map(Some),
        },
        Draft::Cartesian(tree) => match missing_clip(state, tree.references()) {
            Some(message) => Err(message),
            None => tree.validate(&ctrl.parameters).map(|_| None),
        },
    };
    let order = match result { Ok(order) => order, Err(message) => { error(state, target, message); return; } };
    let focus = order.and_then(|order| {
        let (_, row) = indexed(target, "Input_AnimBt").or_else(|| indexed(target, "AnimBt"))?;
        let (prefix, _) = target.rsplit_once('_')?;
        Some(format!("{prefix}_{}", order.iter().position(|&old| row == old)?))
    });
    if edit_controller(state, app, |_, ctrl| {
        let node = &mut ctrl.states[index];
        let (directional, cartesian) = match candidate {
            Draft::Directional(tree) => (Some(tree), None),
            Draft::Cartesian(tree) => (None, Some(tree)),
        };
        node.blend_tree_2d_directional = directional;
        node.blend_tree_2d_cartesian = cartesian;
        node.blend_tree_1d = None;
    }).is_some() {
        state.animator2d.blend.directional = Editor::default();
        state.animator2d.blend.error = None;
        set_focus(state, focus.as_deref().unwrap_or(target));
    }
}

fn change(state: &mut EditorState, app: &mut App, target: &str, edit: impl FnOnce(&mut Draft) -> Option<()>) {
    let Some(mut candidate) = candidate(state, app) else { return };
    if edit(&mut candidate).is_none() { return; }
    if state.animator2d.blend.directional.draft.is_some() {
        state.animator2d.blend.directional.draft = Some(candidate);
        state.animator2d.blend.error = None;
        set_focus(state, target);
    } else { commit(state, app, candidate, target); }
}

fn start(state: &mut EditorState, app: &App, mode: Option<Mode>) {
    if state.animator2d.blend.draft.is_some() { return; }
    let Some((index, ctrl)) = selected(state).zip(controller(state, app)) else { return };
    let Some(node) = ctrl.states.get(index) else { return };
    let empty = || ClipRef { guid: AssetGuid::ZERO, path: String::new() };
    let mut draft = if let Some(mode) = mode {
        let initial = || {
            let mut names = ctrl.parameters.iter().filter(|param| valid_float(&ctrl.parameters, &param.name)).map(|param| param.name.clone());
            let clip = || node.motion_2d.clone().unwrap_or_else(empty);
            let second = match mode { Mode::Directional => [0.0, 1.0], Mode::Cartesian => [0.0, 0.0] };
            let points = [[1.0, 0.0], second].into_iter().map(|[x, y]| BlendTreeDirection2D { x, y, clip: clip() }).collect();
            ([names.next().unwrap_or_default(), names.next().unwrap_or_default()], points, None)
        };
        let ([parameter_x, parameter_y], mut points, mut center) = authored(node)
            .map_or_else(initial, |tree| (tree.axes.map(str::to_owned), tree.points.to_vec(), tree.center.cloned()));
        match mode {
            Mode::Directional => {
                if center.is_none() && let Some(index) = points.iter().position(|p| p.x == 0.0 && p.y == 0.0) { center = Some(points.remove(index).clip); }
                Draft::Directional(BlendTree2DDirectional { parameter_x, parameter_y, directions: points, center })
            }
            Mode::Cartesian => {
                if let Some(clip) = center { points.push(BlendTreeDirection2D { x: 0.0, y: 0.0, clip }); }
                Draft::Cartesian(BlendTree2DFreeformCartesian { parameter_x, parameter_y, points })
            }
        }
    } else {
        let Some(draft) = candidate(state, app) else { return };
        draft
    };
    if mode.is_none() {
        if draft.view().mode == Mode::Cartesian && draft.view().points.len() >= 32 { error(state, "AnimBtDirAdd", "Keep at most 32 points"); return; }
        draft.points().push(BlendTreeDirection2D { x: 0.0, y: 0.0, clip: empty() });
    }
    let focus = if mode.is_none() { format!("Input_AnimBtDirX_{}", draft.view().points.len() - 1) } else { "AnimBtDirAxis_0".into() };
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
    let Some(child) = current(state, app).and_then(|tree| tree.points.get(row)) else { return };
    let mut values = coordinates(state, row, child);
    values[axis] = state.numeric_draft.clone();
    state.animator2d.blend.directional.xy = Some((row, values));
}

pub(super) fn finish(state: &mut EditorState, app: &mut App, target: &str) {
    let Some((row, values)) = state.animator2d.blend.directional.xy.take() else { return };
    let parsed = values.each_ref().map(|value| value.trim().parse::<f32>().ok().filter(|value| value.is_finite()));
    if let [Some(x), Some(y)] = parsed {
        change(state, app, target, |tree| { let child = tree.points().get_mut(row)?; child.x = x; child.y = y; Some(()) });
    } else { error(state, target, "Enter finite X and Y coordinates"); }
    if state.animator2d.blend.error.is_some() { state.animator2d.blend.directional.xy = Some((row, values)); }
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some((row, axis)) = coordinate(id) {
        if let Some(child) = current(state, app).and_then(|tree| tree.points.get(row)) {
            let value = coordinates(state, row, child)[axis].clone();
            state.animator2d.blend.error = None;
            tl::focus_field(state, id, value);
        }
        return true;
    }
    match id {
        "AnimBtDirEnable" => start(state, app, Some(Mode::Directional)),
        "AnimBtCartEnable" => start(state, app, Some(Mode::Cartesian)),
        "AnimBtDirAdd" => start(state, app, None),
        "AnimBtDirApply" => if let Some(draft) = state.animator2d.blend.directional.draft.clone() { commit(state, app, draft, "AnimBtDirApply"); },
        "AnimBtDirClear" => change(state, app, "AnimBtDirCenter", |tree| {
            let Draft::Directional(tree) = tree else { return None };
            tree.center = None;
            Some(())
        }),
        "AnimBtDirCenter" => if current(state, app).is_some_and(|tree| tree.mode == Mode::Directional) { open_picker(state, id); },
        _ => {
            let Some((action, index)) = indexed(id, "AnimBtDir") else { return false };
            match action {
                "Axis" if index < 2 && current(state, app).is_some() => open_picker(state, id),
                "Clip" if current(state, app).is_some_and(|tree| index < tree.points.len()) => open_picker(state, id),
                "Remove" => {
                    let Some(tree) = current(state, app) else { return true };
                    let len = tree.points.len();
                    if index >= len { return true; }
                    if len <= 2 { error(state, id, if tree.mode == Mode::Cartesian { "Keep at least two points" } else { "Keep at least two directions" }); }
                    else { change(state, app, &format!("Input_AnimBtDirX_{}", index.min(len - 2)), |tree| {
                        tree.points().remove(index);
                        Some(())
                    }); }
                }
                "SetCenter" => if let Some(clip) = clip_at(state, index) {
                    change(state, app, "AnimBtDirCenter", |tree| {
                        let Draft::Directional(tree) = tree else { return None };
                        tree.center = Some(clip);
                        Some(())
                    });
                },
                _ => if let Some((kind, row)) = indexed(action, "Set") {
                    if kind == "Axis" && row < 2 && let Some(name) = float_parameter(state, app, index) {
                        change(state, app, &format!("AnimBtDirAxis_{row}"), |tree| {
                            tree.set_axis(row, name);
                            Some(())
                        });
                    } else if kind == "Clip" && let Some(clip) = clip_at(state, index) {
                        change(state, app, &format!("AnimBtDirClip_{row}"), |tree| { tree.points().get_mut(row)?.clip = clip; Some(()) });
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
        let active = tree.axes[axis];
        ctrl.parameters.iter().enumerate().filter(|(_, param)| valid_float(&ctrl.parameters, &param.name))
            .map(|(index, param)| item_ex(format!("AnimBtDirSetAxis_{axis}_{index}"), None, &param.name, "", true, active == param.name)).collect()
    } else {
        let prefix = if anchor == "AnimBtDirCenter" && tree.mode == Mode::Directional { "AnimBtDirSetCenter".into() }
            else if let Some(("Clip", row)) = indexed(anchor, "AnimBtDir") && row < tree.points.len() { format!("AnimBtDirSetClip_{row}") }
            else { return None };
        let stamp = super::clip_stamp(state)?;
        state.asset_index.iter().enumerate().filter(|(_, asset)| !asset.is_dir && tl::is_clip(&asset.path))
            .map(|(index, asset)| item(format!("{prefix}_{index}@{stamp}"), None, &asset.name, "")).collect()
    };
    if entries.is_empty() { entries.push(item_ex("AnimBtDirNone", None, "No matching assets or parameters", "", false, false)); }
    Some(tl::paginate_by(state, entries, state.animator2d.blend.picker_page_size.get().max(1)))
}
