use super::{AIM, AimDraft, CONSTRAINTS, FOLD, FOOT_IK, IK, LAYERS, ROOT, aim_config, commit, editable, inspector_constraints, sample, sample_config, time};
use crate::{insp_widgets, inspector_skinned_3d::{button, wrapped}, kit, menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_base::Vec3;
use me_ecs::Entity;
use me_render::SkinnedMesh3D;
use me_scene::{RigChoices3D, RigJointRef3D, RigLayer3D, RigRootMotion3D, RigTwoBoneIk3D, SerializedRig3D, rig_choices_3d};
use me_scene::skinning_3d::RigAim3D;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const PREVIEW_TIME: &str = "Rig3dTime";
const FOLDS: [&str; 7] = [FOLD, LAYERS, ROOT, IK, CONSTRAINTS, FOOT_IK, AIM];

#[derive(Clone)]
enum Edit {
    Clip(usize, String),
    AddLayer(String),
    Mask(usize, RigJointRef3D),
    Root(RigJointRef3D),
    Chain([RigJointRef3D; 3]),
    Aim(RigJointRef3D),
    Constraint(inspector_constraints::Edit),
    Action(String),
}

pub(super) struct Picker {
    entity: Entity,
    anchor: String,
    before: SerializedRig3D,
    options: Vec<(String, Edit)>,
    start: usize,
}

pub(super) struct NumberDraft {
    entity: Entity,
    id: String,
    before: SerializedRig3D,
    value: f32,
    aim: Option<RigAim3D>,
}

pub(super) struct Form<'a> {
    state: &'a EditorState,
    width: f32,
    pub(super) writable: bool,
}

impl Form<'_> {
    pub(super) fn action(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, enabled: bool, active: bool) {
        if self.writable && enabled { button(tree, self.state, parent, id, label, self.width, active, pk::TEXT); }
        else { wrapped(tree, parent, &format!("{id}::read"), label, self.width, pk::MUTED); }
    }

    pub(super) fn toggle(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, value: bool) {
        self.action(tree, parent, id, &format!("{label} · {}", if value { "On" } else { "Off" }), true, value);
    }

    pub(super) fn picker(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, value: &str, available: bool) {
        wrapped(tree, parent, &format!("{id}::label"), label, self.width, pk::TEXT);
        if self.writable && available {
            let row = kit::row(tree, format!("{id}::row"), 24.0, 0.0, [0.0; 2]);
            tree.add_child(parent, row);
            let open = self.state.canvas_picker.as_deref() == Some(id) && self.state.open_menu == OpenMenu::CanvasPicker;
            let slot = insp_widgets::picker_field(tree, self.state, id, None, value, open);
            tree.add_child(row, slot);
        } else { wrapped(tree, parent, &format!("{id}::read"), value, self.width, pk::MUTED); }
    }

    pub(super) fn number(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, value: f32) {
        if !self.writable { wrapped(tree, parent, &format!("{id}::read"), &format!("{label} {value}"), self.width, pk::MUTED); return; }
        let row = kit::row(tree, format!("{id}::row"), 24.0, 4.0, [0.0; 2]);
        tree.add_child(parent, row);
        let title = kit::text(tree, format!("{id}::label"), label, 11.0, pk::TEXT, FontKind::Sans, Some(84.0));
        tree.add_child(row, title);
        let control = insp_widgets::field_box(tree, id, self.state.hovered == id);
        tree.get_mut(control).unwrap().accessible_label = Some(label.into());
        let value = if self.state.numeric_field.as_deref() == Some(id) && self.state.rig_3d.number.is_some() {
            tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: self.state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: self.state.ime_preedit.clone() },
                UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), text_color: pk::HI, font_size: 11.0, ..Default::default() })
        } else { kit::text_grow(tree, format!("{id}::value"), &format!("{value:.3}"), 11.0, pk::HI, FontKind::Mono) };
        tree.add_child(control, value);
        tree.add_child(row, control);
    }
}

pub(super) fn joint_label(reference: &RigJointRef3D) -> String { reference.path.join(" / ") }

pub(super) fn folds(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &'static str, label: &str) -> bool {
    insp_widgets::section_fold(tree, state, parent, id, label, !state.canvas_fields_folded.contains(id))
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    if !folds(tree, state, parent, FOLD, "3D Rig") { return; }
    let body = tree.spawn("Rig3dBody", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 3.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, body);
    let config = app.world.get::<SerializedRig3D>(entity);
    let empty = SerializedRig3D::default();
    let form = Form { state, width, writable: editable(state, app, entity) };
    let choices = rig_choices_3d(&app.world, entity);
    let config = config.unwrap_or(&empty);
    let aim = aim_config(state, app, entity);
    if !state.is_playing && !state.is_paused && (config != &empty || aim.is_some()) {
        form.number(tree, body, PREVIEW_TIME, "Preview Time", time(state, entity));
    }
    match sample(state, app, entity) {
        Some(Ok(preview)) => {
            for (i, diagnostic) in preview.diagnostics.iter().enumerate() {
                wrapped(tree, body, &format!("Rig3dDiagnostic_{i}"), &diagnostic.message, width, pk::WARN);
            }
        }
        Some(Err(error)) => wrapped(tree, body, "Rig3dUnavailable", &error.to_string(), width, pk::WARN),
        None => {}
    }
    if folds(tree, state, body, LAYERS, "Avatar Mask Layers") {
        let can_clip = choices.as_ref().is_some_and(|choices| !choices.clips.is_empty());
        for (i, layer) in config.layers.iter().enumerate() {
            let clip = choices.as_ref().and_then(|choices| choices.clips.iter().find(|clip| clip.key == layer.clip_key)).map_or(layer.clip_key.as_str(), |clip| clip.label.as_str());
            form.picker(tree, body, &format!("Rig3dClip_{i}"), &format!("Layer {} Clip", i + 1), clip, can_clip);
            for (j, root) in layer.mask.roots.iter().enumerate() {
                let id = format!("Rig3dRemoveMask_{i}_{j}");
                wrapped(tree, body, &format!("{id}::path"), &joint_label(root), width, pk::TEXT);
                if form.writable { form.action(tree, body, &id, &format!("Remove Mask Root {}", j + 1), true, false); }
            }
            let can_mask = choices.as_ref().is_some_and(|choices| choices.joints.iter().any(|joint| !layer.mask.roots.contains(&joint.reference)));
            if form.writable { form.action(tree, body, &format!("Rig3dMask_{i}"), "Add Mask Root…", can_mask, false); }
            form.toggle(tree, body, &format!("Rig3dInvert_{i}"), "Invert Mask", layer.mask.inverted);
            form.toggle(tree, body, &format!("Rig3dPlaying_{i}"), "Playing", layer.playing);
            let looping = layer.looping.map_or("Clip Default", |value| if value { "On" } else { "Off" });
            form.action(tree, body, &format!("Rig3dLoop_{i}"), &format!("Loop · {looping}"), true, layer.looping == Some(true));
            form.number(tree, body, &format!("Rig3dWeight_{i}"), "Weight", layer.weight);
            form.number(tree, body, &format!("Rig3dSpeed_{i}"), "Speed", layer.speed);
            if form.writable { form.action(tree, body, &format!("Rig3dRemoveLayer_{i}"), &format!("Remove Layer {}", i + 1), true, false); }
        }
        if form.writable { form.action(tree, body, "Rig3dAddLayer", "Add Layer…", can_clip, false); }
    }
    if folds(tree, state, body, ROOT, "Root Motion") {
        let can_root = choices.as_ref().is_some_and(|choices| choices.joints.iter().any(|joint| joint.reference.path.len() == 1));
        if let Some(root) = &config.root_motion {
            form.picker(tree, body, "Rig3dRoot", "Root Joint", &joint_label(&root.joint), can_root);
            form.toggle(tree, body, "Rig3dRootEnabled", "Root Motion", root.enabled);
            form.toggle(tree, body, "Rig3dRootApply", "Apply to Transform", root.apply_to_transform);
            if form.writable { form.action(tree, body, "Rig3dRemoveRoot", "Remove Root Motion", true, false); }
        } else if form.writable { form.action(tree, body, "Rig3dRoot", "Add Root Motion…", can_root, false); }
    }
    if folds(tree, state, body, IK, "Two-Bone IK") {
        let can_chain = choices.as_ref().is_some_and(|choices| !chains(choices).is_empty());
        if let Some(ik) = &config.two_bone_ik {
            form.picker(tree, body, "Rig3dChain", "Joint Chain", &joint_label(&ik.tip), can_chain);
            form.toggle(tree, body, "Rig3dIkEnabled", "Two-Bone IK", ik.enabled);
            form.number(tree, body, "Rig3dIkWeight", "Weight", ik.weight);
            for (name, values) in [("Target", ik.target), ("Pole", ik.pole)] {
                for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
                    form.number(tree, body, &format!("Rig3d{name}_{i}"), &format!("{name} {axis}"), values[i]);
                }
            }
            if form.writable { form.action(tree, body, "Rig3dRemoveIk", "Remove Two-Bone IK", true, false); }
        } else if form.writable { form.action(tree, body, "Rig3dChain", "Add Two-Bone IK…", can_chain, false); }
    }
    inspector_constraints::build(tree, state, body, config, choices.as_ref(), &form, width);
    if !state.is_playing && !state.is_paused && folds(tree, state, body, AIM, "Aim Preview") {
        let can_aim = choices.as_ref().is_some_and(|choices| !choices.joints.is_empty());
        if let Some(aim) = aim {
            form.picker(tree, body, "Rig3dAimJoint", "Aim Joint", &joint_label(&aim.joint), can_aim);
            form.number(tree, body, "Rig3dAimWeight", "Weight", aim.weight);
            for (name, values) in [("Target", aim.target.to_array()), ("Axis", aim.local_axis.to_array())] {
                for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
                    form.number(tree, body, &format!("Rig3dAim{name}_{i}"), &format!("{name} {axis}"), values[i]);
                }
            }
            if form.writable { form.action(tree, body, "Rig3dRemoveAim", "Clear Aim Preview", true, false); }
        } else if form.writable { form.action(tree, body, "Rig3dAimJoint", "Add Aim Preview…", can_aim, false); }
    }
}

pub(super) fn chains_raw(choices: &RigChoices3D) -> Vec<(String, [RigJointRef3D; 3])> {
    choices.joints.iter().filter_map(|tip| {
        let mid = tip.parent.as_ref()?;
        let root = choices.joints.iter().find(|joint| &joint.reference == mid)?.parent.as_ref()?;
        let start = root.path.len().checked_sub(1)?;
        let label = tip.reference.path.get(start..)?.join(" / ");
        Some((label, [root.clone(), mid.clone(), tip.reference.clone()]))
    }).collect()
}

fn chains(choices: &RigChoices3D) -> Vec<(String, Edit)> {
    chains_raw(choices).into_iter().map(|(label, chain)| (label, Edit::Chain(chain))).collect()
}

pub(super) fn indexed(id: &str, prefix: &str) -> Option<usize> { id.strip_prefix(prefix)?.parse().ok() }

fn choices_for(app: &App, entity: Entity, config: &SerializedRig3D, id: &str) -> Option<Vec<(String, Edit)>> {
    let choices = rig_choices_3d(&app.world, entity)?;
    Some(if id == "Rig3dAddLayer" {
        choices.clips.into_iter().map(|clip| (format!("{} · {}", clip.label, clip.key), Edit::AddLayer(clip.key))).collect()
    } else if let Some(i) = indexed(id, "Rig3dClip_").filter(|&i| i < config.layers.len()) {
        choices.clips.into_iter().map(|clip| (format!("{} · {}", clip.label, clip.key), Edit::Clip(i, clip.key))).collect()
    } else if let Some(i) = indexed(id, "Rig3dMask_").filter(|&i| i < config.layers.len()) {
        choices.joints.into_iter().filter(|joint| !config.layers[i].mask.roots.contains(&joint.reference)).map(|joint| (joint.label, Edit::Mask(i, joint.reference))).collect()
    } else if id == "Rig3dRoot" {
        choices.joints.into_iter().filter(|joint| joint.reference.path.len() == 1).map(|joint| (joint.label, Edit::Root(joint.reference))).collect()
    } else if id == "Rig3dChain" { chains(&choices) }
    else if id == "Rig3dAimJoint" {
        choices.joints.into_iter().map(|joint| (joint.label, Edit::Aim(joint.reference))).collect()
    } else if let Some(opts) = inspector_constraints::choices_for(&choices, config, id) {
        opts.into_iter().map(|(label, edit)| (label, Edit::Constraint(edit))).collect()
    } else { return None; })
}

pub(crate) fn picker_row(id: &str) -> bool { id.starts_with("Rig3dChoice_") || id.starts_with("Rig3dPage_") }

pub(crate) fn picker_entries<'a>(state: &'a EditorState, app: &App, height: f32) -> Option<(&'a str, Vec<MenuEntry>)> {
    let picker = state.rig_3d.picker.as_ref()?;
    if !editable(state, app, picker.entity) || !unchanged(app, picker.entity, &picker.before) || state.canvas_picker.as_deref() != Some(picker.anchor.as_str()) { return None; }
    let limit = ((height - 60.0) / 25.0).floor().clamp(3.0, 14.0) as usize - 2;
    let end = (picker.start + limit).min(picker.options.len());
    let mut entries = Vec::new();
    if picker.start > 0 { entries.push(item(format!("Rig3dPage_{}_{}", picker.anchor, picker.start.saturating_sub(limit)), None, "Previous page", "")); }
    for i in picker.start..end {
        let (label, edit) = &picker.options[i];
        let selected = match edit {
            Edit::Clip(layer, key) => picker.before.layers[*layer].clip_key == *key,
            Edit::Root(joint) => picker.before.root_motion.as_ref().is_some_and(|root| root.joint == *joint),
            Edit::Chain([root, mid, tip]) => picker.before.two_bone_ik.as_ref().is_some_and(|ik| ik.root == *root && ik.mid == *mid && ik.tip == *tip),
            Edit::Aim(joint) => aim_config(state, app, picker.entity).is_some_and(|aim| aim.joint == *joint),
            Edit::Constraint(edit) => inspector_constraints::selected(&picker.before, edit),
            _ => false,
        };
        entries.push(item_ex(format!("Rig3dChoice_{}_{i}", picker.anchor), None, label, "", true, selected));
    }
    if end < picker.options.len() { entries.push(item(format!("Rig3dPage_{}_{end}", picker.anchor), None, "Next page", "")); }
    Some((&picker.anchor, entries))
}

fn apply_edit(config: &mut SerializedRig3D, edit: Edit) -> Option<()> {
    match edit {
        Edit::Clip(i, key) => config.layers.get_mut(i)?.clip_key = key,
        Edit::AddLayer(clip_key) => config.layers.push(RigLayer3D { clip_key, ..Default::default() }),
        Edit::Mask(i, root) => config.layers.get_mut(i)?.mask.roots.push(root),
        Edit::Root(joint) => config.root_motion.get_or_insert_with(|| RigRootMotion3D { enabled: true, joint: joint.clone(), apply_to_transform: false }).joint = joint.clone(),
        Edit::Chain([root, mid, tip]) => {
            let ik = config.two_bone_ik.get_or_insert_with(|| RigTwoBoneIk3D { enabled: true, root: root.clone(), mid: mid.clone(), tip: tip.clone(), target: [1.0, 0.0, 0.0], pole: [0.0, 1.0, 0.0], weight: 1.0 });
            (ik.root, ik.mid, ik.tip) = (root, mid, tip);
        }
        Edit::Aim(_) => return None,
        Edit::Constraint(edit) => inspector_constraints::apply_picker(config, edit)?,
        Edit::Action(id) => match id.as_str() {
            "Rig3dRootEnabled" => { let root = config.root_motion.as_mut()?; root.enabled = !root.enabled; }
            "Rig3dRootApply" => { let root = config.root_motion.as_mut()?; root.apply_to_transform = !root.apply_to_transform; }
            "Rig3dIkEnabled" => { let ik = config.two_bone_ik.as_mut()?; ik.enabled = !ik.enabled; }
            "Rig3dRemoveRoot" => { config.root_motion.take()?; }
            "Rig3dRemoveIk" => { config.two_bone_ik.take()?; }
            id if let Some(i) = indexed(id, "Rig3dInvert_") => { let mask = &mut config.layers.get_mut(i)?.mask; mask.inverted = !mask.inverted; }
            id if let Some(i) = indexed(id, "Rig3dPlaying_") => { let layer = config.layers.get_mut(i)?; layer.playing = !layer.playing; }
            id if let Some(i) = indexed(id, "Rig3dLoop_") => { let layer = config.layers.get_mut(i)?; layer.looping = match layer.looping { None => Some(true), Some(true) => Some(false), Some(false) => None }; }
            id if let Some(i) = indexed(id, "Rig3dRemoveLayer_").filter(|&i| i < config.layers.len()) => { config.layers.remove(i); }
            id if let Some((i, j)) = id.strip_prefix("Rig3dRemoveMask_").and_then(|s| s.split_once('_')) => {
                let roots = &mut config.layers.get_mut(i.parse::<usize>().ok()?)?.mask.roots;
                let j = j.parse::<usize>().ok().filter(|&j| j < roots.len())?;
                roots.remove(j);
            }
            _ => return None,
        },
    }
    Some(())
}

fn initialize_chain(state: &EditorState, app: &App, entity: Entity, config: &mut SerializedRig3D) {
    config.two_bone_ik.as_mut().unwrap().weight = 0.0;
    let points = sample_config(state, app, entity, config).ok().and_then(|preview| preview.chain_points);
    let ik = config.two_bone_ik.as_mut().unwrap();
    ik.weight = 1.0;
    if let Some([root, mid, tip]) = points {
        let axis = (tip - root).normalize_or_zero();
        let bend = mid - root - axis * (mid - root).dot(axis);
        let bend = bend.try_normalize().unwrap_or_else(|| axis.cross(if axis.y.abs() > 0.9 { me_base::Vec3::X } else { me_base::Vec3::Y }).normalize_or_zero());
        ik.target = tip.to_array();
        ik.pole = (mid + bend * (mid - root).length()).to_array();
    }
}

fn numeric<'a>(config: &'a mut SerializedRig3D, id: &str) -> Option<&'a mut f32> {
    if let Some(i) = indexed(id, "Rig3dWeight_") { return Some(&mut config.layers.get_mut(i)?.weight); }
    if let Some(i) = indexed(id, "Rig3dSpeed_") { return Some(&mut config.layers.get_mut(i)?.speed); }
    if id == "Rig3dIkWeight" { return config.two_bone_ik.as_mut().map(|ik| &mut ik.weight); }
    if let Some(i) = indexed(id, "Rig3dTarget_") { return config.two_bone_ik.as_mut().and_then(|ik| ik.target.get_mut(i)); }
    if let Some(i) = indexed(id, "Rig3dPole_") { return config.two_bone_ik.as_mut().and_then(|ik| ik.pole.get_mut(i)); }
    inspector_constraints::numeric(config, id)
}

fn aim_numeric<'a>(aim: &'a mut RigAim3D, id: &str) -> Option<&'a mut f32> {
    if id == "Rig3dAimWeight" { Some(&mut aim.weight) }
    else if let Some(i) = indexed(id, "Rig3dAimTarget_").filter(|&i| i < 3) { Some(&mut aim.target[i]) }
    else if let Some(i) = indexed(id, "Rig3dAimAxis_").filter(|&i| i < 3) { Some(&mut aim.local_axis[i]) }
    else { None }
}

fn unchanged(app: &App, entity: Entity, before: &SerializedRig3D) -> bool {
    app.world.get::<SerializedRig3D>(entity).map_or(before == &SerializedRig3D::default(), |current| current == before)
}

pub(super) fn clear_number(state: &mut EditorState) -> bool {
    let Some(draft) = state.rig_3d.number.take() else { return false };
    if state.numeric_field.as_deref() == Some(draft.id.as_str()) {
        state.numeric_field = None;
        state.numeric_draft.clear();
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
        state.focused_input = FocusedInput::None;
    }
    true
}

pub(crate) fn finish_field(state: &mut EditorState, app: &mut App, cancel: bool) -> bool {
    let Some(draft) = state.rig_3d.number.as_ref() else { return false };
    if cancel || state.numeric_field.as_deref() != Some(draft.id.as_str()) || !editable(state, app, draft.entity) || !unchanged(app, draft.entity, &draft.before) {
        return clear_number(state);
    }
    let Some(value) = crate::inspector_actions::resolve_number(&state.numeric_draft, draft.value).filter(|value|
        inspector_constraints::numeric_valid(&draft.id, *value)
        && (draft.id != PREVIEW_TIME || *value >= 0.0)) else {
        state.status_message = "Enter a finite number within the field range".into();
        return clear_number(state);
    };
    let mut config = draft.before.clone();
    let mut aim = draft.aim.clone();
    let entity = draft.entity;
    let id = draft.id.clone();
    let preview = id == PREVIEW_TIME;
    let unchanged_aim = aim_config(state, app, entity) == draft.aim.as_ref();
    if let Some(field) = numeric(&mut config, &id) { *field = value; }
    if let Some(field) = aim.as_mut().and_then(|aim| aim_numeric(aim, &id)) { *field = value; }
    if !preview && aim.is_none() && !inspector_constraints::validate_after(&config, &id) {
        state.status_message = "Enter a non-zero axis vector".into();
        return clear_number(state);
    }
    clear_number(state);
    if preview { state.rig_3d.time = Some((entity, value)); }
    else if let Some(aim) = aim {
        if unchanged_aim && let Some(draft) = &mut state.rig_3d.aim { draft.config = aim; }
    }
    else { commit(state, app, entity, config, "Edit 3D Rig"); }
    true
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(fold) = FOLDS.into_iter().find(|fold| *fold == id) {
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    if !id.starts_with("Rig3d") { return false; }
    let Some(entity) = state.inspected_entity().filter(|&entity| editable(state, app, entity)) else { return true; };
    if picker_row(id) {
        let Some(picker) = state.rig_3d.picker.as_mut().filter(|picker| picker.entity == entity && unchanged(app, entity, &picker.before)) else { return true; };
        let Some((anchor, i)) = id.split_once('_').and_then(|(_, suffix)| suffix.rsplit_once('_'))
            .and_then(|(anchor, i)| i.parse::<usize>().ok().map(|i| (anchor, i))) else { return true; };
        if picker.anchor != anchor || i >= picker.options.len() { return true; }
        if id.starts_with("Rig3dPage_") { picker.start = i; }
        else {
            let mut config = picker.before.clone();
            let edit = picker.options[i].1.clone();
            if let Edit::Aim(joint) = edit {
                if let Some(skin) = app.world.get::<SkinnedMesh3D>(entity) {
                    let mut config = aim_config(state, app, entity).cloned().unwrap_or_else(|| RigAim3D { joint: joint.clone(), local_axis: Vec3::Z, target: Vec3::Z, weight: 1.0 });
                    config.joint = joint;
                    state.rig_3d.aim = Some(AimDraft { entity, skin: skin.clone(), config });
                }
                state.close_menus();
                return true;
            }
            let new_chain = config.two_bone_ik.is_none() && matches!(edit, Edit::Chain(_));
            if apply_edit(&mut config, edit).is_some() {
                if new_chain { initialize_chain(state, app, entity, &mut config); }
                state.close_menus();
                commit(state, app, entity, config, "Edit 3D Rig");
            }
        }
        return true;
    }
    if id == "Rig3dRemoveAim" {
        if aim_config(state, app, entity).is_some() { state.rig_3d.aim = None; }
        return true;
    }
    let mut config = app.world.get::<SerializedRig3D>(entity).cloned().unwrap_or_default();
    if let Some(options) = choices_for(app, entity, &config, id).filter(|options| !options.is_empty()) {
        state.close_menus();
        state.rig_3d.picker = Some(Picker { entity, anchor: id.into(), before: config, options, start: 0 });
        state.canvas_picker = Some(id.into());
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    let mut aim = aim_config(state, app, entity).cloned();
    let aim_value = aim.as_mut().and_then(|aim| aim_numeric(aim, id).copied());
    let value = if id == PREVIEW_TIME { Some(time(state, entity)) } else { aim_value.or_else(|| numeric(&mut config, id).copied()) };
    if let Some(value) = value {
        if state.numeric_field.as_deref() != Some(id) {
            state.rig_3d.number = Some(NumberDraft { entity, id: id.into(), before: config, value, aim: aim.filter(|_| aim_value.is_some()) });
            state.numeric_field = Some(id.into());
            state.numeric_draft = value.to_string();
            state.canvas_replace_draft = true;
            state.focused_input = FocusedInput::InspectorCanvas;
            state.focus_panel = FocusPanel::Inspector;
        }
        return true;
    }
    if apply_edit(&mut config, Edit::Action(id.into())).is_some() {
        commit(state, app, entity, config, "Edit 3D Rig");
    } else if let Some(label) = inspector_constraints::apply_action(&mut config, rig_choices_3d(&app.world, entity).as_ref(), id) {
        commit(state, app, entity, config, label);
    }
    true
}
