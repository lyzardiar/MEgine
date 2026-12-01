//! Animation Player 2D Inspector and shared Animator graph asset authoring.
use crate::{insp_widgets::{checkbox_box, component_header, section_body}, kit, state::{EditorState, FocusPanel}, theme_ext::{pk, hex}, timeline_2d_actions as tl, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, anim2d::{ClipRef, ControllerRef}};
use me_app::App;
use me_asset::ImporterKind;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_scene::animation_2d::{AnimationDriver2D, AnimationPlayer2D};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::{collections::HashMap, path::Path};

pub(crate) const CYAN: [f32; 4] = hex(0x5CE1E6);
pub(crate) const MAGENTA: [f32; 4] = hex(0xFF7A9C);

#[derive(Default)]
pub(crate) struct ControllerDocuments {
    pub active: Option<ControllerRef>,
    docs: HashMap<AssetGuid, tl::History<AnimatorController>>,
    pub drag_before: Option<AnimatorController>,
    asset_revision: Option<u64>,
    missing: bool,
    pub(crate) preview: crate::animator_blend_preview::PreviewState,
    owner: Option<Entity>,
    revision: u64,
}

fn serialize(ctrl: &AnimatorController) -> Result<String, String> {
    ron::ser::to_string_pretty(ctrl, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())
}

pub(crate) fn sync_controller(state: &mut EditorState, app: &App) {
    let owner = state.inspected_entity();
    let reference = owner.and_then(|e| app.world.get::<AnimationPlayer2D>(e))
        .and_then(|player| match &player.driver { AnimationDriver2D::Animator(reference) => Some(reference.clone()), _ => None });
    let switched = state.animator2d.active != reference;
    if switched || state.animator2d.owner != owner {
        cancel_controller_drag(state);
        crate::animator_blend_preview::exit(state);
        state.animator2d.owner = owner;
    }

    if !switched && state.animator2d.asset_revision == Some(state.asset_index_revision) { return; }
    state.animator2d.active = reference;
    state.animator2d.asset_revision = Some(state.asset_index_revision);
    state.animator2d.missing = false;
    if switched {
        state.tools.anim_selected = AnimatorSelection::None;
        state.tools.anim_pending_src = None;
    }
    let Some(reference) = state.animator2d.active.clone() else { return };
    let load = || -> Result<tl::History<AnimatorController>, String> {
        let path = tl::motion_path(state, reference.guid, &reference.path, ImporterKind::AnimatorController)?;
        let source = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let controller = ron::from_str(&source).map_err(|e| e.to_string())?;
        let saved = serialize(&controller)?;
        Ok(tl::History::new(controller, saved))
    };
    match load() {
        Ok(doc) => {
            if state.animator2d.docs.get(&reference.guid).is_none_or(|prior| prior.saved != doc.saved
                && serialize(&prior.value).is_ok_and(|current| current == prior.saved))
            {
                state.animator2d.docs.insert(reference.guid, doc);
                invalidate_preview(state);
            }
        }
        Err(error) => { state.animator2d.missing = true; state.log("WARN", format!("Animation 2D: {error}")); }
    }
}

pub(crate) fn controller<'a>(state: &'a EditorState, app: &'a App) -> Option<&'a AnimatorController> {
    if state.animator2d.missing { return None; }
    if let Some(reference) = &state.animator2d.active { return Some(&state.animator2d.docs.get(&reference.guid)?.value); }
    app.world.get::<AnimatorController>(state.inspected_entity()?)
}

pub(crate) fn live_controller(state: &EditorState, app: &App, authored: &AnimatorController) -> Option<AnimatorController> {
    let frame = crate::animator_blend_preview::frame(state, app)?;
    let mut live = authored.clone();
    live.current_state.clone_from(frame.state.as_ref()?);
    live.active_transition = frame.blend.as_ref().map(|b| (b.transition_index, b.weight as f32));
    if state.is_playing { crate::animator_blend_preview::live_parameters(state, &mut live); }
    live.state_time = 0.0;
    live.normalized_time = 0.0;
    if let Some((tick, clip)) = frame.tick.zip(live.states.iter().find(|node| node.name == live.current_state)
        .and_then(|node| node.motion_2d.as_ref()).and_then(|reference| crate::animator_blend_preview::clip_ref(state, app, reference)))
    {
        live.state_time = (tick / f64::from(clip.ticks_per_second)) as f32;
        live.normalized_time = (tick / f64::from(clip.duration_ticks)) as f32;
    }
    Some(live)
}

pub(crate) fn revision(state: &EditorState) -> u64 { state.animator2d.revision }

fn invalidate_preview(state: &mut EditorState) { state.animator2d.revision = state.animator2d.revision.wrapping_add(1); }

pub(crate) fn controller_mut(state: &mut EditorState) -> Option<&mut AnimatorController> {
    let doc = state.animator2d.docs.get_mut(&state.animator2d.active.as_ref()?.guid)?;
    Some(&mut doc.value)
}

pub(crate) fn edit_controller<R>(state: &mut EditorState, app: &mut App, edit: impl FnOnce(&mut EditorState, &mut AnimatorController) -> R) -> Option<R> {
    if let Some(reference) = &state.animator2d.active {
        if state.is_playing { return None; }
        let guid = reference.guid;
        let mut doc = state.animator2d.docs.remove(&guid)?;
        let before = doc.value.clone();
        let out = edit(state, &mut doc.value);
        if serialize(&before).ok() != serialize(&doc.value).ok() {
            if state.animator2d.drag_before.is_none() { doc.checkpoint(before); }
            invalidate_preview(state);
        }
        state.animator2d.docs.insert(guid, doc);
        return Some(out);
    }
    let mut ctrl = app.world.get_mut::<AnimatorController>(state.inspected_entity()?)?;
    Some(edit(state, &mut ctrl))
}

pub(crate) fn begin_controller_drag(state: &mut EditorState) {
    if state.animator2d.active.is_some() && !state.is_playing && state.animator2d.drag_before.is_none() { state.animator2d.drag_before = controller_mut(state).map(|ctrl| ctrl.clone()); }
}

pub(crate) fn finish_controller_drag(state: &mut EditorState) {
    let Some(before) = state.animator2d.drag_before.take() else { return };
    let Some(doc) = state.animator2d.active.as_ref().and_then(|r| state.animator2d.docs.get_mut(&r.guid)) else { return };
    if serialize(&before).ok() != serialize(&doc.value).ok() { doc.checkpoint(before); }
}

pub(crate) fn cancel_numeric_draft(state: &mut EditorState) -> bool {
    if !state.numeric_field.as_deref().is_some_and(|id| id.starts_with("Input_AnimTrans")) { return false; }
    state.focused_input = crate::state::FocusedInput::None;
    state.numeric_field = None;
    state.numeric_draft.clear();
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    true
}

pub(crate) fn cancel_controller_drag(state: &mut EditorState) -> bool {
    let draft = cancel_numeric_draft(state);
    let Some(before) = state.animator2d.drag_before.take() else { return draft };
    if let Some(ctrl) = controller_mut(state) { *ctrl = before; invalidate_preview(state); }
    true
}

pub(crate) fn set_motion(state: &mut EditorState, value: Option<ClipRef>) {
    if state.is_playing { return; }
    let AnimatorSelection::State(index) = state.tools.anim_selected else { return };
    let Some(doc) = state.animator2d.active.as_ref().and_then(|r| state.animator2d.docs.get_mut(&r.guid)) else { return };
    let before = doc.value.clone();
    if let Some(node) = doc.value.states.get_mut(index) && node.motion_2d != value {
        node.motion_2d = value;
        doc.checkpoint(before);
        invalidate_preview(state);
    }
}

pub(crate) fn remap_owner(state: &mut EditorState, ids: &HashMap<u64, Entity>) {
    state.animator2d.owner = state.animator2d.owner.and_then(|owner| ids.get(&owner.to_bits()).copied());
}

pub(crate) fn controller_dirty(state: &EditorState) -> bool {
    state.animator2d.active.as_ref().and_then(|r| state.animator2d.docs.get(&r.guid))
        .is_some_and(|doc| serialize(state.animator2d.drag_before.as_ref().unwrap_or(&doc.value)).is_ok_and(|text| text != doc.saved))
}

pub(crate) fn save_controller(state: &mut EditorState) -> bool {
    let Some(reference) = state.animator2d.active.clone() else { return false };
    if state.is_playing { return true; }
    let mut save = || -> Result<(), String> {
        let path = tl::motion_path(state, reference.guid, &reference.path, ImporterKind::AnimatorController)?;
        let doc = state.animator2d.docs.get_mut(&reference.guid).ok_or("Missing Animator Controller")?;
        let disk: AnimatorController = ron::from_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if serialize(&disk)? != doc.saved { return Err("Animator Controller changed on disk while open".into()); }
        let text = serialize(&doc.value)?;
        crate::scene_document::atomic_write(&path, text.as_bytes()).map_err(|e| e.to_string())?;
        doc.saved = text;
        Ok(())
    };
    if let Err(error) = (save)() { state.log("ERR", error); }
    true
}

pub(crate) fn key(code: winit::keyboard::KeyCode, ctrl: bool, state: &mut EditorState, app: &mut App) -> bool {
    use winit::keyboard::KeyCode::*;
    if state.focus_panel != FocusPanel::Animator || state.animator2d.active.is_none() { return false; }
    match (code, ctrl) {
        (KeyZ | KeyY, true) => {
            cancel_controller_drag(state);
            state.tools.anim_pending_src = None;
            if !state.is_playing && let Some(doc) = state.animator2d.active.as_ref().and_then(|r| state.animator2d.docs.get_mut(&r.guid)) {
                doc.step(code == KeyY);
                if matches!(state.tools.anim_selected, AnimatorSelection::Transition(i) if i >= doc.value.transitions.len()) { state.tools.anim_selected = AnimatorSelection::None; crate::animator_blend_preview::exit(state); }
                invalidate_preview(state);
            }
        }
        (KeyS, true) => { save_controller(state); }
        (Delete | Backspace, _) => {
            if cancel_controller_drag(state) || state.tools.anim_pending_src.take().is_some() { return true; }
            let cmd = if matches!(state.tools.anim_selected, AnimatorSelection::Transition(_)) { "AnimDelTransBtn" } else { "AnimDelStateBtn" };
            crate::tool_actions::handle_tool_command(cmd, state, app);
        }
        _ => return false,
    }
    true
}

pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, color: [f32; 4]) -> UiNodeId {
    let node = kit::text_btn(tree, state, id, None, text, false, 20.0, true, false, color);
    tree.add_child(parent, node);
    node
}

pub(crate) fn field(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, width: f32, value: &str) {
    let focused = state.numeric_field.as_deref() == Some(id) && state.focused_input == crate::state::FocusedInput::InspectorCanvas;
    let node = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: state.hovered == id, pressed: false },
        UiStyle { width: Some(width), height: Some(20.0), fill_color: pk::INPUT, border_width: 1.0, border_color: if focused { CYAN } else { pk::INPUT_BORDER }, corner_radius: 2.0, pad: Some([4.0, 1.0, 3.0, 1.0]), ..Default::default() });
    let text = if focused {
        tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: value.into(), focused: true, ime_preedit: state.ime_preedit.clone() },
            UiStyle { text_color: pk::HI, font_size: 11.0, flex_grow: 1.0, ..Default::default() })
    } else { kit::text(tree, format!("{id}::value"), value, 11.0, pk::HI, FontKind::Mono, None) };
    tree.add_child(node, text);
    tree.add_child(parent, node);
}

pub(crate) fn short(text: &str, count: usize) -> String {
    let chars: Vec<_> = text.chars().collect();
    if chars.len() <= count { return text.to_owned(); }
    let front = count / 2;
    let tail = count.saturating_sub(front + 1);
    chars[..front].iter().chain(std::iter::once(&'…')).chain(&chars[chars.len() - tail..]).collect()
}

fn line(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
    let node = kit::text(tree, id, text, 11.0, color, FontKind::Sans, None);
    tree.add_child(parent, node);
}

fn reference_name(path: &str) -> &str { path.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("Asset") }

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let Some(player) = app.world.get::<AnimationPlayer2D>(entity) else { return };
    let folded = state.canvas_fields_folded.contains("Fold_AnimPlayer2D");
    component_header(tree, state, parent, "Fold_AnimPlayer2D", Some((ic::HISTORY, pk::IC_ANIM)), "Animation Player 2D", folded, None);
    if folded { return; }
    let body = section_body(tree, "Anim2dInspector");
    tree.add_child(parent, body);
    for (id, label, checked) in [("Chk_Anim2dEnabled", "Enabled", player.enabled), ("Chk_Anim2dPlayOnAwake", "Play On Awake", player.play_on_awake)] {
        let row = kit::row(tree, format!("{id}_Row"), 22.0, 5.0, [0.0; 2]);
        tree.add_child(body, row);
        let label = kit::text(tree, format!("{id}::label"), label, 12.0, pk::TEXT, FontKind::Sans, Some(96.0));
        tree.add_child(row, label);
        let checkbox = checkbox_box(tree, id, checked);
        tree.add_child(row, checkbox);
    }
    let speed = kit::row(tree, "Anim2dSpeed", 22.0, 6.0, [0.0; 2]);
    tree.add_child(body, speed);
    line(tree, speed, "Anim2dSpeed::label", "Speed", pk::MUTED);
    field(tree, state, speed, "Input_Anim2dSpeed", 58.0, &player.speed.to_string());
    crate::insp_widgets::compact_inspector_section(tree, body, width);
    if let Some(index) = crate::animator_blend_preview::selected_transition(state)
        && let Some(ctrl) = controller(state, app)
        && let Some(tr) = ctrl.transitions.get(index)
        && !state.dock.is_tab_active("animator")
    {
        crate::inspector_anim2d_blend::build(tree, app, state, body, ctrl, tr, (width - 16.0).max(20.0), width < 252.0);
        crate::inspector_anim2d_blend::readout(tree, app, state, body, ctrl, (width - 16.0).max(20.0), width < 240.0);
    }
    let narrow = width < 260.0;
    let (mode, asset) = match &player.driver {
        AnimationDriver2D::Unassigned => ("Unassigned", None),
        AnimationDriver2D::Timeline(clip) => ("Timeline Clip", Some(("Slot_Anim2dClip", clip.path.as_str(), state.anim2d.documents.contains_key(&clip.guid) && !state.anim2d.motion_missing, "Btn_Anim2dOpenClip"))),
        AnimationDriver2D::Animator(ctrl) => ("Animator Controller", Some(("Slot_Anim2dController", ctrl.path.as_str(), state.animator2d.docs.contains_key(&ctrl.guid) && !state.animator2d.missing, "Btn_Anim2dOpenController"))),
    };
    let driver = kit::row(tree, "Anim2dDriver", 22.0, 4.0, [0.0; 2]);
    tree.add_child(body, driver);
    line(tree, driver, "Anim2dDriver::label", "Driver", pk::MUTED);
    button(tree, state, driver, "Seg_Anim2dDriver", &format!("{mode} ▾"), pk::HI);
    for (id, label) in [("Slot_Anim2dClip", "Clip…"), ("Slot_Anim2dController", "Controller…")] {
        if asset.is_none_or(|(assigned, _, _, _)| id != assigned) {
            let row = if narrow {
                let row = kit::row(tree, format!("{id}Row"), 22.0, 0.0, [0.0; 2]);
                tree.add_child(body, row);
                row
            } else { driver };
            button(tree, state, row, id, label, pk::MUTED);
        }
    }
    if let Some((id, path, ok, open)) = asset {
        let row = kit::row(tree, "Anim2dAsset", 22.0, 4.0, [0.0; 2]);
        tree.add_child(body, row);
        let label = if ok { short(reference_name(path), if narrow { 15 } else { 24 }) } else { "Relink Asset…".into() };
        button(tree, state, row, id, &label, if ok { pk::TEXT } else { pk::ERR });
        if ok { button(tree, state, row, open, "Open", pk::INFO); }
        else { line(tree, row, "Anim2dAsset::error", "MotionMissing", pk::ERR); }
    }
    let binding = kit::row(tree, "Anim2dBindings", 24.0, 6.0, [0.0; 2]);
    tree.add_child(body, binding);
    line(tree, binding, "Anim2dBindings::label", "Target Bindings", pk::HI);
    button(tree, state, binding, "Btn_Anim2dAddSlot", "+ Slot", pk::INFO);
    line(tree, body, "Slot_Anim2dBind_0::readonly", &format!("🔒 Slot 0 → Self ({})", short(tl::entity_name(&app.world, entity), if narrow { 11 } else { 23 })), pk::MUTED);
    let clip = match &player.driver { AnimationDriver2D::Timeline(r) => state.anim2d.documents.get(&r.guid).map(|doc| &doc.value), _ => None };
    let mut slots = std::collections::BTreeSet::new();
    slots.extend(player.bindings().keys().copied());
    slots.extend(clip.into_iter().flat_map(|clip| clip.tracks.iter().map(|track| track.slot)).filter(|slot| *slot != 0));
    for slot in slots {
        let target = player.bindings().get(&slot);
        let (name, color) = match (target, target.and_then(|target| target.target(&app.world))) {
            (_, Some(entity)) => (short(tl::entity_name(&app.world, entity), if narrow { 18 } else { 16 }), pk::TEXT),
            (Some(target), None) => (format!("Missing (#{} )", target.stable_id()), pk::ERR),
            _ => ("Unbound".into(), pk::WARN),
        };
        let header = kit::row(tree, format!("Anim2dBindHeader_{slot}"), 21.0, 4.0, [0.0; 2]);
        tree.add_child(body, header);
        let tracks = clip.into_iter().flat_map(|clip| &clip.tracks).filter(|track| track.slot == slot).map(|track| match track.kind.property() {
            me_anim::anim2d::TrackProperty2D::AnchoredPosition => "Pos",
            me_anim::anim2d::TrackProperty2D::SpriteFrame => "SpriteFrame",
            me_anim::anim2d::TrackProperty2D::ImageFrame => "ImageFrame",
            property => if format!("{property:?}").ends_with("Rgb") { "RGB" } else { "A" },
        }).collect::<Vec<_>>().join(" · ");
        line(tree, header, "Anim2dBindings::slot", &format!("Slot {slot}   {}", short(&tracks, if narrow { 18 } else { 12 })), color);
        let row = if narrow {
            let row = kit::row(tree, format!("Anim2dBindTarget_{slot}"), 21.0, 3.0, [0.0; 2]);
            tree.add_child(body, row);
            row
        } else { header };
        let field = button(tree, state, row, &format!("Slot_Anim2dBind_{slot}"), &name, color);
        if narrow { tree.set_style(field, UiStyle { flex_grow: 1.0, ..tree.get(field).unwrap().style }); }
        if target.is_some() { button(tree, state, row, &format!("Btn_Anim2dClearSlot_{slot}"), "×", color); }
    }
}

pub(crate) fn asset(tree: &mut UiTree, state: &EditorState, path: &Path, width: f32, height: f32) -> UiNodeId {
    let parent = tree.spawn("InspectorAnim2dAsset", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), direction: FlexDir::Column,
        gap: 4.0, pad: Some([10.0; 4]), fill_color: pk::SIDE, ..Default::default() });
    line(tree, parent, "InspectorAnim2dAsset::title", "Animation 2D Clip", pk::HI);
    line(tree, parent, "InspectorAnim2dAsset::path", &short(path.file_name().unwrap_or_default().to_string_lossy().as_ref(), 25), CYAN);
    let clip = tl::clip_reference(state, path).and_then(|r| state.anim2d.documents.get(&r.guid).map(|doc| doc.value.clone()))
        .or_else(|| std::fs::read_to_string(path).ok().and_then(|source| me_anim::anim2d::AnimationClip2D::from_ron(&source).ok().map(|(clip, _)| clip)));
    if let Some(clip) = clip {
        line(tree, parent, "InspectorAnim2dAsset::tps", &format!("{} ticks · {} TPS · {:?}", clip.duration_ticks, clip.ticks_per_second, clip.wrap_mode), pk::MUTED);
        for track in clip.tracks.iter().take(20) {
            line(tree, parent, "InspectorAnim2dAsset::track", &format!("Slot {} · {:?} · {} keys", track.slot, track.kind.property(), track.kind.key_ticks().len()), pk::TEXT);
        }
    } else { line(tree, parent, "InspectorAnim2dAsset::error", "MotionMissing", pk::ERR); }
    parent
}

pub(crate) fn animator_state(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, motion: Option<&ClipRef>) {
    let missing = motion.is_some_and(|motion| crate::animator_blend_preview::clip_ref(state, app, motion).is_none());
    let label = if missing { "Relink Clip…".into() } else { motion.map_or("Empty Pose".into(), |motion| short(reference_name(&motion.path), 22)) };
    line(tree, parent, "AnimSel::motion2d", "Motion (2D Clip)", CYAN);
    button(tree, state, parent, "Slot_AnimStateMotion2D", &label, if missing { pk::ERR } else { CYAN });
}

#[cfg(test)]
mod ui_checks;
