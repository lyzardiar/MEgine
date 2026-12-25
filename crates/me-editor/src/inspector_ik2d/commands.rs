//! Typed Inspector commands, picker choices and Hierarchy target binding.
use super::{author::*, diagnostics, input, *};
use crate::{menu_engine::{MenuEntry, item, item_ex}, state::{FocusPanel, OpenMenu}};
use me_ecs::World;
use me_scene::TransactionBatch;
use me_render::sprite_skin::ResolvedSpriteRig2D;

const MENU: &str = "CompMenu_SpriteIk2D";
const TARGET: &str = "Slot_IkTarget";
const ROOT: &str = "Pick_IkRootJoint";
const MID: &str = "Pick_IkMidJoint";
const TIP: &str = "Pick_IkTipJoint";
const JOINT: &str = "Btn_IkEffModeJoint";
const MIRROR: &str = "Pick_IkMirrorMode";
const CHOICE: &str = "IkChoice_";
pub(super) const FROM_TIP: &str = "Btn_IkFromTip";
pub(super) const SEARCH: &str = "Input_IkTargetSearch";

pub(super) fn control_id(id: &str) -> Option<(&str, u32)> {
    let (prefix, cid) = id.rsplit_once('_')?;
    let cid = cid.parse::<u32>().ok().filter(|&cid| cid != 0)?;
    Some((prefix, cid))
}

pub(super) fn toggle_fold(state: &mut EditorState, id: &'static str) {
    if !state.canvas_fields_folded.remove(id) { state.canvas_fields_folded.insert(id); }
}

fn open(state: &mut EditorState, app: &mut App, host: Entity, name: &str) {
    let Upstream::Ready(rig) = upstream(&app.world, host) else { return };
    let owner = (host, std::sync::Arc::downgrade(rig));
    app.world.get_resource_or_init::<UiState>().picker_owner = Some(owner);
    state.submenu_id = None;
    state.menu_navigation.reset();
    if target_slot(name) { state.menu_navigation.focus = Some(SEARCH.into()); }
    state.canvas_picker_page = 0;
    state.canvas_picker = Some(name.into());
    state.open_menu = OpenMenu::CanvasPicker;
}

fn choices<'a>(rig: &'a ResolvedSpriteRig2D, chain: &'a TwoBoneIkChain2D, picker: &str) -> Vec<&'a me_asset::sprite_rig::Joint2DDef> {
    let joints = &rig.asset().skeleton.joints;
    match picker {
        ROOT => joints.iter().filter(|joint| children(rig, joint.id).next().is_some()).collect(),
        MID => joints.iter().filter(|joint| joint.parent_id.is_some() && (chain.root_joint_id == 0 || joint.parent_id == Some(chain.root_joint_id))).collect(),
        TIP if matches!(chain.effector, IkEffector2D::Joint { .. }) => children(rig, chain.mid_joint_id).collect(),
        JOINT if matches!(chain.effector, IkEffector2D::LocalOffset { .. }) => children(rig, chain.mid_joint_id).collect(),
        _ => Vec::new(),
    }
}

fn choice(picker: &str, value: impl std::fmt::Display, label: impl Into<String>) -> MenuEntry {
    item(format!("{CHOICE}{picker}_{value}"), None, label, "")
}

fn target_entries(state: &EditorState, world: &World, host: Entity, picker: &str) -> Vec<MenuEntry> {
    let query = world.get_resource::<UiState>().map_or("", |ui| ui.search.as_str());
    let filter = query.to_lowercase();
    let mut targets = Vec::new();
    if let Some(mut query) = world.try_query::<Entity>() {
        targets.extend(query.iter(world).filter_map(|target| {
            if !target_ok(world, host, target) { return None; }
            let label = format!("{} (#{})", name(world, target), me_scene::scene_record_id(world, target).unwrap_or(target.to_bits()));
            label.to_lowercase().contains(&filter).then_some((target, label))
        }));
    }
    targets.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    let search = if query.is_empty() { "Search entities…".into() } else { fit(query, 240.0) };
    let mut entries = vec![choice(picker, "none", "None (Unassigned)"), item(SEARCH, Some(ic::SEARCH), search, "")];
    entries.extend(page(state, &targets, |(entity, label)| choice(picker, entity.to_bits(), fit(label, 260.0))));
    entries
}

fn page<T>(state: &EditorState, items: &[T], make: impl FnMut(&T) -> MenuEntry) -> Vec<MenuEntry> {
    const SIZE: usize = 9;
    let current = state.canvas_picker_page.min(items.len().saturating_sub(1) / SIZE);
    let mut entries: Vec<_> = items.iter().skip(current * SIZE).take(SIZE).map(make).collect();
    if current > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if (current + 1) * SIZE < items.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    entries
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    let can_edit = state.inspected_entity().is_some_and(|host| editable(state, host));
    if picker == MENU {
        return Some(vec![item_ex("Reset_SpriteIk2D", None, "Reset", "", can_edit, false),
            item_ex("Remove_SpriteIk2D", None, "Remove Component", "", can_edit, false)]);
    }
    if picker != FROM_TIP && !matches!(control_id(picker), Some((TARGET | ROOT | MID | TIP | JOINT | MIRROR, _))) { return None; }
    let entries = (|| {
        let host = state.inspected_entity().filter(|_| can_edit)?;
        let (owner, original) = app.world.get_resource::<UiState>()?.picker_owner.as_ref()?;
        let rig = rig(&app.world, host)?;
        if *owner != host || !std::ptr::eq(original.as_ptr(), rig) { return None; }
        let ik = app.world.get::<SpriteIk2D>(host)?;
        if picker == FROM_TIP {
            let tips = from_tip::candidates(app, state, host, rig, ik);
            if tips.is_empty() {
                let hint = if host_plane(&app.world, host).is_none() { "Requires a Sprite Renderer" } else { "No free, nonzero two-bone chain" };
                return Some(vec![item_ex("IkNoFreeTip", None, hint, "", false, false)]);
            }
            return Some(page(state, &tips, |tip| choice(picker, tip.id, fit(&tip.label(), 255.0))));
        }
        let (prefix, cid) = control_id(picker)?;
        let chain = ik.solvers.iter().find(|chain| chain.id == cid)?;
        Some(match prefix {
            TARGET => target_entries(state, &app.world, host, picker),
            MIRROR => vec![choice(picker, 0, "Preserve Anatomy"), choice(picker, 1, "World Chirality")],
            _ => page(state, &choices(rig, chain, prefix), |joint| choice(picker, joint.id, fit(&format!("#{} {}", joint.id, joint.name), 240.0))),
        })
    })();
    Some(entries.unwrap_or_default())
}

fn choose(name: &str, state: &mut EditorState, app: &mut App, host: Entity) {
    let Some((picker, value)) = name.strip_prefix(CHOICE).and_then(|id| id.rsplit_once('_')) else { return };
    if state.open_menu != OpenMenu::CanvasPicker || state.canvas_picker.as_deref() != Some(picker)
        || !picker_entries(state, app, picker).is_some_and(|rows| rows.iter().any(|row|
            matches!(row, MenuEntry::Item { id, enabled: true, .. } if id == name))) { return; }
    state.close_menus();
    if picker == FROM_TIP {
        if let Ok(tip) = value.parse() { from_tip::create(state, app, host, tip); }
        return;
    }
    let Some((prefix, cid)) = control_id(picker) else { return };
    if prefix == TARGET {
        if value == "none" { bind(state, app, host, cid, None); }
        else if let Some(target) = value.parse().ok().and_then(Entity::try_from_bits) { bind(state, app, host, cid, Some(target)); }
        return;
    }
    let Some(mut ik) = app.world.get::<SpriteIk2D>(host).cloned() else { return };
    let Some(chain) = ik.chain_mut(cid) else { return };
    let Ok(value) = value.parse::<u32>() else { return };
    if prefix == MIRROR {
        chain.mirror_mode = if value == 0 { IkMirrorMode::PreserveAnatomy } else { IkMirrorMode::WorldChirality };
    } else {
        let Some(rig) = rig(&app.world, host) else { return };
        if !choices(rig, chain, prefix).iter().any(|joint| joint.id == value) { return; }
        match prefix {
            ROOT => set_root(rig, chain, value),
            MID => set_mid(rig, chain, value),
            TIP | JOINT => chain.effector = IkEffector2D::Joint { tip_joint_id: value },
            _ => return,
        }
    }
    save(state, app, host, &ik, "Set IK Chain Binding");
}

fn target_slot(name: &str) -> bool { matches!(control_id(name), Some((TARGET, _))) }

pub(crate) fn target_picker_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().is_some_and(target_slot)
}

pub(crate) fn keep_picker_open(state: &EditorState, id: &str) -> bool {
    let Some(picker) = state.canvas_picker.as_deref().filter(|_| state.open_menu == OpenMenu::CanvasPicker) else { return false };
    let kind = control_id(picker).map_or(picker, |(prefix, _)| prefix);
    id.starts_with(CHOICE) || (kind == TARGET && id == SEARCH) || (matches!(kind, TARGET | ROOT | MID | TIP | JOINT | FROM_TIP) && matches!(id, "CanvasPickerNext" | "CanvasPickerPrevious"))
}

pub(crate) fn drop_target(state: &mut EditorState, app: &mut App, slot: &str, dragged: Entity) -> bool {
    let Some((TARGET, cid)) = control_id(slot) else { return false };
    if let Some(host) = state.inspected_entity() && rig(&app.world, host).is_some() { bind(state, app, host, cid, Some(dragged)); }
    if let Some(mut ui) = app.world.get_resource_mut::<UiState>() { ui.drop_feedback = None; }
    true
}

pub(crate) fn hover_target(state: &EditorState, app: &mut App, slot: Option<&str>, dragged: Entity) -> bool {
    let feedback = slot.and_then(control_id).filter(|(prefix, _)| *prefix == TARGET)
        .zip(state.inspected_entity()).map(|((_, cid), host)| (host, cid, editable(state, host) && rig(&app.world, host).is_some() && target_ok(&app.world, host, dragged)));
    app.world.get_resource_or_init::<UiState>().drop_feedback = feedback;
    feedback.is_some()
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let keyed = control_id(id);
    let known = matches!(id, "AddComp_SpriteIk2D" | "Btn_Skin2dAddIk2D" | "Fold_SpriteIk2D" | "Chk_Ik2dEnabled" | "Chk_Ik2dShowGizmos" | MENU |
        "Reset_SpriteIk2D" | "Remove_SpriteIk2D" | "Btn_IkAddChain" | FROM_TIP | "Btn_IkAddSpriteSkin2D" | "Btn_IkEnableSkin2D" | "Btn_IkFocusSkin2dRig" |
        "Btn_IkInspectUpstreamRig" | "Btn_IkFixDegenerateTransform" | "Btn_IkPingDegenerateSource" | "Btn_IkBindingMode" |
        "Btn_IkAddRenderer" | "Btn_IkEnableRenderer" | "Btn_IkUseSimpleMode" | "Btn_IkSelectInactive" | SEARCH)
        || id.starts_with(CHOICE) || input::field(id).is_some()
        || keyed.is_some_and(|(prefix, _)| matches!(prefix, TARGET | ROOT | MID | TIP | MIRROR | "Fold_IkChain" | "Chk_IkChainEnabled" |
            "Btn_IkChainUp" | "Btn_IkChainDown" | "Btn_IkChainDelete" | JOINT | "Btn_IkEffModeOffset" | "Btn_IkResetOffsetUnitX" |
            "Btn_IkPingTarget" | "Btn_IkClearTarget" | "Btn_IkCreateTarget" | goals::ALIGN | "Seg_IkBendCcw" | "Seg_IkBendCw" | "Btn_IkFlipBend" |
            "Chk_IkConstrainRot" | "Btn_IkInspectZeroBoneRig") || diagnostics::repair_id(prefix));
    if !known { return false; }
    let Some(host) = state.inspected_entity() else { return true };
    if let Some(("Btn_IkPingTarget", cid)) = keyed {
        if let Some(chain) = app.world.get::<SpriteIk2D>(host).and_then(|ik| ik.solvers.iter().find(|chain| chain.id == cid))
            && let RuntimeIkTargetBinding::Entity { entity, .. } = chain.target && app.world.get_entity(entity).is_ok() { select(state, app, entity); }
        return true;
    }
    match id {
        "Fold_SpriteIk2D" => toggle_fold(state, "Fold_SpriteIk2D"),
        "Chk_Ik2dShowGizmos" => {
            state.ik2d_show_gizmos = !state.ik2d_show_gizmos;
            if !state.ik2d_show_gizmos { crate::scene_ik2d_overlay::finish(state, app, false); }
        }
        "Btn_IkInspectUpstreamRig" if matches!(upstream(&app.world, host), Upstream::Suspended) => {
            crate::inspector_skin2d::command("Btn_Skin2dInspectRig", state, app);
        }
        _ => if let Some(("Fold_IkChain", cid)) = keyed {
            let mut ui = app.world.get_resource_or_init::<UiState>();
            if ui.folded.remove(&(host, cid)) { state.ik2d_expanded_chain = Some((host, cid)); }
            else { ui.folded.insert((host, cid)); if state.ik2d_expanded_chain == Some((host, cid)) { state.ik2d_expanded_chain = None; } }
        } else if editable(state, host) || !state.is_playing && inspection_action(id) {
            edit(id, keyed, state, app, host);
        } else {
            input::cancel(state, app);
        },
    }
    true
}

pub(super) fn inspection_action(id: &str) -> bool {
    matches!(id, "Btn_IkInspectUpstreamRig" | "Btn_IkPingDegenerateSource" | "Btn_IkSelectInactive")
        || matches!(control_id(id), Some(("Btn_IkInspectZeroBoneRig", _)))
}

fn edit(id: &str, keyed: Option<(&str, u32)>, state: &mut EditorState, app: &mut App, host: Entity) {
    match id {
        "AddComp_SpriteIk2D" | "Btn_Skin2dAddIk2D" => {
            if app.world.get::<SpriteIk2D>(host).is_none() && (id == "AddComp_SpriteIk2D" || rig(&app.world, host).is_some())
                && set(state, app, host, Some(Default::default()), "Add Sprite IK 2D") { state.canvas_fields_folded.remove("Fold_SpriteIk2D"); }
        }
        "Btn_IkAddSpriteSkin2D" => { crate::inspector_skin2d::command("AddComp_SpriteSkin2D", state, app); }
        "Btn_IkEnableSkin2D" if matches!(upstream(&app.world, host), Upstream::Disabled) => { crate::inspector_skin2d::command("Chk_Skin2dEnabled", state, app); }
        "Btn_IkBindingMode" if matches!(upstream(&app.world, host), Upstream::Shared) => crate::inspector_skin2d::focus_binding(state, app, true),
        "Btn_IkFocusSkin2dRig" if matches!(upstream(&app.world, host), Upstream::Unassigned) => crate::inspector_skin2d::focus_binding(state, app, false),
        "Btn_IkAddRenderer" | "Btn_IkEnableRenderer" | "Btn_IkUseSimpleMode" | "Btn_IkSelectInactive" => {
            if app.world.get::<SpriteIk2D>(host).is_none() || rig(&app.world, host).is_none() { return; }
            match (id, diagnostics::pause(app, host)) {
                ("Btn_IkAddRenderer", Some(diagnostics::Pause::Missing)) => { crate::inspector_skin2d::command("Btn_Skin2dAddSpriteRenderer", state, app); }
                ("Btn_IkEnableRenderer", Some(diagnostics::Pause::Disabled)) => {
                    let mut sprite = app.world.get::<me_render::SpriteRenderer>(host).unwrap().clone();
                    sprite.enabled = true;
                    crate::canvas_ops::edit_components(state, app, host, "Enable Sprite Renderer", [me_scene::transaction::CanvasComponentEdit::Sprite(Some(sprite))]);
                }
                ("Btn_IkUseSimpleMode", Some(diagnostics::Pause::DrawMode)) => { crate::inspector_skin2d::command("Btn_Skin2dSetSimpleMode", state, app); }
                ("Btn_IkSelectInactive", Some(diagnostics::Pause::Inactive(entity))) => select(state, app, entity),
                _ => {}
            }
        }
        MENU => crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CanvasPicker, MENU),
        SEARCH => {}
        FROM_TIP => if app.world.get::<SpriteIk2D>(host).is_some_and(can_add) { open(state, app, host, id); },
        _ if id.starts_with(CHOICE) => choose(id, state, app, host),
        _ if input::begin_field(state, app, host, id) => {}
        _ => {
            let Some(mut ik) = app.world.get::<SpriteIk2D>(host).cloned() else { return };
            match id {
                "Reset_SpriteIk2D" => {
                    let next_solver_id = ik.next_solver_id;
                    save(state, app, host, &SpriteIk2D { next_solver_id, ..Default::default() }, "Reset Sprite IK 2D");
                }
                "Remove_SpriteIk2D" => { set(state, app, host, None, "Remove Sprite IK 2D"); }
                "Chk_Ik2dEnabled" => { ik.enabled = !ik.enabled; save(state, app, host, &ik, "Toggle Sprite IK 2D"); }
                "Btn_IkAddChain" => if rig(&app.world, host).is_some() && ik.add_chain().is_some() { save(state, app, host, &ik, "Add IK Chain"); },
                "Btn_IkFixDegenerateTransform" => fix_pose(state, app, host),
                "Btn_IkPingDegenerateSource" => select(state, app, degenerate_source(&app.world, host)),
                _ => if let Some((action, cid)) = keyed { edit_chain(state, app, host, &mut ik, action, cid, id); },
            }
        }
    }
}

fn select(state: &mut EditorState, app: &App, entity: Entity) {
    state.focus_panel = FocusPanel::Hierarchy;
    state.select_entity(Some(entity), app);
}

fn edit_chain(state: &mut EditorState, app: &mut App, host: Entity, ik: &mut SpriteIk2D, action: &str, cid: u32, id: &str) {
    let Some(index) = ik.solvers.iter().position(|chain| chain.id == cid) else { return };
    let chain = &mut ik.solvers[index];
    let resolved = rig(&app.world, host);
    let label = match action {
        ROOT | MID | TIP | TARGET | MIRROR => {
            if resolved.is_some() {
                if action == TARGET { app.world.get_resource_or_init::<UiState>().search.clear(); }
                open(state, app, host, id);
            }
            return;
        }
        "Btn_IkClearTarget" => { bind(state, app, host, cid, None); return; }
        goals::ALIGN => { goals::align(state, app, host, chain); return; }
        "Btn_IkCreateTarget" => {
            if let Some(request) = goals::target_request(app, state, host, chain) {
                state.commit_tx(app, TransactionBatch { label: "Create Sprite IK Target".into(), ops: vec![request] });
            }
            return;
        }
        "Btn_IkInspectZeroBoneRig" => { crate::inspector_skin2d::command("Btn_Skin2dInspectRig", state, app); return; }
        "Btn_IkChainDelete" => { ik.remove_chain(cid); "Delete IK Chain" }
        "Btn_IkChainUp" | "Btn_IkChainDown" => {
            if resolved.is_none() { return; }
            let destination = if action == "Btn_IkChainUp" { index.checked_sub(1) } else { Some(index + 1) };
            if !destination.is_some_and(|destination| ik.move_chain(cid, destination)) { return; }
            "Reorder IK Chain"
        }
        "Chk_IkChainEnabled" if resolved.is_some() => { chain.enabled = !chain.enabled; "Toggle IK Chain" }
        "Seg_IkBendCcw" | "Seg_IkBendCw" | "Btn_IkFlipBend" if resolved.is_some() => {
            chain.bend_direction = if action == "Seg_IkBendCw" || (action == "Btn_IkFlipBend" && chain.bend_direction == BendDirection2D::CounterClockwise) {
                BendDirection2D::Clockwise
            } else { BendDirection2D::CounterClockwise };
            "Set IK Bend Direction"
        }
        "Chk_IkConstrainRot" if resolved.is_some() && matches!(chain.effector, IkEffector2D::Joint { .. }) => {
            chain.constrain_effector_rotation = !chain.constrain_effector_rotation;
            "Toggle IK Tip Rotation"
        }
        JOINT | "Btn_IkEffModeOffset" => {
            let Some(rig) = resolved else { return };
            let preview = crate::timeline_2d_actions::pose(state, app);
            let pose = crate::scene_ik2d_overlay::animated_pose(&app.world, host, preview.as_ref());
            match (action, chain.effector) {
                (JOINT, IkEffector2D::LocalOffset { offset }) => {
                    if children(rig, chain.mid_joint_id).next().is_none() { return; }
                    let Some(tip_joint_id) = matching_tip(rig, &pose, chain.mid_joint_id, offset) else {
                        open(state, app, host, id);
                        return;
                    };
                    chain.effector = IkEffector2D::Joint { tip_joint_id };
                    "Use IK Tip Joint"
                }
                ("Btn_IkEffModeOffset", IkEffector2D::Joint { tip_joint_id }) => {
                    let offset = tip_offset(rig, &pose, chain.mid_joint_id, tip_joint_id);
                    set_offset(chain, offset);
                    "Use IK Local Offset"
                }
                _ => return,
            }
        }
        action if diagnostics::repair_id(action) => {
            let Some(rig) = resolved else { return };
            if !diagnostics::repair(action, &app.world, host, rig, ik, index) { return; }
            "Repair IK Chain"
        }
        _ => return,
    };
    save(state, app, host, ik, label);
}

pub(crate) fn add_menu_item(app: &App, state: &EditorState, enabled: bool) -> MenuEntry {
    let target = state.component_menu_target();
    let has_ik = target.is_some_and(|entity| app.world.get::<SpriteIk2D>(entity).is_some());
    let hint = if has_ik { "Already added" } else if state.is_playing { "Read-only while playing" } else { "" };
    item_ex("AddComp_SpriteIk2D", Some(ic::GIT_BRANCH), "Sprite IK 2D", hint, enabled && target.is_some() && !has_ik && !state.is_playing, false)
}
