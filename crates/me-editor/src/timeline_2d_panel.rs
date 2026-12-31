//! Compact Timeline 2D layout with integer ruler, step lanes and continuous curves.
mod events_ui;
mod slice_picker;
pub(crate) use slice_picker::{attach_picker, thumbnail, thumbnail_id, FIRST_THUMBNAIL, PICKER_THUMBNAIL};

use crate::{inspector_anim2d::{CYAN, MAGENTA, button, field, short}, kit, state::EditorState, theme_ext::{hex, pk, with_alpha}, timeline_2d_actions::{self as tl, curve, curve_tangents, generic_props}};
use crate::timeline_2d_bones as bones;
use me_anim::anim2d::{AnimationClip2D, Track2D, TrackProperty2D, TrackValue2D};
use me_app::App;
use me_scene::animation_2d::{AnimationFaultKind2D as Fault, AnimationPlayer2D};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const ROW: f32 = 24.0;
const RULER: f32 = 27.0;
pub(crate) const END_GUTTER: f32 = 32.0;
const STRIP: [f32; 4] = hex(0x222630);
const STEP: [f32; 4] = hex(0x1C314A);

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let root = panel(tree, "Timeline2dRoot", w, h, pk::SIDE);
    let mut y = 0.0;
    let dual = state.inspected_entity().is_some_and(|e| app.world.get::<me_anim::TimelinePlayer>(e).is_some() && app.world.get::<AnimationPlayer2D>(e).is_some());
    let Some(clip) = tl::display_clip(state) else {
        let bar = row(tree, root, "Tl2dEmptyBar", 0.0, w);
        text(tree, bar, "Tl2dEmptyBar::mode", "2D Clip", CYAN, Some(55.0));
        if dual { button(tree, state, bar, "Btn_Tl2dLegacy", "Legacy 3D", pk::MUTED); }
        if !state.is_playing && state.inspected_entity().is_some() { button(tree, state, bar, "Btn_Tl2dCreateClip", "Create 2D Animation Clip…", pk::INFO); }
        if state.anim2d.active.is_some() {
            let hint = row(tree, root, "Tl2dMissingMotion", 28.0, w);
            text(tree, hint, "Tl2dMissingMotion::status", "MotionMissing", pk::ERR, None);
        }
        return root;
    };

    let narrow = w < 640.0;
    let tight = w < 850.0;
    let read_only = state.anim2d.read_only || state.is_playing;
    let top = row(tree, root, "Tl2dTransport", y, w);
    text(tree, top, "Tl2dTransport::title", if state.anim2d.dirty() { "Clip *" } else { "2D Clip" }, CYAN, Some(44.0));
    let playing = state.anim2d.preview.is_some_and(|preview| preview.playing);
    if !read_only {
        button(tree, state, top, "Btn_Tl2dTogglePreview", if state.anim2d.preview.is_some() { "● Preview" } else { "○ Preview" }, CYAN);
        button(tree, state, top, "Btn_Tl2dBack", "◂", pk::TEXT);
        button(tree, state, top, "Btn_Tl2dPlay", if playing { "Ⅱ" } else { "▶" }, CYAN);
        button(tree, state, top, "Btn_Tl2dNext", "▸", pk::TEXT);
        let record = if tight && !narrow { "Auto" } else if state.anim2d.auto_key { "● Auto-Key" } else { "○ Auto-Key" };
        button(tree, state, top, "Btn_Tl2dAutoKey", record, if state.anim2d.auto_key { pk::ERR } else { pk::TEXT });
        if narrow { toolbar_actions(tree, state, top, true); }
    } else {
        text(tree, top, "Tl2dTransport::readonly", if state.is_playing && state.anim2d.dirty() { "Play Mode · Saved Clip" } else if state.is_playing { "Play Mode" } else { "Read Only" }, pk::MUTED, None);
    }
    if !narrow && dual { button(tree, state, top, "Btn_Tl2dLegacy", if tight { "3D" } else { "Legacy 3D" }, pk::MUTED); }
    let meta = if narrow {
        y += 27.0;
        row(tree, root, "Tl2dMetadata", y, w)
    } else { top };
    if !read_only {
        text(tree, meta, "Tl2dMetadata::tps", "TPS", pk::MUTED, None);
        field(tree, state, meta, "Input_Tl2dTps", 31.0, &clip.ticks_per_second.to_string());
        text(tree, meta, "Tl2dMetadata::dur", "Dur", pk::MUTED, None);
        field(tree, state, meta, "Input_Tl2dDurationTicks", 45.0, &clip.duration_ticks.to_string());
        button(tree, state, meta, "Seg_Tl2dWrapMode", &format!("{:?}", clip.wrap_mode), pk::TEXT);
    }
    button(tree, state, meta, "Btn_Tl2dView", if state.anim2d.curves { "Curves" } else { "Dopesheet" }, pk::TEXT);
    button(tree, state, meta, "Btn_Tl2dUnits", if state.anim2d.seconds { "Seconds" } else { "Ticks" }, pk::TEXT);
    if narrow && dual { button(tree, state, meta, "Btn_Tl2dLegacy", "Legacy 3D", pk::MUTED); }
    let tick = state.anim2d.runtime_tick.unwrap_or(state.anim2d.cursor).min(clip.duration_ticks);
    let time = format!("Tick {tick} / {} ({:.2}s)", clip.duration_ticks, f64::from(tick) / f64::from(clip.ticks_per_second));
    if !tight { text(tree, meta, "Tl2dMetadata::time", &time, CYAN, Some(145.0)); }
    if !narrow && !read_only {
        let spacer = kit::spacer(tree, "Tl2dTransport::space");
        tree.add_child(top, spacer);
        toolbar_actions(tree, state, top, tight);
    }
    y += 27.0;
    if let Some(preview) = state.anim2d.preview.filter(|preview| state.selected != Some(preview.owner)) {
        let context = row(tree, root, "Tl2dPreviewOwner", y, w);
        let owner = tl::entity_name(&app.world, preview.owner);
        let selected = state.selected.map_or("None", |entity| tl::entity_name(&app.world, entity));
        text(tree, context, "Tl2dPreviewOwner::names", &format!("Preview: {owner}   ·   Selected: {selected}"), CYAN, None);
        y += 27.0;
    }
    if let Some(duration) = state.anim2d.pending_duration {
        let warn = row(tree, root, "Tl2dDurationConfirm", y, w);
        let keys = clip.tracks.iter().flat_map(|track| track.kind.key_ticks()).filter(|&tick| tick > duration).count();
        let events = clip.events.iter().filter(|event| event.tick > duration).count();
        text(tree, warn, "Tl2dDurationConfirm::target", &format!("{keys} keys & {events} events > Tick {duration}"), pk::WARN, None);
        button(tree, state, warn, "Btn_Tl2dClampDuration", "Clamp Keys and Events", pk::WARN);
        button(tree, state, warn, "Btn_Tl2dCancelDuration", "Cancel", pk::TEXT);
        y += 27.0;
    }
    if !state.is_playing && events_ui::load_notice(tree, state, root, w, y) { y += 26.0; }
    if !state.is_playing && events_ui::pending_event(tree, state, root, w, y) { y += 26.0; }
    let headers = if narrow { 144.0 } else if w < 760.0 { 196.0 } else { 260.0 };
    let lane = (w - headers - 36.0).max(32.0);
    let ruler = block(tree, root, "Timeline2dRuler", [headers, y, lane, RULER], STRIP);
    let clip_name = if tight { time } else { clip.name.clone() };
    let name = block(tree, root, "Tl2dRulerHeader", [0.0, y, headers, RULER], STRIP);
    text(tree, name, "Tl2dRulerHeader::clip", &short(&clip_name, if narrow { 22 } else { 37 }), CYAN, None);
    draw_ruler(tree, ruler, clip, lane, state.anim2d.seconds);
    cursor(tree, ruler, tick_x(clip, tick, lane), RULER);

    y += RULER;
    events_ui::lane(tree, root, app, state, clip, y, headers, lane, tick, narrow, read_only);
    y += events_ui::EVENT_ROW;
    let show_tangent_row = curve_tangents::show_footer_row(state, clip);
    let key_footer_h = if narrow { 50.0 } else { 26.0 };
    let footer_h = key_footer_h + if show_tangent_row { curve_tangents::FOOTER_ROW } else { 0.0 };
    let avail_h = (h - y - footer_h).max(0.0);
    let content = block(tree, root, "Tl2dTracks", [0.0, y, w, avail_h], pk::CANVAS);
    tree.set_style(content, UiStyle { clip_children: true, ..tree.get(content).unwrap().style });
    let model_rows = track_rows(state, app, clip);
    let scroll = state.anim2d.scroll.min(model_rows.len().saturating_sub(1));
    let mut top = 0.0;
    for row in model_rows.into_iter().skip(scroll) {
        if top >= avail_h { break; }
        let mut rh = match row {
            Lane::Group(_) => ROW,
            Lane::Track(index, track) => curve_tangents::row_height(state, index, track),
            Lane::BoneChannel(index, track, _, group) => curve_tangents::bone_channel_height(state, index, track, group),
        };
        let remaining = avail_h - top;
        if rh > remaining && rh > ROW {
            rh = remaining.clamp(ROW, rh);
        }
        match row {
            Lane::Group(slot) => group(tree, content, app, state, slot, top, w, headers),
            Lane::Track(index, track) => track_row(tree, content, app, state, clip, index, track, [top, w, headers, lane, rh]),
            Lane::BoneChannel(index, track, id, group) => bones::channel(tree, content, state, clip, index, track, id, group, [top, w, headers, lane, rh]),
        }
        top += rh;
    }
    let footer_y = (h - footer_h).max(y);
    if !events_ui::footer(tree, root, app, state, clip, w, footer_y, narrow, read_only) {
        footer(tree, root, state, clip, w, footer_y, narrow, read_only);
        if show_tangent_row { curve_tangents::draw_footer_controls(tree, root, state, clip, w, footer_y + key_footer_h); }
        if narrow { events_ui::key_nav(tree, root, state, clip); }
    }
    root
}

enum Lane<'a> {
    Group(u32),
    Track(usize, &'a Track2D),
    BoneChannel(usize, &'a Track2D, u32, usize),
}

fn toolbar_actions(tree: &mut UiTree, state: &EditorState, top: UiNodeId, compact: bool) {
    button(tree, state, top, "Btn_Tl2dAddTrack", if compact { "+Trk ▾" } else { "+ Track ▾" }, pk::INFO);
    if !compact && state.anim2d.selection.is_some() { button(tree, state, top, "Btn_Tl2dAddKeyTop", "+ Key", pk::INFO); }
    events_ui::save_button(tree, state, top, if compact { "Save" } else { "Save Clip" });
}

fn track_rows<'a>(state: &EditorState, app: &App, clip: &'a AnimationClip2D) -> Vec<Lane<'a>> {
    let player = state.anim2d.owner.and_then(|owner| app.world.get::<AnimationPlayer2D>(owner));
    let mut slots = std::collections::BTreeSet::from([0]);
    slots.extend(clip.tracks.iter().map(|track| track.slot));
    if let Some(player) = player { slots.extend(player.bindings().keys().copied()); }
    let mut rows = Vec::new();
    for slot in slots {
        rows.push(Lane::Group(slot));
        for (index, track) in clip.tracks.iter().enumerate().filter(|(_, track)| track.slot == slot && (!state.anim2d.curves || !is_step(track))) {
            rows.push(Lane::Track(index, track));
            if let TrackProperty2D::BonePose2D(id) = track.kind.property() && bones::expanded(state, slot, id) {
                rows.extend((0..3).map(|group| Lane::BoneChannel(index, track, id, group)));
            }
        }
    }
    if state.anim2d.curves {
        rows.extend(clip.tracks.iter().enumerate().filter(|(_, track)| is_step(track)).map(|(index, track)| Lane::Track(index, track)));
    }
    rows
}

fn group(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, slot: u32, y: f32, w: f32, headers: f32) {
    let target = state.anim2d.owner.and_then(|owner| tl::slot_target(&app.world, owner, slot));
    let binding = state.anim2d.owner.and_then(|e| app.world.get::<AnimationPlayer2D>(e)).and_then(|player| player.bindings().get(&slot));
    let (label, color) = if slot == 0 { ("🔒 Slot 0 → Self".into(), pk::MUTED) }
        else if let Some(target) = target { (format!("Slot {slot} → {}", short(tl::entity_name(&app.world, target), if headers < 200.0 { 11 } else { 25 })), pk::OK) }
        else if let Some(binding) = binding { (format!("! Slot {slot} → Missing (#{} )", binding.stable_id()), pk::ERR) }
        else { (format!("⚠ Slot {slot} → Unbound"), pk::WARN) };
    let row = row(tree, parent, &format!("Tl2dSlot_{slot}"), y, w);
    tree.set_style(row, UiStyle { fill_color: STRIP, ..tree.get(row).unwrap().style });
    text(tree, row, &format!("Tl2dSlot_{slot}::label"), &short(&label, if headers < 200.0 { 24 } else { 43 }), color, Some(headers - 7.0));
    if target.is_some() && !state.is_playing && !state.anim2d.read_only {
        button(tree, state, row, &format!("Btn_Tl2dSlotTrack_{slot}"), "+ Track", pk::INFO);
    }
    if slot != 0 && target.is_none() && state.anim2d.owner.is_some() {
        let id = if binding.is_some() { "Btn_Tl2dRebindSlot" } else { "Btn_Tl2dPickUnbound" };
        button(tree, state, row, &format!("{id}_{slot}"), if binding.is_some() { "Rebind…" } else { "Pick Entity…" }, color);
        if binding.is_some() { button(tree, state, row, &format!("Btn_Tl2dClearSlot_{slot}"), "Clear", pk::MUTED); }
    }
}

fn track_row(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, clip: &AnimationClip2D, index: usize, track: &Track2D, [y, w, headers, lane, rh]: [f32; 5]) {
    let fault = state.anim2d.diagnostics.iter().find(|diag| diag.key.slot == Some(track.slot) && diag.key.property == Some(track.kind.property())
        && diag.key.kind != Fault::MissingSpriteSlice && Some(diag.key.player) == state.anim2d.owner);
    let color = match fault.map(|d| d.key.kind) { Some(Fault::TargetInactive | Fault::TargetMissing) => pk::MUTED, Some(_) => pk::WARN, None => pk::TEXT };
    let row = block(tree, parent, &format!("Tl2dRow_{index}"), [0.0, y, w, rh], if index % 2 == 0 { pk::EDITOR } else { pk::ZEBRA });
    let head = bar(tree, row, &format!("Tl2dHead_{index}"), 0.0, headers);
    let selected = state.anim2d.selection.is_some_and(|key| key.track == index);
    let bone = match track.kind.property() { TrackProperty2D::BonePose2D(id) => Some(id), _ => None };
    let unknown = bone.is_some_and(|id| bones::rig(state, &app.world, track.slot).is_some_and(|rig| rig.joint_index(id).is_none()));
    if let Some(id) = bone {
        bones::header(tree, state, &app.world, head, track, id, headers, selected, unknown);
    } else {
        let name = generic_props::track_label(track.kind.property());
        button(tree, state, head, &format!("Tl2dTrack_{index}"), &name, if selected { CYAN } else { color });
    }
    let lane_node = block(tree, row, &format!("Tl2dLane_{index}"), [headers, 0.0, lane + END_GUTTER, rh], pk::CLEAR);
    cursor(tree, lane_node, tick_x(clip, state.anim2d.runtime_tick.unwrap_or(state.anim2d.cursor), lane), rh);
    if unknown && let Some(id) = bone {
        let slot = track.slot;
        let status = bar(tree, row, &format!("Tl2dBoneFault_{slot}_{id}"), 0.0, (w - headers).max(1.0));
        tree.set_style(status, UiStyle { absolute_pos: Some([headers, 0.0]), ..tree.get(status).unwrap().style });
        let compact = w - headers < 380.0;
        text(tree, status, "Tl2dBoneFault::label", if compact { "⚠ Skipped" } else { "⚠ Missing in Rig · Skipped" }, pk::WARN, None);
        if !state.anim2d.read_only && !state.is_playing {
            button(tree, state, status, &format!("Btn_Tl2dRebindJoint_{slot}_{id}"), if compact { "Rebind ▾" } else { "Rebind Joint ID ▾" }, pk::WARN);
            button(tree, state, status, &format!("Btn_Tl2dRemoveBone_{slot}_{id}"), if compact { "Remove" } else { "Remove Track" }, pk::TEXT);
        }
    } else if let Some(diagnostic) = fault {
        let (label, repair) = match diagnostic.key.kind {
            Fault::TargetMissing | Fault::BindingMissing => ("Skipped".into(), None),
            Fault::TargetInactive => ("Paused (Target Inactive)".into(), None),
            Fault::ComponentMissing
                if matches!(
                    track.kind.property(),
                    TrackProperty2D::LocalTranslation
                        | TrackProperty2D::Generic(
                            me_anim::anim2d::GenericProperty::LocalScale
                                | me_anim::anim2d::GenericProperty::LocalRotationZ
                        )
                ) => ("Missing LocalTransform".into(), None),
            Fault::ComponentMissing => {
                let comp = tl::component(track.kind.property());
                let target = state.anim2d.owner.and_then(|owner| tl::slot_target(&app.world, owner, track.slot));
                if target.is_some_and(|e| generic_props::can_add_missing_component(&app.world, e, track.kind.property())) {
                    (format!("+ Add {comp}"), Some(format!("Btn_Tl2dAddMissingComp_{index}")))
                } else {
                    (format!("Missing {comp}"), None)
                }
            }
            Fault::UnsupportedTargetProperty if track.slot != 0 => ("Rebind to Child…".into(), Some(format!("Btn_Tl2dRebindChild_{}", track.slot))),
            Fault::UnsupportedTargetProperty => ("Unsupported Canvas Target".into(), None),
            Fault::Overridden => (format!("Select Winner: {}", diagnostic.winner.map_or("Animator", |entity| tl::entity_name(&app.world, entity))),
                diagnostic.winner.map(|e| format!("Btn_Tl2dSelectWinner_{}", e.to_bits()))),
            _ => ("Skipped".into(), None),
        };
        let status = bar(tree, row, &format!("Tl2dStatus_{index}"), 0.0, (w - headers).max(40.0));
        let style = tree.get(status).unwrap().style;
        tree.set_style(status, UiStyle { absolute_pos: Some([headers, 0.0]), ..style });
        if let Some(repair) = repair { button(tree, state, status, &repair, &short(&label, (lane / 6.0).max(9.0) as usize), color); }
        else { text(tree, status, "Tl2dStatus::label", &short(&label, (lane / 6.0).max(9.0) as usize), color, None); }
    } else {
        keys(tree, lane_node, state, clip, index, track, lane, rh, selected);
    }
}

fn keys(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, clip: &AnimationClip2D, index: usize, track: &Track2D, width: f32, canvas_h: f32, is_selected: bool) {
    let ticks = track.kind.key_ticks();
    if state.anim2d.curves && !is_step(track) {
        let bone = matches!(track.kind.property(), TrackProperty2D::BonePose2D(_));
        if draw_curves(tree, parent, state, clip, index, track, width, canvas_h, None, !bone) && !bone { return; }
    }
    for (i, &tick) in ticks.iter().enumerate() {
        let Some(value) = track.kind.sample_at_tick(f64::from(tick)) else { continue };
        let selected = is_selected && state.anim2d.selection.and_then(|key| key.tick) == Some(tick);
        let at = if selected { state.anim2d.dragged_tick.unwrap_or(tick) } else { tick };
        let x = tick_x(clip, at, width);
        if let TrackValue2D::SpriteFrame(frame) = value {
            let missing = state.anim2d.sprite_faults.contains_key(&me_scene::animation_2d::sprite_reference_2d(&frame));
            let end = tick_x(clip, ticks.get(i + 1).copied().unwrap_or(clip.duration_ticks), width);
            let span = if at == clip.duration_ticks { 30.0 } else { (end - x).max(5.0) };
            let id = format!("Tl2dStepKey_{index}_{tick}");
            let bg = if missing { hex(0x4A1C2B) } else if selected { hex(0x243347) } else { STEP };
            let key = block(tree, parent, &id, [x, 3.0, span, 18.0], bg);
            let style = tree.get(key).unwrap().style;
            tree.set_style(key, UiStyle { border_width: 1.0, border_color: if missing { MAGENTA } else if selected { CYAN } else { pk::INPUT_BORDER }, clip_children: true, ..style });
            if span >= 22.0 {
                if !missing && span >= 36.0 && let Some(id) = thumbnail_id(state, frame.sprite_guid, frame.sprite_slice_id) {
                    let thumbnail = tree.spawn(format!("{id}::Tl2dFrame_{index}_{tick}"), WidgetKind::ViewportSlot { view_id: id, title: String::new() },
                        UiStyle { absolute_pos: Some([2.0, 3.0]), width: Some(12.0), height: Some(12.0), ..Default::default() });
                    tree.add_child(key, thumbnail);
                }
                let label = if missing { format!("! Slice #{} Missing", frame.sprite_slice_id) } else { format!("#{}", frame.sprite_slice_id) };
                let label_box = block(tree, key, &format!("{id}::labelBox"), [if !missing && span >= 36.0 { 15.0 } else { 2.0 }, 2.0, span, 13.0], pk::CLEAR);
                text(tree, label_box, &format!("{id}::label"), &label, if missing { MAGENTA } else { pk::HI }, None);
            }
        } else {
            let id = match track.kind.property() {
                TrackProperty2D::BonePose2D(joint) => format!("Tl2dBoneKey_{}_{joint}_{tick}", track.slot),
                _ => format!("Tl2dDiamond_{index}_{tick}"),
            };
            let key = block(tree, parent, &id, [(x - 4.5).clamp(0.0, (width - 9.0).max(0.0)), 6.0, 9.0, 12.0], pk::CLEAR);
            let col = match value {
                TrackValue2D::Rgb([r, g, b]) => [tl::display(r), tl::display(g), tl::display(b), 1.0],
                TrackValue2D::Opacity(_) => pk::WARN,
                _ => pk::INFO,
            };
            for (i, length) in [1.0, 3.0, 5.0, 7.0, 9.0, 7.0, 5.0, 3.0, 1.0].into_iter().enumerate() {
                block(tree, key, &format!("{id}::pixel_{i}"), [(9.0 - length) * 0.5, 1.0 + i as f32, length, 1.0], col);
            }
            if selected { block(tree, key, &format!("{id}::selected"), [0.0, 11.0, 9.0, 1.0], CYAN); }
        }
    }
    if let Some(tick) = state.anim2d.dragged_tick && is_selected && ticks.contains(&tick)
        && state.anim2d.selection.and_then(|key| key.tick) != Some(tick)
    {
        let x = tick_x(clip, tick, width).min((width - 103.0).max(0.0));
        let tag = block(tree, parent, "Tl2dReplace::chip", [x, 2.0, 101.0, 20.0], hex(0x332718));
        text(tree, tag, "Tl2dReplace::label", &format!("Replace @ Tick {tick}"), pk::WARN, None);
    }
}

fn draw_ruler(tree: &mut UiTree, parent: UiNodeId, clip: &AnimationClip2D, width: f32, seconds: bool) {
    let groups = (width / 80.0).floor().clamp(1.0, 12.0) as u32;
    let desired = clip.duration_ticks.div_ceil(groups);
    let magnitude = 10_u32.pow(desired.max(1).ilog10().saturating_sub(1));
    let spacing = if clip.duration_ticks == 60 && width >= 240.0 { 15 } else { desired.div_ceil(magnitude * 5).max(1) * magnitude * 5 };
    for tick in (0..clip.duration_ticks).step_by(spacing as usize).chain(std::iter::once(clip.duration_ticks)) {
        let x = tick_x(clip, tick, width);
        let label_width = if seconds { 53.0 } else { 44.0 };
        if tick != clip.duration_ticks && tick != 0 && width - x < label_width { continue; }
        block(tree, parent, &format!("Timeline2dRuler::tick_{tick}"), [x, 17.0, 1.0, 9.0], pk::DIM);
        let label = if seconds { format!("{:.2}s", f64::from(tick) / f64::from(clip.ticks_per_second)) } else { tick.to_string() };
        let a = block(tree, parent, &format!("Timeline2dRuler::labelBox_{tick}"), [x.min((width - label_width).max(0.0)) + 2.0, 1.0, label_width, 16.0], pk::CLEAR);
        text(tree, a, &format!("Timeline2dRuler::label_{tick}"), &label, pk::MUTED, None);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_curves(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, clip: &AnimationClip2D, index: usize, track: &Track2D, width: f32, canvas_h: f32, group: Option<usize>, handles: bool) -> bool {
    let Some(plot) = curve::Plot::new(clip, track, width) else { return false };
    let channels = match group { Some(0) => 0..2, Some(1) => 2..3, Some(2) => 3..5, _ => 0..plot.axes };
    let ranges = std::array::from_fn::<_, 5, _>(|axis| if axis < plot.axes {
        curve::range(state, index, axis).unwrap_or_else(|| plot.range(track, axis))
    } else { [0.0, 1.0] });
    let axis_pixels = curve_tangents::axis_pixels_for_height(canvas_h);
    let pad_top = curve_tangents::pad_top_for_height(canvas_h);
    let y = |axis: usize, value: f32| {
        let [lo, hi] = ranges[axis];
        let scale = ((f64::from(value) - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
        pad_top + (1.0 - scale) * axis_pixels
    };
    let colors = [pk::AXIS_X, pk::AXIS_Y, pk::INFO, pk::AXIS_X, pk::AXIS_Y];
    let dx = width / (plot.points.len() - 1) as f32;
    for axis in channels.clone() {
        for (i, pair) in plot.points.windows(2).enumerate() {
            let x = dx * i as f32;
            let [a, b] = [y(axis, pair[0][axis]), y(axis, pair[1][axis])];
            block(tree, parent, &format!("Tl2dCurve::line_{axis}_{i}"), [x, a, dx, 1.0], colors[axis]);
            if (b - a).abs() > 0.5 { block(tree, parent, &format!("Tl2dCurve::joint_{axis}_{i}"), [x + dx, a.min(b), 1.0, (b - a).abs()], colors[axis]); }
        }
    }
    if !handles { return true; }
    let selected = curve::display_key(state).filter(|key| key.track == index).and_then(|key| key.tick);
    let labels = generic_props::axis_labels(track.kind.property());
    for tick in track.kind.key_ticks().into_iter().filter(|&tick| tick <= clip.duration_ticks) {
        let Some((v, _)) = track.sample_value_at_tick(f64::from(tick), clip.ticks_per_second).as_ref().and_then(curve::values) else { continue };
        let ys = std::array::from_fn::<_, 5, _>(|axis| y(axis, plot.key_value(axis, v[axis], tick, clip.duration_ticks)));
        let overlap = channels.clone().any(|a| channels.clone().any(|b| b > a && (ys[a] - ys[b]).abs() < 7.0));
        let spread = if overlap { 8.0 * channels.len().saturating_sub(1) as f32 } else { 0.0 };
        let left = (tick_x(clip, tick, width) - (7.0 + spread) * 0.5).clamp(0.0, (width - 7.0 - spread).max(0.0));
        for axis in channels.clone() {
            let x = left + if overlap { 8.0 * (axis - channels.start) as f32 } else { 0.0 };
            let active = selected == Some(tick) && state.anim2d.curve_axis == Some(axis);
            let id = format!("Tl2dCurveKey_{index}_{axis}_{tick}");
            let node = block(tree, parent, &id, [x, ys[axis] - 3.0, 7.0, 7.0], if active { CYAN } else { colors[axis] });
            tree.set_style(node, UiStyle { corner_radius: 3.5, border_width: if active { 2.0 } else { 1.0 }, border_color: pk::WHITE, ..tree.get(node).unwrap().style });
            tree.get_mut(node).unwrap().accessible_label = Some(format!("{} · Tick {tick} · {}", labels[axis], v[axis]));
        }
    }
    curve_tangents::draw_handles(tree, parent, state, clip, index, track, width, axis_pixels, canvas_h, &ranges, &channels, y);
    true
}

fn footer(tree: &mut UiTree, root: UiNodeId, state: &EditorState, clip: &AnimationClip2D, w: f32, y: f32, narrow: bool, read_only: bool) {
    let row = row(tree, root, "Tl2dKeyFooter", y, w);
    let Some(key) = curve::display_key(state) else { return };
    let Some(track) = clip.tracks.get(key.track) else { return };
    if let TrackProperty2D::BonePose2D(id) = track.kind.property() {
        if read_only { text(tree, row, "Tl2dKeyFooter::track", &format!("Slot {} · Bone #{id}", track.slot), pk::TEXT, None); return; }
        if let Some(tick) = key.tick && let Some(TrackValue2D::BonePose2D(pose)) = track.kind.sample_at_tick(f64::from(tick)) {
            let bottom = if narrow { self::row(tree, root, "Tl2dKeyFields", y + ROW, w) } else { row };
            bones::footer(tree, state, row, bottom, tick, pose, narrow);
        } else {
            text(tree, row, "Tl2dKeyFooter::track", &format!("Slot {} · Bone #{id}", track.slot), pk::TEXT, None);
            button(tree, state, row, "Btn_Tl2dAddKey", "+ Key", pk::INFO);
        }
        return;
    }
    text(tree, row, "Tl2dKeyFooter::track", &format!("Slot {} · {}", track.slot, generic_props::track_label(track.kind.property())), pk::TEXT, None);
    if read_only { return; }
    button(tree, state, row, "Btn_Tl2dAddKey", "+ Key", pk::INFO);
    if !is_step(track) { button(tree, state, row, "Btn_Tl2dInterp", &format!("{:?}", track.kind.interpolation()), pk::MUTED); }
    let Some(tick) = key.tick else { return };
    let edit = if narrow { self::row(tree, root, "Tl2dKeyFields", y + ROW, w) } else { row };
    text(tree, edit, "Tl2dKeyFooter::tick", &format!("Tick {tick}"), CYAN, None);
    let value = track.sample_value_at_tick(f64::from(tick), clip.ticks_per_second);
    if let TrackProperty2D::Generic(prop) = track.kind.property() && let Some(ref v) = value {
        generic_props::footer_fields(tree, state, edit, prop, v);
        return;
    }
    match value {
        Some(TrackValue2D::SpriteFrame(frame)) => {
            if state.anim2d.sprite_faults.contains_key(&me_scene::animation_2d::sprite_reference_2d(&frame)) {
                button(tree, state, edit, "Btn_Tl2dFixMissingSlice", "Reselect Valid Slice…", MAGENTA);
            } else { button(tree, state, edit, "Btn_Tl2dOpenSlicePicker", &format!("Slice #{} ▾", frame.sprite_slice_id), pk::TEXT); }
        }
        Some(TrackValue2D::Rgb(values)) => {
            let rgb = [tl::display(values[0]), tl::display(values[1]), tl::display(values[2]), 1.0];
            let swatch = button(tree, state, edit, "Btn_Tl2dRgb", "RGB", pk::WHITE);
            tree.set_style(swatch, UiStyle { fill_color: rgb, text_color: if rgb[0] + rgb[1] + rgb[2] > 1.6 { pk::TITLE } else { pk::WHITE }, ..tree.get(swatch).unwrap().style });
            value_fields(tree, state, edit, ["R", "G", "B"], values);
        }
        Some(TrackValue2D::Opacity(value)) => value_fields(tree, state, edit, ["Opacity"], [value]),
        Some(TrackValue2D::ImageFillAmount(value)) => value_fields(tree, state, edit, ["Fill Amount"], [value]),
        Some(TrackValue2D::LocalTranslation(values)) => value_fields(tree, state, edit, ["X", "Y", "Z"], values),
        Some(TrackValue2D::AnchoredPosition(values)) => value_fields(tree, state, edit, ["X", "Y"], values),
        _ => {}
    }
}

fn value_fields<const N: usize>(tree: &mut UiTree, state: &EditorState, edit: UiNodeId, names: [&str; N], values: [f32; N]) {
    for (index, (name, value)) in names.into_iter().zip(values).enumerate() {
        text(tree, edit, &format!("Tl2dKeyFooter::axis_{index}"), name, pk::MUTED, None);
        field(tree, state, edit, &format!("Input_Tl2dValue_{index}"), 42.0, &format!("{value:.3}"));
    }
}

fn is_step(track: &Track2D) -> bool { matches!(track.kind.property(), TrackProperty2D::SpriteFrame | TrackProperty2D::ImageFrame) }

fn tick_x(clip: &AnimationClip2D, tick: u32, width: f32) -> f32 { (tick.min(clip.duration_ticks) as f32 / clip.duration_ticks as f32 * width).min(width - 1.5) }

fn cursor(tree: &mut UiTree, parent: UiNodeId, x: f32, h: f32) {
    block(tree, parent, "Timeline2dPlayhead::line", [x, 0.0, 1.5, h], with_alpha(CYAN, 0.82));
}

pub(crate) fn attach_banner(tree: &mut UiTree, root: UiNodeId, state: &EditorState) {
    let Some(preview) = state.anim2d.preview else { return };
    let Some(clip) = state.anim2d.documents.get(&preview.guid).map(|doc| &doc.value) else { return };
    for (view, id) in [("scene_view", "Btn_Tl2dExitPreview"), ("game_view", "Btn_Tl2dExitPreviewGame")] {
        let Some(rect) = crate::workspace::find_rect(tree, view) else { continue };
        let x = rect.x + 5.0;
        let mut y = rect.y + 5.0;
        let mut right = rect.x + rect.width - 5.0;
        if view == "scene_view" {
            let mut occupied: Vec<_> = tree.iter().filter(|(_, node)| {
                let name = node.name.as_str();
                matches!(name, "SceneToolsOverlay" | "SceneViewOverlay" | "scene_view::layout::position_hint_bar")
                    || name.starts_with("scene_view::canvas::")
                    || name.strip_prefix("scene_view::layout::").is_some_and(|id| id.parse::<u64>().is_ok())
            }).map(|(_, node)| node.computed_rect).collect();
            occupied.sort_unstable_by(|a, b| a.y.total_cmp(&b.y));
            for block in occupied {
                let bottom = block.y + block.height;
                if y < bottom && y + 26.0 > block.y && x < block.x + block.width && x + 355.0 > block.x {
                    y = (bottom + 5.0).min((rect.y + rect.height - 26.0).max(y));
                }
            }
            if let Some(gizmo) = crate::workspace::find_rect(tree, "OrientationGizmo")
                && y < gizmo.y + gizmo.height && y + 26.0 > gizmo.y { right = right.min(gizmo.x - 5.0); }
        }
        let width = right - x;
        let rich = width >= 355.0;
        let text_value = if rich { format!("TIMELINE 2D PREVIEW · Tick {} / {} ({})", preview.tick, clip.duration_ticks, if preview.playing { "Playing" } else { "Paused" }) }
            else { format!("2D Preview · T{}", preview.tick) };
        let banner = row(tree, root, &format!("Anim2dPreviewBanner_{view}"), y, width.min(if rich { 355.0 } else { 235.0 }));
        tree.set_style(banner, UiStyle { absolute_pos: Some([x, y]), fill_color: hex(0x142E38), overlay: true, ..tree.get(banner).unwrap().style });
        let label = kit::text_grow(tree, "Anim2dPreviewBanner::label", &text_value, 11.0, CYAN, FontKind::Sans);
        tree.add_child(banner, label);
        events_ui::preview_badge(tree, banner, state, clip, width);
        button(tree, state, banner, id, "Exit Preview", CYAN);
    }
}

fn panel(tree: &mut UiTree, id: &str, w: f32, h: f32, color: [f32; 4]) -> UiNodeId {
    tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), fill_color: color, corner_radius: 0.0,
        clip_children: true, flex_shrink: 0.0, direction: FlexDir::Column, ..Default::default() })
}

pub(crate) fn block(tree: &mut UiTree, parent: UiNodeId, id: &str, [x, y, width, height]: [f32; 4], color: [f32; 4]) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(width), height: Some(height),
        fill_color: color, corner_radius: 0.0, ..Default::default() });
    tree.add_child(parent, node);
    node
}

pub(crate) fn bar(tree: &mut UiTree, parent: UiNodeId, id: &str, y: f32, w: f32) -> UiNodeId {
    let row = kit::row(tree, id, ROW, 3.0, [4.0, 4.0]);
    tree.set_style(row, UiStyle { absolute_pos: Some([0.0, y]), width: Some(w), ..tree.get(row).unwrap().style });
    tree.add_child(parent, row);
    row
}

fn row(tree: &mut UiTree, parent: UiNodeId, id: &str, y: f32, w: f32) -> UiNodeId {
    let row = bar(tree, parent, id, y, w);
    tree.set_style(row, UiStyle { height: Some(26.0), fill_color: pk::SIDE, ..tree.get(row).unwrap().style });
    row
}

pub(crate) fn text(tree: &mut UiTree, parent: UiNodeId, id: &str, name: &str, color: [f32; 4], width: Option<f32>) {
    let node = kit::text(tree, id, name, 11.0, color, FontKind::Sans, width);
    tree.add_child(parent, node);
}
