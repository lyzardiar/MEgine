//! Animation Player 2D Inspector and shared Animator graph asset authoring.
use crate::{insp_widgets::{self as widgets, section_body}, kit, state::{EditorState, FocusPanel}, theme_ext::{pk, hex}, timeline_2d_actions as tl, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorParamValue, ConditionOp, anim2d::{ClipRef, ControllerRef}};
use me_app::App;
use me_asset::ImporterKind;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_scene::animation_2d::{AnimationDriver2D, AnimationPlayer2D};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::{borrow::Cow, cell::RefCell, collections::{HashMap, VecDeque}, path::{Path, PathBuf}, sync::Arc, time::UNIX_EPOCH};
use crate::animator_override_layers as layers;

const DISK_RON_CACHE_CAP: usize = 64;

struct DiskRonCache<V> {
    entries: HashMap<PathBuf, (u64, u128, V)>,
    order: VecDeque<PathBuf>,
}

impl<V> Default for DiskRonCache<V> {
    fn default() -> Self { Self { entries: HashMap::new(), order: VecDeque::new() } }
}

impl<V: Clone> DiskRonCache<V> {
    fn get_or_load<E>(&mut self, path: &Path, load: impl FnOnce(&str) -> Result<V, E>, mut map_err: impl FnMut(std::io::Error) -> E) -> Result<V, E> {
        let meta = std::fs::metadata(path).map_err(&mut map_err)?;
        let stamp = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| (meta.len(), d.as_nanos()));
        if let Some((len, modified_ns)) = stamp
            && let Some((c_len, c_mod, val)) = self.entries.get(path)
            && *c_len == len && *c_mod == modified_ns
        {
            return Ok(val.clone());
        }
        let source = std::fs::read_to_string(path).map_err(&mut map_err)?;
        let value = load(&source)?;
        if let Some((len, modified_ns)) = stamp {
            if let Some(entry) = self.entries.get_mut(path) {
                *entry = (len, modified_ns, value.clone());
            } else {
                while self.entries.len() >= DISK_RON_CACHE_CAP {
                    let Some(oldest) = self.order.pop_front() else { break };
                    self.entries.remove(&oldest);
                }
                let key = path.to_path_buf();
                self.order.push_back(key.clone());
                self.entries.insert(key, (len, modified_ns, value.clone()));
            }
        }
        Ok(value)
    }

    fn invalidate(&mut self, path: &Path) {
        if self.entries.remove(path).is_some() {
            self.order.retain(|p| p != path);
        }
    }
}

thread_local! {
    static CONTROLLER_RON_CACHE: RefCell<DiskRonCache<(Arc<AnimatorController>, blake3::Hash)>> = RefCell::new(DiskRonCache::default());
}

pub(crate) fn invalidate_controller_cache(path: &Path) {
    CONTROLLER_RON_CACHE.with(|cache| cache.borrow_mut().invalidate(path));
}

fn read_controller_cached(path: &Path) -> Result<(Arc<AnimatorController>, blake3::Hash), String> {
    CONTROLLER_RON_CACHE.with(|cache| {
        cache.borrow_mut().get_or_load(
            path,
            |source| {
                let controller: AnimatorController = ron::from_str(source).map_err(|e| e.to_string())?;
                Ok((Arc::new(controller), blake3::hash(source.as_bytes())))
            },
            |e| e.to_string(),
        )
    })
}

#[path = "inspector_anim2d_events.rs"]
pub(crate) mod events;
#[path = "inspector_anim2d_blend.rs"]
pub(crate) mod blend;

pub(crate) const CYAN: [f32; 4] = hex(0x5CE1E6);
pub(crate) const MAGENTA: [f32; 4] = hex(0xFF7A9C);

#[derive(Default)]
pub(crate) struct ControllerDocuments {
    pub active: Option<ControllerRef>,
    pub(crate) entity_graph: Option<Entity>,
    graph_owner: Option<Entity>,
    pub blend: blend::Sidebar,
    pub graph: crate::animator_sub_state_machine::Session,
    pub layer: layers::Session,
    pub preview: crate::animator_override_preview::Session,
    docs: HashMap<AssetGuid, tl::History<AnimatorController>>,
    disk_fingerprints: HashMap<AssetGuid, blake3::Hash>,
    pub drag_before: Option<AnimatorController>,
    asset_revision: Option<u64>,
    missing: bool,
    event_assets: std::cell::RefCell<events::EventAssetCache>,
}

fn serialize(ctrl: &AnimatorController) -> Result<String, String> {
    ron::ser::to_string_pretty(ctrl, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())
}

pub(crate) fn begin_play(state: &mut EditorState, app: &App) {
    crate::inspector_components::animator::graph::leave(state);
    crate::animator_sub_state_machine::begin_play(state, app);
    crate::animator_override_preview::suspend(state);
}

pub(crate) fn end_play(state: &mut EditorState, app: &App, ids: &HashMap<u64, Entity>) {
    crate::animator_override_preview::resume(state, app, ids);
    crate::animator_sub_state_machine::end_play(state, app);
}

pub(crate) fn sync_controller(state: &mut EditorState, app: &App) {
    let entity = state.inspected_entity();
    if entity != state.animator2d.entity_graph || entity.is_some_and(|e| app.world.get::<AnimatorController>(e).is_none()) { state.animator2d.entity_graph = None; }
    let reference = entity.filter(|_| state.animator2d.entity_graph.is_none()).and_then(|e| app.world.get::<AnimationPlayer2D>(e))
        .and_then(|player| match &player.driver { AnimationDriver2D::Animator(reference) => Some(reference.clone()), _ => None });
    let owner = entity.filter(|&e| reference.is_none() && app.world.get::<AnimatorController>(e).is_some());
    if state.animator2d.graph_owner != owner {
        blend::reset(state);
        state.animator2d.graph_owner = owner;
        state.tools.anim_selected = AnimatorSelection::None;
        state.tools.anim_pending_src = None;
        state.animator2d.blend.scroll.set(0.0);
    }
    let switched = state.animator2d.active != reference;
    if !switched && state.animator2d.asset_revision == Some(state.asset_index_revision) { return; }
    if switched { layers::close_document(state, true); }
    state.animator2d.active = reference;
    state.animator2d.asset_revision = Some(state.asset_index_revision);
    state.animator2d.missing = false;
    if switched {
        blend::reset(state);
        state.tools.anim_selected = AnimatorSelection::None;
        state.tools.anim_pending_src = None;
        crate::animator_sub_state_machine::restore_controller_view(state);
    }
    let Some(reference) = state.animator2d.active.clone() else { return };
    let load = || -> Result<(tl::History<AnimatorController>, blake3::Hash), String> {
        let path = tl::motion_path(state, reference.guid, &reference.path, ImporterKind::AnimatorController)?;
        let (controller, fingerprint) = read_controller_cached(&path)?;
        let controller = (*controller).clone();
        let saved = serialize(&controller)?;
        Ok((tl::History::new(controller, saved), fingerprint))
    };
    match load() {
        Ok((doc, fingerprint)) => {
            let prior = state.animator2d.docs.get(&reference.guid);
            // Rescanning an edited document must keep the original disk baseline.
            let clean = prior.is_none_or(|prior| !document_dirty(prior))
                && state.animator2d.blend.pending_for(reference.guid).is_none();
            if clean { state.animator2d.disk_fingerprints.insert(reference.guid, fingerprint); }
            if clean && prior.is_none_or(|prior| prior.saved != doc.saved) {
                if state.animator2d.docs.contains_key(&reference.guid) { layers::close_document(state, false); blend::reset(state); }
                if let Some(graph) = &doc.value.sub_state_machine_2d {
                    let mark = state.animator2d.graph.watermark.entry(reference.guid).or_insert(graph.next_id);
                    *mark = (*mark).max(graph.next_id);
                }
                state.animator2d.docs.insert(reference.guid, doc);
            }
        }
        Err(error) => { state.animator2d.missing = true; state.log("WARN", format!("Animation 2D: {error}")); }
    }
    if switched { layers::restore_layer_view(state, app); }
    crate::animator_sub_state_machine::sync_selection(state, app);
}

pub(crate) fn controller<'a>(state: &'a EditorState, app: &'a App) -> Option<&'a AnimatorController> {
    if state.animator2d.missing { return None; }
    if let Some(reference) = &state.animator2d.active { return Some(&state.animator2d.docs.get(&reference.guid)?.value); }
    crate::legacy_animation::controller(state, app, state.inspected_entity()?)
}

pub(crate) fn graph<'a>(state: &'a EditorState, app: &'a App) -> Option<Cow<'a, AnimatorController>> {
    let controller = controller(state, app)?;
    if state.animator2d.layer.override_selected && let Some(layer) = &controller.override_layer_2d { return Some(Cow::Owned(layer.as_controller(controller))); }
    Some(Cow::Borrowed(controller))
}

pub(crate) fn play_override_documents(state: &EditorState) -> Vec<(AssetGuid, &AnimatorController)> {
    state.animator2d.docs.iter().filter_map(|(&guid, doc)| {
        let layered = doc.value.override_layer_2d.is_some() || ron::from_str::<AnimatorController>(&doc.saved).is_ok_and(|saved| saved.override_layer_2d.is_some());
        (layered && serialize(&doc.value).is_ok_and(|current| current != doc.saved)).then_some((guid, &doc.value))
    }).collect()
}

pub(crate) fn live_controller(state: &EditorState, app: &App, authored: &AnimatorController) -> Option<AnimatorController> {
    let runtime = app.world.get_resource::<me_scene::animation_2d::AnimationRuntime2D>()?;
    let entity = state.inspected_entity()?;
    let fixed = runtime.animator_fixed_frame(entity);
    let mut live = authored.clone();
    if state.animator2d.layer.override_selected || live.sub_state_machine_2d.is_some() {
        let fixed = if state.animator2d.layer.override_selected { runtime.override_fixed_frame(entity).map(|layer| &layer.frame) } else { fixed };
        let fixed = fixed?;
        live.current_state.clone_from(&fixed.state);
        live.active_transition = fixed.transition.active.map(|blend| (blend.transition_index, blend.weight as f32));
        live.state_time = fixed.state_time as f32;
        live.normalized_time = fixed.normalized_time;
        return Some(live);
    }
    let frame = runtime.frame(entity)?;
    live.current_state.clone_from(frame.state.as_ref()?);
    live.active_transition = None;
    live.state_time = 0.0;
    live.normalized_time = 0.0;
    if let Some(fixed) = fixed {
        live.state_time = fixed.state_time as f32;
        live.normalized_time = fixed.normalized_time;
    } else if let Some((tick, clip)) = frame.tick.zip(live.states.iter().find(|node| node.name == live.current_state)
        .and_then(|node| node.motion_2d.as_ref()).and_then(|reference| runtime.assets().clip(reference).ok()))
    {
        live.state_time = (tick / f64::from(clip.ticks_per_second)) as f32;
        live.normalized_time = (tick / f64::from(clip.duration_ticks)) as f32;
    }
    Some(live)
}

pub(crate) fn controller_mut(state: &mut EditorState) -> Option<&mut AnimatorController> {
    let doc = state.animator2d.docs.get_mut(&state.animator2d.active.as_ref()?.guid)?;
    Some(&mut doc.value)
}

pub(crate) fn edit_controller<R>(state: &mut EditorState, app: &mut App, edit: impl FnOnce(&mut EditorState, &mut AnimatorController) -> R) -> Option<R> {
    if let Some(reference) = &state.animator2d.active {
        if state.is_playing || state.animator2d.missing { return None; }
        let guid = reference.guid;
        let mut doc = state.animator2d.docs.remove(&guid)?;
        let before = doc.value.clone();
        let selected = state.tools.anim_selected;
        let out = edit(state, &mut doc.value);
        if state.animator2d.blend.missing_target(guid, &doc.value) {
            state.tools.anim_selected = selected;
            doc.value = before;
            state.animator2d.docs.insert(guid, doc);
            state.log("WARN", "Apply or discard the Blend Tree before removing its state.");
            return None;
        }
        if before.parameters != doc.value.parameters
            && let Some(node) = before.states.iter().find(|node| before.parameters.iter().any(|parameter| {
                blend::directional::references_parameter(node, &parameter.name)
                    && blend::valid_float(&before.parameters, &parameter.name) && !blend::valid_float(&doc.value.parameters, &parameter.name)
            }))
        {
            blend::parameter_error(state, &node.name);
            doc.value = before;
        } else if serialize(&before).ok() != serialize(&doc.value).ok() {
            crate::animator_override_preview::invalidate(state);
            if state.animator2d.drag_before.is_none() { doc.checkpoint(before); }
        }
        state.animator2d.docs.insert(guid, doc);
        return Some(out);
    }
    if !state.is_playing && crate::legacy_animation::controller_dragging(state) {
        return crate::legacy_animation::edit_controller_drag(state, app, edit);
    }
    crate::inspector_actions::fields::animator(state, app, edit)
}

pub(crate) fn edit_graph<R>(state: &mut EditorState, app: &mut App, edit: impl FnOnce(&mut EditorState, &mut AnimatorController) -> R) -> Option<R> {
    if !state.animator2d.layer.override_selected { return edit_controller(state, app, edit); }
    edit_controller(state, app, |state, base| {
        let mut graph = base.override_layer_2d.as_ref()?.as_controller(base);
        let out = edit(state, &mut graph);
        let layer = base.override_layer_2d.as_mut()?;
        layer.default_state = graph.default_state;
        layer.states = graph.states;
        layer.transitions = graph.transitions;
        base.parameters = graph.parameters;
        Some(out)
    }).flatten()
}

pub(crate) fn begin_controller_drag(state: &mut EditorState, app: &App) {
    if state.is_playing { return; }
    if state.animator2d.active.is_some() {
        state.animator2d.drag_before = controller_mut(state).map(|ctrl| ctrl.clone());
    } else {
        crate::legacy_animation::begin_controller_drag(state, app);
    }
}

pub(crate) fn finish_controller_drag(state: &mut EditorState) {
    let Some(before) = state.animator2d.drag_before.take() else { return };
    let Some(doc) = state.animator2d.active.as_ref().and_then(|r| state.animator2d.docs.get_mut(&r.guid)) else { return };
    if serialize(&before).ok() != serialize(&doc.value).ok() { doc.checkpoint(before); }
}

pub(crate) fn set_motion(state: &mut EditorState, value: Option<ClipRef>) {
    if state.is_playing { return; }
    let AnimatorSelection::State(index) = state.tools.anim_selected else { return };
    let Some(guid) = state.animator2d.active.as_ref().map(|r| r.guid) else { return };
    let Some(doc) = state.animator2d.docs.get_mut(&guid) else { return };
    if !state.animator2d.layer.override_selected
        && doc.value.states.get(index).is_some_and(|node| state.animator2d.blend.protects(guid, &node.name)) { return; }
    let before = doc.value.clone();
    let states = if state.animator2d.layer.override_selected { &mut doc.value.override_layer_2d.as_mut().expect("selected layer").states } else { &mut doc.value.states };
    if let Some(node) = states.get_mut(index) && node.blend_tree_1d.is_none() && node.blend_tree_2d_directional.is_none() && node.blend_tree_2d_cartesian.is_none() && state.animator2d.blend.draft.is_none() && node.motion_2d != value {
        node.motion_2d = value;
        doc.checkpoint(before);
        crate::animator_override_preview::invalidate(state);
    }
}

fn document_dirty(doc: &tl::History<AnimatorController>) -> bool {
    !serialize(&doc.value).is_ok_and(|text| text == doc.saved)
}

pub(crate) fn dirty_controllers(state: &EditorState) -> Vec<AssetGuid> {
    state.animator2d.docs.iter().filter_map(|(&guid, doc)| document_dirty(doc).then_some(guid)).collect()
}

pub(crate) fn controller_dirty(state: &EditorState) -> bool {
    state.animator2d.active.as_ref().is_some_and(|r| state.animator2d.blend.pending_for(r.guid).is_some()
        || state.animator2d.docs.get(&r.guid).is_some_and(document_dirty))
}

pub(crate) fn pending_tree_summary(state: &EditorState) -> Option<String> {
    let (count, guid, name) = state.animator2d.blend.pending_summary()?;
    let controller = state.animator2d.docs.get(&guid)?.value.controller_name.as_str();
    Some(format!("{count} tree draft(s) · {controller} / {name}"))
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn controller_history_lengths(state: &EditorState) -> Option<(usize, usize)> {
    state.animator2d.docs.get(&state.animator2d.active.as_ref()?.guid).map(tl::History::lengths)
}

pub(crate) fn save_controller_document(state: &mut EditorState, guid: AssetGuid) -> Result<(), String> {
    if state.is_playing { return Err("Stop Play to save the Animator Controller.".into()); }
    let active = state.animator2d.active.as_ref().filter(|r| r.guid == guid);
    if active.is_some() && layers::block_save_for_draft(state) {
        return Err("Finish editing the layer weight before saving.".into());
    }
    let root = &state.project_root;
    let resolve = || -> Result<_, String> {
        me_asset::AnimationAssetIndex::scan(root)?.resolve(guid, "", ImporterKind::AnimatorController).map(Path::to_owned)
    };
    let path = resolve()?;
    let doc = state.animator2d.docs.get_mut(&guid).ok_or("Missing Animator Controller")?;
    let baseline = state.animator2d.disk_fingerprints.get_mut(&guid).ok_or("Animator Controller has no disk baseline")?;
    let text = serialize(&doc.value)?;
    me_scene::animation_2d::AnimationAssets2D::validate_authored_override_layer(&state.project_root, guid, &doc.value)?;
    let disk = std::fs::read(&path).map_err(|e| e.to_string())?;
    if blake3::hash(&disk) != *baseline { return Err("Animator Controller changed on disk while open".into()); }
    if text == doc.saved { return Ok(()); }
    crate::scene_document::atomic_write_checked(&path, text.as_bytes(), true, || {
        if resolve().map_err(std::io::Error::other)? != path || blake3::hash(&std::fs::read(&path)?) != *baseline {
            return Err(std::io::Error::other("Animator Controller changed on disk while open"));
        }
        Ok(())
    }).map_err(|e| e.to_string())?;
    invalidate_controller_cache(&path);
    *baseline = blake3::hash(text.as_bytes());
    doc.saved = text;
    Ok(())
}

pub(crate) fn save_controller(state: &mut EditorState) -> bool {
    let Some(guid) = state.animator2d.active.as_ref().map(|r| r.guid) else { return false };
    if state.is_playing { return true; }
    if let Some(name) = state.animator2d.blend.pending_for(guid) {
        state.log("WARN", format!("Select '{name}' and apply or discard its Blend Tree before saving."));
        return true;
    }
    if let Err(error) = save_controller_document(state, guid) { layers::save_error(state, &error); state.log("ERR", error); }
    true
}

pub(crate) fn key(code: winit::keyboard::KeyCode, ctrl: bool, state: &mut EditorState, app: &mut App) -> bool {
    use winit::keyboard::KeyCode::*;
    if state.focus_panel != FocusPanel::Animator || state.animator2d.active.is_none() { return false; }
    match (code, ctrl) {
        (KeyZ | KeyY, true) => if !state.is_playing {
            let weight_focus = layers::weight_focus(state);
            let scroll = state.animator2d.blend.scroll.get();
            layers::cancel_draft(state);
            blend::reset(state);
            state.animator2d.blend.scroll.set(scroll);
            let mut layer_change = None;
            let mut weight_changed = false;
            if let Some(doc) = state.animator2d.active.as_ref().and_then(|r| state.animator2d.docs.get_mut(&r.guid)) {
                let had_layer = doc.value.override_layer_2d.is_some();
                let weight_before = doc.value.override_layer_2d.as_ref().map(|layer| layer.weight);
                let selected = match state.tools.anim_selected {
                    AnimatorSelection::State(index) => layers::states(state.animator2d.layer.override_selected, &doc.value).get(index).map(|node| node.name.clone()),
                    _ => None,
                };
                let guid = state.animator2d.active.as_ref().unwrap().guid;
                let pending = state.animator2d.blend.pending_for(guid).is_some().then(|| doc.value.clone());
                let revision = doc.revision();
                doc.step(code == KeyY);
                if revision != doc.revision() && pending.as_ref().is_some_and(|before| state.animator2d.blend.history_conflict(guid, before, &doc.value)) {
                    doc.step(code != KeyY);
                    state.log("WARN", "Apply or discard the pending Blend Tree before changing its motion history.");
                    return true;
                }
                let has_layer = doc.value.override_layer_2d.is_some();
                weight_changed = weight_before != doc.value.override_layer_2d.as_ref().map(|layer| layer.weight);
                if has_layer != had_layer { layer_change = Some(has_layer); }
                if let Some(graph) = &mut doc.value.sub_state_machine_2d && let Some(mark) = state.animator2d.active.as_ref().and_then(|reference| state.animator2d.graph.watermark.get(&reference.guid)) {
                    graph.next_id = graph.next_id.max(*mark);
                }
                state.tools.anim_selected = selected.as_ref().and_then(|name| layers::states(state.animator2d.layer.override_selected, &doc.value).iter().position(|node| &node.name == name))
                    .map_or(AnimatorSelection::None, AnimatorSelection::State);
            }
            crate::animator_override_preview::invalidate(state);
            if let Some(has_layer) = layer_change { layers::switch(state, app, has_layer); }
            if !state.animator2d.layer.override_selected { crate::animator_sub_state_machine::after_history(state, app, code == KeyY); }
            if layer_change.is_none() { layers::focus_after_history(state, weight_focus.filter(|_| weight_changed)); }
        },
        (KeyS, true) => { save_controller(state); }
        (Delete | Backspace, _) => { crate::tool_actions::handle_tool_command("AnimDelStateBtn", state, app); }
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
        UiStyle { width: Some(width), height: Some(20.0), fill_color: pk::INPUT, border_width: 1.0, border_color: if focused { CYAN } else { pk::INPUT_BORDER }, corner_radius: 2.0, pad: Some([4.0, 1.0, 3.0, 1.0]), clip_children: true, ..Default::default() });
    tree.get_mut(node).unwrap().accessible_label = Some(value.to_owned());
    let text = if focused {
        tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: value.into(), focused: true, ime_preedit: state.ime_preedit.clone() },
            UiStyle { text_color: pk::HI, font_size: 11.0, flex_grow: 1.0, ..Default::default() })
    } else { kit::text(tree, format!("{id}::value"), value, 11.0, pk::HI, FontKind::Mono, Some((width - 7.0).max(0.0))) };
    tree.add_child(node, text);
    tree.add_child(parent, node);
}

pub(crate) fn operations(value: &AnimatorParamValue) -> &'static [ConditionOp] {
    use ConditionOp::*;
    match value {
        AnimatorParamValue::Float(_) | AnimatorParamValue::Int(_) => &[Greater, Less, Equals],
        AnimatorParamValue::Bool(_) | AnimatorParamValue::Trigger(_) => &[IfTrue, IfFalse],
    }
}

pub(crate) fn field_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, value: &str, width: f32) {
    let row = kit::row(tree, format!("{id}::row"), 22.0, 4.0, [0.0, 0.0]);
    let caption = kit::text_grow(tree, format!("{id}::label"), label, 11.0, pk::TEXT, FontKind::Sans);
    tree.add_child(row, caption);
    field(tree, state, row, id, (width - 86.0).max(48.0), value);
    tree.add_child(parent, row);
    field_error(tree, state, parent, id, width);
}

pub(crate) fn field_error(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, width: f32) {
    if let Some((_, error)) = state.animator2d.blend.issue().filter(|(field, _)| field == id) {
        layers::message(tree, parent, &format!("{id}::error"), error, pk::ERR, width);
    }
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

#[allow(clippy::too_many_arguments)]
fn player_picker(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    id: &str,
    label: &str,
    value: &str,
    ping_button: Option<(&str, bool, &str)>,
    open_button: Option<&str>,
) -> UiNodeId {
    let controls = kit::measure(value, 12.0, FontKind::Sans).ceil() + 28.0
        + ping_button.map_or(0.0, |_| 26.0)
        + open_button.map_or(0.0, |_| kit::text_btn_width("Open", false, false) + 4.0);
    let (_, row) = widgets::property_rows(tree, parent, &format!("{id}Row"), label, controls, 4.0);
    let open = state.open_menu == crate::state::OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id);
    let picker = widgets::picker_field(tree, state, id, None, value, open);
    tree.add_child(row, picker);
    if let Some((ping_id, enabled, tip)) = ping_button {
        let ping = widgets::ping_icon_btn(tree, state, ping_id, enabled, tip);
        tree.add_child(row, ping);
    }
    if let Some(button_id) = open_button { button(tree, state, row, button_id, "Open", pk::INFO); }
    picker
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let Some(player) = app.world.get::<AnimationPlayer2D>(entity) else { return };
    let folded = state.canvas_fields_folded.contains("Fold_AnimPlayer2D");
    let toggle = widgets::component_header_checkable(tree, state, parent, "Fold_AnimPlayer2D", "Chk_Anim2dEnabled", player.enabled, Some((ic::HISTORY, pk::IC_ANIM)), "Animation Player 2D", !folded, "CompMenu_AnimationPlayer2D");
    if !crate::inspector_actions::components::edit_lock(state, entity).is_empty() { widgets::disable_checkbox(tree, toggle); }
    if folded { return; }
    let body = section_body(tree, "Anim2dInspector");
    tree.add_child(parent, body);
    widgets::checkbox_row(tree, body, "Chk_Anim2dPlayOnAwake", "Play On Awake", player.play_on_awake);
    let speed = widgets::prop_row(tree, body, "Anim2dSpeed", "Speed");
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    let row = tree.get(speed).unwrap();
    let caption = tree.get(row.children[0]).unwrap().style.width.unwrap_or_default();
    let value_width = widgets::inspector_available_width(tree, body).min(width) - left - right - caption - row.style.gap;
    field(tree, state, speed, "Input_Anim2dSpeed", value_width.max(0.0), &player.speed.to_string());
    let (mode, asset) = match &player.driver {
        AnimationDriver2D::Unassigned => ("Unassigned", None),
        AnimationDriver2D::Timeline(clip) => ("Timeline Clip", Some(("Slot_Anim2dClip", "Clip", clip.guid, clip.path.as_str(), state.anim2d.documents.contains_key(&clip.guid) && !state.anim2d.motion_missing, "Btn_Anim2dOpenClip", "Btn_Anim2dPingClip", "Clip"))),
        AnimationDriver2D::Animator(ctrl) => ("Animator Controller", Some(("Slot_Anim2dController", "Controller", ctrl.guid, ctrl.path.as_str(), state.animator2d.docs.contains_key(&ctrl.guid) && !state.animator2d.missing, "Btn_Anim2dOpenController", "Btn_Anim2dPingController", "Controller"))),
    };
    player_picker(tree, state, body, "Seg_Anim2dDriver", "Driver", mode, None, None);
    for (id, label, ping_id, tip) in [
        ("Slot_Anim2dClip", "Clip", "Btn_Anim2dPingClip", "No clip assigned"),
        ("Slot_Anim2dController", "Controller", "Btn_Anim2dPingController", "No controller assigned"),
    ] {
        if asset.is_none_or(|(assigned, ..)| id != assigned) {
            player_picker(tree, state, body, id, label, "Unassigned", Some((ping_id, false, tip)), None);
        }
    }
    if let Some((id, label, guid, path, ok, open, ping_id, kind_lbl)) = asset {
        let has_asset = !guid.is_zero() || !path.trim().is_empty();
        let tip = if has_asset {
            if kind_lbl == "Clip" { "Locate Clip in Project" } else { "Locate Controller in Project" }
        } else {
            "No asset assigned"
        };
        let picker = player_picker(tree, state, body, id, label, if ok { reference_name(path) } else { "Relink Asset…" }, Some((ping_id, has_asset, tip)), ok.then_some(open));
        if !ok {
            let style = &mut tree.get_mut(picker).unwrap().style;
            if style.border_color != pk::PINK { style.border_color = pk::ERR; }
            line(tree, body, "Anim2dAsset::error", "MotionMissing", pk::ERR);
        }
    }
    let binding = kit::row(tree, "Anim2dBindings", 24.0, 6.0, [0.0; 2]);
    tree.add_child(body, binding);
    line(tree, binding, "Anim2dBindings::label", "Target Bindings", pk::HI);
    button(tree, state, binding, "Btn_Anim2dAddSlot", "+ Slot", pk::INFO);
    events::bindings(tree, app, state, body, entity, player, width);
}

pub(crate) fn asset(tree: &mut UiTree, state: &EditorState, path: &Path, width: f32, height: f32) -> UiNodeId {
    events::asset(tree, state, path, width, height)
}

pub(crate) fn animator_state(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, motion: Option<&ClipRef>, width: f32) {
    let label = motion.map_or("Empty Pose".into(), |motion| short(reference_name(&motion.path), 26));
    let has_motion = motion.is_some_and(|m| !m.guid.is_zero() || !m.path.trim().is_empty());
    line(tree, parent, "AnimSel::motion2d", "Motion (2D Clip)", CYAN);
    let row = kit::row(tree, "Slot_AnimStateMotion2DRow", widgets::FIELD_H, 4.0, [0.0; 2]);
    let btn = button(tree, state, row, "Slot_AnimStateMotion2D", &label, CYAN);
    let btn_style = tree.get(btn).unwrap().style;
    tree.set_style(btn, UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(widgets::FIELD_H), ..btn_style });
    let ping = widgets::ping_icon_btn(tree, state, "Btn_AnimStateMotion2DPing", has_motion,
        if has_motion { "Locate Clip in Project" } else { "No 2D clip assigned" });
    tree.add_child(row, ping);
    tree.add_child(parent, row);
    events::animator_state(tree, state, parent, motion, width);
}
