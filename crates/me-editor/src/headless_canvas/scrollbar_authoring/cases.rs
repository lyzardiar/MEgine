use super::{ALTERNATE, AUTHOR_SCENE, HORIZONTAL, SCENE, TARGET, VERTICAL, VerifyResult, WIDTH};
use super::replay::{History, Replay, bottom, center, coords, geometry, rect, require, right};
use crate::state::OpenMenu;
use me_scene::{CanvasBindingSlot, CanvasEntityBinding as Binding, EntityRecord, RectTransform, SceneAsset, ScrollbarAxis, load_scene_bin, load_scene_ron, save_scene_bin};
use me_ui::{FontKind, UiRect, UiTree, WidgetKind};
use me_ui_bridge::CanvasRuntime;
use serde_json::json;
use winit::{event::MouseScrollDelta, keyboard::KeyCode};

type Check = fn(&mut Replay<'_>) -> VerifyResult;
pub(super) const CHECKS: [(&str, Check); 5] = [
    ("SB-07 Create and template axis", create),
    ("SB-07 Add Component", add_component),
    ("SB-07 200 px Inspector, rebind and clear", narrow),
    ("SB-05 delete, Missing, repair and archive", missing),
    ("SB-08 Play read-only and Stop restore", play_stop),
];

const AXIS: &str = "Drop_ScrollbarAxis";
const CHECK: &str = "Chk_ScrollbarHeaderInteractable";
const FOLD: &str = "Fold_UiScrollbar";
const VALUE: &str = "Input_ScrollbarValue";
const SIZE: &str = "Input_ScrollbarSize";
const HANDLE: [&str; 3] = ["Slot_ScrollbarHandle", "Btn_ScrollbarHandlePing", "Btn_ScrollbarHandleClear"];
const TARGET_SLOT: [&str; 3] = ["Slot_ScrollbarScrollRect", "Btn_ScrollbarScrollRectPing", "Btn_ScrollbarScrollRectClear"];
const DIAGNOSTIC: &str = "Slot_ScrollbarScrollRect::Diagnostic";
const EPSILON: f32 = 0.01;

fn create(replay: &mut Replay<'_>) -> VerifyResult {
    replay.open(SCENE)?;
    replay.editor.state.new_2d_scene(&mut replay.editor.app);
    let before = replay.snapshot();
    require(before.entities.iter().all(|record| record.ui_canvas.is_none()), "create must start in a scene without a Canvas")?;
    let history = replay.history();
    replay.click("Menu_GameObject")?;
    replay.click("MenuSub_go-ui")?;
    replay.click("Menu_CreateUiScrollbar")?;
    let created = replay.snapshot();
    let track = created.entities.iter().find(|record| record.name == "Scrollbar" && record.ui_scrollbar.is_some()).ok_or("create did not produce a Scrollbar root")?;
    let bar = track.ui_scrollbar.unwrap();
    let id = track.stable_id;
    let Binding::Entity(handle_id) = bar.handle_rect else { return Err("created Scrollbar has no stable Handle binding".into()); };
    let handle = record(&created, handle_id)?;
    require(created.entities.len() == before.entities.len() + 3 && track.parent_id.is_some_and(|parent| created.entities.iter().any(|r| r.stable_id == parent && r.ui_canvas.is_some()))
        && handle.parent_id == Some(id) && handle.name == "Handle" && track.ui_image.is_some() && handle.ui_image.is_some()
        && bar.axis == ScrollbarAxis::Horizontal && bar.interactable && bar.scroll_rect == Binding::Unassigned && bar.value == 0.0 && bar.size == 0.25,
        "creation did not produce the Canvas, track, Handle and their default binding in one subtree")?;
    let track_rect = track.rect_transform.ok_or("created track lacks RectTransform")?;
    let handle_rect = handle.rect_transform.ok_or("created Handle lacks RectTransform")?;
    require(track_rect.size_delta == [200.0, 24.0] && handle_rect.size_delta == [50.0, 0.0], "horizontal template has unexpected track/handle dimensions")?;
    replay.step("created template", json!({"track_id": id, "handle_id": handle_id, "track_size": track_rect.size_delta, "handle_size_delta": handle_rect.size_delta}));
    replay.undo_redo("create Canvas and Scrollbar subtree", &before, &created, history)?;

    replay.select(id)?;
    let vertical_track = RectTransform { size_delta: [24.0, 200.0], ..track_rect };
    let vertical_handle = RectTransform { anchor_min: [0.0, 1.0], anchor_max: [1.0, 1.0], pivot: [0.5, 1.0], size_delta: [0.0, 50.0], ..handle_rect };
    let history = replay.history();
    replay.choice(AXIS, |_, label| label == "Vertical")?;
    let rotated = replay.snapshot();
    let mut expected = created.clone();
    let track = record_mut(&mut expected, id)?;
    track.ui_scrollbar.as_mut().unwrap().axis = ScrollbarAxis::Vertical;
    track.rect_transform = Some(vertical_track);
    record_mut(&mut expected, handle_id)?.rect_transform = Some(vertical_handle);
    let actual_track = record(&rotated, id)?.rect_transform;
    let actual_handle = record(&rotated, handle_id)?.rect_transform;
    replay.step("vertical template", json!({"track": actual_track, "handle": actual_handle}));
    require(rotated == expected, "axis edit changed more than the preset or failed to rotate both authored RectTransforms")?;
    replay.undo_redo("template axis and both RectTransforms", &created, &rotated, history)
}

fn add_component(replay: &mut Replay<'_>) -> VerifyResult {
    replay.open(SCENE)?;
    replay.select(1)?;
    let before = replay.snapshot();
    let history = replay.history();
    replay.inspector_click("OpenAddCompBtn", true)?;
    replay.click("MenuSub_comp-ui")?;
    replay.click("AddComp_UiScrollbar")?;
    let added = replay.snapshot();
    let owner = record(&added, 1)?;
    require(added.entities.len() == before.entities.len() && owner.ui_scrollbar == Some(Default::default()) && owner.rect_transform.is_some(),
        "Add Component failed to attach the default Scrollbar and required RectTransform on the selected entity")?;
    replay.undo_redo("Add Component", &before, &added, history)
}

fn narrow(replay: &mut Replay<'_>) -> VerifyResult {
    replay.open(AUTHOR_SCENE)?;
    replay.select(VERTICAL)?;
    let tree = replay.editor.tree();
    let body = rect(&tree, "InspectorBody")?;
    replay.step("Inspector bounds", json!({"rect": coords(body), "expected_width": WIDTH}));
    require(near(body.width, WIDTH), format!("expected 200 px Inspector, got {body:?}"))?;
    let original = replay.snapshot();
    let history = replay.history();
    replay.inspector_click(FOLD, true)?;
    require(crate::controls_ctx::find_named_rect(&replay.editor.tree(), AXIS).is_none(), "component fold did not hide Scrollbar controls")?;
    replay.inspector_click(FOLD, true)?;
    layout_binding(replay, HANDLE)?;
    layout_binding(replay, TARGET_SLOT)?;
    for (controls, selected) in [(HANDLE, VERTICAL + 1), (TARGET_SLOT, TARGET)] {
        replay.inspector_click(controls[0], true)?;
        require(replay.editor.state.open_menu == OpenMenu::CanvasPicker, format!("{} center did not open its picker", controls[0]))?;
        replay.key(KeyCode::Escape, false);
        require(replay.editor.state.open_menu == OpenMenu::None, format!("{} picker did not cancel", controls[0]))?;
        require(replay.editor.state.canvas_controls.focus.as_deref() == Some(controls[0]), format!("{} did not regain focus after cancel", controls[0]))?;
        replay.assert_state("cancel bound reference picker", &original, history)?;
        replay.inspector_click(controls[1], true)?;
        let target = replay.entity(selected).ok_or_else(|| format!("missing Locate target #{selected}"))?;
        require(replay.editor.state.selected == Some(target), format!("Locate did not select #{selected}"))?;
        replay.assert_state("Locate has zero transactions", &original, history)?;
        replay.select(VERTICAL)?;
    }
    require(game_status(replay, TARGET)? == [0.0, 1.0], "bound fixture must start at its top edge")?;
    bound_readouts(replay, "0%")?;
    replay.reveal(TARGET_SLOT[2])?;
    replay.capture("inspector-200-bound.png")?;
    replay.inspector_click(CHECK, true)?;
    let disabled = replay.snapshot();
    let mut expected = original.clone();
    record_mut(&mut expected, VERTICAL)?.ui_scrollbar.as_mut().unwrap().interactable = false;
    require(disabled == expected, "Interactable center changed unexpected author data")?;
    replay.undo_redo("Interactable center", &original, &disabled, history)?;

    let history = replay.history();
    pick_entity(replay, TARGET_SLOT[0], ALTERNATE)?;
    let rebound = binding_edit(replay, &disabled, VERTICAL, false, Binding::Entity(ALTERNATE))?;
    replay.undo_redo("rebind ScrollRect to same-named alternate", &disabled, &rebound, history)?;
    let history = replay.history();
    replay.inspector_click(TARGET_SLOT[2], true)?;
    require(replay.editor.state.canvas_controls.focus.as_deref() == Some(TARGET_SLOT[0]), "ScrollRect slot did not regain focus after Clear")?;
    let independent = binding_edit(replay, &rebound, VERTICAL, false, Binding::Unassigned)?;
    replay.undo_redo("clear ScrollRect to Independent", &rebound, &independent, history)?;
    for (id, label) in [(VALUE, "Value"), (SIZE, "Size")] {
        let history = replay.history();
        replay.inspector_click(id, true)?;
        require(replay.editor.state.focused_input != crate::state::FocusedInput::None, format!("{label} center failed to focus its field"))?;
        replay.key(KeyCode::Escape, false);
        replay.assert_state("cancel independent field", &independent, history)?;
    }
    let history = replay.history();
    replay.inspector_click(HANDLE[2], true)?;
    require(replay.editor.state.canvas_controls.focus.as_deref() == Some(HANDLE[0]), "Handle slot did not regain focus after Clear")?;
    let no_handle = binding_edit(replay, &independent, VERTICAL, true, Binding::Unassigned)?;
    replay.undo_redo("clear Handle", &independent, &no_handle, history)?;
    let history = replay.history();
    pick_entity(replay, HANDLE[0], VERTICAL + 1)?;
    let restored = binding_edit(replay, &no_handle, VERTICAL, true, Binding::Entity(VERTICAL + 1))?;
    replay.undo_redo("rebind Handle", &no_handle, &restored, history)
}

fn layout_binding(replay: &mut Replay<'_>, [pick, locate, clear]: [&str; 3]) -> VerifyResult {
    let tree = replay.reveal(clear)?;
    let body = rect(&tree, "InspectorBody")?;
    let [(slot, slot_clip), (left, left_clip), (right_button, right_clip)] = [geometry(&tree, pick)?, geometry(&tree, locate)?, geometry(&tree, clear)?];
    for (id, bounds, clip) in [(pick, slot, slot_clip), (locate, left, left_clip), (clear, right_button, right_clip)] {
        let hit = replay.sample(&tree, id, "available center", center(bounds), bounds);
        require(hit == id && same_rect(bounds, clip), format!("{id} center hit {hit:?} or was clipped: {bounds:?} / {clip:?}"))?;
    }
    require(near(slot.x - body.x, 8.0) && near(slot.width, 184.0) && near(slot.height, 24.0) && near(left.x - body.x, 8.0)
        && near(left.width, 90.0) && near(left.height, 24.0) && near(right_button.x - body.x, 102.0) && near(right_button.width, 90.0)
        && near(right_button.height, 24.0) && near(left.y, right_button.y) && near(left.y - bottom(slot), 4.0),
        format!("{pick} actual 200 px rows disagree with the reference: {slot:?}, {left:?}, {right_button:?}"))?;
    let before = replay.snapshot();
    let history = replay.history();
    let selection = replay.editor.state.selected;
    let row_y = center(left)[1];
    let samples = [
        ("button seam", [(right(left) + right_button.x) * 0.5, row_y]),
        ("vertical row gap", [center(left)[0], (bottom(slot) + left.y) * 0.5]),
        ("left button outside", [left.x - 0.25, row_y]),
        ("right button outside", [right(right_button) + 0.25, row_y]),
        ("slot outside", [right(slot) + 0.25, center(slot)[1]]),
    ];
    for (name, at) in samples {
        let tree = replay.editor.tree();
        let hit = replay.sample(&tree, pick, name, at, slot);
        require(![pick, locate, clear].contains(&hit.as_str()), format!("{pick} {name} incorrectly hit {hit}"))?;
        replay.editor.click_position(at);
        require(replay.editor.state.open_menu == OpenMenu::None && replay.editor.state.selected == selection, format!("{pick} {name} triggered an adjacent action"))?;
        replay.assert_state(name, &before, history)?;
    }
    Ok(())
}

fn missing(replay: &mut Replay<'_>) -> VerifyResult {
    replay.open(AUTHOR_SCENE)?;
    replay.select(TARGET)?;
    let position = game_status(replay, TARGET)?;
    let before = replay.snapshot();
    let history = replay.history();
    let old = replay.entity(TARGET).ok_or("missing original ScrollRect")?;
    require(record(&before, TARGET)?.name == record(&before, ALTERNATE)?.name, "missing case requires a same-named target")?;
    replay.key(KeyCode::Delete, false);
    let deleted = replay.snapshot();
    require(replay.entity(TARGET).is_none() && replay.entity(ALTERNATE).is_some(), "Hierarchy Delete removed the wrong target")?;
    let mut expected = before.clone();
    let subtree = TARGET..=TARGET + 3;
    expected.entities.retain(|record| !subtree.contains(&record.stable_id));
    require(before.entities.len() == expected.entities.len() + 4 && subtree.clone().all(|id| replay.entity(id).is_none()),
        "Hierarchy Delete must remove the ScrollRect, Viewport, Content and child")?;
    require(deleted.entities.iter().all(|record| record.parent_id.is_none_or(|id| !subtree.contains(&id))), "a surviving object archived a deleted parent handle")?;
    for id in [HORIZONTAL, VERTICAL] {
        require(binding(&deleted, id)? == Binding::Missing(TARGET), "delete rewrote a bound stable ID or rebound to the same-named target")?;
        record_mut(&mut expected, id)?.ui_scrollbar.as_mut().ok_or("missing author Scrollbar")?.scroll_rect = Binding::Missing(TARGET);
    }
    require(deleted == expected, "deleting the ScrollRect subtree changed unrelated scene data")?;
    replay.step("deleted target", json!({"missing_id": TARGET, "still_live_same_name_id": ALTERNATE, "old_entity_bits": old.to_bits()}));
    replay.undo_redo("delete ScrollRect and retain Missing", &before, &deleted, history)?;
    replay.key(KeyCode::KeyZ, true);
    let recovered = replay.entity(TARGET).ok_or("Undo failed to recreate ScrollRect")?;
    require(recovered != old && replay.editor.app.world.get_entity(old).is_err(), "Undo did not exercise stable ID remapping to a new entity handle")?;
    let owner = replay.entity(VERTICAL).ok_or("missing vertical Scrollbar")?;
    require(CanvasBindingSlot::ScrollbarScrollRect.resolve(&replay.editor.app.world, owner).ok() == Some(recovered), "Undo did not resolve the rebound runtime handle")?;
    let recovered_position = game_status(replay, TARGET)?;
    replay.step("stable reference recovered", json!({"id": TARGET, "restored_entity_bits": recovered.to_bits(), "position": recovered_position}));
    require(recovered_position == position, "Undo did not restore the target's effective Game scroll position")?;
    replay.select(VERTICAL)?;
    require(crate::controls_ctx::find_named_rect(&replay.editor.tree(), DIAGNOSTIC).is_none(), "Undo recovery still shows a Missing diagnostic")?;
    bound_readouts(replay, "0%")?;
    replay.key(KeyCode::KeyY, true);
    replay.select(VERTICAL)?;
    missing_view(replay)?;
    replay.reveal(DIAGNOSTIC)?;
    replay.capture("inspector-200-missing.png")?;

    let scene_path = replay.editor.state.project_root.join(AUTHOR_SCENE);
    replay.key(KeyCode::KeyS, true);
    require(!replay.editor.state.scene_dirty, "save shortcut did not complete")?;
    let saved = load_scene_ron(&scene_path)?;
    require(binding(&saved, VERTICAL)? == Binding::Missing(TARGET), "save lost the Missing stable ID")?;
    let bin = scene_path.with_extension("bin");
    save_scene_bin(&bin, &saved)?;
    require(load_scene_bin(&bin)? == saved, "binary save/load changed the Scrollbar references")?;
    replay.open(AUTHOR_SCENE)?;
    replay.select(VERTICAL)?;
    let reopened = replay.snapshot();
    require(binding(&reopened, HORIZONTAL)? == Binding::Missing(TARGET) && binding(&reopened, VERTICAL)? == Binding::Missing(TARGET), "RON reopen lost the missing stable references")?;
    missing_view(replay)?;
    replay.step("save and reopen Missing", json!({"stable_id": TARGET, "archive_formats": ["RON", "BIN"]}));
    let history = replay.history();
    pick_entity(replay, TARGET_SLOT[0], ALTERNATE)?;
    let after = binding_edit(replay, &reopened, VERTICAL, false, Binding::Entity(ALTERNATE))?;
    require(crate::controls_ctx::find_named_rect(&replay.editor.tree(), DIAGNOSTIC).is_none(), "explicit rebind left a stale diagnostic")?;
    replay.undo_redo("explicit rebind after reopening Missing", &reopened, &after, history)?;
    require(game_status(replay, ALTERNATE)? == [0.0, 0.75], "rebind did not preserve the alternate target's distinct effective position")?;
    replay.select(VERTICAL)?;
    bound_readouts(replay, "25%")?;
    replay.reveal(TARGET_SLOT[2])?;
    replay.capture("inspector-200-rebound.png")
}

fn missing_view(replay: &mut Replay<'_>) -> VerifyResult {
    let tree = replay.reveal(DIAGNOSTIC)?;
    let status = label_in(&tree, TARGET_SLOT[0], &format!("Missing(#{TARGET})"));
    let (bounds, clip) = geometry(&tree, DIAGNOSTIC)?;
    let node = tree.iter().find_map(|(_, node)| (node.name == DIAGNOSTIC).then_some(node)).ok_or("missing diagnostic node")?;
    let WidgetKind::Label { text, font_size } = &node.kind else { return Err("Missing diagnostic is not a label".into()); };
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    replay.step("Missing slot diagnostic", json!({"stable_id": TARGET, "slot_shows_missing": status, "label": text, "rect": coords(bounds), "visible_clip": coords(clip)}));
    require(status && label_in(&tree, "Scrollbar::Mode", "Unavailable") && joined.contains(&format!("Target deleted (#{TARGET}).")) && joined.contains("Pick a target or Clear.") && text.lines().count() > 1
        && !node.style.ellipsis && same_rect(bounds, clip) && text.lines().all(|line| crate::kit::measure(line, *font_size, FontKind::Sans) <= bounds.width + EPSILON),
        "Missing message did not retain its ID, reason and repair path within the narrow clip")?;
    let before = replay.snapshot();
    let history = replay.history();
    replay.inspector_click(TARGET_SLOT[1], false)?;
    let owner = replay.entity(VERTICAL).ok_or("missing vertical Scrollbar")?;
    require(replay.editor.state.inspected_entity() == Some(owner), "Missing Locate selected an unrelated target")?;
    replay.assert_state("Missing Locate does not mutate", &before, history)
}

fn play_stop(replay: &mut Replay<'_>) -> VerifyResult {
    replay.open(SCENE)?;
    replay.select(HORIZONTAL)?;
    replay.inspector_click(CHECK, true)?;
    replay.select(VERTICAL)?;
    replay.inspector_click(TARGET_SLOT[2], true)?;
    replay.key(KeyCode::KeyZ, true);
    let author = replay.snapshot();
    let history = replay.history();
    require(history == (History { undo: 1, redo: 1, dirty: true }) && binding(&author, VERTICAL)? == Binding::Entity(TARGET), "Play setup needs a valid restored binding plus Undo and Redo entries")?;
    let author_bar = record(&author, VERTICAL)?.ui_scrollbar.unwrap();
    replay.click("PlayButton")?;
    require(replay.editor.state.is_playing, "toolbar did not enter Play")?;
    replay.select(VERTICAL)?;
    let live_history = replay.history();
    for id in [CHECK, AXIS, HANDLE[0], HANDLE[2], TARGET_SLOT[0], TARGET_SLOT[2]] {
        replay.inspector_click(id, false)?;
        require(replay.editor.state.open_menu == OpenMenu::None, format!("Play opened authoring picker {id}"))?;
        require(!replay.editor.state.canvas_fields_folded.contains(FOLD), format!("Play click on {id} folded the component"))?;
        replay.assert_state("Play click leaves author values and history", &author, live_history)?;
    }
    replay.inspector_click(TARGET_SLOT[1], true)?;
    let target = replay.entity(TARGET).ok_or("missing Play Locate target")?;
    require(replay.editor.state.selected == Some(target), "Locate was not available during Play")?;
    replay.assert_state("Play permits Locate without mutation", &author, live_history)?;
    let before = game_status(replay, TARGET)?;
    let editor = &mut replay.editor;
    editor.state.game_window_focus(&mut editor.app, true);
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    let viewport = runtime.frame().view().ok_or("Game has no Canvas viewport")?.viewport;
    let target_px = [80.0, 80.0];
    let at = viewport.target_to_window(target_px).ok_or("ScrollRect viewport point cannot be projected into Game")?;
    editor.move_cursor(at);
    let tree = editor.tree();
    editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -2.0), Some(&tree), &mut editor.state, &mut editor.app);
    let after = game_status(replay, TARGET)?;
    let runtime_scene = replay.snapshot();
    replay.step("Play viewport wheel", json!({"target_px": target_px, "window_point": at, "lines": -2, "before": before, "after": after, "initial_values": [author_bar.value, author_bar.size]}));
    require(before == [0.0, 1.0] && (after[1] - 0.84).abs() <= 1e-5 && after[0] == before[0]
        && record(&runtime_scene, VERTICAL)?.ui_scrollbar == Some(author_bar) && replay.history() == live_history,
        format!("viewport wheel failed or contaminated author values/history, before {before:?}, after {after:?}"))?;
    replay.select(VERTICAL)?;
    bound_readouts(replay, "16%")?;
    replay.click("PlayButton")?;
    require(!replay.editor.state.is_playing, "toolbar did not Stop")?;
    replay.assert_state("Stop restores author snapshot, dirty state and history", &author, history)?;
    replay.key(KeyCode::KeyY, true);
    let redone = replay.snapshot();
    require(binding(&redone, VERTICAL)? == Binding::Unassigned && replay.history().undo == history.undo + 1 && replay.history().redo == 0,
        "Redo branch was not usable after Stop")?;
    replay.step("Redo after Stop", json!({"binding": binding(&redone, VERTICAL)?}));
    Ok(())
}

fn game_status(replay: &mut Replay<'_>, id: u64) -> Result<[f32; 2], Box<dyn std::error::Error>> {
    let target = replay.entity(id).ok_or_else(|| format!("missing live scroll target #{id}"))?;
    let editor = &mut replay.editor;
    let slot = rect(&editor.tree(), "game_view")?;
    editor.state.sync_game_slot(&mut editor.app, slot);
    let world = &editor.app.world;
    let status = world.resource::<CanvasRuntime>().scroll_status(world, target).ok_or("fixture ScrollRect has no effective Game geometry")?;
    require(status.overflow == [300.0, 300.0], format!("ScrollRect #{id} fixture overflow was {:?}", status.overflow))?;
    replay.step("ScrollRect effective geometry", json!({"id": id, "position": status.normalized_position, "overflow": status.overflow, "offset": status.offset}));
    Ok(status.normalized_position)
}

fn bound_readouts(replay: &mut Replay<'_>, progress: &str) -> VerifyResult {
    let tree = replay.editor.tree();
    let expected = [("Scrollbar::Mode", "Bound".to_owned()), ("Scrollbar::Progress", format!("Progress {progress}")),
        ("Scrollbar::HandleSize", "Handle Size 25%".to_owned()), ("Scrollbar::Overflow", "Overflow 300 px".to_owned())];
    for (id, value) in expected {
        let actual = tree.iter().find_map(|(_, node)| match &node.kind { WidgetKind::Label { text, .. } if node.name == id => Some(text.as_str()), _ => None });
        replay.step("Inspector effective readout", json!({"control": id, "expected": value, "text": actual}));
        require(actual == Some(value.as_str()), format!("{id} expected {value:?}, got {actual:?}"))?;
    }
    Ok(())
}

fn pick_entity(replay: &mut Replay<'_>, control: &str, target: u64) -> VerifyResult {
    let entity = replay.entity(target).ok_or_else(|| format!("picker target #{target} is absent"))?;
    let suffix = format!("_{}", entity.to_bits());
    replay.choice(control, |row, _| row.ends_with(&suffix))
}

fn binding_edit(replay: &mut Replay<'_>, before: &SceneAsset, id: u64, handle: bool, value: Binding) -> Result<SceneAsset, Box<dyn std::error::Error>> {
    let mut expected = before.clone();
    let bar = record_mut(&mut expected, id)?.ui_scrollbar.as_mut().ok_or("missing author Scrollbar")?;
    if handle { bar.handle_rect = value; } else { bar.scroll_rect = value; }
    let after = replay.snapshot();
    replay.step("author reference", json!({"owner": id, "handle_slot": handle, "value": value, "actual": record(&after, id)?.ui_scrollbar}));
    require(after == expected, format!("binding edit did not change only the requested stable slot to {value:?}"))?;
    Ok(after)
}

fn binding(scene: &SceneAsset, id: u64) -> Result<Binding, Box<dyn std::error::Error>> {
    Ok(record(scene, id)?.ui_scrollbar.ok_or("record has no Scrollbar")?.scroll_rect)
}

fn record(scene: &SceneAsset, id: u64) -> Result<&EntityRecord, Box<dyn std::error::Error>> {
    scene.entities.iter().find(|record| record.stable_id == id).ok_or_else(|| format!("missing record #{id}").into())
}

fn record_mut(scene: &mut SceneAsset, id: u64) -> Result<&mut EntityRecord, Box<dyn std::error::Error>> {
    scene.entities.iter_mut().find(|record| record.stable_id == id).ok_or_else(|| format!("missing record #{id}").into())
}

fn label_in(tree: &UiTree, id: &str, label: &str) -> bool {
    tree.iter().any(|(_, node)| node.name.starts_with(id) && matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains(label)))
}

fn near(a: f32, b: f32) -> bool { (a - b).abs() <= EPSILON }
fn same_rect(a: UiRect, b: UiRect) -> bool { coords(a).into_iter().zip(coords(b)).all(|(a, b)| near(a, b)) }
