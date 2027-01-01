use super::{CONSTRAINTS, FOOT_IK, inspector::{Form, chains_raw, folds, indexed, joint_label}};
use crate::{inspector_skinned_3d::{button, wrapped}, kit, state::EditorState, theme_ext::pk};
use me_scene::{
    RigAimConstraint3D, RigChoices3D, RigConstraint3D, RigFootChain3D, RigFootGroundingIk3D,
    RigJointRef3D, RigParentConstraint3D, RigPositionConstraint3D, RigRotationConstraint3D,
    RigTwoBoneIk3D, SerializedRig3D,
};
use me_ui::{FontKind, UiNodeId, UiTree};

#[derive(Clone)]
pub(super) enum Edit {
    ConstraintJoint(usize, RigJointRef3D),
    ConstraintSource(usize, RigJointRef3D),
    ConstraintChain(usize, [RigJointRef3D; 3]),
    FootPelvis(RigJointRef3D),
    FootChain(usize, [RigJointRef3D; 3]),
    FootToe(usize, RigJointRef3D),
}

fn indexed_pair(id: &str, prefix: &str) -> Option<(usize, usize)> {
    let (a, b) = id.strip_prefix(prefix)?.split_once('_')?;
    Some((a.parse().ok()?, b.parse::<usize>().ok().filter(|&axis| axis < 3)?))
}

fn badge(constraint: &RigConstraint3D) -> &'static str {
    match constraint {
        RigConstraint3D::TwoBoneIk(_) => "Two-Bone IK",
        RigConstraint3D::Aim(_) => "Aim",
        RigConstraint3D::Parent(_) => "Parent",
        RigConstraint3D::Rotation(_) => "Rotation",
        RigConstraint3D::Position(_) => "Position",
    }
}

pub(super) fn constraint_enabled(constraint: &RigConstraint3D) -> bool {
    match constraint {
        RigConstraint3D::TwoBoneIk(c) => c.enabled,
        RigConstraint3D::Aim(c) => c.enabled,
        RigConstraint3D::Parent(c) => c.enabled,
        RigConstraint3D::Rotation(c) => c.enabled,
        RigConstraint3D::Position(c) => c.enabled,
    }
}

fn constraint_enabled_mut(constraint: &mut RigConstraint3D) -> &mut bool {
    match constraint {
        RigConstraint3D::TwoBoneIk(c) => &mut c.enabled,
        RigConstraint3D::Aim(c) => &mut c.enabled,
        RigConstraint3D::Parent(c) => &mut c.enabled,
        RigConstraint3D::Rotation(c) => &mut c.enabled,
        RigConstraint3D::Position(c) => &mut c.enabled,
    }
}

fn vec3_fields(
    form: &Form<'_>,
    tree: &mut UiTree,
    body: UiNodeId,
    prefix: &str,
    idx: usize,
    label: &str,
    values: [f32; 3],
) {
    for (axis_i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
        form.number(tree, body, &format!("{prefix}_{idx}_{axis_i}"), &format!("{label} {axis}"), values[axis_i]);
    }
}

fn header_row(
    form: &Form<'_>,
    tree: &mut UiTree,
    state: &EditorState,
    body: UiNodeId,
    width: f32,
    idx: usize,
    total: usize,
    label: &str,
) {
    let row = kit::row(tree, format!("Rig3dConHdr_{idx}"), 22.0, 2.0, [0.0; 2]);
    tree.add_child(body, row);
    let title = kit::text_grow(tree, format!("Rig3dConBadge_{idx}"), label, 11.0, pk::HI, FontKind::Sans);
    tree.add_child(row, title);
    if !form.writable { return; }
    let btn_w = ((width * 0.4).clamp(60.0, 78.0) - 4.0) / 3.0;
    if idx > 0 {
        button(tree, state, row, &format!("Rig3dConUp_{idx}"), "↑", btn_w, false, pk::TEXT);
    } else {
        button(tree, state, row, &format!("Rig3dConUp_{idx}::noop"), "↑", btn_w, false, pk::MUTED);
    }
    if idx + 1 < total {
        button(tree, state, row, &format!("Rig3dConDown_{idx}"), "↓", btn_w, false, pk::TEXT);
    } else {
        button(tree, state, row, &format!("Rig3dConDown_{idx}::noop"), "↓", btn_w, false, pk::MUTED);
    }
    button(tree, state, row, &format!("Rig3dConRm_{idx}"), "×", btn_w, false, pk::WARN);
}

pub(super) fn build(
    tree: &mut UiTree,
    state: &EditorState,
    body: UiNodeId,
    config: &SerializedRig3D,
    choices: Option<&RigChoices3D>,
    form: &Form<'_>,
    width: f32,
) {
    let can_joint = choices.is_some_and(|c| !c.joints.is_empty());
    let can_pair = choices.is_some_and(|c| c.joints.len() >= 2);
    let can_chain = choices.is_some_and(|c| !chains_raw(c).is_empty());

    if folds(tree, state, body, CONSTRAINTS, "Multi-Bone Constraints") {
        let total = config.constraints.len();
        for (i, constraint) in config.constraints.iter().enumerate() {
            let label = format!("#{} · {}", i + 1, badge(constraint));
            header_row(form, tree, state, body, width, i, total, &label);
            form.toggle(tree, body, &format!("Rig3dConEn_{i}"), "Enabled", constraint_enabled(constraint));
            match constraint {
                RigConstraint3D::TwoBoneIk(ik) => {
                    form.picker(tree, body, &format!("Rig3dConChain_{i}"), "Joint Chain", &joint_label(&ik.tip), can_chain);
                    form.number(tree, body, &format!("Rig3dConWeight_{i}"), "Weight", ik.weight);
                    vec3_fields(form, tree, body, "Rig3dConIkTgt", i, "Target", ik.target);
                    vec3_fields(form, tree, body, "Rig3dConIkPole", i, "Pole", ik.pole);
                }
                RigConstraint3D::Aim(aim) => {
                    form.picker(tree, body, &format!("Rig3dConJoint_{i}"), "Joint", &joint_label(&aim.joint), can_joint);
                    form.number(tree, body, &format!("Rig3dConWeight_{i}"), "Weight", aim.weight);
                    vec3_fields(form, tree, body, "Rig3dConAimAxis", i, "Local Axis", aim.local_axis);
                    vec3_fields(form, tree, body, "Rig3dConAimTgt", i, "Target", aim.target);
                }
                RigConstraint3D::Parent(p) => {
                    form.picker(tree, body, &format!("Rig3dConJoint_{i}"), "Joint", &joint_label(&p.joint), can_pair);
                    form.picker(tree, body, &format!("Rig3dConSrc_{i}"), "Source Joint", &joint_label(&p.source_joint), can_pair);
                    form.toggle(tree, body, &format!("Rig3dConParT_{i}"), "Affect Translation", p.affect_translation);
                    form.toggle(tree, body, &format!("Rig3dConParR_{i}"), "Affect Rotation", p.affect_rotation);
                    form.number(tree, body, &format!("Rig3dConWeight_{i}"), "Weight", p.weight);
                    vec3_fields(form, tree, body, "Rig3dConParOff", i, "Trans Offset", p.translation_offset);
                    vec3_fields(form, tree, body, "Rig3dConParRot", i, "Rot Offset Deg", p.rotation_offset_deg);
                }
                RigConstraint3D::Rotation(r) => {
                    form.picker(tree, body, &format!("Rig3dConJoint_{i}"), "Joint", &joint_label(&r.joint), can_pair);
                    form.picker(tree, body, &format!("Rig3dConSrc_{i}"), "Source Joint", &joint_label(&r.source_joint), can_pair);
                    form.number(tree, body, &format!("Rig3dConWeight_{i}"), "Weight", r.weight);
                    vec3_fields(form, tree, body, "Rig3dConRotOff", i, "Offset Deg", r.offset_deg);
                }
                RigConstraint3D::Position(p) => {
                    form.picker(tree, body, &format!("Rig3dConJoint_{i}"), "Joint", &joint_label(&p.joint), can_pair);
                    form.picker(tree, body, &format!("Rig3dConSrc_{i}"), "Source Joint", &joint_label(&p.source_joint), can_pair);
                    form.number(tree, body, &format!("Rig3dConWeight_{i}"), "Weight", p.weight);
                    vec3_fields(form, tree, body, "Rig3dConPosOff", i, "Offset", p.offset);
                }
            }
        }
        if form.writable {
            form.action(tree, body, "Rig3dConAddIk", "+ Two-Bone IK", can_chain, false);
            form.action(tree, body, "Rig3dConAddAim", "+ Aim", can_joint, false);
            form.action(tree, body, "Rig3dConAddParent", "+ Parent", can_pair, false);
            form.action(tree, body, "Rig3dConAddRot", "+ Rotation", can_pair, false);
            form.action(tree, body, "Rig3dConAddPos", "+ Position", can_pair, false);
        }
    }

    if folds(tree, state, body, FOOT_IK, "Foot Grounding IK") {
        if let Some(foot_ik) = &config.foot_ik {
            if form.writable {
                form.action(tree, body, "Rig3dFootRm", "Remove Foot Grounding IK", true, false);
            }
            form.toggle(tree, body, "Rig3dFootEn", "Enabled", foot_ik.enabled);
            form.picker(tree, body, "Rig3dFootPelvis", "Pelvis", &joint_label(&foot_ik.pelvis), can_joint);
            form.number(tree, body, "Rig3dFootWeight", "Weight", foot_ik.weight);
            form.number(tree, body, "Rig3dFootRayOff", "Ray Offset Y", foot_ik.ray_origin_offset_y);
            form.number(tree, body, "Rig3dFootRayDist", "Ray Distance", foot_ik.ray_distance);
            form.number(tree, body, "Rig3dFootPelvisDrop", "Pelvis Drop", foot_ik.max_pelvis_drop);
            form.number(tree, body, "Rig3dFootPelvisSmooth", "Pelvis Smooth", foot_ik.pelvis_smooth_speed);
            form.number(tree, body, "Rig3dFootSmooth", "Foot Smooth", foot_ik.foot_smooth_speed);
            form.toggle(tree, body, "Rig3dFootAlign", "Align Foot Rotation", foot_ik.align_foot_rotation);
            form.number(tree, body, "Rig3dFootMaxTilt", "Max Tilt Deg", foot_ik.max_foot_tilt_deg);

            for (i, foot) in foot_ik.feet.iter().enumerate() {
                let title = if foot.name.is_empty() {
                    format!("Foot {}", i + 1)
                } else {
                    format!("Foot {} · {}", i + 1, foot.name)
                };
                wrapped(tree, body, &format!("Rig3dFootName_{i}"), &title, width, pk::HI);
                form.picker(tree, body, &format!("Rig3dFootChain_{i}"), "Hip / Knee / Ankle", &joint_label(&foot.ankle), can_chain);
                let toe_label = foot.toe.as_ref().map_or_else(|| "None".into(), joint_label);
                form.picker(tree, body, &format!("Rig3dFootToe_{i}"), "Toe (Optional)", &toe_label, can_joint);
                if form.writable && foot.toe.is_some() {
                    form.action(tree, body, &format!("Rig3dFootToeClr_{i}"), "Clear Toe", true, false);
                }
                form.number(tree, body, &format!("Rig3dFootChainHeight_{i}"), "Foot Height", foot.foot_height);
                vec3_fields(form, tree, body, "Rig3dFootChainPole", i, "Pole Offset", foot.pole_offset);
                form.number(tree, body, &format!("Rig3dFootChainWeight_{i}"), "Weight", foot.weight);
                if form.writable {
                    form.action(tree, body, &format!("Rig3dFootChainRm_{i}"), &format!("Remove Foot {}", i + 1), true, false);
                }
            }
            if form.writable {
                form.action(tree, body, "Rig3dFootAddChain", "+ Add Foot Chain", can_chain, false);
            }
        } else if form.writable {
            form.action(tree, body, "Rig3dFootAdd", "Add Foot Grounding IK", can_joint, false);
        }
    }
}

pub(super) fn choices_for(choices: &RigChoices3D, config: &SerializedRig3D, id: &str) -> Option<Vec<(String, Edit)>> {
    if let Some(i) = indexed(id, "Rig3dConChain_").filter(|&i| i < config.constraints.len()) {
        return matches!(config.constraints[i], RigConstraint3D::TwoBoneIk(_))
            .then(|| chains_raw(choices).into_iter().map(|(label, chain)| (label, Edit::ConstraintChain(i, chain))).collect());
    }
    if let Some(i) = indexed(id, "Rig3dConJoint_").filter(|&i| i < config.constraints.len()) {
        let excluded = match &config.constraints[i] {
            RigConstraint3D::Parent(p) => Some(&p.source_joint),
            RigConstraint3D::Rotation(r) => Some(&r.source_joint),
            RigConstraint3D::Position(p) => Some(&p.source_joint),
            RigConstraint3D::Aim(_) => None,
            RigConstraint3D::TwoBoneIk(_) => return None,
        };
        return Some(
            choices.joints.iter()
                .filter(|joint| excluded != Some(&joint.reference))
                .map(|joint| (joint.label.clone(), Edit::ConstraintJoint(i, joint.reference.clone())))
                .collect(),
        );
    }
    if let Some(i) = indexed(id, "Rig3dConSrc_").filter(|&i| i < config.constraints.len()) {
        let excluded = match &config.constraints[i] {
            RigConstraint3D::Parent(p) => &p.joint,
            RigConstraint3D::Rotation(r) => &r.joint,
            RigConstraint3D::Position(p) => &p.joint,
            _ => return None,
        };
        return Some(
            choices.joints.iter()
                .filter(|joint| &joint.reference != excluded)
                .map(|joint| (joint.label.clone(), Edit::ConstraintSource(i, joint.reference.clone())))
                .collect(),
        );
    }
    if id == "Rig3dFootPelvis" && config.foot_ik.is_some() {
        return Some(choices.joints.iter().map(|j| (j.label.clone(), Edit::FootPelvis(j.reference.clone()))).collect());
    }
    if let Some(i) = indexed(id, "Rig3dFootChain_").filter(|&i| config.foot_ik.as_ref().is_some_and(|f| i < f.feet.len())) {
        return Some(chains_raw(choices).into_iter().map(|(label, chain)| (label, Edit::FootChain(i, chain))).collect());
    }
    if let Some(i) = indexed(id, "Rig3dFootToe_").filter(|&i| config.foot_ik.as_ref().is_some_and(|f| i < f.feet.len())) {
        return Some(choices.joints.iter().map(|j| (j.label.clone(), Edit::FootToe(i, j.reference.clone()))).collect());
    }
    None
}

pub(super) fn selected(before: &SerializedRig3D, edit: &Edit) -> bool {
    match edit {
        Edit::ConstraintJoint(i, joint) => before.constraints.get(*i).is_some_and(|c| match c {
            RigConstraint3D::Aim(a) => a.joint == *joint,
            RigConstraint3D::Parent(p) => p.joint == *joint,
            RigConstraint3D::Rotation(r) => r.joint == *joint,
            RigConstraint3D::Position(p) => p.joint == *joint,
            RigConstraint3D::TwoBoneIk(_) => false,
        }),
        Edit::ConstraintSource(i, source) => before.constraints.get(*i).is_some_and(|c| match c {
            RigConstraint3D::Parent(p) => p.source_joint == *source,
            RigConstraint3D::Rotation(r) => r.source_joint == *source,
            RigConstraint3D::Position(p) => p.source_joint == *source,
            _ => false,
        }),
        Edit::ConstraintChain(i, [root, mid, tip]) => before.constraints.get(*i).is_some_and(|c| match c {
            RigConstraint3D::TwoBoneIk(ik) => ik.root == *root && ik.mid == *mid && ik.tip == *tip,
            _ => false,
        }),
        Edit::FootPelvis(joint) => before.foot_ik.as_ref().is_some_and(|f| f.pelvis == *joint),
        Edit::FootChain(i, [hip, knee, ankle]) => before.foot_ik.as_ref().and_then(|f| f.feet.get(*i))
            .is_some_and(|foot| foot.hip == *hip && foot.knee == *knee && foot.ankle == *ankle),
        Edit::FootToe(i, toe) => before.foot_ik.as_ref().and_then(|f| f.feet.get(*i))
            .is_some_and(|foot| foot.toe.as_ref() == Some(toe)),
    }
}

pub(super) fn apply_picker(config: &mut SerializedRig3D, edit: Edit) -> Option<()> {
    match edit {
        Edit::ConstraintJoint(i, joint) => match config.constraints.get_mut(i)? {
            RigConstraint3D::Aim(a) => a.joint = joint,
            RigConstraint3D::Parent(p) if p.source_joint != joint => p.joint = joint,
            RigConstraint3D::Rotation(r) if r.source_joint != joint => r.joint = joint,
            RigConstraint3D::Position(p) if p.source_joint != joint => p.joint = joint,
            _ => return None,
        },
        Edit::ConstraintSource(i, source) => match config.constraints.get_mut(i)? {
            RigConstraint3D::Parent(p) if p.joint != source => p.source_joint = source,
            RigConstraint3D::Rotation(r) if r.joint != source => r.source_joint = source,
            RigConstraint3D::Position(p) if p.joint != source => p.source_joint = source,
            _ => return None,
        },
        Edit::ConstraintChain(i, [root, mid, tip]) => match config.constraints.get_mut(i)? {
            RigConstraint3D::TwoBoneIk(ik) => (ik.root, ik.mid, ik.tip) = (root, mid, tip),
            _ => return None,
        },
        Edit::FootPelvis(pelvis) => config.foot_ik.as_mut()?.pelvis = pelvis,
        Edit::FootChain(i, [hip, knee, ankle]) => {
            let foot = config.foot_ik.as_mut()?.feet.get_mut(i)?;
            (foot.hip, foot.knee, foot.ankle) = (hip, knee, ankle);
        }
        Edit::FootToe(i, toe) => config.foot_ik.as_mut()?.feet.get_mut(i)?.toe = Some(toe),
    }
    Some(())
}

pub(super) fn numeric<'a>(config: &'a mut SerializedRig3D, id: &str) -> Option<&'a mut f32> {
    if let Some(i) = indexed(id, "Rig3dConWeight_") {
        return Some(match config.constraints.get_mut(i)? {
            RigConstraint3D::TwoBoneIk(c) => &mut c.weight,
            RigConstraint3D::Aim(c) => &mut c.weight,
            RigConstraint3D::Parent(c) => &mut c.weight,
            RigConstraint3D::Rotation(c) => &mut c.weight,
            RigConstraint3D::Position(c) => &mut c.weight,
        });
    }
    if let Some((i, axis)) = indexed_pair(id, "Rig3dConIkTgt_") {
        return if let RigConstraint3D::TwoBoneIk(c) = config.constraints.get_mut(i)? { c.target.get_mut(axis) } else { None };
    }
    if let Some((i, axis)) = indexed_pair(id, "Rig3dConIkPole_") {
        return if let RigConstraint3D::TwoBoneIk(c) = config.constraints.get_mut(i)? { c.pole.get_mut(axis) } else { None };
    }
    if let Some((i, axis)) = indexed_pair(id, "Rig3dConAimAxis_") {
        return if let RigConstraint3D::Aim(c) = config.constraints.get_mut(i)? { c.local_axis.get_mut(axis) } else { None };
    }
    if let Some((i, axis)) = indexed_pair(id, "Rig3dConAimTgt_") {
        return if let RigConstraint3D::Aim(c) = config.constraints.get_mut(i)? { c.target.get_mut(axis) } else { None };
    }
    if let Some((i, axis)) = indexed_pair(id, "Rig3dConParOff_") {
        return if let RigConstraint3D::Parent(c) = config.constraints.get_mut(i)? { c.translation_offset.get_mut(axis) } else { None };
    }
    if let Some((i, axis)) = indexed_pair(id, "Rig3dConParRot_") {
        return if let RigConstraint3D::Parent(c) = config.constraints.get_mut(i)? { c.rotation_offset_deg.get_mut(axis) } else { None };
    }
    if let Some((i, axis)) = indexed_pair(id, "Rig3dConRotOff_") {
        return if let RigConstraint3D::Rotation(c) = config.constraints.get_mut(i)? { c.offset_deg.get_mut(axis) } else { None };
    }
    if let Some((i, axis)) = indexed_pair(id, "Rig3dConPosOff_") {
        return if let RigConstraint3D::Position(c) = config.constraints.get_mut(i)? { c.offset.get_mut(axis) } else { None };
    }
    let foot_ik = config.foot_ik.as_mut()?;
    match id {
        "Rig3dFootWeight" => Some(&mut foot_ik.weight),
        "Rig3dFootRayOff" => Some(&mut foot_ik.ray_origin_offset_y),
        "Rig3dFootRayDist" => Some(&mut foot_ik.ray_distance),
        "Rig3dFootPelvisDrop" => Some(&mut foot_ik.max_pelvis_drop),
        "Rig3dFootPelvisSmooth" => Some(&mut foot_ik.pelvis_smooth_speed),
        "Rig3dFootSmooth" => Some(&mut foot_ik.foot_smooth_speed),
        "Rig3dFootMaxTilt" => Some(&mut foot_ik.max_foot_tilt_deg),
        _ => {
            if let Some(i) = indexed(id, "Rig3dFootChainHeight_") {
                Some(&mut foot_ik.feet.get_mut(i)?.foot_height)
            } else if let Some(i) = indexed(id, "Rig3dFootChainWeight_") {
                Some(&mut foot_ik.feet.get_mut(i)?.weight)
            } else if let Some((i, axis)) = indexed_pair(id, "Rig3dFootChainPole_") {
                foot_ik.feet.get_mut(i)?.pole_offset.get_mut(axis)
            } else {
                None
            }
        }
    }
}

pub(super) fn numeric_valid(id: &str, value: f32) -> bool {
    if !value.is_finite() { return false; }
    if id.contains("Weight") && !(0.0..=1.0).contains(&value) { return false; }
    if id == "Rig3dFootRayDist" && value <= 0.0 { return false; }
    if matches!(id, "Rig3dFootPelvisDrop" | "Rig3dFootPelvisSmooth" | "Rig3dFootSmooth") && value < 0.0 { return false; }
    if id.starts_with("Rig3dFootChainHeight_") && value < 0.0 { return false; }
    if id == "Rig3dFootMaxTilt" && !(0.0..=89.0).contains(&value) { return false; }
    true
}

pub(super) fn validate_after(config: &SerializedRig3D, id: &str) -> bool {
    if let Some((i, _)) = indexed_pair(id, "Rig3dConAimAxis_")
        && let Some(RigConstraint3D::Aim(aim)) = config.constraints.get(i)
    {
        let len_sq: f64 = aim.local_axis.into_iter().map(|x| f64::from(x).powi(2)).sum();
        return len_sq >= 1.0e-12;
    }
    true
}

pub(super) fn apply_action(config: &mut SerializedRig3D, choices: Option<&RigChoices3D>, id: &str) -> Option<&'static str> {
    match id {
        "Rig3dConAddIk" => {
            let [root, mid, tip] = chains_raw(choices?).into_iter().next()?.1;
            config.constraints.push(RigConstraint3D::TwoBoneIk(RigTwoBoneIk3D {
                enabled: true, root, mid, tip, target: [1.0, 0.0, 0.0], pole: [0.0, 1.0, 0.0], weight: 1.0,
            }));
            Some("Add 3D Two-Bone IK Constraint")
        }
        "Rig3dConAddAim" => {
            let joint = choices?.joints.first()?.reference.clone();
            config.constraints.push(RigConstraint3D::Aim(RigAimConstraint3D {
                enabled: true, joint, local_axis: [0.0, 0.0, 1.0], target: [0.0, 0.0, 1.0], weight: 1.0,
            }));
            Some("Add 3D Aim Constraint")
        }
        "Rig3dConAddParent" => {
            let joints = &choices?.joints;
            if joints.len() < 2 { return None; }
            config.constraints.push(RigConstraint3D::Parent(RigParentConstraint3D {
                enabled: true,
                joint: joints[1].reference.clone(),
                source_joint: joints[0].reference.clone(),
                affect_translation: true,
                affect_rotation: true,
                translation_offset: [0.0; 3],
                rotation_offset_deg: [0.0; 3],
                weight: 1.0,
            }));
            Some("Add 3D Parent Constraint")
        }
        "Rig3dConAddRot" => {
            let joints = &choices?.joints;
            if joints.len() < 2 { return None; }
            config.constraints.push(RigConstraint3D::Rotation(RigRotationConstraint3D {
                enabled: true,
                joint: joints[1].reference.clone(),
                source_joint: joints[0].reference.clone(),
                offset_deg: [0.0; 3],
                weight: 1.0,
            }));
            Some("Add 3D Rotation Constraint")
        }
        "Rig3dConAddPos" => {
            let joints = &choices?.joints;
            if joints.len() < 2 { return None; }
            config.constraints.push(RigConstraint3D::Position(RigPositionConstraint3D {
                enabled: true,
                joint: joints[1].reference.clone(),
                source_joint: joints[0].reference.clone(),
                offset: [0.0; 3],
                weight: 1.0,
            }));
            Some("Add 3D Position Constraint")
        }
        "Rig3dFootAdd" => {
            if config.foot_ik.is_some() { return None; }
            let pelvis = choices?.joints.first()?.reference.clone();
            config.foot_ik = Some(RigFootGroundingIk3D { pelvis, ..Default::default() });
            Some("Add 3D Foot Grounding IK")
        }
        "Rig3dFootRm" => { config.foot_ik.take()?; Some("Remove 3D Foot Grounding IK") }
        "Rig3dFootEn" => { let f = config.foot_ik.as_mut()?; f.enabled = !f.enabled; Some("Toggle 3D Foot Grounding IK") }
        "Rig3dFootAlign" => {
            let f = config.foot_ik.as_mut()?;
            f.align_foot_rotation = !f.align_foot_rotation;
            Some("Toggle Foot Alignment")
        }
        "Rig3dFootAddChain" => {
            let chains = chains_raw(choices?);
            let f = config.foot_ik.as_mut()?;
            let chosen = chains.iter()
                .find(|(_, [_, _, ankle])| !f.feet.iter().any(|existing| &existing.ankle == ankle))
                .or_else(|| chains.first())?
                .1.clone();
            let name = format!("Foot {}", f.feet.len() + 1);
            let [hip, knee, ankle] = chosen;
            f.feet.push(RigFootChain3D { name, hip, knee, ankle, ..Default::default() });
            Some("Add Foot Grounding Chain")
        }
        _ => {
            if let Some(i) = indexed(id, "Rig3dConEn_") {
                let flag = constraint_enabled_mut(config.constraints.get_mut(i)?);
                *flag = !*flag;
                Some("Toggle 3D Constraint")
            } else if let Some(i) = indexed(id, "Rig3dConUp_").filter(|&i| i > 0 && i < config.constraints.len()) {
                config.constraints.swap(i - 1, i);
                Some("Reorder 3D Constraints")
            } else if let Some(i) = indexed(id, "Rig3dConDown_").filter(|&i| i + 1 < config.constraints.len()) {
                config.constraints.swap(i, i + 1);
                Some("Reorder 3D Constraints")
            } else if let Some(i) = indexed(id, "Rig3dConRm_").filter(|&i| i < config.constraints.len()) {
                config.constraints.remove(i);
                Some("Remove 3D Constraint")
            } else if let Some(i) = indexed(id, "Rig3dConParT_") {
                if let RigConstraint3D::Parent(p) = config.constraints.get_mut(i)? {
                    p.affect_translation = !p.affect_translation;
                    Some("Toggle Parent Translation")
                } else { None }
            } else if let Some(i) = indexed(id, "Rig3dConParR_") {
                if let RigConstraint3D::Parent(p) = config.constraints.get_mut(i)? {
                    p.affect_rotation = !p.affect_rotation;
                    Some("Toggle Parent Rotation")
                } else { None }
            } else if let Some(i) = indexed(id, "Rig3dFootChainRm_") {
                let feet = &mut config.foot_ik.as_mut()?.feet;
                if i < feet.len() { feet.remove(i); Some("Remove Foot Grounding Chain") } else { None }
            } else if let Some(i) = indexed(id, "Rig3dFootToeClr_") {
                let foot = config.foot_ik.as_mut()?.feet.get_mut(i)?;
                foot.toe.take()?;
                Some("Clear Foot Toe Joint")
            } else { None }
        }
    }
}
