use super::*;
use me_asset::{AssetMeta, ImporterKind};
use me_render::{SpriteSkin2D, sprite_ik::{IkEffector2D, RuntimeIkTargetBinding}};

const ADD: &str = "AddComp_SpriteIk2D";
const CREATE: &str = "Btn_IkCreateTarget_1";
pub(super) const RIG: &str = "assets/sprite-ik-2d/Rigs/TwoJointArm.spriterig.ron";

fn add_menu(ed: &mut Verification) -> VerifyResult {
    inspect(ed, "OpenAddCompBtn")?;
    click(ed, "MenuSub_comp-render-2d")
}

fn choice(ed: &mut Verification, needle: &str) -> VerifyResult {
    let tree = ed.tree();
    let id = tree.iter().find_map(|(_, n)| {
        let label = match &n.kind { WidgetKind::Label { text, .. } => text, WidgetKind::Button { label, .. } => label, _ => return None };
        if !label.contains(needle) { return None; }
        let p = center(n.computed_rect);
        let hit = hover_name(&tree, p[0], p[1]);
        (!hit.is_empty()).then_some(hit)
    }).ok_or_else(|| format!("no visible picker option {needle}"))?;
    click(ed, &id)
}

pub(super) fn create(ed: &mut Verification) -> VerifyResult {
    let host = open(ed, "K1_ReachCcw")?;
    angles(ed, host, &[0.0, 90.0])?;
    pixels(ed, &[([168, 94], [255, 0, 0]), ([180, 76], [0, 255, 255]), ([185, 76], [0, 255, 255]), ([175, 90], [255, 0, 0])])?;
    // Arrange a raw Sprite Renderer from K1 so both Add Component entry points can be driven.
    ed.app.world.entity_mut(host).remove::<(SpriteSkin2D, SpriteIk2D)>();
    ed.app.tick_edit_only();
    add_menu(ed)?;
    click(ed, ADD)?;
    ensure(ed.app.world.get::<SpriteIk2D>(host).is_some() && ed.app.world.get::<SpriteSkin2D>(host).is_none(), "Add IK did not attach the manager to the unskinned sprite")?;
    add_menu(ed)?;
    let menu = ed.tree();
    ensure(label_under(&menu, ADD, "Sprite IK 2D") && label_under(&menu, ADD, "Already added"), "IK Add Component duplicate guard missing")?;
    let before = history(ed);
    click(ed, ADD)?;
    ensure(history(ed) == before, "duplicate Add Component wrote a transaction")?;
    key(ed, KeyCode::Escape, PLAIN);
    expand_ik(ed)?;
    inspect(ed, "Btn_IkAddSpriteSkin2D")?;
    inspect(ed, "Slot_Skin2dRig")?;
    let guid = AssetMeta::read(&ed.state.project_root.join(RIG), RIG, ImporterKind::SpriteRig2D)?.guid;
    click(ed, &format!("SkinRigPick_{guid}"))?;
    ensure(ed.app.world.get::<SpriteSkin2D>(host).and_then(|skin| skin.rig_guid) == Some(guid), "TwoJointArm rig did not bind")?;
    expand_ik(ed)?;
    if ik(ed, host).solvers.is_empty() { inspect(ed, "Btn_IkAddChain")?; }
    // Rebind from a distinct authored state so the Mid selection must produce a transaction.
    if ik(ed, host).solvers[0].mid_joint_id == 2 {
        let mut manager = ed.app.world.get_mut::<SpriteIk2D>(host).unwrap();
        let chain = &mut manager.solvers[0];
        chain.root_joint_id = 0;
        chain.mid_joint_id = 0;
        ed.app.tick_edit_only();
    }
    let unbound = ik(ed, host).solvers[0].clone();
    let undo = history(ed).0;
    inspect(ed, "Pick_IkMidJoint_1")?;
    choice(ed, "#2 Forearm")?;
    let chain = &ik(ed, host).solvers[0];
    ensure((chain.root_joint_id, chain.mid_joint_id) == (1, 2)
        && chain.effector == IkEffector2D::LocalOffset { offset: [1.0, 0.0] } && !chain.constrain_effector_rotation
        && history(ed).0 == undo + 1, "Mid picker did not atomically bind Root and Local Offset")?;
    let bound = chain.clone();
    select(ed, host)?;
    key(ed, KeyCode::KeyZ, CTRL);
    ensure(ik(ed, host).solvers[0] == unbound && history(ed).0 == undo, "single Undo did not revert the joint bindings")?;
    key(ed, KeyCode::KeyY, CTRL);
    ensure(ik(ed, host).solvers[0] == bound && history(ed).0 == undo + 1, "single Redo did not restore the joint bindings")?;
    reveal(ed, "Btn_IkEffModeJoint_1")?;
    let tree = ed.tree();
    ensure(tree.iter().any(|(_, node)| node.name.starts_with("Btn_IkEffModeJoint_1")), "leaf Joint mode control missing")?;
    if let Some(r) = find_named_rect(&tree, "Btn_IkEffModeJoint_1") { ed.click_position(center(r)); }
    ensure(matches!(ik(ed, host).solvers[0].effector, IkEffector2D::LocalOffset { .. }) && history(ed).0 == undo + 1, "leaf Joint mode was actionable")?;

    let before = geometry(ed, host)?.effectors[0].position;
    let undo = history(ed).0;
    inspect(ed, CREATE)?;
    let created = target(ed, host);
    let after = geometry(ed, host)?.effectors[0].position;
    ensure(history(ed).0 == undo + 1 && after.into_iter().zip(before).all(|(a, b)| near(a, b)), "create-at-tip moved effector or used multiple Undo entries")?;
    select(ed, host)?;
    key(ed, KeyCode::KeyZ, CTRL);
    ensure(ed.app.world.get_entity(created).is_err() && ik(ed, host).solvers[0].target == RuntimeIkTargetBinding::Unassigned && history(ed).0 == undo,
        "single Undo did not remove both new target and its binding")?;
    key(ed, KeyCode::KeyY, CTRL);
    let saved = super::super::capture_binding(ed, host).ok_or("missing save candidate binding")?;
    let path = ed.state.active_scene_path.clone().ok_or("no active scene path")?;
    key(ed, KeyCode::KeyS, CTRL);
    ensure(!ed.state.scene_dirty, "Ctrl+S did not save authored binding")?;
    ed.state.open_scene_document(&path, &mut ed.app)?;
    let reopened = find_host(ed).ok_or("reopen lost Sprite IK host")?;
    ensure(!ed.state.scene_dirty && super::super::capture_binding(ed, reopened).as_ref() == Some(&saved), "saved IK binding changed after reopen")?;
    target(ed, reopened);
    Ok(())
}

pub(super) fn narrow(ed: &mut Verification) -> VerifyResult {
    let host = open(ed, "K5_TargetMissing")?;
    skinning_2d::layout(ed, 200.0, false, "timeline");
    expand_ik(ed)?;
    let tree = ed.tree();
    let bounds = rect(&tree, "InspectorBody")?;
    ensure((bounds.width - 200.0).abs() <= 1.0, format!("requested 200 px Inspector, got {}", bounds.width))?;
    for id in ["Panel_IkChain_1", "Banner_IkTargetMissing_1", "Input_IkOffsetX_1", "Input_IkOffsetY_1", SLOT] { rect(&tree, id)?; }
    let chain = &ik(ed, host).solvers[0];
    let RuntimeIkTargetBinding::Missing(stable) = chain.target else { return Err("K5 missing fixture lost missing reference".into()); };
    ensure(label_under(&tree, SLOT, &format!("Missing (#{stable})")), "missing slot did not preserve stable ID suffix")?;
    let x = rect(&tree, "Input_IkOffsetX_1")?;
    let y = rect(&tree, "Input_IkOffsetY_1")?;
    ensure(x.y + x.height <= y.y + 0.01, "offset axes do not have independent rows")?;
    let controls: Vec<_> = tree.iter().filter(|(_, n)| {
        let id = n.name.as_str();
        !id.contains("::") && (id.contains("_Ik") || id.ends_with("_SpriteIk2D"))
            && !n.style.hit_test_transparent
            && matches!(n.kind, WidgetKind::Button { .. } | WidgetKind::Toggle { .. } | WidgetKind::Slider { .. } | WidgetKind::TextInput { .. })
    }).map(|(_, n)| (n.name.clone(), n.computed_rect)).collect();
    ensure(controls.len() >= 15, "IK Inspector layout omitted interactive controls")?;
    for (i, (id, r)) in controls.iter().enumerate() {
        ensure(r.width >= 20.0 && r.x >= bounds.x - 0.01 && r.x + r.width <= bounds.x + bounds.width + 0.01, format!("{id} clipped or narrower than 20 px: {r:?}"))?;
        for (other, s) in &controls[..i] {
            let overlap = (r.x + r.width).min(s.x + s.width) - r.x.max(s.x) > 0.01 && (r.y + r.height).min(s.y + s.height) - r.y.max(s.y) > 0.01;
            ensure(!overlap, format!("{id} overlaps {other}"))?;
        }
        reveal(ed, id)?;
        let tree = ed.tree();
        let p = center(rect(&tree, id)?);
        let hit = hover_name(&tree, p[0], p[1]);
        ensure(hit == *id, format!("200 px center of {id} hit {hit}"))?;
    }
    for (_, n) in tree.iter().filter(|(_, n)| n.name.starts_with("Banner_IkTargetMissing_1::") || n.name.starts_with("Lbl_Ik")) {
        ensure(n.name.contains("::"), format!("IK status child has invalid ID: {}", n.name))?;
    }
    let rail = tree.iter().find_map(|(_, n)| (n.name == "Banner_IkTargetMissing_1::bar").then_some(n)).ok_or("missing IK diagnostic rail")?;
    ensure(rail.style.corner_radius == 0.0 && (rail.computed_rect.width - 2.0).abs() <= 0.01, "IK diagnostic rail must be square and 2 px wide")?;
    for (_, node) in tree.iter().filter(|(_, n)| n.name.starts_with("Slot_IkTarget_1") || n.name.starts_with("Input_IkOffset")) {
        let (text, font_size) = match &node.kind {
            WidgetKind::Label { text, font_size } => (text, *font_size),
            WidgetKind::Button { label, .. } | WidgetKind::TextInput { value: label, .. } => (label, if node.style.font_size > 0.0 { node.style.font_size } else { 12.0 }),
            _ => continue,
        };
        if text.is_empty() { continue; }
        let pad = node.style.pad.map_or(2.0 * node.style.padding, |pad| pad[0] + pad[2]);
        let width = crate::kit::measure(text, font_size, node.style.font);
        ensure(width + pad <= node.computed_rect.width + 0.5, format!("{} clips its displayed text {text:?}", node.name))?;
    }

    inspect(ed, "Input_IkOffsetX_1")?;
    let focus = ed.state.focused_input.clone();
    let mode = ed.state.gizmo_mode;
    let undo = history(ed);
    let current = transform(ed, host);
    let camera = ed.state.scene_camera_pose();
    for code in [KeyCode::KeyQ, KeyCode::KeyW, KeyCode::KeyE, KeyCode::KeyR, KeyCode::KeyT, KeyCode::KeyF, KeyCode::Space, KeyCode::Delete] {
        key(ed, code, PLAIN);
        ensure(ed.state.focused_input == focus && ed.state.gizmo_mode == mode && ed.state.selected == Some(host)
            && history(ed) == undo && same_transform(transform(ed, host), current) && !ed.state.is_playing
            && ed.state.scene_camera_pose() == camera, format!("focused offset input leaked {code:?}"))?;
    }
    Ok(())
}
