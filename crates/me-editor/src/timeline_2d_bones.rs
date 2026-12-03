//! Stable joint tracks, editing commands and compact authoring controls.
use crate::{inspector_anim2d::{button, field, short, CYAN}, inspector_skin2d::pose_values, menu_engine::{MenuEntry, item, item_ex, submenu}, state::EditorState, theme_ext::pk, timeline_2d_actions::{self as tl, KeySelection}};
use me_anim::{AnimationClip2D, TrackKind2D, TrackProperty2D, TrackValue2D, shortest_angle_delta_deg, anim2d::Track2D};
use me_app::App;
use me_asset::{Joint2DDef, JointPose2D};
use me_ecs::{Entity, World};
use me_render::sprite_skin::{ResolvedSpriteRig2D, resolved_sprite_rig_2d};
use me_ui::{UiNodeId, UiStyle, UiTree};

pub(crate) fn target(state: &EditorState, world: &World, slot: u32) -> Option<Entity> {
    tl::slot_target(world, state.anim2d.owner?, slot)
}

pub(crate) fn rig<'a>(state: &EditorState, world: &'a World, slot: u32) -> Option<&'a ResolvedSpriteRig2D> {
    resolved_sprite_rig_2d(world, target(state, world, slot)?)
}

pub(crate) fn joint<'a>(state: &EditorState, world: &'a World, slot: u32, id: u32) -> Option<&'a Joint2DDef> {
    let rig = rig(state, world, slot)?;
    rig.asset().skeleton.joints.get(rig.joint_index(id)?)
}

fn track(state: &EditorState, slot: u32, id: u32) -> Option<usize> {
    tl::clip(state)?.tracks.iter().position(|t| t.slot == slot && t.kind.property() == TrackProperty2D::BonePose2D(id))
}

pub(crate) fn selected(state: &EditorState, world: &World) -> Option<(Entity, u32)> {
    if let Some(t) = state.anim2d.selection.and_then(|key| tl::clip(state)?.tracks.get(key.track))
        && let TrackProperty2D::BonePose2D(id) = t.kind.property()
    { return target(state, world, t.slot).map(|e| (e, id)); }
    state.skin2d.bone
}

pub(crate) fn slot_for(state: &EditorState, world: &World, target_entity: Entity, id: u32) -> Option<u32> {
    let owner = state.anim2d.owner?;
    let player = world.get::<me_scene::animation_2d::AnimationPlayer2D>(owner)?;
    if let Some(track) = state.anim2d.selection.and_then(|s| tl::clip(state)?.tracks.get(s.track)) && track.kind.property() == TrackProperty2D::BonePose2D(id)
        && target(state, world, track.slot) == Some(target_entity) { return Some(track.slot); }
    if owner == target_entity { return Some(0); }
    player.bindings().iter().filter(|(_, v)| v.target(world) == Some(target_entity)).map(|(slot, _)| *slot).min()
}

pub(crate) fn select_joint(state: &mut EditorState, world: &World, entity: Entity, id: u32) {
    state.skin2d.select_bone(Some((entity, id)));
    state.anim2d.selection = slot_for(state, world, entity, id).and_then(|slot| track(state, slot, id)).map(|track| KeySelection { track, tick: None });
    if state.anim2d.selection.is_none() && slot_for(state, world, entity, id).is_some() {
        state.log("INFO", format!("Joint #{id} selected · K adds a Bone Pose 2D key"));
    }
}

fn seed(clip: &mut AnimationClip2D, slot: u32, id: u32, bind: JointPose2D) -> usize {
    let property = TrackProperty2D::BonePose2D(id);
    if let Some(index) = clip.tracks.iter().position(|t| t.slot == slot && t.kind.property() == property) { return index; }
    let index = clip.tracks.len();
    let mut kind = property.empty_kind();
    kind.upsert_key(0, TrackValue2D::BonePose2D(bind));
    clip.tracks.push(Track2D { slot, kind });
    index
}

pub(crate) fn record(state: &mut EditorState, world: &World, slot: u32, joint_id: u32, tick: u32, pose: JointPose2D) -> bool {
    if state.is_playing || state.anim2d.read_only || !pose.is_finite() { return false; }
    let Some(bind) = joint(state, world, slot, joint_id).map(|j| j.bind_pose) else { return false };
    let mut selection = None;
    state.anim2d.edit(|clip| {
        let index = seed(clip, slot, joint_id, bind);
        let at = tick.min(clip.duration_ticks);
        clip.tracks[index].kind.upsert_key(at, TrackValue2D::BonePose2D(pose));
        selection = Some(KeySelection { track: index, tick: Some(at) });
    });
    if let Some(key) = selection { state.anim2d.selection = Some(key); state.anim2d.seek(key.tick.unwrap()); }
    selection.is_some()
}

pub(crate) fn key_selected_joint(state: &mut EditorState, world: &World) -> bool {
    let Some((entity, id)) = selected(state, world) else { return false };
    let Some(slot) = slot_for(state, world, entity, id) else { return false };
    let tick = state.anim2d.cursor;
    let sampled = track(state, slot, id).and_then(|t| tl::clip(state)?.tracks[t].kind.sample_at_tick(f64::from(tick)));
    let pose = match sampled {
        Some(TrackValue2D::BonePose2D(value)) => value,
        _ => match joint(state, world, slot, id) { Some(j) => j.bind_pose, None => return false },
    };
    record(state, world, slot, id, tick, pose)
}

pub(crate) fn add_menu(state: &EditorState, world: &World, slot: u32) -> Option<MenuEntry> {
    let skeleton = &rig(state, world, slot)?.asset().skeleton;
    let mut rows = vec![item_ex(format!("Tl2dAddBone_All_{slot}"), None, "Add All Rig Joints", "",
        skeleton.joints.iter().any(|j| track(state, slot, j.id).is_none()), false), MenuEntry::Separator];
    rows.extend(skeleton.joints.iter().take(16).map(|j| {
        let exists = track(state, slot, j.id).is_some();
        item_ex(format!("Tl2dAddBone_{slot}_{}", j.id), None, format!("#{} {}", j.id, j.name), if exists { "✓ Added" } else { "" }, !exists, false)
    }));
    if skeleton.joints.len() > 16 { rows.push(item(format!("Tl2dBoneMore_{slot}"), None, "More joints…", "")); }
    Some(submenu(format!("Tl2dBoneMenu_{slot}"), None, "Bone Pose 2D", rows))
}

pub(crate) fn rebind_menu(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<MenuEntry>> {
    let (slot, old) = if let Some(raw) = anchor.strip_prefix("Tl2dBoneMore_") { (raw.parse().ok()?, None) }
        else { let [slot, old] = pair(anchor, "Btn_Tl2dRebindJoint_")?; (slot, Some(old)) };
    let mut values = rig(state, &app.world, slot)?.asset().skeleton.joints.iter().map(|joint| {
        let exists = track(state, slot, joint.id).is_some();
        let action = old.map_or_else(|| format!("Tl2dAddBone_{slot}_{}", joint.id), |old| format!("Tl2dRebindJoint_{slot}_{old}_{}", joint.id));
        item_ex(action, None, format!("#{} {}", joint.id, joint.name), if exists { "✓ Added" } else { "" }, !exists, false)
    }).collect::<Vec<_>>();
    let page = state.canvas_picker_page.min(values.len().saturating_sub(1) / 12);
    let more = values.len() > (page + 1) * 12;
    values = values.into_iter().skip(page * 12).take(12).collect();
    if page > 0 { values.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if more { values.push(item("CanvasPickerNext", None, "Next", "")); }
    Some(values)
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &App) -> bool {
    let world = &app.world;
    if let Some([slot, id]) = pair(name, "Tl2dTrack_Bone_") {
        if let Some(entity) = target(state, world, slot) { state.skin2d.select_bone(Some((entity, id))); }
        state.anim2d.selection = track(state, slot, id).map(|track| KeySelection { track, tick: None });
    } else if let Some([slot, id]) = pair(name, "Btn_Tl2dBoneExpand_") {
        if let Some(guid) = state.anim2d.active.as_ref().map(|r| r.guid) {
            let key = (guid, slot, id);
            if !state.skin2d.expanded.remove(&key) { state.skin2d.expanded.insert(key); }
        }
    } else if state.is_playing || state.anim2d.read_only { return false; }
    else if let Some(token) = name.strip_prefix("Tl2dAddBone_") {
        let Some((a, b)) = token.split_once('_') else { return true };
        let (slot, only) = if a == "All" { (b.parse().ok(), None) } else { (a.parse().ok(), b.parse::<u32>().ok()) };
        if let Some(slot) = slot && (a == "All" || only.is_some()) && let Some(rig) = rig(state, world, slot) {
            let joints = &rig.asset().skeleton.joints;
            let mut first = None;
            state.anim2d.edit(|clip| {
                for j in joints.iter().filter(|j| only.is_none_or(|id| id == j.id)) {
                    let index = seed(clip, slot, j.id, j.bind_pose);
                    first.get_or_insert(index);
                }
            });
            if let Some(track) = first { state.anim2d.selection = Some(KeySelection { track, tick: None }); }
        }
    } else if let Some([slot, old, new]) = parts(name, "Tl2dRebindJoint_") {
        if joint(state, world, slot, old).is_none() && joint(state, world, slot, new).is_some()
            && track(state, slot, new).is_none() && let Some(index) = track(state, slot, old) {
            state.anim2d.edit(|clip| {
                if let TrackKind2D::BonePose2D { joint_id, .. } = &mut clip.tracks[index].kind { *joint_id = new; }
            });
            state.anim2d.selection = Some(KeySelection { track: index, tick: None });
            let bone = target(state, world, slot).map(|entity| (entity, new));
            state.skin2d.select_bone(bone);
        }
    } else if let Some([slot, id]) = pair(name, "Btn_Tl2dRemoveBone_") {
        if let Some(index) = track(state, slot, id) {
            state.anim2d.edit(|clip| { clip.tracks.remove(index); });
            state.anim2d.selection = None;
        }
    } else if name == "Btn_Tl2dBoneResetBind" {
        if let Some((index, tick)) = state.anim2d.selected_key() && let Some(t) = tl::clip(state).and_then(|c| c.tracks.get(index))
            && let TrackProperty2D::BonePose2D(id) = t.kind.property() && let Some(pose) = joint(state, world, t.slot, id).map(|j| j.bind_pose) {
            state.anim2d.write_key(index, tick, TrackValue2D::BonePose2D(pose));
        }
    } else if let Some([slot, id]) = pair(name, "Btn_Tl2dBoneInterp_") {
        use me_anim::CurveInterpMode::*;
        if let Some(index) = track(state, slot, id) {
            state.anim2d.edit(|clip| if let TrackKind2D::BonePose2D { interpolation, .. } = &mut clip.tracks[index].kind {
                *interpolation = match *interpolation { Linear => Smooth, Smooth => Stepped, Stepped => Linear };
            });
        }
    } else { return false; }
    true
}

pub(crate) fn pair(s: &str, prefix: &str) -> Option<[u32; 2]> { parts(s, prefix) }

pub(crate) fn parts<const N: usize>(s: &str, prefix: &str) -> Option<[u32; N]> {
    let mut tokens = s.strip_prefix(prefix)?.split('_');
    let mut ids = [0; N];
    for id in &mut ids { *id = tokens.next()?.parse().ok()?; }
    tokens.next().is_none().then_some(ids)
}

pub(crate) fn hover_status(state: &EditorState, world: &World) -> Option<String> {
    let [slot, id] = pair(&state.hovered, "Tl2dTrack_Bone_")?;
    let rig = rig(state, world, slot)?;
    let mut names = Vec::new();
    let mut current = Some(id);
    while let Some(id) = current {
        let Some(joint) = rig.joint_index(id).and_then(|i| rig.asset().skeleton.joints.get(i)) else { return Some(format!("Slot {slot} · Bone #{id} · Missing in Rig")); };
        names.push(joint.name.as_str());
        current = joint.parent_id;
    }
    names.reverse();
    Some(format!("Slot {slot} · {} · #{id}", names.join(" / ")))
}

pub(crate) fn expanded(state: &EditorState, slot: u32, id: u32) -> bool {
    state.anim2d.active.as_ref().is_some_and(|r| state.skin2d.expanded.contains(&(r.guid, slot, id)))
}

pub(crate) fn header(tree: &mut UiTree, state: &EditorState, world: &World, head: UiNodeId, track: &Track2D, id: u32, width: f32, selected: bool, unknown: bool) {
    let slot = track.slot;
    let name = joint(state, world, slot, id).map_or_else(|| format!("Bone #{id}"), |j| format!("#{id} {}", j.name));
    let fold = button(tree, state, head, &format!("Btn_Tl2dBoneExpand_{slot}_{id}"), if expanded(state, slot, id) { "▾" } else { "▸" }, pk::MUTED);
    tree.set_style(fold, UiStyle { width: Some(22.0), pad: Some([4.0, 0.0, 2.0, 0.0]), ..tree.get(fold).unwrap().style });
    let mode = format!("{:?}", track.kind.interpolation());
    let mode = if width < 260.0 { &mode[..3] } else { mode.as_str() };
    let color = if unknown { pk::WARN } else if selected { CYAN } else { pk::TEXT };
    let editable = !unknown && !state.anim2d.read_only && !state.is_playing;
    let interpolation = if width < 260.0 { 36.0 } else { 64.0 };
    let available = width - 33.0 - if editable { interpolation + 3.0 } else { 0.0 };
    let node = button(tree, state, head, &format!("Tl2dTrack_Bone_{slot}_{id}"), &short(&name, (available / 6.1).max(5.0) as usize), color);
    tree.set_style(node, UiStyle { width: Some(available), ..tree.get(node).unwrap().style });
    if editable {
        let node = button(tree, state, head, &format!("Btn_Tl2dBoneInterp_{slot}_{id}"), mode, pk::MUTED);
        tree.set_style(node, UiStyle { width: Some(interpolation), pad: Some([4.0, 0.0, 2.0, 0.0]), ..tree.get(node).unwrap().style });
    }
}

pub(crate) fn value_field(field: &str) -> Option<usize> {
    field.strip_prefix("Input_Tl2dBone_")?.parse::<usize>().ok().filter(|&i| i < 5)
}

pub(crate) fn footer(tree: &mut UiTree, state: &EditorState, top: UiNodeId, bottom: UiNodeId, tick: u32, pose: JointPose2D, narrow: bool) {
    use crate::timeline_2d_panel::text;
    let values = pose_values(pose);
    text(tree, top, "Tl2dBoneFooter::tick", "Tick", CYAN, None);
    field(tree, state, top, "Input_Tl2dBoneTick", 43.0, &tick.to_string());
    for (i, caption) in ["Pos X", "Pos Y", "Rot", "Scale X", "Scale Y"].into_iter().enumerate() {
        let row = if !narrow || i == 2 { top } else { bottom };
        text(tree, row, &format!("Tl2dBoneFooter::label_{i}"), caption, pk::MUTED, None);
        field(tree, state, row, &format!("Input_Tl2dBone_{i}"), if narrow { 42.0 } else { 49.0 }, &format!("{:.2}", values[i]));
        if narrow && i == 2 { button(tree, state, top, "Btn_Tl2dBoneResetBind", "↺ Bind", pk::INFO); }
    }
    if !narrow { button(tree, state, top, "Btn_Tl2dBoneResetBind", "↺ Reset to Bind Pose", pk::INFO); }
}

pub(crate) fn set_value(pose: &mut JointPose2D, index: usize, v: f32) {
    match index { 0 | 1 => pose.translation[index] = v, 2 => pose.rotation_deg = v, 3 | 4 => pose.scale[index - 3] = v, _ => {} }
}

pub(crate) fn channel(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, clip: &AnimationClip2D, track: &Track2D, id: u32, group: usize, [y, w, headers, lane]: [f32; 4]) {
    use crate::timeline_2d_panel::{bar, block, text};
    let row = bar(tree, parent, &format!("Tl2dBoneChannel_{}_{}_{group}", track.slot, id), y, w);
    let rotation = if headers >= 260.0 { "Rotation Z · Shortest Arc" } else { "Rotation Z" };
    let name = ["Translation", rotation, "Scale"][group];
    let value = track.kind.sample_at_tick(f64::from(state.anim2d.runtime_tick.unwrap_or(state.anim2d.cursor)));
    let values = match value {
        Some(TrackValue2D::BonePose2D(p)) => match group {
            0 => format!("{:.2} / {:.2}", p.translation[0], p.translation[1]),
            1 => format!("{:.1}°", p.rotation_deg),
            _ => format!("{:.2} / {:.2}", p.scale[0], p.scale[1]),
        },
        _ => "—".into(),
    };
    text(tree, row, "Tl2dBoneChannel::value", &format!("{name}  {values}"), pk::MUTED, Some(headers - 8.0));
    if state.anim2d.curves {
        let graph = block(tree, row, "Tl2dBoneChannel::curve", [headers, 0.0, lane, 24.0], pk::CLEAR);
        curves(tree, graph, clip, track, lane, Some(group));
    }
}

pub(crate) fn curves(tree: &mut UiTree, parent: UiNodeId, clip: &AnimationClip2D, track: &Track2D, width: f32, group: Option<usize>) {
    use crate::timeline_2d_panel::block;
    let n = (width / 4.0).ceil().clamp(2.0, 180.0) as usize;
    let mut previous = None;
    let mut angle = 0.0;
    let points: Vec<_> = (0..=n).map_while(|i| {
        let t = f64::from(clip.duration_ticks) * i as f64 / n as f64;
        let TrackValue2D::BonePose2D(p) = track.kind.sample_at_tick(t)? else { return None };
        let mut v = pose_values(p);
        angle = previous.map_or(v[2], |old| angle + shortest_angle_delta_deg(old, v[2]));
        previous = Some(v[2]);
        v[2] = angle;
        Some(v)
    }).collect();
    let range = match group { Some(0) => 0..2, Some(1) => 2..3, Some(2) => 3..5, _ => 0..5 };
    for (i, color) in range.map(|i| (i, [pk::AXIS_X, pk::AXIS_Y, pk::INFO, pk::AXIS_X, pk::AXIS_Y][i])) {
        let (lo, hi) = points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(f64::from(p[i])), hi.max(f64::from(p[i]))));
        let y = |v: f32| if hi - lo > 1e-6 { 20.0 - (18.0 * (f64::from(v) - lo) / (hi - lo)) as f32 } else { 12.0 };
        for (step, pair) in points.windows(2).enumerate() {
            let dx = width / n as f32;
            let x = step as f32 * dx;
            let (a, b) = (y(pair[0][i]), y(pair[1][i]));
            block(tree, parent, &format!("Tl2dBoneCurve::line_{i}_{step}"), [x, a, dx, 1.0], color);
            if (b - a).abs() > 0.5 { block(tree, parent, &format!("Tl2dBoneCurve::join_{i}_{step}"), [x + dx, a.min(b), 1.0, (b - a).abs()], color); }
        }
    }
}
