//! Editor diagnostics and single-transaction repairs.
use super::{author::*, *};
use me_ecs::World;
use me_render::{IkFault2D, sprite_ik::{SpriteIkReadout2D, validate_ik_chain}, sprite_skin::ResolvedSpriteRig2D};

#[derive(Default, me_ecs::Resource)]
struct ConsoleWarnings(std::collections::BTreeSet<(u64, Option<me_base::AssetGuid>, IkFault2D, Option<u32>)>);

pub(crate) fn refresh_console(state: &mut EditorState, world: &mut World) {
    let warnings: Vec<_> = world.query::<(Entity, &SpriteIkReadout2D)>().iter(world).flat_map(|(entity, readout)| {
        let stable_id = me_scene::scene_record_id(world, entity).unwrap_or_else(|| entity.to_bits());
        readout.diagnostics.iter().map(move |entry| (stable_id, readout.rig_guid, entry.fault, entry.joint_id))
    }).collect();
    if warnings.is_empty() { return; }
    let mut logged = world.get_resource_or_init::<ConsoleWarnings>();
    for (entity, rig, code, joint) in warnings {
        if logged.0.insert((entity, rig, code, joint)) {
            state.log("WARN", format!("Sprite IK 2D {code:?}: entity #{entity}, rig {rig:?}, joint {joint:?}"));
        }
    }
}

pub(crate) fn reset_console(world: &mut World) { world.remove_resource::<ConsoleWarnings>(); }

pub(super) enum Pause { Missing, Disabled, DrawMode, Inactive(Entity) }

// A paused renderer still allows setup and editing of the resolved skeleton.
pub(super) fn pause(app: &App, host: Entity) -> Option<Pause> {
    let Some(sprite) = app.world.get::<me_render::SpriteRenderer>(host) else { return Some(Pause::Missing) };
    if !sprite.enabled { return Some(Pause::Disabled); }
    if sprite.draw_mode != me_base::SpriteDrawMode::Simple { return Some(Pause::DrawMode); }
    std::iter::once(host).chain(crate::inspector_2d::inspector_ui_mask_diag::parents(app, host))
        .find(|&e| app.world.get::<me_ecs::SceneActive>(e).is_some_and(|flag| !flag.0)).map(Pause::Inactive)
}

pub(super) fn draw_pause(ui: &mut Panel<'_>, parent: UiNodeId, app: &App, host: Entity, width: f32) {
    let (id, text, action, label) = match pause(app, host) {
        None => return,
        Some(Pause::Missing) => ("Banner_IkMissingRenderer", "IK needs a Sprite Renderer.", "Btn_IkAddRenderer", "Add Sprite Renderer"),
        Some(Pause::Disabled) => ("Banner_IkDisabledRenderer", "IK paused. Sprite Renderer is disabled.", "Btn_IkEnableRenderer", "Enable Sprite Renderer"),
        Some(Pause::DrawMode) => ("Banner_IkDrawMode", "IK paused. Sprite Renderer must use Simple draw mode.", "Btn_IkUseSimpleMode", "Use Simple Draw Mode"),
        Some(Pause::Inactive(entity)) => {
            let text = format!("IK paused. {} is inactive.", name(&app.world, entity));
            let card = ui.banner(parent, "Banner_IkInactive", &text, pk::INFO, width);
            if entity != host { ui.fix(card, "Btn_IkSelectInactive", "Select Inactive Ancestor", width, true); }
            return;
        }
    };
    let card = ui.banner(parent, id, text, pk::INFO, width);
    ui.fix(card, action, label, width, true);
}

pub(super) fn written(chain: &TwoBoneIkChain2D) -> [Option<u32>; 3] {
    let tip = match chain.effector {
        IkEffector2D::Joint { tip_joint_id } if chain.constrain_effector_rotation => Some(tip_joint_id),
        _ => None,
    };
    [Some(chain.root_joint_id), Some(chain.mid_joint_id), tip]
}

pub(super) fn reserved_joints(rig: &ResolvedSpriteRig2D, ik: &SpriteIk2D, skip: Option<usize>) -> HashSet<u32> {
    ik.solvers.iter().enumerate().filter(|(slot, chain)| {
        Some(*slot) != skip && chain.enabled && validate_ik_chain(rig, chain).is_ok()
    }).flat_map(|(_, chain)| written(chain).into_iter().flatten()).collect()
}

fn repair_bind(world: &World, host: Entity, rig: &ResolvedSpriteRig2D, ik: &SpriteIk2D, index: usize) -> Option<TwoBoneIkChain2D> {
    let reserved = reserved_joints(rig, ik, Some(index));
    rig.asset().skeleton.joints.iter().find_map(|joint| {
        let parent = joint.parent_id?;
        if reserved.contains(&parent) || reserved.contains(&joint.id) { return None; }
        let mut candidate = ik.solvers[index].clone();
        set_offset(&mut candidate, [1.0, 0.0]);
        set_mid(rig, &mut candidate, joint.id);
        let lengths = lengths(world, host, rig, &candidate)?;
        lengths.into_iter().all(|length| length.is_finite() && length >= 1e-5).then_some(candidate)
    })
}

pub(super) fn lengths(world: &World, host: Entity, rig: &ResolvedSpriteRig2D, chain: &TwoBoneIkChain2D) -> Option<[f32; 2]> {
    let [root, mid, tip] = matrices(rig, chain, world.get::<me_render::sprite_skin::SpriteSkinPose2D>(host))?;
    Some([(mid.w_axis - root.w_axis).truncate().length(), (tip.w_axis - mid.w_axis).truncate().length()])
}

pub(super) fn repair_id(id: &str) -> bool {
    matches!(id, "Btn_IkDisableOverlapChain" | "Btn_IkUncheckOverlapTipRot" | "Btn_IkAutoBindValidChain" | "Btn_IkFallbackLocalOffset" |
        "Btn_IkRepairLineage" | "Btn_IkResetZeroOffset" | "Btn_IkResetOffsetUnitX" | "Btn_IkDisableConstrainRot")
}

pub(super) fn repair(id: &str, world: &World, host: Entity, rig: &ResolvedSpriteRig2D, ik: &mut SpriteIk2D, index: usize) -> bool {
    let candidate = if id == "Btn_IkAutoBindValidChain" || (id == "Btn_IkRepairLineage" && joint(rig, ik.solvers[index].mid_joint_id).and_then(|joint| joint.parent_id).is_none()) {
        let Some(candidate) = repair_bind(world, host, rig, ik, index) else { return false };
        Some(candidate)
    } else { None };
    let chain = &mut ik.solvers[index];
    if let Some(candidate) = candidate { *chain = candidate; return true; }
    match id {
        "Btn_IkDisableOverlapChain" => chain.enabled = false,
        "Btn_IkUncheckOverlapTipRot" | "Btn_IkDisableConstrainRot" => chain.constrain_effector_rotation = false,
        "Btn_IkFallbackLocalOffset" | "Btn_IkResetZeroOffset" | "Btn_IkResetOffsetUnitX" => set_offset(chain, [1.0, 0.0]),
        "Btn_IkRepairLineage" => {
            let mid = chain.mid_joint_id;
            set_mid(rig, chain, mid);
        }
        _ => return false,
    }
    true
}

pub(super) fn degenerate(world: &World, host: Entity, ik: &SpriteIk2D) -> bool {
    host_plane(world, host).is_some_and(|plane| !plane.is_finite() || determinant(plane).abs() < 1e-8)
        || ik.solvers.iter().any(|chain| matches!(chain.effector, IkEffector2D::LocalOffset { offset } if offset.iter().any(|axis| !axis.is_finite())))
        || world.get::<SpriteIkReadout2D>(host).is_some_and(|readout| readout.diagnostics.iter().any(|diagnostic| diagnostic.fault == IkFault2D::DegenerateTransform))
}

pub(super) fn draw(ui: &mut Panel<'_>, parent: UiNodeId, world: &World, host: Entity, rig: &ResolvedSpriteRig2D, ik: &SpriteIk2D, index: usize, width: f32) {
    let chain = &ik.solvers[index];
    let cid = chain.id;
    let readout = world.get::<SpriteIkReadout2D>(host);
    let suffix = |id| format!("{id}_{cid}");
    let invalid = validate_ik_chain(rig, chain).err();
    if invalid == Some(IkFault2D::InvalidJointId) {
        let missing = [Some(chain.root_joint_id), Some(chain.mid_joint_id), match chain.effector { IkEffector2D::Joint { tip_joint_id } => Some(tip_joint_id), _ => None }];
        let unset = missing.into_iter().flatten().filter(|id| joint(rig, *id).is_none()).all(|id| id == 0);
        let card = ui.banner(parent, &suffix("Banner_IkInvalidJoint"), "Invalid or unassigned joint ID.", if unset { pk::WARN } else { pk::ERR }, width);
        ui.fix(card, &suffix("Btn_IkAutoBindValidChain"), "Auto-Bind Valid Limb", width, repair_bind(world, host, rig, ik, index).is_some());
        if joint(rig, chain.root_joint_id).is_some() && joint(rig, chain.mid_joint_id).is_some() {
            ui.fix(card, &suffix("Btn_IkFallbackLocalOffset"), "Use Local Offset [1, 0]", width, true);
        }
    }
    if invalid == Some(IkFault2D::BrokenBoneChain) {
        let card = ui.banner(parent, &suffix("Banner_IkBrokenChain"), "Joints must be direct parent and child.", pk::ERR, width);
        ui.fix(card, &suffix("Btn_IkRepairLineage"), "Repair Lineage", width, true);
    }
    let zero = lengths(world, host, rig, chain).is_some_and(|lengths| lengths.into_iter().any(|length| length < 1e-5))
        || readout.is_some_and(|readout| readout.diagnostics.iter().any(|diagnostic| diagnostic.chain_id == Some(cid) && diagnostic.fault == IkFault2D::ZeroLengthBone));
    if zero {
        let card = ui.banner(parent, &suffix("Banner_IkZeroLength"), "Zero-length bone. IK keeps the FK pose.", pk::WARN, width);
        if matches!(chain.effector, IkEffector2D::LocalOffset { offset: [x,y] } if x.hypot(y) < 1e-5) {
            ui.fix(card, &suffix("Btn_IkResetZeroOffset"), "Reset Offset to (1, 0)", width, true);
        } else { ui.fix(card, &suffix("Btn_IkInspectZeroBoneRig"), "Inspect Rig Asset", width, true); }
    }
    let mut overlap = Vec::new();
    let eligible = |chain: &TwoBoneIkChain2D| chain.enabled && chain.weight.is_finite() && chain.weight > 0.0
        && chain.target.resolve_target(world).is_some() && validate_ik_chain(rig, chain).is_ok()
        && !readout.is_some_and(|readout| readout.diagnostics.iter().any(|diagnostic| diagnostic.chain_id == Some(chain.id)
            && matches!(diagnostic.fault, IkFault2D::ZeroLengthBone | IkFault2D::DegenerateTransform)));
    if ik.enabled && ik.weight > 0.0 && index < MAX_IK_SOLVERS_PER_SKIN && eligible(chain) {
        for (slot, joint) in written(chain).into_iter().enumerate().filter_map(|(slot, joint)| Some((slot, joint?))) {
            if let Some(previous) = ik.solvers[..index].iter().rev().find(|previous| eligible(previous) && written(previous).contains(&Some(joint))) {
                overlap.push((slot, joint, previous.id));
            }
        }
    }
    if !overlap.is_empty() {
        let clashes = overlap.iter().map(|(_, joint, previous)| format!("joint #{joint} with chain #{previous}")).collect::<Vec<_>>().join(", ");
        let card = ui.banner(parent, &suffix("Banner_IkOverlap"), &format!("Overlapping {clashes}. Later chain wins."), pk::WARN, width);
        ui.fix(card, &suffix("Btn_IkDisableOverlapChain"), "Disable This Chain", width, true);
        if overlap.iter().all(|(slot, _, _)| *slot == 2) {
            ui.fix(card, &suffix("Btn_IkUncheckOverlapTipRot"), "Disable Tip Rotation", width, true);
        }
    }
    if super::target_missing(world, chain.target) {
        ui.banner(parent, &suffix("Banner_IkTargetMissing"), "Target missing. Using animated pose. Ctrl+Z restores the link after deletion.", pk::ERR, width);
    }
    if matches!(chain.effector, IkEffector2D::LocalOffset { .. }) && chain.constrain_effector_rotation {
        let card = ui.banner(parent, &suffix("Note_IkRotIgnoredOffset"), "Local Offset ignores tip rotation.", pk::INFO, width);
        ui.fix(card, &suffix("Btn_IkDisableConstrainRot"), "Turn Off Constrain Rotation", width, true);
    }
}
