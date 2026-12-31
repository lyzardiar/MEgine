//! Timeline commands, focused input and stable slot/asset picking.
use super::*;
use crate::{menu_engine::{MenuEntry, item, item_ex, submenu}, state::{FocusedInput, OpenMenu}};
use me_anim::{CurveInterpMode, anim2d::{ControllerRef, SpriteFrameRef, Track2D, TrackKind2D, WrapMode2D}};
use me_scene::animation_2d::RuntimeAnimationTarget2D;
use me_ui::{UiRect, UiTree};
use winit::keyboard::KeyCode;
use crate::timeline_2d_bones as bones;

pub(crate) fn open_picker(state: &mut EditorState, anchor: &str, owner: Option<Entity>) {
    state.canvas_picker = Some(anchor.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
    state.anim2d.picker_owner = owner;
    state.script_ui.event_binding_slot = None;
}

pub(crate) fn set_slot(state: &mut EditorState, app: &mut App, owner: Entity, slot: u32, target: Option<Entity>) {
    if slot == 0 || target.is_some_and(|e| app.world.get::<me_scene::SceneName>(e).is_none()) { return; }
    edit_player(state, app, owner, "Edit Animation 2D Target", |player| player.set_binding(slot, target.map(RuntimeAnimationTarget2D::bind)));
}

pub(crate) fn drop_entity(state: &mut EditorState, app: &mut App, hit: &str, entity: Entity) -> bool {
    let slot = hit.strip_prefix("Slot_Anim2dBind_").or_else(|| hit.strip_prefix("Tl2dSlot_")).and_then(|slot| slot.parse().ok());
    let owner = if hit.starts_with("Tl2dSlot_") { state.anim2d.owner } else { state.inspected_entity() };
    if let Some((slot, owner)) = slot.zip(owner) { set_slot(state, app, owner, slot, Some(entity)); return true; }
    false
}

pub(crate) fn drop_motion(state: &mut EditorState, app: &mut App, hit: &str, path: &Path) -> bool {
    match hit {
        "Slot_AnimStateMotion2D" if is_clip(path) => {
            if let Some(reference) = clip_reference(state, path) { crate::inspector_anim2d::set_motion(state, Some(reference)); }
        }
        "Slot_Anim2dClip" | "Slot_Anim2dController" => {
            let Some(owner) = state.inspected_entity() else { return true };
            if let Some(meta) = crate::canvas_preview::asset_meta(path) {
                let relative = state.rel_path(path);
                match (hit, meta.importer) {
                    ("Slot_Anim2dClip", ImporterKind::Animation2DClip) => { edit_player(state, app, owner, "Assign Animation 2D Clip", |p| p.driver = AnimationDriver2D::Timeline(ClipRef { guid: meta.guid, path: relative })); }
                    ("Slot_Anim2dController", ImporterKind::AnimatorController) => { edit_player(state, app, owner, "Assign Animator Controller", |p| p.driver = AnimationDriver2D::Animator(ControllerRef { guid: meta.guid, path: relative })); }
                    _ => {}
                }
            }
        }
        _ => return false,
    }
    true
}

pub(super) fn slots(state: &EditorState, world: &World) -> std::collections::BTreeSet<u32> {
    let mut slots = std::collections::BTreeSet::from([0]);
    if let Some(clip) = clip(state) {
        slots.extend(clip.tracks.iter().map(|track| track.slot));
        slots.extend(clip.events.iter().map(|event| event.slot));
    }
    if let Some(player) = state.anim2d.owner.and_then(|e| world.get::<AnimationPlayer2D>(e)) { slots.extend(player.bindings().keys().copied()); }
    slots
}

pub(crate) fn pick_entries(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<MenuEntry>> {
    if let Some(entries) = crate::animator_override_layers::picker(state, app, anchor) { return Some(entries); }
    if let Some(entries) = crate::inspector_anim2d::blend::picker(state, app, anchor) { return Some(entries); }
    if let Some(entries) = bones::rebind_menu(state, app, anchor) { return Some(entries); }
    let entries_for = |slot| {
        let mut entries: Vec<_> = PROPERTIES.iter().enumerate().map(|(kind, property)| {
        let exists = clip(state).is_some_and(|clip| clip.tracks.iter().any(|track| track.slot == slot && track.kind.property() == *property));
        item_ex(format!("Anim2dAddTrack_{slot}_{kind}"), None, format!("{property:?}"), if exists { "✓ Added" } else { "" }, !exists, false)
        }).collect();
        entries.extend(bones::add_menu(state, &app.world, slot));
        entries.push(generic_props::add_menu(state, &app.world, slot));
        entries
    };
    if let Some(slot) = anchor.strip_prefix("Btn_Tl2dSlotTrack_").and_then(|slot| slot.parse().ok()) { return Some(entries_for(slot)); }
    if let Some(entries) = events::pick_entries(state, app, anchor) { return Some(entries); }
    let entries = match anchor {
        "Btn_Tl2dAddTrack" => return Some(slots(state, &app.world).into_iter().map(|slot| {
            submenu(format!("Tl2dAddTrackSlot_{slot}"), None, format!("Slot {slot}"), entries_for(slot))
        }).collect()),
        "Seg_Anim2dDriver" => return Some([("None", "Unassigned"), ("Clip", "Timeline Clip"), ("Controller", "Animator Controller")]
            .map(|(key, label)| item(format!("Anim2dDriver_{key}"), None, label, "")).into()),
        "Slot_Anim2dClip" | "Slot_Anim2dController" | "Slot_AnimStateMotion2D" => {
            let suffix = if anchor == "Slot_Anim2dController" { ".controller.ron" } else { ".anim2d.ron" };
            let mut choices = vec![item(format!("Anim2dMotion_{anchor}_none"), None, if anchor == "Slot_AnimStateMotion2D" { "Empty Pose" } else { "Unassigned" }, "")];
            choices.extend(state.asset_index.iter().enumerate().filter(|(_, e)| !e.is_dir && e.name.ends_with(suffix))
                .map(|(i, e)| item(format!("Anim2dMotion_{anchor}_{i}@{}", state.asset_index_revision), None, &e.name, "")));
            choices
        }
        "Tl2dSourcePick" => state.asset_index.iter().enumerate().filter_map(|(i, asset)| {
            if asset.is_dir || !crate::canvas_ops::image_asset(&asset.path) || !asset.name.to_lowercase().contains(&state.anim2d.source_filter.to_lowercase()) { return None; }
            crate::canvas_preview::asset_meta(&asset.path).filter(|meta| meta.importer == ImporterKind::Sprite)?;
            Some(item(format!("Anim2dSpriteSource_{i}@{}", state.asset_index_revision), None, &asset.name, ""))
        }).collect(),
        _ if binding_anchor(anchor) || event_binding_slot(state, anchor).is_some() => {
            let slot = pick_slot(state, app, anchor)?;
            let mut rows: Vec<_> = app.world.iter_entities().filter_map(|entity| {
                let name = entity.get::<me_scene::SceneName>()?;
                if anchor.starts_with("Btn_Tl2dRebindChild_") && (entity.contains::<me_scene::UiCanvas>() || crate::canvas_ops::canvas_ancestor(&app.world, entity.id()).is_none()) { return None; }
                Some((name.0.as_str(), entity.id()))
            }).collect();
            rows.sort_unstable_by_key(|&(name, entity)| (name, entity.to_bits()));
            rows.into_iter().map(|(name, entity)| item(format!("Anim2dBind_{slot}_{}", entity.to_bits()), None, name, "")).collect()
        }
        _ => return None,
    };
    Some(paginate(state, entries))
}

pub(super) fn paginate(state: &EditorState, entries: Vec<MenuEntry>) -> Vec<MenuEntry> { paginate_by(state, entries, 13) }

pub(crate) fn paginate_by(state: &EditorState, entries: Vec<MenuEntry>, count: usize) -> Vec<MenuEntry> {
    let page = state.canvas_picker_page.min(entries.len().saturating_sub(1) / count);
    let next = entries.len() > (page + 1) * count;
    let mut entries: Vec<_> = entries.into_iter().skip(page * count).take(count).collect();
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if next { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    entries
}

fn binding_anchor(anchor: &str) -> bool {
    matches!(anchor, "Btn_Anim2dAddSlot" | "Btn_Tl2dEventBindSlot" | "Btn_Tl2dEventRebindSlot" | "Anim2dEventNewSlot")
        || ["Slot_Anim2dBind_", "Btn_Anim2dEventBind_", "Btn_Tl2dRebindSlot_", "Btn_Tl2dPickUnbound_", "Btn_Tl2dRebindChild_"].iter().any(|prefix| anchor.starts_with(prefix))
}

fn event_binding_slot(state: &EditorState, anchor: &str) -> Option<u32> {
    state.script_ui.event_binding_slot.filter(|_| state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(anchor))
}

fn pick_slot(state: &EditorState, app: &App, anchor: &str) -> Option<u32> {
    if let Some(slot) = event_binding_slot(state, anchor) { return Some(slot); }
    if anchor == "Btn_Anim2dAddSlot" {
        let player = app.world.get::<AnimationPlayer2D>(state.anim2d.picker_owner?)?;
        return (1..).find(|slot| !player.bindings().contains_key(slot));
    }
    anchor.rsplit_once('_')?.1.parse::<u32>().ok().filter(|&slot| slot != 0)
}

pub(crate) fn source_path(state: &EditorState) -> Option<&Path> {
    let guid = state.anim2d.slice_source?;
    if let Some((path, _)) = state.project_sprite_sources.iter().find(|(_, source)| source.guid == guid) { return Some(path); }
    state.asset_index.iter().find(|entry| !entry.is_dir && crate::canvas_ops::image_asset(&entry.path)
        && crate::canvas_preview::asset_meta(&entry.path).is_some_and(|meta| meta.guid == guid)).map(|entry| entry.path.as_path())
}

fn add_key(state: &mut EditorState, app: &App, anchor: &str) {
    let Some(selected) = state.anim2d.selection else { bones::key_selected_joint(state, &app.world); return };
    let Some(track) = clip(state).and_then(|clip| clip.tracks.get(selected.track)) else { return };
    let tick = state.anim2d.cursor;
    let target = state.anim2d.owner.and_then(|owner| slot_target(&app.world, owner, track.slot));
    let author = target.and_then(|e| super::author_value(&app.world, e, track.kind.property()));
    let sampled = clip(state).and_then(|c| track.sample_value_at_tick(f64::from(tick), c.ticks_per_second));
    if let TrackProperty2D::BonePose2D(id) = track.kind.property() {
        if let Some(joint) = bones::joint(state, &app.world, track.slot, id) {
            state.anim2d.write_key(selected.track, tick, sampled.unwrap_or(TrackValue2D::BonePose2D(joint.bind_pose)));
        }
        return;
    }
    if matches!(track.kind.property(), TrackProperty2D::SpriteFrame | TrackProperty2D::ImageFrame) {
        state.anim2d.selection = Some(KeySelection { track: selected.track, tick: Some(tick) });
        state.anim2d.slice_source = sampled.or(author).and_then(|value| match value { TrackValue2D::SpriteFrame(frame) => Some(frame.sprite_guid), _ => None });
        state.anim2d.slice_filter.clear();
        state.anim2d.source_filter.clear();
        state.anim2d.slice_page = 0;
        state.anim2d.slice_picker_anchor = Some(anchor.to_owned());
    } else if let Some(value) = author.or(sampled) { state.anim2d.write_key(selected.track, tick, value); }
}

fn append_slices(state: &mut EditorState) {
    let Some((track, tick)) = state.anim2d.selected_key() else { return };
    let Some(path) = source_path(state) else { return };
    let Some(meta) = crate::canvas_preview::asset_meta(path) else { return };
    let relative = state.rel_path(path);
    let interval = state.anim2d.step_interval();
    let Some(last) = interval.checked_mul(meta.sprite.slices.len().saturating_sub(1) as u32).and_then(|n| n.checked_add(tick)) else { return };
    let Some(duration) = clip(state).filter(|clip| last <= clip.ticks_per_second * 3600).map(|clip| clip.duration_ticks) else {
        state.log("WARN", "The sequence exceeds the Clip duration limit");
        return;
    };
    if meta.sprite.slices.is_empty() { return; }
    state.anim2d.edit(|clip| {
        clip.duration_ticks = clip.duration_ticks.max(last);
        for (index, slice) in meta.sprite.slices.iter().enumerate() {
            clip.tracks[track].kind.upsert_key(tick + index as u32 * interval, TrackValue2D::SpriteFrame(SpriteFrameRef {
                sprite_guid: meta.guid, sprite_path: relative.clone(), sprite_slice_id: slice.id,
            }));
        }
    });
    if last > duration { state.log("INFO", format!("Animation 2D Clip extended to {last} ticks")); }
    state.anim2d.seek(tick);
    state.anim2d.slice_picker_anchor = None;
}

fn indexed_asset<'a>(state: &'a EditorState, address: &str) -> Option<&'a Path> {
    let (index, revision) = address.split_once('@')?;
    if revision.parse::<u64>().ok()? != state.asset_index_revision { return None; }
    let asset = state.asset_index.get(index.parse::<usize>().ok()?)?;
    (!asset.is_dir && asset.path.is_file()).then_some(asset.path.as_path())
}

fn choice(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if generic_props::choice(name, state) { return true; }
    if let Some((slot, kind)) = parse_pair(name, "Anim2dAddTrack_") {
        let Some(&property) = PROPERTIES.get(kind as usize) else { return true };
        let mut selected = None;
        state.anim2d.edit(|clip| {
            if clip.tracks.iter().all(|t| t.slot != slot as u32 || t.kind.property() != property) {
                selected = Some(clip.tracks.len());
                clip.tracks.push(Track2D::new(slot as u32, property.empty_kind()));
            }
        });
        if let Some(track) = selected { state.anim2d.clear_events(); state.anim2d.selection = Some(KeySelection { track, tick: None }); }
    } else if let Some((slot, bits)) = parse_pair(name, "Anim2dBind_") {
        if let Some(owner) = state.anim2d.picker_owner { set_slot(state, app, owner, slot as u32, Some(Entity::from_bits(bits))); }
    } else if let Some((anchor, index)) = name.strip_prefix("Anim2dMotion_").and_then(|rest| rest.rsplit_once('_')) {
        let importer = match anchor {
            "Slot_Anim2dClip" | "Slot_AnimStateMotion2D" => ImporterKind::Animation2DClip,
            "Slot_Anim2dController" => ImporterKind::AnimatorController,
            _ => return true,
        };
        if index == "none" {
            if anchor == "Slot_AnimStateMotion2D" { crate::inspector_anim2d::set_motion(state, None); }
            else if let Some(owner) = state.anim2d.picker_owner { edit_player(state, app, owner, "Clear Animation 2D Motion", |p| p.driver = AnimationDriver2D::Unassigned); }
            return true;
        }
        let Some(path) = indexed_asset(state, index) else { return true };
        let Some(meta) = crate::canvas_preview::asset_meta(path).filter(|meta| meta.importer == importer) else { return true };
        let relative = state.rel_path(path);
        if anchor == "Slot_AnimStateMotion2D" {
            crate::inspector_anim2d::set_motion(state, Some(ClipRef { guid: meta.guid, path: relative }));
        } else if let Some(owner) = state.anim2d.picker_owner {
            let driver = if importer == ImporterKind::AnimatorController {
                AnimationDriver2D::Animator(ControllerRef { guid: meta.guid, path: relative })
            } else {
                AnimationDriver2D::Timeline(ClipRef { guid: meta.guid, path: relative })
            };
            edit_player(state, app, owner, "Assign Animation 2D Motion", |p| p.driver = driver);
        }
    } else if let Some(address) = name.strip_prefix("Anim2dSpriteSource_") {
        let Some(meta) = indexed_asset(state, address).filter(|path| crate::canvas_ops::image_asset(path))
            .and_then(crate::canvas_preview::asset_meta).filter(|meta| meta.importer == ImporterKind::Sprite) else { return true };
        state.anim2d.slice_source = Some(meta.guid);
        state.anim2d.slice_filter.clear();
        state.anim2d.slice_page = 0;
    } else if let Some(id) = name.strip_prefix("Tl2dPickSlice_").and_then(|v| v.parse::<u32>().ok()) {
        if let Some((track, tick)) = state.anim2d.selected_key() && let Some(path) = source_path(state)
            && let Some(meta) = crate::canvas_preview::asset_meta(path)
            && (id == 0 || meta.sprite.slices.iter().any(|slice| slice.id == id))
        {
            let value = SpriteFrameRef { sprite_guid: meta.guid, sprite_path: state.rel_path(path), sprite_slice_id: id };
            state.anim2d.write_key(track, tick, TrackValue2D::SpriteFrame(value));
            state.anim2d.slice_picker_anchor = None;
        }
    } else { return false; }
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if crate::timeline_panel::preview::group_command(name, state, app) { return true; }
    if events::has_field_focus(state) && !state.is_playing
        && (name.contains("Tl2d") || name.starts_with("Anim2dEvent")) { events::finish_input(state); }
    if name == "Btn_Tl2dLegacy" { state.anim2d.legacy = true; state.anim2d.exit_preview(); return true; }
    if name == "Btn_Tl2dMode" { state.anim2d.legacy = false; return true; }
    if let Some(bits) = name.strip_prefix("Btn_Tl2dSelectWinner_").and_then(|bits| bits.parse().ok()) {
        state.select_entity(Some(Entity::from_bits(bits)), app);
        return true;
    }
    if state.is_playing { return false; }
    if events::command(name, state, app) || curve_tangents::command(name, state) || bones::command(name, state, app) || choice(name, state, app) { return true; }
    let owner = state.inspected_entity();
    let timeline_owner = state.anim2d.owner;
    match name {
        "ProjCreate_Anim2dClip" | "Btn_Tl2dCreateClip" => if let Err(e) = create_clip(state, app, name == "Btn_Tl2dCreateClip") { state.log("ERR", e); },
        "AddComp_AnimationPlayer2D" => {
            let target = if state.open_menu == OpenMenu::Component { state.selected } else { owner };
            if let Some(entity) = target && crate::inspector_actions::components::blocked(state, app, entity).is_empty()
                && app.world.get::<AnimationPlayer2D>(entity).is_none() {
                edit_player(state, app, entity, "Add Animation Player 2D", |_| {});
            }
        }
        "Fold_AnimPlayer2D" => if !state.canvas_fields_folded.remove(name) { state.canvas_fields_folded.insert("Fold_AnimPlayer2D"); },
        "Chk_Anim2dEnabled" | "Chk_Anim2dPlayOnAwake" => if let Some(owner) = owner {
            edit_player(state, app, owner, "Edit Animation Player 2D", |p| if name == "Chk_Anim2dEnabled" { p.enabled = !p.enabled; } else { p.play_on_awake = !p.play_on_awake; });
        },
        "Seg_Anim2dDriver" | "Slot_Anim2dClip" | "Slot_Anim2dController" | "Slot_AnimStateMotion2D" |
        "Btn_Tl2dAddTrack" | "Tl2dSourcePick" => open_picker(state, name, if name == "Btn_Tl2dAddTrack" { timeline_owner } else { owner }),
        "Anim2dDriver_Clip" => open_picker(state, "Slot_Anim2dClip", state.anim2d.picker_owner),
        "Anim2dDriver_Controller" => open_picker(state, "Slot_Anim2dController", state.anim2d.picker_owner),
        "Anim2dDriver_None" => if let Some(owner) = state.anim2d.picker_owner { edit_player(state, app, owner, "Clear Animation 2D Driver", |p| p.driver = AnimationDriver2D::Unassigned); },
        "Btn_Anim2dOpenClip" => { sync(state, app); state.open_dock_panel("timeline", "Timeline", &["project", "console"]); }
        "Btn_Anim2dOpenController" => { state.animator2d.entity_graph = None; sync(state, app); state.open_dock_panel("animator", "Animator", &["scene_view"]); }
        "Btn_Tl2dTogglePreview" => if state.anim2d.preview.is_some() { state.anim2d.exit_preview(); } else { state.anim2d.seek(state.anim2d.cursor); },
        "Btn_Tl2dExitPreview" | "Btn_Tl2dExitPreviewGame" => state.anim2d.exit_preview(),
        "Btn_Tl2dPlay" => {
            let playing = state.anim2d.preview.is_some_and(|p| p.playing);
            if !playing && clip(state).is_some_and(|clip| state.anim2d.cursor >= clip.duration_ticks) { state.anim2d.seek(0); }
            else if state.anim2d.preview.is_none() { state.anim2d.seek(state.anim2d.cursor); }
            if let Some(p) = &mut state.anim2d.preview { p.playing = !playing; }
        }
        "Btn_Tl2dBack" => state.anim2d.seek(state.anim2d.cursor.saturating_sub(1)),
        "Btn_Tl2dNext" => state.anim2d.seek(state.anim2d.cursor.saturating_add(1)),
        "Btn_Tl2dAutoKey" => { if state.anim2d.preview.is_none() { state.anim2d.seek(state.anim2d.cursor); } state.anim2d.auto_key = !state.anim2d.auto_key; }
        "Btn_Tl2dAddKey" | "Btn_Tl2dAddKeyTop" | "Btn_Tl2dOpenSlicePicker" | "Btn_Tl2dFixMissingSlice" => add_key(state, app, name),
        "Btn_Tl2dRgb" => { state.color_target = Some(crate::state::ColorTarget::Timeline2dRgb); state.open_menu = OpenMenu::ColorPicker; }
        "Btn_Tl2dCloseSlicePicker" => state.anim2d.slice_picker_anchor = None,
        "Btn_Tl2dSlicePrev" => state.anim2d.slice_page = state.anim2d.slice_page.saturating_sub(1),
        "Btn_Tl2dSliceNext" => state.anim2d.slice_page += 1,
        "Btn_Tl2dBatchAppendSlices" => append_slices(state),
        "Btn_Tl2dSave" => if let Err(error) = save_clip(state) { state.log("ERR", error); },
        "Btn_Tl2dView" => state.anim2d.curves = !state.anim2d.curves,
        "Btn_Tl2dUnits" => state.anim2d.seconds = !state.anim2d.seconds,
        "Seg_Tl2dWrapMode" => state.anim2d.edit(|clip| clip.wrap_mode = if clip.wrap_mode == WrapMode2D::Loop { WrapMode2D::Once } else { WrapMode2D::Loop }),
        "Btn_Tl2dCancelDuration" => state.anim2d.pending_duration = None,
        "Btn_Tl2dClampDuration" => if let Some(value) = state.anim2d.pending_duration.take() {
            events::clamp_duration(state, value);
        },
        "Btn_Tl2dInterp" => if let Some(key) = state.anim2d.selection {
            state.anim2d.edit(|clip| if let Some(track) = clip.tracks.get_mut(key.track) { cycle_interpolation(&mut track.kind); });
        },
        _ if name.starts_with("Tl2dBoneMore_") || name.starts_with("Btn_Tl2dRebindJoint_") => open_picker(state, name, timeline_owner),
        _ if name.starts_with("Btn_Tl2dSlotTrack_") => open_picker(state, name, timeline_owner),
        _ if binding_anchor(name) && name != "Btn_Tl2dEventBindSlot" => open_picker(state, name, if name.starts_with("Btn_Tl2d") { timeline_owner } else { owner }),
        _ if name.starts_with("Btn_Anim2dClearSlot_") || name.starts_with("Btn_Tl2dClearSlot_") => {
            if let Some(slot) = name.rsplit_once('_').and_then(|(_, s)| s.parse().ok())
                && let Some(owner) = if name.starts_with("Btn_Tl2d") { timeline_owner } else { owner } { set_slot(state, app, owner, slot, None); }
        }
        _ if name.starts_with("Tl2dTrack_") => if let Some(track) = name.rsplit_once('_').and_then(|(_, s)| s.parse().ok()) { state.anim2d.clear_events(); state.anim2d.selection = Some(KeySelection { track, tick: None }); },
        _ if name.starts_with("Btn_Tl2dAddMissingComp_") => if let Some(index) = name.rsplit_once('_').and_then(|(_, s)| s.parse().ok()) { super::add_missing_component(state, app, index); },
        _ if name.starts_with("Input_Tl2d") || name == "Input_Anim2dSpeed" => {
            if let Some(value) = field_value(state, app, name) {
                focus_field(state, name, value);
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn focus_field(state: &mut EditorState, name: &str, value: String) {
    state.focused_input = FocusedInput::InspectorCanvas;
    state.numeric_field = Some(name.into());
    state.numeric_draft = value;
    state.canvas_replace_draft = true;
}

fn cycle_interpolation(track: &mut TrackKind2D) {
    if generic_props::cycle_interpolation(track) { return; }
    use TrackKind2D::*;
    let mode = match track {
        SpriteRgb { interpolation, .. } | ImageRgb { interpolation, .. } | TextRgb { interpolation, .. } |
        SpriteOpacity { interpolation, .. } | ImageOpacity { interpolation, .. } | TextOpacity { interpolation, .. } |
        AnchoredPosition { interpolation, .. } | LocalTranslation { interpolation, .. } | ImageFillAmount { interpolation, .. } => interpolation,
        _ => return,
    };
    *mode = match mode { CurveInterpMode::Stepped => CurveInterpMode::Linear, CurveInterpMode::Linear => CurveInterpMode::Smooth, CurveInterpMode::Smooth => CurveInterpMode::Stepped };
}

pub(crate) fn field_value(state: &EditorState, app: &App, field: &str) -> Option<String> {
    if let Some(value) = events::field_value(state, field).or_else(|| curve_tangents::field_value(state, field)) { return Some(value); }
    Some(match field {
        "Input_Tl2dBoneTick" => state.anim2d.selected_key()?.1.to_string(),
        "Input_Anim2dSpeed" => app.world.get::<AnimationPlayer2D>(state.inspected_entity()?)?.speed.to_string(),
        "Input_Tl2dTps" => clip(state)?.ticks_per_second.to_string(),
        "Input_Tl2dDurationTicks" => clip(state)?.duration_ticks.to_string(),
        "Input_Tl2dInterval" => state.anim2d.step_interval().to_string(),
        "Input_Tl2dSliceFilter" => state.anim2d.slice_filter.clone(),
        "Input_Tl2dSourceFilter" => state.anim2d.source_filter.clone(),
        _ => {
            let (track, tick) = state.anim2d.selected_key()?;
            let index: usize = bones::value_field(field).or_else(|| field.strip_prefix("Input_Tl2dValue_")?.parse().ok())?;
            let active_clip = clip(state)?;
            let value = active_clip.tracks.get(track)?.sample_value_at_tick(f64::from(tick), active_clip.ticks_per_second)?;
            if let Some(v) = generic_props::value_channel(&value, index) { return Some(v.to_string()); }
            match value {
                TrackValue2D::Rgb(v) => v.get(index)?.to_string(),
                TrackValue2D::Opacity(v) => v.to_string(),
                TrackValue2D::ImageFillAmount(v) if index == 0 => v.to_string(),
                TrackValue2D::LocalTranslation(v) => v.get(index)?.to_string(),
                TrackValue2D::AnchoredPosition(v) => v.get(index)?.to_string(),
                TrackValue2D::BonePose2D(v) => crate::inspector_skin2d::pose_values(v).get(index)?.to_string(),
                _ => return None,
            }
        }
    })
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if !field.starts_with("Input_Tl2d") && field != "Input_Anim2dSpeed" { return false; }
    if events::commit_field(state, field) || curve_tangents::commit_field(state, field) { return true; }
    let input = state.numeric_draft.trim().to_owned();
    let integer = input.parse::<u32>().ok();
    let number = input.parse::<f32>().ok().filter(|number| number.is_finite());
    if state.is_playing || (field.starts_with("Input_Tl2d") && state.anim2d.read_only) { return true; }
    match field {
        "Input_Tl2dBoneTick" => if let Some((track, old)) = state.anim2d.selected_key()
            && let Some(tick) = integer.filter(|&t| clip(state).is_some_and(|c| t <= c.duration_ticks)) {
            state.anim2d.edit(|clip| if let Some(track) = clip.tracks.get_mut(track) { track.move_key(old, tick); });
            state.anim2d.selection = Some(KeySelection { track, tick: Some(tick) });
            state.anim2d.seek(tick);
        },
        "Input_Anim2dSpeed" => if let Some((owner, value)) = state.inspected_entity().zip(number) { edit_player(state, app, owner, "Set Animation 2D Speed", |p| p.speed = value.clamp(0.0, 16.0)); },
        "Input_Tl2dTps" => if let Some(value) = integer.filter(|v| (1..=240).contains(v)) {
            state.anim2d.edit(|clip| if clip.duration_ticks <= value * 3600 { clip.ticks_per_second = value; });
        },
        "Input_Tl2dDurationTicks" => if let Some(value) = integer.filter(|&v| clip(state).is_some_and(|clip| (1..=clip.ticks_per_second * 3600).contains(&v))) {
            if clip(state).is_some_and(|clip| clip.events.last().is_some_and(|event| event.tick > value) || clip.tracks.iter().any(|t| t.kind.key_ticks().last().is_some_and(|&last| last > value))) {
                state.anim2d.pending_duration = Some(value);
            } else {
                state.anim2d.pending_duration = None;
                state.anim2d.edit(|clip| clip.duration_ticks = value);
                if state.anim2d.cursor > value { state.anim2d.seek(value); }
            }
        },
        "Input_Tl2dInterval" => if let Some(n) = integer { state.anim2d.interval = Some(n.clamp(1, 864_000)); },
        "Input_Tl2dSliceFilter" => { state.anim2d.slice_filter = input; state.anim2d.slice_page = 0; }
        "Input_Tl2dSourceFilter" => state.anim2d.source_filter = input,
        _ => if let Some((track, tick)) = state.anim2d.selected_key() && let Some((index, number)) = bones::value_field(field).or_else(|| field.strip_prefix("Input_Tl2dValue_")?.parse::<usize>().ok()).zip(number)
            && let Some((property, mut value)) = clip(state).and_then(|c| c.tracks.get(track).and_then(|t| Some((t.kind.property(), t.sample_value_at_tick(f64::from(tick), c.ticks_per_second)?)))) {
            if matches!(value, TrackValue2D::ImageFillAmount(_)) && !(0.0..=1.0).contains(&number) { return true; }
            if !curve::set_value(property, &mut value, index, number) { return true; }
            state.anim2d.write_key(track, tick, value);
        },
    }
    true
}

pub(crate) fn key(code: KeyCode, control: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.focus_panel == FocusPanel::Scene && code == KeyCode::KeyK && !control && state.skin2d.bone.is_some() {
        return bones::key_selected_joint(state, &app.world);
    }
    if state.focus_panel != FocusPanel::Timeline || !uses_panel(state, app) { return false; }
    if state.is_playing || state.anim2d.read_only { return matches!((code, control), (KeyCode::Delete | KeyCode::Backspace, _) | (KeyCode::KeyS | KeyCode::KeyZ | KeyCode::KeyY, true)); }
    if events::key(code, control, state) { return true; }
    match (code, control) {
        (KeyCode::KeyZ | KeyCode::KeyY, true) => {
            if let Some(guid) = state.anim2d.active.as_ref().map(|r| r.guid)
                && state.anim2d.has_event_drafts(guid)
                && let Some(doc) = state.anim2d.documents.get(&guid)
                && (if code == KeyCode::KeyY { doc.redo.last() } else { doc.undo.last() }).is_some_and(|other| other.events != doc.value.events)
            {
                state.log("WARN", "Review or cancel pending event fields before changing event history");
                return true;
            }
            if let Some(doc) = state.anim2d.active.as_ref().and_then(|r| state.anim2d.documents.get_mut(&r.guid)) { doc.step(code == KeyCode::KeyY); }
            state.anim2d.selection = None;
            state.anim2d.clear_events();
        }
        (KeyCode::KeyS, true) => { command("Btn_Tl2dSave", state, app); }
        (KeyCode::Space, false) => { command("Btn_Tl2dPlay", state, app); }
        (KeyCode::Comma, false) => { command("Btn_Tl2dBack", state, app); }
        (KeyCode::Period, false) => { command("Btn_Tl2dNext", state, app); }
        (KeyCode::Home, false) => state.anim2d.seek(0),
        (KeyCode::End, false) => if let Some(duration) = clip(state).map(|c| c.duration_ticks) { state.anim2d.seek(duration); },
        (KeyCode::KeyK, false) => add_key(state, app, "Btn_Tl2dAddKey"),
        (KeyCode::Delete | KeyCode::Backspace, _) => if let Some(selected) = state.anim2d.selection.take() {
            state.anim2d.edit(|clip| if let Some(track) = clip.tracks.get_mut(selected.track) {
                if let Some(tick) = selected.tick { track.delete_key(tick); }
                else if track.kind.key_ticks().is_empty() { clip.tracks.remove(selected.track); }
            });
        },
        _ => return false,
    }
    true
}

fn parse_pair(id: &str, prefix: &str) -> Option<(usize, u64)> {
    let (a, b) = id.strip_prefix(prefix)?.split_once('_')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum PointerDrag {
    Keys { lane: UiRect, start: f32, key: Option<KeySelection>, revision: u64 },
    Curve(curve::Drag),
    Tangent(curve_tangents::TangentDrag),
    Event(events::MarkerDrag),
}

pub(crate) fn begin_pointer(name: &str, tree: &UiTree, point: [f32; 2], double: bool, state: &mut EditorState, app: &App) -> Option<PointerDrag> {
    if state.is_playing { return None; }
    events::finish_input(state);
    curve::cancel(state);
    if name.starts_with(curve_tangents::TANGENT_PREFIX) { return curve_tangents::begin(name, tree, point, state).map(PointerDrag::Tangent); }
    if name.starts_with("Tl2dCurveKey_") { return curve::begin(name, tree, point, state).map(PointerDrag::Curve); }
    state.anim2d.curve_axis = None;
    let [x, _] = point;
    if let Some(tick) = name.strip_prefix("Tl2dEventMarker_").and_then(|tick| tick.parse().ok()) {
        let lane = crate::workspace::find_rect(tree, "Tl2dEventLane")?;
        return events::begin_marker(state, tick, lane, x).map(PointerDrag::Event);
    }
    let bone = bones::parts::<3>(name, "Tl2dBoneKey_").and_then(|[slot, id, tick]| {
        let track = clip(state)?.tracks.iter().position(|t| t.slot == slot && t.kind.property() == TrackProperty2D::BonePose2D(id))?;
        Some((track, u64::from(tick)))
    });
    let (key, mut lane) = if let Some((track, tick)) = bone.or_else(|| parse_pair(name, "Tl2dStepKey_")).or_else(|| parse_pair(name, "Tl2dDiamond_")) {
        let key = KeySelection { track, tick: Some(tick as u32) };
        state.anim2d.clear_events();
        state.anim2d.selection = Some(key);
        state.anim2d.seek(tick as u32);
        if double && name.starts_with("Tl2dStepKey_") && !state.anim2d.read_only { add_key(state, app, name); return None; }
        (Some(key), crate::workspace::find_rect(tree, &format!("Tl2dLane_{track}"))?)
    } else if matches!(name, "Timeline2dRuler" | "Tl2dEventLane") || name.starts_with("Tl2dLane_") {
        (None, crate::workspace::find_rect(tree, name)?)
    } else { return None; };
    if name.starts_with("Tl2dLane_") || key.is_some() { lane.width -= crate::timeline_2d_panel::END_GUTTER; }
    let revision = state.anim2d.documents.get(&state.anim2d.active.as_ref()?.guid)?.revision();
    state.anim2d.dragged_tick = None;
    let drag = PointerDrag::Keys { key, lane, start: x, revision };
    if key.is_none() {
        if name.starts_with("Tl2dLane_") { state.anim2d.clear_events(); }
        move_pointer(drag, point, state);
        if name == "Tl2dEventLane" && double && !state.anim2d.read_only {
            events::add(state, state.anim2d.cursor);
            return None;
        }
    }
    Some(drag)
}

fn drag_current(state: &EditorState, key: Option<KeySelection>, revision: u64) -> bool {
    !state.is_playing && !state.anim2d.motion_missing && (key.is_none() || key == state.anim2d.selection)
        && state.anim2d.active.as_ref().and_then(|r| state.anim2d.documents.get(&r.guid)).is_some_and(|doc| doc.revision() == revision)
}

pub(crate) fn move_pointer(drag: PointerDrag, point: [f32; 2], state: &mut EditorState) {
    let Some(duration) = clip(state).map(|clip| clip.duration_ticks) else { return };
    let [x, _] = point;
    let (lane, start, key) = match drag {
        PointerDrag::Keys { lane, start, key, revision } if drag_current(state, key, revision) => (lane, start, key),
        PointerDrag::Keys { .. } => { state.anim2d.dragged_tick = None; return; }
        PointerDrag::Curve(drag) => { drag.motion(point, state); return; }
        PointerDrag::Tangent(drag) => { drag.motion(point, state); return; }
        PointerDrag::Event(marker) => { events::move_marker(state, marker, x); return; }
    };
    let ticks = |dx: f32| dx / lane.width.max(1.0) * duration as f32;
    if let Some(key) = key {
        if state.anim2d.read_only || (start - x).abs() < 2.0 && state.anim2d.dragged_tick.is_none() { return; }
        let tick = (key.tick.unwrap_or(0) as f32 + ticks(x - start)).round().clamp(0.0, duration as f32) as u32;
        state.anim2d.dragged_tick = Some(tick);
        state.anim2d.seek(tick);
    } else {
        let tick = ticks(x - lane.x).round().clamp(0.0, duration as f32) as u32;
        state.anim2d.seek(tick);
    }
}

pub(crate) fn finish_pointer(drag: PointerDrag, state: &mut EditorState) {
    let key = match drag {
        PointerDrag::Keys { key, revision, .. } if drag_current(state, key, revision) && !state.anim2d.read_only => key,
        PointerDrag::Keys { .. } => { state.anim2d.dragged_tick = None; return; }
        PointerDrag::Curve(drag) => { drag.finish(state); return; }
        PointerDrag::Tangent(drag) => { drag.finish(state); return; }
        PointerDrag::Event(marker) => { events::finish_marker(state, marker); return; }
    };
    if let Some(tick) = state.anim2d.dragged_tick.take() && let Some(key) = key && let Some(from) = key.tick {
        state.anim2d.edit(|clip| if let Some(track) = clip.tracks.get_mut(key.track) { track.move_key(from, tick); });
        state.anim2d.selection = Some(KeySelection { tick: Some(tick), ..key });
    }
}
