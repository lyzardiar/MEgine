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

pub(super) fn choice(ed: &mut Verification, evidence: &Evidence, needle: &str) -> VerifyResult {
    let tree = ed.tree();
    let id = tree.iter().find_map(|(_, n)| {
        let label = match &n.kind { WidgetKind::Label { text, .. } => text, WidgetKind::Button { label, .. } => label, _ => return None };
        if !label.contains(needle) { return None; }
        let p = center(n.computed_rect);
        let hit = hover_name(&tree, p[0], p[1]);
        (!hit.is_empty()).then_some(hit)
    }).ok_or_else(|| format!("no visible picker option {needle}"))?;
    evidence.write("picker_click", evidence::named_node(&tree, &id)?)?;
    click(ed, &id)
}

pub(super) fn create(ed: &mut Verification, evidence: &Evidence) -> VerifyResult {
    let host = open(ed, "K1_ReachCcw")?;
    angles(ed, host, &[0.0, 90.0])?;
    pixels(ed, &[([168, 94], [255, 0, 0]), ([180, 76], [0, 255, 255]), ([185, 76], [0, 255, 255]), ([175, 90], [255, 0, 0])])?;
    // Arrange a raw Sprite Renderer from K1 so both Add Component entry points can be driven.
    ed.app.world.entity_mut(host).remove::<(SpriteSkin2D, SpriteIk2D)>();
    ed.app.tick_edit_only();
    add_menu(ed)?;
    evidence.click_visible(ed, ADD)?;
    evidence.state(ed, host, "attach")?;
    ensure(ed.app.world.get::<SpriteIk2D>(host).is_some() && ed.app.world.get::<SpriteSkin2D>(host).is_none(), "Add IK did not attach the manager to the unskinned sprite")?;
    add_menu(ed)?;
    let menu = ed.tree();
    ensure(label_under(&menu, ADD, "Sprite IK 2D") && label_under(&menu, ADD, "Already added"), "IK Add Component duplicate guard missing")?;
    let before = history(ed);
    evidence.click_visible(ed, ADD)?;
    ensure(history(ed) == before, "duplicate Add Component wrote a transaction")?;
    key(ed, KeyCode::Escape, PLAIN);
    ensure(ed.state.open_menu == crate::state::OpenMenu::AddComponent && ed.state.submenu_id.is_none(),
        "Escape did not return from Rendering 2D to the Add Component root")?;
    key(ed, KeyCode::Escape, PLAIN);
    ensure(ed.state.open_menu == crate::state::OpenMenu::None, "Escape did not dismiss Add Component")?;
    expand_ik(ed)?;
    evidence.click(ed, "Btn_IkAddSpriteSkin2D")?;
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
    choice(ed, evidence, "#2 Forearm")?;
    evidence.state(ed, host, "mid_bound")?;
    let chain = &ik(ed, host).solvers[0];
    ensure((chain.root_joint_id, chain.mid_joint_id) == (1, 2)
        && chain.effector == IkEffector2D::LocalOffset { offset: [1.0, 0.0] } && !chain.constrain_effector_rotation
        && history(ed).0 == undo + 1, "Mid picker did not atomically bind Root and Local Offset")?;
    let bound = chain.clone();
    select(ed, host)?;
    evidence.undo(ed)?;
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
    let bend = ik(ed, host).solvers[0].bend_direction;
    evidence.state(ed, host, "before_create")?;
    reveal(ed, CREATE)?;
    let [x, y] = center(rect(&ed.tree(), CREATE)?);
    ed.move_cursor([x, y]);
    let hit = hover_name(&ed.tree(), x, y);
    ensure(hit == CREATE, format!("At Tip center [{x}, {y}] hit {hit} after leaving the leaf Joint button"))?;
    evidence.click_visible(ed, CREATE)?;
    evidence.state(ed, host, "created")?;
    ensure(ik(ed, host).solvers[0].bend_direction == bend, "creating the IK target changed the bend direction")?;
    let created = target(ed, host);
    let after = geometry(ed, host)?.effectors[0].position;
    ensure(history(ed).0 == undo + 1 && after.into_iter().zip(before).all(|(a, b)| near(a, b)), "create-at-tip moved effector or used multiple Undo entries")?;
    select(ed, host)?;
    evidence.undo(ed)?;
    evidence.state(ed, host, "create_undone")?;
    ensure(ed.app.world.get_entity(created).is_err() && ik(ed, host).solvers[0].target == RuntimeIkTargetBinding::Unassigned && history(ed).0 == undo,
        "single Undo did not remove both new target and its binding")?;
    key(ed, KeyCode::KeyY, CTRL);
    let saved = super::super::capture_binding(ed, host).ok_or("missing save candidate binding")?;
    // Save the edited scene alongside the copied fixtures so later cases can reopen pristine K1.
    let path = ed.state.active_scene_path.as_ref().ok_or("no active scene path")?.with_file_name("K1_AuthoringSaved.mscene.ron");
    ed.state.active_scene_path = Some(path.clone());
    key(ed, KeyCode::KeyS, CTRL);
    ensure(!ed.state.scene_dirty, "Ctrl+S did not save authored binding")?;
    ed.state.open_scene_document(&path, &mut ed.app)?;
    let reopened = find_host(ed).ok_or("reopen lost Sprite IK host")?;
    ensure(!ed.state.scene_dirty && super::super::capture_binding(ed, reopened).as_ref() == Some(&saved), "saved IK binding changed after reopen")?;
    target(ed, reopened);
    evidence.state(ed, reopened, "saved_and_reopened")
}

pub(super) fn from_tip(ed: &mut Verification, evidence: &Evidence) -> VerifyResult {
    let host = open(ed, "K1_ThreeJointFree")?;
    let previous = target(ed, host);
    expand_ik(ed)?;
    inspect(ed, "Btn_IkChainDelete_1")?;
    ensure(ik(ed, host).solvers.is_empty(), "delete did not clear the original solver")?;
    let before = history(ed).0;
    inspect(ed, "Btn_IkFromTip")?;
    choice(ed, evidence, "#3 Tip")?;
    let chain = ik(ed, host).solvers.first().ok_or("chain not created")?;
    ensure(history(ed).0 == before + 1 && chain.root_joint_id == 1 && chain.mid_joint_id == 2
        && chain.effector == IkEffector2D::Joint { tip_joint_id: 3 }, "tip choice did not author its two ancestors in one edit")?;
    let goal = target(ed, host);
    let saved = super::super::capture_binding(ed, host).ok_or("new target was not bound")?;
    ensure(previous != goal && ed.app.world.get_entity(previous).is_ok(), "creating a new chain reused or removed the previous goal")?;
    evidence.state(ed, host, "from_tip")?;
    select(ed, host)?;
    evidence.undo(ed)?;
    ensure(history(ed).0 == before && ik(ed, host).solvers.is_empty() && ed.app.world.get_entity(goal).is_err(), "undo left a chain or target")?;
    key(ed, KeyCode::KeyY, CTRL);
    ensure(super::super::capture_binding(ed, host).as_ref() == Some(&saved), "redo changed the binding or target ID")?;
    evidence.undo(ed)?;
    inspect(ed, "Btn_IkFromTip")?;
    ed.tree();
    key(ed, KeyCode::ArrowDown, PLAIN);
    ensure(ed.state.menu_navigation.focus.as_deref() == Some("IkChoice_Btn_IkFromTip_3"), "Down did not focus the tip")?;
    key(ed, KeyCode::Enter, PLAIN);
    ensure(history(ed).0 == before + 1 && ik(ed, host).solvers.first().is_some_and(|c|
        c.effector == IkEffector2D::Joint { tip_joint_id: 3 } && c.target.resolve_target(&ed.app.world).is_some()), "keyboard choice did not create the bound chain")?;
    evidence.state(ed, host, "keyboard_from_tip")?;

    let slot = format!("Slot_IkTarget_{}", ik(ed, host).solvers[0].id);
    let goal = target(ed, host);
    let query = format!("#{})", me_scene::scene_record_id(&ed.app.world, previous).ok_or("missing original goal ID")?);
    inspect(ed, &slot)?;
    ed.controls.route_key(crate::keyboard::EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(&query) },
        &mut ed.state, &mut ed.app, Some(&mut ed.compositor.scene_renderer));
    ed.tree();
    key(ed, KeyCode::Enter, PLAIN);
    ensure(target(ed, host) == goal && history(ed).0 == before + 1, "search cleared the target")?;
    key(ed, KeyCode::ArrowDown, PLAIN);
    key(ed, KeyCode::Enter, PLAIN);
    ensure(target(ed, host) == previous && history(ed).0 == before + 2, "Down and Enter did not bind the filtered goal")?;
    evidence.undo(ed)?;
    ensure(target(ed, host) == goal, "undo lost the new goal")
}

pub(super) fn match_pose(ed: &mut Verification, evidence: &Evidence) -> VerifyResult {
    let host = open(ed, "K5_TargetLifecycle")?;
    preview(ed, 30)?;
    expand_ik(ed)?;
    let goal = target(ed, host);
    let original = transform(ed, goal);
    let binding = ik(ed, host).solvers[0].target;
    let undo = history(ed).0;
    evidence.click(ed, CREATE)?;
    let created = target(ed, host);
    let solved = transform(ed, created);
    ensure(created != goal && history(ed).0 == undo + 1 && near(solved.translation[0], 0.0) && near(solved.translation[1], 2.0)
        && same_transform(transform(ed, goal), original), format!("At Tip did not create a separate goal at the solved tip: {solved:?}"))?;
    evidence.state(ed, host, "created_at_solved_tip")?;
    select(ed, host)?;
    evidence.undo(ed)?;
    ensure(history(ed).0 == undo && ik(ed, host).solvers[0].target == binding && ed.app.world.get_entity(created).is_err(),
        "undo failed to restore the original target")?;
    ensure(ed.state.anim2d.preview.is_some_and(|session| session.tick == 30), "undo lost the animation preview")?;
    let align = "Btn_IkMatchPose_1";
    evidence.click(ed, align)?;
    let matched = transform(ed, goal);
    let heading = matched.rotation_quat() * me_base::Vec3::X;
    ensure(ik(ed, host).solvers[0].target == binding && history(ed).0 == undo + 1 && near(matched.translation[0], 1.0)
        && near(matched.translation[1], 1.0) && near(heading.x, 0.0) && near(heading.y, 1.0),
        format!("match did not copy the tick 30 FK position and heading: {matched:?}"))?;
    angles(ed, host, &[0.0, 90.0])?;
    evidence.state(ed, host, "matched_fk")?;
    evidence.click(ed, align)?;
    ensure(history(ed).0 == undo + 1 && same_transform(transform(ed, goal), matched), "repeated match added an edit")?;
    evidence.undo(ed)?;
    ensure(history(ed).0 == undo && same_transform(transform(ed, goal), original), "undo failed to restore target transform")?;
    key(ed, KeyCode::KeyY, CTRL);
    ensure(ik(ed, host).solvers[0].target == binding && same_transform(transform(ed, goal), matched), "redo changed target identity or pose")?;
    evidence.state(ed, host, "matched_redone")
}

pub(super) fn narrow(ed: &mut Verification, evidence: &Evidence) -> VerifyResult {
    let host = open(ed, "K5_TargetMissing")?;
    skinning_2d::layout(ed, 200.0, false, "timeline");
    expand_ik(ed)?;
    let tree = ed.tree();
    let bounds = rect(&tree, "InspectorBody")?;
    ensure((bounds.width - 200.0).abs() <= 1.0, format!("requested 200 px Inspector, got {}", bounds.width))?;
    for (label, id) in [("chain", "Fold_IkChain_1"), ("diagnostic", "Banner_IkTargetMissing_1")] {
        reveal(ed, id)?;
        let tree = ed.tree();
        let r = rect(&tree, id)?;
        ensure(r.y < bounds.y + bounds.height && r.y + r.height > bounds.y, format!("{id} is outside the Inspector clip"))?;
        evidence.frame(ed, label, "InspectorBody")?;
    }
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
    }).map(|(_, n)| (n.name.clone(), n.computed_rect, n.parent.and_then(|p| tree.get(p)).map(|p| p.name.as_str()))).collect();
    ensure(controls.len() == 27, format!("expected 27 interactive IK Inspector controls, found {}", controls.len()))?;
    ensure(controls.iter().any(|(id, ..)| id == "Btn_IkFromTip"), "missing interactive From Tip action")?;
    let min_width = controls.iter().map(|(_, r, _)| r.width).fold(f32::INFINITY, f32::min);
    ensure(near(min_width, 20.0), format!("expected a 20 px minimum control width, found {min_width}"))?;
    for (i, (id, r, parent)) in controls.iter().enumerate() {
        ensure(r.width >= 20.0 && r.x >= bounds.x - 0.01 && r.x + r.width <= bounds.x + bounds.width + 0.01, format!("{id} clipped or narrower than 20 px: {r:?}"))?;
        for (other, s, _) in &controls[..i] {
            // The shared fold button owns its enable toggle and menu. Both must fit inside it.
            if other == "Fold_SpriteIk2D" && matches!(id.as_str(), "Chk_Ik2dEnabled" | "CompMenu_SpriteIk2D") {
                ensure(*parent == Some(other.as_str()) && r.x >= s.x && r.y >= s.y && r.x + r.width <= s.x + s.width
                    && r.y + r.height <= s.y + s.height, format!("{id} escapes its header"))?;
                continue;
            }
            let overlap = (r.x + r.width).min(s.x + s.width) - r.x.max(s.x) > 0.01 && (r.y + r.height).min(s.y + s.height) - r.y.max(s.y) > 0.01;
            ensure(!overlap, format!("{id} overlaps {other}"))?;
        }
        reveal(ed, id)?;
        let tree = ed.tree();
        let p = center(rect(&tree, id)?);
        let hit = hover_name(&tree, p[0], p[1]);
        evidence.write("control", evidence::named_node(&tree, id)?)?;
        ensure(hit == *id, format!("200 px center of {id} hit {hit}"))?;
    }
    for (_, n) in tree.iter().filter(|(_, n)| n.name.starts_with("Banner_IkTargetMissing_1::") || n.name.starts_with("Lbl_Ik")) {
        ensure(n.name.contains("::"), format!("IK status child has invalid ID: {}", n.name))?;
    }
    let rail = tree.iter().find_map(|(_, n)| (n.name == "Banner_IkTargetMissing_1::bar").then_some(n)).ok_or("missing IK diagnostic rail")?;
    ensure(rail.style.corner_radius == 0.0 && (rail.computed_rect.width - 2.0).abs() <= 0.01, "IK diagnostic rail must be square and 2 px wide")?;
    let mut clipped = Vec::new();
    for (_, node) in tree.iter().filter(|(_, n)| n.name.contains("_Ik") || n.name.ends_with("_SpriteIk2D")) {
        let (text, font_size) = match &node.kind {
            WidgetKind::Label { text, font_size } => (text, *font_size),
            WidgetKind::Button { label, .. } | WidgetKind::TextInput { value: label, .. } => (label, if node.style.font_size > 0.0 { node.style.font_size } else { 12.0 }),
            _ => continue,
        };
        if text.is_empty() { continue; }
        let pad = node.style.pad.map_or(2.0 * node.style.padding, |pad| pad[0] + pad[2]);
        let width = crate::kit::measure(text, font_size, node.style.font);
        if width + pad > node.computed_rect.width + 0.5 {
            clipped.push(serde_json::json!({"id": node.name, "text": text, "required_px": width + pad, "actual_px": node.computed_rect.width}));
        }
    }
    evidence.write("text_overflow", serde_json::json!(clipped))?;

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
    ensure(clipped.is_empty(), format!("{} IK labels exceed their text boxes", clipped.len()))
}
