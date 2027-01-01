//! Animation event diagnostics in the player, clip asset and Animator sidebars.

#[path = "inspector_anim2d_events/preview.rs"]
pub(crate) mod preview;
#[path = "inspector_anim2d_events/receiver.rs"]
mod receiver;
#[cfg(test)]
#[path = "inspector_anim2d_events/tests.rs"]
mod tests;

pub(crate) use receiver::{ReceiverKind, ReceiverStatus, copy_handler_stub, method_candidates, open_binding_picker, receiver_status, receiver_statuses, reveal_fault, reveal_target};
use super::{CYAN, button, short};
use crate::{kit, state::{EditorState, FocusPanel}, theme_ext::{hex, pk}, timeline_2d_actions as tl, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorTransition, anim2d::{AnimationClip2D, AnimationEventMarker2D, AnimationEventParam2D, ClipDiagnostic2D, ClipRef}};
use me_app::App;
use me_asset::{AnimationAssetIndex, ImporterKind};
use me_base::AssetGuid;
use me_ecs::Entity;
use me_scene::animation_2d::{AnimationDriver2D, AnimationPlayer2D};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{borrow::Cow, cell::RefCell, collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}, sync::Arc};

thread_local! {
    static CLIP_RON_CACHE: RefCell<super::DiskRonCache<Arc<(AnimationClip2D, Vec<ClipDiagnostic2D>)>>> = RefCell::new(super::DiskRonCache::default());
}

pub(crate) fn invalidate_clip_cache(path: &Path) {
    CLIP_RON_CACHE.with(|cache| cache.borrow_mut().invalidate(path));
}

#[derive(Default)]
pub(super) struct EventAssetCache {
    key: Option<(PathBuf, u64)>,
    index: Option<AnimationAssetIndex>,
}

fn motion_path(state: &EditorState, guid: AssetGuid, hint: &str, importer: ImporterKind) -> Option<PathBuf> {
    let mut cached = state.animator2d.event_assets.borrow_mut();
    if cached.key.as_ref().is_none_or(|(root, rev)| root != &state.project_root || *rev != state.asset_index_revision) {
        cached.index = AnimationAssetIndex::scan(&state.project_root).ok();
        cached.key = Some((state.project_root.clone(), state.asset_index_revision));
    }
    cached.index.as_ref()?.resolve(guid, hint, importer).ok().map(Path::to_owned)
}

fn read_clip_cached(path: &Path) -> Option<Arc<(AnimationClip2D, Vec<ClipDiagnostic2D>)>> {
    CLIP_RON_CACHE.with(|cache| {
        cache.borrow_mut().get_or_load(
            path,
            |source| AnimationClip2D::from_ron(source).ok().map(Arc::new).ok_or(()),
            |_| (),
        ).ok()
    })
}

fn read_clip(path: &Path) -> Option<(AnimationClip2D, Vec<ClipDiagnostic2D>)> {
    read_clip_cached(path).map(|entry| (*entry).clone())
}

pub(super) fn stored_clip_available(state: &EditorState, reference: &ClipRef) -> bool {
    motion_path(state, reference.guid, &reference.path, ImporterKind::Animation2DClip).is_some_and(|path| read_clip_cached(&path).is_some())
}

fn clip<'a>(state: &'a EditorState, reference: &ClipRef) -> Option<Cow<'a, AnimationClip2D>> {
    if let Some(doc) = state.anim2d.documents.get(&reference.guid) { return Some(Cow::Borrowed(&doc.value)); }
    let path = motion_path(state, reference.guid, &reference.path, ImporterKind::Animation2DClip)?;
    read_clip_cached(&path).map(|entry| Cow::Owned(entry.0.clone()))
}

fn player_clips<'a>(state: &'a EditorState, player: &AnimationPlayer2D) -> Vec<Cow<'a, AnimationClip2D>> {
    match &player.driver {
        AnimationDriver2D::Timeline(reference) => clip(state, reference).into_iter().collect(),
        AnimationDriver2D::Animator(reference) => {
            let authored = state.animator2d.docs.get(&reference.guid).map(|doc| Cow::Borrowed(&doc.value));
            let controller = authored.or_else(|| {
                let path = motion_path(state, reference.guid, &reference.path, ImporterKind::AnimatorController)?;
                super::read_controller_cached(&path).ok().map(|(ctrl, _)| Cow::Owned((*ctrl).clone()))
            });
            controller.into_iter().flat_map(|ctrl| {
                ctrl.states.iter().filter_map(|node| node.motion_2d.as_ref()).filter_map(|reference| clip(state, reference)).collect::<Vec<_>>()
            }).collect()
        }
        AnimationDriver2D::Unassigned => Vec::new(),
    }
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
    kit::text_in(tree, parent, id, text, 11.0, color, FontKind::Sans, Some(width.max(1.0)));
}

fn sized_button(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
    let node = button(tree, state, row, id, text, color);
    let style = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { width: Some(width.max(1.0)), height: Some(22.0), clip_children: true, ..style });
}

fn color(status: ReceiverKind) -> [f32; 4] {
    match status {
        ReceiverKind::Ready => pk::OK,
        ReceiverKind::TargetMissing(_) | ReceiverKind::Faulted => pk::ERR,
        _ => pk::WARN,
    }
}

fn priority(status: &ReceiverStatus) -> u8 {
    match status.kind {
        ReceiverKind::Ready => 0, ReceiverKind::Faulted => 4, ReceiverKind::TargetMissing(_) => 3, _ => 2,
    }
}

fn slot_status<'a>(state: &EditorState, app: &App, entity: Entity, slot: u32, markers: impl Iterator<Item = &'a AnimationEventMarker2D>)
    -> Option<(&'a AnimationEventMarker2D, ReceiverStatus)>
{
    let mut markers = markers.peekable();
    markers.peek()?;
    let receiver = receiver::Receiver::read(state, app, entity, slot);
    markers.map(|marker| (marker, receiver.as_ref().map_or_else(|status| status.clone(), |receiver| receiver.status(marker))))
        .max_by_key(|(_, status)| priority(status))
}

pub(super) fn bindings(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, player: &AnimationPlayer2D, width: f32) {
    let inner = (width - if width < 260.0 { 16.0 } else if width < 300.0 { 20.0 } else { 30.0 }).max(64.0);
    let clips = player_clips(state, player);
    let markers = || clips.iter().flat_map(|clip| clip.events.iter());
    let mut slots = BTreeSet::from([0]);
    slots.extend(player.bindings().keys().copied());
    slots.extend(clips.iter().flat_map(|clip| clip.tracks.iter().map(|track| track.slot)));
    slots.extend(markers().map(|event| event.slot));
    for slot in slots {
        let status = slot_status(state, app, entity, slot, markers().filter(|event| event.slot == slot));
        let target = receiver::bound_target(app, entity, slot);
        let (title, tint) = match &status {
            Some((event, status)) => (status.summary(app, event), color(status.kind)),
            None => match target {
                Ok(_) if slot == 0 => ("Self".into(), pk::MUTED),
                Ok(_) => ("Bound".into(), pk::MUTED),
                Err(ReceiverKind::TargetMissing(id)) => (format!("Missing (#{id})"), pk::ERR),
                _ => ("Unbound".into(), pk::WARN),
            },
        };
        let head = kit::row(tree, format!("Anim2dBindHeader_{slot}"), 22.0, 4.0, [0.0; 2]);
        tree.add_child(body, head);
        let name = if slot == 0 { "Slot #0 · Self".into() } else { format!("Slot #{slot}") };
        label(tree, head, &format!("Slot_Anim2dBind_{slot}::title"), &name, pk::HI, if slot == 0 { 68.0 } else { 50.0 });
        let tracks = clips.iter().flat_map(|clip| &clip.tracks).filter(|track| track.slot == slot)
            .map(|track| format!("{:?}", track.kind.property())).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" · ");
        let summary = if status.is_none() && !tracks.is_empty() { format!("{title} · {tracks}") } else { title.clone() };
        let badge = kit::text_grow(tree, format!("Anim2dReceiver_{slot}::state"), &summary, 11.0, tint, FontKind::Sans);
        tree.add_child(head, badge);
        if slot != 0 {
            let row = kit::row(tree, format!("Anim2dBindTarget_{slot}"), 22.0, 4.0, [0.0; 2]);
            tree.add_child(body, row);
            let name = target.map_or_else(|_| title.clone(), |target| tl::entity_name(&app.world, target).to_owned());
            sized_button(tree, state, row, &format!("Slot_Anim2dBind_{slot}"), &name, tint, inner - 48.0);
            sized_button(tree, state, row, &format!("Btn_Anim2dClearSlot_{slot}"), "Clear",
                if player.bindings().contains_key(&slot) && !state.is_playing { pk::TEXT } else { pk::MUTED }, 44.0);
        }
        let Some((_, status)) = status else { continue; };
        let action = match status.kind {
            ReceiverKind::BindingMissing if !state.is_playing => Some(("Bind", "Pick Entity…")),
            ReceiverKind::TargetMissing(_) if !state.is_playing => Some(("Bind", "Rebind…")),
            ReceiverKind::TargetInactive => Some(("Select", "Select in Hierarchy")),
            ReceiverKind::NoEnabledScript => Some(("Inspect", "Inspect Target Scripts")),
            ReceiverKind::MissingEventHandler => Some(("Stub", "Copy Method Stub")),
            _ => None,
        };
        if let Some((action, text)) = action {
            sized_button(tree, state, body, &format!("Btn_Anim2dEvent{action}_{slot}"), text, tint, inner);
        }
        for script in status.faulted_slots {
            sized_button(tree, state, body, &format!("Btn_Anim2dEventFault_{slot}_{script}"), &format!("Slot #{script} · FAULTED · ROLLBACK"), pk::ERR, inner);
        }
        if status.kind == ReceiverKind::Faulted && !status.ready_slots.is_empty() {
            let slots = status.ready_slots.iter().map(|slot| format!("#{slot}")).collect::<Vec<_>>().join(", ");
            label(tree, body, &format!("Anim2dReceiver_{slot}::healthy"), &format!("Ready receivers {slots}"), pk::OK, inner);
        }
    }
}

fn event_text(event: &AnimationEventMarker2D) -> String {
    let param = match &event.param {
        AnimationEventParam2D::None => String::new(),
        AnimationEventParam2D::Int(value) => value.to_string(),
        AnimationEventParam2D::Float(value) => value.to_string(),
        AnimationEventParam2D::Bool(value) => value.to_string(),
        AnimationEventParam2D::String(value) => format!("{:?}", short(value, 48)),
    };
    format!("{}({param})", event.function)
}

pub(super) fn asset(tree: &mut UiTree, state: &EditorState, path: &Path, width: f32, height: f32) -> UiNodeId {
    let inner = (width - 16.0).max(1.0);
    let root = tree.spawn("InspectorAnim2dAsset", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), fill_color: pk::SIDE, ..Default::default() });
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), clip_children: true, ..Default::default() });
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(width), gap: 4.0,
        direction: FlexDir::Column, pad: Some([8.0, 8.0, 8.0, 8.0]), absolute_pos: Some([0.0, -state.insp_scroll.max(0.0)]), ..Default::default() });
    tree.add_child(root, body);
    tree.add_child(body, content);
    label(tree, content, "InspectorAnim2dAsset::title", "Animation 2D Clip", pk::HI, inner);
    label(tree, content, "InspectorAnim2dAsset::path", &path.file_name().unwrap_or_default().to_string_lossy(), super::CYAN, inner);
    let mut session = state.asset_preview.clip.borrow_mut();
    let decoded = session.open(state, path);
    if let Some((_, diagnostics)) = decoded.as_deref() {
        let events: Vec<_> = diagnostics.iter().filter_map(|item| if let ClipDiagnostic2D::Event(event) = item { Some(event) } else { None }).collect();
        if !events.is_empty() {
            let card = tree.spawn("ClipEventLoadDiagCard", WidgetKind::Panel, UiStyle { gap: 2.0, direction: FlexDir::Column,
                pad: Some([8.0, 3.0, 4.0, 3.0]), fill_color: hex(0x332718), clip_children: true, flex_shrink: 0.0, ..Default::default() });
            tree.add_child(content, card);
            let bar = tree.spawn("ClipEventLoadDiagCard::bar", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]),
                width: Some(2.0), height: Some(22.0), corner_radius: 0.0, fill_color: pk::WARN, hit_test_transparent: true, ..Default::default() });
            tree.add_child(card, bar);
            let skipped: usize = events.iter().map(|event| event.skipped_count).sum();
            label(tree, card, "ClipEventLoadDiagCard::summary", &format!("{skipped} clip event(s) skipped"), pk::WARN, inner - 12.0);
            let mut reasons = BTreeMap::new();
            for event in events { *reasons.entry(format!("{:?}", event.reason)).or_insert(0) += event.skipped_count; }
            for (reason, count) in reasons {
                label(tree, card, "ClipEventLoadDiagCard::reason", &format!("{reason} ({count})"), pk::WARN, inner - 12.0);
            }
        }
    }
    let document = session.document(state);
    let authored = document.map(|doc| &doc.value).or_else(|| decoded.as_deref().map(|(clip, _)| clip));
    if let Some(clip) = authored {
        label(tree, content, "InspectorAnim2dAsset::tps", &format!("{} ticks · {} TPS · {:?}", clip.duration_ticks, clip.ticks_per_second, clip.wrap_mode), pk::MUTED, inner);
        session.build(tree, state, content, clip, inner, height, document.is_some());
        label(tree, content, "InspectorAnim2dAsset::events", &format!("Clip Events ({})", clip.events.len()), pk::IC_LIGHT, inner);
        for (index, event) in clip.events.iter().enumerate() {
            label(tree, content, &format!("ClipEventAsset_{index}::slot"), &format!("T{} · Slot {}", event.tick, event.slot), pk::MUTED, inner);
            label(tree, content, &format!("ClipEventAsset_{index}::value"), &event_text(event), pk::TEXT, inner);
        }
        for track in &clip.tracks {
            label(tree, content, "InspectorAnim2dAsset::track", &format!("Slot {} · {:?} · {} keys", track.slot, track.kind.property(), track.kind.key_ticks().len()), pk::TEXT, inner);
        }
    } else { label(tree, content, "InspectorAnim2dAsset::error", "MotionMissing", pk::ERR, inner); }
    root
}

pub(super) fn animator_state(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, reference: Option<&ClipRef>, width: f32) {
    let Some(clip) = reference.and_then(|reference| clip(state, reference)) else { return; };
    label(tree, parent, "AnimSel::events", &format!("Clip Events ({})", clip.events.len()), pk::IC_LIGHT, width);
    for (index, event) in clip.events.iter().take(3).enumerate() {
        sized_button(tree, state, parent, &format!("Btn_AnimStateClipEvent_{index}"), &format!("T{} · {}", event.tick, event_text(event)), pk::IC_LIGHT, width);
    }
    if clip.events.len() > 3 {
        sized_button(tree, state, parent, "Btn_AnimStateClipEventsOpen", "Open all in Timeline", pk::INFO, width);
    }
}

pub(crate) fn animator_transition(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, controller: &AnimatorController, tr: &AnimatorTransition, width: f32) {
    if tr.blend_2d.duration_sec == 0.0 {
        label(tree, parent, "AnimSel::instant", "Instant Cut → tick 0", CYAN, width);
    }
    let rule = if tr.has_exit_time {
        let from = controller.states.iter().find(|node| node.name == tr.from_state && node.blend_tree_1d.is_none()).and_then(|node| node.motion_2d.as_ref()).and_then(|motion| clip(state, motion));
        from.map_or_else(|| "Source events through exit time".into(), |clip| {
            let tick = (f64::from(tr.exit_time.max(0.0)) * f64::from(clip.duration_ticks)).floor() as u64;
            format!("Source events through T{tick}")
        })
    } else { "Source events skipped on cut".into() };
    label(tree, parent, "AnimSel::event_cutoff", &rule, pk::WARN, width);
    label(tree, parent, "AnimSel::event_entry", "Target dispatches T0", pk::IC_LIGHT, width);
    if tr.blend_2d.duration_sec > 0.0 {
        label(tree, parent, "AnimSel::event_blend", "Only target dispatches in blend", pk::INFO, width);
    }
}

fn animator_jump(name: &str, state: &mut EditorState, app: &App) -> bool {
    let index = if name == "Btn_AnimStateClipEventsOpen" { 0 }
        else if let Some(index) = name.strip_prefix("Btn_AnimStateClipEvent_").and_then(|index| index.parse::<usize>().ok()) { index }
        else { return false; };
    let AnimatorSelection::State(selected) = state.tools.anim_selected else { return true; };
    let reference = super::graph(state, app).and_then(|ctrl| ctrl.states.get(selected)?.motion_2d.clone());
    let Some(reference) = reference else { return true; };
    let Some(tick) = clip(state, &reference).and_then(|clip| clip.events.get(index).map(|event| event.tick)) else { return true; };
    state.anim2d.legacy = false;
    tl::activate(state, None, Some(reference), true);
    state.anim2d.seek(tick);
    state.open_dock_panel("timeline", "Timeline", &["project", "console"]);
    state.focus_panel = FocusPanel::Timeline;
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if animator_jump(name, state, app) { return true; }
    let Some((action, rest)) = name.strip_prefix("Btn_Anim2dEvent").and_then(|name| name.split_once('_')) else { return false; };
    let Some(owner) = state.inspected_entity() else { return true; };
    let (slot, script) = rest.split_once('_').map_or((rest, None), |(slot, script)| (slot, script.parse::<u32>().ok()));
    let Ok(slot) = slot.parse() else { return true; };
    match action {
        "Bind" => { open_binding_picker(state, app, owner, slot, name); }
        "Select" | "Inspect" => if let Ok(target) = receiver::bound_target(app, owner, slot) { reveal_target(state, app, target, action == "Inspect"); },
        "Fault" => if state.is_playing && let (Some(script), Ok(target)) = (script, receiver::bound_target(app, owner, slot)) { reveal_fault(state, app, target, script); },
        "Stub" => if let Some(player) = app.world.get::<AnimationPlayer2D>(owner) {
            let clips = player_clips(state, player);
            let markers = clips.iter().flat_map(|clip| &clip.events).filter(|event| event.slot == slot);
            let marker = slot_status(state, app, owner, slot, markers)
                .filter(|(_, status)| status.kind == ReceiverKind::MissingEventHandler).map(|(event, _)| event.clone());
            if let (Some(marker), Ok(target)) = (marker, receiver::bound_target(app, owner, slot)) {
                copy_handler_stub(state, app, target, &marker);
            }
        },
        _ => return false,
    }
    true
}
